use std::collections::HashMap;
use std::sync::Arc;

use anyhow::Context;
use async_trait::async_trait;
use chrono::NaiveDate;
use reqwest::cookie::Jar;
use secrecy::SecretString;
use serde::de::DeserializeOwned;

use super::{Candidates, Invoice, InvoiceContent, Listing, Login, Source, SourceError, SourceKind};

mod auth;
mod callbacks;
mod client;
mod pow;
mod schemas;

// Decode portal data without exposing values from serde errors or saving the body.
fn decode<T: DeserializeOwned>(body: &[u8], operation: &'static str) -> Result<T, SourceError> {
    serde_json::from_slice(body).map_err(|_| anyhow::anyhow!(operation).into())
}

#[derive(PartialEq)]
struct DocumentRef {
    subscription_id: u64,
    document_type: String,
}

pub struct O2Source {
    instance_name: String,
    http: reqwest::Client,
    subscription_ids: Vec<u64>,
    document_refs: HashMap<String, DocumentRef>,
}

impl O2Source {
    pub const KIND: SourceKind = SourceKind::O2;

    pub async fn connect(
        instance_name: &str,
        login: Login<'_>,
    ) -> Result<(Self, Option<SecretString>), SourceError> {
        let jar = Arc::new(Jar::default());
        let http = crate::http::client_builder()
            .cookie_provider(jar.clone())
            .build()
            .context("Failed to build o2 HTTP client")?;

        let updated = auth::authenticate(&http, &jar, login).await?;
        let subscription_ids = client::fetch_mobile_subscription_ids(&http).await?;

        Ok((
            Self {
                instance_name: instance_name.to_string(),
                http,
                subscription_ids,
                document_refs: HashMap::new(),
            },
            updated,
        ))
    }
}

fn sanitize_filename(value: &str) -> String {
    value
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || c == '.' || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect()
}

fn collect(
    candidates: &mut Candidates<DocumentRef>,
    subscription_id: u64,
    entry: schemas::InvoiceListEntry,
) {
    // O2 does not expose a documented invoice category. Keep the first usable type.
    let candidate = entry
        .bill_documents
        .into_iter()
        .find(|d| !d.bill_number.trim().is_empty() && !d.document_type.trim().is_empty())
        .map(|d| {
            (
                d.bill_number,
                DocumentRef {
                    subscription_id,
                    document_type: d.document_type,
                },
            )
        });
    candidates.add(entry.date, candidate);
}

#[async_trait]
impl Source for O2Source {
    fn kind(&self) -> SourceKind {
        Self::KIND
    }

    fn instance_name(&self) -> &str {
        &self.instance_name
    }

    async fn list_invoices(&mut self, since: Option<NaiveDate>) -> Result<Listing, SourceError> {
        self.document_refs.clear();
        let mut candidates = Candidates::new(since);

        for &subscription_id in &self.subscription_ids {
            let entries = client::fetch_invoice_list(&self.http, subscription_id).await?;

            for entry in entries {
                collect(&mut candidates, subscription_id, entry);
            }
        }
        Ok(candidates.finish(&mut self.document_refs))
    }

    async fn download_invoice(&mut self, invoice: &Invoice) -> Result<InvoiceContent, SourceError> {
        let reference = self
            .document_refs
            .get(&invoice.external_id)
            .context("No document reference for this invoice")?;

        let bytes = client::fetch_invoice_pdf(
            &self.http,
            reference.subscription_id,
            &invoice.external_id,
            &reference.document_type,
        )
        .await?;

        Ok(InvoiceContent {
            bytes,
            filename: format!("o2-{}.pdf", sanitize_filename(&invoice.invoice_number)),
            content_type: "application/pdf".to_string(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sources::listing::Issue;

    #[test]
    fn malformed_responses_keep_sensitive_fields_out_of_diagnostics() {
        let marker = "sensitive-test-marker";
        let body = format!(r#"{{"invoices":[{{"date":"{marker}"}}]}}"#);
        let subscriber = tracing_subscriber::fmt()
            .with_max_level(tracing::Level::TRACE)
            .with_writer(|| -> std::io::Sink {
                panic!("portal decoding must not log raw responses")
            })
            .finish();
        tracing::subscriber::with_default(subscriber, || {
            let error = decode::<schemas::InvoiceListResponse>(body.as_bytes(), "o2 list")
                .err()
                .unwrap();
            assert!(!format!("{error:?}").contains(marker));
            let error = decode::<callbacks::AuthChainResponse>(body.as_bytes(), "o2 login")
                .err()
                .unwrap();
            assert!(!format!("{error:?}").contains(marker));
        });
    }

    #[test]
    fn filter_before_reporting_and_exclude_conflicts_across_contracts() {
        let response: schemas::InvoiceListResponse = serde_json::from_str(
            r#"{"invoices":[
            {"date":[2025,12,31]},
            {"date":[2026,1,1],"billDocuments":[]},
            {"date":[2026,1,1],"billDocuments":[{"billNumber":"01","documentType":"pdf"}]},
            {"date":[2026,1,2],"billDocuments":[{"billNumber":"02","documentType":"pdf"}]}
        ]}"#,
        )
        .unwrap();
        let mut candidates = Candidates::new(NaiveDate::from_ymd_opt(2026, 1, 1));
        for entry in response.invoices {
            collect(&mut candidates, 10, entry);
        }
        for id in [20, 10] {
            collect(&mut candidates, id, serde_json::from_str(r#"{"date":[2026,1,1],"billDocuments":[{"billNumber":"01","documentType":"pdf"}]}"#).unwrap());
        }
        let mut lookup = HashMap::new();
        let listing = candidates.finish(&mut lookup);
        assert!(matches!(
            listing.issues.as_slice(),
            [Issue::Missing(_), Issue::Conflict(_)]
        ));
        assert_eq!(listing.invoices.len(), 1);
        assert_eq!(listing.invoices[0].external_id, "02");
        assert_eq!(lookup.len(), 1);
        assert_eq!(lookup["02"].subscription_id, 10);
    }

    #[test]
    fn keeps_alphanumeric_and_allowed_punctuation() {
        assert_eq!(sanitize_filename("abc-123.def_ghi"), "abc-123.def_ghi");
    }

    #[test]
    fn replaces_path_separators_and_spaces() {
        assert_eq!(sanitize_filename("a/b\\c d"), "a_b_c_d");
    }

    #[test]
    fn preserves_unicode_letters() {
        assert_eq!(sanitize_filename("café"), "café");
    }
}

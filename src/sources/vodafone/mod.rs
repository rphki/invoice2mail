use std::collections::HashMap;

use anyhow::Context;
use async_trait::async_trait;
use base64::Engine;
use base64::engine::general_purpose::STANDARD as BASE64;
use chrono::NaiveDate;
use reqwest::redirect::Policy;
use secrecy::SecretString;

use super::{Candidates, Invoice, InvoiceContent, Listing, Login, Source, SourceError, SourceKind};

mod auth;
mod client;
mod schemas;

#[derive(PartialEq)]
struct DocumentRef {
    customer_urn: String,
    document_id: String,
}

pub struct VodafoneSource {
    instance_name: String,
    http: reqwest::Client,
    access_token: SecretString,
    customer_urns: Vec<String>,
    document_refs: HashMap<String, DocumentRef>,
}

impl VodafoneSource {
    pub const KIND: SourceKind = SourceKind::Vodafone;

    pub async fn connect(
        instance_name: &str,
        login: Login<'_>,
    ) -> Result<(Self, Option<SecretString>), SourceError> {
        let http = crate::http::client_builder()
            .cookie_store(true)
            .redirect(Policy::none())
            .build()
            .context("Failed to build vodafone HTTP client")?;

        let access_token = auth::authenticate(&http, login.credentials).await?;
        let customer_urns = client::fetch_customer_urns(&http, &access_token).await?;

        Ok((
            Self {
                instance_name: instance_name.to_string(),
                http,
                access_token,
                customer_urns,
                document_refs: HashMap::new(),
            },
            None,
        ))
    }
}

fn collect(candidates: &mut Candidates<DocumentRef>, urn: &str, entry: schemas::InvoiceListEntry) {
    let mut documents = entry
        .documents
        .into_iter()
        .filter(|d| d.category == "invoice" && !d.document_id.trim().is_empty())
        .peekable();
    if documents.peek().is_none() {
        candidates.add(entry.date, None);
    }
    for document in documents {
        candidates.add(
            entry.date,
            Some((
                entry.number.clone(),
                DocumentRef {
                    customer_urn: urn.to_owned(),
                    document_id: document.document_id,
                },
            )),
        );
    }
}

#[async_trait]
impl Source for VodafoneSource {
    fn kind(&self) -> SourceKind {
        Self::KIND
    }

    fn instance_name(&self) -> &str {
        &self.instance_name
    }

    async fn list_invoices(&mut self, since: Option<NaiveDate>) -> Result<Listing, SourceError> {
        self.document_refs.clear();
        let mut candidates = Candidates::new(since);

        for urn in &self.customer_urns {
            let entries = client::fetch_invoice_list(&self.http, &self.access_token, urn).await?;

            for entry in entries {
                collect(&mut candidates, urn, entry);
            }
        }
        Ok(candidates.finish(&mut self.document_refs))
    }

    async fn download_invoice(&mut self, invoice: &Invoice) -> Result<InvoiceContent, SourceError> {
        let reference = self
            .document_refs
            .get(&invoice.external_id)
            .context("No document reference for this invoice")?;

        let document = client::fetch_invoice_document(
            &self.http,
            &self.access_token,
            &reference.customer_urn,
            &reference.document_id,
        )
        .await?;

        let bytes = BASE64
            .decode(document.data.as_bytes())
            .context("Failed to decode base64 PDF data")?;

        Ok(InvoiceContent {
            bytes,
            filename: format!("{}-{}.pdf", Self::KIND.name(), invoice.invoice_number),
            content_type: document.mime,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sources::listing::Issue;

    #[test]
    fn collapse_duplicates_and_reject_ambiguous_documents() {
        let response: schemas::InvoiceListResponse = serde_json::from_str(r#"{"invoices":[
            {"number":"01","date":"2026-01-01","documents":[{"category":"invoice","documentId":"A"}]},
            {"number":"01","date":"2026-01-01","documents":[{"category":"invoice","documentId":"A"}]},
            {"number":"02","date":"2026-01-01","documents":[{"category":"other","documentId":"B"},{"category":"invoice"}]},
            {"number":"03","date":"2026-01-01","documents":[{"category":"invoice","documentId":"C"},{"category":"invoice","documentId":"D"}]}
        ]}"#).unwrap();
        let mut candidates = Candidates::new(None);
        for entry in response.invoices {
            collect(&mut candidates, "account", entry);
        }
        let mut lookup = HashMap::new();
        let listing = candidates.finish(&mut lookup);
        assert!(matches!(
            listing.issues.as_slice(),
            [Issue::Missing(_), Issue::Conflict(_)]
        ));
        assert_eq!(listing.invoices.len(), 1);
        assert_eq!(listing.invoices[0].external_id, "01");
        assert_eq!(lookup.len(), 1);
        assert_eq!(lookup["01"].document_id, "A");
        Candidates::new(None).finish(&mut lookup);
        assert!(lookup.is_empty());
    }
}

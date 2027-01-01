use std::collections::HashMap;
use std::sync::Arc;

use anyhow::Context;
use async_trait::async_trait;
use chrono::NaiveDate;
use secrecy::SecretString;
use serde::de::DeserializeOwned;

use super::{Candidates, Invoice, Listing, Login, Source, SourceError, SourceKind};

mod auth;
mod callbacks;
mod client;
mod pow;
mod schemas;

/// Decodes portal data. Errors name the cause but never a value, and the body
/// is not saved. Going through `Value` accepts repeated keys, which a struct
/// would reject.
fn decode<T: DeserializeOwned>(body: &str, what: &'static str) -> Result<T, SourceError> {
    let cause = match serde_json::from_str::<serde_json::Value>(body) {
        Ok(value) => match serde_json::from_value(value) {
            Ok(data) => return Ok(data),
            Err(error) => describe(&error.to_string()),
        },
        Err(_) if body.trim().is_empty() => "empty response".into(),
        Err(_) if body.trim_start().starts_with('<') => "web page instead of JSON".into(),
        Err(_) => "invalid JSON".into(),
    };
    Err(anyhow::anyhow!("Cannot read {what}: {cause}").into())
}

/// Keeps only the parts of a serde message that come from our own types.
fn describe(message: &str) -> String {
    const TYPES: [&str; 7] = [
        "null",
        "boolean",
        "integer",
        "floating point",
        "string",
        "sequence",
        "map",
    ];
    if message.starts_with("missing field `") {
        return message.into();
    }
    if let Some(rest) = message.strip_prefix("invalid type: ")
        && let Some((found, expected)) = rest.rsplit_once(", expected ")
        && let Some(found) = TYPES.iter().find(|name| found.starts_with(**name))
    {
        return format!("{found} instead of {expected}");
    }
    "unexpected content".into()
}

struct DocumentRef {
    /// Any contract that lists the bill can download it.
    subscription_id: u64,
    document_type: String,
}

/// O2 lists one bill under every contract it covers, so the contract does not
/// distinguish documents.
impl PartialEq for DocumentRef {
    fn eq(&self, other: &Self) -> bool {
        self.document_type == other.document_type
    }
}

pub struct O2Source {
    http: reqwest::Client,
    document_refs: HashMap<String, DocumentRef>,
}

impl O2Source {
    pub const KIND: SourceKind = SourceKind::O2;

    pub async fn connect(login: Login<'_>) -> Result<(Self, Option<SecretString>), SourceError> {
        let jar = Arc::new(auth::SessionCookies::default());
        let http = crate::http::client_builder()
            .cookie_provider(jar.clone())
            .build()
            .context("Failed to build o2 HTTP client")?;

        let updated = auth::authenticate(&http, &jar, login).await?;

        Ok((
            Self {
                http,
                document_refs: HashMap::new(),
            },
            updated,
        ))
    }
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
    async fn list_invoices(&mut self, since: Option<NaiveDate>) -> Result<Listing, SourceError> {
        self.document_refs.clear();
        let mut candidates = Candidates::new(since);

        // Not part of signing in: a failure here must not discard a verified
        // password and device, which would cost the user another SMS.
        for subscription_id in client::fetch_mobile_subscription_ids(&self.http).await? {
            let entries = client::fetch_invoice_list(&self.http, subscription_id).await?;

            for entry in entries {
                collect(&mut candidates, subscription_id, entry);
            }
        }
        Ok(candidates.finish(&mut self.document_refs))
    }

    async fn download_invoice(&mut self, invoice: &Invoice) -> Result<Vec<u8>, SourceError> {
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

        Ok(bytes)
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
            let error = decode::<schemas::InvoiceListResponse>(&body, "o2 list")
                .err()
                .unwrap();
            assert!(!format!("{error:?}").contains(marker));
            let error = decode::<callbacks::AuthChainResponse>(&body, "o2 login")
                .err()
                .unwrap();
            assert!(!format!("{error:?}").contains(marker));
        });
    }

    #[test]
    fn decoding_tolerates_repeated_keys_and_names_the_cause() {
        let decode = |body: &str| {
            decode::<schemas::StartupInfo>(body, "o2 account data").map_err(|e| e.to_string())
        };
        let account = |subscription: &str| {
            format!(
                r#"{{"customerData":{{"customerInfo":{{"accountInfos":[{{"subscriptionInfos":[{subscription}]}}]}}}}}}"#
            )
        };
        let info = decode(&account(
            r#"{"subscriptionId":1,"subscriptionId":2,"subscriptionType":"MOBILE","active":true}"#,
        ))
        .unwrap();
        let accounts = info.customer_data.customer_info.account_infos;
        assert_eq!(accounts[0].subscription_infos[0].subscription_id, 2);
        for (body, cause) in [
            (String::new(), "empty response"),
            ("<html>secret</html>".into(), "web page instead of JSON"),
            ("secret".into(), "invalid JSON"),
            (r#"{"secret":1}"#.into(), "missing field `customerData`"),
            (
                account(r#"{"subscriptionId":"secret, expected x"}"#),
                "string instead of u64",
            ),
            (account(r#"{"subscriptionId":-7001}"#), "unexpected content"),
        ] {
            let error = decode(&body).err().unwrap();
            assert_eq!(error, format!("Cannot read o2 account data: {cause}"));
        }
    }

    #[test]
    fn filter_before_reporting_and_merge_bills_across_contracts() {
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
        // Another contract lists the same bill 02. Bill 01 is ambiguous.
        for (day, number, document_type) in [(2, "02", "pdf"), (1, "01", "other"), (1, "01", "pdf")]
        {
            let entry = format!(
                r#"{{"date":[2026,1,{day}],"billDocuments":[{{"billNumber":"{number}","documentType":"{document_type}"}}]}}"#
            );
            collect(&mut candidates, 20, serde_json::from_str(&entry).unwrap());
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
}

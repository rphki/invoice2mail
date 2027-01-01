use anyhow::{Context, anyhow};
use url::Url;

use crate::sources::{SourceError, check_session, request_error};

use super::schemas::{InvoiceListEntry, InvoiceListResponse, StartupInfo};

const API_BASE: &str = "https://www.o2online.de";

async fn call_json_api<T>(
    client: &reqwest::Client,
    url: &str,
    subscription_id: Option<u64>,
    what: &'static str,
) -> Result<T, SourceError>
where
    T: serde::de::DeserializeOwned,
{
    let mut request = client
        .get(url)
        .header("accept", "application/json, text/plain, */*")
        .header("referer", "https://www.o2online.de/mein-o2/ecare/");

    if let Some(id) = subscription_id {
        request = request.header("ecareng-selected-subscription", id.to_string());
    }

    let response = request
        .send()
        .await
        .map_err(request_error("Failed to call o2 JSON API"))?;
    check_session(response.status(), "o2 JSON API")?;
    let body = response
        .text()
        .await
        .map_err(request_error("Failed to read o2 JSON response"))?;
    super::decode(&body, what)
}

pub async fn fetch_mobile_subscription_ids(
    client: &reqwest::Client,
) -> Result<Vec<u64>, SourceError> {
    let url = format!("{API_BASE}/ecareng/api/startupinfo");
    let info: StartupInfo = call_json_api(client, &url, None, "o2 account data").await?;

    let mut ids = Vec::new();

    for account in &info.customer_data.customer_info.account_infos {
        for subscription in &account.subscription_infos {
            if subscription.subscription_type == "MOBILE" && subscription.active {
                ids.push(subscription.subscription_id);
            }
        }
    }

    if ids.is_empty() {
        return Err(anyhow!("o2 startupinfo returned no active MOBILE subscriptions").into());
    }

    Ok(ids)
}

pub async fn fetch_invoice_list(
    client: &reqwest::Client,
    subscription_id: u64,
) -> Result<Vec<InvoiceListEntry>, SourceError> {
    let url = format!("{API_BASE}/vt-billing/api/invoiceinfo");
    let response: InvoiceListResponse =
        call_json_api(client, &url, Some(subscription_id), "o2 invoice list").await?;
    Ok(response.invoices)
}

pub async fn fetch_invoice_pdf(
    client: &reqwest::Client,
    subscription_id: u64,
    bill_number: &str,
    document_type: &str,
) -> Result<Vec<u8>, SourceError> {
    let url = Url::parse_with_params(
        &format!("{API_BASE}/vt-billing/api/billdocument"),
        &[("billNumber", bill_number), ("documentType", document_type)],
    )
    .context("Failed to construct o2 billdocument URL")?;

    let response = client
        .get(url)
        .header("accept", "application/pdf")
        .header("ecareng-selected-subscription", subscription_id.to_string())
        .send()
        .await
        .map_err(request_error("Failed to download o2 PDF"))?;

    check_session(response.status(), "o2 PDF download")?;
    Ok(response
        .bytes()
        .await
        .map_err(request_error("Failed to read PDF bytes"))?
        .to_vec())
}

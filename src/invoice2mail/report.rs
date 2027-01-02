use anyhow::Result;
use chrono::NaiveDate;

use super::Request;
use super::state::{Invoice, Reader, Run, Totals};

pub struct Overview {
    pub accounts: Vec<AccountStatus>,
    /// The latest run of any account.
    pub last_run: Option<Run>,
}

impl Overview {
    /// Whether mail waits for a delivery or a decision.
    pub fn outstanding(&self) -> bool {
        let mut totals = self.accounts.iter().filter_map(|a| a.totals.as_ref());
        totals.any(|t| t.pending + t.uncertain > 0)
    }
}

pub struct AccountStatus {
    pub account: String,
    /// Nothing for accounts that are no longer configured.
    pub since: Option<NaiveDate>,
    /// Nothing for accounts without an archived invoice.
    pub totals: Option<Totals>,
}

pub(super) async fn status(req: &Request) -> Result<Overview> {
    let filter = req.account.as_deref();
    let mut reader = Reader::open(&req.config.state).await?;
    let totals = reader.totals(filter).await?;
    let accounts = &req.config.accounts;
    let empty = accounts
        .iter()
        .filter(|a| filter.is_none_or(|name| name == a.name))
        .filter(|a| !totals.iter().any(|t| t.account == a.name))
        .map(|a| AccountStatus {
            account: a.name.clone(),
            since: Some(a.since),
            totals: None,
        });
    let mut result: Vec<_> = empty.collect();
    result.extend(totals.into_iter().map(|t| {
        AccountStatus {
            account: t.account.clone(),
            since: accounts
                .iter()
                .find(|a| a.name == t.account)
                .map(|a| a.since),
            totals: Some(t),
        }
    }));
    Ok(Overview {
        accounts: result,
        last_run: reader.last_run().await?,
    })
}

pub(super) async fn list(req: &Request) -> Result<Vec<Invoice>> {
    let mut reader = Reader::open(&req.config.state).await?;
    reader.list(req.account.as_deref()).await
}

pub(super) async fn outbox(req: &Request) -> Result<Vec<Invoice>> {
    let mut reader = Reader::open(&req.config.state).await?;
    reader.outbox(req.account.as_deref()).await
}

pub struct Runs {
    pub recent: Vec<Run>,
    /// A complete `run` without problems. It can be older than the recent ones.
    pub last_complete: Option<Run>,
}

pub(super) async fn runs(req: &Request, limit: u32) -> Result<Runs> {
    let mut reader = Reader::open(&req.config.state).await?;
    Ok(Runs {
        recent: reader.runs(limit).await?,
        last_complete: reader.last_complete_run().await?,
    })
}

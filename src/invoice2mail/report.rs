use super::{
    Request,
    state::{Reader, Status},
};
use anyhow::Result;

pub(super) async fn status(req: &Request, list: bool) -> Result<bool> {
    let filter = req.account.as_deref();
    let mut reader = Reader::open(&req.config.state).await?;
    let mut outstanding = false;
    if list {
        let rows = reader.list(filter).await?;
        println!("ID\tAccount\tPath\tStatus");
        for row in &rows {
            outstanding |= matches!(row.mail_status, Status::Pending | Status::Uncertain);
            println!(
                "{}\t{}\t{}\t{}",
                row.id, row.account, row.relative_path, row.mail_status
            );
        }
        println!("Total: {} invoices", rows.len());
    } else {
        let totals = reader.totals(filter).await?;
        let mut count = 0;
        for account in &req.config.accounts {
            if filter.is_some_and(|name| name != account.name)
                || totals.iter().any(|r| r.account == account.name)
            {
                continue;
            }
            println!(
                "[{}] since {}, latest -, archived 0, disabled 0, pending 0, sending 0, uncertain 0, sent 0",
                account.name, account.since
            );
            count += 1;
        }
        for row in totals {
            outstanding |= row.pending + row.uncertain > 0;
            let since = req
                .config
                .accounts
                .iter()
                .find(|a| a.name == row.account)
                .map(|a| a.since.to_string())
                .unwrap_or_else(|| "removed".into());
            println!(
                "[{}] since {since}, latest {}, archived {}, disabled {}, pending {}, sending {}, uncertain {}, sent {}",
                row.account,
                row.latest,
                row.archived,
                row.disabled,
                row.pending,
                row.sending,
                row.uncertain,
                row.sent
            );
            count += 1;
        }
        println!("Total: {count} accounts");
    }
    Ok(!outstanding)
}

pub(super) async fn outbox(req: &Request) -> Result<bool> {
    let mut reader = Reader::open(&req.config.state).await?;
    let rows = reader.outbox(req.account.as_deref()).await?;
    println!("ID\tAccount\tDate\tNumber\tRecipient\tStatus\tAttempts\tLast error");
    for row in &rows {
        println!(
            "{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
            row.id,
            row.account,
            row.issued_on,
            row.number.escape_default(),
            row.recipient.as_deref().unwrap_or("-"),
            row.mail_status,
            row.attempts,
            row.last_error.as_deref().unwrap_or("-")
        );
    }
    println!("Total: {} outstanding deliveries", rows.len());
    Ok(rows.is_empty())
}

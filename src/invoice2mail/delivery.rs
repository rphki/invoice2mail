use std::collections::BTreeMap;

use anyhow::{Context, Result, bail, ensure};

use super::Request;
use super::archive;
use super::config::{Config, Mail};
use super::mail::{self, Encoded, Mailer, Outcome, Pdf, Post};
use super::state::{Event, History, Invoice, Status, Writer};
use crate::sources::SourceKind;
use crate::{shutdown, tty};

/// Checks a queued invoice against the current configuration. The recipient
/// was fixed when the invoice was archived. Never redirect it.
fn authorize<'a>(config: &'a Config, row: &Invoice) -> Result<&'a Mail, &'static str> {
    let account = config
        .accounts
        .iter()
        .find(|a| a.name == row.account && a.provider.name() == row.provider)
        .ok_or("Account is not configured")?;
    let mail = config
        .mail
        .as_ref()
        .filter(|_| account.send_mail)
        .ok_or("Mail is disabled for this account")?;
    if row.recipient.as_deref() != Some(&mail.to) {
        return Err("Configured recipient changed");
    }
    Ok(mail)
}

fn prepare(config: &Config, row: &Invoice) -> Result<Encoded, &'static str> {
    let mail = authorize(config, row)?;
    let bytes = archive::verified_bytes(&config.archive, &row.relative_path, &row.sha256)
        .map_err(|_| "Archive file missing or changed")?;
    let provider = row
        .provider
        .parse::<SourceKind>()
        .map_err(|_| "Unknown provider")?
        .label();
    let title = format!(
        "{provider} invoice {} dated {}",
        row.number.escape_default(),
        row.issued_on
    );
    let (_, name) = row
        .relative_path
        .split_once('/')
        .ok_or("Invalid archive path")?;
    let text = format!("The original PDF of {title} is attached.\r\n");
    mail::compose(mail, &mail.to, &title, text, Some(Pdf { name, bytes }))
        .map_err(|_| "Cannot encode message")
}

#[derive(Default)]
struct Tally {
    sent: usize,
    failed: usize,
    uncertain: usize,
}

/// Attempts each row at most once. An error means that the outcome of a
/// delivery could not be recorded and that no further external action may follow.
async fn deliver(
    config: &Config,
    writer: &mut Writer,
    post: &mut impl Post,
    rows: &[Invoice],
) -> Result<()> {
    const STATE: &str = "Cannot reliably update delivery state. Sending stopped.";
    let mut tallies = BTreeMap::<&str, Tally>::new();
    // Without a session, later invoices keep the same reason and stay queued.
    let mut outage: Option<String> = None;
    for row in rows {
        if shutdown::is_shutting_down() {
            break;
        }
        let tally = tallies.entry(&row.account).or_default();
        let message = prepare(config, row).map_err(String::from);
        let ready = match (message, &outage) {
            (Err(reason), _) => Err(reason),
            (_, Some(reason)) => Err(reason.clone()),
            (Ok(message), None) => match post.ready().await {
                Ok(limit) if message.bytes.len() > limit => {
                    Err("Message exceeds the size limit".into())
                }
                Ok(_) => Ok(message),
                Err(error) => Err(outage.insert(error.to_string()).clone()),
            },
        };
        let message = match ready {
            Ok(message) => message,
            Err(reason) => {
                tally.failed += 1;
                eprintln!("[{}] Invoice {} not sent. {reason}", row.account, row.id);
                writer
                    .transition(row.id, Event::Blocked(&reason))
                    .await
                    .context(STATE)?;
                continue;
            }
        };
        writer
            .transition(row.id, Event::Start)
            .await
            .context(STATE)?;
        let event = match post.submit(&message).await {
            Outcome::Accepted => {
                tally.sent += 1;
                println!("[{}] Invoice {} sent", row.account, row.id);
                Event::Accepted
            }
            Outcome::Rejected(code) => {
                tally.failed += 1;
                eprintln!(
                    "[{}] Invoice {} rejected (SMTP {code}). It stays queued.",
                    row.account, row.id
                );
                Event::Rejected(code)
            }
            Outcome::Unknown => {
                tally.uncertain += 1;
                eprintln!(
                    "[{}] Invoice {} may have been sent. Check the destination, then use resolve.",
                    row.account, row.id
                );
                Event::UnknownOutcome
            }
        };
        writer.transition(row.id, event).await.context(STATE)?;
    }
    for (account, t) in tallies {
        println!(
            "[{account}] {} sent, {} failed, {} uncertain",
            t.sent, t.failed, t.uncertain
        );
    }
    Ok(())
}

/// Processes the pending deliveries in scope. Returns how many a preview found blocked.
pub(super) async fn run(
    req: &Request,
    history: &mut History,
    post: &mut impl Post,
) -> Result<usize> {
    let Some(reader) = history.reader() else {
        return Ok(0);
    };
    let mut rows = reader.outbox(req.account.as_deref()).await?;
    rows.retain(|row| row.mail_status == Status::Pending);
    let History::Write(writer) = history else {
        let mut blocked = 0;
        for row in &rows {
            match prepare(&req.config, row) {
                Ok(_) => println!("[{}] Would send invoice {}", row.account, row.id),
                Err(reason) => {
                    blocked += 1;
                    eprintln!("[{}] Would block invoice {}. {reason}", row.account, row.id);
                }
            }
        }
        return Ok(blocked);
    };
    let result = deliver(&req.config, writer, post, &rows).await;
    if result.is_ok() {
        post.close().await;
    }
    result.map(|()| 0)
}

pub(super) async fn resolve(req: &Request, id: i64, sent: bool) -> Result<bool> {
    let config = &req.config;
    let mut writer = Writer::existing(&config.state, &config.archive).await?;
    let row = writer.reader().get(id).await?;
    ensure!(
        row.mail_status == Status::Uncertain,
        "Invoice {id} is {}. Only uncertain deliveries can be resolved.",
        row.mail_status
    );
    if sent {
        writer.transition(id, Event::ConfirmSent).await?;
        println!("Invoice {id} marked as sent.");
    } else {
        writer.transition(id, Event::Retry).await?;
        println!("Invoice {id} queued. The next run or send delivers it.");
    }
    Ok(true)
}

pub(super) async fn resend(req: &Request, id: i64, yes: bool) -> Result<bool> {
    let mut post = req.config.mail.as_ref().map(Mailer::new);
    resend_with(req, id, &mut post, |row| {
        if yes {
            return Ok(true);
        }
        ensure!(
            tty::require().is_ok(),
            "Confirmation required. Use a terminal or pass --yes."
        );
        let question = format!(
            "Send invoice {} again to {}?",
            row.number.escape_default(),
            row.recipient.as_deref().unwrap_or("-")
        );
        Ok(inquire::Confirm::new(&question)
            .with_default(false)
            .prompt()?)
    })
    .await
}

async fn resend_with(
    req: &Request,
    id: i64,
    post: &mut impl Post,
    confirm: impl FnOnce(&Invoice) -> Result<bool>,
) -> Result<bool> {
    let config = &req.config;
    let mut writer = Writer::existing(&config.state, &config.archive).await?;
    let row = writer.reader().get(id).await?;
    ensure!(
        row.mail_status == Status::Sent,
        "Invoice {id} is {}. Only sent invoices can be sent again.",
        row.mail_status
    );
    // Check before requeuing, so that a blocked request leaves the record as it is.
    if let Err(reason) = prepare(config, &row) {
        bail!("Invoice {id} not sent. {reason}");
    }
    if !confirm(&row)? {
        println!("Nothing was sent.");
        return Ok(false);
    }
    writer.transition(id, Event::Resend).await?;
    deliver(config, &mut writer, post, &[row]).await?;
    post.close().await;
    Ok(writer.reader().get(id).await?.mail_status == Status::Sent)
}

#[cfg(test)]
mod tests;

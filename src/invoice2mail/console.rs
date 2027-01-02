use std::collections::BTreeMap;

use anyhow::Result;
use chrono::Local;

use super::config::Config;
use super::mail::Outcome;
use super::report::{Overview, Runs};
use super::results::{DeliveryOutcome, Reporter, RunResult, Update};
use super::state::{Invoice, Run};
use super::{Check, Command, Request, check, delivery, mail, report, reset, settings, workflow};
use crate::prompt::Prompt;
use crate::{err, out};

/// Runs the command and prints its result. Returns false for exit code 1.
pub async fn execute(req: &Request, user: Option<&dyn Prompt>) -> Result<bool> {
    match req.command {
        Command::Run | Command::Download | Command::Send => {
            let result = workflow::run(req, user, Reporter::new(print)).await?;
            totals(req, &result);
            Ok(result.success)
        }
        Command::Status { list: false } => Ok(status(&report::status(req).await?)),
        Command::Status { list: true } => Ok(list(&report::list(req).await?)),
        Command::Outbox => Ok(outbox(&report::outbox(req).await?)),
        Command::Resolve { id, sent, .. } => {
            delivery::resolve(req, id, sent).await?;
            if sent {
                out!("Invoice {id} marked as sent.");
            } else {
                out!("Invoice {id} queued. The next run or send delivers it.");
            }
            Ok(true)
        }
        Command::Resend { id, yes } => {
            let outcome = delivery::resend(req, id, yes, user, Reporter::new(print)).await?;
            if outcome.is_none() {
                out!("Nothing was sent.");
            }
            Ok(outcome == Some(DeliveryOutcome::Sent))
        }
        Command::Check(ref target) => {
            check(req, target, user).await?;
            Ok(true)
        }
        Command::Settings(_) => {
            let (paths, file) = Config::locate(req.file.as_deref())?;
            let found = settings::show(&paths, &file)?;
            out!("Version: {}", env!("CARGO_PKG_VERSION"));
            out!("Configuration: {}", found.config.display());
            if let Some(archive) = &found.archive {
                out!("Archive: {}", archive.display());
            }
            out!("Database: {}", found.state.display());
            Ok(true)
        }
        Command::Forget(ref target) => {
            let done = reset::forget(req, target.account(), user).await?;
            out!(
                "{}",
                if done {
                    "Forgotten."
                } else {
                    "Nothing was changed."
                }
            );
            Ok(done)
        }
        Command::Reset { trial: false } => {
            let backup = reset::reset(req, user).await?;
            match &backup {
                Some(path) => out!(
                    "The old database is now {}. Choose a new, empty archive folder before the next run.",
                    path.display()
                ),
                None => out!("Nothing was changed."),
            }
            Ok(backup.is_some())
        }
        Command::Reset { trial: true } => {
            let result = reset::discard_trial(req, user).await?;
            match &result {
                Some(r) => out!(
                    "Trial discarded. {} PDFs deleted, {} changed files kept.",
                    r.deleted,
                    r.kept
                ),
                None => out!("Nothing was changed."),
            }
            Ok(result.is_some())
        }
        Command::UpdateDatabase => {
            reset::update_database(req).await?;
            out!("The database is up to date.");
            Ok(true)
        }
        Command::Runs { limit } => {
            runs(&report::runs(req, limit).await?);
            Ok(true)
        }
        Command::TestMail => Ok(test_mail(req, mail::test(req, user).await?)),
    }
}

fn print(update: &Update) {
    match update {
        Update::EmptyHistory => {
            err!("Preview: no state database found. Assuming empty invoice history.")
        }
        Update::Problem(p) => err!("[{}] {}", p.account, p.reason),
        Update::WouldArchive {
            account,
            issued_on,
            existing,
        } => {
            let action = if *existing {
                "Would compare existing PDF"
            } else {
                "Would download PDF"
            };
            out!("[{account}] {action} for {issued_on}");
        }
        Update::Recovered { account } => {
            err!("[{account}] Existing PDF verified. Check uncertain delivery in outbox.")
        }
        Update::Account(a) => out!(
            "[{} / {}] {} new, {} known, {} recovered, {} queued, {} errors",
            a.account,
            a.provider,
            a.new,
            a.known,
            a.recovered,
            a.queued,
            a.errors
        ),
        Update::Delivery(d) => {
            let (account, id) = (&d.account, d.id);
            match &d.outcome {
                DeliveryOutcome::Sent => out!("[{account}] Invoice {id} sent"),
                DeliveryOutcome::Blocked(reason) => {
                    err!("[{account}] Invoice {id} not sent. {reason}")
                }
                DeliveryOutcome::Rejected(code) => {
                    err!("[{account}] Invoice {id} rejected (SMTP {code}). It stays queued.")
                }
                DeliveryOutcome::Uncertain => err!(
                    "[{account}] Invoice {id} may have been sent. Check the destination, then use resolve."
                ),
                DeliveryOutcome::Discarded => {
                    out!("[{account}] Mail for invoice {id} discarded. The PDF stays archived.")
                }
                DeliveryOutcome::WouldSend => out!("[{account}] Would send invoice {id}"),
                DeliveryOutcome::WouldBlock(reason) => {
                    err!("[{account}] Would block invoice {id}. {reason}")
                }
            }
        }
        Update::Kept { account, remedy } => err!(
            "[{account}] The mail stays queued and the command stops here. To send it, {remedy}."
        ),
        Update::NotificationFailed(reason) => {
            err!("Failure notification not sent. {reason}")
        }
    }
}

fn totals(req: &Request, result: &RunResult) {
    if req.command != Command::Send {
        out!(
            "Downloads: {} accounts, {} errors",
            result.accounts.len(),
            result.problems.len()
        );
    }
    let mut accounts = BTreeMap::<&str, [usize; 3]>::new();
    for delivery in &result.deliveries {
        let column = match delivery.outcome {
            DeliveryOutcome::Sent => 0,
            DeliveryOutcome::Blocked(_) | DeliveryOutcome::Rejected(_) => 1,
            DeliveryOutcome::Uncertain => 2,
            DeliveryOutcome::Discarded
            | DeliveryOutcome::WouldSend
            | DeliveryOutcome::WouldBlock(_) => continue,
        };
        accounts.entry(&delivery.account).or_default()[column] += 1;
    }
    for (account, [sent, failed, uncertain]) in accounts {
        out!("[{account}] {sent} sent, {failed} failed, {uncertain} uncertain");
    }
    out!(
        "Total: {} pending, {} uncertain deliveries",
        result.pending,
        result.uncertain
    );
}

fn status(overview: &Overview) -> bool {
    let accounts = &overview.accounts;
    for row in accounts {
        let since = row
            .since
            .map_or_else(|| "removed".into(), |date| date.to_string());
        let account = &row.account;
        match &row.totals {
            None => out!(
                "[{account}] since {since}, latest -, archived 0, disabled 0, pending 0, sending 0, uncertain 0, sent 0"
            ),
            Some(t) => out!(
                "[{account}] since {since}, latest {}, archived {}, disabled {}, pending {}, sending {}, uncertain {}, sent {}",
                t.latest,
                t.archived,
                t.disabled,
                t.pending,
                t.sending,
                t.uncertain,
                t.sent
            ),
        }
    }
    out!("Total: {} accounts", accounts.len());
    if let Some(run) = &overview.last_run {
        out!("Last run: {}", describe(run));
    }
    !overview.outstanding()
}

fn describe(run: &Run) -> String {
    let mode = if run.unattended {
        "unattended"
    } else {
        "interactive"
    };
    format!(
        "{}, {}, {mode}, {}",
        run.started_at
            .with_timezone(&Local)
            .format("%Y-%m-%d %H:%M"),
        run.command,
        run.outcome
    )
}

fn runs(runs: &Runs) {
    for run in &runs.recent {
        out!("{}", describe(run));
    }
    out!(
        "Last complete run without problems: {}",
        runs.last_complete.as_ref().map_or("-".into(), describe)
    );
}

async fn check(req: &Request, check: &Check, user: Option<&dyn Prompt>) -> Result<()> {
    match check {
        Check::Account { name, draft } => {
            let found = check::account(req, name, *draft, user).await?;
            for problem in &found.problems {
                err!("[{name}] {problem}");
            }
            for invoice in &found.invoices {
                out!(
                    "{}\t{}",
                    invoice.issued_on,
                    invoice.invoice_number.escape_default()
                );
            }
            out!(
                "Signed in. {} invoices since {}",
                found.invoices.len(),
                found.since
            );
        }
        Check::Mail { draft } => {
            check::mail(req, *draft, user).await?;
            out!("Signed in to the mail server. Nothing was sent.");
        }
        Check::Folder { path } => {
            let found = check::folder(path)?;
            out!("PDFs can be stored in {}", found.path.display());
            if !found.empty {
                out!("The folder is not empty. A new archive needs an empty one.");
            }
        }
    }
    Ok(())
}

fn list(rows: &[Invoice]) -> bool {
    out!("ID\tAccount\tPath\tStatus");
    for row in rows {
        out!(
            "{}\t{}\t{}\t{}",
            row.id,
            row.account,
            row.relative_path,
            row.mail_status
        );
    }
    out!("Total: {} invoices", rows.len());
    !rows.iter().any(Invoice::outstanding)
}

fn outbox(rows: &[Invoice]) -> bool {
    out!("ID\tAccount\tDate\tNumber\tRecipient\tStatus\tAttempts\tLast error");
    for row in rows {
        out!(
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
    out!("Total: {} outstanding deliveries", rows.len());
    rows.is_empty()
}

fn test_mail(req: &Request, outcome: Outcome) -> bool {
    match outcome {
        Outcome::Accepted => out!(
            "The SMTP server accepted the test message for {}. Check that it arrives.",
            req.config.mail.as_ref().map_or("-", |mail| &mail.to)
        ),
        Outcome::Rejected(code) => {
            err!("The SMTP server rejected the test message (SMTP {code}).")
        }
        Outcome::Unknown => {
            err!("The connection ended without a final reply. The test message may have been sent.")
        }
    }
    outcome == Outcome::Accepted
}

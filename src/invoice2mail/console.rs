use std::collections::BTreeMap;

use anyhow::Result;
use chrono::Local;

use super::mail::Outcome;
use super::report::{Overview, Runs};
use super::results::{DeliveryOutcome, Reporter, RunResult, Update};
use super::state::{Invoice, Run};
use super::{Check, Command, Request, check, delivery, mail, report, workflow};
use crate::prompt::Prompt;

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
                println!("Invoice {id} marked as sent.");
            } else {
                println!("Invoice {id} queued. The next run or send delivers it.");
            }
            Ok(true)
        }
        Command::Resend { id, yes } => {
            let outcome = delivery::resend(req, id, yes, user, Reporter::new(print)).await?;
            if outcome.is_none() {
                println!("Nothing was sent.");
            }
            Ok(outcome == Some(DeliveryOutcome::Sent))
        }
        Command::Check(ref target) => {
            check(req, target, user).await?;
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
            eprintln!("Preview: no state database found. Assuming empty invoice history.")
        }
        Update::Problem(p) => eprintln!("[{}] {}", p.account, p.reason),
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
            println!("[{account}] {action} for {issued_on}");
        }
        Update::Recovered { account } => {
            eprintln!("[{account}] Existing PDF verified. Check uncertain delivery in outbox.")
        }
        Update::Account(a) => println!(
            "[{} / {}] {} new, {} known, {} recovered, {} queued, {} errors",
            a.account, a.provider, a.new, a.known, a.recovered, a.queued, a.errors
        ),
        Update::Delivery(d) => {
            let (account, id) = (&d.account, d.id);
            match &d.outcome {
                DeliveryOutcome::Sent => println!("[{account}] Invoice {id} sent"),
                DeliveryOutcome::Blocked(reason) => {
                    eprintln!("[{account}] Invoice {id} not sent. {reason}")
                }
                DeliveryOutcome::Rejected(code) => {
                    eprintln!("[{account}] Invoice {id} rejected (SMTP {code}). It stays queued.")
                }
                DeliveryOutcome::Uncertain => eprintln!(
                    "[{account}] Invoice {id} may have been sent. Check the destination, then use resolve."
                ),
                DeliveryOutcome::Discarded => {
                    println!("[{account}] Mail for invoice {id} discarded. The PDF stays archived.")
                }
                DeliveryOutcome::WouldSend => println!("[{account}] Would send invoice {id}"),
                DeliveryOutcome::WouldBlock(reason) => {
                    eprintln!("[{account}] Would block invoice {id}. {reason}")
                }
            }
        }
        Update::Kept { account, remedy } => eprintln!(
            "[{account}] The mail stays queued and the command stops here. To send it, {remedy}."
        ),
        Update::NotificationFailed(reason) => {
            eprintln!("Failure notification not sent. {reason}")
        }
    }
}

fn totals(req: &Request, result: &RunResult) {
    if req.command != Command::Send {
        println!(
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
        println!("[{account}] {sent} sent, {failed} failed, {uncertain} uncertain");
    }
    println!(
        "Total: {} pending, {} uncertain deliveries",
        result.pending, result.uncertain
    );
}

fn status(overview: &Overview) -> bool {
    let accounts = &overview.accounts;
    for row in accounts {
        let since = row
            .since
            .map_or_else(|| "removed".into(), |date| date.to_string());
        print!("[{}] since {since}, ", row.account);
        match &row.totals {
            None => println!(
                "latest -, archived 0, disabled 0, pending 0, sending 0, uncertain 0, sent 0"
            ),
            Some(t) => println!(
                "latest {}, archived {}, disabled {}, pending {}, sending {}, uncertain {}, sent {}",
                t.latest, t.archived, t.disabled, t.pending, t.sending, t.uncertain, t.sent
            ),
        }
    }
    println!("Total: {} accounts", accounts.len());
    if let Some(run) = &overview.last_run {
        println!("Last run: {}", describe(run));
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
        println!("{}", describe(run));
    }
    println!(
        "Last complete run without problems: {}",
        runs.last_complete.as_ref().map_or("-".into(), describe)
    );
}

async fn check(req: &Request, check: &Check, user: Option<&dyn Prompt>) -> Result<()> {
    match check {
        Check::Account { name, draft } => {
            let found = check::account(req, name, *draft, user).await?;
            for problem in &found.problems {
                eprintln!("[{name}] {problem}");
            }
            for invoice in &found.invoices {
                println!(
                    "{}\t{}",
                    invoice.issued_on,
                    invoice.invoice_number.escape_default()
                );
            }
            println!(
                "Signed in. {} invoices since {}",
                found.invoices.len(),
                found.since
            );
        }
        Check::Mail { draft } => {
            check::mail(req, *draft, user).await?;
            println!("Signed in to the mail server. Nothing was sent.");
        }
        Check::Folder { path } => {
            let found = check::folder(path)?;
            println!("PDFs can be stored in {}", found.path.display());
            if !found.empty {
                println!("The folder is not empty. A new archive needs an empty one.");
            }
        }
    }
    Ok(())
}

fn list(rows: &[Invoice]) -> bool {
    println!("ID\tAccount\tPath\tStatus");
    for row in rows {
        println!(
            "{}\t{}\t{}\t{}",
            row.id, row.account, row.relative_path, row.mail_status
        );
    }
    println!("Total: {} invoices", rows.len());
    !rows.iter().any(Invoice::outstanding)
}

fn outbox(rows: &[Invoice]) -> bool {
    println!("ID\tAccount\tDate\tNumber\tRecipient\tStatus\tAttempts\tLast error");
    for row in rows {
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
    rows.is_empty()
}

fn test_mail(req: &Request, outcome: Outcome) -> bool {
    match outcome {
        Outcome::Accepted => println!(
            "The SMTP server accepted the test message for {}. Check that it arrives.",
            req.config.mail.as_ref().map_or("-", |mail| &mail.to)
        ),
        Outcome::Rejected(code) => {
            eprintln!("The SMTP server rejected the test message (SMTP {code}).")
        }
        Outcome::Unknown => eprintln!(
            "The connection ended without a final reply. The test message may have been sent."
        ),
    }
    outcome == Outcome::Accepted
}

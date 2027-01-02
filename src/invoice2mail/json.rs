//! Messages for the desktop app, one JSON object per line on standard output.
//! docs/app-interface.md describes them. The mapping is written out, so that a
//! change of the internal types or the database does not change the interface.

use std::io::Write;

use anyhow::{Context, Result};
use serde_json::{Value, json};

use super::check::{self, AccountCheck};
use super::config::Config;
use super::mail::{self, Outcome};
use super::report::{self, Overview, Runs};
use super::results::{AccountResult, DeliveryOutcome, DeliveryResult};
use super::results::{Problem, Reporter, RunResult, Update};
use super::settings::{self, Settings};
use super::state::{Invoice, Run, Status};
use super::{Check, Command, Request, delivery, reset, workflow};
use crate::prompt::Prompt;

mod channel;
pub use channel::Channel;

/// Raised only by changes that an older app cannot handle.
const INTERFACE: u32 = 1;

/// A closed output must not end a run between a submission and its record.
pub fn write(message: &Value) {
    let mut out = std::io::stdout().lock();
    let _ = writeln!(out, "{message}").and_then(|()| out.flush());
}

pub fn start() -> Value {
    json!({
        "type": "start",
        "program": env!("CARGO_PKG_VERSION"),
        "interface": INTERFACE,
    })
}

pub fn failure(code: &str, message: &str) -> Value {
    json!({
        "type": "result",
        "success": false,
        "error": { "code": code, "message": message },
    })
}

fn success(ok: bool, data: Value) -> Value {
    json!({ "type": "result", "success": ok, "data": data })
}

/// Runs the command and returns its result message. `success` has the same
/// meaning as exit code 0.
pub async fn execute(
    req: &Request,
    user: Option<&dyn Prompt>,
    listener: impl Fn(&Value) + Send + 'static,
) -> Result<(bool, Value)> {
    let mut reporter = Reporter::new(move |event| listener(&update(event)));
    let (ok, data) = match req.command {
        Command::Run | Command::Download | Command::Send => {
            let result = workflow::run(req, user, reporter).await?;
            (result.success, run(&result))
        }
        Command::Status { list: false } => {
            let overview = report::status(req).await?;
            (!overview.outstanding(), status(&overview))
        }
        Command::Status { list: true } => {
            let rows = report::list(req).await?;
            (!rows.iter().any(Invoice::outstanding), invoices(&rows))
        }
        Command::Outbox => {
            let rows = report::outbox(req).await?;
            (rows.is_empty(), invoices(&rows))
        }
        Command::Resolve { id, sent, .. } => {
            delivery::resolve(req, id, sent).await?;
            let status = if sent { Status::Sent } else { Status::Pending };
            (true, json!({ "id": id, "status": status.to_string() }))
        }
        Command::Resend { id, yes } => {
            let outcome = delivery::resend(req, id, yes, user, reporter).await?;
            let sent = outcome == Some(DeliveryOutcome::Sent);
            let outcome = outcome.as_ref().map(delivery_outcome);
            (sent, json!({ "id": id, "delivery": outcome }))
        }
        Command::Check(ref target) => (true, check(req, target, user).await?),
        Command::Settings(ref action) => {
            let (paths, file) = Config::locate(req.file.as_deref())?;
            match action {
                super::Settings::Show => (true, settings(&settings::show(&paths, &file)?)),
                super::Settings::Save => {
                    let user = user.context("Nobody can supply the settings")?;
                    let change = user.settings().await?;
                    let saved = settings::save(&paths, &file, change, user, &mut reporter).await?;
                    (saved.is_some(), json!({ "revision": saved }))
                }
            }
        }
        Command::Forget(ref target) => {
            let done = reset::forget(req, target.account(), user).await?;
            (done, json!({}))
        }
        Command::Reset { trial: false } => {
            let backup = reset::reset(req, user).await?;
            (backup.is_some(), json!({ "backup": backup }))
        }
        Command::Reset { trial: true } => {
            let result = reset::discard_trial(req, user).await?;
            let data = result
                .as_ref()
                .map(|r| json!({ "deleted": r.deleted, "kept": r.kept }));
            (data.is_some(), json!({ "trial": data }))
        }
        Command::UpdateDatabase => {
            reset::update_database(req).await?;
            (true, json!({}))
        }
        Command::Runs { limit } => (true, runs(&report::runs(req, limit).await?)),
        Command::TestMail => {
            let outcome = mail::test(req, user).await?;
            (outcome == Outcome::Accepted, test_mail(req, &outcome))
        }
    };
    Ok((ok, success(ok, data)))
}

fn update(update: &Update) -> Value {
    let (kind, data) = match update {
        Update::EmptyHistory => ("empty_history", json!({})),
        Update::Problem(p) => ("problem", problem(p)),
        Update::WouldArchive {
            account,
            issued_on,
            existing,
        } => (
            "would_archive",
            json!({ "account": account, "issued_on": issued_on, "existing": existing }),
        ),
        Update::Recovered { account } => ("recovered", json!({ "account": account })),
        Update::Account(a) => ("account", account(a)),
        Update::Delivery(d) => ("delivery", delivery(d)),
        Update::Kept { account, remedy } => {
            ("kept", json!({ "account": account, "remedy": remedy }))
        }
        Update::NotificationFailed(reason) => ("notification_failed", json!({ "reason": reason })),
    };
    json!({ "type": "update", "kind": kind, "data": data })
}

fn problem(p: &Problem) -> Value {
    json!({ "account": p.account, "code": p.reason.code.to_string(), "reason": p.reason.text })
}

fn account(a: &AccountResult) -> Value {
    json!({
        "account": a.account,
        "provider": a.provider,
        "new": a.new,
        "known": a.known,
        "recovered": a.recovered,
        "queued": a.queued,
        "errors": a.errors,
    })
}

fn delivery(d: &DeliveryResult) -> Value {
    json!({ "account": d.account, "id": d.id, "delivery": delivery_outcome(&d.outcome) })
}

fn delivery_outcome(outcome: &DeliveryOutcome) -> Value {
    match outcome {
        DeliveryOutcome::Sent => json!({ "outcome": "sent" }),
        DeliveryOutcome::Blocked(r) => json!({
"outcome": "blocked", "code": r.code.to_string(), "reason": r.text }),
        DeliveryOutcome::Rejected(code) => json!({ "outcome": "rejected", "smtp": code }),
        DeliveryOutcome::Uncertain => json!({ "outcome": "uncertain" }),
        DeliveryOutcome::Discarded => json!({ "outcome": "discarded" }),
        DeliveryOutcome::WouldSend => json!({ "outcome": "would_send" }),
        DeliveryOutcome::WouldBlock(r) => {
            json!({ "outcome": "would_block", "code": r.code.to_string(), "reason": r.text })
        }
    }
}

fn run(result: &RunResult) -> Value {
    json!({
        "accounts": result.accounts.iter().map(account).collect::<Vec<_>>(),
        "problems": result.problems.iter().map(problem).collect::<Vec<_>>(),
        "deliveries": result.deliveries.iter().map(delivery).collect::<Vec<_>>(),
        "pending": result.pending,
        "uncertain": result.uncertain,
        "interrupted": result.interrupted,
    })
}

fn status(overview: &Overview) -> Value {
    let accounts: Vec<_> = overview
        .accounts
        .iter()
        .map(|a| {
            let totals = a.totals.as_ref().map(|t| {
                json!({
                    "latest": t.latest,
                    "archived": t.archived,
                    "disabled": t.disabled,
                    "pending": t.pending,
                    "sending": t.sending,
                    "uncertain": t.uncertain,
                    "sent": t.sent,
                })
            });
            json!({ "account": a.account, "since": a.since, "totals": totals })
        })
        .collect();
    json!({ "accounts": accounts, "last_run": overview.last_run.as_ref().map(saved_run) })
}

fn saved_run(run: &Run) -> Value {
    json!({
        "id": run.id,
        "command": run.command,
        "account": run.account,
        "unattended": run.unattended,
        "started_at": run.started_at,
        "finished_at": run.finished_at,
        "outcome": run.outcome.to_string(),
    })
}

/// `settings` has the same keys as the configuration file.
fn settings(found: &Settings) -> Value {
    json!({
        "revision": found.revision,
        "settings": found.values,
        "paths": { "config": found.config, "archive": found.archive, "state": found.state },
        "program": env!("CARGO_PKG_VERSION"),
    })
}

fn runs(runs: &Runs) -> Value {
    json!({
        "runs": runs.recent.iter().map(finished_run).collect::<Vec<_>>(),
        "last_complete": runs.last_complete.as_ref().map(finished_run),
    })
}

/// A run with its saved result, which is missing if the run never finished.
fn finished_run(run: &Run) -> Value {
    let mut value = saved_run(run);
    value["result"] = match serde_json::from_str::<Value>(&run.details) {
        Ok(saved) if saved["accounts"].is_array() => saved_result(&saved),
        _ => Value::Null,
    };
    value
}

/// Translates the saved form. Entries from before the codes have only texts.
fn saved_result(saved: &Value) -> Value {
    let each = |key: &str, map: fn(&Value) -> Value| -> Vec<Value> {
        saved[key]
            .as_array()
            .into_iter()
            .flatten()
            .map(map)
            .collect()
    };
    json!({
        "accounts": each("accounts", |a| json!({
            "account": a["account"],
            "provider": a["provider"],
            "new": a["new"],
            "known": a["known"],
            "recovered": a["recovered"],
            "queued": a["queued"],
            "errors": a["errors"],
        })),
        "problems": each("problems", |p| json!({
            "account": p["account"], "code": p["code"], "reason": p["reason"],
        })),
        "deliveries": each("deliveries", |d| json!({
            "account": d["account"], "id": d["id"], "delivery": saved_outcome(&d["outcome"]),
        })),
        "notification_error": saved["notification_error"],
        "pending": saved["pending"],
        "uncertain": saved["uncertain"],
    })
}

fn saved_outcome(saved: &Value) -> Value {
    let Some((name, data)) = saved.as_object().and_then(|o| o.iter().next()) else {
        return json!({ "outcome": saved });
    };
    match data {
        Value::Number(smtp) => json!({ "outcome": name, "smtp": smtp }),
        Value::String(text) => json!({ "outcome": name, "code": null, "reason": text }),
        _ => json!({ "outcome": name, "code": data["code"], "reason": data["reason"] }),
    }
}

async fn check(req: &Request, check: &Check, user: Option<&dyn Prompt>) -> Result<Value> {
    Ok(match check {
        Check::Account { name, draft } => {
            account_check(&check::account(req, name, *draft, user).await?)
        }
        Check::Mail { draft } => {
            check::mail(req, *draft, user).await?;
            json!({})
        }
        Check::Folder { path } => {
            let found = check::folder(path)?;
            json!({ "path": found.path, "exists": found.exists, "empty": found.empty })
        }
    })
}

fn account_check(found: &AccountCheck) -> Value {
    let invoices: Vec<_> = found
        .invoices
        .iter()
        .map(|i| json!({ "issued_on": i.issued_on, "number": i.invoice_number }))
        .collect();
    let problems: Vec<_> = found
        .problems
        .iter()
        .map(|p| json!({ "code": p.code.to_string(), "reason": p.text }))
        .collect();
    json!({ "since": found.since, "invoices": invoices, "problems": problems })
}

fn invoices(rows: &[Invoice]) -> Value {
    let rows: Vec<_> = rows
        .iter()
        .map(|row| {
            json!({
                "id": row.id,
                "account": row.account,
                "provider": row.provider,
                "number": row.number,
                "issued_on": row.issued_on,
                "path": row.relative_path,
                "archived_at": row.archived_at,
                "recipient": row.recipient,
                "status": row.mail_status.to_string(),
                "attempts": row.attempts,
                "last_attempt_at": row.last_attempt_at,
                "sent_at": row.sent_at,
                "last_error": row.last_error,
            })
        })
        .collect();
    json!({ "invoices": rows })
}

fn test_mail(req: &Request, outcome: &Outcome) -> Value {
    let recipient = req.config.mail.as_ref().map(|mail| &mail.to);
    match outcome {
        Outcome::Accepted => json!({ "outcome": "accepted", "recipient": recipient }),
        Outcome::Rejected(code) => {
            json!({ "outcome": "rejected", "smtp": code, "recipient": recipient })
        }
        Outcome::Unknown => json!({ "outcome": "unknown", "recipient": recipient }),
    }
}

#[cfg(test)]
mod tests;

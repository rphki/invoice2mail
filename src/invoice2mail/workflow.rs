use anyhow::{Context, Result};

use super::config::{Config, Mail};
use super::download::{self, Download};
use super::mail::{Mailer, Post};
use super::results::{DeliveryOutcome, Reporter, RunResult, Update};
use super::state::{History, Reader, RunOutcome, Writer};
use super::{Command, Request, delivery, discard, notify};
use crate::prompt::Prompt;
use crate::shutdown;
use crate::sources::SourceError;

pub(super) async fn run(
    req: &Request,
    user: Option<&dyn Prompt>,
    reporter: Reporter,
) -> Result<RunResult> {
    let mut post = req.config.mail.as_ref().map(|mail| Mailer::new(mail, user));
    run_with(
        req,
        async |job, history| download::portal(req.dry_run, user, job, history).await,
        &mut post,
        user,
        reporter,
    )
    .await
}

async fn open(config: &Config, dry_run: bool, create: bool) -> Result<History> {
    Ok(if dry_run {
        History::Preview(Reader::preview(&config.state).await?)
    } else if create {
        History::Write(Writer::open(&config.state, &config.archive).await?)
    } else {
        History::Write(Writer::existing(&config.state, &config.archive).await?)
    })
}

/// Downloads first, then delivers, under one writer lock. An unattended
/// failed run or send reports its problems in one email.
pub(super) async fn run_with(
    req: &Request,
    visit: impl AsyncFnMut(&mut Download<'_>, &mut History) -> Result<Result<()>, SourceError>,
    post: &mut impl Post,
    user: Option<&dyn Prompt>,
    mut reporter: Reporter,
) -> Result<RunResult> {
    // The app cannot answer questions yet, but it shows every error.
    let unattended = user.is_none() && !req.json;
    let downloads = matches!(req.command, Command::Run | Command::Download);
    let sends = matches!(req.command, Command::Run | Command::Send);
    // Only these commands may contact SMTP. Somebody present sees the errors.
    let alert = req
        .config
        .mail
        .as_ref()
        .filter(|_| unattended && sends && !req.dry_run);
    let mut history = match open(&req.config, req.dry_run, downloads).await {
        Ok(history) => history,
        Err(error) => {
            if let Some(mail) = alert {
                notify::send(mail, post, notify::unavailable(), &mut reporter).await;
            }
            return Err(error);
        }
    };
    if history.reader().is_none() {
        reporter.emit(Update::EmptyHistory);
    }
    let run = match &mut history {
        History::Preview(_) => None,
        History::Write(writer) => {
            let command = match req.command {
                Command::Download => "download",
                Command::Send => "send",
                _ => "run",
            };
            let id = writer
                .start_run(command, req.account.as_deref(), unattended)
                .await?;
            Some(id)
        }
    };
    let finished = phases(req, &mut history, visit, post, user, alert, &mut reporter).await;
    let result = reporter.result;
    if let (Some(id), History::Write(writer)) = (run, &mut history) {
        let outcome = match &finished {
            Err(_) => RunOutcome::Failed,
            Ok(()) if result.interrupted => RunOutcome::Interrupted,
            Ok(()) if result.success => RunOutcome::Success,
            Ok(()) => RunOutcome::Problems,
        };
        let details = serde_json::to_string(&result)?;
        let saved = writer.finish_run(id, outcome, &details).await;
        // The first error matters more than a history that could not be written.
        if finished.is_ok() {
            saved.context("Cannot save the result of this run")?;
        }
    }
    finished.map(|()| result)
}

/// An error means that the state is unreliable. It ends the command without
/// another external action, including a notification.
async fn phases(
    req: &Request,
    history: &mut History,
    visit: impl AsyncFnMut(&mut Download<'_>, &mut History) -> Result<Result<()>, SourceError>,
    post: &mut impl Post,
    user: Option<&dyn Prompt>,
    alert: Option<&Mail>,
    reporter: &mut Reporter,
) -> Result<()> {
    let sends = req.command != Command::Download;
    // Decide before contacting anybody. Without a user, such mail stays blocked.
    let kept = match user {
        Some(user) if sends => !discard::ask(req, history, user, reporter).await?,
        _ => false,
    };
    if !kept && req.command != Command::Send {
        download::run(req, history, visit, reporter).await?;
    }
    if sends && !kept && !shutdown::is_shutting_down() {
        delivery::run(req, history, post, reporter).await?;
    }
    let result = &mut reporter.result;
    if let Some(reader) = history.reader() {
        for row in reader.totals(req.account.as_deref()).await? {
            result.pending += row.pending;
            result.uncertain += row.uncertain;
        }
    }
    let blocked = result
        .deliveries
        .iter()
        .any(|d| matches!(d.outcome, DeliveryOutcome::WouldBlock(_)));
    // Mail that stays queued is expected after a download and in a preview.
    let undelivered = sends && !req.dry_run && result.pending > 0;
    let ok = result.problems.is_empty() && !blocked && result.uncertain == 0 && !undelivered;
    result.interrupted = kept || shutdown::is_shutting_down();
    result.success = ok && !result.interrupted;
    if !ok
        && !result.interrupted
        && let Some(mail) = alert
    {
        let rows = match history.reader() {
            Some(reader) => reader.outbox(req.account.as_deref()).await?,
            None => Vec::new(),
        };
        let text = notify::summary(req, &reporter.result.problems, &rows);
        notify::send(mail, post, text, reporter).await;
    }
    post.close().await;
    Ok(())
}

#[cfg(test)]
mod tests;

use anyhow::Result;

use super::config::Config;
use super::download::{self, Download};
use super::mail::{Mailer, Post};
use super::state::{History, Reader, Writer};
use super::{Command, Request, delivery, notify};
use crate::prompt::Prompt;
use crate::shutdown;
use crate::sources::SourceError;

pub(super) async fn run(req: &Request, user: Option<&dyn Prompt>) -> Result<bool> {
    let mut post = req.config.mail.as_ref().map(|mail| Mailer::new(mail, user));
    run_with(
        req,
        async |job, history| download::portal(req.dry_run, user, job, history).await,
        &mut post,
        user.is_none(),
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
    unattended: bool,
) -> Result<bool> {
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
                notify::send(mail, post, notify::unavailable()).await;
            }
            return Err(error);
        }
    };
    // From here on, an error means that the state is unreliable. It ends the
    // command without another external action, including a notification.
    let mut problems = Vec::new();
    if downloads {
        problems = download::run(req, &mut history, visit).await?;
    }
    let mut blocked = 0;
    if sends && !shutdown::is_shutting_down() {
        blocked = delivery::run(req, &mut history, post).await?;
    }
    let mut pending = 0;
    let mut uncertain = 0;
    if let Some(reader) = history.reader() {
        for row in reader.totals(req.account.as_deref()).await? {
            pending += row.pending;
            uncertain += row.uncertain;
        }
    }
    println!("Total: {pending} pending, {uncertain} uncertain deliveries");
    // Mail that stays queued is expected after a download and in a preview.
    let undelivered = sends && !req.dry_run && pending > 0;
    let interrupted = shutdown::is_shutting_down();
    let ok = problems.is_empty() && blocked == 0 && uncertain == 0 && !undelivered;
    if !ok
        && !interrupted
        && let Some(mail) = alert
    {
        let rows = match history.reader() {
            Some(reader) => reader.outbox(req.account.as_deref()).await?,
            None => Vec::new(),
        };
        notify::send(mail, post, notify::summary(&problems, &rows)).await;
    }
    post.close().await;
    Ok(ok && !interrupted)
}

#[cfg(test)]
mod tests;

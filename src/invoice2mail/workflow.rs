use anyhow::Result;

use super::config::Config;
use super::download::{self, Download};
use super::mail::{Mailer, Post};
use super::state::{History, Reader, Writer};
use super::{Command, Request, delivery};
use crate::shutdown;
use crate::sources::SourceError;

pub(super) async fn run(req: &Request) -> Result<bool> {
    let mut post = req.config.mail.as_ref().map(Mailer::new);
    run_with(
        req,
        async |job, history| download::portal(req.dry_run, job, history).await,
        &mut post,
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

/// Downloads first, then delivers, under one writer lock.
pub(super) async fn run_with(
    req: &Request,
    visit: impl AsyncFnMut(&mut Download<'_>, &mut History) -> Result<Result<()>, SourceError>,
    post: &mut impl Post,
) -> Result<bool> {
    let downloads = matches!(req.command, Command::Run | Command::Download);
    let sends = matches!(req.command, Command::Run | Command::Send);
    let mut history = open(&req.config, req.dry_run, downloads).await?;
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
    Ok(problems.is_empty()
        && blocked == 0
        && uncertain == 0
        && !undelivered
        && !shutdown::is_shutting_down())
}

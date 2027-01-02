//! Commands that forget something. Each one asks first.

use std::path::PathBuf;

use anyhow::{Context, Result};
use chrono::Local;

use super::config::Config;
use super::state::{Locked, Reader, Writer};
use super::{Request, archive};
use crate::credentials;
use crate::keystore::{Key, Native, Store};
use crate::prompt::{Prompt, Question, Topic};
use crate::reason::{Code, Reason};

async fn confirmed(user: Option<&dyn Prompt>, topic: Topic<'_>, text: String) -> Result<bool> {
    let user = user.ok_or_else(|| {
        Reason::new(
            Code::ConfirmationRequired,
            "Confirmation required. Use a terminal.",
        )
    })?;
    user.confirm(&Question { topic, text }).await
}

/// Removes the saved passwords of one account, or of the mail server if there
/// is no name. Returns false if the user declined.
pub(super) async fn forget(
    req: &Request,
    account: Option<&str>,
    user: Option<&dyn Prompt>,
) -> Result<bool> {
    let store = Native {
        unattended: user.is_none(),
    };
    forget_with(req, account, user, &store).await
}

async fn forget_with(
    req: &Request,
    account: Option<&str>,
    user: Option<&dyn Prompt>,
    store: &impl Store,
) -> Result<bool> {
    let text = match account {
        Some(name) => format!(
            "Forget the saved password of account \"{name}\"? The next run asks for it again and O2 may send another SMS."
        ),
        None => "Forget the saved mail password? The next delivery asks for it again.".into(),
    };
    if !confirmed(user, Topic::Forget { account }, text).await? {
        return Ok(false);
    }
    match account {
        Some(name) => {
            let mut accounts = req.config.accounts.iter();
            let account = accounts
                .find(|a| a.name == name)
                .context("Unknown account")?;
            let login = credentials::Account {
                kind: account.provider,
                name: &account.name,
                username: &account.username,
            };
            login.forget(store)?;
        }
        None => {
            let mail = req.config.mail.as_ref().context("Missing [mail] section")?;
            store.remove(&Key::smtp(&mail.host, mail.port, &mail.username))?;
        }
    }
    Ok(true)
}

/// Moves the database aside. Returns nothing if the user declined.
pub(super) async fn reset(req: &Request, user: Option<&dyn Prompt>) -> Result<Option<PathBuf>> {
    let locked = Locked::existing(&req.config.state)?;
    let text = "Start from scratch? The program forgets which invoices it has already sent, so \
                that they can reach the recipient a second time. The PDFs stay, and the database \
                is kept as a backup."
        .into();
    if !confirmed(user, Topic::Reset, text).await? {
        return Ok(None);
    }
    let name = format!("backup-{}", Local::now().format("%Y%m%d-%H%M%S"));
    locked.move_aside(&name).await.map(Some)
}

pub struct Discarded {
    /// PDFs of the trial that were deleted.
    pub deleted: usize,
    /// Files that were changed since the trial and therefore stay.
    pub kept: usize,
}

/// Deletes the database and the PDFs of a trial. Returns nothing if the user
/// declined.
pub(super) async fn discard_trial(
    req: &Request,
    user: Option<&dyn Prompt>,
) -> Result<Option<Discarded>> {
    let config = &req.config;
    let refuse = |text: &str| Reason::new(Code::NotATrial, text);
    if !config.trial {
        return Err(refuse("This configuration is not marked with trial = true").into());
    }
    let (paths, _) = Config::locate(None)?;
    let same = |a: &PathBuf, b: &PathBuf| match (a.canonicalize(), b.canonicalize()) {
        (Ok(a), Ok(b)) => a == b,
        _ => a == b,
    };
    if same(&config.state, &paths.state) {
        return Err(refuse("A trial needs a database of its own").into());
    }
    let locked = Locked::existing(&config.state)?;
    let mut reader = Reader::open(&config.state).await?;
    let rows = reader.list(None).await?;
    reader.close().await?;
    let text = format!(
        "Discard the trial with {} invoices? Its database and PDFs are deleted.",
        rows.len()
    );
    if !confirmed(
        user,
        Topic::DiscardTrial {
            invoices: rows.len(),
        },
        text,
    )
    .await?
    {
        return Ok(None);
    }
    let mut result = Discarded {
        deleted: 0,
        kept: 0,
    };
    // The database goes last, so that an interrupted attempt can be repeated.
    for row in rows {
        match archive::remove(&config.archive, &row.relative_path, &row.sha256)? {
            archive::Removal::Deleted => result.deleted += 1,
            archive::Removal::Changed => result.kept += 1,
            archive::Removal::Missing => (),
        }
    }
    locked.delete()?;
    Ok(Some(result))
}

/// Applies pending migrations. Opening the writer does all the work.
pub(super) async fn update_database(req: &Request) -> Result<()> {
    Writer::existing(&req.config.state, &req.config.archive).await?;
    Ok(())
}

#[cfg(test)]
mod tests;

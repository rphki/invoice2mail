//! Tests parts of the configuration. Checks change no invoice and send no mail.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result, ensure};
use chrono::{Local, NaiveDate};

use super::Request;
use super::archive::{self, Publication};
use super::config::{self, Account, Mail};
use super::mail::{Mailer, Post};
use crate::credentials::{self, Mode};
use crate::prompt::Prompt;
use crate::reason::{Code, Reason};
use crate::sources::{Invoice, SourceError};

pub struct AccountCheck {
    pub since: NaiveDate,
    /// What the portal offers from that date on, oldest first.
    pub invoices: Vec<Invoice>,
    pub problems: Vec<Reason>,
}

pub struct FolderCheck {
    pub path: PathBuf,
    pub exists: bool,
    /// A new archive needs an empty folder.
    pub empty: bool,
}

/// Asks the app for settings that are not saved yet.
async fn draft(user: Option<&dyn Prompt>) -> Result<serde_json::Value> {
    user.context("--draft requires --json")?.settings().await
}

/// Signs in and lists invoices. A verified password is saved as in a run.
pub(super) async fn account(
    req: &Request,
    name: &str,
    unsaved: bool,
    user: Option<&dyn Prompt>,
) -> Result<AccountCheck> {
    let entered;
    let account: &Account = if unsaved {
        entered = config::draft_account(name, draft(user).await?)?;
        &entered
    } else {
        let mut accounts = req.config.accounts.iter();
        accounts
            .find(|a| a.name == name)
            .context("Unknown account")?
    };
    let login = credentials::Account {
        kind: account.provider,
        name: &account.name,
        username: &account.username,
    };
    let listing = login
        .run(Mode::Normal, user, async |mut source| {
            source.list_invoices(Some(account.since)).await
        })
        .await
        .map_err(|error: SourceError| error.reason())?;
    let (mut invoices, problems) = listing.into_parts();
    invoices.retain(|invoice| invoice.issued_on >= account.since);
    invoices
        .sort_by(|a, b| (a.issued_on, &a.invoice_number).cmp(&(b.issued_on, &b.invoice_number)));
    Ok(AccountCheck {
        since: account.since,
        invoices,
        problems,
    })
}

/// Connects and signs in. A verified password is saved as in a run.
pub(super) async fn mail(req: &Request, unsaved: bool, user: Option<&dyn Prompt>) -> Result<()> {
    let entered;
    let mail: &Mail = if unsaved {
        entered = config::draft_mail(draft(user).await?)?;
        &entered
    } else {
        req.config.mail.as_ref().context("Missing [mail] section")?
    };
    let mut post = Mailer::new(mail, user);
    post.ready()
        .await
        .map_err(|error| Reason::of(&error, Code::MailServerFailed))?;
    post.close().await;
    Ok(())
}

/// Stores a small PDF the way a run does, in a folder of its own that is removed
/// again. For a folder that does not exist yet, its closest parent is tested.
pub(super) fn folder(path: &Path) -> Result<FolderCheck> {
    let path = config::folder(path)?;
    let failed = |text: &str| Reason::new(Code::ArchiveFailed, text);
    let exists = match path.symlink_metadata() {
        Ok(meta) if meta.is_symlink() => {
            return Err(failed("The folder is a link. Choose the folder it points to.").into());
        }
        Ok(meta) if !meta.is_dir() => return Err(failed("This is not a folder").into()),
        Ok(_) => true,
        Err(_) => false,
    };
    let parent = path
        .ancestors()
        .find(|p| p.is_dir())
        .ok_or_else(|| failed("No such folder"))?;
    let empty = !exists
        || std::fs::read_dir(&path)
            .map_err(|_| failed("Cannot read this folder"))?
            .next()
            .is_none();
    let root = parent.join(format!("invoice2mail-check-{:016x}", rand::random::<u64>()));
    // Only a folder that did not exist before may be removed afterwards.
    std::fs::create_dir(&root).map_err(|_| failed("Cannot write to this folder"))?;
    let stored = store(&root);
    let removed = std::fs::remove_dir_all(&root);
    stored.map_err(|_| failed("PDFs cannot be stored reliably in this folder"))?;
    removed.map_err(|_| failed("Cannot remove the test file from this folder"))?;
    Ok(FolderCheck {
        path,
        exists,
        empty,
    })
}

fn store(root: &Path) -> Result<()> {
    const PDF: &[u8] = b"%PDF-1.7\ninvoice2mail folder check\n%%EOF";
    let name = archive::relative_path(Local::now().date_naive(), "check", "1")?;
    let Publication::Created(hash) = archive::publish(root, &name, PDF)? else {
        anyhow::bail!("unexpected file");
    };
    ensure!(archive::verified_bytes(root, &name, &hash)? == PDF);
    ensure!(matches!(
        archive::publish(root, &name, PDF)?,
        Publication::Identical(_)
    ));
    Ok(())
}

#[cfg(test)]
mod tests;

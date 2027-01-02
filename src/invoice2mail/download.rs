use std::collections::HashSet;
use std::path::Path;

use anyhow::{Context, Result};

use super::Request;
use super::archive::{self, Publication};
use super::config::Account;
use super::results::{AccountResult, Problem, Reporter, Update};
use super::state::{ArchiveRecord, Delivery, History};
use crate::credentials::{self, Mode};
use crate::prompt::Prompt;
use crate::reason::{Code, Reason};
use crate::shutdown;
use crate::sources::{Invoice, Source, SourceError};

pub struct Download<'a> {
    account: &'a Account,
    root: &'a Path,
    recipient: Option<&'a str>,
    progress: AccountResult,
    reporter: &'a mut Reporter,
    // A session retry repeats the listing. Do not retry completed or failed items.
    processed: HashSet<String>,
}

impl Download<'_> {
    #[cfg(test)]
    pub fn account(&self) -> &Account {
        self.account
    }

    fn problem(&mut self, reason: Reason) {
        self.progress.errors += 1;
        self.reporter.emit(Update::Problem(Problem {
            account: self.account.name.clone(),
            reason,
        }));
    }

    // Only portal errors can prompt a session retry. A state error is returned
    // to the outer loop so it stops before contacting another provider.
    pub async fn process(
        &mut self,
        source: &mut dyn Source,
        history: &mut History,
    ) -> Result<Result<()>, SourceError> {
        let listing = source.list_invoices(Some(self.account.since)).await?;
        let (mut invoices, issues) = listing.into_parts();
        for issue in issues {
            self.problem(issue);
        }
        invoices.sort_by(|a, b| {
            (a.issued_on, &a.invoice_number).cmp(&(b.issued_on, &b.invoice_number))
        });
        for invoice in invoices {
            if shutdown::is_shutting_down() {
                break;
            }
            if invoice.issued_on < self.account.since
                || !self.processed.insert(invoice.external_id.clone())
            {
                continue;
            }
            match self.item(source, history, &invoice).await {
                Ok(()) => (),
                Err(Failure::Item(code, text)) => self.problem(Reason::new(code, text)),
                Err(Failure::Session) => {
                    self.processed.remove(&invoice.external_id);
                    return Err(SourceError::InvalidSession);
                }
                Err(Failure::Database(error)) => return Ok(Err(error)),
            }
        }
        Ok(Ok(()))
    }

    async fn item(
        &mut self,
        source: &mut dyn Source,
        history: &mut History,
        invoice: &Invoice,
    ) -> Result<(), Failure> {
        let account = &self.account.name;
        let provider = self.account.provider;
        if let Some(reader) = history.reader()
            && let Some(row) = reader.find(account, provider, &invoice.external_id).await?
        {
            if !matches!(archive::exists(self.root, &row.relative_path), Ok(true)) {
                return Err(Failure::Item(
                    Code::PdfMissing,
                    "Registered PDF missing or inaccessible. Restore it from backup.",
                ));
            }
            self.progress.known += 1;
            return Ok(());
        }
        let path = archive::relative_path(invoice.issued_on, account, &invoice.invoice_number)
            .map_err(|_| Failure::Item(Code::ArchiveFailed, "Invalid invoice path"))?;
        if let Some(reader) = history.reader()
            && reader.owns_path(&path).await?
        {
            return Err(Failure::Item(
                Code::ArchiveConflict,
                "Archive path belongs to another invoice",
            ));
        }
        let existing = archive::exists(self.root, &path).map_err(|_| {
            Failure::Item(Code::ArchiveFailed, "Cannot safely inspect archive path")
        })?;
        let History::Write(writer) = history else {
            self.reporter.emit(Update::WouldArchive {
                account: account.clone(),
                issued_on: invoice.issued_on,
                existing,
            });
            self.progress.new += 1;
            return Ok(());
        };
        let bytes = match source.download_invoice(invoice).await {
            Ok(bytes) => bytes,
            Err(SourceError::InvalidSession) => return Err(Failure::Session),
            Err(_) if existing => {
                return Err(Failure::Item(
                    Code::DownloadFailed,
                    "Cannot verify existing PDF against provider copy",
                ));
            }
            Err(_) => {
                return Err(Failure::Item(
                    Code::DownloadFailed,
                    "Invoice download failed",
                ));
            }
        };
        let (hash, recovered) = match archive::publish(self.root, &path, &bytes) {
            Ok(Publication::Created(hash)) => (hash, false),
            Ok(Publication::Identical(hash)) => (hash, true),
            Ok(Publication::Conflict) => {
                return Err(Failure::Item(
                    Code::ArchiveConflict,
                    "Archive conflict. Existing PDF left untouched.",
                ));
            }
            Err(_) => {
                return Err(Failure::Item(
                    Code::ArchiveFailed,
                    "Cannot validate or archive PDF",
                ));
            }
        };
        let delivery = match self.recipient {
            None => Delivery::Disabled,
            Some(to) if recovered => Delivery::Recovered(to),
            Some(to) => Delivery::Queue(to),
        };
        writer
            .insert(ArchiveRecord {
                account,
                provider,
                external_id: &invoice.external_id,
                number: &invoice.invoice_number,
                issued_on: invoice.issued_on,
                relative_path: &path,
                sha256: &hash,
                delivery,
            })
            .await?;
        if recovered {
            self.progress.recovered += 1;
            if self.recipient.is_some() {
                self.reporter.emit(Update::Recovered {
                    account: account.clone(),
                });
            }
        } else {
            self.progress.new += 1;
            self.progress.queued += usize::from(self.recipient.is_some());
        }
        Ok(())
    }
}

enum Failure {
    Item(Code, &'static str),
    Session,
    Database(anyhow::Error),
}

impl From<anyhow::Error> for Failure {
    fn from(error: anyhow::Error) -> Self {
        Self::Database(error)
    }
}

pub(super) async fn portal(
    dry_run: bool,
    user: Option<&dyn Prompt>,
    download: &mut Download<'_>,
    history: &mut History,
) -> Result<Result<()>, SourceError> {
    let account = download.account;
    let login = credentials::Account {
        kind: account.provider,
        name: &account.name,
        username: &account.username,
    };
    login
        .run(Mode::for_run(dry_run), user, async |mut source| {
            download.process(source.as_mut(), history).await
        })
        .await
}

/// Visits every selected account. An error means that the state can no longer
/// be trusted and that no further external action may follow.
pub(super) async fn run(
    req: &Request,
    history: &mut History,
    mut visit: impl AsyncFnMut(&mut Download<'_>, &mut History) -> Result<Result<()>, SourceError>,
    reporter: &mut Reporter,
) -> Result<()> {
    let config = &req.config;
    for account in config
        .accounts
        .iter()
        .filter(|a| req.account.as_ref().is_none_or(|n| n == &a.name))
    {
        if shutdown::is_shutting_down() {
            break;
        }
        let recipient = config
            .mail
            .as_ref()
            .filter(|_| account.send_mail)
            .map(|mail| mail.to.as_str());
        let mut download = Download {
            account,
            root: &config.archive,
            recipient,
            progress: AccountResult {
                account: account.name.clone(),
                provider: account.provider.label(),
                ..Default::default()
            },
            reporter: &mut *reporter,
            processed: HashSet::new(),
        };
        match visit(&mut download, history).await {
            Ok(result) => {
                result.context("Cannot reliably update invoice state. Download stopped.")?
            }
            Err(e) => download.problem(e.reason()),
        }
        let progress = download.progress;
        reporter.emit(Update::Account(progress));
    }
    Ok(())
}

#[cfg(test)]
pub(super) mod tests;

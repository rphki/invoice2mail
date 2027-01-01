use std::collections::HashSet;
use std::path::Path;

use anyhow::{Context, Result};

use super::Request;
use super::archive::{self, Publication};
use super::config::Account;
use super::state::{ArchiveRecord, Delivery, Reader, Writer};
use crate::credentials::{self, Mode};
use crate::shutdown;
use crate::sources::{Invoice, Source, SourceError};

enum History {
    Preview(Option<Reader>),
    Write(Writer),
}

impl History {
    fn reader(&mut self) -> Option<&mut Reader> {
        match self {
            Self::Preview(reader) => reader.as_mut(),
            Self::Write(writer) => Some(writer.reader()),
        }
    }
}

#[derive(Default)]
struct Progress {
    known: usize,
    new: usize,
    recovered: usize,
    queued: usize,
    errors: usize,
    // A session retry repeats the listing. Do not retry completed or failed items.
    processed: HashSet<String>,
}

struct Download<'a> {
    account: &'a Account,
    root: &'a Path,
    recipient: Option<&'a str>,
    progress: Progress,
}

impl Download<'_> {
    fn problem(&mut self, reason: &str) {
        self.progress.errors += 1;
        eprintln!("[{}] {reason}", self.account.name);
    }

    // Only portal errors can prompt a session retry. A state error is returned
    // to the outer loop so it stops before contacting another provider.
    async fn process(
        &mut self,
        source: &mut dyn Source,
        history: &mut History,
    ) -> Result<Result<()>, SourceError> {
        let listing = source.list_invoices(Some(self.account.since)).await?;
        let (mut invoices, issues) = listing.report(&self.account.name);
        self.progress.errors += issues;
        invoices.sort_by(|a, b| {
            (a.issued_on, &a.invoice_number).cmp(&(b.issued_on, &b.invoice_number))
        });
        for invoice in invoices {
            if shutdown::is_shutting_down() {
                break;
            }
            if invoice.issued_on < self.account.since
                || !self.progress.processed.insert(invoice.external_id.clone())
            {
                continue;
            }
            match self.item(source, history, &invoice).await {
                Ok(()) => (),
                Err(Failure::Item(reason)) => self.problem(reason),
                Err(Failure::Session) => {
                    self.progress.processed.remove(&invoice.external_id);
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
                    "Registered PDF missing or inaccessible. Restore it from backup.",
                ));
            }
            self.progress.known += 1;
            return Ok(());
        }
        let path = archive::relative_path(invoice.issued_on, account, &invoice.invoice_number)
            .map_err(|_| Failure::Item("Invalid invoice path"))?;
        if let Some(reader) = history.reader()
            && reader.owns_path(&path).await?
        {
            return Err(Failure::Item("Archive path belongs to another invoice"));
        }
        let existing = archive::exists(self.root, &path)
            .map_err(|_| Failure::Item("Cannot safely inspect archive path"))?;
        let History::Write(writer) = history else {
            let action = if existing {
                "Would compare existing PDF"
            } else {
                "Would download PDF"
            };
            println!("[{account}] {action} for {}", invoice.issued_on);
            self.progress.new += 1;
            return Ok(());
        };
        let bytes = match source.download_invoice(invoice).await {
            Ok(bytes) => bytes,
            Err(SourceError::InvalidSession) => return Err(Failure::Session),
            Err(_) if existing => {
                return Err(Failure::Item(
                    "Cannot verify existing PDF against provider copy",
                ));
            }
            Err(_) => return Err(Failure::Item("Invoice download failed")),
        };
        let (hash, recovered) = match archive::publish(self.root, &path, &bytes) {
            Ok(Publication::Created(hash)) => (hash, false),
            Ok(Publication::Identical(hash)) => (hash, true),
            Ok(Publication::Conflict) => {
                return Err(Failure::Item(
                    "Archive conflict. Existing PDF left untouched.",
                ));
            }
            Err(_) => return Err(Failure::Item("Cannot validate or archive PDF")),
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
                eprintln!("[{account}] Existing PDF verified. Check uncertain delivery in outbox.");
            }
        } else {
            self.progress.new += 1;
            self.progress.queued += usize::from(self.recipient.is_some());
        }
        Ok(())
    }
}

enum Failure {
    Item(&'static str),
    Session,
    Database(anyhow::Error),
}

impl From<anyhow::Error> for Failure {
    fn from(error: anyhow::Error) -> Self {
        Self::Database(error)
    }
}

pub(super) async fn run(req: &Request) -> Result<bool> {
    run_with(req, async |download, history| {
        let account = download.account;
        let login = credentials::Account {
            kind: account.provider,
            name: &account.name,
            username: &account.username,
        };
        login
            .run(Mode::for_run(req.dry_run), async |mut source| {
                download.process(source.as_mut(), history).await
            })
            .await
    })
    .await
}

async fn run_with(
    req: &Request,
    mut visit: impl AsyncFnMut(&mut Download<'_>, &mut History) -> Result<Result<()>, SourceError>,
) -> Result<bool> {
    let config = &req.config;
    let mut history = if req.dry_run {
        History::Preview(Reader::preview(&config.state).await?)
    } else {
        History::Write(Writer::open(&config.state, &config.archive).await?)
    };
    let mut errors = 0;
    let mut count = 0;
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
            progress: Progress::default(),
        };
        match visit(&mut download, &mut history).await {
            Ok(result) => {
                result.context("Cannot reliably update invoice state. Download stopped.")?
            }
            Err(e) => download.problem(&e.to_string()),
        }
        let p = download.progress;
        let label = if req.dry_run { "planned" } else { "archived" };
        println!(
            "[{} / {}] {} {label}, {} known, {} recovered, {} queued, {} errors",
            account.name,
            account.provider.label(),
            p.new,
            p.known,
            p.recovered,
            p.queued,
            p.errors
        );
        errors += p.errors;
        count += 1;
    }
    let mut uncertain = 0;
    if let Some(reader) = history.reader() {
        for row in reader.totals(req.account.as_deref()).await? {
            uncertain += row.uncertain;
        }
    }
    println!(
        "Total: {count} accounts, {errors} errors, {uncertain} uncertain deliveries. No mail sent."
    );
    Ok(errors == 0 && uncertain == 0 && !shutdown::is_shutting_down())
}

#[cfg(test)]
mod tests;

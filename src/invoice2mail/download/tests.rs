use std::fs;
use std::path::PathBuf;

use async_trait::async_trait;
use chrono::NaiveDate;
use sqlx::{Connection, SqliteConnection, sqlite::SqliteConnectOptions};

use super::*;
use crate::invoice2mail::mail::Mailer;
use crate::invoice2mail::state::{Reader, Status, Writer};
use crate::invoice2mail::{Command, workflow};
use crate::sources::Listing;

const PDF: &[u8] = b"%PDF-1.7\nfixture\n%%EOF";

async fn run_with(
    req: &Request,
    visit: impl AsyncFnMut(&mut Download<'_>, &mut History) -> Result<Result<()>, SourceError>,
) -> Result<bool> {
    workflow::run_with(
        req,
        visit,
        &mut None::<Mailer>,
        Some(&crate::prompt::fake::Answers::new("", "")),
        Reporter::new(|_| ()),
    )
    .await
    .map(|result| result.success)
}

struct Fixture(PathBuf);
impl Fixture {
    fn new() -> Self {
        let path =
            std::env::temp_dir().join(format!("invoice2mail-download-{}", rand::random::<u128>()));
        fs::create_dir(&path).unwrap();
        Self(path)
    }

    fn request(&self) -> Request {
        let mut req = Request::parse([
            "invoice2mail",
            "download",
            "--config",
            "config.example.toml",
            "--account",
            "o2-work",
        ])
        .unwrap();
        req.config.archive = self.0.join("pdf");
        req.config.state = self.0.join("state.db");
        req
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap();
    }
}

pub(in crate::invoice2mail) fn invoice(date: &str, number: &str) -> Invoice {
    Invoice {
        issued_on: date.parse().unwrap(),
        invoice_number: number.into(),
        external_id: number.into(),
    }
}

#[derive(Default)]
pub(in crate::invoice2mail) struct Portal {
    pub items: Vec<Invoice>,
    pub downloads: Vec<String>,
}

impl Portal {
    async fn run(&mut self, req: &Request) -> Result<bool> {
        run_with(req, async |job, history| {
            assert_eq!(job.account.name, "o2-work");
            job.process(self, history).await
        })
        .await
    }
}

#[async_trait]
impl Source for Portal {
    async fn list_invoices(&mut self, since: Option<NaiveDate>) -> Result<Listing, SourceError> {
        assert!(since.is_some());
        Ok(Listing::fixture(self.items.clone()))
    }
    async fn download_invoice(&mut self, invoice: &Invoice) -> Result<Vec<u8>, SourceError> {
        self.downloads.push(invoice.external_id.clone());
        if invoice.external_id == "bad" {
            return Ok(b"<html>".to_vec());
        }
        Ok(PDF.to_vec())
    }
}

#[tokio::test]
async fn inclusive_order_repeat_late_arrival_and_missing_copy() -> Result<()> {
    let f = Fixture::new();
    let mut req = f.request();
    let mut portal = Portal {
        items: vec![
            invoice("2026-09-01", "4"),
            invoice("2026-06-30", "0"),
            invoice("2026-07-01", "002"),
            invoice("2026-07-01", "001"),
        ],
        ..Default::default()
    };
    assert!(portal.run(&req).await?);
    assert_eq!(portal.downloads, ["001", "002", "4"]);
    portal.downloads.clear();
    assert!(portal.run(&req).await?);
    assert!(portal.downloads.is_empty());
    portal.items.push(invoice("2026-08-01", "3"));
    assert!(portal.run(&req).await?);
    assert_eq!(portal.downloads, ["3"]);
    fs::remove_file(req.config.archive.join("2026/2026-07-01_o2-work_001.pdf"))?;
    assert!(!portal.run(&req).await?);
    assert_eq!(portal.downloads, ["3"]);
    let mut reader = Reader::open(&req.config.state).await?;
    assert_eq!(reader.outbox(None).await?.len(), 4);
    let before = fs::read(&req.config.state)?;
    for command in [
        Command::Status { list: false },
        Command::Status { list: true },
        Command::Outbox,
    ] {
        req.command = command;
        // Outstanding mail affects reports, even when the query succeeds.
        req.account = Some("o2-work".into());
        assert!(!req.execute(None).await?);
        req.account = Some("o2-personal".into());
        assert!(req.execute(None).await?);
    }
    assert_eq!(fs::read(&req.config.state)?, before);
    Ok(())
}

#[tokio::test]
async fn preview_never_downloads_or_writes() -> Result<()> {
    let f = Fixture::new();
    let mut req = f.request();
    req.dry_run = true;
    let mut portal = Portal {
        items: vec![invoice("2026-07-01", "1")],
        ..Default::default()
    };
    assert!(portal.run(&req).await?);
    assert!(portal.downloads.is_empty());
    assert_eq!(fs::read_dir(&f.0)?.count(), 0);
    Ok(())
}

#[tokio::test]
async fn individual_failures_and_path_collisions_leave_other_accounts_available() -> Result<()> {
    let f = Fixture::new();
    let mut req = f.request();
    req.account = None;
    let mut portal = Portal {
        items: ["a/b", "a_b", "bad", "ok"]
            .map(|n| invoice("2026-07-01", n))
            .into(),
        ..Default::default()
    };
    let result = run_with(&req, async |job, history| {
        if job.account.name == "vodafone-work" {
            return Err(SourceError::VerificationRequired);
        }
        job.process(&mut portal, history).await
    })
    .await?;
    assert!(!result);
    assert_eq!(portal.downloads, ["a/b", "bad", "ok", "a/b", "bad", "ok"]);
    let mut reader = Reader::open(&req.config.state).await?;
    assert_eq!(reader.outbox(None).await?.len(), 2);
    let personal = reader.list(Some("o2-personal")).await?;
    assert_eq!(personal.len(), 2);
    assert!(
        personal
            .iter()
            .all(|i| i.mail_status == Status::Disabled && i.recipient.is_none())
    );
    Ok(())
}

#[tokio::test]
async fn restored_files_require_verification_and_never_enter_the_send_queue() -> Result<()> {
    let f = Fixture::new();
    let mut req = f.request();
    drop(Writer::open(&req.config.state, &req.config.archive).await?);
    let year = req.config.archive.join("2026");
    fs::create_dir_all(&year)?;
    let conflict = year.join("2026-07-01_o2-work_2.pdf");
    fs::write(&conflict, b"different")?;
    fs::write(year.join("2026-07-01_o2-work_1.pdf"), PDF)?;
    let mut portal = Portal {
        items: vec![invoice("2026-07-01", "1"), invoice("2026-07-01", "2")],
        ..Default::default()
    };
    assert!(!portal.run(&req).await?);
    assert_eq!(fs::read(conflict)?, b"different");
    let mut reader = Reader::open(&req.config.state).await?;
    let rows = reader.list(None).await?;
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].mail_status, Status::Uncertain);
    assert_eq!(rows[0].attempts, 0);
    req.config.accounts[1].send_mail = false;
    fs::write(year.join("2026-07-01_o2-work_3.pdf"), PDF)?;
    portal.items = vec![invoice("2026-07-01", "3")];
    assert!(!portal.run(&req).await?);
    assert_eq!(reader.list(None).await?[1].mail_status, Status::Disabled);
    Ok(())
}

#[tokio::test]
async fn failed_registration_stops_before_another_external_action() -> Result<()> {
    let f = Fixture::new();
    let mut req = f.request();
    req.account = None;
    drop(Writer::open(&req.config.state, &req.config.archive).await?);
    let mut db =
        SqliteConnection::connect_with(&SqliteConnectOptions::new().filename(&req.config.state))
            .await?;
    sqlx::query(
        "CREATE TRIGGER fail BEFORE INSERT ON invoices BEGIN SELECT RAISE(ABORT,'fixture'); END",
    )
    .execute(&mut db)
    .await?;
    db.close().await?;
    let mut portal = Portal {
        items: vec![invoice("2026-07-01", "1"), invoice("2026-07-01", "2")],
        ..Default::default()
    };
    let mut accounts = 0;
    let result = run_with(&req, async |job, history| {
        accounts += 1;
        job.process(&mut portal, history).await
    })
    .await;
    assert!(result.is_err());
    assert_eq!(accounts, 1);
    assert_eq!(portal.downloads, ["1"]);
    Ok(())
}

use std::collections::VecDeque;
use std::fs;
use std::path::PathBuf;

use anyhow::anyhow;

use super::*;
use crate::invoice2mail::state::{ArchiveRecord, Delivery, Reader};
use crate::invoice2mail::{Command, archive::Publication, workflow};
use crate::prompt::fake::Answers;
use crate::sources::SourceError;

const PDF: &[u8] = b"%PDF-1.7\nfixture\n%%EOF";
const TO: &str = "receipts@example.org";

pub(in crate::invoice2mail) struct Fixture {
    pub root: PathBuf,
    pub req: Request,
}

impl Fixture {
    pub fn new(command: &str) -> Self {
        let root =
            std::env::temp_dir().join(format!("invoice2mail-delivery-{}", rand::random::<u128>()));
        fs::create_dir(&root).unwrap();
        let mut args = vec!["invoice2mail", "--config", "config.example.toml"];
        args.extend((!command.is_empty()).then_some(command));
        let mut req = Request::parse(args).unwrap();
        req.config.archive = root.join("pdf");
        req.config.state = root.join("state.db");
        Self { root, req }
    }

    /// Archives invoices of one account with the given issue dates.
    pub async fn archive(&self, account: &str, dates: &[&str], recovered: bool) -> Result<()> {
        let config = &self.req.config;
        let mut writer = Writer::open(&config.state, &config.archive).await?;
        for date in dates {
            let issued_on = date.parse()?;
            let number = date.replace('-', "");
            let path = archive::relative_path(issued_on, account, &number)?;
            let Publication::Created(hash) = archive::publish(&config.archive, &path, PDF)? else {
                panic!("duplicate fixture");
            };
            writer
                .insert(ArchiveRecord {
                    account,
                    provider: if account.starts_with("o2") {
                        SourceKind::O2
                    } else {
                        SourceKind::Vodafone
                    },
                    external_id: &number,
                    number: &number,
                    issued_on,
                    relative_path: &path,
                    sha256: &hash,
                    delivery: if recovered {
                        Delivery::Recovered(TO)
                    } else {
                        Delivery::Queue(TO)
                    },
                })
                .await?;
        }
        Ok(())
    }

    pub async fn rows(&self) -> Result<Vec<Invoice>> {
        let mut rows = Reader::open(&self.req.config.state)
            .await?
            .list(None)
            .await?;
        rows.sort_by_key(|row| row.id);
        Ok(rows)
    }

    async fn send(&self, post: &mut Outbox) -> Result<bool> {
        self.send_as(post, Some(&Answers::new("", ""))).await
    }

    async fn send_as(&self, post: &mut Outbox, user: Option<&dyn Prompt>) -> Result<bool> {
        workflow::run_with(&self.req, no_portal, post, user, quiet())
            .await
            .map(|result| result.success)
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.root).unwrap();
    }
}

fn quiet() -> Reporter {
    Reporter::new(|_| ())
}

async fn no_portal(
    _: &mut crate::invoice2mail::download::Download<'_>,
    _: &mut History,
) -> Result<Result<()>, SourceError> {
    panic!("send must not contact a provider")
}

/// Accepts everything once the scripted outcomes are used up.
#[derive(Default)]
pub(in crate::invoice2mail) struct Outbox {
    pub outcomes: VecDeque<Outcome>,
    pub unavailable: bool,
    pub limit: Option<usize>,
    pub connects: usize,
    pub sent: Vec<String>,
}

impl Outbox {
    pub fn with(outcomes: impl Into<VecDeque<Outcome>>) -> Self {
        Self {
            outcomes: outcomes.into(),
            ..Default::default()
        }
    }
}

impl Post for Outbox {
    async fn ready(&mut self) -> Result<usize> {
        self.connects += 1;
        if self.unavailable {
            return Err(anyhow!("Cannot connect"));
        }
        Ok(self.limit.unwrap_or(usize::MAX))
    }
    async fn submit(&mut self, message: &Encoded) -> Outcome {
        self.sent
            .push(String::from_utf8(message.bytes.clone()).unwrap());
        self.outcomes.pop_front().unwrap_or(Outcome::Accepted)
    }
}

#[tokio::test]
async fn attempt_each_pending_invoice_once_in_date_order() -> Result<()> {
    let f = Fixture::new("send");
    f.archive("o2-work", &["2026-09-01", "2026-07-01"], false)
        .await?;
    f.archive("vodafone-work", &["2026-08-01"], false).await?;
    let mut post = Outbox::with([Outcome::Accepted, Outcome::Rejected(552), Outcome::Unknown]);
    assert!(!f.send(&mut post).await?);
    assert_eq!(post.sent.len(), 3);
    for (message, number) in post.sent.iter().zip(["20260701", "20260801", "20260901"]) {
        assert!(message.contains(&format!("invoice {number} dated")));
        assert!(message.contains(&format!("_{number}.pdf\"")));
    }
    let rows = f.rows().await?;
    assert_eq!(rows[1].mail_status, Status::Sent);
    assert_eq!(rows[2].mail_status, Status::Pending);
    assert!(rows[2].last_error.as_ref().unwrap().contains("552"));
    assert_eq!(rows[0].mail_status, Status::Uncertain);
    assert!(rows.iter().all(|row| row.attempts == 1));

    // Only the definite failure is retried. The uncertain one still needs a decision.
    let mut post = Outbox::default();
    assert!(!f.send(&mut post).await?);
    assert_eq!(post.sent.len(), 1);
    assert!(post.sent[0].contains("20260801"));
    resolve(&f.req, rows[0].id, true).await?;
    assert!(f.send(&mut post).await?);
    assert_eq!(post.sent.len(), 1);
    Ok(())
}

#[tokio::test]
async fn local_problems_block_delivery_without_an_attempt() -> Result<()> {
    let mut f = Fixture::new("send");
    f.archive("o2-work", &["2026-07-01", "2026-08-01"], false)
        .await?;
    f.archive("vodafone-work", &["2026-07-01"], false).await?;
    f.archive("gone", &["2026-07-01"], false).await?;
    let archive = f.req.config.archive.join("2026");
    fs::write(archive.join("2026-07-01_o2-work_20260701.pdf"), b"changed")?;
    fs::remove_file(archive.join("2026-08-01_o2-work_20260801.pdf"))?;
    f.req.config.accounts[0].send_mail = false;
    let mut post = Outbox::default();
    assert!(!f.send_as(&mut post, None).await?);
    // Only the failure notification goes out.
    assert_eq!(post.sent.len(), 1);
    let rows = f.rows().await?;
    for (row, reason) in rows.iter().zip([
        "missing or changed",
        "missing or changed",
        "disabled",
        "not configured",
    ]) {
        assert_eq!(row.mail_status, Status::Pending);
        assert_eq!(row.attempts, 0);
        assert!(row.last_error.as_ref().unwrap().contains(reason));
    }
    f.req.config.accounts[0].send_mail = true;
    f.req.config.mail.as_mut().unwrap().to = "other@example.org".into();
    f.req.account = Some("vodafone-work".into());
    assert!(!f.send_as(&mut post, None).await?);
    assert_eq!(post.sent.len(), 2);
    assert!(
        post.sent
            .iter()
            .all(|m| m.contains("To: me@example.com\r\n"))
    );
    let row = f.rows().await?.remove(2);
    assert!(row.last_error.unwrap().contains("recipient changed"));
    assert_eq!(row.recipient.as_deref(), Some(TO));
    Ok(())
}

#[tokio::test]
async fn outages_and_oversized_messages_leave_the_queue_intact() -> Result<()> {
    let f = Fixture::new("send");
    f.archive("o2-work", &["2026-07-01", "2026-08-01"], false)
        .await?;
    let mut post = Outbox {
        unavailable: true,
        ..Default::default()
    };
    assert!(!f.send(&mut post).await?);
    // One failed connection is enough for the whole run.
    assert_eq!(post.connects, 1);
    for row in f.rows().await? {
        assert_eq!(row.last_error.as_deref(), Some("Cannot connect"));
        assert_eq!(row.attempts, 0);
    }
    let mut post = Outbox {
        limit: Some(100),
        ..Default::default()
    };
    assert!(!f.send(&mut post).await?);
    assert!(post.sent.is_empty());
    assert!(f.rows().await?.iter().all(|row| row.attempts == 0));
    Ok(())
}

#[tokio::test]
async fn preview_changes_nothing() -> Result<()> {
    let mut f = Fixture::new("send");
    f.req.dry_run = true;
    let mut post = Outbox::default();
    assert!(f.send(&mut post).await?);
    assert_eq!(fs::read_dir(&f.root)?.count(), 0);
    f.archive("o2-work", &["2026-07-01"], false).await?;
    let before = fs::read(&f.req.config.state)?;
    assert!(f.send(&mut post).await?);
    f.req.config.accounts[1].send_mail = false;
    assert!(!f.send(&mut post).await?);
    assert_eq!(post.connects, 0);
    assert_eq!(fs::read(&f.req.config.state)?, before);
    Ok(())
}

#[tokio::test]
async fn mail_commands_never_initialize_a_history() -> Result<()> {
    let f = Fixture::new("send");
    let mut post = Outbox::default();
    assert!(f.send(&mut post).await.is_err());
    assert!(resolve(&f.req, 1, true).await.is_err());
    assert!(
        resend_with(&f.req, 1, true, None, &mut post, quiet())
            .await
            .is_err()
    );
    assert_eq!(fs::read_dir(&f.root)?.count(), 0);
    Ok(())
}

#[tokio::test]
async fn recovered_invoices_support_both_decisions() -> Result<()> {
    let f = Fixture::new("send");
    f.archive("o2-work", &["2026-07-01", "2026-08-01"], true)
        .await?;
    let mut post = Outbox::default();
    assert!(!f.send(&mut post).await?);
    assert!(post.sent.is_empty());
    resolve(&f.req, 1, true).await?;
    resolve(&f.req, 2, false).await?;
    assert!(resolve(&f.req, 1, false).await.is_err());
    assert!(resolve(&f.req, 99, false).await.is_err());
    assert!(f.send(&mut post).await?);
    assert_eq!(post.sent.len(), 1);
    let rows = f.rows().await?;
    assert_eq!(rows[0].attempts, 0);
    assert!(rows.iter().all(|row| row.mail_status == Status::Sent));
    Ok(())
}

#[tokio::test]
async fn resend_processes_only_the_confirmed_invoice() -> Result<()> {
    let mut f = Fixture::new("send");
    f.archive("o2-work", &["2026-07-01"], false).await?;
    let mut post = Outbox::default();
    assert!(f.send(&mut post).await?);
    let sent_at = f.rows().await?[0].sent_at;
    f.archive("o2-work", &["2026-08-01"], false).await?;
    assert!(
        resend_with(&f.req, 2, true, None, &mut post, quiet())
            .await
            .is_err()
    );

    let mut user = Answers::new("", "");
    user.confirm = false;
    let declined = resend_with(&f.req, 1, false, Some(&user), &mut post, quiet()).await?;
    assert_eq!(declined, None);
    assert_eq!(
        *user.asked.lock().unwrap(),
        [format!("Send invoice 20260701 again to {TO}?")]
    );
    // Nobody can confirm an unattended resend.
    assert!(
        resend_with(&f.req, 1, false, None, &mut post, quiet())
            .await
            .is_err()
    );
    assert_eq!(f.rows().await?[0].mail_status, Status::Sent);

    f.req.config.accounts[1].send_mail = false;
    assert!(
        resend_with(&f.req, 1, true, None, &mut post, quiet())
            .await
            .is_err()
    );
    assert_eq!(f.rows().await?[0].mail_status, Status::Sent);
    f.req.config.accounts[1].send_mail = true;
    assert_eq!(post.sent.len(), 1);

    post.outcomes = [Outcome::Rejected(451)].into();
    user.confirm = true;
    let outcome = resend_with(&f.req, 1, false, Some(&user), &mut post, quiet()).await?;
    assert_eq!(outcome, Some(DeliveryOutcome::Rejected(451)));
    let rows = f.rows().await?;
    assert_eq!(rows[0].mail_status, Status::Pending);
    assert_eq!(rows[0].sent_at, sent_at);
    assert_eq!(rows[1].attempts, 0);
    assert_eq!(post.sent.len(), 2);
    Ok(())
}

#[tokio::test]
async fn a_failed_state_update_stops_sending_and_becomes_uncertain() -> Result<()> {
    use sqlx::{Connection, SqliteConnection, sqlite::SqliteConnectOptions};
    let f = Fixture::new("send");
    f.archive("o2-work", &["2026-07-01", "2026-08-01"], false)
        .await?;
    let options = SqliteConnectOptions::new().filename(&f.req.config.state);
    let mut db = SqliteConnection::connect_with(&options).await?;
    sqlx::query(
        "CREATE TRIGGER fail BEFORE UPDATE ON invoices WHEN new.mail_status='sent'
         BEGIN SELECT RAISE(ABORT,'fixture'); END",
    )
    .execute(&mut db)
    .await?;
    let mut post = Outbox::default();
    assert!(f.send(&mut post).await.is_err());
    assert_eq!(post.sent.len(), 1);
    sqlx::query("DROP TRIGGER fail").execute(&mut db).await?;
    db.close().await?;
    assert!(!f.send(&mut post).await?);
    assert_eq!(post.sent.len(), 2);
    assert_eq!(f.rows().await?[0].mail_status, Status::Uncertain);
    Ok(())
}

#[test]
fn resend_requires_an_explicit_decision() {
    let req = Request::parse([
        "invoice2mail",
        "resend",
        "7",
        "--yes",
        "--config",
        "config.example.toml",
    ])
    .unwrap();
    assert_eq!(req.command, Command::Resend { id: 7, yes: true });
}

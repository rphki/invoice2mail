use super::*;
use std::path::PathBuf;
use std::process::Command;

struct Fixture {
    root: PathBuf,
    db: PathBuf,
    archive: PathBuf,
}

impl Fixture {
    fn new() -> Self {
        let root =
            std::env::temp_dir().join(format!("invoice2mail-state-{}", rand::random::<u64>()));
        fs::create_dir(&root).unwrap();
        Self {
            db: root.join("state.db"),
            archive: root.join("archive"),
            root,
        }
    }

    async fn writer(&self) -> Result<Writer> {
        Writer::open(&self.db, &self.archive).await
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.root).unwrap();
    }
}

const TO: &str = "invoices@example.org";
const HASH: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

fn invoice<'a>(account: &'a str, number: &'a str, path: &'a str) -> ArchiveRecord<'a> {
    ArchiveRecord {
        account,
        provider: SourceKind::O2,
        external_id: number,
        number,
        issued_on: NaiveDate::from_ymd_opt(2026, 1, 1).unwrap(),
        relative_path: path,
        sha256: HASH,
        delivery: Delivery::Queue(TO),
    }
}

#[tokio::test]
async fn identity_path_and_recipient_are_fixed_at_archive_time() -> Result<()> {
    let f = Fixture::new();
    let mut writer = f.writer().await?;
    let id = writer.insert(invoice("work", "001", "2026/a.pdf")).await?;
    assert!(
        writer
            .insert(invoice("work", "001", "2026/b.pdf"))
            .await
            .is_err()
    );
    assert!(
        writer
            .insert(invoice("work", "002", "2026/a.pdf"))
            .await
            .is_err()
    );
    assert!(
        writer
            .insert(invoice("work", "003", "../bad.pdf"))
            .await
            .is_err()
    );
    assert!(
        writer
            .insert(ArchiveRecord {
                sha256: &"g".repeat(64),
                ..invoice("work", "004", "b.pdf")
            })
            .await
            .is_err()
    );
    let private = writer
        .insert(ArchiveRecord {
            delivery: Delivery::Disabled,
            ..invoice("home", "001", "2026/b.pdf")
        })
        .await?;
    writer
        .insert(ArchiveRecord {
            provider: SourceKind::Vodafone,
            ..invoice("work", "001", "2026/c.pdf")
        })
        .await?;
    assert!(writer.transition(private, Event::Start).await.is_err());
    assert!(writer.transition(private, Event::Resend).await.is_err());
    let mut reader = Reader::open(&f.db).await?;
    let row = reader.find("work", SourceKind::O2, "001").await?.unwrap();
    assert_eq!(row.id, id);
    assert_eq!(row.account, "work");
    assert_eq!(row.provider, "o2");
    assert_eq!(row.external_id, "001");
    assert_eq!(row.number, "001");
    assert_eq!(row.relative_path, "2026/a.pdf");
    assert_eq!(row.sha256, HASH);
    assert!(row.archived_at <= Utc::now());
    assert_eq!(row.recipient.as_deref(), Some(TO));
    let local = reader.list(Some("home")).await?;
    assert_eq!(local[0].mail_status, Status::Disabled);
    assert!(local[0].recipient.is_none());
    assert_eq!(reader.list(None).await?.len(), 3);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(fs::metadata(&f.db)?.permissions().mode() & 0o077, 0);
    }
    Ok(())
}

#[tokio::test]
async fn transitions_preserve_attempt_history_and_require_the_expected_state() -> Result<()> {
    let f = Fixture::new();
    let mut w = f.writer().await?;
    let id = w.insert(invoice("work", "1", "1.pdf")).await?;
    assert!(w.transition(id + 1, Event::Start).await.is_err());
    assert!(w.transition(id, Event::Accepted).await.is_err());
    w.transition(id, Event::Blocked("fixture")).await?;
    let row = w.reader().outbox(None).await?.remove(0);
    assert_eq!(row.attempts, 0);
    assert!(row.last_error.is_some());
    w.transition(id, Event::Start).await?;
    assert!(w.transition(id, Event::Start).await.is_err());
    w.transition(id, Event::Rejected(550)).await?;
    w.transition(id, Event::Start).await?;
    w.transition(id, Event::UnknownOutcome).await?;
    assert!(w.transition(id, Event::Start).await.is_err());
    let row = w.reader().outbox(None).await?.remove(0);
    assert_eq!(row.attempts, 2);
    assert!(row.last_attempt_at.is_some());
    w.transition(id, Event::ConfirmSent).await?;
    let sent = w.reader().list(None).await?.remove(0);
    assert_eq!(sent.sent_at, row.last_attempt_at);
    assert!(sent.last_error.is_none());
    w.transition(id, Event::Resend).await?;
    assert_eq!(w.reader().outbox(None).await?[0].sent_at, sent.sent_at);
    w.transition(id, Event::Start).await?;
    w.transition(id, Event::Accepted).await?;
    let row = w.reader().list(None).await?.remove(0);
    assert_eq!(row.mail_status, Status::Sent);
    assert_eq!(row.attempts, 3);
    assert!(row.sent_at.is_some());
    assert!(w.reader().outbox(None).await?.is_empty());

    // Discarding needs a queued invoice and changes all of them or none.
    let other = w.insert(invoice("work", "2", "2.pdf")).await?;
    assert!(w.discard(&[other, id]).await.is_err());
    assert_eq!(w.reader().outbox(None).await?.len(), 1);
    w.transition(id, Event::Resend).await?;
    w.discard(&[other, id]).await?;
    let row = w.reader().get(id).await?;
    assert_eq!(row.mail_status, Status::Disabled);
    assert!(row.recipient.is_none() && row.sent_at.is_some());
    assert_eq!(row.attempts, 3);
    assert!(w.transition(id, Event::Retry).await.is_err());
    Ok(())
}

#[tokio::test]
async fn readers_leave_sending_untouched_until_next_writer_recovers_it() -> Result<()> {
    let f = Fixture::new();
    let mut w = f.writer().await?;
    let id = w.insert(invoice("removed", "2", "2.pdf")).await?;
    w.transition(id, Event::Start).await?;
    let early = NaiveDate::from_ymd_opt(2025, 12, 31).unwrap();
    w.insert(ArchiveRecord {
        issued_on: early,
        ..invoice("removed", "1", "1.pdf")
    })
    .await?;
    let orphan = w
        .insert(ArchiveRecord {
            delivery: Delivery::Recovered(TO),
            ..invoice("other", "1", "3.pdf")
        })
        .await?;
    drop(w);
    let bytes = fs::read(&f.db)?;
    let mut preview = Reader::preview(&f.db).await?.unwrap();
    assert_eq!(preview.totals(Some("removed")).await?[0].sending, 1);
    assert!(
        sqlx::query("DELETE FROM invoices")
            .execute(&mut preview.db)
            .await
            .is_err()
    );
    assert_eq!(fs::read(&f.db)?, bytes);
    let mut w = f.writer().await?;
    let totals = preview.totals(None).await?;
    assert_eq!(totals.len(), 2);
    assert_eq!(
        totals[1],
        Totals {
            account: "removed".into(),
            latest: NaiveDate::from_ymd_opt(2026, 1, 1).unwrap(),
            archived: 2,
            disabled: 0,
            pending: 1,
            sending: 0,
            uncertain: 1,
            sent: 0
        }
    );
    let queue = preview.outbox(Some("removed")).await?;
    assert_eq!(queue.len(), 2);
    assert_eq!(queue[0].issued_on, early);
    assert_eq!(queue[1].id, id);
    assert_eq!(queue[1].mail_status, Status::Uncertain);
    assert_eq!(queue[1].attempts, 1);
    assert_eq!(preview.outbox(None).await?.len(), 3);
    w.transition(id, Event::Retry).await?;
    w.transition(orphan, Event::ConfirmSent).await?;
    let confirmed = preview.list(Some("other")).await?.remove(0);
    assert_eq!(confirmed.attempts, 0);
    assert!(confirmed.sent_at.is_some());
    Ok(())
}

#[tokio::test]
async fn missing_history_blocks_initialization_beside_an_archive() -> Result<()> {
    let f = Fixture::new();
    fs::create_dir(&f.archive)?;
    fs::write(f.archive.join("existing.pdf"), b"fixture")?;
    assert!(Reader::preview(&f.db).await?.is_none());
    assert!(Reader::open(&f.db).await.is_err());
    assert_eq!(fs::read_dir(&f.root)?.count(), 1);
    assert!(
        f.writer()
            .await
            .err()
            .unwrap()
            .to_string()
            .contains("Restore")
    );
    assert!(!f.db.exists());
    fs::write(&f.db, [])?;
    assert!(f.writer().await.is_err());
    assert_eq!(fs::metadata(&f.db)?.len(), 0);
    Ok(())
}

#[tokio::test]
async fn legacy_database_is_never_migrated() -> Result<()> {
    let f = Fixture::new();
    let options = SqliteConnectOptions::new()
        .filename(&f.db)
        .create_if_missing(true);
    let mut db = SqliteConnection::connect_with(&options).await?;
    sqlx::query("CREATE TABLE uploaded_invoices (source_id TEXT, external_id TEXT)")
        .execute(&mut db)
        .await?;
    db.close().await?;
    let before = fs::read(&f.db)?;
    assert!(Reader::open(&f.db).await.is_err());
    assert!(
        f.writer()
            .await
            .err()
            .unwrap()
            .to_string()
            .contains("Papermill")
    );
    assert_eq!(fs::read(&f.db)?, before);
    Ok(())
}

#[tokio::test]
async fn writer_lock_survives_contention_and_releases_on_process_exit() -> Result<()> {
    const CHILD: &str = "INVOICE2MAIL_TEST_LOCK_DIR";
    if let Some(root) = std::env::var_os(CHILD) {
        let root = PathBuf::from(root);
        let writer = Writer::open(&root.join("state.db"), &root.join("archive")).await?;
        // Simulate process exit without running the writer destructor.
        std::mem::forget(writer);
        return Ok(());
    }
    let f = Fixture::new();
    let w = f.writer().await?;
    let child = || {
        Command::new(std::env::current_exe().unwrap())
        .args(["--exact","invoice2mail::state::tests::writer_lock_survives_contention_and_releases_on_process_exit"])
        .env(CHILD,&f.root).output().unwrap()
    };
    assert!(f.writer().await.is_err());
    let blocked = child();
    assert!(!blocked.status.success());
    assert!(String::from_utf8_lossy(&blocked.stdout).contains("Cannot acquire state lock"));
    drop(w);
    assert!(child().status.success());
    f.writer().await?;
    Ok(())
}

#[tokio::test]
async fn state_inside_empty_archive_does_not_count_as_history() -> Result<()> {
    let f = Fixture::new();
    let db = f.archive.join("state.db");
    let writer = Writer::open(&db, &f.archive).await?;
    #[cfg(unix)]
    {
        let alias = f.root.join("alias.db");
        std::os::unix::fs::symlink(&db, &alias)?;
        assert!(Writer::open(&alias, &f.archive).await.is_err());
    }
    drop(writer);
    Reader::open(&db).await?;
    Ok(())
}

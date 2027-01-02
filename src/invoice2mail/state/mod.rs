use std::fs::{self, File, OpenOptions};
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail, ensure};
use chrono::{DateTime, NaiveDate, SecondsFormat, Utc};
use sqlx::migrate::Migrator;
use sqlx::sqlite::SqliteConnectOptions;
use sqlx::{Connection, SqliteConnection};

use crate::reason::{Code, Reason};
use crate::sources::SourceKind;

#[cfg(test)]
mod tests;

static MIGRATIONS: Migrator = sqlx::migrate!("./migrations-invoice2mail");

pub struct Reader {
    db: SqliteConnection,
}

pub struct Writer {
    reader: Reader,
    // Keep the sidecar in place. Unlinking it would let another process lock a new inode.
    _lock: File,
}

/// The invoice history for one command. Both phases of a run share it.
pub enum History {
    Preview(Option<Reader>),
    Write(Writer),
}

impl History {
    pub fn reader(&mut self) -> Option<&mut Reader> {
        match self {
            Self::Preview(reader) => reader.as_mut(),
            Self::Write(writer) => Some(writer.reader()),
        }
    }
}

#[derive(sqlx::Type, Debug, PartialEq, Eq, strum::Display)]
#[strum(serialize_all = "lowercase")]
#[sqlx(rename_all = "lowercase")]
pub enum Status {
    Disabled,
    Pending,
    Sending,
    Uncertain,
    Sent,
}

#[derive(sqlx::FromRow)]
#[cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "The full row includes fields that only the tests read"
    )
)]
pub struct Invoice {
    pub id: i64,
    pub account: String,
    pub provider: String,
    pub external_id: String,
    pub number: String,
    pub issued_on: NaiveDate,
    pub relative_path: String,
    pub sha256: String,
    pub archived_at: DateTime<Utc>,
    pub recipient: Option<String>,
    pub mail_status: Status,
    pub attempts: i64,
    pub last_attempt_at: Option<DateTime<Utc>>,
    pub sent_at: Option<DateTime<Utc>>,
    pub last_error: Option<String>,
}

impl Invoice {
    /// Whether the mail waits for a delivery or a decision.
    pub fn outstanding(&self) -> bool {
        matches!(self.mail_status, Status::Pending | Status::Uncertain)
    }
}

#[derive(sqlx::Type, Debug, Clone, Copy, PartialEq, Eq, strum::Display)]
#[strum(serialize_all = "lowercase")]
#[sqlx(rename_all = "lowercase")]
pub enum RunOutcome {
    Running,
    Success,
    Problems,
    Interrupted,
    Failed,
}

#[derive(sqlx::FromRow, Debug)]
pub struct Run {
    pub id: i64,
    pub command: String,
    pub account: Option<String>,
    pub unattended: bool,
    pub started_at: DateTime<Utc>,
    pub finished_at: Option<DateTime<Utc>>,
    pub outcome: RunOutcome,
    /// A serialized `RunResult`.
    pub details: String,
}

#[derive(sqlx::FromRow, Debug, PartialEq, Eq)]
pub struct Totals {
    pub account: String,
    pub latest: NaiveDate,
    pub archived: i64,
    pub disabled: i64,
    pub pending: i64,
    pub sending: i64,
    pub uncertain: i64,
    pub sent: i64,
}

async fn inspect(db: &mut SqliteConnection) -> Result<bool> {
    let tables: Vec<String> = sqlx::query_scalar(
        "SELECT lower(name) FROM sqlite_schema WHERE type='table' AND name NOT GLOB 'sqlite_*'",
    )
    .fetch_all(db)
    .await?;
    ensure!(
        !tables.iter().any(|t| t == "uploaded_invoices"),
        "Papermill database detected. Choose a fresh invoice2mail state path. Delivery records cannot be migrated."
    );
    ensure!(
        tables
            .iter()
            .all(|t| matches!(t.as_str(), "invoices" | "runs" | "_sqlx_migrations")),
        "Unrecognized state database. Choose a fresh invoice2mail state path."
    );
    let invoices = tables.iter().any(|t| t == "invoices");
    ensure!(
        !invoices || tables.iter().any(|t| t == "_sqlx_migrations"),
        "Unrecognized invoice schema"
    );
    Ok(invoices)
}

fn require(path: &Path) -> Result<()> {
    ensure!(
        path.try_exists()?,
        Reason::new(
            Code::HistoryMissing,
            "Missing state database. Run download for a new archive or restore the matching database."
        )
    );
    Ok(())
}

impl Reader {
    pub async fn open(path: &Path) -> Result<Self> {
        require(path)?;
        let options = SqliteConnectOptions::new().filename(path).read_only(true);
        let mut db = SqliteConnection::connect_with(&options).await?;
        ensure!(inspect(&mut db).await?, "Missing invoice2mail schema");
        // Running the migrator, even for validation, would attempt DDL.
        let applied: Vec<(i64, Vec<u8>, bool)> = sqlx::query_as(
            "SELECT version, checksum, success FROM _sqlx_migrations ORDER BY version",
        )
        .fetch_all(&mut db)
        .await?;
        ensure!(
            applied
                .iter()
                .map(|(v, c, ok)| (*v, c.as_slice(), *ok))
                .eq(MIGRATIONS
                    .iter()
                    .map(|m| (m.version, m.checksum.as_ref(), true))),
            "The database belongs to another version of invoice2mail. Run download or send once to update an older one."
        );
        Ok(Self { db })
    }

    pub async fn preview(path: &Path) -> Result<Option<Self>> {
        if !path.try_exists()? {
            return Ok(None);
        }
        Self::open(path).await.map(Some)
    }

    pub async fn find(
        &mut self,
        account: &str,
        provider: SourceKind,
        external_id: &str,
    ) -> Result<Option<Invoice>> {
        Ok(sqlx::query_as(
            "SELECT * FROM invoices WHERE account=? AND provider=? AND external_id=?",
        )
        .bind(account)
        .bind(provider.name())
        .bind(external_id)
        .fetch_optional(&mut self.db)
        .await?)
    }

    pub async fn get(&mut self, id: i64) -> Result<Invoice> {
        sqlx::query_as("SELECT * FROM invoices WHERE id=?")
            .bind(id)
            .fetch_optional(&mut self.db)
            .await?
            .with_context(|| format!("No invoice with ID {id}"))
    }

    pub async fn owns_path(&mut self, path: &str) -> Result<bool> {
        Ok(
            sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM invoices WHERE relative_path=?)")
                .bind(path)
                .fetch_one(&mut self.db)
                .await?,
        )
    }

    pub async fn totals(&mut self, account: Option<&str>) -> Result<Vec<Totals>> {
        Ok(sqlx::query_as(
            "SELECT account, max(issued_on) AS latest, count(*) AS archived,
             sum(mail_status='disabled') AS disabled, sum(mail_status='pending') AS pending,
             sum(mail_status='sending') AS sending, sum(mail_status='uncertain') AS uncertain,
             sum(mail_status='sent') AS sent FROM invoices
             WHERE (?1 IS NULL OR account=?1) GROUP BY account ORDER BY account",
        )
        .bind(account)
        .fetch_all(&mut self.db)
        .await?)
    }

    pub async fn list(&mut self, account: Option<&str>) -> Result<Vec<Invoice>> {
        Ok(sqlx::query_as("SELECT * FROM invoices WHERE (?1 IS NULL OR account=?1) ORDER BY account, issued_on, id")
            .bind(account).fetch_all(&mut self.db).await?)
    }

    pub async fn last_run(&mut self) -> Result<Option<Run>> {
        Ok(
            sqlx::query_as("SELECT * FROM runs ORDER BY id DESC LIMIT 1")
                .fetch_optional(&mut self.db)
                .await?,
        )
    }

    /// Releases the file before it is deleted, which Windows requires.
    pub async fn close(self) -> Result<()> {
        Ok(self.db.close().await?)
    }

    /// The latest runs, newest first.
    pub async fn runs(&mut self, limit: u32) -> Result<Vec<Run>> {
        Ok(
            sqlx::query_as("SELECT * FROM runs ORDER BY id DESC LIMIT ?")
                .bind(limit)
                .fetch_all(&mut self.db)
                .await?,
        )
    }

    /// The latest `run` over all accounts that ended without a problem.
    pub async fn last_complete_run(&mut self) -> Result<Option<Run>> {
        Ok(sqlx::query_as(
            "SELECT * FROM runs WHERE command='run' AND account IS NULL AND outcome='success'
            ORDER BY id DESC LIMIT 1",
        )
        .fetch_optional(&mut self.db)
        .await?)
    }

    pub async fn outbox(&mut self, account: Option<&str>) -> Result<Vec<Invoice>> {
        Ok(sqlx::query_as(
            "SELECT * FROM invoices WHERE mail_status IN ('pending','uncertain')
            AND (?1 IS NULL OR account=?1) ORDER BY issued_on,id",
        )
        .bind(account)
        .fetch_all(&mut self.db)
        .await?)
    }
}

fn private_file(path: &Path, exclusive: bool) -> Result<File> {
    let mut options = OpenOptions::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    Ok(options
        .read(true)
        .write(true)
        .create(true)
        .create_new(exclusive)
        .open(path)?)
}

fn check_archive(archive: &Path, state: &Path, lock: &Path) -> Result<()> {
    if !archive.try_exists()? {
        return Ok(());
    }
    // The operator may have placed the state file inside the archive. Ignore
    // only our own files and empty directories. Never follow directory links.
    let mut dirs = vec![archive.canonicalize()?];
    while let Some(dir) = dirs.pop() {
        for entry in fs::read_dir(dir)? {
            let entry = entry?;
            let path = entry.path();
            if path == state || path == lock {
                continue;
            }
            if entry.file_type()?.is_dir() {
                dirs.push(path);
            } else {
                bail!(
                    "Archive is not empty but invoice history is missing. Restore the matching state database or choose a new archive."
                );
            }
        }
    }
    Ok(())
}

impl Writer {
    pub fn reader(&mut self) -> &mut Reader {
        &mut self.reader
    }

    /// Opens an existing history and never initializes a new one.
    pub async fn existing(path: &Path, archive: &Path) -> Result<Self> {
        require(path)?;
        Self::open(path, archive).await
    }

    pub async fn open(path: &Path, archive: &Path) -> Result<Self> {
        let Locked { path, lock } = Locked::acquire(path)?;
        let lock_path = path.with_added_extension("lock");
        let fresh = !path.try_exists()?;
        if fresh {
            check_archive(archive, &path, &lock_path)?;
            private_file(&path, true)?;
        }
        let options = SqliteConnectOptions::new().filename(&path);
        if !fresh {
            // Inspect legacy files before granting SQLite any write access.
            let mut probe =
                SqliteConnection::connect_with(&options.clone().read_only(true)).await?;
            if !inspect(&mut probe).await? {
                check_archive(archive, &path, &lock_path)?;
            }
            probe.close().await?;
        }
        let mut db = SqliteConnection::connect_with(&options).await?;
        MIGRATIONS.run(&mut db).await?;
        sqlx::query(
            "UPDATE invoices SET mail_status='uncertain', last_error='Interrupted delivery'
                     WHERE mail_status='sending'",
        )
        .execute(&mut db)
        .await?;
        sqlx::query("UPDATE runs SET outcome='interrupted' WHERE outcome='running'")
            .execute(&mut db)
            .await?;
        Ok(Self {
            reader: Reader { db },
            _lock: lock,
        })
    }
}

/// A database that no other writer can use, without opening it.
pub struct Locked {
    path: PathBuf,
    lock: File,
}

impl Locked {
    pub fn existing(path: &Path) -> Result<Self> {
        require(path)?;
        Self::acquire(path)
    }

    fn acquire(path: &Path) -> Result<Self> {
        let parent = path.parent().context("Missing database directory")?;
        let mut dirs = fs::DirBuilder::new();
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt;
            dirs.mode(0o700);
        }
        dirs.recursive(true).create(parent)?;
        // Resolve aliases before choosing the lock name. Never initialize
        // through a dangling symlink or use two names for a hard-linked file.
        let path = if path.try_exists()? {
            #[cfg(unix)]
            {
                use std::os::unix::fs::MetadataExt;
                ensure!(
                    path.metadata()?.nlink() == 1,
                    "Use a state database without hard links"
                );
            }
            path.canonicalize()?
        } else {
            parent
                .canonicalize()?
                .join(path.file_name().context("Missing database file name")?)
        };
        let lock_path = path.with_added_extension("lock");
        let lock = private_file(&lock_path, false)?;
        lock.try_lock().context(Reason::new(
            Code::Busy,
            "Cannot acquire state lock. Another invoice2mail writer may be running.",
        ))?;
        Ok(Self { path, lock })
    }

    /// Files that SQLite keeps next to the database after a crash.
    fn sidecar(path: &Path, suffix: &str) -> PathBuf {
        let mut name = path.as_os_str().to_owned();
        name.push(suffix);
        name.into()
    }

    /// Renames the database and returns its new path.
    pub async fn move_aside(self, extension: &str) -> Result<PathBuf> {
        let target = self.path.with_added_extension(extension);
        ensure!(!target.try_exists()?, "The backup already exists");
        // Opening it once merges the sidecars. A damaged database moves as it is.
        let options = SqliteConnectOptions::new().filename(&self.path);
        if let Ok(mut db) = SqliteConnection::connect_with(&options).await {
            let _ = sqlx::query("SELECT count(*) FROM sqlite_schema")
                .execute(&mut db)
                .await;
            let _ = db.close().await;
        }
        for suffix in ["-journal", "-wal", "-shm"] {
            let sidecar = Self::sidecar(&self.path, suffix);
            if sidecar.try_exists()? {
                fs::rename(sidecar, Self::sidecar(&target, suffix))?;
            }
        }
        fs::rename(&self.path, &target)?;
        Ok(target)
    }

    /// Deletes the database. Like after every command, the lock file stays.
    pub fn delete(self) -> Result<()> {
        for suffix in ["-journal", "-wal", "-shm"] {
            let sidecar = Self::sidecar(&self.path, suffix);
            if sidecar.try_exists()? {
                fs::remove_file(sidecar)?;
            }
        }
        Ok(fs::remove_file(&self.path)?)
    }
}

pub struct ArchiveRecord<'a> {
    pub account: &'a str,
    pub provider: SourceKind,
    pub external_id: &'a str,
    pub number: &'a str,
    pub issued_on: NaiveDate,
    pub relative_path: &'a str,
    pub sha256: &'a str,
    pub delivery: Delivery<'a>,
}

pub enum Delivery<'a> {
    Disabled,
    Queue(&'a str),
    Recovered(&'a str),
}

// Only sanitized diagnostics cross the persistence boundary. Never pass a
// server reply or message content.
pub enum Event<'a> {
    /// Nothing was submitted. This does not count as an attempt.
    Blocked(&'a str),
    Start,
    Accepted,
    /// The explicit SMTP reply code.
    Rejected(u16),
    UnknownOutcome,
    ConfirmSent,
    Retry,
    Resend,
}

fn timestamp() -> String {
    Utc::now().to_rfc3339_opts(SecondsFormat::Micros, true)
}

impl Writer {
    pub async fn insert(&mut self, invoice: ArchiveRecord<'_>) -> Result<i64> {
        ensure!(
            invoice.sha256.len() == 64 && invoice.sha256.bytes().all(|c| c.is_ascii_hexdigit()),
            "Invalid invoice checksum"
        );
        ensure!(
            !invoice.relative_path.is_empty()
                && !invoice.relative_path.contains(['\\', ':', '\0'])
                && invoice
                    .relative_path
                    .split('/')
                    .all(|c| !matches!(c, "" | "." | "..")),
            "Invalid relative archive path"
        );
        let (status, recipient) = match invoice.delivery {
            Delivery::Disabled => (Status::Disabled, None),
            Delivery::Queue(to) => (Status::Pending, Some(to)),
            Delivery::Recovered(to) => (Status::Uncertain, Some(to)),
        };
        ensure!(
            recipient.is_none_or(|to| !to.trim().is_empty()),
            "Missing recipient"
        );
        let mut tx = self.reader.db.begin().await?;
        let row = sqlx::query("INSERT INTO invoices
            (account,provider,external_id,number,issued_on,relative_path,sha256,archived_at,recipient,mail_status)
            VALUES (?,?,?,?,?,?,?,?,?,?)")
            .bind(invoice.account).bind(invoice.provider.name()).bind(invoice.external_id)
            .bind(invoice.number).bind(invoice.issued_on).bind(invoice.relative_path).bind(invoice.sha256)
            .bind(timestamp()).bind(recipient).bind(status).execute(&mut *tx).await?;
        tx.commit().await?;
        Ok(row.last_insert_rowid())
    }

    /// Records the start of a command before its first external action.
    pub async fn start_run(
        &mut self,
        command: &str,
        account: Option<&str>,
        unattended: bool,
    ) -> Result<i64> {
        let row = sqlx::query(
            "INSERT INTO runs (command,account,unattended,started_at,outcome)
             VALUES (?,?,?,?,'running')",
        )
        .bind(command)
        .bind(account)
        .bind(unattended)
        .bind(timestamp())
        .execute(&mut self.reader.db)
        .await?;
        Ok(row.last_insert_rowid())
    }

    pub async fn finish_run(&mut self, id: i64, outcome: RunOutcome, details: &str) -> Result<()> {
        sqlx::query("UPDATE runs SET finished_at=?, outcome=?, details=? WHERE id=?")
            .bind(timestamp())
            .bind(outcome)
            .bind(details)
            .bind(id)
            .execute(&mut self.reader.db)
            .await?;
        Ok(())
    }

    /// Gives up queued mail for good. Changes either all of these deliveries or none.
    pub async fn discard(&mut self, ids: &[i64]) -> Result<()> {
        let mut tx = self.reader.db.begin().await?;
        for id in ids {
            let result = sqlx::query(
                "UPDATE invoices SET mail_status='disabled', recipient=NULL, last_error=NULL
                 WHERE id=? AND mail_status IN ('pending','uncertain')",
            )
            .bind(id)
            .execute(&mut *tx)
            .await?;
            ensure!(
                result.rows_affected() == 1,
                "Invoice {id} missing or not queued"
            );
        }
        tx.commit().await?;
        Ok(())
    }

    pub async fn transition(&mut self, id: i64, event: Event<'_>) -> Result<()> {
        use Status::*;
        let rejection;
        let (from, to, error) = match event {
            Event::Blocked(reason) => (Pending, Pending, Some(reason)),
            Event::Start => (Pending, Sending, None),
            Event::Accepted => (Sending, Sent, None),
            Event::Rejected(code) => {
                rejection = format!("Delivery rejected (SMTP {code})");
                (Sending, Pending, Some(rejection.as_str()))
            }
            Event::UnknownOutcome => (Sending, Uncertain, Some("Delivery outcome unknown")),
            Event::ConfirmSent => (Uncertain, Sent, None),
            Event::Retry => (Uncertain, Pending, None),
            Event::Resend => (Sent, Pending, None),
        };
        let mut tx = self.reader.db.begin().await?;
        let result = sqlx::query(
            "UPDATE invoices SET mail_status=?1, last_error=?2,
            attempts=attempts + (?1='sending'),
            last_attempt_at=CASE WHEN ?1='sending' THEN ?3 ELSE last_attempt_at END,
            sent_at=CASE WHEN ?1<>'sent' THEN sent_at
                         WHEN mail_status='uncertain' THEN coalesce(last_attempt_at, ?3)
                         ELSE ?3 END
            WHERE id=?4 AND mail_status=?5",
        )
        .bind(to)
        .bind(error)
        .bind(timestamp())
        .bind(id)
        .bind(from)
        .execute(&mut *tx)
        .await?;
        ensure!(
            result.rows_affected() == 1,
            "Invoice {id} missing or in an incompatible delivery state"
        );
        tx.commit().await?;
        Ok(())
    }
}

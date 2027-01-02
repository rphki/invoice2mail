use std::fs;

use super::*;
use crate::invoice2mail::delivery::tests::{Fixture, Outbox};
use crate::invoice2mail::download::tests::{Portal, invoice};
use crate::invoice2mail::mail::Outcome;
use crate::invoice2mail::state::{Run, Status};
use crate::prompt::fake::Answers;

const NOTIFY: &str = "To: me@example.com\r\n";

async fn last(f: &Fixture) -> Result<Run> {
    let mut reader = Reader::open(&f.req.config.state).await?;
    Ok(reader.last_run().await?.expect("a saved run"))
}

/// O2 accounts work. Vodafone asks for a verification that nobody can complete.
async fn run(f: &Fixture, post: &mut Outbox, unattended: bool) -> Result<RunResult> {
    let mut portal = Portal {
        items: vec![invoice("2026-08-01", "8")],
        ..Default::default()
    };
    let user = Answers::new("", "");
    run_with(
        &f.req,
        async |job, history| {
            if job.account().name == "vodafone-work" {
                return Err(SourceError::VerificationRequired);
            }
            job.process(&mut portal, history).await
        },
        post,
        (!unattended).then_some(&user as &dyn Prompt),
        Reporter::new(|_| ()),
    )
    .await
}

fn alerts(post: &Outbox) -> Vec<&String> {
    post.sent.iter().filter(|m| m.contains(NOTIFY)).collect()
}

/// Undoes quoted-printable line wrapping, enough to search for a command.
fn plain(message: &str) -> String {
    message.replace("=\r\n", "")
}

#[tokio::test]
async fn default_and_explicit_run_cover_both_phases_despite_a_failed_account() -> Result<()> {
    for command in ["", "run"] {
        let f = Fixture::new(command);
        f.archive("o2-work", &["2026-07-01"], false).await?;
        f.archive("vodafone-work", &["2026-06-01"], false).await?;
        let mut post = Outbox::default();
        let result = run(&f, &mut post, true).await?;
        assert!(!result.success && !result.interrupted);
        assert_eq!((result.pending, result.uncertain), (0, 0));
        assert_eq!(result.accounts.len(), 3);
        assert_eq!(result.problems.len(), 1);
        assert_eq!(result.problems[0].account, "vodafone-work");
        let work = &result.accounts[1];
        assert_eq!((work.new, work.queued, work.errors), (1, 1, 0));
        assert!(
            result
                .deliveries
                .iter()
                .all(|d| d.outcome == DeliveryOutcome::Sent)
        );
        // Both earlier invoices and the new one, then one notification.
        assert_eq!(post.sent.len(), 4);
        for message in &post.sent[..3] {
            assert!(message.contains("To: receipts@example.org\r\n"));
        }
        let alert = plain(&post.sent[3]);
        assert!(alert.contains(NOTIFY) && alert.contains("action needed"));
        assert!(alert.contains("invoice2mail download --account vodafone-work"));
        assert!(!alert.contains("o2-work") && !alert.contains("application/pdf"));
        let rows = f.rows().await?;
        assert_eq!(rows.len(), 4);
        assert!(
            rows.iter()
                .all(|r| r.mail_status == Status::Sent || r.account == "o2-personal")
        );
    }
    Ok(())
}

#[tokio::test]
async fn account_filter_covers_both_phases() -> Result<()> {
    let mut f = Fixture::new("run");
    f.archive("vodafone-work", &["2026-06-01"], false).await?;
    f.req.account = Some("o2-work".into());
    let mut post = Outbox::default();
    assert!(run(&f, &mut post, true).await?.success);
    assert_eq!(post.sent.len(), 1);
    assert_eq!(f.rows().await?[0].mail_status, Status::Pending);
    Ok(())
}

#[tokio::test]
async fn only_unattended_runs_and_sends_notify() -> Result<()> {
    for (command, dry_run, unattended) in [
        ("run", false, false),
        ("run", true, true),
        ("download", false, true),
    ] {
        let mut f = Fixture::new(command);
        f.req.dry_run = dry_run;
        let mut post = Outbox::default();
        assert!(!run(&f, &mut post, unattended).await?.success);
        assert!(alerts(&post).is_empty(), "{command}");
        if dry_run {
            assert_eq!(post.connects, 0);
            assert_eq!(fs::read_dir(&f.root)?.count(), 0);
        }
    }
    let f = Fixture::new("send");
    f.archive("o2-work", &["2026-07-01", "2026-08-01"], false)
        .await?;
    let mut post = Outbox::with([Outcome::Unknown, Outcome::Rejected(550)]);
    assert!(!run(&f, &mut post, true).await?.success);
    let alerts = alerts(&post);
    assert_eq!(alerts.len(), 1);
    let alert = plain(alerts[0]);
    assert!(alert.contains("invoice2mail resolve 1 --sent"));
    assert!(alert.contains("SMTP 550"));
    assert!(!alert.contains("20260701"));
    Ok(())
}

#[tokio::test]
async fn a_failed_notification_is_not_repeated() -> Result<()> {
    let f = Fixture::new("run");
    let mut post = Outbox::with([Outcome::Accepted, Outcome::Rejected(550)]);
    assert!(!run(&f, &mut post, true).await?.success);
    assert_eq!(alerts(&post).len(), 1);
    let mut post = Outbox {
        unavailable: true,
        ..Default::default()
    };
    assert!(!run(&f, &mut post, true).await?.success);
    assert!(post.sent.is_empty());
    assert_eq!(f.rows().await?.len(), 2);
    Ok(())
}

#[tokio::test]
async fn a_blocked_start_notifies_but_an_unreliable_state_does_not() -> Result<()> {
    use sqlx::{Connection, SqliteConnection, sqlite::SqliteConnectOptions};
    let f = Fixture::new("run");
    let config = &f.req.config;
    let lock = Writer::open(&config.state, &config.archive).await?;
    let mut post = Outbox::default();
    assert!(run(&f, &mut post, true).await.is_err());
    assert_eq!(alerts(&post).len(), 1);
    assert!(run(&f, &mut post, false).await.is_err());
    assert_eq!(post.sent.len(), 1);
    drop(lock);

    let options = SqliteConnectOptions::new().filename(&config.state);
    let mut db = SqliteConnection::connect_with(&options).await?;
    sqlx::query(
        "CREATE TRIGGER fail BEFORE INSERT ON invoices BEGIN SELECT RAISE(ABORT,'fixture'); END",
    )
    .execute(&mut db)
    .await?;
    db.close().await?;
    let mut post = Outbox::default();
    assert!(run(&f, &mut post, true).await.is_err());
    assert_eq!(post.connects, 0);
    assert_eq!(last(&f).await?.outcome, RunOutcome::Failed);
    Ok(())
}

#[tokio::test]
async fn updates_arrive_in_order_while_the_command_runs() -> Result<()> {
    let mut f = Fixture::new("run");
    let (send, receive) = std::sync::mpsc::channel();
    let reporter = Reporter::new(move |update| {
        let name = match update {
            Update::Problem(_) => "problem",
            Update::Account(_) => "account",
            Update::Delivery(_) => "delivery",
            Update::NotificationFailed(_) => "notification",
            _ => "other",
        };
        send.send(name).unwrap();
    });
    let mut post = Outbox::with([Outcome::Rejected(450), Outcome::Rejected(550)]);
    let mut portal = Portal {
        items: vec![invoice("2026-08-01", "bad"), invoice("2026-08-02", "8")],
        ..Default::default()
    };
    f.req.account = Some("o2-work".into());
    let result = run_with(
        &f.req,
        async |job, history| job.process(&mut portal, history).await,
        &mut post,
        None,
        reporter,
    )
    .await?;
    assert!(!result.success);
    assert_eq!(result.pending, 1);
    assert_eq!(result.deliveries[0].outcome, DeliveryOutcome::Rejected(450));
    assert_eq!(
        receive.iter().collect::<Vec<_>>(),
        ["problem", "account", "delivery", "notification"]
    );
    Ok(())
}

#[tokio::test]
async fn every_run_is_saved_with_its_problems() -> Result<()> {
    let mut f = Fixture::new("run");
    let mut post = Outbox::with([Outcome::Accepted, Outcome::Rejected(550)]);
    let result = run(&f, &mut post, true).await?;
    let saved = last(&f).await?;
    assert_eq!(saved.command, "run");
    assert!(saved.unattended && saved.account.is_none());
    assert_eq!(saved.outcome, RunOutcome::Problems);
    assert!(saved.finished_at.unwrap() >= saved.started_at);
    assert_eq!(saved.details, serde_json::to_string(&result)?);
    let details: serde_json::Value = serde_json::from_str(&saved.details)?;
    assert_eq!(details["problems"][0]["account"], "vodafone-work");
    assert_eq!(details["problems"][0]["code"], "verification_required");
    assert_eq!(details["deliveries"][0]["outcome"], "sent");
    assert_eq!(details["notification_error"], "Rejected (SMTP 550)");
    for private in ["example.com", "example.org", "synthetic"] {
        assert!(!saved.details.contains(private));
    }

    f.req.command = Command::Send;
    f.req.account = Some("o2-work".into());
    assert!(run(&f, &mut post, false).await?.success);
    let saved = last(&f).await?;
    assert_eq!(saved.command, "send");
    assert_eq!(saved.account.as_deref(), Some("o2-work"));
    assert_eq!(saved.outcome, RunOutcome::Success);

    f.req.dry_run = true;
    run(&f, &mut post, false).await?;
    assert_eq!(last(&f).await?.id, saved.id);
    Ok(())
}

#[tokio::test]
async fn the_next_writer_marks_an_abandoned_run() -> Result<()> {
    let f = Fixture::new("run");
    let config = &f.req.config;
    let mut writer = Writer::open(&config.state, &config.archive).await?;
    writer.start_run("run", None, true).await?;
    drop(writer);
    assert_eq!(last(&f).await?.outcome, RunOutcome::Running);
    drop(Writer::open(&config.state, &config.archive).await?);
    let saved = last(&f).await?;
    assert_eq!(saved.outcome, RunOutcome::Interrupted);
    assert!(saved.finished_at.is_none());
    Ok(())
}

#[tokio::test]
async fn the_last_complete_run_ignores_partial_and_failed_ones() -> Result<()> {
    let f = Fixture::new("runs");
    let config = &f.req.config;
    let mut writer = Writer::open(&config.state, &config.archive).await?;
    for (command, account, outcome) in [
        ("run", None, RunOutcome::Success),
        ("run", Some("o2-work"), RunOutcome::Success),
        ("download", None, RunOutcome::Success),
        ("run", None, RunOutcome::Problems),
    ] {
        let id = writer.start_run(command, account, true).await?;
        writer.finish_run(id, outcome, "{}").await?;
    }
    drop(writer);
    let runs = crate::invoice2mail::report::runs(&f.req, 3).await?;
    assert_eq!(
        runs.recent.iter().map(|r| r.id).collect::<Vec<_>>(),
        [4, 3, 2]
    );
    assert_eq!(runs.last_complete.unwrap().id, 1);
    Ok(())
}

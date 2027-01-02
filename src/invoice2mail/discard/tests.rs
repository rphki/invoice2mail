use std::fs;

use super::*;
use crate::invoice2mail::Command;
use crate::invoice2mail::delivery::tests::{Fixture, Outbox};
use crate::invoice2mail::download::tests::{Portal, invoice};
use crate::invoice2mail::results::RunResult;
use crate::invoice2mail::state::{Reader, RunOutcome};
use crate::invoice2mail::workflow;
use crate::prompt::fake::Answers;

/// Every account lists the same single invoice. Returns the number of visits.
async fn run(
    f: &Fixture,
    post: &mut Outbox,
    user: Option<&dyn Prompt>,
) -> Result<(RunResult, usize)> {
    let mut portal = Portal {
        items: vec![invoice("2026-08-01", "20260801")],
        ..Default::default()
    };
    let mut visits = 0;
    let result = workflow::run_with(
        &f.req,
        async |job, history| {
            visits += 1;
            job.process(&mut portal, history).await
        },
        post,
        user,
        Reporter::new(|_| ()),
    )
    .await?;
    Ok((result, visits))
}

fn answers(confirm: bool) -> Answers {
    let mut user = Answers::new("", "");
    user.confirm = confirm;
    user
}

#[tokio::test]
async fn declining_changes_nothing_and_contacts_nobody() -> Result<()> {
    for command in ["run", "send"] {
        let f = Fixture::new(command);
        f.archive("o2-gone", &["2026-07-01", "2026-08-01"], false)
            .await?;
        f.archive("o2-gone", &["2026-09-01"], true).await?;
        f.archive("o2-work", &["2026-07-01"], false).await?;
        let (user, mut post) = (answers(false), Outbox::default());
        let (result, visits) = run(&f, &mut post, Some(&user)).await?;
        assert!(!result.success && result.interrupted);
        assert_eq!((result.pending, result.uncertain), (3, 1));
        assert_eq!((visits, post.connects), (0, 0));
        assert!(result.deliveries.is_empty());
        assert_eq!(
            *user.asked.lock().unwrap(),
            [
                "Account \"o2-gone\" was removed, but 2 invoices are still waiting to be sent \
                 and 1 more may already have arrived.\n\
                 Discard these mails? The PDFs stay in the archive."
            ]
        );
        for row in f.rows().await? {
            assert!(row.recipient.is_some() && row.last_error.is_none());
        }
        let saved = Reader::open(&f.req.config.state).await?.last_run().await?;
        assert_eq!(saved.unwrap().outcome, RunOutcome::Interrupted);
    }
    Ok(())
}

#[tokio::test]
async fn discarded_mail_is_never_sent_or_downloaded_again() -> Result<()> {
    let mut f = Fixture::new("run");
    f.req.account = Some("o2-work".into());
    f.archive("o2-work", &["2026-08-01"], false).await?;
    f.archive("o2-work", &["2026-07-01"], true).await?;
    f.req.config.accounts[1].send_mail = false;
    let (user, mut post) = (answers(true), Outbox::default());
    let (result, visits) = run(&f, &mut post, Some(&user)).await?;
    assert!(result.success);
    assert_eq!(visits, 1);
    assert!(
        result
            .deliveries
            .iter()
            .all(|d| d.outcome == DeliveryOutcome::Discarded)
    );
    assert_eq!(result.deliveries.len(), 2);
    let saved = Reader::open(&f.req.config.state).await?.last_run().await?;
    assert!(saved.unwrap().details.contains("discarded"));

    // Restoring the setting neither queues the mail nor asks again.
    f.req.config.accounts[1].send_mail = true;
    let (result, _) = run(&f, &mut post, Some(&user)).await?;
    assert!(result.success);
    assert_eq!((result.accounts[0].new, result.accounts[0].known), (0, 1));
    assert!(post.sent.is_empty());
    assert_eq!(user.asked.lock().unwrap().len(), 1);
    for row in f.rows().await? {
        assert_eq!(row.mail_status, Status::Disabled);
        assert!(f.req.config.archive.join(&row.relative_path).exists());
    }
    Ok(())
}

#[tokio::test]
async fn each_cause_is_asked_separately_and_permitted_mail_is_sent() -> Result<()> {
    let mut f = Fixture::new("send");
    f.archive("o2-gone", &["2026-07-01"], false).await?;
    f.archive("o2-personal", &["2026-07-01"], true).await?;
    f.archive("o2-work", &["2026-07-01"], false).await?;
    let mut post = Outbox::default();
    let user = answers(true);
    f.req.account = Some("o2-work".into());
    assert!(run(&f, &mut post, Some(&user)).await?.0.success);
    assert!(user.asked.lock().unwrap().is_empty());
    assert_eq!(post.sent.len(), 1);

    f.archive("vodafone-work", &["2026-07-01"], false).await?;
    f.req.account = None;
    f.req.config.mail.as_mut().unwrap().to = "other@example.org".into();
    assert!(run(&f, &mut post, Some(&user)).await?.0.success);
    let asked = user.asked.lock().unwrap();
    assert_eq!(asked.len(), 3);
    assert!(asked[0].starts_with("Account \"o2-gone\" was removed, but 1 invoice is"));
    assert!(asked[0].contains("Discard this mail?"));
    assert!(asked[1].starts_with("Mail was switched off for account \"o2-personal\", but the"));
    assert!(asked[1].contains("uncertain. It may already have arrived"));
    assert!(asked[2].contains("\"vodafone-work\" is no longer receipts@example.org, but"));
    assert_eq!(post.sent.len(), 1);
    Ok(())
}

#[tokio::test]
async fn earlier_discards_remain_if_a_later_question_is_declined() -> Result<()> {
    /// Agrees only to the first question.
    struct Once(Answers);
    #[async_trait::async_trait]
    impl Prompt for Once {
        async fn secret(&self, secret: crate::prompt::Secret<'_>) -> Result<secrecy::SecretString> {
            self.0.secret(secret).await
        }
        async fn confirm(&self, question: &Question<'_>) -> Result<bool> {
            self.0.confirm(question).await?;
            Ok(self.0.asked.lock().unwrap().len() == 1)
        }
    }
    let f = Fixture::new("send");
    f.archive("o2-a", &["2026-07-01"], false).await?;
    f.archive("o2-b", &["2026-07-01"], false).await?;
    let mut post = Outbox::default();
    let (result, _) = run(&f, &mut post, Some(&Once(answers(true)))).await?;
    assert!(!result.success);
    assert_eq!((result.deliveries.len(), result.pending), (1, 1));
    let rows = f.rows().await?;
    assert_eq!(rows[0].mail_status, Status::Disabled);
    assert_eq!(rows[1].mail_status, Status::Pending);
    Ok(())
}

#[tokio::test]
async fn unattended_runs_previews_and_downloads_never_discard() -> Result<()> {
    let mut f = Fixture::new("send");
    f.archive("o2-gone", &["2026-07-01"], false).await?;
    f.archive("o2-gone", &["2026-08-01"], true).await?;
    let mut post = Outbox::default();
    assert!(!run(&f, &mut post, None).await?.0.success);
    assert_eq!(post.sent.len(), 1);
    let alert = post.sent[0].replace("=\r\n", "");
    assert!(alert.contains("discard the mail by running in a terminal: invoice2mail send"));
    assert!(alert.contains("invoice2mail resolve 2 --sent"));
    assert!(!alert.contains("--retry"));

    let user = answers(true);
    f.req.dry_run = true;
    let before = fs::read(&f.req.config.state)?;
    assert!(!run(&f, &mut post, Some(&user)).await?.0.success);
    assert_eq!(fs::read(&f.req.config.state)?, before);
    f.req.dry_run = false;
    f.req.command = Command::Download;
    run(&f, &mut post, Some(&user)).await?;
    assert!(user.asked.lock().unwrap().is_empty());
    let rows = f.rows().await?;
    assert_eq!(rows[0].mail_status, Status::Pending);
    assert_eq!(rows[1].mail_status, Status::Uncertain);
    Ok(())
}

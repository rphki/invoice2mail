use std::fs;

use secrecy::SecretString;

use super::*;
use crate::invoice2mail::delivery::tests::Fixture;
use crate::keystore::Memory;
use crate::prompt::fake::Answers;

fn answers(confirm: bool) -> Answers {
    let mut user = Answers::new("", "");
    user.confirm = confirm;
    user
}

fn code(error: anyhow::Error) -> Code {
    Reason::of(&error, Code::Failed).code
}

#[tokio::test]
async fn forgetting_removes_only_the_named_secrets() -> Result<()> {
    let f = Fixture::new("outbox");
    let secret = SecretString::from("sensitive");
    let store = Memory::default();
    let work = &["o2", "o2-work", "o2-work@example.com"];
    let keys = [
        Key::scoped("password", work),
        Key::scoped("device", work),
        Key::scoped("password", &["o2", "o2-personal", "personal@example.com"]),
        Key::smtp("smtp.example.com", 587, "sender@example.com"),
    ];
    for key in &keys {
        store.write(key, &secret)?;
    }
    let (yes, no) = (answers(true), answers(false));
    assert!(!forget_with(&f.req, Some("o2-work"), Some(&no), &store).await?);
    let error = forget_with(&f.req, None, None, &store).await.unwrap_err();
    assert_eq!(code(error), Code::ConfirmationRequired);
    assert_eq!(store.entries.borrow().len(), 4);

    assert!(forget_with(&f.req, Some("o2-work"), Some(&yes), &store).await?);
    assert!(store.read(&keys[0])?.is_none() && store.read(&keys[1])?.is_none());
    assert!(store.read(&keys[2])?.is_some());
    assert!(forget_with(&f.req, None, Some(&yes), &store).await?);
    assert!(store.read(&keys[3])?.is_none());
    // Nothing saved is not an error.
    assert!(forget_with(&f.req, None, Some(&yes), &store).await?);
    Ok(())
}

#[tokio::test]
async fn a_reset_keeps_the_database_as_backup_and_the_pdfs() -> Result<()> {
    let f = Fixture::new("outbox");
    f.archive("o2-work", &["2026-07-01"], false).await?;
    let config = &f.req.config;
    let pdf = config.archive.join(&f.rows().await?[0].relative_path);
    assert!(reset(&f.req, Some(&answers(false))).await?.is_none());
    assert!(config.state.exists());

    let writer = Writer::existing(&config.state, &config.archive).await?;
    let error = reset(&f.req, Some(&answers(true))).await.unwrap_err();
    assert_eq!(code(error), Code::Busy);
    drop(writer);

    let backup = reset(&f.req, Some(&answers(true))).await?.unwrap();
    assert!(!config.state.exists() && pdf.exists());
    assert_eq!(Reader::open(&backup).await?.list(None).await?.len(), 1);
    let error = reset(&f.req, Some(&answers(true))).await.unwrap_err();
    assert_eq!(code(error), Code::HistoryMissing);
    Ok(())
}

#[tokio::test]
async fn only_a_marked_trial_is_discarded_and_foreign_files_stay() -> Result<()> {
    let mut f = Fixture::new("outbox");
    f.archive("o2-work", &["2026-07-01", "2026-08-01"], false)
        .await?;
    let archive = f.req.config.archive.clone();
    let rows = f.rows().await?;
    let yes = answers(true);
    let error = discard_trial(&f.req, Some(&yes)).await.err().unwrap();
    assert_eq!(code(error), Code::NotATrial);
    f.req.config.trial = true;
    assert!(
        discard_trial(&f.req, Some(&answers(false)))
            .await?
            .is_none()
    );
    assert_eq!(f.rows().await?.len(), 2);

    let (foreign, changed) = (
        archive.join("2026/own.pdf"),
        archive.join(&rows[1].relative_path),
    );
    fs::write(&foreign, "own")?;
    fs::remove_file(&changed)?;
    fs::write(&changed, "changed")?;
    let result = discard_trial(&f.req, Some(&yes)).await?.unwrap();
    assert_eq!((result.deleted, result.kept), (1, 1));
    assert!(!archive.join(&rows[0].relative_path).exists());
    assert!(foreign.exists() && changed.exists());
    assert!(!f.req.config.state.exists());
    Ok(())
}

#[tokio::test]
async fn the_real_database_is_never_a_trial() -> Result<()> {
    let mut f = Fixture::new("outbox");
    f.req.config.trial = true;
    f.req.config.state = Config::locate(None)?.0.state;
    let error = discard_trial(&f.req, Some(&answers(true)))
        .await
        .err()
        .unwrap();
    assert_eq!(code(error), Code::NotATrial);
    Ok(())
}

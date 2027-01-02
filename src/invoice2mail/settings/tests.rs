use serde_json::json;

use super::*;
use crate::invoice2mail::delivery::tests::Fixture;
use crate::invoice2mail::state::Status;
use crate::invoice2mail::tests::EXAMPLE;
use crate::prompt::fake::Answers;

fn paths(f: &Fixture) -> (Paths, PathBuf) {
    let paths = Paths::new(&f.root, &f.root.join("config"), &f.root);
    let file = paths.config.clone();
    (paths, file)
}

fn values(text: &str) -> File {
    Config::input(text).unwrap()
}

fn change(revision: Option<String>, settings: &File) -> Json {
    json!({ "revision": revision, "settings": settings })
}

async fn apply(f: &Fixture, change: Json, user: &Answers) -> Result<Option<String>> {
    let (paths, file) = paths(f);
    save(&paths, &file, change, user, &mut Reporter::new(|_| ())).await
}

fn code(result: Result<Option<String>>) -> Code {
    Reason::of(&result.unwrap_err(), Code::Failed).code
}

#[test]
fn an_edit_keeps_comments_order_and_style() {
    let text = "# head\nsince = '2026-01-01' # start\n\n[archive]\n# where\ndirectory = \"~/a\"\n\n\
        [[accounts]] # first\nname = \"one\"\nprovider = \"o2\"\nusername = \"u\" # login\nsend_mail = false\n\n\
        # second\n[[accounts]]\nname = \"two\"\nprovider = \"o2\"\nusername = \"v\"\nsend_mail = false\n";
    assert_eq!(edit(text, &values(text)).unwrap(), text);
    let mut new = values(text);
    new.accounts[0].username = "changed".into();
    assert_eq!(
        edit(text, &new).unwrap(),
        text.replace("\"u\" # login", "\"changed\" # login")
    );
    new.accounts.remove(1);
    new.mail = values(EXAMPLE).mail;
    new.since = None;
    new.accounts[0].since = Some("2026-02-01".into());
    let edited = edit(text, &new).unwrap();
    assert!(edited.contains("# where") && edited.contains("# login") && !edited.contains("two"));
    assert_eq!(values(&edited), new);
}

#[test]
fn unusual_layouts_and_new_files_are_written_completely() {
    let inline = "accounts = [{ name = \"one\", provider = \"o2\", username = \"u\", send_mail = false, since = \"2026-01-01\" }]\n\
        archive = { directory = \"~/a\" }\n";
    let mut new = values(inline);
    new.archive.directory = "~/b".into();
    new.trial = true;
    assert_eq!(values(&edit(inline, &new).unwrap()), new);
    let example = values(EXAMPLE);
    assert_eq!(values(&edit("", &example).unwrap()), example);
}

#[tokio::test]
async fn saving_detects_changes_elsewhere_and_rejects_invalid_values() -> Result<()> {
    let f = Fixture::new("outbox");
    let (paths, file) = paths(&f);
    let user = Answers::new("", "");
    assert!(show(&paths, &file)?.values.is_none());
    let mut new = values(EXAMPLE);
    let first = apply(&f, change(None, &new), &user).await?.unwrap();
    let shown = show(&paths, &file)?;
    assert_eq!(shown.revision.as_deref(), Some(&first[..]));
    assert_eq!(shown.values.as_ref(), Some(&new));

    // Somebody else created or changed the file.
    assert_eq!(
        code(apply(&f, change(None, &new), &user).await),
        Code::SettingsChanged
    );
    let saved = std::fs::read_to_string(&file)?;
    new.accounts[0].username = " ".into();
    let invalid = change(Some(first.clone()), &new);
    assert_eq!(code(apply(&f, invalid, &user).await), Code::SettingsInvalid);
    let mut secret = change(Some(first), &values(EXAMPLE));
    secret["settings"]["mail"]["password"] = "sensitive-marker".into();
    let error = apply(&f, secret, &user).await.unwrap_err();
    assert!(!format!("{error:?}").contains("sensitive"));
    assert_eq!(std::fs::read_to_string(&file)?, saved);
    // No temporary file is left behind.
    assert_eq!(std::fs::read_dir(file.parent().unwrap())?.count(), 1);
    Ok(())
}

#[tokio::test]
async fn a_change_that_blocks_waiting_mail_asks_first() -> Result<()> {
    let f = Fixture::new("outbox");
    f.archive("o2-work", &["2026-07-01"], false).await?;
    let mut settings = values(EXAMPLE);
    settings.state = Some(f.req.config.state.to_str().unwrap().into());
    settings.archive.directory = f.req.config.archive.to_str().unwrap().into();
    let mut user = Answers::new("", "");
    let revision = apply(&f, change(None, &settings), &user).await?;
    assert!(user.asked.lock().unwrap().is_empty());

    settings.accounts.retain(|a| a.name != "o2-work");
    user.confirm = false;
    let removal = change(revision.clone(), &settings);
    assert_eq!(apply(&f, removal.clone(), &user).await?, None);
    let (paths, file) = paths(&f);
    assert_eq!(show(&paths, &file)?.revision, revision);
    assert_eq!(f.rows().await?[0].mail_status, Status::Pending);

    user.confirm = true;
    assert!(apply(&f, removal, &user).await?.is_some());
    assert_eq!(f.rows().await?[0].mail_status, Status::Disabled);
    assert_eq!(show(&paths, &file)?.values, Some(settings));
    Ok(())
}

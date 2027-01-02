use serde_json::{Value, json};

use super::*;
use crate::prompt::fake::Answers;

#[test]
fn a_folder_is_tested_without_leaving_anything_behind() {
    let root = std::env::temp_dir().join(format!("invoice2mail-folder-{}", rand::random::<u64>()));
    std::fs::create_dir(&root).unwrap();
    let check = folder(&root).unwrap();
    assert!(check.exists && check.empty);
    let check = folder(&root.join("new/archive")).unwrap();
    assert!(!check.exists && check.empty);
    assert_eq!(std::fs::read_dir(&root).unwrap().count(), 0);

    let file = root.join("file");
    std::fs::write(&file, "kept").unwrap();
    assert!(!folder(&root).unwrap().empty);
    let error = folder(&file).err().unwrap();
    assert_eq!(Reason::of(&error, Code::Failed).code, Code::ArchiveFailed);
    #[cfg(unix)]
    {
        let link = root.join("link");
        std::os::unix::fs::symlink(&root, &link).unwrap();
        assert!(folder(&link).is_err());
    }
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "kept");
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn drafts_follow_the_rules_of_the_configuration_without_echoing_input() {
    let account = |value| config::draft_account("o2-new", value);
    let good = json!({ "provider": "o2", "username": "me@example.com", "since": "2026-01-01" });
    assert_eq!(account(good.clone()).unwrap().name, "o2-new");
    assert!(config::draft_account("Bad Name", good.clone()).is_err());
    let mail = json!({ "host": "smtp.example.com", "port": 587, "encryption": "starttls",
        "username": "me", "from": "me@example.com", "to": "me@example.com" });
    assert!(config::draft_mail(mail.clone()).is_ok());
    for (key, value) in [
        ("since", json!("2026-02-30")),
        ("provider", json!("sensitive-marker")),
        ("username", json!(" ")),
        ("password", json!("sensitive-marker")),
    ] {
        let mut bad = good.clone();
        bad[key] = value;
        let error = account(bad).err().unwrap();
        assert_eq!(Reason::of(&error, Code::Failed).code, Code::SettingsInvalid);
        assert!(!format!("{error:?}").contains("sensitive"));
    }
    for (key, value) in [("port", json!("sensitive-marker")), ("to", json!("nobody"))] {
        let mut bad = mail.clone();
        bad[key] = value;
        let error = config::draft_mail(bad).err().unwrap();
        assert!(!format!("{error:?}").contains("sensitive"));
    }
    assert!(config::draft_mail(Value::Null).is_err());
}

#[tokio::test]
async fn a_draft_needs_the_app() {
    let args = ["invoice2mail", "--json", "check", "mail", "--draft"];
    assert!(Request::parse(["invoice2mail", "check", "mail", "--draft"]).is_err());
    let req = Request::parse(args).unwrap();
    assert!(mail(&req, true, None).await.is_err());
    let user = Answers::new("", "");
    assert!(mail(&req, true, Some(&user)).await.is_err());
}

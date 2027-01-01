use super::config::Encryption;
use super::*;
use crate::sources::SourceKind;

pub(super) const LOCAL: &str = r#"
state = "db/state.db"
[archive]
directory = "pdf"
[[accounts]]
name = "a-1"
username = "test"
provider = "o2"
send_mail = false
since = "2024-02-29"
"#;

pub(super) const EXAMPLE: &str = include_str!("../../config.example.toml");

fn request(args: &[&str]) -> Result<Request, clap::Error> {
    Request::validate(Args::try_parse_from(
        ["invoice2mail", "--config", "config.example.toml"]
            .into_iter()
            .chain(args.iter().copied()),
    )?)
}

#[test]
fn documented_example_and_default_command() {
    let spec = include_str!("../../SPEC.md").replace("\r\n", "\n");
    assert_eq!(
        spec.split_once("```toml\n")
            .unwrap()
            .1
            .split_once("```")
            .unwrap()
            .0,
        EXAMPLE.replace("\r\n", "\n")
    );
    let req = request(&[]).unwrap();
    assert_eq!(req.command, Command::Run);
    assert!(!req.dry_run);
    assert!(req.account.is_none());
    let accounts = req.config.accounts;
    assert_eq!(accounts.len(), 3);
    assert_eq!(accounts[0].provider, SourceKind::Vodafone);
    assert_eq!(accounts[0].username, "work@example.com");
    assert_eq!(accounts[0].since.to_string(), "2026-01-01");
    assert_eq!(accounts[1].provider, SourceKind::O2);
    assert_eq!(accounts[1].since.to_string(), "2026-07-01");
    assert_eq!(accounts[2].since, accounts[0].since);
    assert!(!accounts[2].send_mail);
    let mail = req.config.mail.unwrap();
    assert_eq!(mail.encryption, Encryption::StartTls);
    assert_eq!(mail.notify(), "me@example.com");
}

#[test]
fn global_options_and_account_selection() {
    for command in ["run", "download", "send"] {
        let req = request(&["--dry-run", command, "--account", "o2-work"]).unwrap();
        assert_eq!(req.account.as_deref(), Some("o2-work"));
        assert!(req.dry_run);
    }
    assert_eq!(
        request(&["--account", "o2-personal", "status", "--list"])
            .unwrap()
            .command,
        Command::Status { list: true }
    );
    assert_eq!(
        request(&["outbox", "--account", "vodafone-work"])
            .unwrap()
            .command,
        Command::Outbox
    );
    assert_eq!(request(&["test-mail"]).unwrap().command, Command::TestMail);
    assert_eq!(
        request(&["resend", "42", "--yes"]).unwrap().command,
        Command::Resend { id: 42, yes: true }
    );
    for flag in ["--sent", "--retry"] {
        assert_eq!(
            request(&["resolve", "42", flag]).unwrap().command,
            Command::Resolve {
                id: 42,
                sent: flag == "--sent",
                retry: flag == "--retry"
            }
        );
    }
}

#[test]
fn invalid_usage_exits_with_two_before_execution() {
    let cases: &[&[&str]] = &[
        &["--account", "unknown"],
        &["test-mail", "--account", "o2-work"],
        &["--account", "o2-work", "resolve", "2", "--sent"],
        &["resend", "2", "--account", "o2-work"],
        &["status", "--dry-run"],
        &["--dry-run", "outbox"],
        &["test-mail", "--dry-run"],
        &["resolve", "42"],
        &["resolve", "42", "--sent", "--retry"],
        &["resolve", "0", "--retry"],
        &["resend", "-1"],
        &["resend", "1", "--dry-run"],
        &["send", "--yes"],
        &["run", "--list"],
    ];
    for args in cases {
        assert_eq!(request(args).err().unwrap().exit_code(), 2, "{args:?}");
    }
    assert_eq!(
        Request::parse(["invoice2mail", "--help"])
            .err()
            .unwrap()
            .exit_code(),
        0
    );
}

#[test]
fn archive_only_file_is_read_only_and_test_mail_requires_mail() {
    let root = std::env::temp_dir().join(format!("invoice2mail-config-{}", rand::random::<u64>()));
    std::fs::create_dir(&root).unwrap();
    let path = root.join("config.toml");
    std::fs::write(&path, LOCAL).unwrap();
    let args = [
        "invoice2mail",
        "--config",
        path.to_str().unwrap(),
        "download",
    ];
    let config = Request::parse(args).unwrap().config;
    assert_eq!(config.archive, root.join("pdf"));
    assert_eq!(config.state, root.join("db/state.db"));
    assert!(config.mail.is_none());
    let error = Request::validate(
        Args::try_parse_from(args[..3].iter().copied().chain(["test-mail"])).unwrap(),
    )
    .err()
    .unwrap();
    assert_eq!(error.exit_code(), 2);
    assert!(error.to_string().contains("[mail]"));
    assert_eq!(std::fs::read_to_string(&path).unwrap(), LOCAL);
    assert_eq!(std::fs::read_dir(&root).unwrap().count(), 1);
    std::fs::write(&path, "password = 'sensitive-marker'").unwrap();
    let error = Request::parse(args).err().unwrap();
    assert_eq!(error.exit_code(), 2);
    assert!(!error.to_string().contains("sensitive-marker"));
    std::fs::remove_file(path).unwrap();
    std::fs::remove_dir(root).unwrap();
}

#[test]
fn active_commands_require_an_explicit_supported_action_before_loading_config() {
    for command in [None, Some("run"), Some("send")] {
        let args = ["invoice2mail", "--config", "missing.toml"]
            .into_iter()
            .chain(command);
        let error = Request::parse(args).err().unwrap();
        assert_eq!(error.exit_code(), 2);
        assert!(
            error
                .to_string()
                .contains("download, status, outbox or test-mail")
        );
    }
}

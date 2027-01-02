use std::collections::HashSet;
use std::net::IpAddr;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, anyhow, ensure};
use chrono::NaiveDate;
use directories::BaseDirs;
use serde::{Deserialize, Serialize};

use crate::reason::{Code, Reason};
use crate::sources::SourceKind;

pub struct Config {
    pub trial: bool,
    pub archive: PathBuf,
    pub state: PathBuf,
    pub accounts: Vec<Account>,
    pub mail: Option<Mail>,
}

pub struct Account {
    pub name: String,
    pub provider: SourceKind,
    pub username: String,
    pub since: NaiveDate,
    pub send_mail: bool,
}

#[derive(Serialize, Deserialize, Debug, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub(super) struct File {
    pub since: Option<String>,
    pub state: Option<String>,
    /// Marks a trial, which may be discarded with all its PDFs.
    #[serde(default)]
    pub trial: bool,
    pub archive: Archive,
    pub mail: Option<Mail>,
    pub accounts: Vec<AccountInput>,
}

#[derive(Serialize, Deserialize, Debug, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub(super) struct Archive {
    pub directory: String,
}

#[derive(Serialize, Deserialize, Debug, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub(super) struct AccountInput {
    pub name: String,
    pub provider: SourceKind,
    pub username: String,
    pub since: Option<String>,
    pub send_mail: bool,
}

#[derive(Serialize, Deserialize, PartialEq, Eq, Debug)]
#[serde(rename_all = "lowercase")]
pub enum Encryption {
    StartTls,
    Tls,
}

#[derive(Serialize, Deserialize, Debug, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Mail {
    pub host: String,
    pub port: u16,
    pub encryption: Encryption,
    pub username: String,
    pub from: String,
    pub to: String,
    pub notify: Option<String>,
}

impl Encryption {
    pub fn name(&self) -> &'static str {
        match self {
            Self::StartTls => "starttls",
            Self::Tls => "tls",
        }
    }
}

impl Mail {
    pub fn notify(&self) -> &str {
        self.notify.as_deref().unwrap_or(&self.from)
    }

    fn validate(&self) -> Result<()> {
        ensure!(
            self.host.parse::<IpAddr>().is_ok() || domain(&self.host),
            "Invalid mail.host"
        );
        ensure!(self.port != 0, "mail.port must be between 1 and 65535");
        ensure!(nonblank(&self.username), "Missing mail.username");
        for (field, value) in [
            ("from", &self.from[..]),
            ("to", &self.to[..]),
            ("notify", self.notify()),
        ] {
            ensure!(
                address(value),
                "mail.{field} requires a single email address"
            );
        }
        Ok(())
    }
}

fn domain(value: &str) -> bool {
    value.len() <= 253
        && value.split('.').all(|label| {
            (1..=63).contains(&label.len())
                && !label.starts_with('-')
                && !label.ends_with('-')
                && label
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || c == b'-')
        })
}

// Accept a single bare dot-atom mailbox. Display names and lists are not settings.
fn address(value: &str) -> bool {
    let Some((local, host)) = value.split_once('@') else {
        return false;
    };
    value.len() <= 254
        && local.len() <= 64
        && host.contains('.')
        && domain(host)
        && local.split('.').all(|part| {
            !part.is_empty()
                && part
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || b"!#$%&'*+-/=?^_\x60{|}~".contains(&c))
        })
}

pub(super) fn valid_account_name(name: &str) -> bool {
    !name.is_empty()
        && !name.starts_with('-')
        && !name.ends_with('-')
        && name
            .bytes()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'-')
}

fn invalid_settings(text: impl Into<String>) -> anyhow::Error {
    Reason::new(Code::SettingsInvalid, text).into()
}

/// Settings of an account that is being set up. Errors never quote the input.
pub(super) fn draft_account(name: &str, value: serde_json::Value) -> Result<Account> {
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Draft {
        provider: SourceKind,
        username: String,
        since: String,
    }
    let draft: Draft =
        serde_json::from_value(value).map_err(|_| invalid_settings("Invalid account settings"))?;
    let check = || {
        ensure!(valid_account_name(name), "Invalid account name");
        ensure!(nonblank(&draft.username), "Missing account username");
        date(&draft.since)
    };
    let since = check().map_err(|e| invalid_settings(e.to_string()))?;
    Ok(Account {
        name: name.into(),
        provider: draft.provider,
        username: draft.username,
        since,
        send_mail: false,
    })
}

pub(super) fn draft_mail(value: serde_json::Value) -> Result<Mail> {
    let mail: Mail =
        serde_json::from_value(value).map_err(|_| invalid_settings("Invalid mail settings"))?;
    mail.validate()
        .map_err(|e| invalid_settings(e.to_string()))?;
    Ok(mail)
}

/// Resolves a folder from the command line like a path in the configuration.
pub(super) fn folder(path: &Path) -> Result<PathBuf> {
    let dirs = BaseDirs::new().context("Cannot locate user directories")?;
    resolve(path, &std::env::current_dir()?, dirs.home_dir())
}

fn nonblank(value: &str) -> bool {
    !value.trim().is_empty() && !value.contains(char::is_control)
}

fn date(value: &str) -> Result<NaiveDate> {
    let day = NaiveDate::parse_from_str(value, "%Y-%m-%d").ok();
    day.filter(|d| d.to_string() == value)
        .context("since must be a valid YYYY-MM-DD date")
}

fn resolve(value: &Path, base: &Path, home: &Path) -> Result<PathBuf> {
    if let Ok(rest) = value.strip_prefix("~") {
        ensure!(
            !rest.has_root() && rest.is_relative(),
            "Invalid home-relative path"
        );
        return Ok(home.join(rest));
    }
    let path = base.join(value);
    ensure!(
        path.is_absolute(),
        "Expected an absolute or relative local path"
    );
    Ok(path)
}

pub(super) struct Paths {
    home: PathBuf,
    pub config: PathBuf,
    pub state: PathBuf,
}

impl Paths {
    pub fn new(home: &Path, config: &Path, data: &Path) -> Self {
        Self {
            home: home.into(),
            config: config.join("invoice2mail/config.toml"),
            state: data.join("invoice2mail/state.db"),
        }
    }
}

impl Config {
    /// For commands that work before a configuration exists.
    pub fn blank() -> Self {
        Self {
            trial: false,
            archive: PathBuf::new(),
            state: PathBuf::new(),
            accounts: Vec::new(),
            mail: None,
        }
    }

    /// Returns the default paths and the selected configuration file.
    pub(super) fn locate(path: Option<&Path>) -> Result<(Paths, PathBuf)> {
        let dirs = BaseDirs::new().context("Cannot locate user directories")?;
        let paths = Paths::new(dirs.home_dir(), dirs.config_dir(), dirs.data_local_dir());
        let file = match path {
            Some(path) => resolve(path, &std::env::current_dir()?, &paths.home)?,
            None => paths.config.clone(),
        };
        Ok((paths, file))
    }

    pub fn load(path: Option<&Path>) -> Result<Self> {
        let (paths, file) = Self::locate(path)?;
        let text = std::fs::read_to_string(&file)
            .map_err(|e| anyhow!("Cannot read {}: {e}", file.display()))?;
        Self::parse(&text, &file, &paths)
    }

    /// Reads the values as written, without checking their meaning.
    pub(super) fn input(text: &str) -> Result<File> {
        // TOML's normal error display quotes the input, including stray passwords.
        toml::from_str(text).map_err(|e: toml::de::Error| {
            let at = e
                .span()
                .map(|span| {
                    let line = text.as_bytes()[..span.start]
                        .iter()
                        .filter(|&&b| b == b'\n')
                        .count()
                        + 1;
                    format!(" at line {line}")
                })
                .unwrap_or_default();
            let reason = match e.message() {
                msg if msg.starts_with("unknown field") => "Unknown field",
                msg if msg.starts_with("duplicate") => "Duplicate key",
                msg if msg.starts_with("missing field") => "Missing required field",
                msg if msg.starts_with("unknown source") => "Expected provider o2 or vodafone",
                _ => "Check TOML syntax and field values",
            };
            anyhow!("Invalid configuration{at}. {reason}.")
        })
    }

    pub(super) fn parse(text: &str, file: &Path, paths: &Paths) -> Result<Self> {
        let input = Self::input(text)?;
        let base = file.parent().context("Missing configuration directory")?;
        let local = |value: &str| {
            ensure!(nonblank(value), "Empty or invalid path");
            resolve(Path::new(value), base, &paths.home)
        };
        let archive = local(&input.archive.directory)?;
        let state = match input.state {
            Some(value) => local(&value)?,
            None => paths.state.clone(),
        };
        let default = input.since.as_deref().map(date).transpose()?;
        ensure!(
            !input.accounts.is_empty(),
            "At least one account is required"
        );
        let mut names = HashSet::with_capacity(input.accounts.len());
        let mut accounts = Vec::with_capacity(input.accounts.len());
        for a in input.accounts {
            ensure!(
                valid_account_name(&a.name),
                "Invalid account name. Use lowercase letters, digits and interior hyphens"
            );
            ensure!(names.insert(a.name.clone()), "Duplicate account name");
            ensure!(nonblank(&a.username), "Missing account username");
            let since = a
                .since
                .as_deref()
                .map(date)
                .transpose()?
                .or(default)
                .context("Missing effective since date")?;
            accounts.push(Account {
                name: a.name,
                provider: a.provider,
                username: a.username,
                since,
                send_mail: a.send_mail,
            });
        }
        if let Some(mail) = &input.mail {
            mail.validate()?;
        }
        ensure!(
            input.mail.is_some() || !accounts.iter().any(|a| a.send_mail),
            "send_mail requires a [mail] section"
        );
        Ok(Self {
            trial: input.trial,
            archive,
            state,
            accounts,
            mail: input.mail,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::invoice2mail::tests::{EXAMPLE, LOCAL};

    fn parse(text: &str) -> Result<Config> {
        let root = std::env::temp_dir();
        let paths = Paths::new(&root, &root, &root);
        Config::parse(text, &paths.config, &paths)
    }

    #[test]
    fn rejects_invalid_and_missing_values_without_echoing_input() {
        for (old, new) in [
            ("a-1", ""),
            ("a-1", "-bad"),
            ("a-1", "bad-"),
            ("a-1", "ä"),
            ("a-1", "UPPER"),
            ("a-1", "a_b"),
            ("test", " "),
            ("o2", "unsupported"),
            ("pdf", ""),
            ("2024-02-29", "2025-02-29"),
            ("2024-02-29", "2024-2-29"),
            ("since = \"2024-02-29\"", ""),
            ("send_mail = false", ""),
            ("false", "true"),
            ("[archive]", "[missing]"),
            ("send_mail", "wrong_flag"),
        ] {
            assert!(parse(&LOCAL.replace(old, new)).is_err(), "{old} -> {new}");
        }
        for text in [
            format!("{LOCAL}\npassword = \"sensitive-marker\""),
            format!("password = \"sensitive-marker\"\n{LOCAL}"),
            format!("{LOCAL}\nusername = \"sensitive-marker\""),
            format!("{LOCAL}\n[[accounts]]\nsensitive-marker"),
            EXAMPLE.replace("[mail]", "[mail]\npassword = \"sensitive-marker\""),
        ] {
            let error = parse(&text).err().unwrap();
            assert!(!format!("{error:?}").contains("sensitive-marker"));
        }
        assert!(parse(&EXAMPLE.replace("o2-work", "o2-personal")).is_err());
        assert!(parse("accounts=[]\n[archive]\ndirectory='pdf'").is_err());
        assert!(parse(&format!("since='broken'\n{LOCAL}")).is_err());
    }

    #[test]
    fn mail_defaults_and_validation() {
        let default = EXAMPLE
            .replace("notify = \"me@example.com\"", "")
            .replace("starttls", "tls");
        let mail = parse(&default).unwrap().mail.unwrap();
        assert_eq!(mail.notify(), mail.from);
        assert_eq!(mail.encryption, Encryption::Tls);
        // One address may serve every purpose, with and without an explicit notify.
        let same = default.replace("receipts@example.org", "sender@example.com");
        let mail = parse(&same).unwrap().mail.unwrap();
        assert_eq!(
            (mail.from.as_str(), mail.notify()),
            (&mail.to[..], &mail.to[..])
        );
        assert!(parse(&EXAMPLE.replace("me@example.com", "receipts@example.org")).is_ok());
        assert!(parse(&EXAMPLE.replace("receipts@example.org", "sender@example.com")).is_ok());
        for (old, new) in [
            ("me@example.com", ""),
            ("sender@example.com", "bad"),
            ("receipts@example.org", "a@b.org,c@d.org"),
            ("receipts@example.org", "a..b@example.org"),
            ("receipts@example.org", "a@-example.org"),
            ("receipts@example.org", "a@@example.org"),
            ("smtp.example.com", "https://example.org"),
            ("587", "0"),
            ("587", "65536"),
            ("starttls", "plain"),
            ("port = 587", ""),
            ("username = \"sender@example.com\"", "username = \"\""),
        ] {
            assert!(parse(&EXAMPLE.replace(old, new)).is_err(), "{old} -> {new}");
        }
    }

    #[test]
    fn defaults_use_platform_roots_and_overrides_follow_config_location() {
        let home = std::env::temp_dir().join("home");
        for (config, data) in [
            (".config", ".local/share"),
            ("xdg-config", "xdg-data"),
            ("Library/Application Support", "Library/Application Support"),
            ("AppData/Roaming", "AppData/Local"),
        ] {
            let paths = Paths::new(&home, &home.join(config), &home.join(data));
            assert_eq!(
                paths.config,
                home.join(config).join("invoice2mail/config.toml")
            );
            let file = home.join("custom/settings.toml");
            let defaults = Config::parse(EXAMPLE, &file, &paths).unwrap();
            assert_eq!(
                defaults.state,
                home.join(data).join("invoice2mail/state.db")
            );
            assert_eq!(defaults.archive, home.join("Invoices"));
            let custom = Config::parse(
                &LOCAL.replace("db/state.db", "~/db/state.db"),
                &file,
                &paths,
            )
            .unwrap();
            assert_eq!(custom.state, home.join("db/state.db"));
            assert_eq!(custom.archive, home.join("custom/pdf"));
            let absolute = home.join("absolute");
            assert_eq!(resolve(&absolute, &file, &home).unwrap(), absolute);
        }
    }

    #[cfg(windows)]
    #[test]
    fn windows_drive_paths_keep_their_drive() {
        let path = Path::new(r"D:\Accounting\Invoices");
        assert_eq!(
            resolve(path, Path::new(r"C:\config"), Path::new(r"C:\home")).unwrap(),
            path
        );
    }
}

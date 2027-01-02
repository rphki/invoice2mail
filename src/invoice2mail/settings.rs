//! Shows the configuration and changes it for the app. Nothing else writes it.

use std::io::Write;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use serde::Deserialize;
use serde_json::Value as Json;
use sha2::{Digest, Sha256};
use toml_edit::{ArrayOfTables, DocumentMut, Item, Table, TableLike, Value};

use super::config::{AccountInput, Config, File, Paths};
use super::results::Reporter;
use super::state::{History, Reader, Writer};
use super::{Request, delivery, discard};
use crate::prompt::Prompt;
use crate::reason::{Code, Reason};

pub struct Settings {
    /// The values as written in the file. Nothing if there is no file yet.
    pub values: Option<File>,
    /// Changes whenever the file changes.
    pub revision: Option<String>,
    pub config: PathBuf,
    pub archive: Option<PathBuf>,
    pub state: PathBuf,
}

/// What the app sends: the complete settings and the revision they are based on.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Change {
    revision: Option<String>,
    settings: File,
}

fn invalid(text: impl std::fmt::Display) -> Reason {
    Reason::new(Code::SettingsInvalid, text.to_string())
}

fn read(file: &Path) -> Result<Option<String>> {
    match std::fs::read_to_string(file) {
        Ok(text) => Ok(Some(text)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e).with_context(|| format!("Cannot read {}", file.display())),
    }
}

fn revision(text: &str) -> String {
    hex::encode(Sha256::digest(text))
}

pub(super) fn show(paths: &Paths, file: &Path) -> Result<Settings> {
    let text = read(file)?;
    let parsed = match &text {
        None => None,
        Some(text) => {
            let wrong = |e: anyhow::Error| Reason::new(Code::SettingsInvalid, e.to_string());
            let config = Config::parse(text, file, paths).map_err(wrong)?;
            Some((Config::input(text).map_err(wrong)?, config))
        }
    };
    let (values, config) = parsed.unzip();
    Ok(Settings {
        values,
        revision: text.as_deref().map(revision),
        config: file.into(),
        state: config
            .as_ref()
            .map_or_else(|| paths.state.clone(), |c| c.state.clone()),
        archive: config.map(|c| c.archive),
    })
}

/// Writes the change and returns the new revision. Returns nothing if the user
/// keeps mail that the change would block. Then the file stays as it is.
pub(super) async fn save(
    paths: &Paths,
    file: &Path,
    change: Json,
    user: &dyn Prompt,
    reporter: &mut Reporter,
) -> Result<Option<String>> {
    // The error of serde would quote the input.
    let change: Change = serde_json::from_value(change).map_err(|_| invalid("Invalid settings"))?;
    // Keep a link to the file intact and replace its target.
    let file = &file.canonicalize().unwrap_or_else(|_| file.into());
    let old = read(file)?;
    unchanged(&old, &change.revision)?;
    let text = edit(old.as_deref().unwrap_or_default(), &change.settings)?;
    let config = Config::parse(&text, file, paths).map_err(invalid)?;
    // Queued mail is in the database that was used so far.
    let used = old
        .as_deref()
        .and_then(|old| Config::parse(old, file, paths).ok());
    let (state, archive) = match &used {
        Some(used) => (used.state.clone(), used.archive.clone()),
        None => (config.state.clone(), config.archive.clone()),
    };

    let folder = file.parent().context("Missing configuration directory")?;
    std::fs::create_dir_all(folder)?;
    let temp = Temporary(folder.join(format!(".invoice2mail-{:016x}", rand::random::<u64>())));
    temp.write(&text, file)?;
    let request = Request {
        config,
        ..Request::internal()
    };
    if blocks(&request.config, &state).await? {
        let writer = Writer::existing(&state, &archive).await?;
        let mut history = History::Write(writer);
        if !discard::ask(&request, &mut history, user, reporter).await? {
            return Ok(None);
        }
    }
    // The question may have taken a while.
    unchanged(&read(file)?, &change.revision)?;
    std::fs::rename(&temp.0, file).context("Cannot replace the configuration")?;
    Ok(Some(revision(&text)))
}

fn unchanged(text: &Option<String>, expected: &Option<String>) -> Result<()> {
    if text.as_deref().map(revision) != *expected {
        return Err(Reason::new(
            Code::SettingsChanged,
            "The configuration was changed elsewhere. Load it again.",
        )
        .into());
    }
    Ok(())
}

/// Whether mail is waiting that the new configuration no longer permits.
async fn blocks(config: &Config, state: &Path) -> Result<bool> {
    let Some(mut reader) = Reader::preview(state).await? else {
        return Ok(false);
    };
    let rows = reader.outbox(None).await?;
    Ok(rows
        .iter()
        .any(|row| delivery::authorize(config, row).is_err()))
}

/// Removes the file unless it was renamed.
struct Temporary(PathBuf);

impl Temporary {
    fn write(&self, text: &str, replaces: &Path) -> Result<()> {
        let mut options = std::fs::OpenOptions::new();
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        let mut file = options.write(true).create_new(true).open(&self.0)?;
        file.write_all(text.as_bytes())?;
        if let Ok(meta) = replaces.metadata() {
            file.set_permissions(meta.permissions())?;
        }
        file.sync_all()?;
        Ok(())
    }
}

impl Drop for Temporary {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

/// Changes only the values that differ, so that comments and order survive.
fn edit(text: &str, new: &File) -> Result<String> {
    let mut doc: DocumentMut = text
        .parse()
        .map_err(|_| invalid("The existing configuration is not valid TOML"))?;
    let root = doc.as_table_mut();
    set(root, "since", new.since.as_deref());
    set(root, "state", new.state.as_deref());
    // Leave out the default, as in a file written by hand.
    let trial = new.trial || root.contains_key("trial");
    set(root, "trial", trial.then_some(new.trial));
    set(
        section(root, "archive")?,
        "directory",
        Some(&new.archive.directory[..]),
    );
    match &new.mail {
        None => {
            root.remove("mail");
        }
        Some(mail) => {
            let table = section(root, "mail")?;
            set(table, "host", Some(&mail.host[..]));
            set(table, "port", Some(i64::from(mail.port)));
            set(table, "encryption", Some(mail.encryption.name()));
            set(table, "username", Some(&mail.username[..]));
            set(table, "from", Some(&mail.from[..]));
            set(table, "to", Some(&mail.to[..]));
            set(table, "notify", mail.notify.as_deref());
        }
    }
    accounts(root, &new.accounts)?;
    let text = doc.to_string();
    // A file with an unusual layout must not lose or mix up a value silently.
    let mut written = Config::input(&text).map_err(invalid)?;
    let position = |a: &AccountInput| new.accounts.iter().position(|b| a.name == b.name);
    written.accounts.sort_by_key(position);
    if written != *new {
        return Err(invalid("The configuration cannot be changed automatically").into());
    }
    Ok(text)
}

fn section<'a>(root: &'a mut Table, name: &str) -> Result<&'a mut dyn TableLike> {
    root.entry(name)
        .or_insert_with(|| Item::Table(Table::new()))
        .as_table_like_mut()
        .with_context(|| format!("Invalid [{name}] section"))
}

fn accounts(root: &mut Table, new: &[AccountInput]) -> Result<()> {
    let item = root
        .entry("accounts")
        .or_insert_with(|| Item::ArrayOfTables(ArrayOfTables::new()));
    if !item.is_array_of_tables() {
        *item = std::mem::take(item)
            .into_array_of_tables()
            .map(Item::ArrayOfTables)
            .map_err(|_| invalid("Invalid accounts"))?;
    }
    let tables = item.as_array_of_tables_mut().context("Invalid accounts")?;
    let name = |table: &Table| table.get("name").and_then(Item::as_str).map(String::from);
    tables.retain(|table| new.iter().any(|a| name(table).as_ref() == Some(&a.name)));
    for account in new {
        if !tables
            .iter()
            .any(|t| name(t).as_ref() == Some(&account.name))
        {
            let mut table = Table::new();
            set(&mut table, "name", Some(&account.name[..]));
            tables.push(table);
        }
        let table = tables
            .iter_mut()
            .find(|t| name(t).as_ref() == Some(&account.name))
            .context("Missing account")?;
        set(table, "provider", Some(account.provider.name()));
        set(table, "username", Some(&account.username[..]));
        set(table, "since", account.since.as_deref());
        set(table, "send_mail", Some(account.send_mail));
    }
    Ok(())
}

fn set(table: &mut dyn TableLike, key: &str, new: Option<impl Into<Value>>) {
    let Some(new) = new.map(Into::into) else {
        table.remove(key);
        return;
    };
    match table.get_mut(key).and_then(Item::as_value_mut) {
        Some(old) if same(old, &new) => (),
        Some(old) => {
            // The decoration holds a comment at the end of the line.
            let decor = old.decor().clone();
            *old = new;
            *old.decor_mut() = decor;
        }
        None => {
            table.insert(key, Item::Value(new));
        }
    }
}

fn same(a: &Value, b: &Value) -> bool {
    (a.as_str(), a.as_integer(), a.as_bool()) == (b.as_str(), b.as_integer(), b.as_bool())
}

#[cfg(test)]
mod tests;

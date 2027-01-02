use std::fs::File;
use std::io::{self, Read, Write};
use std::path::Path;

use anyhow::{Context, Result, ensure};
use chrono::{Datelike, NaiveDate};
use sha2::{Digest, Sha256};

#[cfg(unix)]
mod unix;
#[cfg(unix)]
use unix::Year;
#[cfg(windows)]
mod windows;
#[cfg(windows)]
use windows::Year;

#[cfg(test)]
mod tests;

#[derive(Debug, PartialEq, Eq)]
pub enum Publication {
    Created(String),
    Identical(String),
    Conflict,
}

fn safe(c: char) -> bool {
    c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.')
}

pub fn relative_path(date: NaiveDate, account: &str, number: &str) -> Result<String> {
    ensure!((1..=9999).contains(&date.year()), "Invalid invoice year");
    ensure!(
        super::config::valid_account_name(account),
        "Invalid account name"
    );
    ensure!(!number.trim().is_empty(), "Missing invoice number");
    let number: String = number
        .chars()
        .map(|c| if safe(c) { c } else { '_' })
        .collect();
    Ok(format!("{:04}/{date}_{account}_{number}.pdf", date.year()))
}

// Revalidate stored paths before every read, including after a database restore.
fn location<'a>(root: &Path, relative: &'a str, create: bool) -> Result<(Year, &'a str)> {
    let (year, name) = relative.split_once('/').context("Missing archive year")?;
    ensure!(
        root.is_absolute()
            && year.len() == 4
            && year.bytes().all(|b| b.is_ascii_digit())
            && name.chars().all(safe)
            && name.starts_with(year)
            && name.ends_with(".pdf"),
        "Invalid archive path"
    );
    let (date, rest) = name.split_once('_').context("Missing invoice date")?;
    let (account, number) = rest
        .strip_suffix(".pdf")
        .and_then(|s| s.split_once('_'))
        .context("Missing account or invoice number")?;
    let date = NaiveDate::parse_from_str(date, "%Y-%m-%d").context("Invalid invoice date")?;
    ensure!(
        relative_path(date, account, number)? == relative,
        "Invalid archive path"
    );
    // Normalize trailing separators so they cannot bypass O_NOFOLLOW.
    let root = root.components().collect::<std::path::PathBuf>();
    Ok((Year::open(&root, year, create)?, name))
}

fn validate(bytes: &[u8]) -> Result<()> {
    ensure!(bytes.starts_with(b"%PDF-"), "Missing PDF header");
    ensure!(
        bytes[bytes.len().saturating_sub(1024)..]
            .windows(5)
            .any(|s| s == b"%%EOF"),
        "Missing PDF end marker"
    );
    Ok(())
}

fn digest(bytes: &[u8]) -> String {
    hex::encode(Sha256::digest(bytes))
}

fn read(year: &Year, name: &str) -> Result<Vec<u8>> {
    let mut bytes = Vec::new();
    year.read(name)?.read_to_end(&mut bytes)?;
    Ok(bytes)
}

pub fn exists(root: &Path, relative: &str) -> Result<bool> {
    let check = || -> Result<()> {
        let (year, name) = location(root, relative, false)?;
        year.read(name)?;
        Ok(())
    };
    match check() {
        Ok(()) => Ok(true),
        Err(e)
            if e.downcast_ref::<io::Error>()
                .is_some_and(|io| io.kind() == io::ErrorKind::NotFound) =>
        {
            Ok(false)
        }
        Err(e) => Err(e),
    }
}

pub fn verified_bytes(root: &Path, relative: &str, expected: &str) -> Result<Vec<u8>> {
    let (year, name) = location(root, relative, false)?;
    let bytes = read(&year, name)?;
    ensure!(digest(&bytes) == expected, "Archive checksum mismatch");
    validate(&bytes)?;
    Ok(bytes)
}

pub enum Removal {
    Deleted,
    /// The content is no longer the recorded one, so the file stays.
    Changed,
    Missing,
}

/// Deletes a recorded PDF, and its year folder once that is empty.
pub fn remove(root: &Path, relative: &str, expected: &str) -> Result<Removal> {
    if !exists(root, relative)? {
        return Ok(Removal::Missing);
    }
    let (year, name) = location(root, relative, false)?;
    if digest(&read(&year, name)?) != expected {
        return Ok(Removal::Changed);
    }
    year.remove(name)?;
    drop(year);
    if let Some((folder, _)) = relative.split_once('/') {
        // Fails if other files remain, which is intended.
        let _ = std::fs::remove_dir(root.join(folder));
    }
    Ok(Removal::Deleted)
}

pub fn publish(root: &Path, relative: &str, bytes: &[u8]) -> Result<Publication> {
    validate(bytes)?;
    let (year, name) = location(root, relative, true)?;
    let hash = digest(bytes);
    match stage(&year, name, |file| file.write_all(bytes))? {
        true => Ok(Publication::Created(hash)),
        false if digest(&read(&year, name)?) == hash => Ok(Publication::Identical(hash)),
        false => Ok(Publication::Conflict),
    }
}

// A hard link publishes the synced inode in one operation and cannot replace
// an existing name. Only remove the temporary name after exclusive creation.
fn stage(
    year: &Year,
    name: &str,
    write: impl FnOnce(&mut File) -> io::Result<()>,
) -> io::Result<bool> {
    let temp = format!(".invoice2mail-{:032x}.tmp", rand::random::<u128>());
    let mut file = year.create(&temp)?;
    let written = write(&mut file)
        .and_then(|_| file.flush())
        .and_then(|_| file.sync_all());
    drop(file);
    let linked = written.and_then(|_| match year.link(&temp, name) {
        Ok(()) => Ok(true),
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => Ok(false),
        Err(e) => Err(e),
    });
    year.remove(&temp)?;
    year.sync()?;
    linked
}

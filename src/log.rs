//! Optional log file for scheduled runs, next to the normal output.

use std::fmt::Arguments;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::Path;
use std::sync::{LazyLock, Mutex, OnceLock};

use chrono::Local;
use regex::Regex;

/// A full file moves to `NAME.1`, which replaces the one before.
const LIMIT: u64 = 1_000_000;

static COLORS: LazyLock<Regex> = LazyLock::new(|| Regex::new("\x1b\\[[0-9;]*m").unwrap());
static LOG: OnceLock<Mutex<File>> = OnceLock::new();

/// Prints a line of output and logs it.
#[macro_export]
macro_rules! out {
    ($($arg:tt)*) => {{
        println!($($arg)*);
        $crate::log::record(format_args!($($arg)*));
    }};
}

/// Prints a line of diagnostics and logs it.
#[macro_export]
macro_rules! err {
    ($($arg:tt)*) => {{
        eprintln!($($arg)*);
        $crate::log::record(format_args!($($arg)*));
    }};
}

/// Opens the log for this process. A run without its log is better than no run,
/// so a failure is only reported.
pub fn open(path: &Path) {
    match append(path) {
        Ok(file) => {
            let _ = LOG.set(Mutex::new(file));
            let version = env!("CARGO_PKG_VERSION");
            record(format_args!("invoice2mail {version} started"));
        }
        Err(error) => eprintln!("Cannot write the log file: {error}"),
    }
}

fn append(path: &Path) -> io::Result<File> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    if path
        .metadata()
        .is_ok_and(|meta| meta.is_file() && meta.len() > LIMIT)
    {
        fs::rename(path, path.with_added_extension("1"))?;
    }
    let mut options = OpenOptions::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    options.create(true).append(true).open(path)
}

pub fn record(text: Arguments<'_>) {
    if let Some(file) = LOG.get()
        && let Ok(mut file) = file.lock()
    {
        let _ = write(&mut *file, text);
    }
}

fn write(file: &mut impl Write, text: Arguments<'_>) -> io::Result<()> {
    let now = Local::now().format("%Y-%m-%d %H:%M:%S");
    text.to_string()
        .lines()
        .try_for_each(|line| writeln!(file, "{now} {line}"))
}

/// Receives the diagnostics of `tracing`, one event per call.
pub struct Diagnostics;

impl Write for Diagnostics {
    fn write(&mut self, event: &[u8]) -> io::Result<usize> {
        io::stderr().write_all(event)?;
        let text = String::from_utf8_lossy(event);
        record(format_args!("{}", COLORS.replace_all(&text, "")));
        Ok(event.len())
    }
    fn flush(&mut self) -> io::Result<()> {
        io::stderr().flush()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_file_is_private_appended_and_rotated() {
        let root = std::env::temp_dir().join(format!("invoice2mail-log-{}", rand::random::<u64>()));
        let path = root.join("logs/run.log");
        write(&mut append(&path).unwrap(), format_args!("one\ntwo")).unwrap();
        write(&mut append(&path).unwrap(), format_args!("three")).unwrap();
        let text = fs::read_to_string(&path).unwrap();
        assert_eq!(text.lines().count(), 3);
        assert!(text.ends_with(" three\n"));
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(path.metadata().unwrap().permissions().mode() & 0o777, 0o600);
        }
        assert_eq!(COLORS.replace_all("\x1b[33m WARN\x1b[0m x", ""), " WARN x");
        fs::write(&path, vec![b'x'; LIMIT as usize + 1]).unwrap();
        drop(append(&path).unwrap());
        assert_eq!(path.metadata().unwrap().len(), 0);
        let old = root.join("logs/run.log.1");
        assert_eq!(old.metadata().unwrap().len(), LIMIT + 1);
        fs::remove_dir_all(root).unwrap();
    }
}

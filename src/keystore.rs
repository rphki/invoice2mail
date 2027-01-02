use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{OnceLock, mpsc};
use std::time::{Duration, Instant};

use anyhow::{Context, bail};
#[cfg(target_os = "macos")]
use apple_native_keyring_store::keychain::Store as PlatformStore;
#[cfg(target_os = "linux")]
use dbus_secret_service_keyring_store::Store as PlatformStore;
use keyring_core::{Entry, Error as KeyringError};
use secrecy::{ExposeSecret, SecretString};
use sha2::{Digest, Sha256};
#[cfg(target_os = "windows")]
use windows_native_keyring_store::Store as PlatformStore;

use crate::reason::{Code, Reason};

const LIMIT: Duration = Duration::from_secs(30);
const UNLOCK: &str =
    "Keyring unavailable. Unlock the OS keyring in your desktop session and retry.";
static TIMED_OUT: AtomicBool = AtomicBool::new(false);

fn unavailable(text: impl Into<String>) -> anyhow::Error {
    Reason::new(Code::KeyringUnavailable, text).into()
}

// Native calls can wait for an unlock dialog indefinitely. A Tokio blocking task
// would hold up runtime shutdown even after the receiver timed out.
fn bounded<T: Send + 'static>(
    elapsed: impl FnOnce() -> Duration,
    stalled: &AtomicBool,
    operation: impl FnOnce() -> anyhow::Result<T> + Send + 'static,
) -> anyhow::Result<T> {
    if stalled.load(Ordering::Acquire) {
        bail!(unavailable(UNLOCK));
    }
    let (send, receive) = mpsc::sync_channel(1);
    std::thread::Builder::new()
        .name("keyring".into())
        .spawn(move || {
            let _ = send.send(operation());
        })
        .context("Failed to start keyring worker")?;
    match receive.recv_timeout(LIMIT.saturating_sub(elapsed())) {
        Ok(result) => result,
        Err(mpsc::RecvTimeoutError::Timeout) => {
            stalled.store(true, Ordering::Release);
            bail!(unavailable(format!("Keyring timed out. {UNLOCK}")))
        }
        Err(_) => bail!(unavailable(UNLOCK)),
    }
}

#[derive(Clone, PartialEq, Eq, Hash)]
pub struct Key {
    service: &'static str,
    account: String,
}

impl Key {
    // Length prefixes keep fields unambiguous. A digest bounds the key length
    // and avoids exposing login names in keyring labels.
    pub fn scoped(purpose: &str, fields: &[&str]) -> Self {
        let mut hash = Sha256::new();
        for field in fields {
            hash.update((field.len() as u64).to_be_bytes());
            hash.update(field.as_bytes());
        }
        Self {
            service: "invoice2mail",
            account: format!("{purpose}:{}", hex::encode(hash.finalize())),
        }
    }

    pub fn smtp(host: &str, port: u16, username: &str) -> Self {
        Self::scoped("smtp", &[host, &port.to_string(), username])
    }

    fn access<T: Send + 'static>(
        &self,
        unattended: bool,
        action: impl FnOnce(Entry) -> anyhow::Result<T> + Send + 'static,
    ) -> anyhow::Result<T> {
        let key = self.clone();
        let operation = move || {
            static READY: OnceLock<bool> = OnceLock::new();
            if !READY.get_or_init(|| {
                PlatformStore::new_with_configuration(&Default::default())
                    .map(|store| keyring_core::set_default_store(store))
                    .is_ok()
            }) {
                bail!(unavailable(UNLOCK));
            }
            let entry = Entry::new(key.service, &key.account).map_err(|_| unavailable(UNLOCK))?;
            action(entry)
        };
        if !unattended {
            operation()
        } else {
            let start = Instant::now();
            bounded(|| start.elapsed(), &TIMED_OUT, operation)
        }
    }
}

pub trait Store {
    fn read(&self, key: &Key) -> anyhow::Result<Option<SecretString>>;
    fn write(&self, key: &Key, value: &SecretString) -> anyhow::Result<()>;
    /// Succeeds if there is no such entry.
    fn remove(&self, key: &Key) -> anyhow::Result<()>;
}

/// The operating system's keyring. Somebody can answer its unlock dialog unless
/// the run is unattended.
pub struct Native {
    pub unattended: bool,
}

impl Store for Native {
    fn read(&self, key: &Key) -> anyhow::Result<Option<SecretString>> {
        key.access(self.unattended, |entry| match entry.get_password() {
            Ok(value) => Ok(Some(SecretString::from(value))),
            Err(KeyringError::NoEntry) => Ok(None),
            Err(_) => bail!(unavailable(UNLOCK)),
        })
    }

    fn write(&self, key: &Key, value: &SecretString) -> anyhow::Result<()> {
        let value = value.clone();
        key.access(self.unattended, move |entry| {
            entry
                .set_password(value.expose_secret())
                .map_err(|_| unavailable(UNLOCK))
        })
    }

    fn remove(&self, key: &Key) -> anyhow::Result<()> {
        key.access(self.unattended, |entry| match entry.delete_credential() {
            Ok(()) | Err(KeyringError::NoEntry) => Ok(()),
            Err(_) => bail!(unavailable(UNLOCK)),
        })
    }
}

#[cfg(test)]
#[derive(Default)]
pub struct Memory {
    pub entries: std::cell::RefCell<std::collections::HashMap<Key, SecretString>>,
    pub locked: bool,
    pub fail_writes: bool,
}

#[cfg(test)]
impl Store for Memory {
    fn read(&self, key: &Key) -> anyhow::Result<Option<SecretString>> {
        anyhow::ensure!(!self.locked, "locked");
        Ok(self.entries.borrow().get(key).cloned())
    }
    fn write(&self, key: &Key, value: &SecretString) -> anyhow::Result<()> {
        anyhow::ensure!(!self.fail_writes, "write failed");
        self.entries.borrow_mut().insert(key.clone(), value.clone());
        Ok(())
    }
    fn remove(&self, key: &Key) -> anyhow::Result<()> {
        self.entries.borrow_mut().remove(key);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn separate_services_and_smtp_identities() {
        let key = Key::smtp("smtp.example", 587, "user");
        assert!(key.service == "invoice2mail");
        assert!(key != Key::smtp("smtp.example", 465, "user"));
        assert!(key != Key::smtp("other.example", 587, "user"));
        assert!(key != Key::smtp("smtp.example", 587, "other"));

        assert!(Key::scoped("password", &["a:b", "c"]) != Key::scoped("password", &["a", "b:c"]));
    }

    #[test]
    fn stalled_backend_does_not_hold_up_shutdown() {
        const CHILD: &str = "INVOICE2MAIL_TEST_STALLED_WORKER";
        if std::env::var_os(CHILD).is_some() {
            assert_eq!(LIMIT, Duration::from_secs(30));
            let stalled = AtomicBool::new(false);
            // Advance directly to the deadline without sleeping for 30 seconds.
            let (started, ready) = mpsc::channel();
            let result = bounded::<()>(
                || {
                    ready.recv().unwrap();
                    LIMIT
                },
                &stalled,
                move || {
                    started.send(()).unwrap();
                    loop {
                        std::thread::park();
                    }
                },
            );
            assert!(result.unwrap_err().to_string().contains("Unlock"));
            assert!(bounded::<()>(|| panic!("must fail fast"), &stalled, || Ok(())).is_err());
            return;
        }
        let mut child = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "keystore::tests::stalled_backend_does_not_hold_up_shutdown",
            ])
            .env(CHILD, "1")
            .stdout(std::process::Stdio::null())
            .spawn()
            .unwrap();
        let start = Instant::now();
        loop {
            if let Some(status) = child.try_wait().unwrap() {
                assert!(status.success());
                break;
            }
            if start.elapsed() > Duration::from_secs(5) {
                child.kill().unwrap();
                child.wait().unwrap();
                panic!("stalled keyring delayed process shutdown");
            }
            std::thread::sleep(Duration::from_millis(10));
        }
    }
}

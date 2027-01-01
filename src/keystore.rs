use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{OnceLock, mpsc};
use std::time::{Duration, Instant};

use anyhow::{Context, anyhow, bail};
#[cfg(target_os = "macos")]
use apple_native_keyring_store::keychain::Store as PlatformStore;
#[cfg(target_os = "linux")]
use dbus_secret_service_keyring_store::Store as PlatformStore;
use keyring_core::{Entry, Error as KeyringError};
use secrecy::{ExposeSecret, SecretString};
use sha2::{Digest, Sha256};
#[cfg(target_os = "windows")]
use windows_native_keyring_store::Store as PlatformStore;

const LIMIT: Duration = Duration::from_secs(30);
const UNLOCK: &str =
    "Keyring unavailable. Unlock the OS keyring in your desktop session and retry.";
static TIMED_OUT: AtomicBool = AtomicBool::new(false);

// Native calls can wait for an unlock dialog indefinitely. A Tokio blocking task
// would hold up runtime shutdown even after the receiver timed out.
fn bounded<T: Send + 'static>(
    elapsed: impl FnOnce() -> Duration,
    stalled: &AtomicBool,
    operation: impl FnOnce() -> anyhow::Result<T> + Send + 'static,
) -> anyhow::Result<T> {
    if stalled.load(Ordering::Acquire) {
        bail!("{UNLOCK}");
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
            bail!("Keyring timed out. {UNLOCK}")
        }
        Err(_) => bail!("{UNLOCK}"),
    }
}

#[derive(Clone, PartialEq, Eq, Hash)]
pub struct Key {
    service: &'static str,
    account: String,
}

impl Key {
    pub fn legacy(account: &str) -> Self {
        Self {
            service: "papermill",
            account: account.into(),
        }
    }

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

    #[allow(dead_code)] // Used by SMTP delivery in IM-0008.
    pub fn smtp(host: &str, port: u16, username: &str) -> Self {
        Self::scoped("smtp", &[host, &port.to_string(), username])
    }

    fn access<T: Send + 'static>(
        &self,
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
                bail!("{UNLOCK}");
            }
            let entry = Entry::new(key.service, &key.account).map_err(|_| anyhow!(UNLOCK))?;
            action(entry)
        };
        if crate::tty::require().is_ok() {
            operation()
        } else {
            let start = Instant::now();
            bounded(|| start.elapsed(), &TIMED_OUT, operation)
        }
    }

    pub fn delete(&self) -> anyhow::Result<bool> {
        self.access(|entry| match entry.delete_credential() {
            Ok(()) => Ok(true),
            Err(KeyringError::NoEntry) => Ok(false),
            Err(_) => bail!("{UNLOCK}"),
        })
    }

    pub fn rename(&self, new: &Key) -> anyhow::Result<bool> {
        if self == new {
            return Ok(false);
        }
        let Some(value) = Native.read(self)? else {
            return Ok(false);
        };
        Native.write(new, &value)?;
        self.delete()
    }
}

pub trait Store {
    fn read(&self, key: &Key) -> anyhow::Result<Option<SecretString>>;
    fn write(&self, key: &Key, value: &SecretString) -> anyhow::Result<()>;
}

pub struct Native;

impl Store for Native {
    fn read(&self, key: &Key) -> anyhow::Result<Option<SecretString>> {
        key.access(|entry| match entry.get_password() {
            Ok(value) => Ok(Some(SecretString::from(value))),
            Err(KeyringError::NoEntry) => Ok(None),
            Err(_) => bail!("{UNLOCK}"),
        })
    }

    fn write(&self, key: &Key, value: &SecretString) -> anyhow::Result<()> {
        let value = value.clone();
        key.access(move |entry| {
            entry
                .set_password(value.expose_secret())
                .map_err(|_| anyhow!(UNLOCK))
        })
    }
}

pub fn sink_account(instance_name: &str) -> String {
    format!("sink:{instance_name}")
}
pub fn source_account(instance_name: &str) -> String {
    format!("source:{instance_name}")
}
pub fn read_secret(account: &str) -> anyhow::Result<Option<SecretString>> {
    Native.read(&Key::legacy(account))
}
pub fn write_secret(account: &str, value: &SecretString) -> anyhow::Result<()> {
    Native.write(&Key::legacy(account), value)
}
pub fn delete(account: &str) -> anyhow::Result<bool> {
    Key::legacy(account).delete()
}
pub fn rename(old: &str, new: &str) -> anyhow::Result<bool> {
    Key::legacy(old).rename(&Key::legacy(new))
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
        assert!(key != Key::legacy(&key.account));
        assert!(Key::scoped("password", &["a:b", "c"]) != Key::scoped("password", &["a", "b:c"]));
    }

    #[test]
    fn stalled_backend_does_not_hold_up_shutdown() {
        const CHILD: &str = "PAPERMILL_TEST_STALLED_WORKER";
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

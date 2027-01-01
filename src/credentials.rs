use anyhow::{Context, anyhow};
use inquire::{Password, PasswordDisplayMode};
use secrecy::SecretString;

use crate::keystore::{Key, Native, Store};
use crate::sources::{Login, Source, SourceError, SourceKind};
use crate::tty;

pub struct UsernamePasswordCredentials {
    pub username: String,
    pub password: SecretString,
}

pub struct Account<'a> {
    pub kind: SourceKind,
    pub name: &'a str,
    pub username: &'a str,
}

impl Account<'_> {
    fn key(&self, purpose: &str, username: &str) -> Key {
        Key::scoped(purpose, &[self.kind.name(), self.name, username])
    }

    fn stored(&self, store: &impl Store) -> anyhow::Result<Option<UsernamePasswordCredentials>> {
        Ok(store
            .read(&self.key("password", self.username))?
            .map(|password| UsernamePasswordCredentials {
                username: self.username.to_owned(),
                password,
            }))
    }

    pub async fn run<T>(
        &self,
        mode: Mode,
        operation: impl AsyncFnMut(Box<dyn Source>) -> Result<T, SourceError>,
    ) -> Result<T, SourceError> {
        self.authenticate(&Native, mode, &mut Portal(self), operation)
            .await
    }

    async fn authenticate<A: Authentication, T>(
        &self,
        store: &impl Store,
        mode: Mode,
        auth: &mut A,
        mut operation: impl AsyncFnMut(A::Session) -> Result<T, SourceError>,
    ) -> Result<T, SourceError> {
        let interactive = auth.interactive();
        let stored = self.stored(store)?;
        let mut pending = stored.is_none();
        let mut credentials = match stored {
            Some(creds) => creds,
            None if interactive => auth.prompt()?,
            None => {
                return Err(anyhow!(
                    "[{}] Missing credentials. Run interactively to set them.",
                    self.name
                )
                .into());
            }
        };
        let device_key = self.key("device", &credentials.username);
        let mut device = if self.kind == SourceKind::O2 {
            store.read(&device_key)?
        } else {
            None
        };
        let mut can_replace = interactive;
        let mut retried = false;
        loop {
            let login = Login {
                credentials: &credentials,
                device: device.as_ref(),
                interactive,
            };
            let result = match auth.connect(login).await {
                Ok((source, updated)) => {
                    if let Some(value) = updated {
                        if !matches!(mode, Mode::Preview) {
                            store.write(&device_key, &value).with_context(|| {
                                format!("[{}] Failed to save O2 device credential", self.name)
                            })?;
                        }
                        device = Some(value);
                    }
                    if pending && !matches!(mode, Mode::Preview) {
                        store.write(
                            &self.key("password", &credentials.username),
                            &credentials.password,
                        )?;
                        pending = false;
                    }
                    operation(source).await
                }
                Err(SourceError::InvalidPassword) if can_replace => {
                    can_replace = false;
                    credentials.password = auth.replacement()?;
                    pending = true;
                    continue;
                }
                Err(error) => Err(error),
            };
            match result {
                Err(SourceError::InvalidSession) if !retried => retried = true,
                other => return other,
            }
        }
    }
}

trait Authentication {
    type Session;
    fn interactive(&self) -> bool;
    fn prompt(&self) -> anyhow::Result<UsernamePasswordCredentials>;
    fn replacement(&self) -> anyhow::Result<SecretString>;
    async fn connect(
        &mut self,
        login: Login<'_>,
    ) -> Result<(Self::Session, Option<SecretString>), SourceError>;
}

struct Portal<'a>(&'a Account<'a>);

impl Authentication for Portal<'_> {
    type Session = Box<dyn Source>;
    fn interactive(&self) -> bool {
        tty::require().is_ok()
    }

    fn prompt(&self) -> anyhow::Result<UsernamePasswordCredentials> {
        tty::require()?;
        let username = self.0.username.to_owned();
        let password = prompt_password(self.0.name)?;
        Ok(UsernamePasswordCredentials { username, password })
    }

    fn replacement(&self) -> anyhow::Result<SecretString> {
        eprintln!("[{}] Password rejected. Enter a replacement.", self.0.name);
        prompt_password(self.0.name)
    }

    async fn connect(
        &mut self,
        login: Login<'_>,
    ) -> Result<(Self::Session, Option<SecretString>), SourceError> {
        self.0.kind.build(login).await
    }
}

fn prompt_password(name: &str) -> anyhow::Result<SecretString> {
    tty::require()?;
    let raw = Password::new(&format!("[{name}] password:"))
        .with_display_mode(PasswordDisplayMode::Hidden)
        .without_confirmation()
        .prompt()
        .context("Failed to read password")?;
    Ok(SecretString::from(raw))
}

#[derive(Clone, Copy)]
pub enum Mode {
    Normal,
    Preview,
}

impl Mode {
    pub fn for_run(dry_run: bool) -> Self {
        if dry_run { Self::Preview } else { Self::Normal }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use secrecy::ExposeSecret;
    use std::{cell::RefCell, collections::HashMap};

    #[derive(Default)]
    struct Memory {
        entries: RefCell<HashMap<Key, SecretString>>,
        locked: bool,
        fail_writes: bool,
    }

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
    }

    #[derive(Default)]
    struct Fake {
        interactive: bool,
        attempts: usize,
        rejected: usize,
        refresh: Option<&'static str>,
        expected_device: Option<&'static str>,
    }

    impl Authentication for Fake {
        type Session = ();
        fn interactive(&self) -> bool {
            self.interactive
        }
        fn prompt(&self) -> anyhow::Result<UsernamePasswordCredentials> {
            assert!(self.interactive);
            Ok(UsernamePasswordCredentials {
                username: "login".into(),
                password: SecretString::from("first"),
            })
        }
        fn replacement(&self) -> anyhow::Result<SecretString> {
            assert!(self.interactive);
            Ok(SecretString::from("second"))
        }
        async fn connect(
            &mut self,
            login: Login<'_>,
        ) -> Result<((), Option<SecretString>), SourceError> {
            self.attempts += 1;
            assert_eq!(login.interactive, self.interactive);
            assert!(login.device.map(ExposeSecret::expose_secret) == self.expected_device);
            if self.attempts <= self.rejected {
                return Err(SourceError::InvalidPassword);
            }
            Ok(((), self.refresh.map(SecretString::from)))
        }
    }

    const ACCOUNT: Account<'static> = Account {
        kind: SourceKind::O2,
        name: "work",
        username: "login",
    };
    async fn success(_: ()) -> Result<(), SourceError> {
        Ok(())
    }

    #[tokio::test]
    async fn missing_and_locked_are_distinct_and_never_request_background_input() {
        let mut auth = Fake::default();
        let mut store = Memory::default();
        let missing = ACCOUNT
            .authenticate(&store, Mode::Normal, &mut auth, success)
            .await
            .unwrap_err();
        assert!(missing.to_string().contains("interactively"));
        store.locked = true;
        auth.interactive = true;
        let locked = ACCOUNT
            .authenticate(&store, Mode::Normal, &mut auth, success)
            .await
            .unwrap_err();
        assert_eq!(locked.to_string(), "locked");
        assert_eq!(auth.attempts, 0);
    }

    #[tokio::test]
    async fn reuse_verified_password_and_isolate_device_refresh() {
        let store = Memory::default();
        let other = Account {
            kind: SourceKind::O2,
            name: "home",
            username: "login",
        };
        for (account, value) in [(&ACCOUNT, "a"), (&other, "b")] {
            let mut auth = Fake {
                interactive: true,
                refresh: Some(value),
                ..Default::default()
            };
            account
                .authenticate(&store, Mode::Normal, &mut auth, success)
                .await
                .unwrap();
        }
        let mut auth = Fake {
            expected_device: Some("a"),
            refresh: Some("new"),
            ..Default::default()
        };
        ACCOUNT
            .authenticate(&store, Mode::Normal, &mut auth, success)
            .await
            .unwrap();
        for (account, value) in [(&ACCOUNT, "new"), (&other, "b")] {
            assert!(
                store
                    .read(&account.key("device", "login"))
                    .unwrap()
                    .unwrap()
                    .expose_secret()
                    == value
            );
        }
        assert!(
            store
                .read(&ACCOUNT.key("device", "other"))
                .unwrap()
                .is_none()
        );
    }

    #[tokio::test]
    async fn replace_only_after_success_and_never_in_preview() {
        let mut store = Memory::default();
        let mut auth = Fake {
            interactive: true,
            ..Default::default()
        };
        ACCOUNT
            .authenticate(&store, Mode::Normal, &mut auth, success)
            .await
            .unwrap();
        for (mode, rejected, expected) in [
            (Mode::Normal, 2, "first"),
            (Mode::Preview, 1, "first"),
            (Mode::Normal, 1, "second"),
        ] {
            store.fail_writes = matches!(mode, Mode::Preview);
            let mut auth = Fake {
                interactive: true,
                rejected,
                refresh: Some("fresh"),
                ..Default::default()
            };
            let result = ACCOUNT.authenticate(&store, mode, &mut auth, success).await;
            assert_eq!(result.is_ok(), rejected == 1);
            assert_eq!(auth.attempts, 2);
            assert!(
                ACCOUNT
                    .stored(&store)
                    .unwrap()
                    .unwrap()
                    .password
                    .expose_secret()
                    == expected
            );
        }
    }

    #[tokio::test]
    async fn stop_after_second_session_failure_without_replacing_password() {
        let mut store = Memory::default();
        let mut auth = Fake {
            interactive: true,
            ..Default::default()
        };
        ACCOUNT
            .authenticate(&store, Mode::Normal, &mut auth, success)
            .await
            .unwrap();
        store.fail_writes = true;
        let mut auth = Fake::default();
        let result = ACCOUNT
            .authenticate(&store, Mode::Normal, &mut auth, async |_| {
                Err::<(), _>(SourceError::InvalidSession)
            })
            .await;
        assert!(matches!(result, Err(SourceError::InvalidSession)));
        assert_eq!(auth.attempts, 2);
        assert!(
            ACCOUNT
                .stored(&store)
                .unwrap()
                .unwrap()
                .password
                .expose_secret()
                == "first"
        );
    }

    #[tokio::test]
    async fn a_changed_login_never_reuses_the_previous_password() {
        let store = Memory::default();
        let mut auth = Fake {
            interactive: true,
            ..Default::default()
        };
        ACCOUNT
            .authenticate(&store, Mode::Normal, &mut auth, success)
            .await
            .unwrap();
        let other = Account {
            username: "other",
            ..ACCOUNT
        };
        assert!(other.stored(&store).unwrap().is_none());
    }

    #[tokio::test]
    async fn report_failed_device_write_and_keep_preview_read_only() {
        let store = Memory {
            fail_writes: true,
            ..Default::default()
        };
        let mut auth = Fake {
            interactive: true,
            refresh: Some("fresh"),
            ..Default::default()
        };
        ACCOUNT
            .authenticate(&store, Mode::Preview, &mut auth, success)
            .await
            .unwrap();
        let error = ACCOUNT
            .authenticate(&store, Mode::Normal, &mut auth, success)
            .await
            .unwrap_err();
        assert!(
            error
                .to_string()
                .contains("[work] Failed to save O2 device")
        );
        assert!(store.entries.borrow().is_empty());
    }
}

use anyhow::Context;
use secrecy::SecretString;

use crate::keystore::{Key, Native, Store};
use crate::prompt::{Prompt, Secret};
use crate::reason::{Code, Reason};
use crate::sources::{Login, Source, SourceError, SourceKind};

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

    /// Removes the password and the O2 device credential.
    pub fn forget(&self, store: &impl Store) -> anyhow::Result<()> {
        store.remove(&self.key("password", self.username))?;
        store.remove(&self.key("device", self.username))
    }

    pub async fn run<T>(
        &self,
        mode: Mode,
        user: Option<&dyn Prompt>,
        operation: impl AsyncFnMut(Box<dyn Source>) -> Result<T, SourceError>,
    ) -> Result<T, SourceError> {
        let store = Native {
            unattended: user.is_none(),
        };
        self.authenticate(&store, mode, user, &mut Portal(self.kind), operation)
            .await
    }

    async fn authenticate<A: Authentication, T>(
        &self,
        store: &impl Store,
        mode: Mode,
        user: Option<&dyn Prompt>,
        auth: &mut A,
        mut operation: impl AsyncFnMut(A::Session) -> Result<T, SourceError>,
    ) -> Result<T, SourceError> {
        let ask = async |user: &dyn Prompt, rejected| {
            let account = self.name;
            user.secret(Secret::Portal { account, rejected }).await
        };
        let stored = self.stored(store)?;
        let mut pending = stored.is_none();
        let mut credentials = match (stored, user) {
            (Some(creds), _) => creds,
            (None, Some(user)) => UsernamePasswordCredentials {
                username: self.username.to_owned(),
                password: ask(user, false).await?,
            },
            (None, None) => {
                let text = format!(
                    "[{}] Missing credentials. Run interactively to set them.",
                    self.name
                );
                return Err(SourceError::Other(
                    Reason::new(Code::PasswordMissing, text).into(),
                ));
            }
        };
        let device_key = self.key("device", &credentials.username);
        let mut device = if self.kind == SourceKind::O2 {
            store.read(&device_key)?
        } else {
            None
        };
        let mut replacement = user;
        let mut retried = false;
        loop {
            let login = Login {
                account: self.name,
                credentials: &credentials,
                device: device.as_ref(),
                user,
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
                Err(SourceError::InvalidPassword) if replacement.is_some() => {
                    if let Some(user) = replacement.take() {
                        credentials.password = ask(user, true).await?;
                    }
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
    async fn connect(
        &mut self,
        login: Login<'_>,
    ) -> Result<(Self::Session, Option<SecretString>), SourceError>;
}

struct Portal(SourceKind);

impl Authentication for Portal {
    type Session = Box<dyn Source>;

    async fn connect(
        &mut self,
        login: Login<'_>,
    ) -> Result<(Self::Session, Option<SecretString>), SourceError> {
        self.0.build(login).await
    }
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
    use crate::keystore::Memory;
    use crate::prompt::fake::Answers;
    use secrecy::ExposeSecret;

    #[derive(Default)]
    struct Fake {
        attempts: usize,
        rejected: usize,
        refresh: Option<&'static str>,
        expected_device: Option<&'static str>,
    }

    impl Authentication for Fake {
        type Session = ();
        async fn connect(
            &mut self,
            login: Login<'_>,
        ) -> Result<((), Option<SecretString>), SourceError> {
            self.attempts += 1;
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
        let user = Answers::new("first", "second");
        let mut auth = Fake::default();
        let mut store = Memory::default();
        let missing = ACCOUNT
            .authenticate(&store, Mode::Normal, None, &mut auth, success)
            .await
            .unwrap_err();
        assert!(missing.to_string().contains("interactively"));
        store.locked = true;
        let locked = ACCOUNT
            .authenticate(&store, Mode::Normal, Some(&user), &mut auth, success)
            .await
            .unwrap_err();
        assert_eq!(locked.to_string(), "locked");
        assert!(user.asked.lock().unwrap().is_empty());
        assert_eq!(auth.attempts, 0);
    }

    #[tokio::test]
    async fn reuse_verified_password_and_isolate_device_refresh() {
        let user = Answers::new("first", "second");
        let store = Memory::default();
        let other = Account {
            kind: SourceKind::O2,
            name: "home",
            username: "login",
        };
        for (account, value) in [(&ACCOUNT, "a"), (&other, "b")] {
            let mut auth = Fake {
                refresh: Some(value),
                ..Default::default()
            };
            account
                .authenticate(&store, Mode::Normal, Some(&user), &mut auth, success)
                .await
                .unwrap();
        }
        let mut auth = Fake {
            expected_device: Some("a"),
            refresh: Some("new"),
            ..Default::default()
        };
        ACCOUNT
            .authenticate(&store, Mode::Normal, None, &mut auth, success)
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
        let user = Answers::new("first", "second");
        let mut store = Memory::default();
        let mut auth = Fake {
            ..Default::default()
        };
        ACCOUNT
            .authenticate(&store, Mode::Normal, Some(&user), &mut auth, success)
            .await
            .unwrap();
        for (mode, rejected, expected) in [
            (Mode::Normal, 2, "first"),
            (Mode::Preview, 1, "first"),
            (Mode::Normal, 1, "second"),
        ] {
            store.fail_writes = matches!(mode, Mode::Preview);
            let mut auth = Fake {
                rejected,
                refresh: Some("fresh"),
                ..Default::default()
            };
            let result = ACCOUNT
                .authenticate(&store, mode, Some(&user), &mut auth, success)
                .await;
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
        let user = Answers::new("first", "second");
        let mut store = Memory::default();
        let mut auth = Fake {
            ..Default::default()
        };
        ACCOUNT
            .authenticate(&store, Mode::Normal, Some(&user), &mut auth, success)
            .await
            .unwrap();
        store.fail_writes = true;
        let mut auth = Fake::default();
        let result = ACCOUNT
            .authenticate(&store, Mode::Normal, None, &mut auth, async |_| {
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
        let user = Answers::new("first", "second");
        let store = Memory::default();
        let mut auth = Fake {
            ..Default::default()
        };
        ACCOUNT
            .authenticate(&store, Mode::Normal, Some(&user), &mut auth, success)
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
        let user = Answers::new("first", "second");
        let store = Memory {
            fail_writes: true,
            ..Default::default()
        };
        let mut auth = Fake {
            refresh: Some("fresh"),
            ..Default::default()
        };
        ACCOUNT
            .authenticate(&store, Mode::Preview, Some(&user), &mut auth, success)
            .await
            .unwrap();
        let error = ACCOUNT
            .authenticate(&store, Mode::Normal, Some(&user), &mut auth, success)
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

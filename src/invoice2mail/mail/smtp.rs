use std::time::Duration;

use anyhow::{Result, anyhow, bail};
use lettre::transport::smtp::Error;
use lettre::transport::smtp::authentication::{Credentials, Mechanism};
use lettre::transport::smtp::client::{AsyncSmtpConnection, TlsParameters, TlsParametersBuilder};
use lettre::transport::smtp::extension::ClientId;
use secrecy::{ExposeSecret, SecretString};
use tokio::time::timeout;

use super::{Encoded, MAX_MESSAGE, Outcome, Post};
use crate::invoice2mail::config::{Encryption, Mail};
use crate::keystore::{Key, Native, Store};
use crate::prompt::{Prompt, Secret};
use crate::reason::{Code, Reason};

const CONNECT: Duration = Duration::from_secs(60);
// RFC 5321 allows the server ten minutes for the reply that follows the data.
const SUBMIT: Duration = Duration::from_secs(600);
const GOODBYE: Duration = Duration::from_secs(5);

struct Session {
    connection: AsyncSmtpConnection,
    limit: usize,
}

enum Refusal {
    Password,
    Other(anyhow::Error),
}

// Replies can quote the login or the message. Only the code leaves this module.
fn describe(stage: &str, error: &Error) -> Refusal {
    Refusal::Other(match error.status() {
        Some(code) => anyhow!("{stage} (SMTP {code})"),
        None => anyhow!("{stage}"),
    })
}

pub struct Mailer<'a, S = Native> {
    mail: &'a Mail,
    pub(super) store: S,
    user: Option<&'a dyn Prompt>,
    tls: TlsParametersBuilder,
    password: Option<SecretString>,
    session: Option<Session>,
}

impl<'a> Mailer<'a> {
    pub fn new(mail: &'a Mail, user: Option<&'a dyn Prompt>) -> Self {
        let store = Native {
            unattended: user.is_none(),
        };
        let tls = TlsParameters::builder(mail.host.clone());
        Mailer::with(mail, store, user, tls)
    }
}

impl<'a, S: Store> Mailer<'a, S> {
    pub(super) fn with(
        mail: &'a Mail,
        store: S,
        user: Option<&'a dyn Prompt>,
        tls: TlsParametersBuilder,
    ) -> Self {
        Self {
            mail,
            store,
            user,
            tls,
            password: None,
            session: None,
        }
    }

    async fn open(&self, password: &SecretString) -> Result<Session, Refusal> {
        let tls = self.tls.clone().build().map_err(|_| {
            Refusal::Other(anyhow!("Cannot prepare TLS for the configured mail.host"))
        })?;
        let server = (self.mail.host.as_str(), self.mail.port);
        let hello = ClientId::default();
        let mut connection = match self.mail.encryption {
            Encryption::Tls => {
                AsyncSmtpConnection::connect_tokio1(server, None, &hello, Some(tls), None)
                    .await
                    .map_err(|e| {
                        describe(
                            "Cannot open a verified TLS connection to the SMTP server",
                            &e,
                        )
                    })?
            }
            Encryption::StartTls => {
                let mut plain =
                    AsyncSmtpConnection::connect_tokio1(server, None, &hello, None, None)
                        .await
                        .map_err(|e| describe("Cannot connect to the SMTP server", &e))?;
                plain.starttls(tls, &hello).await.map_err(|e| {
                    describe(
                        "The SMTP server did not complete a verified STARTTLS upgrade",
                        &e,
                    )
                })?;
                plain
            }
        };
        if !connection.is_encrypted() {
            return Err(Refusal::Other(anyhow!("SMTP connection is not encrypted")));
        }
        // lettre does not expose SIZE. Repeating EHLO is permitted at any time.
        let reply = connection
            .command(format!("EHLO {hello}\r\n"))
            .await
            .map_err(|e| describe("The SMTP server rejected the greeting", &e))?;
        // Zero or no value means that the server states no fixed maximum.
        let advertised = reply
            .message()
            .filter_map(|line| {
                let (keyword, value) = line.trim().split_once(' ')?;
                keyword.eq_ignore_ascii_case("SIZE").then_some(value)
            })
            .find_map(|value| value.trim().parse::<usize>().ok())
            .filter(|&size| size > 0);
        let credentials = Credentials::new(
            self.mail.username.clone(),
            password.expose_secret().to_owned(),
        );
        connection
            .auth(&[Mechanism::Plain, Mechanism::Login], &credentials)
            .await
            .map_err(|e| match e.status().map(u16::from) {
                Some(535) => Refusal::Password,
                _ => describe("SMTP sign-in failed", &e),
            })?;
        Ok(Session {
            connection,
            limit: advertised.unwrap_or(MAX_MESSAGE).min(MAX_MESSAGE),
        })
    }
}

impl<S: Store> Post for Mailer<'_, S> {
    async fn ready(&mut self) -> Result<usize> {
        // Servers may close a session between messages. Notice it here, where
        // nothing is in flight, instead of reporting an unknown outcome later.
        if let Some(mut session) = self.session.take()
            && matches!(
                timeout(CONNECT, session.connection.test_connected()).await,
                Ok(true)
            )
        {
            return Ok(self.session.insert(session).limit);
        }
        let key = Key::smtp(&self.mail.host, self.mail.port, &self.mail.username);
        let mut unsaved = false;
        let mut password = match self.password.clone() {
            Some(password) => password,
            None => match (self.store.read(&key)?, self.user) {
                (Some(password), _) => password,
                (None, Some(user)) => {
                    unsaved = true;
                    user.secret(Secret::Smtp { rejected: false }).await?
                }
                (None, None) => bail!(Reason::new(
                    Code::MailPasswordMissing,
                    "Missing SMTP password. Run interactively to set it."
                )),
            },
        };
        let mut replacement = self.user;
        loop {
            let result = timeout(CONNECT, self.open(&password))
                .await
                .unwrap_or_else(|_| {
                    Err(Refusal::Other(anyhow!(
                        "The SMTP server did not respond in time"
                    )))
                });
            match result {
                Ok(session) => {
                    if unsaved {
                        self.store.write(&key, &password)?;
                    }
                    self.password = Some(password);
                    return Ok(self.session.insert(session).limit);
                }
                Err(Refusal::Password) => match replacement.take() {
                    Some(user) => {
                        password = user.secret(Secret::Smtp { rejected: true }).await?;
                        unsaved = true;
                    }
                    None => bail!(Reason::new(
                        Code::MailPasswordRejected,
                        "SMTP password rejected. Run interactively to replace it."
                    )),
                },
                Err(Refusal::Other(error)) => return Err(error),
            }
        }
    }

    async fn submit(&mut self, message: &Encoded) -> Outcome {
        let Some(mut session) = self.session.take() else {
            return Outcome::Unknown;
        };
        let sent = session.connection.send(&message.envelope, &message.bytes);
        match timeout(SUBMIT, sent).await {
            Ok(Ok(_)) => {
                self.session = Some(session);
                Outcome::Accepted
            }
            Ok(Err(error)) => error
                .status()
                .map_or(Outcome::Unknown, |code| Outcome::Rejected(code.into())),
            Err(_) => Outcome::Unknown,
        }
    }

    async fn close(&mut self) {
        if let Some(mut session) = self.session.take() {
            let _ = timeout(GOODBYE, session.connection.quit()).await;
        }
    }
}

use anyhow::Result;
use async_trait::async_trait;
use secrecy::SecretString;

use crate::reason::Code;

/// Which secret is needed. `rejected` asks for a replacement.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Secret<'a> {
    Portal { account: &'a str, rejected: bool },
    SmsCode { account: &'a str },
    Smtp { rejected: bool },
}

/// What a confirmation is about, for a front end with texts of its own.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Topic<'a> {
    Resend {
        id: i64,
        number: &'a str,
        recipient: &'a str,
    },
    /// Queued mail of one account that the configuration no longer permits.
    Discard {
        account: &'a str,
        cause: Code,
        /// The earlier recipient, only if its change is the cause.
        recipient: Option<&'a str>,
        pending: usize,
        uncertain: usize,
    },
    /// Saved passwords of an account, or of the mail server without a name.
    Forget {
        account: Option<&'a str>,
    },
    Reset,
    DiscardTrial {
        invoices: usize,
    },
}

pub struct Question<'a> {
    pub topic: Topic<'a>,
    pub text: String,
}

/// Asks the person in front of the program. Code that may need an answer takes
/// `Option<&dyn Prompt>`. `None` means that the run is unattended.
#[async_trait]
pub trait Prompt: Send + Sync {
    async fn secret(&self, secret: Secret<'_>) -> Result<SecretString>;
    async fn confirm(&self, question: &Question<'_>) -> Result<bool>;
    /// Settings that are not saved yet. Only the app can supply them.
    async fn settings(&self) -> Result<serde_json::Value> {
        anyhow::bail!("This option requires --json")
    }
}

#[cfg(test)]
pub mod fake {
    use super::*;
    use std::sync::Mutex;

    /// Gives the same answers every time and records the questions.
    pub struct Answers {
        pub first: &'static str,
        pub replacement: &'static str,
        pub confirm: bool,
        pub asked: Mutex<Vec<String>>,
    }

    impl Answers {
        pub fn new(first: &'static str, replacement: &'static str) -> Self {
            Self {
                first,
                replacement,
                confirm: true,
                asked: Mutex::default(),
            }
        }
    }

    #[async_trait]
    impl Prompt for Answers {
        async fn secret(&self, secret: Secret<'_>) -> Result<SecretString> {
            self.asked.lock().unwrap().push(format!("{secret:?}"));
            Ok(SecretString::from(match secret {
                Secret::Portal { rejected: true, .. } | Secret::Smtp { rejected: true } => {
                    self.replacement
                }
                _ => self.first,
            }))
        }
        async fn confirm(&self, question: &Question<'_>) -> Result<bool> {
            self.asked.lock().unwrap().push(question.text.clone());
            Ok(self.confirm)
        }
    }
}

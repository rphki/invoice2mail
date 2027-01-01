use anyhow::Result;
use async_trait::async_trait;
use secrecy::SecretString;

/// Which secret is needed. `rejected` asks for a replacement.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Secret<'a> {
    Portal { account: &'a str, rejected: bool },
    SmsCode { account: &'a str },
    Smtp { rejected: bool },
}

/// Asks the person in front of the program. Code that may need an answer takes
/// `Option<&dyn Prompt>`. `None` means that the run is unattended.
#[async_trait]
pub trait Prompt: Send + Sync {
    async fn secret(&self, secret: Secret<'_>) -> Result<SecretString>;
    async fn confirm(&self, question: &str) -> Result<bool>;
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
        async fn confirm(&self, question: &str) -> Result<bool> {
            self.asked.lock().unwrap().push(question.into());
            Ok(self.confirm)
        }
    }
}

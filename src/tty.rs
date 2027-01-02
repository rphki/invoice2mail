use std::io::{self, IsTerminal};

use anyhow::{Context, Result};
use async_trait::async_trait;
use inquire::{Confirm, Password, PasswordDisplayMode};
use secrecy::SecretString;

use crate::prompt::{Prompt, Question, Secret};

pub struct Terminal;

impl Terminal {
    /// Returns nothing if standard input is not a terminal, as in a scheduled job.
    pub fn attached() -> Option<Self> {
        io::stdin().is_terminal().then_some(Self)
    }
}

// Reading blocks the thread. That is fine for a program with a single task.
#[async_trait]
impl Prompt for Terminal {
    async fn secret(&self, secret: Secret<'_>) -> Result<SecretString> {
        let (name, what, rejected) = match secret {
            Secret::Portal { account, rejected } => (account, "password", rejected),
            Secret::SmsCode { account } => (account, "SMS code", false),
            Secret::Smtp { rejected } => ("mail", "SMTP password", rejected),
        };
        if rejected {
            eprintln!("[{name}] {what} rejected. Enter a replacement.");
        }
        let raw = Password::new(&format!("[{name}] {what}:"))
            .with_display_mode(PasswordDisplayMode::Hidden)
            .without_confirmation()
            .prompt()
            .with_context(|| format!("Failed to read {what}"))?;
        Ok(SecretString::from(raw))
    }

    async fn confirm(&self, question: &Question<'_>) -> Result<bool> {
        Ok(Confirm::new(&question.text).with_default(false).prompt()?)
    }
}

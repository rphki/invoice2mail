use serde::Serialize;
use thiserror::Error;

/// Stable names of causes for the JSON interface and the saved runs. Never
/// rename one. docs/app-interface.md lists them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, strum::Display)]
#[cfg_attr(test, derive(strum::EnumIter))]
#[serde(rename_all = "snake_case")]
#[strum(serialize_all = "snake_case")]
pub enum Code {
    PasswordMissing,
    PasswordRejected,
    SessionRejected,
    VerificationRequired,
    PortalFailed,
    DocumentMissing,
    DocumentConflict,
    DownloadFailed,
    SettingsInvalid,
    SettingsChanged,
    PdfMissing,
    ArchiveConflict,
    ArchiveFailed,
    KeyringUnavailable,
    AccountRemoved,
    MailDisabled,
    RecipientChanged,
    MailPasswordMissing,
    MailPasswordRejected,
    MailServerFailed,
    MessageTooLarge,
    ConfirmationRequired,
    Cancelled,
    Busy,
    HistoryMissing,
    NotATrial,
    Failed,
}

/// Why something did not work. The text is sanitized English.
///
/// It can also travel inside an `anyhow::Error`, which keeps the code.
#[derive(Debug, Clone, PartialEq, Eq, Error, Serialize)]
#[error("{text}")]
pub struct Reason {
    pub code: Code,
    #[serde(rename = "reason")]
    pub text: String,
}

impl Reason {
    pub fn new(code: Code, text: impl Into<String>) -> Self {
        let text = text.into();
        Self { code, text }
    }

    /// Uses the fallback for an error that carries no code.
    pub fn of(error: &anyhow::Error, fallback: Code) -> Self {
        let code = error.downcast_ref::<Self>().map_or(fallback, |r| r.code);
        Self::new(code, error.to_string())
    }
}

#[cfg(test)]
mod tests {
    use anyhow::{Context, Error, anyhow};
    use strum::IntoEnumIterator;

    use super::*;

    #[test]
    fn the_code_survives_added_context() {
        let error = Error::from(Reason::new(Code::Busy, "locked"));
        assert_eq!(Reason::of(&error, Code::Failed).code, Code::Busy);
        let wrapped = Err::<(), _>(error).context("outer").unwrap_err();
        let reason = Reason::of(&wrapped, Code::Failed);
        assert_eq!(reason, Reason::new(Code::Busy, "outer"));
        let plain = Reason::of(&anyhow!("other"), Code::Failed);
        assert_eq!(plain.code, Code::Failed);
    }

    #[test]
    fn every_code_is_documented() {
        let docs = include_str!("../docs/app-interface.md");
        for code in Code::iter() {
            assert!(docs.contains(&format!("| `{code}` |")), "{code}");
            assert_eq!(serde_json::json!(code), code.to_string());
        }
    }
}

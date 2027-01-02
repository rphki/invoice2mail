use std::str::FromStr;

use anyhow::anyhow;
use async_trait::async_trait;
use chrono::NaiveDate;
use secrecy::SecretString;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use strum::{EnumIter, IntoEnumIterator};
use thiserror::Error;

use crate::credentials::UsernamePasswordCredentials;
use crate::prompt::Prompt;
use crate::reason::{Code, Reason};

mod listing;
mod o2;
mod vodafone;

use listing::Candidates;
pub use listing::Listing;
pub use o2::O2Source;
pub use vodafone::VodafoneSource;

macro_rules! sources {
    ($($variant:ident($ty:ty, $name:literal, $label:literal)),* $(,)?) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, EnumIter)]
        pub enum SourceKind {
            $($variant,)*
        }

        impl SourceKind {
            pub fn name(&self) -> &'static str {
                match self {
                    $(Self::$variant => $name,)*
                }
            }

            pub fn label(&self) -> &'static str {
                match self {
                    $(Self::$variant => $label,)*
                }
            }

            pub async fn build(
                &self,

                login: Login<'_>,
            ) -> Result<(Box<dyn Source>, Option<SecretString>), SourceError> {
                match self {
                    $(Self::$variant => {
                        let (source, device) = <$ty>::connect(login).await?;
                        Ok((Box::new(source), device))
                    },)*
                }
            }
        }

        impl FromStr for SourceKind {
            type Err = anyhow::Error;

            fn from_str(s: &str) -> Result<Self, Self::Err> {
                Self::iter()
                    .find(|kind| kind.name() == s)
                    .ok_or_else(|| anyhow!("unknown source \"{s}\""))
            }
        }

        $(
            const _: () = assert!(
                matches!(<$ty>::KIND, SourceKind::$variant),
                concat!(
                    "KIND on ", stringify!($ty),
                    " does not match SourceKind::", stringify!($variant),
                    " in the sources! macro invocation",
                ),
            );
        )*
    };
}

impl Serialize for SourceKind {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self.name())
    }
}

impl<'de> Deserialize<'de> for SourceKind {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let s = String::deserialize(deserializer)?;
        s.parse().map_err(serde::de::Error::custom)
    }
}

sources! {
    Vodafone(VodafoneSource, "vodafone", "Vodafone"),
    O2(O2Source, "o2", "Telefónica O2"),
}

pub struct Login<'a> {
    pub account: &'a str,
    pub credentials: &'a UsernamePasswordCredentials,
    pub device: Option<&'a SecretString>,
    /// Without a user, never request an SMS or wait for input.
    pub user: Option<&'a dyn Prompt>,
}

#[derive(Debug, Error)]
pub enum SourceError {
    #[error("password rejected, run interactively to update it")]
    InvalidPassword,
    #[error("portal session rejected")]
    InvalidSession,
    #[error("verification required, run interactively")]
    VerificationRequired,
    #[error(transparent)]
    Other(#[from] anyhow::Error),
}

impl SourceError {
    pub fn reason(&self) -> Reason {
        let code = match self {
            Self::InvalidPassword => Code::PasswordRejected,
            Self::InvalidSession => Code::SessionRejected,
            Self::VerificationRequired => Code::VerificationRequired,
            Self::Other(error) => return Reason::of(error, Code::PortalFailed),
        };
        Reason::new(code, self.to_string())
    }
}

// Do not retain reqwest or serde errors containing request URLs or response fields.
fn request_error(operation: &'static str) -> impl FnOnce(reqwest::Error) -> SourceError {
    move |_| anyhow!(operation).into()
}

fn check_session(status: reqwest::StatusCode, operation: &str) -> Result<(), SourceError> {
    match status {
        reqwest::StatusCode::UNAUTHORIZED | reqwest::StatusCode::FORBIDDEN => {
            Err(SourceError::InvalidSession)
        }
        s if s.is_success() => Ok(()),
        _ => Err(anyhow!("{operation} failed ({status})").into()),
    }
}

#[derive(Debug, Clone)]
pub struct Invoice {
    pub external_id: String,
    pub invoice_number: String,
    pub issued_on: NaiveDate,
}

#[async_trait]
pub trait Source: Send {
    async fn list_invoices(&mut self, since: Option<NaiveDate>) -> Result<Listing, SourceError>;
    async fn download_invoice(&mut self, invoice: &Invoice) -> Result<Vec<u8>, SourceError>;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn from_str_parses_known_source() {
        let kind: SourceKind = "vodafone".parse().unwrap();
        assert!(matches!(kind, SourceKind::Vodafone));
    }

    #[test]
    fn from_str_rejects_unknown_source() {
        let result: Result<SourceKind, _> = "nonexistent".parse();
        assert!(result.is_err());
    }

    #[test]
    fn name_round_trips_through_from_str() {
        for kind in SourceKind::iter() {
            let parsed: SourceKind = kind.name().parse().unwrap();
            assert_eq!(parsed.name(), kind.name());
        }
    }
}

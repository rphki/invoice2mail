use anyhow::Context;
use inquire::{Password, PasswordDisplayMode, Text};
use secrecy::SecretString;
use serde::{Deserialize, Serialize, de::DeserializeOwned};

use crate::sources::{Login, Source, SourceError, SourceKind};
use crate::{keystore, tty};

mod secret_serde {
    use secrecy::{ExposeSecret, SecretString};
    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    pub fn serialize<S: Serializer>(
        secret: &SecretString,
        serializer: S,
    ) -> Result<S::Ok, S::Error> {
        secret.expose_secret().serialize(serializer)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(
        deserializer: D,
    ) -> Result<SecretString, D::Error> {
        Ok(SecretString::from(String::deserialize(deserializer)?))
    }
}

pub trait Credentials: Sized + Serialize + DeserializeOwned {
    fn prompt(source_name: &str) -> anyhow::Result<Self>;

    fn resolve(source_name: &str) -> anyhow::Result<Self> {
        let account = keystore::source_account(source_name);

        if let Some(stored) = keystore::read_stored::<Self>(&account)? {
            return Ok(stored);
        }

        let credentials = Self::prompt(source_name)?;
        keystore::write_stored(&account, &credentials)?;
        Ok(credentials)
    }
}

#[derive(Serialize, Deserialize)]
pub struct UsernamePasswordCredentials {
    pub username: String,
    #[serde(with = "secret_serde")]
    pub password: SecretString,
}

impl Credentials for UsernamePasswordCredentials {
    fn prompt(source_name: &str) -> anyhow::Result<Self> {
        tty::require()?;

        let username = Text::new(&format!("[{source_name}] username:"))
            .prompt()
            .context("Failed to read username")?;

        let password_raw = Password::new(&format!("[{source_name}] password:"))
            .with_display_mode(PasswordDisplayMode::Masked)
            .without_confirmation()
            .prompt()
            .context("Failed to read password")?;

        Ok(Self {
            username,
            password: SecretString::from(password_raw),
        })
    }
}

pub fn delete_source_credentials(source_name: &str) -> anyhow::Result<bool> {
    keystore::delete(&keystore::source_account(source_name))
}

pub fn prompt_and_save_for_kind(kind: SourceKind, instance_name: &str) -> anyhow::Result<()> {
    match kind {
        SourceKind::Vodafone | SourceKind::O2 => {
            let credentials = UsernamePasswordCredentials::prompt(instance_name)?;
            keystore::write_stored(&keystore::source_account(instance_name), &credentials)?;
        }
    }

    Ok(())
}

// Keep the inherited keyring layout until the credential migration.
pub async fn open_source(kind: SourceKind, name: &str) -> Result<Box<dyn Source>, SourceError> {
    const DEVICE: &str = "source:o2:device-jwt";
    let credentials = UsernamePasswordCredentials::resolve(name)?;
    let device = match kind {
        SourceKind::O2 => keystore::read_secret(DEVICE)?,
        SourceKind::Vodafone => None,
    };
    let login = Login {
        credentials: &credentials,
        device: device.as_ref(),
        interactive: tty::require().is_ok(),
    };
    let (source, updated) = kind.build(name, login).await?;
    if let Some(value) = updated {
        keystore::write_secret(DEVICE, &value)?;
    }
    Ok(source)
}

use anyhow::Context;
use async_trait::async_trait;

use crate::config::{self, Config};
use crate::credentials::{Account, Mode};
use crate::setup::prompts::{WizardAction, pause, render_header};
use crate::sources::SourceKind;
use crate::sources::wizard::SourceWizard;

pub struct UsernamePasswordSourceWizard {
    kind: SourceKind,
}

impl UsernamePasswordSourceWizard {
    pub fn new(kind: SourceKind) -> Self {
        Self { kind }
    }
}

#[derive(
    Debug, Clone, Copy, PartialEq, Eq, strum::EnumIter, strum::EnumString, strum::IntoStaticStr,
)]
enum Action {
    ReenterCredentials,
}

impl Action {
    fn label(self) -> &'static str {
        match self {
            Self::ReenterCredentials => "Re-enter credentials",
        }
    }

    fn entry(self) -> WizardAction {
        WizardAction {
            id: self.into(),
            label: self.label(),
        }
    }
}

#[async_trait]
impl SourceWizard for UsernamePasswordSourceWizard {
    async fn add(&self, config: &mut Config, name: &str) -> anyhow::Result<bool> {
        verify(self.kind, name).await?;
        config
            .add_source_instance(name, self.kind)
            .context("Failed to add source instance")?;
        config::save(config)?;
        Ok(true)
    }

    fn print_summary(&self, _config: &Config, name: &str, prefix: &str) {
        let label = match (Account {
            kind: self.kind,
            name,
        })
        .present()
        {
            Ok(true) => "set",
            Ok(false) => "missing",
            Err(_) => "keyring unavailable",
        };
        println!("{prefix}Credentials: {label}");
    }

    fn actions(&self) -> Vec<WizardAction> {
        use strum::IntoEnumIterator;

        Action::iter().map(Action::entry).collect()
    }

    async fn run_action(
        &self,
        action: WizardAction,
        _config: &mut Config,
        name: &str,
        crumbs: &mut Vec<String>,
    ) -> anyhow::Result<()> {
        let parsed: Action = action.id.parse().with_context(|| {
            format!(
                "UsernamePasswordSourceWizard: unknown action \"{}\"",
                action.id
            )
        })?;

        match parsed {
            Action::ReenterCredentials => reenter_credentials(self.kind, name, crumbs).await,
        }
    }

    fn on_delete(&self, name: &str) -> anyhow::Result<()> {
        Account {
            kind: self.kind,
            name,
        }
        .remove()
    }

    fn on_rename(&self, old: &str, new: &str) -> anyhow::Result<()> {
        Account {
            kind: self.kind,
            name: old,
        }
        .rename(new)
    }
}

async fn verify(kind: SourceKind, name: &str) -> anyhow::Result<()> {
    Account { kind, name }
        .run(Mode::Setup, |_| async { Ok(()) })
        .await?;
    Ok(())
}

async fn reenter_credentials(
    kind: SourceKind,
    name: &str,
    crumbs: &mut Vec<String>,
) -> anyhow::Result<()> {
    crumbs.push("Re-enter credentials".to_string());
    render_header(crumbs);

    let result = verify(kind, name).await;
    crumbs.pop();
    result?;
    println!("Credentials accepted.");
    pause()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use strum::IntoEnumIterator;

    #[test]
    fn action_ids_round_trip() {
        for action in Action::iter() {
            let id: &'static str = action.into();
            let parsed: Action = id.parse().expect("variant id must parse back");
            assert_eq!(parsed, action);
        }
    }
}

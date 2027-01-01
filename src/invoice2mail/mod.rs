use std::ffi::OsString;
use std::path::PathBuf;

use clap::{Parser, Subcommand, error::ErrorKind};

mod archive;
mod config;
mod delivery;
mod download;
mod mail;
mod report;
mod state;
#[cfg(test)]
mod tests;
mod workflow;

use config::Config;

#[derive(Parser)]
#[command(
    name = "invoice2mail",
    version,
    about = "Archive invoices from O2 and Vodafone and deliver them by email"
)]
struct Args {
    /// Read settings from this file.
    #[arg(long, global = true, value_name = "PATH")]
    config: Option<PathBuf>,
    /// Restrict processing to one configured account.
    #[arg(long, global = true, value_name = "NAME")]
    account: Option<String>,
    /// Preview downloads and deliveries without changing or sending anything.
    #[arg(long, global = true)]
    dry_run: bool,
    #[command(subcommand)]
    command: Option<Command>,
}

#[derive(Subcommand, Default, PartialEq, Eq, Debug)]
pub enum Command {
    /// Download invoices and process the outbox (default).
    #[default]
    #[command(hide = true)]
    Run,
    /// Archive invoices and queue deliveries.
    Download,
    /// Process pending deliveries.
    Send,
    /// Summarize accounts or list archived invoices.
    Status {
        /// List every invoice with its ID, path and delivery status.
        #[arg(long)]
        list: bool,
    },
    /// Show pending and uncertain deliveries.
    Outbox,
    /// Mark an uncertain delivery as sent or release it for retry.
    Resolve {
        #[arg(value_parser = clap::value_parser!(i64).range(1..))]
        id: i64,
        /// You checked that the recipient has the invoice.
        #[arg(long, required_unless_present = "retry", conflicts_with = "retry")]
        sent: bool,
        /// Queue the invoice for the next send.
        #[arg(long)]
        retry: bool,
    },
    /// Send an invoice again to its original recipient.
    Resend {
        #[arg(value_parser = clap::value_parser!(i64).range(1..))]
        id: i64,
        /// Send without asking for confirmation.
        #[arg(long)]
        yes: bool,
    },
    /// Send a test message without an attachment.
    TestMail,
}

pub struct Request {
    pub command: Command,
    pub config: Config,
    pub account: Option<String>,
    pub dry_run: bool,
}

fn invalid(message: impl std::fmt::Display) -> clap::Error {
    clap::Error::raw(ErrorKind::ValueValidation, format!("{message}\n"))
}

impl Request {
    pub fn parse(
        args: impl IntoIterator<Item = impl Into<OsString> + Clone>,
    ) -> Result<Self, clap::Error> {
        let args = Args::try_parse_from(args)?;
        if matches!(args.command, None | Some(Command::Run)) {
            return Err(invalid(
                "Choose download or send. The combined run is not available yet.",
            ));
        }
        Self::validate(args)
    }

    fn validate(args: Args) -> Result<Self, clap::Error> {
        let command = args.command.unwrap_or_default();
        if args.dry_run && !matches!(command, Command::Run | Command::Download | Command::Send) {
            return Err(invalid("Use --dry-run with run, download or send"));
        }
        if args.account.is_some()
            && matches!(
                command,
                Command::Resolve { .. } | Command::Resend { .. } | Command::TestMail
            )
        {
            return Err(invalid(
                "--account requires run, download, send, status or outbox",
            ));
        }
        let config = Config::load(args.config.as_deref()).map_err(invalid)?;
        if command == Command::TestMail && config.mail.is_none() {
            return Err(invalid("test-mail requires a [mail] section"));
        }
        if let Some(name) = &args.account
            && !config.accounts.iter().any(|a| a.name == *name)
        {
            return Err(invalid("Unknown --account name"));
        }
        Ok(Self {
            command,
            config,
            account: args.account,
            dry_run: args.dry_run,
        })
    }

    pub async fn execute(&self) -> anyhow::Result<bool> {
        match self.command {
            Command::Run | Command::Download | Command::Send => workflow::run(self).await,
            Command::Resolve { id, sent, .. } => delivery::resolve(self, id, sent).await,
            Command::Resend { id, yes } => delivery::resend(self, id, yes).await,
            Command::Status { list } => report::status(self, list).await,
            Command::Outbox => report::outbox(self).await,
            Command::TestMail => mail::test(self).await,
        }
    }
}

use std::ffi::OsString;
use std::path::PathBuf;

use clap::{Parser, Subcommand, error::ErrorKind};

mod archive;
mod check;
mod config;
mod console;
mod delivery;
mod discard;
mod download;
pub mod json;
mod mail;
mod notify;
mod report;
mod reset;
mod results;
mod settings;
mod state;
#[cfg(test)]
mod tests;
mod workflow;

use crate::prompt::Prompt;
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
    /// Write progress and the result as JSON lines for another program.
    #[arg(long, global = true)]
    json: bool,
    /// State that nobody can answer questions, as in a scheduled run.
    #[arg(long, global = true)]
    unattended: bool,
    /// Also write the output to this file, limited to about 2 MB in total.
    #[arg(long, global = true, value_name = "PATH")]
    log_file: Option<PathBuf>,
    #[command(subcommand)]
    command: Option<Command>,
}

#[derive(Subcommand, Default, PartialEq, Eq, Debug)]
pub enum Command {
    /// Download invoices and process the outbox (default).
    #[default]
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
    /// Test an account, the mail server or a folder without changing invoices.
    #[command(subcommand)]
    Check(Check),
    /// Show recent runs and the last complete one without problems.
    Runs {
        /// How many runs to show.
        #[arg(long, default_value_t = 20, value_parser = clap::value_parser!(u32).range(1..))]
        limit: u32,
    },
    /// Show or change the configuration. Only the app can change it.
    #[command(subcommand)]
    Settings(Settings),
    /// Remove saved passwords from the keyring, after confirmation.
    #[command(subcommand)]
    Forget(Forget),
    /// Start from scratch: move the database aside, after confirmation.
    Reset {
        /// Delete a trial with its database and PDFs instead.
        #[arg(long)]
        trial: bool,
    },
    /// Bring the database up to date after an update of the program.
    UpdateDatabase,
    /// Send a test message without an attachment.
    TestMail,
}

#[derive(Subcommand, PartialEq, Eq, Debug)]
pub enum Settings {
    /// Show where the configuration, the archive and the database are.
    Show,
    /// Ask the app for changed settings, check and write them.
    Save,
}

#[derive(Subcommand, PartialEq, Eq, Debug)]
pub enum Forget {
    /// Forget the portal password and the O2 device of an account.
    Account { name: String },
    /// Forget the password of the mail server.
    Mail,
}

impl Forget {
    fn account(&self) -> Option<&str> {
        match self {
            Self::Account { name } => Some(name),
            Self::Mail => None,
        }
    }
}

#[derive(Subcommand, PartialEq, Eq, Debug)]
pub enum Check {
    /// Sign in and list the available invoices. Downloads nothing.
    Account {
        name: String,
        /// Ask the app for unsaved settings instead of reading the configuration.
        #[arg(long)]
        draft: bool,
    },
    /// Sign in to the mail server. Sends nothing.
    Mail {
        /// Ask the app for unsaved settings instead of reading the configuration.
        #[arg(long)]
        draft: bool,
    },
    /// Test whether PDFs can be stored reliably in a folder.
    Folder { path: PathBuf },
}

impl Command {
    fn needs_config(&self) -> bool {
        !matches!(
            self,
            Self::Settings(_)
                | Self::Check(
                    Check::Folder { .. }
                        | Check::Account { draft: true, .. }
                        | Check::Mail { draft: true }
                )
        )
    }
}

pub struct Request {
    pub command: Command,
    /// The file from `--config`.
    pub file: Option<PathBuf>,
    pub config: Config,
    pub account: Option<String>,
    pub dry_run: bool,
    /// Another program shows the results and answers the questions.
    pub json: bool,
    /// Nobody can answer questions, even if there is a terminal.
    pub unattended: bool,
}

fn invalid(message: impl std::fmt::Display) -> clap::Error {
    clap::Error::raw(ErrorKind::ValueValidation, format!("{message}\n"))
}

/// The kind tells a wrong configuration from wrong arguments, see `error_code`.
fn misconfigured(message: impl std::fmt::Display) -> clap::Error {
    clap::Error::raw(ErrorKind::Io, format!("{message}\n"))
}

/// The code of an error from `Request::parse` for the JSON interface.
pub fn error_code(error: &clap::Error) -> &'static str {
    match error.kind() {
        ErrorKind::Io => "configuration",
        _ => "usage",
    }
}

impl Request {
    /// For steps that only look at the configuration.
    fn internal() -> Self {
        Self {
            command: Command::Send,
            file: None,
            config: Config::blank(),
            account: None,
            dry_run: false,
            json: false,
            unattended: false,
        }
    }

    pub fn parse(
        args: impl IntoIterator<Item = impl Into<OsString> + Clone>,
    ) -> Result<Self, clap::Error> {
        let args = Args::try_parse_from(args)?;
        // Open the log first, so that it also contains a wrong configuration.
        if let Some(path) = &args.log_file {
            crate::log::open(&config::folder(path).map_err(invalid)?);
        }
        if args.json && args.unattended {
            return Err(invalid("--json cannot be used with --unattended"));
        }
        let command = args.command.unwrap_or_default();
        if command == Command::Settings(Settings::Save) && !args.json {
            return Err(invalid("settings save requires --json"));
        }
        if args.dry_run && !matches!(command, Command::Run | Command::Download | Command::Send) {
            return Err(invalid("Use --dry-run with run, download or send"));
        }
        if args.account.is_some()
            && !matches!(
                command,
                Command::Run
                    | Command::Download
                    | Command::Send
                    | Command::Status { .. }
                    | Command::Outbox
            )
        {
            return Err(invalid(
                "--account requires run, download, send, status or outbox",
            ));
        }
        let draft = matches!(
            command,
            Command::Check(Check::Account { draft: true, .. } | Check::Mail { draft: true })
        );
        // Clap cannot relate an option of a subcommand to a global one before it.
        if draft && !args.json {
            return Err(invalid("--draft requires --json"));
        }
        let config = if command.needs_config() {
            Config::load(args.config.as_deref()).map_err(misconfigured)?
        } else {
            Config::blank()
        };
        if command == Command::TestMail && config.mail.is_none() {
            return Err(misconfigured("test-mail requires a [mail] section"));
        }
        if matches!(
            command,
            Command::Check(Check::Mail { draft: false }) | Command::Forget(Forget::Mail)
        ) && config.mail.is_none()
        {
            return Err(misconfigured("This command requires a [mail] section"));
        }
        if let Command::Check(Check::Account { name, draft: false })
        | Command::Forget(Forget::Account { name }) = &command
            && !config.accounts.iter().any(|a| a.name == *name)
        {
            return Err(invalid("Unknown account name"));
        }
        if let Some(name) = &args.account
            && !config.accounts.iter().any(|a| a.name == *name)
        {
            return Err(invalid("Unknown --account name"));
        }
        Ok(Self {
            command,
            file: args.config,
            config,
            account: args.account,
            dry_run: args.dry_run,
            json: args.json,
            unattended: args.unattended,
        })
    }

    pub async fn execute(&self, user: Option<&dyn Prompt>) -> anyhow::Result<bool> {
        console::execute(self, user).await
    }
}

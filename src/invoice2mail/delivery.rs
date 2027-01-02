use anyhow::{Context, Result, bail, ensure};

use super::Request;
use super::archive;
use super::config::{Config, Mail};
use super::mail::{self, Encoded, Mailer, Outcome, Pdf, Post};
use super::results::{DeliveryOutcome, DeliveryResult, Reporter, Update};
use super::state::{Event, History, Invoice, Status, Writer};
use crate::prompt::{Prompt, Question, Topic};
use crate::reason::{Code, Reason};
use crate::shutdown;
use crate::sources::SourceKind;

/// Why the configuration no longer permits a queued delivery.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Obstacle {
    Removed,
    Disabled,
    Redirected,
}

impl Obstacle {
    pub(super) fn reason(self) -> Reason {
        let (code, text) = match self {
            Self::Removed => (Code::AccountRemoved, "Account is not configured"),
            Self::Disabled => (Code::MailDisabled, "Mail is disabled for this account"),
            Self::Redirected => (Code::RecipientChanged, "Configured recipient changed"),
        };
        Reason::new(code, text)
    }
}

/// Checks a queued invoice against the current configuration. The recipient
/// was fixed when the invoice was archived. Never redirect it.
pub(super) fn authorize<'a>(config: &'a Config, row: &Invoice) -> Result<&'a Mail, Obstacle> {
    let account = config
        .accounts
        .iter()
        .find(|a| a.name == row.account && a.provider.name() == row.provider)
        .ok_or(Obstacle::Removed)?;
    let mail = config
        .mail
        .as_ref()
        .filter(|_| account.send_mail)
        .ok_or(Obstacle::Disabled)?;
    if row.recipient.as_deref() != Some(&mail.to) {
        return Err(Obstacle::Redirected);
    }
    Ok(mail)
}

fn prepare(config: &Config, row: &Invoice) -> Result<Encoded, Reason> {
    let failed = |text| Reason::new(Code::Failed, text);
    let mail = authorize(config, row).map_err(Obstacle::reason)?;
    let bytes = archive::verified_bytes(&config.archive, &row.relative_path, &row.sha256)
        .map_err(|_| Reason::new(Code::PdfMissing, "Archive file missing or changed"))?;
    let provider = row
        .provider
        .parse::<SourceKind>()
        .map_err(|_| failed("Unknown provider"))?
        .label();
    let title = format!(
        "{provider} invoice {} dated {}",
        row.number.escape_default(),
        row.issued_on
    );
    let (_, name) = row
        .relative_path
        .split_once('/')
        .ok_or_else(|| failed("Invalid archive path"))?;
    let text = format!("The original PDF of {title} is attached.\r\n");
    mail::compose(mail, &mail.to, &title, text, Some(Pdf { name, bytes }))
        .map_err(|_| failed("Cannot encode message"))
}

/// Attempts each row at most once. An error means that the outcome of a
/// delivery could not be recorded and that no further external action may follow.
async fn deliver(
    config: &Config,
    writer: &mut Writer,
    post: &mut impl Post,
    rows: &[Invoice],
    reporter: &mut Reporter,
) -> Result<()> {
    const STATE: &str = "Cannot reliably update delivery state. Sending stopped.";
    let mut report = |row: &Invoice, outcome| {
        reporter.emit(Update::Delivery(DeliveryResult {
            account: row.account.clone(),
            id: row.id,
            outcome,
        }))
    };
    // Without a session, later invoices keep the same reason and stay queued.
    let mut outage: Option<Reason> = None;
    for row in rows {
        if shutdown::is_shutting_down() {
            break;
        }
        let message = prepare(config, row);
        let ready = match (message, &outage) {
            (Err(reason), _) => Err(reason),
            (_, Some(reason)) => Err(reason.clone()),
            (Ok(message), None) => match post.ready().await {
                Ok(limit) if message.bytes.len() > limit => Err(Reason::new(
                    Code::MessageTooLarge,
                    "Message exceeds the size limit",
                )),
                Ok(_) => Ok(message),
                Err(error) => Err(outage
                    .insert(Reason::of(&error, Code::MailServerFailed))
                    .clone()),
            },
        };
        let message = match ready {
            Ok(message) => message,
            Err(reason) => {
                writer
                    .transition(row.id, Event::Blocked(&reason.text))
                    .await
                    .context(STATE)?;
                report(row, DeliveryOutcome::Blocked(reason));
                continue;
            }
        };
        writer
            .transition(row.id, Event::Start)
            .await
            .context(STATE)?;
        // Report first. The attempt happened even if it cannot be recorded.
        let event = match post.submit(&message).await {
            Outcome::Accepted => {
                report(row, DeliveryOutcome::Sent);
                Event::Accepted
            }
            Outcome::Rejected(code) => {
                report(row, DeliveryOutcome::Rejected(code));
                Event::Rejected(code)
            }
            Outcome::Unknown => {
                report(row, DeliveryOutcome::Uncertain);
                Event::UnknownOutcome
            }
        };
        writer.transition(row.id, event).await.context(STATE)?;
    }
    Ok(())
}

/// Processes the pending deliveries in scope.
pub(super) async fn run(
    req: &Request,
    history: &mut History,
    post: &mut impl Post,
    reporter: &mut Reporter,
) -> Result<()> {
    let Some(reader) = history.reader() else {
        return Ok(());
    };
    let mut rows = reader.outbox(req.account.as_deref()).await?;
    rows.retain(|row| row.mail_status == Status::Pending);
    let History::Write(writer) = history else {
        for row in rows {
            let outcome = match prepare(&req.config, &row) {
                Ok(_) => DeliveryOutcome::WouldSend,
                Err(reason) => DeliveryOutcome::WouldBlock(reason),
            };
            reporter.emit(Update::Delivery(DeliveryResult {
                account: row.account,
                id: row.id,
                outcome,
            }));
        }
        return Ok(());
    };
    deliver(&req.config, writer, post, &rows, reporter).await
}

pub(super) async fn resolve(req: &Request, id: i64, sent: bool) -> Result<()> {
    let config = &req.config;
    let mut writer = Writer::existing(&config.state, &config.archive).await?;
    let row = writer.reader().get(id).await?;
    ensure!(
        row.mail_status == Status::Uncertain,
        "Invoice {id} is {}. Only uncertain deliveries can be resolved.",
        row.mail_status
    );
    let event = if sent {
        Event::ConfirmSent
    } else {
        Event::Retry
    };
    writer.transition(id, event).await
}

/// Returns nothing if the user declined.
pub(super) async fn resend(
    req: &Request,
    id: i64,
    yes: bool,
    user: Option<&dyn Prompt>,
    reporter: Reporter,
) -> Result<Option<DeliveryOutcome>> {
    let mut post = req.config.mail.as_ref().map(|mail| Mailer::new(mail, user));
    resend_with(req, id, yes, user, &mut post, reporter).await
}

async fn resend_with(
    req: &Request,
    id: i64,
    yes: bool,
    user: Option<&dyn Prompt>,
    post: &mut impl Post,
    mut reporter: Reporter,
) -> Result<Option<DeliveryOutcome>> {
    let config = &req.config;
    let mut writer = Writer::existing(&config.state, &config.archive).await?;
    let row = writer.reader().get(id).await?;
    ensure!(
        row.mail_status == Status::Sent,
        "Invoice {id} is {}. Only sent invoices can be sent again.",
        row.mail_status
    );
    // Check before requeuing, so that a blocked request leaves the record as it is.
    if let Err(reason) = prepare(config, &row) {
        let text = format!("Invoice {id} not sent. {reason}");
        bail!(Reason::new(reason.code, text));
    }
    if !yes {
        let user = user.ok_or_else(|| {
            Reason::new(
                Code::ConfirmationRequired,
                "Confirmation required. Use a terminal or pass --yes.",
            )
        })?;
        let recipient = row.recipient.as_deref().unwrap_or("-");
        let question = Question {
            topic: Topic::Resend {
                id,
                number: &row.number,
                recipient,
            },
            text: format!(
                "Send invoice {} again to {recipient}?",
                row.number.escape_default()
            ),
        };
        if !user.confirm(&question).await? {
            return Ok(None);
        }
    }
    writer.transition(id, Event::Resend).await?;
    deliver(config, &mut writer, post, &[row], &mut reporter).await?;
    post.close().await;
    Ok(reporter.result.deliveries.pop().map(|d| d.outcome))
}

#[cfg(test)]
pub(super) mod tests;

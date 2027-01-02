use std::collections::BTreeMap;

use anyhow::Result;

use super::Request;
use super::delivery::{Obstacle, authorize};
use super::results::{DeliveryOutcome, DeliveryResult, Reporter, Update};
use super::state::{History, Invoice, Status};
use crate::prompt::{Prompt, Question, Topic};

/// Queued mail of one account that is blocked for the same reason.
#[derive(PartialEq, Eq, PartialOrd, Ord)]
struct Group {
    account: String,
    provider: String,
    obstacle: Obstacle,
    /// The earlier recipient, only if its change is the obstacle.
    recipient: Option<String>,
}

impl Group {
    fn question(&self, rows: &[Invoice]) -> Question<'_> {
        let account = &self.account;
        let cause = match self.obstacle {
            Obstacle::Removed => format!("Account \"{account}\" was removed"),
            Obstacle::Disabled => format!("Mail was switched off for account \"{account}\""),
            Obstacle::Redirected => format!(
                "The mail recipient for account \"{account}\" is no longer {}",
                self.recipient.as_deref().unwrap_or("-")
            ),
        };
        let uncertain = rows
            .iter()
            .filter(|row| row.mail_status == Status::Uncertain)
            .count();
        let pending = rows.len() - uncertain;
        let waiting = match pending {
            1 => "1 invoice is still waiting to be sent".into(),
            _ => format!("{pending} invoices are still waiting to be sent"),
        };
        let mail = match (pending, uncertain) {
            (_, 0) => waiting,
            (0, 1) => "the delivery of 1 invoice is uncertain. It may already have arrived".into(),
            (0, _) => format!(
                "the delivery of {uncertain} invoices is uncertain. They may already have arrived"
            ),
            _ => format!("{waiting} and {uncertain} more may already have arrived"),
        };
        let these = if rows.len() == 1 {
            "this mail"
        } else {
            "these mails"
        };
        Question {
            topic: Topic::Discard {
                account,
                cause: self.obstacle.reason().code,
                recipient: self.recipient.as_deref(),
                pending,
                uncertain,
            },
            text: format!("{cause}, but {mail}.\nDiscard {these}? The PDFs stay in the archive."),
        }
    }

    /// How to keep the mail instead of discarding it.
    fn remedy(&self) -> String {
        let (account, provider) = (&self.account, &self.provider);
        match self.obstacle {
            Obstacle::Removed => format!(
                "restore its [[accounts]] entry with name = \"{account}\", provider = \"{provider}\" and send_mail = true"
            ),
            Obstacle::Disabled => "set send_mail = true for this account again".into(),
            Obstacle::Redirected => format!(
                "set to = \"{}\" in [mail] again",
                self.recipient.as_deref().unwrap_or("-")
            ),
        }
    }
}

/// Asks about queued mail that the configuration no longer permits. Returns
/// false if the user wants to keep some of it, which ends the command.
pub(super) async fn ask(
    req: &Request,
    history: &mut History,
    user: &dyn Prompt,
    reporter: &mut Reporter,
) -> Result<bool> {
    let History::Write(writer) = history else {
        return Ok(true);
    };
    let mut groups = BTreeMap::<Group, Vec<Invoice>>::new();
    for row in writer.reader().outbox(req.account.as_deref()).await? {
        let Err(obstacle) = authorize(&req.config, &row) else {
            continue;
        };
        let group = Group {
            account: row.account.clone(),
            provider: row.provider.clone(),
            obstacle,
            recipient: row
                .recipient
                .clone()
                .filter(|_| obstacle == Obstacle::Redirected),
        };
        groups.entry(group).or_default().push(row);
    }
    for (group, rows) in groups {
        if !user.confirm(&group.question(&rows)).await? {
            reporter.emit(Update::Kept {
                remedy: group.remedy(),
                account: group.account,
            });
            return Ok(false);
        }
        let ids: Vec<i64> = rows.iter().map(|row| row.id).collect();
        writer.discard(&ids).await?;
        for id in ids {
            reporter.emit(Update::Delivery(DeliveryResult {
                account: group.account.clone(),
                id,
                outcome: DeliveryOutcome::Discarded,
            }));
        }
    }
    Ok(true)
}

#[cfg(test)]
mod tests;

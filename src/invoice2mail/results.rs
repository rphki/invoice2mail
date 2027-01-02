use chrono::NaiveDate;
use serde::Serialize;

use crate::reason::Reason;

/// A failure to report for one account. Reasons are sanitized.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Problem {
    pub account: String,
    #[serde(flatten)]
    pub reason: Reason,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct AccountResult {
    pub account: String,
    pub provider: &'static str,
    /// Archived invoices, or planned ones in a preview.
    pub new: usize,
    pub known: usize,
    pub recovered: usize,
    pub queued: usize,
    pub errors: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum DeliveryOutcome {
    Sent,
    /// Not submitted. The invoice stays queued.
    Blocked(Reason),
    Rejected(u16),
    Uncertain,
    /// Given up by the user. The invoice stays in the archive.
    Discarded,
    WouldSend,
    WouldBlock(Reason),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DeliveryResult {
    pub account: String,
    pub id: i64,
    pub outcome: DeliveryOutcome,
}

/// Something a caller may want to show while a command is still running.
#[derive(Debug)]
pub enum Update {
    /// A preview found no database and assumes that nothing was downloaded yet.
    EmptyHistory,
    Problem(Problem),
    WouldArchive {
        account: String,
        issued_on: NaiveDate,
        existing: bool,
    },
    /// An existing PDF matched the provider's copy. Its delivery needs a decision.
    Recovered {
        account: String,
    },
    Account(AccountResult),
    Delivery(DeliveryResult),
    /// The user kept blocked mail, which ends the command. `remedy` permits it again.
    Kept {
        account: String,
        remedy: String,
    },
    NotificationFailed(String),
}

/// Serialized into the run history. Add nothing that must not be stored.
#[derive(Debug, Default, Serialize)]
pub struct RunResult {
    pub accounts: Vec<AccountResult>,
    pub problems: Vec<Problem>,
    pub deliveries: Vec<DeliveryResult>,
    /// Why the failure notification was not sent.
    pub notification_error: Option<String>,
    /// Deliveries in scope after the run.
    pub pending: i64,
    pub uncertain: i64,
    /// By a signal, or because the user kept blocked mail.
    #[serde(skip)]
    pub interrupted: bool,
    /// Nothing failed and no delivery in scope needs attention.
    #[serde(skip)]
    pub success: bool,
}

/// Collects the result and passes every update on at once.
pub struct Reporter {
    pub result: RunResult,
    listener: Box<dyn FnMut(&Update) + Send>,
}

impl Reporter {
    pub fn new(listener: impl FnMut(&Update) + Send + 'static) -> Self {
        Self {
            result: RunResult::default(),
            listener: Box::new(listener),
        }
    }

    pub fn emit(&mut self, update: Update) {
        (self.listener)(&update);
        match update {
            Update::Problem(problem) => self.result.problems.push(problem),
            Update::Account(account) => self.result.accounts.push(account),
            Update::Delivery(delivery) => self.result.deliveries.push(delivery),
            Update::NotificationFailed(reason) => self.result.notification_error = Some(reason),
            Update::EmptyHistory
            | Update::WouldArchive { .. }
            | Update::Recovered { .. }
            | Update::Kept { .. } => (),
        }
    }
}

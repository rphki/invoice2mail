use std::collections::BTreeMap;
use std::fmt::Write;

use super::config::Mail;
use super::mail::{Outcome, Post, compose};
use super::results::{Problem, Reporter, Update};
use super::state::{Invoice, Status};

const SUBJECT: &str = "invoice2mail: action needed";

pub(super) fn unavailable() -> String {
    "The invoice history could not be opened, so nothing was downloaded or sent.\n\
     Run in a terminal to see the cause: invoice2mail\n"
        .into()
}

/// Lists what needs attention and the command that helps. Invoice numbers,
/// logins and local paths stay out of the message.
pub(super) fn summary(problems: &[Problem], deliveries: &[Invoice]) -> String {
    let mut text = String::from("The last unattended run needs your attention.\n");
    let mut accounts = BTreeMap::<&str, BTreeMap<&str, usize>>::new();
    for problem in problems {
        *accounts
            .entry(&problem.account)
            .or_default()
            .entry(&problem.reason)
            .or_default() += 1;
    }
    // Writing to a string cannot fail.
    for (account, reasons) in accounts {
        let _ = writeln!(text, "\nAccount {account}");
        for (reason, count) in reasons {
            let _ = match count {
                1 => writeln!(text, "  {reason}"),
                _ => writeln!(text, "  {reason} ({count} times)"),
            };
        }
        let _ = writeln!(
            text,
            "  Run in a terminal: invoice2mail download --account {account}"
        );
    }
    for row in deliveries {
        let _ = writeln!(
            text,
            "\nDelivery {} ({}, {}) is {}\n  {}",
            row.id,
            row.account,
            row.issued_on,
            row.mail_status,
            row.last_error
                .as_deref()
                .unwrap_or("Existing PDF without a delivery record")
        );
        let _ = if row.mail_status == Status::Uncertain {
            writeln!(
                text,
                "  If the recipient has it: invoice2mail resolve {0} --sent\n  \
                 To send it again: invoice2mail resolve {0} --retry",
                row.id
            )
        } else {
            writeln!(
                text,
                "  Once the cause is fixed, run in a terminal: invoice2mail send"
            )
        };
    }
    text.push_str("\nIf the scheduled command uses --config, add the same option.\n");
    text
}

/// Sends one message directly. It is neither queued nor repeated, and a failure
/// is only reported.
pub(super) async fn send(mail: &Mail, post: &mut impl Post, text: String, reporter: &mut Reporter) {
    let failure = match compose(mail, mail.notify(), SUBJECT, text, None) {
        Err(error) => error.to_string(),
        Ok(message) => match post.ready().await {
            Err(error) => error.to_string(),
            Ok(limit) if message.bytes.len() > limit => "Message exceeds the size limit".into(),
            Ok(_) => match post.submit(&message).await {
                Outcome::Accepted => return,
                Outcome::Rejected(code) => format!("Rejected (SMTP {code})"),
                Outcome::Unknown => "No final reply".into(),
            },
        },
    };
    reporter.emit(Update::NotificationFailed(failure));
}

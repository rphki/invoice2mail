use anyhow::{Context, Result};
use lettre::Message;
use lettre::message::{Attachment, MultiPart, SinglePart, header::ContentType};

use super::Request;
use super::config::Mail;
use crate::prompt::Prompt;

mod smtp;
#[cfg(test)]
mod tests;

pub use smtp::Mailer;

/// The recipient's limit is unknown, and a later bounce would go unnoticed.
/// Document inboxes commonly accept 20 MB for the whole message.
pub const MAX_MESSAGE: usize = 20_000_000;

#[derive(Debug, PartialEq, Eq)]
pub enum Outcome {
    /// The server took responsibility for the message.
    Accepted,
    /// The server answered with an explicit 4xx or 5xx reply.
    Rejected(u16),
    /// The message may or may not have been accepted.
    Unknown,
}

pub trait Post {
    /// Connects and signs in unless a usable session exists. Nothing has been
    /// submitted if this fails. Returns the limit for the encoded message.
    async fn ready(&mut self) -> Result<usize>;
    /// Submits the message once. Requires a preceding call to `ready`.
    async fn submit(&mut self, message: &Encoded) -> Outcome;
    async fn close(&mut self) {}
}

// Without a [mail] section every delivery is blocked before this is reached.
impl<P: Post> Post for Option<P> {
    async fn ready(&mut self) -> Result<usize> {
        self.as_mut()
            .context("Missing [mail] section")?
            .ready()
            .await
    }
    async fn submit(&mut self, message: &Encoded) -> Outcome {
        match self {
            Some(post) => post.submit(message).await,
            None => Outcome::Unknown,
        }
    }
    async fn close(&mut self) {
        if let Some(post) = self {
            post.close().await;
        }
    }
}

/// A complete message. Size checks and submission use the same bytes.
pub struct Encoded {
    envelope: lettre::address::Envelope,
    pub bytes: Vec<u8>,
}

pub struct Pdf<'a> {
    pub name: &'a str,
    pub bytes: Vec<u8>,
}

pub fn compose(
    mail: &Mail,
    to: &str,
    subject: &str,
    text: String,
    pdf: Option<Pdf<'_>>,
) -> Result<Encoded> {
    let (_, domain) = mail.from.split_once('@').context("Invalid sender")?;
    let message = Message::builder()
        .from(mail.from.parse().context("Invalid sender")?)
        .to(to.parse().context("Invalid recipient")?)
        .subject(subject)
        .message_id(Some(format!("<{:032x}@{domain}>", rand::random::<u128>())));
    let body = SinglePart::plain(text);
    let message = match pdf {
        None => message.singlepart(body),
        Some(pdf) => message.multipart(
            MultiPart::mixed().singlepart(body).singlepart(
                Attachment::new(pdf.name.into())
                    .body(pdf.bytes, ContentType::parse("application/pdf")?),
            ),
        ),
    }
    .context("Cannot encode message")?;
    Ok(Encoded {
        envelope: message.envelope().clone(),
        bytes: message.formatted(),
    })
}

pub(super) async fn test(req: &Request, user: Option<&dyn Prompt>) -> Result<bool> {
    let mail = req.config.mail.as_ref().context("Missing [mail] section")?;
    test_with(mail, &mut Mailer::new(mail, user)).await
}

async fn test_with(mail: &Mail, post: &mut impl Post) -> Result<bool> {
    let message = compose(
        mail,
        &mail.to,
        "invoice2mail: test message",
        "This is a test message from invoice2mail. It contains no invoice.\r\n".into(),
        None,
    )?;
    post.ready().await?;
    let outcome = post.submit(&message).await;
    post.close().await;
    match outcome {
        Outcome::Accepted => println!(
            "The SMTP server accepted the test message for {}. Check that it arrives.",
            mail.to
        ),
        Outcome::Rejected(code) => {
            eprintln!("The SMTP server rejected the test message (SMTP {code}).")
        }
        Outcome::Unknown => eprintln!(
            "The connection ended without a final reply. The test message may have been sent."
        ),
    }
    Ok(outcome == Outcome::Accepted)
}

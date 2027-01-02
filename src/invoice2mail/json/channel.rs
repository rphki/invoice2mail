use std::io::BufRead;
use std::sync::{Arc, Mutex, mpsc};

use anyhow::Result;
use async_trait::async_trait;
use secrecy::SecretString;
use serde::Deserialize;
use serde_json::{Value, json};

use crate::prompt::{Prompt, Question, Secret, Topic};
use crate::reason::{Code, Reason};

/// A line from the app. Never log one, it can contain a secret.
#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
enum Input {
    Answer {
        question: u64,
        /// Text for a secret, true or false for a confirmation. Nothing means
        /// that the user cancelled.
        answer: Option<Value>,
    },
    Cancel,
}

#[derive(Default)]
struct State {
    last: u64,
    open: Option<(u64, mpsc::Sender<Value>)>,
    /// Input ended or the app cancelled. Nobody answers from now on.
    closed: bool,
}

/// Asks the app on standard output and reads its answers from standard input.
pub struct Channel<F> {
    state: Arc<Mutex<State>>,
    output: F,
}

impl<F: Fn(&Value) + Send + Sync> Channel<F> {
    /// Calls `stop` once the app cancels or disappears.
    pub fn new(
        input: impl BufRead + Send + 'static,
        output: F,
        stop: impl Fn() + Send + 'static,
    ) -> Self {
        let state = Arc::new(Mutex::new(State::default()));
        let shared = state.clone();
        // A blocked read must not keep the process alive, so no Tokio task.
        std::thread::spawn(move || {
            read(input, &shared);
            let mut state = shared.lock().unwrap();
            state.closed = true;
            // Dropping the sender cancels an open question.
            state.open = None;
            stop();
        });
        Self { state, output }
    }

    /// Returns nothing if the user cancelled.
    fn ask(&self, mut question: Value) -> Option<Value> {
        let (send, receive) = mpsc::channel();
        {
            let mut state = self.state.lock().unwrap();
            if state.closed {
                return None;
            }
            state.last += 1;
            question["type"] = "question".into();
            question["question"] = state.last.into();
            state.open = Some((state.last, send));
        }
        (self.output)(&question);
        // Like the terminal, this blocks a program with a single task.
        receive.recv().ok().filter(|answer| !answer.is_null())
    }
}

/// Returns at the end of the input or when the app cancels.
fn read(input: impl BufRead, state: &Mutex<State>) {
    for line in input.lines() {
        let Ok(line) = line else { return };
        match serde_json::from_str(&line) {
            Ok(Input::Cancel) => return,
            Ok(Input::Answer { question, answer }) => {
                let mut state = state.lock().unwrap();
                // A late answer to an earlier question is ignored.
                if let Some((_, send)) = state.open.take_if(|(id, _)| *id == question) {
                    let _ = send.send(answer.unwrap_or_default());
                }
            }
            Err(_) => tracing::warn!("Ignored an invalid line on standard input"),
        }
    }
}

#[async_trait]
impl<F: Fn(&Value) + Send + Sync> Prompt for Channel<F> {
    async fn secret(&self, secret: Secret<'_>) -> Result<SecretString> {
        let question = match secret {
            Secret::Portal { account, rejected } => {
                json!({ "kind": "portal_password", "account": account, "rejected": rejected })
            }
            Secret::SmsCode { account } => json!({ "kind": "sms_code", "account": account }),
            Secret::Smtp { rejected } => json!({ "kind": "mail_password", "rejected": rejected }),
        };
        match self.ask(question) {
            Some(Value::String(answer)) => Ok(SecretString::from(answer)),
            Some(_) => Err(Reason::new(Code::Cancelled, "The answer was not a text").into()),
            None => Err(Reason::new(Code::Cancelled, "Cancelled by the user").into()),
        }
    }

    async fn settings(&self) -> Result<Value> {
        self.ask(json!({ "kind": "settings" }))
            .ok_or_else(|| Reason::new(Code::Cancelled, "Cancelled by the user").into())
    }

    async fn confirm(&self, question: &Question<'_>) -> Result<bool> {
        let (topic, data) = match &question.topic {
            Topic::Resend {
                id,
                number,
                recipient,
            } => (
                "resend",
                json!({ "id": id, "number": number, "recipient": recipient }),
            ),
            Topic::Discard {
                account,
                cause,
                recipient,
                pending,
                uncertain,
            } => (
                "discard",
                json!({
                    "account": account,
                    "code": cause.to_string(),
                    "recipient": recipient,
                    "pending": pending,
                    "uncertain": uncertain,
                }),
            ),
            Topic::Forget { account } => ("forget", json!({ "account": account })),
            Topic::Reset => ("reset", json!({})),
            Topic::DiscardTrial { invoices } => ("discard_trial", json!({ "invoices": invoices })),
        };
        let answer = self.ask(json!({
            "kind": "confirmation",
            "topic": topic,
            "data": data,
            "text": question.text,
        }));
        Ok(answer == Some(Value::Bool(true)))
    }
}

#[cfg(test)]
mod tests;

use std::io::{BufReader, Write};
use std::sync::atomic::{AtomicUsize, Ordering};

use secrecy::ExposeSecret;

use super::*;
use crate::invoice2mail::delivery::tests::Fixture;
use crate::invoice2mail::json::{execute, tests::EXAMPLES};

/// Plays the app. It answers every question with the next scripted line and
/// closes its end when the script is over.
struct App {
    messages: Arc<Mutex<Vec<Value>>>,
    stops: Arc<AtomicUsize>,
}

fn app(script: Vec<String>) -> (App, Channel<impl Fn(&Value) + Send + Sync>) {
    let (reader, mut writer) = std::io::pipe().unwrap();
    let (asked, next) = mpsc::channel();
    std::thread::spawn(move || {
        for line in script {
            if next.recv().is_err() || writeln!(writer, "{line}").is_err() {
                return;
            }
        }
        // Wait for one more question, then disappear.
        let _ = next.recv();
    });
    let app = App {
        messages: Arc::default(),
        stops: Arc::default(),
    };
    let (messages, stops) = (app.messages.clone(), app.stops.clone());
    let output = move |message: &Value| {
        messages.lock().unwrap().push(message.clone());
        let _ = asked.send(());
    };
    let stop = move || {
        stops.fetch_add(1, Ordering::SeqCst);
    };
    (app, Channel::new(BufReader::new(reader), output, stop))
}

fn answer(question: u64, answer: impl Into<Value>) -> String {
    json!({ "type": "answer", "question": question, "answer": answer.into() }).to_string()
}

fn documented(message: &Value) {
    assert!(EXAMPLES.contains(&message.to_string()), "{message}");
}

fn code(error: &anyhow::Error) -> Code {
    Reason::of(error, Code::Failed).code
}

#[tokio::test]
async fn questions_are_answered_rejected_and_cancelled_without_leaking_secrets() {
    let (app, user) = app(vec![
        // Noise before the answer is ignored.
        format!(
            "sensitive-noise\n{}\n{}",
            answer(9, "sensitive-late"),
            answer(1, "sensitive-1")
        ),
        answer(2, "sensitive-2"),
        answer(3, "sensitive-3"),
        answer(4, "sensitive-4"),
        answer(5, Value::Null),
        answer(6, 42),
    ]);
    let account = "o2-work";
    for (secret, expected) in [
        (
            Secret::Portal {
                account,
                rejected: false,
            },
            "sensitive-1",
        ),
        (
            Secret::Portal {
                account,
                rejected: true,
            },
            "sensitive-2",
        ),
        (Secret::SmsCode { account }, "sensitive-3"),
        (Secret::Smtp { rejected: false }, "sensitive-4"),
    ] {
        assert_eq!(user.secret(secret).await.unwrap().expose_secret(), expected);
    }
    for _ in 0..2 {
        let error = user.secret(Secret::SmsCode { account }).await.unwrap_err();
        assert_eq!(code(&error), Code::Cancelled);
    }
    // The app disappears while a question is open. Later ones are not asked.
    for _ in 0..2 {
        let error = user.secret(Secret::SmsCode { account }).await.unwrap_err();
        assert_eq!(code(&error), Code::Cancelled);
    }
    assert!(
        !user
            .confirm(&Question {
                topic: resend(),
                text: String::new()
            })
            .await
            .unwrap()
    );

    let messages = app.messages.lock().unwrap();
    assert_eq!(messages.len(), 7);
    assert!(!format!("{messages:?}").contains("sensitive"));
    assert_eq!(
        messages[1],
        json!({ "type": "question", "question": 2, "kind": "portal_password",
                "account": "o2-work", "rejected": true })
    );
    messages[..4].iter().for_each(documented);
    assert_eq!(app.stops.load(Ordering::SeqCst), 1);
}

fn resend() -> Topic<'static> {
    Topic::Resend {
        id: 7,
        number: "001",
        recipient: "receipts@example.org",
    }
}

#[tokio::test]
async fn cancel_ends_an_open_question_and_stops_the_run() {
    let (app, user) = app(vec![r#"{"type":"cancel"}"#.into()]);
    let question = Question {
        topic: resend(),
        text: "Send again?".into(),
    };
    assert!(!user.confirm(&question).await.unwrap());
    assert!(!user.confirm(&question).await.unwrap());
    assert_eq!(app.messages.lock().unwrap().len(), 1);
    documented(&app.messages.lock().unwrap()[0]);
    while app.stops.load(Ordering::SeqCst) == 0 {
        std::thread::yield_now();
    }
}

#[tokio::test]
async fn a_command_waits_for_the_confirmation() -> Result<()> {
    for (reply, discarded) in [(true, true), (false, false)] {
        let mut f = Fixture::new("send");
        f.archive("o2-work", &["2026-07-01"], false).await?;
        f.req.config.accounts.remove(1);
        let (app, user) = app(vec![answer(1, reply)]);
        let (ok, result) = execute(&f.req, Some(&user), |_| ()).await?;
        assert_eq!(ok, discarded);
        assert_eq!(result["data"]["interrupted"], !discarded);
        let messages = app.messages.lock().unwrap();
        documented(&messages[0]);
        assert_eq!(
            messages[0]["data"],
            json!({ "account": "o2-work", "code": "account_removed", "recipient": null,
                    "pending": 1, "uncertain": 0 })
        );
    }
    Ok(())
}

use std::sync::{Arc, Mutex};

use chrono::{DateTime, NaiveDate, Utc};

use super::*;
use crate::invoice2mail::delivery::tests::Fixture;
use crate::invoice2mail::report::AccountStatus;
use crate::invoice2mail::state::{RunOutcome, Totals};

use crate::reason::{Code, Reason};

/// The tests of the app read the same file.
pub(super) const EXAMPLES: &str = include_str!("../../../docs/app-interface-examples.jsonl");

/// The tests of the channel compare these lines.
const QUESTION: &str = r#""type":"question""#;

fn date() -> NaiveDate {
    "2026-08-01".parse().unwrap()
}

fn time() -> DateTime<Utc> {
    "2026-08-02T06:00:00Z".parse().unwrap()
}

fn sample_updates() -> Vec<Update> {
    let account = || String::from("o2-work");
    let delivery = |outcome| {
        Update::Delivery(DeliveryResult {
            account: "o2-work".into(),
            id: 7,
            outcome,
        })
    };
    let missing = || Reason::new(Code::PdfMissing, "Archive file missing or changed");
    vec![
        Update::EmptyHistory,
        Update::Problem(Problem {
            account: account(),
            reason: Reason::new(
                Code::DocumentMissing,
                "Invoice dated 2026-08-01 has no usable document",
            ),
        }),
        Update::WouldArchive {
            account: account(),
            issued_on: date(),
            existing: false,
        },
        Update::Recovered { account: account() },
        Update::Account(AccountResult {
            account: account(),
            provider: "O2",
            new: 1,
            known: 2,
            recovered: 0,
            queued: 1,
            errors: 1,
        }),
        delivery(DeliveryOutcome::Sent),
        delivery(DeliveryOutcome::Blocked(missing())),
        delivery(DeliveryOutcome::Rejected(550)),
        delivery(DeliveryOutcome::Uncertain),
        delivery(DeliveryOutcome::Discarded),
        delivery(DeliveryOutcome::WouldSend),
        delivery(DeliveryOutcome::WouldBlock(missing())),
        Update::Kept {
            account: account(),
            remedy: "set send_mail = true for this account again".into(),
        },
        Update::NotificationFailed("No final reply".into()),
    ]
}

fn sample_invoice() -> Invoice {
    Invoice {
        id: 7,
        account: "o2-work".into(),
        provider: "o2".into(),
        external_id: "001".into(),
        number: "001".into(),
        issued_on: date(),
        relative_path: "2026/invoice.pdf".into(),
        sha256: String::new(),
        archived_at: time(),
        recipient: Some("receipts@example.org".into()),
        mail_status: Status::Pending,
        attempts: 1,
        last_attempt_at: Some(time()),
        sent_at: None,
        last_error: Some("Rejected (SMTP 550)".into()),
    }
}

fn sample_run() -> Run {
    Run {
        id: 4,
        command: "run".into(),
        account: None,
        unattended: true,
        started_at: time(),
        finished_at: Some(time()),
        outcome: RunOutcome::Problems,
        details: "{}".into(),
    }
}

fn sample_overview() -> Overview {
    Overview {
        accounts: vec![
            AccountStatus {
                account: "o2-work".into(),
                since: Some(date()),
                totals: None,
            },
            AccountStatus {
                account: "removed".into(),
                since: None,
                totals: Some(Totals {
                    account: "removed".into(),
                    latest: date(),
                    archived: 3,
                    disabled: 0,
                    pending: 1,
                    sending: 0,
                    uncertain: 0,
                    sent: 2,
                }),
            },
        ],
        last_run: Some(sample_run()),
    }
}

#[test]
fn messages_match_the_documented_examples() {
    let mut reporter = Reporter::new(|_| ());
    let mut messages = vec![json!({ "type": "start", "program": "0.2.0", "interface": INTERFACE })];
    for event in sample_updates() {
        messages.push(update(&event));
        reporter.emit(event);
    }
    reporter.result.pending = 1;
    let req = Fixture::new("test-mail");
    let results = [
        run(&reporter.result),
        status(&sample_overview()),
        invoices(&[sample_invoice()]),
        runs(&Runs {
            recent: vec![Run {
                details: serde_json::to_string(&reporter.result).unwrap(),
                ..sample_run()
            }],
            last_complete: None,
        }),
        account_check(&AccountCheck {
            since: date(),
            invoices: vec![crate::sources::Invoice {
                external_id: "001".into(),
                invoice_number: "001".into(),
                issued_on: date(),
            }],
            problems: vec![Reason::new(
                Code::DocumentMissing,
                "Invoice dated 2026-08-01 has no usable document",
            )],
        }),
        json!({ "id": 7, "status": "sent" }),
        json!({ "id": 7, "delivery": delivery_outcome(&DeliveryOutcome::Sent) }),
        json!({ "id": 7, "delivery": null }),
        test_mail(&req.req, &Outcome::Accepted),
        test_mail(&req.req, &Outcome::Rejected(550)),
        test_mail(&req.req, &Outcome::Unknown),
    ];
    messages.extend(results.into_iter().map(|data| success(true, data)));
    messages.push(failure("configuration", "Missing effective since date"));

    let actual: Vec<String> = messages.iter().map(Value::to_string).collect();
    let expected: Vec<&str> = EXAMPLES
        .lines()
        .filter(|line| !line.contains(QUESTION))
        .collect();
    assert_eq!(actual, expected, "\n{}", actual.join("\n"));
}

#[tokio::test]
async fn reports_and_decisions_return_data_and_success() -> Result<()> {
    let run = async |f: &Fixture, command| {
        let args = ["invoice2mail", "--json", "--config", "config.example.toml"];
        let args = args.into_iter().chain(command);
        let mut req = Request::parse(args).unwrap();
        assert!(req.json);
        req.config.archive = f.req.config.archive.clone();
        req.config.state = f.req.config.state.clone();
        execute(&req, None, |_| ()).await
    };
    let f = Fixture::new("outbox");
    f.archive("o2-work", &["2026-07-01"], true).await?;

    let (ok, outbox) = run(&f, vec!["outbox"]).await?;
    assert!(!ok && outbox["success"] == false);
    assert_eq!(outbox["data"]["invoices"][0]["status"], "uncertain");
    let (ok, list) = run(&f, vec!["status", "--list"]).await?;
    assert!(!ok);
    assert_eq!(list["data"], outbox["data"]);

    let (ok, resolved) = run(&f, vec!["resolve", "1", "--sent"]).await?;
    assert!(ok && resolved["success"] == true);
    assert_eq!(resolved["data"], json!({ "id": 1, "status": "sent" }));
    let (ok, status) = run(&f, vec!["status"]).await?;
    assert!(ok);
    assert_eq!(status["data"]["accounts"].as_array().unwrap().len(), 3);
    // Nobody can confirm yet, so the program refuses instead of sending.
    let error = run(&f, vec!["resend", "1"]).await.unwrap_err();
    let code = Reason::of(&error, Code::Failed).code;
    assert_eq!(code, Code::ConfirmationRequired);
    Ok(())
}

#[test]
fn saved_runs_without_codes_or_result_stay_readable() {
    let saved = json!({
        "accounts": [], "problems": [{ "account": "a", "reason": "text" }],
        "deliveries": [{ "account": "a", "id": 1, "outcome": { "blocked": "text" } }],
        "notification_error": null, "pending": 1, "uncertain": 0,
    });
    let result = saved_result(&saved);
    assert_eq!(result["problems"][0]["code"], Value::Null);
    assert_eq!(
        result["deliveries"][0]["delivery"],
        json!({ "outcome": "blocked", "code": null, "reason": "text" })
    );
    assert_eq!(finished_run(&sample_run())["result"], Value::Null);
}

#[tokio::test]
async fn progress_arrives_before_the_result() -> Result<()> {
    let mut f = Fixture::new("send");
    f.archive("o2-work", &["2026-07-01"], false).await?;
    f.req.dry_run = true;
    let seen = Arc::new(Mutex::new(Vec::new()));
    let sink = seen.clone();
    let listener = move |message: &Value| sink.lock().unwrap().push(message.clone());
    let (ok, result) = execute(&f.req, None, listener).await?;
    assert!(ok);
    let seen = seen.lock().unwrap();
    assert_eq!(seen.len(), 1);
    assert_eq!(seen[0]["data"]["delivery"]["outcome"], "would_send");
    assert_eq!(result["data"]["deliveries"][0], seen[0]["data"]);
    Ok(())
}

#[test]
fn errors_before_the_start_have_a_code() {
    let code = |args: &[&str]| {
        let args = ["invoice2mail", "--json"].iter().chain(args);
        let error = Request::parse(args).err().unwrap();
        assert_eq!(error.exit_code(), 2);
        crate::invoice2mail::error_code(&error)
    };
    assert_eq!(code(&["--config", "missing.toml"]), "configuration");
    assert_eq!(code(&["resolve", "0", "--sent"]), "usage");
    assert_eq!(code(&["status", "--dry-run"]), "usage");
}

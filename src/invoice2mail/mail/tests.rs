use std::sync::{Arc, Mutex};

use base64::{Engine, prelude::BASE64_STANDARD};
use lettre::transport::smtp::client::{Certificate, TlsParameters, TlsParametersBuilder};
use rcgen::{
    BasicConstraints, CertificateParams, DnType, ExtendedKeyUsagePurpose, IsCa, Issuer, KeyPair,
    KeyUsagePurpose,
};
use secrecy::{ExposeSecret, SecretString};
use tokio::io::{AsyncBufReadExt, AsyncRead, AsyncWrite, AsyncWriteExt, BufReader};
use tokio::net::TcpListener;
use tokio_rustls::TlsAcceptor;
use tokio_rustls::rustls::{ServerConfig, crypto::aws_lc_rs, pki_types::PrivatePkcs8KeyDer};

use super::*;
use crate::invoice2mail::config::Encryption;
use crate::keystore::{Key, Memory, Store};
use crate::prompt::{Prompt, fake::Answers};

#[derive(Clone, Copy, PartialEq)]
enum Final {
    Accept,
    Reject,
    Disconnect,
}

#[derive(Clone, Copy)]
struct Script {
    starttls: bool,
    size: &'static str,
    recipient: &'static str,
    last: Final,
}

const ACCEPT: Script = Script {
    starttls: true,
    size: "SIZE 5000",
    recipient: "250 ok",
    last: Final::Accept,
};

#[derive(Default)]
struct Log {
    commands: Vec<String>,
    messages: Vec<String>,
}

/// A local SMTP server with an invented certificate. Accepts the password "good".
struct Server {
    mail: Mail,
    log: Arc<Mutex<Log>>,
    root: Vec<u8>,
}

impl Server {
    async fn start(encryption: Encryption, script: Script) -> Self {
        let ca_key = KeyPair::generate().unwrap();
        let mut ca = CertificateParams::new(vec![]).unwrap();
        ca.is_ca = IsCa::Ca(BasicConstraints::Unconstrained);
        ca.key_usages = vec![KeyUsagePurpose::KeyCertSign];
        // rcgen gives every certificate the same default name. Windows then takes
        // the server certificate for a self-signed one and never looks for the CA.
        ca.distinguished_name
            .push(DnType::CommonName, "invoice2mail test CA");
        let root = ca.self_signed(&ca_key).unwrap().der().to_vec();
        let issuer = Issuer::new(ca, ca_key);
        let key = KeyPair::generate().unwrap();
        let mut leaf = CertificateParams::new(vec!["localhost".into()]).unwrap();
        leaf.distinguished_name
            .push(DnType::CommonName, "localhost");
        leaf.extended_key_usages = vec![ExtendedKeyUsagePurpose::ServerAuth];
        // Apple rejects server certificates with a longer validity.
        let now = std::time::SystemTime::now();
        leaf.not_before = (now - std::time::Duration::from_secs(86_400)).into();
        leaf.not_after = (now + std::time::Duration::from_secs(86_400 * 30)).into();
        let leaf = leaf.signed_by(&key, &issuer).unwrap();
        let config = ServerConfig::builder_with_provider(aws_lc_rs::default_provider().into())
            .with_safe_default_protocol_versions()
            .unwrap()
            .with_no_client_auth()
            .with_single_cert(
                vec![leaf.der().clone()],
                PrivatePkcs8KeyDer::from(key.serialize_der()).into(),
            )
            .unwrap();
        let tls = TlsAcceptor::from(Arc::new(config));
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let mail = Mail {
            port: listener.local_addr().unwrap().port(),
            ..mail(encryption)
        };
        let implicit = mail.encryption == Encryption::Tls;
        let log = Arc::new(Mutex::new(Log::default()));
        let shared = log.clone();
        tokio::spawn(async move {
            while let Ok((tcp, _)) = listener.accept().await {
                let (tls, log) = (tls.clone(), shared.clone());
                tokio::spawn(async move {
                    if implicit {
                        if let Ok(stream) = tls.accept(tcp).await {
                            serve(stream, script, true, true, &log).await;
                        }
                    } else if let Some(tcp) = serve(tcp, script, false, true, &log).await
                        && let Ok(stream) = tls.accept(tcp).await
                    {
                        serve(stream, script, true, false, &log).await;
                    }
                });
            }
        });
        Self { mail, log, root }
    }

    fn trusted(&self) -> TlsParametersBuilder {
        TlsParameters::builder(self.mail.host.clone())
            .add_root_certificate(Certificate::from_der(self.root.clone()).unwrap())
    }

    fn key(&self) -> Key {
        Key::smtp(&self.mail.host, self.mail.port, &self.mail.username)
    }

    fn store(&self, password: &str) -> Memory {
        let store = Memory::default();
        store
            .write(&self.key(), &SecretString::from(password))
            .unwrap();
        store
    }
}

fn mail(encryption: Encryption) -> Mail {
    Mail {
        host: "localhost".into(),
        port: 1,
        encryption,
        username: "login".into(),
        from: "sender@example.com".into(),
        to: "inbox@example.org".into(),
        notify: None,
    }
}

/// Returns the stream once the client asked for STARTTLS.
async fn serve<T: AsyncRead + AsyncWrite + Unpin>(
    stream: T,
    script: Script,
    encrypted: bool,
    greet: bool,
    log: &Mutex<Log>,
) -> Option<T> {
    let mut stream = BufReader::new(stream);
    if greet {
        stream.write_all(b"220 ready\r\n").await.ok()?;
    }
    loop {
        let mut line = String::new();
        if stream.read_line(&mut line).await.ok()? == 0 {
            return None;
        }
        let line = line.trim_end();
        log.lock().unwrap().commands.push(line.into());
        let verb = line.split([' ', ':']).next().unwrap();
        let reply = match verb {
            "EHLO" if encrypted => {
                format!("250-localhost\r\n250-{}\r\n250 AUTH PLAIN", script.size)
            }
            "EHLO" if script.starttls => "250-localhost\r\n250 STARTTLS".into(),
            "EHLO" => "250-localhost\r\n250 AUTH PLAIN".into(),
            "STARTTLS" => {
                stream.write_all(b"220 go\r\n").await.ok()?;
                return Some(stream.into_inner());
            }
            "AUTH" => {
                let data = BASE64_STANDARD.decode(line.rsplit(' ').next()?).ok()?;
                if data.ends_with(b"\0good") {
                    "235 ok".into()
                } else {
                    "535 login sensitive-marker rejected".into()
                }
            }
            "RCPT" => script.recipient.into(),
            "DATA" => {
                stream.write_all(b"354 go\r\n").await.ok()?;
                let mut message = String::new();
                while !message.ends_with("\r\n.\r\n") {
                    stream.read_line(&mut message).await.ok()?;
                }
                log.lock().unwrap().messages.push(message);
                match script.last {
                    Final::Accept => "250 queued".into(),
                    Final::Reject => "552 sensitive-marker too large".into(),
                    Final::Disconnect => return None,
                }
            }
            "QUIT" => "221 bye".into(),
            _ => "250 ok".to_owned(),
        };
        stream
            .write_all(format!("{reply}\r\n").as_bytes())
            .await
            .ok()?;
    }
}

fn message(mail: &Mail) -> Encoded {
    compose(mail, &mail.to, "Test", "Body".into(), None).unwrap()
}

#[test]
fn attachment_bytes_survive_encoding() {
    let pdf: Vec<u8> = (0..=255).cycle().take(3000).collect();
    let encoded = compose(
        &mail(Encryption::Tls),
        "inbox@example.org",
        "Telefónica O2 invoice 001",
        "Body".into(),
        Some(Pdf {
            name: "2026-07-01_o2-work_001.pdf",
            bytes: pdf.clone(),
        }),
    )
    .unwrap();
    let text = String::from_utf8(encoded.bytes).unwrap();
    assert!(text.is_ascii());
    assert!(text.contains("To: inbox@example.org\r\n"));
    let (_, part) = text.split_once("Content-Type: application/pdf").unwrap();
    let (_, body) = part.split_once("\r\n\r\n").unwrap();
    assert!(text.contains("filename=\"2026-07-01_o2-work_001.pdf\""));
    let body: String = body
        .split("\r\n--")
        .next()
        .unwrap()
        .split_whitespace()
        .collect();
    assert_eq!(BASE64_STANDARD.decode(body).unwrap(), pdf);
}

#[tokio::test]
async fn sign_in_over_both_encryption_modes_and_reuse_the_session() {
    for encryption in [Encryption::Tls, Encryption::StartTls] {
        let server = Server::start(encryption, ACCEPT).await;
        let mut mailer = Mailer::with(&server.mail, server.store("good"), None, server.trusted());
        for _ in 0..2 {
            assert_eq!(mailer.ready().await.unwrap(), 5000);
            assert_eq!(
                mailer.submit(&message(&server.mail)).await,
                Outcome::Accepted
            );
        }
        mailer.close().await;
        let log = server.log.lock().unwrap();
        assert_eq!(log.messages.len(), 2);
        let count = |verb| log.commands.iter().filter(|c| c.starts_with(verb)).count();
        assert_eq!(count("AUTH"), 1);
        assert_eq!(count("QUIT"), 1);
    }
}

#[tokio::test]
async fn test_message_has_no_attachment_and_reports_the_outcome() {
    for (last, outcome) in [
        (Final::Accept, Outcome::Accepted),
        (Final::Reject, Outcome::Rejected(552)),
        (Final::Disconnect, Outcome::Unknown),
    ] {
        let server = Server::start(Encryption::Tls, Script { last, ..ACCEPT }).await;
        let mut mailer = Mailer::with(&server.mail, server.store("good"), None, server.trusted());
        assert_eq!(test_with(&server.mail, &mut mailer).await.unwrap(), outcome);
        let log = server.log.lock().unwrap();
        assert!(log.messages[0].contains("It contains no invoice"));
        assert!(!log.messages[0].contains("application/pdf"));
    }
}

#[tokio::test]
async fn explicit_replies_are_definite_and_a_lost_reply_is_unknown() {
    for (script, expected) in [
        (
            Script {
                recipient: "451 later",
                ..ACCEPT
            },
            Outcome::Rejected(451),
        ),
        (
            Script {
                last: Final::Reject,
                ..ACCEPT
            },
            Outcome::Rejected(552),
        ),
        (
            Script {
                last: Final::Disconnect,
                ..ACCEPT
            },
            Outcome::Unknown,
        ),
    ] {
        let server = Server::start(Encryption::Tls, script).await;
        let mut mailer = Mailer::with(&server.mail, server.store("good"), None, server.trusted());
        mailer.ready().await.unwrap();
        assert_eq!(mailer.submit(&message(&server.mail)).await, expected);
        // A failed session is replaced, and the message is never repeated.
        mailer.ready().await.unwrap();
        let sent = server.log.lock().unwrap().messages.len();
        assert_eq!(sent, usize::from(expected != Outcome::Rejected(451)));
    }
}

#[tokio::test]
async fn untrusted_certificates_and_missing_upgrades_never_reveal_the_password() {
    for encryption in [Encryption::Tls, Encryption::StartTls] {
        let server = Server::start(encryption, ACCEPT).await;
        let tls = TlsParameters::builder("localhost".into());
        let mut mailer = Mailer::with(&server.mail, server.store("good"), None, tls);
        assert!(mailer.ready().await.is_err());
        let log = server.log.lock().unwrap();
        assert!(!log.commands.iter().any(|c| c.starts_with("AUTH")));
    }
    let script = Script {
        starttls: false,
        ..ACCEPT
    };
    let server = Server::start(Encryption::StartTls, script).await;
    let mut mailer = Mailer::with(&server.mail, server.store("good"), None, server.trusted());
    let error = mailer.ready().await.unwrap_err().to_string();
    assert!(error.contains("STARTTLS"), "{error}");
    let log = server.log.lock().unwrap();
    assert!(!log.commands.iter().any(|c| c.starts_with("AUTH")));
}

#[tokio::test]
async fn only_a_verified_password_reaches_the_keyring() {
    let server = Server::start(Encryption::Tls, ACCEPT).await;
    let saved = |mailer: &Mailer<'_, Memory>| {
        mailer
            .store
            .read(&server.key())
            .unwrap()
            .map(|p| p.expose_secret().to_owned())
    };
    let wrong_user = Answers::new("unused", "bad");
    let user = Answers::new("good", "good");
    let run = |store, user| Mailer::with(&server.mail, store, user, server.trusted());

    let mut background = run(Memory::default(), None);
    let error = background.ready().await.unwrap_err().to_string();
    assert!(error.contains("interactively"));
    assert!(server.log.lock().unwrap().commands.is_empty());

    let mut rejected = run(server.store("old"), None);
    let error = rejected.ready().await.unwrap_err().to_string();
    assert!(error.contains("rejected") && !error.contains("sensitive-marker"));
    assert_eq!(saved(&rejected).unwrap(), "old");

    let mut wrong = run(server.store("old"), Some(&wrong_user as &dyn Prompt));
    assert!(wrong.ready().await.is_err());
    assert_eq!(saved(&wrong).unwrap(), "old");

    let mut replaced = run(server.store("old"), Some(&user));
    replaced.ready().await.unwrap();
    assert_eq!(saved(&replaced).unwrap(), "good");

    let mut fresh = run(Memory::default(), Some(&user));
    fresh.ready().await.unwrap();
    assert_eq!(saved(&fresh).unwrap(), "good");
    assert_eq!(
        *user.asked.lock().unwrap(),
        ["Smtp { rejected: true }", "Smtp { rejected: false }"]
    );
}

#[tokio::test]
async fn the_lower_size_limit_applies() {
    for (size, limit) in [
        ("SIZE 1000", 1000),
        ("SIZE 99999999", MAX_MESSAGE),
        ("SIZE 0", MAX_MESSAGE),
        ("SIZE", MAX_MESSAGE),
        ("8BITMIME", MAX_MESSAGE),
    ] {
        let server = Server::start(Encryption::Tls, Script { size, ..ACCEPT }).await;
        let mut mailer = Mailer::with(&server.mail, server.store("good"), None, server.trusted());
        assert_eq!(mailer.ready().await.unwrap(), limit, "{size}");
    }
}

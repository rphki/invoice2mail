use std::process::ExitCode;

mod credentials;
mod http;
mod invoice2mail;
mod keystore;
mod prompt;
mod reason;
mod shutdown;
mod sources;
mod tty;

use invoice2mail::{Request, json};
use reason::{Code, Reason};

#[tokio::main]
async fn main() -> ExitCode {
    tracing_subscriber::fmt()
        .with_writer(std::io::stderr)
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("invoice2mail=info")),
        )
        .init();

    // Look at the raw arguments, because wrong ones are reported as JSON as well.
    let as_json = std::env::args_os().any(|arg| arg == "--json");
    let request = match Request::parse(std::env::args_os()) {
        Ok(request) => request,
        Err(error) if as_json && error.exit_code() != 0 => {
            let text = error.to_string();
            let text = text.trim_start_matches("error: ").trim_end();
            json::write(&json::start());
            json::write(&json::failure(invoice2mail::error_code(&error), text));
            return ExitCode::from(error.exit_code() as u8);
        }
        Err(error) => {
            let _ = error.print();
            return ExitCode::from(error.exit_code() as u8);
        }
    };
    shutdown::install_handler();

    if request.json {
        return run_json(&request).await;
    }

    // The only place that decides whether somebody can answer questions.
    let terminal = tty::Terminal::attached();
    let user = terminal.as_ref().map(|t| t as &dyn prompt::Prompt);
    match request.execute(user).await {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(error) => {
            eprintln!("Error: {error}");
            ExitCode::from(1)
        }
    }
}

/// Nobody can answer questions in this mode yet, so nothing asks for them.
async fn run_json(request: &Request) -> ExitCode {
    json::write(&json::start());
    let (ok, result) = match json::execute(request, None, json::write).await {
        Ok(result) => result,
        Err(error) => {
            let reason = Reason::of(&error, Code::Failed);
            (false, json::failure(&reason.code.to_string(), &reason.text))
        }
    };
    json::write(&result);
    if ok {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}

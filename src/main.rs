use std::process::ExitCode;

mod credentials;
mod http;
mod invoice2mail;
mod keystore;
mod prompt;
mod shutdown;
mod sources;
mod tty;

#[tokio::main]
async fn main() -> ExitCode {
    tracing_subscriber::fmt()
        .with_writer(std::io::stderr)
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("invoice2mail=info")),
        )
        .init();

    let request = match invoice2mail::Request::parse(std::env::args_os()) {
        Ok(request) => request,
        Err(error) => {
            let _ = error.print();
            return ExitCode::from(error.exit_code() as u8);
        }
    };
    shutdown::install_handler();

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

use std::sync::atomic::{AtomicBool, Ordering};

static SHUTDOWN: AtomicBool = AtomicBool::new(false);

pub fn install_handler() {
    tokio::spawn(async {
        if tokio::signal::ctrl_c().await.is_ok() {
            crate::err!(
                "Received interrupt. Finishing current invoice and exiting… Interrupt again to stop immediately."
            );
            request();
        }
        // A submission can wait minutes for its reply. The next writer marks an
        // abandoned delivery as uncertain, so leaving here is safe.
        if tokio::signal::ctrl_c().await.is_ok() {
            crate::err!("Interrupted again. Exiting now.");
            std::process::exit(1);
        }
    });
}

/// Lets the current invoice finish, like the first interrupt.
pub fn request() {
    SHUTDOWN.store(true, Ordering::Relaxed);
}

pub fn is_shutting_down() -> bool {
    SHUTDOWN.load(Ordering::Relaxed)
}

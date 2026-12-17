//! Kernote server binary.
//!
//! Usage:
//!   kernote-server                         Start the API (default 127.0.0.1:8787)
//!   kernote-server --print-openapi         Print the generated OpenAPI JSON
//!   kernote-server --help | --version
//!
//! Environment:
//!   KERNOTE_DB_PATH                    SQLite file (default: kernote.db)
//!   KERNOTE_BIND                       Listen address (default: 127.0.0.1:8787)
//!   KERNOTE_SCHEDULER_INTERVAL_SECS    Scheduler tick interval (default: 15)
//!   KERNOTE_SCHEDULER                  Set to `off` to disable background ticks
//!   KERNOTE_SMTP_HOST                  SMTP host for confirmation emails (default: 127.0.0.1)
//!   KERNOTE_SMTP_PORT                  SMTP port (default: 1025, Mailpit)
//!   KERNOTE_SMTP_FROM                  Sender address (default: Kernote <no-reply@kernote.local>)
//!   KERNOTE_PUBLIC_URL                 Public web app URL used in email links (default: http://localhost:4300)
//!   RUST_LOG                         Tracing filter (default: kernote_server=info)
//!
//! Legacy `KERNO_*` environment variables and an existing `kerno.db` next to
//! the configured path are still accepted for a smooth upgrade.

use std::error::Error;
use std::path::PathBuf;
use std::time::Duration;

use kernote_server::automations::spawn_scheduler;
use kernote_server::{build_app, db, openapi_json, AppState, MailConfig, Mailer, RateLimiter};
use tokio::net::TcpListener;
use tracing_subscriber::EnvFilter;

const USAGE: &str = "\
Kernote local server

USAGE:
    kernote-server [OPTIONS]

OPTIONS:
    --print-openapi    Print the generated OpenAPI JSON to stdout and exit
    --version          Print the version and exit
    -h, --help         Show this help

ENVIRONMENT:
    KERNOTE_DB_PATH                    SQLite database file (default: kernote.db)
    KERNOTE_BIND                       Listen address (default: 127.0.0.1:8787)
    KERNOTE_SCHEDULER_INTERVAL_SECS    Scheduler tick interval in seconds (default: 15)
    KERNOTE_SCHEDULER                  Set to off/false/0 to disable scheduler ticks
    KERNOTE_SMTP_HOST                  SMTP host (default: 127.0.0.1)
    KERNOTE_SMTP_PORT                  SMTP port (default: 1025, Mailpit)
    KERNOTE_SMTP_FROM                  Sender address (default: Kernote <no-reply@kernote.local>)
    KERNOTE_PUBLIC_URL                 Web app URL used in confirmation links (default: http://localhost:4300)
    RUST_LOG                         Tracing filter (default: kernote_server=info)
";

#[tokio::main]
async fn main() {
    if let Err(error) = run().await {
        eprintln!("kernote-server: {error}");
        std::process::exit(1);
    }
}

async fn run() -> Result<(), Box<dyn Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.iter().any(|arg| arg == "--help" || arg == "-h") {
        print!("{USAGE}");
        return Ok(());
    }
    if args.iter().any(|arg| arg == "--version") {
        println!("kernote-server {}", env!("CARGO_PKG_VERSION"));
        return Ok(());
    }
    if args.iter().any(|arg| arg == "--print-openapi") {
        println!("{}", openapi_json());
        return Ok(());
    }
    if let Some(unknown) = args.iter().find(|arg| arg.starts_with('-')) {
        return Err(format!("unknown option {unknown}; run with --help").into());
    }

    let filter = EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| EnvFilter::new("kernote_server=info,tower_http=info"));
    tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_writer(std::io::stderr)
        .init();

    let db_path = resolve_db_path();
    let bind = env_value("KERNOTE_BIND", "KERNO_BIND").unwrap_or_else(|| "127.0.0.1:8787".into());
    let scheduler_off = env_value("KERNOTE_SCHEDULER", "KERNO_SCHEDULER")
        .map(|value| matches!(value.to_ascii_lowercase().as_str(), "off" | "false" | "0"))
        .unwrap_or(false);
    let interval_secs: u64 = match env_value(
        "KERNOTE_SCHEDULER_INTERVAL_SECS",
        "KERNO_SCHEDULER_INTERVAL_SECS",
    ) {
        Some(raw) => raw
            .parse()
            .map_err(|_| "KERNOTE_SCHEDULER_INTERVAL_SECS must be a positive integer")?,
        None => 15,
    };
    if interval_secs == 0 {
        return Err("KERNOTE_SCHEDULER_INTERVAL_SECS must be greater than zero".into());
    }

    kernote_server::auth::warm_dummy_password_hash();
    let mail_config = MailConfig::from_env()?;
    let smtp_host = mail_config.smtp_host.clone();
    let smtp_port = mail_config.smtp_port;
    let mailer = Mailer::smtp(mail_config);

    let pool = db::connect_file(&db_path).await?;
    let scheduler = if scheduler_off {
        None
    } else {
        Some(spawn_scheduler(
            pool.clone(),
            Duration::from_secs(interval_secs),
        ))
    };

    let shutdown_pool = pool.clone();
    let listener = TcpListener::bind(&bind).await?;
    tracing::info!(address = %listener.local_addr()?, db = %db_path, scheduler_interval_secs = interval_secs, smtp = %format!("{smtp_host}:{smtp_port}"), "Kernote server listening");
    let result = axum::serve(
        listener,
        build_app(AppState {
            pool,
            mailer,
            rate_limiter: RateLimiter::default(),
        }),
    )
    .with_graceful_shutdown(shutdown_signal())
    .await;

    if let Some(handle) = scheduler {
        handle.abort();
        let _ = handle.await;
    }
    shutdown_pool.close().await;
    result?;
    Ok(())
}

fn env_value(primary: &str, legacy: &str) -> Option<String> {
    std::env::var(primary)
        .ok()
        .or_else(|| std::env::var(legacy).ok())
}

/// Resolve the SQLite file, falling back to a legacy `kerno.db` sibling when
/// the new `kernote.db` path does not exist yet so existing data keeps working.
fn resolve_db_path() -> String {
    let configured = env_value("KERNOTE_DB_PATH", "KERNO_DB_PATH");
    let candidate = configured.unwrap_or_else(|| "kernote.db".into());
    let path = PathBuf::from(&candidate);
    if !path.exists() && path.file_name().and_then(|name| name.to_str()) == Some("kernote.db") {
        let legacy = path.with_file_name("kerno.db");
        if legacy.exists() {
            tracing::info!(
                legacy = %legacy.display(),
                "using legacy database file; rename it to kernote.db when convenient"
            );
            return legacy.to_string_lossy().into_owned();
        }
    }
    candidate
}

async fn shutdown_signal() {
    let ctrl_c = async {
        if let Err(error) = tokio::signal::ctrl_c().await {
            tracing::error!(%error, "failed to listen for Ctrl+C");
        }
    };

    #[cfg(unix)]
    let terminate = async {
        match tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()) {
            Ok(mut sigterm) => {
                sigterm.recv().await;
            }
            Err(error) => {
                tracing::error!(%error, "failed to listen for SIGTERM");
                std::future::pending::<()>().await;
            }
        }
    };

    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();

    tokio::select! {
        () = ctrl_c => tracing::info!("SIGINT received, shutting down"),
        () = terminate => tracing::info!("SIGTERM received, shutting down"),
    }
}

#[cfg(all(test, unix))]
mod shutdown_tests {
    use super::shutdown_signal;
    use std::time::Duration;

    #[tokio::test]
    async fn shutdown_signal_resolves_on_sigterm() {
        let handle = tokio::spawn(shutdown_signal());
        // Yield once so the signal handler is registered before sending SIGTERM.
        tokio::task::yield_now().await;

        let status = std::process::Command::new("kill")
            .args(["-TERM", &std::process::id().to_string()])
            .status()
            .expect("invoke kill -TERM");
        assert!(status.success());

        tokio::time::timeout(Duration::from_secs(2), handle)
            .await
            .expect("shutdown_signal should resolve promptly on SIGTERM")
            .expect("shutdown_signal task panicked");
    }
}

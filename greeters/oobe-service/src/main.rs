//! denial-oobe-service: `main` only parses the arguments, sets up logging
//! and runs [`denial_oobe_service::serve`]; everything else is in the
//! library, where it can be tested.

use std::io::Write;

/// A logger to stderr, filtered by `RUST_LOG` (`error`, `warn`, `info`,
/// `debug`). No password is ever logged by the service.
struct Stderr;

impl log::Log for Stderr {
    fn enabled(&self, metadata: &log::Metadata<'_>) -> bool {
        metadata.level() <= log::max_level()
    }

    fn log(&self, record: &log::Record<'_>) {
        if !self.enabled(record.metadata()) {
            return;
        }
        let _ = writeln!(std::io::stderr(), "{}: {}", record.level(), record.args());
    }

    fn flush(&self) {
        let _ = std::io::stderr().flush();
    }
}

fn main() {
    match std::env::args().nth(1).as_deref() {
        Some("--version" | "-V") => {
            println!("denial-oobe-service {}", env!("CARGO_PKG_VERSION"));
            return;
        }
        Some("--help" | "-h") => {
            println!(
                "Usage: denial-oobe-service\n\n\
                 Root D-Bus service org.denialwm.Oobe1 for Denial's first-start wizard. Run by \
                 systemd on the system bus; it creates the first user, sets the system locale \
                 and time zone, and upgrades the system with the distribution's package manager."
            );
            return;
        }
        Some(other) => {
            eprintln!("denial-oobe-service: unknown argument: {other}");
            std::process::exit(2);
        }
        None => {}
    }

    let level = match std::env::var("RUST_LOG").as_deref() {
        Ok("error") => log::LevelFilter::Error,
        Ok("warn") => log::LevelFilter::Warn,
        Ok("debug" | "trace") => log::LevelFilter::Debug,
        _ => log::LevelFilter::Info,
    };
    log::set_logger(&Stderr).ok();
    log::set_max_level(level);

    if let Err(error) = futures_lite::future::block_on(denial_oobe_service::serve()) {
        log::error!("oobe-service: {error}");
        std::process::exit(1);
    }
}

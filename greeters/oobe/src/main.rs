//! denial-oobe: the first-start wizard. `main` only parses the arguments,
//! sets up logging and calls [`denial_oobe::run`]; everything else is in
//! the library, where it can be tested.

use std::io::Write;

/// A logger to stderr, as the other Denial apps write, filtered by
/// `RUST_LOG` (`error`, `warn`, `info`, `debug`). The wizard logs no
/// credentials: only the step changes and what the services said.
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
    let mut offline = false;
    for arg in std::env::args().skip(1) {
        match arg.as_str() {
            "--version" | "-V" => {
                println!("denial-oobe {}", env!("CARGO_PKG_VERSION"));
                return;
            }
            "--help" | "-h" => {
                println!(
                    "Usage: denial-oobe [--offline]\n\n\
                     Denial's first-start wizard. Run by greetd as the `greeter` user on a device's \
                     first boot; it reads /etc/denial-oobe/config.toml and talks to greetd through \
                     GREETD_SOCK, to org.denialwm.Oobe1 and the Wi-Fi manager on the system bus.\n\n\
                     --offline  Use made-up services in this process and touch nothing on the system; \
                     for trying the wizard on an ordinary desktop."
                );
                return;
            }
            "--offline" => offline = true,
            other => {
                eprintln!("denial-oobe: unknown argument: {other}");
                std::process::exit(2);
            }
        }
    }

    let level = match std::env::var("RUST_LOG").as_deref() {
        Ok("error") => log::LevelFilter::Error,
        Ok("warn") => log::LevelFilter::Warn,
        Ok("debug" | "trace") => log::LevelFilter::Debug,
        _ => log::LevelFilter::Info,
    };
    log::set_logger(&Stderr).ok();
    log::set_max_level(level);

    if let Err(error) = denial_oobe::run(offline) {
        log::error!("oobe: {error}");
        std::process::exit(1);
    }
}

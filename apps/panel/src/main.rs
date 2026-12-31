//! Entry point: parses the command line, then opens the Panel window.

use std::io::Write;

use denial_panel::{Cli, HELP, app};

/// A logger to stderr, filtered by `RUST_LOG` (`error`, `warn`, `info`,
/// `debug`). The panel logs configuration and extension warnings only.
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
    // Keep glibc's allocator arenas small, as Denial's own apps do.
    // SAFETY: mallopt only sets an allocator parameter.
    unsafe {
        libc::mallopt(libc::M_ARENA_MAX, 2);
    }
    let level = match std::env::var("RUST_LOG").as_deref() {
        Ok("error") => log::LevelFilter::Error,
        Ok("warn") => log::LevelFilter::Warn,
        Ok("debug" | "trace") => log::LevelFilter::Debug,
        _ => log::LevelFilter::Info,
    };
    log::set_logger(&Stderr).ok();
    log::set_max_level(level);

    let cli = match Cli::parse(std::env::args().skip(1)) {
        Ok(cli) => cli,
        Err(error) => {
            eprintln!("denial-panel: {error}");
            std::process::exit(2);
        }
    };
    if cli.help {
        print!("{HELP}");
        return;
    }
    if cli.version {
        println!("denial-panel {}", env!("CARGO_PKG_VERSION"));
        return;
    }
    if let Err(error) = app::run(&cli) {
        eprintln!("denial-panel: {error}");
        std::process::exit(1);
    }
}

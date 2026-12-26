//! denial-oobe: Denial's first-start wizard, a greetd greeter that runs
//! before there is any user (`docs/decisions/0003-oobe-vs-welcome.md`).
//!
//! The modules:
//!
//! - [`config`]: the administrator's `config.toml`, bound to
//!   `config.schema.json`.
//! - [`flow`]: which step is shown, what each has collected and when it
//!   may be left; pure logic, tested without a window.
//! - [`platform`]: what the wizard needs from the system, as traits with
//!   fakes; no `Window` in sight.
//! - [`service`]: the wizard's side of `org.denialwm.Oobe1`, the root
//!   system service that does what the `greeter` user cannot.
//! - [`wifi`]: NetworkManager or iwd, whichever the device runs.
//! - [`greetd`]: greetd's IPC, used once at the end to start the new
//!   user's session.
//! - [`app`]: the GPUI window; [`app::flow`] is the step state machine.
//! - [`ui`]: how the steps look and the Simplified Chinese words.

pub mod app;
pub mod config;
pub mod greetd;
pub mod platform;
pub mod ui;

use std::sync::Arc;

/// Runs the wizard until the session starts or the window is closed.
///
/// `offline` uses made-up services and never touches the system: no D-Bus,
/// no `useradd` / `chpasswd`, no Wi-Fi manager, no greetd. It is for trying
/// the wizard on an ordinary desktop; a real first start passes `false`.
pub fn run(offline: bool) -> Result<(), String> {
    let loaded = config::load();
    for warning in &loaded.warnings {
        log::warn!("oobe: config {}: {}", warning.path, warning.message);
    }
    let config = loaded.config;
    let (accounts, wireless, greeter): (
        Arc<dyn platform::Accounts>,
        Arc<dyn platform::Wireless>,
        Arc<dyn platform::Greeter>,
    ) = if offline {
        log::info!(
            "oobe: offline mode: using local demo services, nothing on the system is touched"
        );
        (
            Arc::new(platform::offline::OfflineAccounts),
            Arc::new(platform::offline::OfflineWireless::new()),
            Arc::new(platform::offline::OfflineGreeter),
        )
    } else {
        let accounts: Arc<dyn platform::Accounts> =
            match futures_lite::future::block_on(platform::service::Service::connect()) {
                Ok(service) => Arc::new(service),
                Err(error) => {
                    log::warn!("oobe: the system bus is not reachable: {error}");
                    Arc::new(platform::service::Missing)
                }
            };
        let wireless: Arc<dyn platform::Wireless> =
            match futures_lite::future::block_on(platform::wifi::Wifi::open()) {
                Ok(wifi) => Arc::new(wifi),
                Err(error) => {
                    log::warn!("oobe: Wi-Fi is not reachable: {error}");
                    Arc::new(platform::NoWireless)
                }
            };
        let greeter: Arc<dyn platform::Greeter> = Arc::new(greetd::SocketGreeter::new());
        (accounts, wireless, greeter)
    };
    app::run(
        config,
        app::Services {
            accounts,
            wireless,
            greeter,
        },
    );
    Ok(())
}

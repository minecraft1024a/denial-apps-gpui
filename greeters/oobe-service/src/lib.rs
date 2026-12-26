//! denial-oobe-service: root's part of Denial's first-start wizard, on the
//! system bus as `org.denialwm.Oobe1`. The wizard (`greeters/oobe`) runs as
//! the `greeter` user before any user exists and cannot create an account
//! or change the system itself; this service does that for it, and only
//! for it.
//!
//! The modules:
//!
//! - [`users`]: validate the request, run `useradd` and `chpasswd` (the
//!   password only on stdin), filter groups that exist.
//! - [`bus`]: the D-Bus interface, the greeter-only check, the systemd
//!   locale / time zone calls.
//! - [`network`]: whether a default route exists, checked before starting
//!   the package manager.
//! - [`update`]: detect the distribution's package manager, run its
//!   fixed non-interactive upgrade, and report its progress.
//!
//! There is no configuration: the protocol and the wizard's system config
//! decide everything this service does.

pub mod bus;
pub mod network;
pub mod update;
pub mod users;

pub use bus::Service;

use denial_greeter_oobe_protocol::{NAME, PATH};

/// Serves `org.denialwm.Oobe1` on the system bus until the process is
/// stopped. Must be called as root; the caller's uid is checked here too so
/// a mis-started service does not quietly run as a user.
pub async fn serve() -> Result<(), String> {
    if unsafe { libc::geteuid() } != 0 {
        return Err("denial-oobe-service must run as root".into());
    }
    let _connection = zbus::connection::Builder::system()
        .map_err(|error| error.to_string())?
        .name(NAME)
        .map_err(|error| error.to_string())?
        .serve_at(PATH, Service::new())
        .map_err(|error| error.to_string())?
        .build()
        .await
        .map_err(|error| format!("taking {NAME} on the system bus: {error}"))?;
    log::info!("oobe-service: serving {NAME} at {PATH}");
    std::future::pending::<()>().await;
    Ok(())
}

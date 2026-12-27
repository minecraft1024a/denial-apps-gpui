//! `org.denialwm.Oobe1` on the system bus: root's part of the first-start
//! wizard. Only the `greeter` user may call it; the system bus policy in
//! `packaging/` says the same, and this checks the sender's uid itself so
//! the service is safe even without the policy installed.
//!
//! Every method answers with a status string (`ok`, `taken`,
//! `unavailable`, `failed <why>`, ...) rather than relying on D-Bus error
//! names, except for a caller that is not the greeter, which gets
//! `AccessDenied`. The package update reports on the `Progress` signal.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use denial_greeter_oobe_protocol::{PATH, check_locale, check_timezone, said};
use zbus::message::Header;
use zbus::object_server::SignalEmitter;
use zbus::{Connection, fdo, interface, proxy};

use crate::users;

#[proxy(
    interface = "org.freedesktop.locale1",
    default_service = "org.freedesktop.locale1",
    default_path = "/org/freedesktop/locale1"
)]
trait Locale1 {
    /// `SetLocale` takes an array of `VARIABLE=VALUE` entries, e.g.
    /// `["LANG=zh_CN.UTF-8"]`, not the bare locale name.
    fn set_locale(&self, locale: Vec<String>, interactive: bool) -> zbus::Result<()>;
}

#[proxy(
    interface = "org.freedesktop.timedate1",
    default_service = "org.freedesktop.timedate1",
    default_path = "/org/freedesktop/timedate1"
)]
trait Timedate1 {
    fn set_timezone(&self, timezone: &str, interactive: bool) -> zbus::Result<()>;
}

/// The service's object; it holds only whether an update is already
/// running, so two wizards (or two clicks) cannot update at once.
pub struct Service {
    busy: Arc<AtomicBool>,
}

impl Default for Service {
    fn default() -> Self {
        Self::new()
    }
}

impl Service {
    pub fn new() -> Self {
        Self {
            busy: Arc::new(AtomicBool::new(false)),
        }
    }
}

#[interface(name = "org.denialwm.Oobe1")]
impl Service {
    /// Creates the first local user and sets its password. The password
    /// goes to `chpasswd` on stdin and is never logged or put in argv.
    // The header and connection are injected by zbus and count as arguments
    // to clippy; the D-Bus method itself takes the five fields of the user.
    #[allow(clippy::too_many_arguments)]
    async fn create_user(
        &self,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] connection: &Connection,
        name: String,
        real_name: String,
        password: String,
        root_password: String,
        shell: String,
        groups: Vec<String>,
    ) -> fdo::Result<String> {
        allow(&header, connection).await?;
        blocking(move || {
            users::create_user(users::Request {
                name,
                real_name,
                password,
                root_password,
                shell,
                groups,
            })
        })
        .await
    }

    /// Sets the system locale through `org.freedesktop.locale1`.
    async fn set_locale(
        &self,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] connection: &Connection,
        locale: String,
    ) -> fdo::Result<String> {
        allow(&header, connection).await?;
        if let Err(why) = check_locale(&locale) {
            return Ok(said::failed(why));
        }
        let answer = match Locale1Proxy::new(connection).await {
            Ok(proxy) => proxy.set_locale(vec![format!("LANG={locale}")], true).await,
            Err(error) => Err(error),
        };
        Ok(systemd_answer(answer))
    }

    /// Sets the time zone through `org.freedesktop.timedate1`.
    async fn set_timezone(
        &self,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] connection: &Connection,
        zone: String,
    ) -> fdo::Result<String> {
        allow(&header, connection).await?;
        if let Err(why) = check_timezone(&zone) {
            return Ok(said::failed(why));
        }
        // Only names that exist under the system's zoneinfo directory are
        // passed to timedated; the check above already rules out `..` and
        // absolute paths.
        let path = std::path::Path::new("/usr/share/zoneinfo").join(&zone);
        if !path.is_file() {
            return Ok(said::failed("no such time zone"));
        }
        let answer = match Timedate1Proxy::new(connection).await {
            Ok(proxy) => proxy.set_timezone(&zone, true).await,
            Err(error) => Err(error),
        };
        Ok(systemd_answer(answer))
    }

    /// Starts the distribution's package manager upgrade. Answers
    /// `checking` at once; `Progress` reports `progress <done> <total>`
    /// (`total` 0 when the manager reports no count), `output <line>` for
    /// the command and its cleaned output, then `up-to-date`, `finished`,
    /// `unavailable` or `failed <why>`.
    async fn update_packages(
        &self,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] connection: &Connection,
    ) -> fdo::Result<String> {
        allow(&header, connection).await?;
        if self.busy.swap(true, Ordering::SeqCst) {
            return Ok(said::failed("an update is already running"));
        }
        let connection = connection.clone();
        let busy = self.busy.clone();
        let spawned = std::thread::Builder::new()
            .name("oobe-update".into())
            .spawn(move || crate::update::run(connection, busy));
        if let Err(error) = spawned {
            self.busy.store(false, Ordering::SeqCst);
            return Ok(said::failed(format!("could not start the update: {error}")));
        }
        Ok(said::CHECKING.to_owned())
    }

    /// A status word, `progress <done> <total>`, `output <line>`, or
    /// `failed <why>`.
    #[zbus(signal)]
    async fn progress(emitter: &SignalEmitter<'_>, status: &str) -> zbus::Result<()>;
}

/// Sends a `Progress` signal on the service's object.
pub(crate) async fn emit_progress(connection: &Connection, status: &str) {
    let emitter = match SignalEmitter::new(connection, PATH) {
        Ok(emitter) => emitter,
        Err(error) => {
            log::warn!("oobe-service: signal emitter: {error}");
            return;
        }
    };
    if let Err(error) = Service::progress(&emitter, status).await {
        log::warn!("oobe-service: progress signal: {error}");
    }
}

/// A systemd answer as a status word.
fn systemd_answer(answer: zbus::Result<()>) -> String {
    match answer {
        Ok(()) => said::OK.to_owned(),
        Err(error) if missing(&error) => said::UNAVAILABLE.to_owned(),
        Err(error) => said::failed(error),
    }
}

/// Whether `error` says the service is not on the bus.
pub(crate) fn missing(error: &zbus::Error) -> bool {
    match error {
        zbus::Error::MethodError(name, ..) => {
            let name = name.as_str();
            name.ends_with(".ServiceUnknown") || name.ends_with(".NameHasNoOwner")
        }
        zbus::Error::FDO(error) => matches!(
            error.as_ref(),
            zbus::fdo::Error::ServiceUnknown(_) | zbus::fdo::Error::NameHasNoOwner(_)
        ),
        _ => false,
    }
}

/// Refuses any sender that is not the `greeter` user.
async fn allow(header: &Header<'_>, connection: &Connection) -> fdo::Result<()> {
    let sender = header
        .sender()
        .ok_or_else(|| fdo::Error::Failed("the message has no sender".into()))?;
    let name = zbus::names::BusName::try_from(sender.as_str())
        .map_err(|error| fdo::Error::Failed(format!("bad sender name: {error}")))?;
    let dbus = zbus::fdo::DBusProxy::new(connection).await?;
    let uid = dbus.get_connection_unix_user(name).await?;
    match greeter_uid() {
        Some(greeter) if greeter == uid => Ok(()),
        _ => Err(fdo::Error::AccessDenied(
            "only the greeter user may call org.denialwm.Oobe1".into(),
        )),
    }
}

/// The `greeter` user's uid from `/etc/passwd`, or `None` when there is no
/// such account (in which case nobody is allowed to call).
fn greeter_uid() -> Option<u32> {
    let passwd = std::fs::read_to_string("/etc/passwd").ok()?;
    users::uid_of(&passwd, "greeter")
}

/// Runs blocking work off the bus executor.
async fn blocking<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> fdo::Result<T> {
    let (reply, answer) = async_channel::bounded(1);
    std::thread::Builder::new()
        .name("oobe-work".into())
        .spawn(move || {
            let _ = reply.send_blocking(work());
        })
        .map_err(|error| fdo::Error::Failed(format!("starting a worker: {error}")))?;
    answer
        .recv()
        .await
        .map_err(|_| fdo::Error::Failed("the worker stopped".into()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn systemd_errors_are_classified() {
        let message = zbus::Message::signal("/", "org.denialwm.Test", "Signal")
            .unwrap()
            .build(&())
            .unwrap();
        let missing_service = zbus::Error::MethodError(
            "org.freedesktop.DBus.Error.ServiceUnknown"
                .try_into()
                .unwrap(),
            None,
            message.clone(),
        );
        assert!(missing(&missing_service));
        let other = zbus::Error::MethodError(
            "org.freedesktop.DBus.Error.AccessDenied"
                .try_into()
                .unwrap(),
            None,
            message,
        );
        assert!(!missing(&other));
        assert_eq!(systemd_answer(Ok(())), said::OK);
        assert_eq!(systemd_answer(Err(missing_service)), said::UNAVAILABLE);
    }
}

//! The wizard's side of `org.denialwm.Oobe1`: the system service that does
//! root's work (`greeters/oobe-service`). Before the first user there is no
//! polkit agent to ask for a password, so the wizard cannot do these itself;
//! the service does them for the `greeter` user, and only for it.
//!
//! Every method answers with a string that says how it went, so one
//! interface serves every call and the wizard never has to guess from a
//! D-Bus error name. The service is optional: where it is not installed,
//! every call answers [`Set::Unavailable`], and the wizard says so and goes
//! on — except the account step, which cannot be skipped.

use futures_lite::StreamExt;
use zbus::proxy;

use crate::platform::{Accounts, Created, NewUser, Set, Update};

pub use denial_greeter_oobe_protocol::{INTERFACE, NAME, PATH, said};

#[proxy(
    interface = "org.denialwm.Oobe1",
    default_service = "org.denialwm.Oobe1",
    default_path = "/org/denialwm/Oobe1"
)]
trait Oobe1 {
    /// Creates the user. The password travels in memory, on the system bus,
    /// to a root process; the service writes it to the shadow file through
    /// `chpasswd` and never to a log.
    fn create_user(
        &self,
        name: &str,
        real_name: &str,
        password: &str,
        root_password: &str,
        shell: &str,
        groups: &[&str],
    ) -> zbus::Result<String>;

    fn set_locale(&self, locale: &str) -> zbus::Result<String>;

    fn set_timezone(&self, zone: &str) -> zbus::Result<String>;

    /// Starts the update; how it goes comes on the `Progress` signal.
    fn update_packages(&self) -> zbus::Result<String>;

    /// A status word, `progress <done> <total>`, `output <line>`, or
    /// `failed <why>`.
    #[zbus(signal)]
    fn progress(&self, status: String) -> zbus::Result<()>;
}

/// [`Accounts`] through the service.
pub struct Service {
    connection: zbus::Connection,
}

impl Service {
    /// Connects to the system bus; the proxy is built per call so a service
    /// that starts later is found.
    pub async fn connect() -> zbus::Result<Self> {
        Ok(Self {
            connection: zbus::Connection::system().await?,
        })
    }
}

/// Whether `error` says the service is not there to answer.
pub fn missing(error: &zbus::Error) -> bool {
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

/// Used when the system bus cannot be reached at all: every call says the
/// service is unavailable, so the wizard can still run its steps.
pub struct Missing;

impl Accounts for Missing {
    fn create_user(&self, mut user: NewUser) -> futures_lite::future::Boxed<Created> {
        user.discard();
        Box::pin(async { Created::Unavailable("the OOBE service is not installed".into()) })
    }

    fn set_locale(&self, _: String) -> futures_lite::future::Boxed<Set> {
        Box::pin(async { Set::Unavailable("the OOBE service is not installed".into()) })
    }

    fn set_timezone(&self, _: String) -> futures_lite::future::Boxed<Set> {
        Box::pin(async { Set::Unavailable("the OOBE service is not installed".into()) })
    }

    fn update_packages(
        &self,
        report: async_channel::Sender<Update>,
    ) -> futures_lite::future::Boxed<()> {
        Box::pin(async move {
            let _ = report.send(Update::Unavailable).await;
        })
    }
}

/// A D-Bus failure as a sentence for the user: a service that is not
/// installed is named as such, so the step can say "skipped" rather than
/// "failed".
pub fn unavailable(error: &zbus::Error) -> String {
    if missing(error) {
        "the OOBE service is not installed".to_owned()
    } else {
        error.to_string()
    }
}

/// The reason in a `failed <why>` status, or the status as it came.
fn refusal(status: &str) -> String {
    said::failure(status).unwrap_or(status).to_owned()
}

/// Reads a status string as an [`Update`].
pub fn update_from(status: &str) -> Option<Update> {
    Some(match status {
        said::CHECKING => Update::Checking,
        said::UP_TO_DATE => Update::UpToDate,
        said::FINISHED => Update::Finished,
        said::UNAVAILABLE => Update::Unavailable,
        said::OFFLINE => Update::Offline,
        s if said::failure(s).is_some() => {
            Update::Failed(said::failure(s).unwrap_or_default().to_owned())
        }
        s if said::numbers(s).is_some() => {
            let (done, total) = said::numbers(s)?;
            Update::Progress { done, total }
        }
        s if said::output_line(s).is_some() => Update::Output(said::output_line(s)?.to_owned()),
        _ => return None,
    })
}

impl Accounts for Service {
    fn create_user(&self, user: NewUser) -> futures_lite::future::Boxed<Created> {
        let connection = self.connection.clone();
        Box::pin(async move {
            let proxy = match Oobe1Proxy::new(&connection).await {
                Ok(proxy) => proxy,
                Err(error) => return Created::Unavailable(unavailable(&error)),
            };
            let mut user = user;
            // The password goes into the message and out of the struct
            // before the call is made, so it is in one place at a time.
            let mut password = std::mem::take(&mut user.password);
            let mut root_password = std::mem::take(&mut user.root_password);
            user.discard();
            let groups: Vec<&str> = user.groups.iter().map(String::as_str).collect();
            let answer = proxy
                .create_user(
                    &user.name,
                    &user.real_name,
                    &password,
                    &root_password,
                    &user.shell,
                    &groups,
                )
                .await;
            drop(proxy);
            denial_greeter_oobe_protocol::wipe(&mut password);
            denial_greeter_oobe_protocol::wipe(&mut root_password);
            match answer {
                Ok(s) if s == said::OK => Created::Ok { name: user.name },
                Ok(s) if s == said::TAKEN => Created::Taken,
                Ok(s) if s == said::UNAVAILABLE => {
                    Created::Unavailable("the OOBE service is unavailable".into())
                }
                Ok(s) => Created::Refused(refusal(&s)),
                Err(error) => Created::Unavailable(unavailable(&error)),
            }
        })
    }

    fn set_locale(&self, locale: String) -> futures_lite::future::Boxed<Set> {
        self.set("set_locale", locale)
    }

    fn set_timezone(&self, zone: String) -> futures_lite::future::Boxed<Set> {
        self.set("set_timezone", zone)
    }

    fn update_packages(
        &self,
        report: async_channel::Sender<Update>,
    ) -> futures_lite::future::Boxed<()> {
        let connection = self.connection.clone();
        Box::pin(async move {
            let proxy = match Oobe1Proxy::new(&connection).await {
                Ok(proxy) => proxy,
                Err(error) => {
                    let _ = report.send(Update::Unavailable).await;
                    log::warn!("oobe: update service: {}", unavailable(&error));
                    return;
                }
            };
            // Listen before asking, so no status is missed.
            let mut stream = match proxy.receive_progress().await {
                Ok(stream) => stream,
                Err(error) => {
                    let _ = report.send(Update::Unavailable).await;
                    log::warn!("oobe: update service: {}", unavailable(&error));
                    return;
                }
            };
            match proxy.update_packages().await {
                Ok(status) if status == said::CHECKING || status == said::OK => {}
                Ok(status) => {
                    if let Some(update) = update_from(&status) {
                        let last = matches!(
                            update,
                            Update::UpToDate
                                | Update::Finished
                                | Update::Unavailable
                                | Update::Offline
                                | Update::Failed(_)
                        );
                        let _ = report.send(update).await;
                        if last {
                            return;
                        }
                    }
                }
                Err(error) => {
                    if missing(&error) {
                        let _ = report.send(Update::Unavailable).await;
                    } else {
                        let _ = report.send(Update::Failed(unavailable(&error))).await;
                    }
                    return;
                }
            }
            let mut terminal = false;
            while let Some(signal) = stream.next().await {
                let Ok(args) = signal.args() else { continue };
                let Some(update) = update_from(&args.status) else {
                    continue;
                };
                let last = matches!(
                    update,
                    Update::UpToDate
                        | Update::Finished
                        | Update::Unavailable
                        | Update::Offline
                        | Update::Failed(_)
                );
                let _ = report.send(update).await;
                if last {
                    terminal = true;
                    break;
                }
            }
            if !terminal {
                let _ = report
                    .send(Update::Failed(
                        "the OOBE service stopped before the update finished".into(),
                    ))
                    .await;
            }
        })
    }
}

impl Service {
    fn set(&self, method: &'static str, value: String) -> futures_lite::future::Boxed<Set> {
        let connection = self.connection.clone();
        Box::pin(async move {
            let proxy = match Oobe1Proxy::new(&connection).await {
                Ok(proxy) => proxy,
                Err(error) => return Set::Unavailable(unavailable(&error)),
            };
            let answer = match method {
                "set_locale" => proxy.set_locale(&value).await,
                _ => proxy.set_timezone(&value).await,
            };
            match answer {
                Ok(s) if s == said::OK => Set::Done,
                Ok(s) if s == said::UNAVAILABLE => {
                    Set::Unavailable("the OOBE service is unavailable".into())
                }
                Ok(s) => Set::Refused(refusal(&s)),
                Err(error) => Set::Unavailable(unavailable(&error)),
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn status_words_read_back() {
        assert_eq!(said::numbers(&said::progress(3, 10)), Some((3, 10)));
        assert_eq!(said::numbers(said::CHECKING), None);
        assert_eq!(said::numbers("progress 3"), None);
        assert_eq!(said::numbers("progress a b"), None);
    }

    #[test]
    fn output_lines_become_output_updates() {
        assert_eq!(
            update_from(&said::output("Hit:1 http://deb.debian.org")),
            Some(Update::Output("Hit:1 http://deb.debian.org".into()))
        );
        assert_eq!(update_from("output "), None);
        assert_eq!(update_from(said::CHECKING), Some(Update::Checking));
    }

    #[test]
    fn an_update_from_a_status() {
        assert_eq!(update_from(said::CHECKING), Some(Update::Checking));
        assert_eq!(update_from(said::UP_TO_DATE), Some(Update::UpToDate));
        assert_eq!(update_from(said::FINISHED), Some(Update::Finished));
        assert_eq!(update_from(said::UNAVAILABLE), Some(Update::Unavailable));
        assert_eq!(update_from(said::OFFLINE), Some(Update::Offline));
        assert_eq!(
            update_from("failed disk full"),
            Some(Update::Failed("disk full".into()))
        );
        assert_eq!(
            update_from("progress 1 4"),
            Some(Update::Progress { done: 1, total: 4 })
        );
        assert_eq!(
            update_from("progress 0 0"),
            Some(Update::Progress { done: 0, total: 0 })
        );
        assert_eq!(update_from("nonsense"), None);
    }
}

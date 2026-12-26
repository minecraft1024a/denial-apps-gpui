//! What the wizard needs from the system, as traits, so the steps can be
//! tested against fakes and the window never does I/O.
//!
//! Before the first user there is no Denial session: no control socket, no
//! polkit agent, no Settings. So the wizard talks to what is there — greetd
//! over its socket, the OOBE system service and the Wi-Fi manager over the
//! system bus — behind these traits:
//!
//! - [`Accounts`]: create the first user, set the system language and time
//!   zone, update the packages — all root's work, done by
//!   `org.denialwm.Oobe1` (see `docs/decisions/0003-oobe-vs-welcome.md`).
//! - [`Wireless`]: scan and join a network.
//! - [`Greeter`]: start the session for the new user once everything is set.
//!
//! Each is called from a background task; results come back as messages
//! the view stores. Nothing here takes a `Window`.

use std::path::Path;

pub mod ethernet;
pub mod keyboard;
pub mod offline;
pub mod service;
pub mod wifi;

/// The first user, as the account step collects it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NewUser {
    /// The login name: ASCII letters, digits, `_` and `-`, not starting with
    /// a digit or `-`; validated before it leaves the step.
    pub name: String,
    /// What the login screen and the shell show.
    pub real_name: String,
    /// In memory only; zeroed by [`NewUser::discard`] once sent.
    pub password: String,
    /// The root password; empty leaves root as the system shipped it
    /// (locked). Wiped with `password` once sent.
    pub root_password: String,
    /// The login shell, from the system configuration.
    pub shell: String,
    /// Supplementary groups, from the system configuration.
    pub groups: Vec<String>,
}

impl NewUser {
    /// The rules `useradd` and the shadow-utils NAME_REGEX apply, so a name
    /// the service would refuse is refused here first, with the reason.
    pub fn check_name(name: &str) -> Result<(), NameFault> {
        denial_greeter_oobe_protocol::check_name(name)
    }

    /// Overwrites the password and releases its buffer once it has been
    /// sent, so it is not left in memory.
    pub fn discard(&mut self) {
        denial_greeter_oobe_protocol::wipe(&mut self.password);
        denial_greeter_oobe_protocol::wipe(&mut self.root_password);
    }
}

pub use denial_greeter_oobe_protocol::NameFault;

/// The result of creating the user.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Created {
    /// The user exists now; the session can be started for `name`.
    Ok { name: String },
    /// The name is taken already.
    Taken,
    /// The service refused the request as malformed.
    Refused(String),
    /// The service is not installed, or did not answer.
    Unavailable(String),
}

/// The result of setting the language or the time zone.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Set {
    Done,
    /// The service is not installed, or did not answer.
    Unavailable(String),
    /// The service tried and the system refused.
    Refused(String),
}

/// How far the package update has come.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Update {
    /// The service is looking for what to update.
    Checking,
    /// `done` of `total` packages are finished.
    Progress { done: u32, total: u32 },
    /// One line of the package manager's output for the log box.
    Output(String),
    /// Nothing needed updating.
    UpToDate,
    /// Everything updated.
    Finished,
    /// No supported package manager was found: skipped, not failed.
    Unavailable,
    /// There is no network connection: the package manager was not started.
    Offline,
    /// The update started and failed.
    Failed(String),
}

/// Root's part of the wizard, done by `org.denialwm.Oobe1`.
pub trait Accounts: Send + Sync + 'static {
    /// Creates the user, sets the password and joins the groups.
    fn create_user(&self, user: NewUser) -> futures_lite::future::Boxed<Created>;

    /// Sets the system's language through `org.freedesktop.locale1`.
    fn set_locale(&self, locale: String) -> futures_lite::future::Boxed<Set>;

    /// Sets the time zone through `org.freedesktop.timedate1`.
    fn set_timezone(&self, zone: String) -> futures_lite::future::Boxed<Set>;

    /// Brings the packages up to date, reporting as it goes.
    fn update_packages(
        &self,
        report: async_channel::Sender<Update>,
    ) -> futures_lite::future::Boxed<()>;
}

/// A network in range.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Network {
    pub name: String,
    pub ssid: Vec<u8>,
    /// Joining takes a password.
    pub secured: bool,
    /// Percent.
    pub strength: u8,
    /// The manager's object for it: a NetworkManager access point or an iwd
    /// network. The join goes to it; `None` for a network the step made up.
    pub path: Option<String>,
}

/// What the Wi-Fi step knows at one moment.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WirelessState {
    /// None without Wi-Fi hardware or a manager.
    pub available: bool,
    pub scanning: bool,
    /// The network joined, by name, when there is one.
    pub connected: Option<String>,
    /// A connected wired interface's name, when there is one.
    pub wired: Option<String>,
    /// Strongest first.
    pub networks: Vec<Network>,
}

/// Why joining failed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum JoinFault {
    /// The password was wrong.
    WrongPassword,
    /// The network is not in range any more.
    NotInRange,
    Other(String),
}

/// Scans and joins Wi-Fi, through NetworkManager or iwd.
pub trait Wireless: Send + Sync + 'static {
    /// Reads the state now.
    fn state(&self) -> futures_lite::future::Boxed<WirelessState>;

    /// Asks for a scan and reads the state once it is done.
    fn scan(&self) -> futures_lite::future::Boxed<Result<WirelessState, String>>;

    /// Joins `network` with `password`, and says how it went.
    fn join(
        &self,
        network: Network,
        password: Option<String>,
    ) -> futures_lite::future::Boxed<Result<(), JoinFault>>;
}

/// A [`Wireless`] for a device with no system bus: nothing is available.
pub struct NoWireless;

impl Wireless for NoWireless {
    fn state(&self) -> futures_lite::future::Boxed<WirelessState> {
        Box::pin(async {
            WirelessState {
                wired: ethernet::wired(),
                ..Default::default()
            }
        })
    }

    fn scan(&self) -> futures_lite::future::Boxed<Result<WirelessState, String>> {
        Box::pin(async {
            Ok(WirelessState {
                wired: ethernet::wired(),
                ..Default::default()
            })
        })
    }

    fn join(
        &self,
        _: Network,
        _: Option<String>,
    ) -> futures_lite::future::Boxed<Result<(), JoinFault>> {
        Box::pin(async { Err(JoinFault::Other("Wi-Fi is not available".into())) })
    }
}

/// The session the wizard asks greetd to start.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Session {
    /// The absolute path of the session command, as the administrator
    /// configured it; see `config::Finish::command`.
    pub command: String,
}

impl Session {
    /// `None` where the path is not absolute: the wizard will not hand
    /// greetd a relative name to look up.
    pub fn new(command: &str) -> Option<Self> {
        Path::new(command).is_absolute().then(|| Self {
            command: command.to_owned(),
        })
    }
}

/// What greetd said.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StartFault {
    /// `GREETD_SOCK` is not set, or the socket is not there: the wizard is
    /// not running under greetd.
    NoGreeter,
    /// greetd refused or failed; its description.
    Failed(String),
}

/// greetd, over `GREETD_SOCK` (greetd-ipc(7)).
pub trait Greeter: Send + Sync + 'static {
    /// Logs the new user in without a password — the wizard just set it —
    /// and asks greetd to start `session` for them once this process ends.
    fn start(
        &self,
        username: &str,
        session: Session,
    ) -> futures_lite::future::Boxed<Result<(), StartFault>>;
}

/// A fake for the tests: every method answers from a queue, and the
/// arguments it was given are kept for the test to inspect.
pub mod fake {
    use super::*;
    use std::sync::Arc;
    use std::sync::Mutex;

    /// An [`Accounts`] that answers with what the test queued.
    #[derive(Clone, Default)]
    pub struct FakeAccounts {
        users: Arc<Mutex<Vec<NewUser>>>,
        locales: Arc<Mutex<Vec<String>>>,
        zones: Arc<Mutex<Vec<String>>>,
        created: Arc<Mutex<std::collections::VecDeque<Created>>>,
        sets: Arc<Mutex<std::collections::VecDeque<Set>>>,
        update: Arc<Mutex<Option<Update>>>,
    }

    impl FakeAccounts {
        /// The next `create_user` answers `answer`.
        pub fn will_create(&self, answer: Created) {
            self.created.lock().unwrap().push_back(answer);
        }

        /// The next `set_locale` or `set_timezone` answers `answer`.
        pub fn will_set(&self, answer: Set) {
            self.sets.lock().unwrap().push_back(answer);
        }

        /// `update_packages` reports `answer` then finishes.
        pub fn will_update(&self, answer: Update) {
            *self.update.lock().unwrap() = Some(answer);
        }

        /// The users it was asked to create, in order.
        pub fn users(&self) -> Vec<NewUser> {
            self.users.lock().unwrap().clone()
        }

        pub fn locales(&self) -> Vec<String> {
            self.locales.lock().unwrap().clone()
        }

        pub fn zones(&self) -> Vec<String> {
            self.zones.lock().unwrap().clone()
        }
    }

    impl Accounts for FakeAccounts {
        fn create_user(&self, user: NewUser) -> futures_lite::future::Boxed<Created> {
            self.users.lock().unwrap().push(user);
            let answer = self
                .created
                .lock()
                .unwrap()
                .pop_front()
                .unwrap_or(Created::Unavailable("no answer queued".into()));
            Box::pin(async move { answer })
        }

        fn set_locale(&self, locale: String) -> futures_lite::future::Boxed<Set> {
            self.locales.lock().unwrap().push(locale);
            let answer = self.sets.lock().unwrap().pop_front().unwrap_or(Set::Done);
            Box::pin(async move { answer })
        }

        fn set_timezone(&self, zone: String) -> futures_lite::future::Boxed<Set> {
            self.zones.lock().unwrap().push(zone);
            let answer = self.sets.lock().unwrap().pop_front().unwrap_or(Set::Done);
            Box::pin(async move { answer })
        }

        fn update_packages(
            &self,
            report: async_channel::Sender<Update>,
        ) -> futures_lite::future::Boxed<()> {
            let answer = self.update.lock().unwrap().take();
            Box::pin(async move {
                if let Some(answer) = answer {
                    let _ = report.send(answer).await;
                }
            })
        }
    }

    /// A [`Wireless`] with a fixed answer.
    pub struct FakeWireless {
        state: WirelessState,
        joined: Mutex<Vec<(Network, Option<String>)>>,
    }

    impl FakeWireless {
        pub fn new(state: WirelessState) -> Self {
            Self {
                state,
                joined: Mutex::new(Vec::new()),
            }
        }

        /// The networks it was asked to join, with the passwords given.
        pub fn joined(&self) -> Vec<(Network, Option<String>)> {
            self.joined.lock().unwrap().clone()
        }
    }

    impl Wireless for FakeWireless {
        fn state(&self) -> futures_lite::future::Boxed<WirelessState> {
            let state = self.state.clone();
            Box::pin(async move { state })
        }

        fn scan(&self) -> futures_lite::future::Boxed<Result<WirelessState, String>> {
            let state = self.state.clone();
            Box::pin(async move { Ok(state) })
        }

        fn join(
            &self,
            network: Network,
            password: Option<String>,
        ) -> futures_lite::future::Boxed<Result<(), JoinFault>> {
            self.joined.lock().unwrap().push((network, password));
            Box::pin(async move { Ok(()) })
        }
    }

    /// A [`Greeter`] that records what it was asked to start.
    #[derive(Default)]
    pub struct FakeGreeter {
        started: Mutex<Vec<(String, Session)>>,
    }

    impl FakeGreeter {
        pub fn started(&self) -> Vec<(String, Session)> {
            self.started.lock().unwrap().clone()
        }
    }

    impl Greeter for FakeGreeter {
        fn start(
            &self,
            username: &str,
            session: Session,
        ) -> futures_lite::future::Boxed<Result<(), StartFault>> {
            self.started
                .lock()
                .unwrap()
                .push((username.to_owned(), session));
            Box::pin(async move { Ok(()) })
        }
    }
}

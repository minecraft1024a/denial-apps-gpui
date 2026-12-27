//! The wizard's state: which step is shown, what each step has collected,
//! and whether it is ready to go on. Pure logic, no window: the view draws
//! this and the app's tasks change it through [`Flow::apply`], so every
//! rule about the flow can be tested without a compositor.
//!
//! The steps, in order, as the strip at the top names them:
//!
//! 1. **Welcome** — the greeting and Start.
//! 2. **Language** — the system language and the time zone.
//! 3. **Wi-Fi** — join a network, or go on without one.
//! 4. **Updates** — bring the packages up to date, or skip.
//! 5. **Account** — the first user; the wizard cannot finish without one.
//!
//! A step the system configuration turns off is not in [`Flow::steps`] at
//! all, so `next` never lands on it.

use std::borrow::Cow;

use crate::app::update_log::{Push, UpdateLog};
use crate::platform::{Created, JoinFault, NewUser, Set, Update};

/// A step, by name.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Step {
    Welcome,
    Language,
    Wifi,
    Updates,
    Account,
}

impl Step {
    /// Every step, in order.
    pub const ALL: [Step; 5] = [
        Step::Welcome,
        Step::Language,
        Step::Wifi,
        Step::Updates,
        Step::Account,
    ];

    /// As the strip names it, in English; the view passes it through `say`.
    pub fn name(self) -> &'static str {
        match self {
            Step::Welcome => "Welcome",
            Step::Language => "Language",
            Step::Wifi => "Wi-Fi",
            Step::Updates => "Updates",
            Step::Account => "Account",
        }
    }
}

/// The languages the wizard offers, with the `LANG` it sets for each.
/// Denial's shell and native apps read `localization.locale` later; the
/// system's language is what the first user's session starts in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Language {
    /// What the list shows, in the language itself.
    pub label: &'static str,
    /// The `LANG` value, as `org.freedesktop.locale1` takes it.
    pub locale: &'static str,
}

pub const LANGUAGES: &[Language] = &[
    Language {
        label: "English",
        locale: "en_US.UTF-8",
    },
    Language {
        label: "简体中文",
        locale: "zh_CN.UTF-8",
    },
];

/// The time zones the wizard offers: a short list, by region, so the step
/// is a few rows and not a search through six hundred. An administrator
/// whose region is missing adds it to the system configuration in a later
/// schema version; for now the list covers where Denial's images ship.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Zone {
    /// What the list shows.
    pub label: &'static str,
    /// The zone, as `org.freedesktop.timedate1` takes it.
    pub zone: &'static str,
}

pub const ZONES: &[Zone] = &[
    Zone {
        label: "UTC",
        zone: "Etc/UTC",
    },
    Zone {
        label: "London",
        zone: "Europe/London",
    },
    Zone {
        label: "Berlin, Paris, Rome",
        zone: "Europe/Berlin",
    },
    Zone {
        label: "Moscow",
        zone: "Europe/Moscow",
    },
    Zone {
        label: "Dubai",
        zone: "Asia/Dubai",
    },
    Zone {
        label: "Kolkata",
        zone: "Asia/Kolkata",
    },
    Zone {
        label: "Singapore",
        zone: "Asia/Singapore",
    },
    Zone {
        label: "Shanghai, Beijing",
        zone: "Asia/Shanghai",
    },
    Zone {
        label: "Tokyo, Seoul",
        zone: "Asia/Tokyo",
    },
    Zone {
        label: "Sydney",
        zone: "Australia/Sydney",
    },
    Zone {
        label: "New York, Toronto",
        zone: "America/New_York",
    },
    Zone {
        label: "Chicago, Mexico City",
        zone: "America/Chicago",
    },
    Zone {
        label: "Denver, Phoenix",
        zone: "America/Denver",
    },
    Zone {
        label: "Los Angeles, Vancouver",
        zone: "America/Los_Angeles",
    },
    Zone {
        label: "São Paulo, Buenos Aires",
        zone: "America/Sao_Paulo",
    },
];

/// What the language step has chosen.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LanguageChoice {
    pub language: Language,
    pub zone: Zone,
}

impl Default for LanguageChoice {
    fn default() -> Self {
        Self {
            language: LANGUAGES[0],
            zone: ZONES[0],
        }
    }
}

/// How the Wi-Fi step stands.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WifiChoice {
    /// The state read from the manager, as of the last read or scan.
    pub state: crate::platform::WirelessState,
    /// The network being joined, by name.
    pub joining: Option<String>,
    /// Why the last join failed, in words.
    pub fault: Option<String>,
    /// The last scan's fault, if it failed.
    pub scan_fault: Option<String>,
}

/// How the updates step stands.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Updates {
    /// Not started: the step offers to look for updates.
    #[default]
    Idle,
    Checking,
    Progress {
        done: u32,
        total: u32,
    },
    UpToDate,
    Finished,
    Unavailable,
    Offline,
    Failed(String),
}

impl Updates {
    /// Takes a report from the service.
    pub fn take(&mut self, update: Update) -> bool {
        let next = match update {
            Update::Checking => Updates::Checking,
            Update::Progress { done, total } => Updates::Progress { done, total },
            // Output lines go to the log, not to the step's status.
            Update::Output(_) => return false,
            Update::UpToDate => Updates::UpToDate,
            Update::Finished => Updates::Finished,
            Update::Unavailable => Updates::Unavailable,
            Update::Offline => Updates::Offline,
            Update::Failed(why) => Updates::Failed(why),
        };
        if *self == next {
            false
        } else {
            *self = next;
            true
        }
    }

    /// Whether the step is over, one way or another, and the user can go on.
    /// `Idle` can go on too: skipping the update is a choice.
    pub fn done(&self) -> bool {
        matches!(
            self,
            Updates::Idle
                | Updates::UpToDate
                | Updates::Finished
                | Updates::Unavailable
                | Updates::Offline
                | Updates::Failed(_)
        )
    }

    /// Whether work is still going on.
    pub fn busy(&self) -> bool {
        matches!(self, Updates::Checking | Updates::Progress { .. })
    }
}

/// How the account step stands.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Account {
    pub username: String,
    pub real_name: String,
    /// In memory, for the view's field; moved into the request when sent.
    pub password: String,
    pub again: String,
    /// The root password, optional; empty leaves root locked.
    pub root_password: String,
    pub root_again: String,
    /// The user is created and the wizard can start the session.
    pub created: bool,
    /// Why creating the user failed, or why it cannot be tried yet.
    pub fault: Option<String>,
    /// A request is with the service.
    pub busy: bool,
}

impl Account {
    /// Why the username cannot be accepted, in words; `None` when it is
    /// valid or the user already exists.
    pub fn name_fault(&self) -> Option<Cow<'_, str>> {
        if self.created {
            return None;
        }
        if let Err(fault) = NewUser::check_name(&self.username) {
            return Some(Cow::Borrowed(fault.message()));
        }
        None
    }

    /// Why the user password fields cannot be accepted, in words; `None`
    /// when they are valid or the user already exists. The view shows this
    /// beside the user password fields.
    pub fn password_fault(&self) -> Option<Cow<'_, str>> {
        if self.created {
            return None;
        }
        if self.password.is_empty() {
            return Some(Cow::Borrowed("Enter a password"));
        }
        if self.password.len() < 8 {
            return Some(Cow::Borrowed(
                "The password is too short (8 characters at least)",
            ));
        }
        if self.password != self.again {
            return Some(Cow::Borrowed("The passwords do not match"));
        }
        None
    }

    /// Why the optional root password fields cannot be accepted, in words;
    /// `None` when they are valid, empty, or the user already exists. The
    /// view shows this beside the root password fields.
    pub fn root_password_fault(&self) -> Option<Cow<'_, str>> {
        if self.created {
            return None;
        }
        if self.root_password != self.root_again {
            return Some(Cow::Borrowed("The root passwords do not match"));
        }
        if !self.root_password.is_empty() && self.root_password.len() < 8 {
            return Some(Cow::Borrowed(
                "The root password is too short (8 characters at least)",
            ));
        }
        None
    }

    /// The username's fault to show while the form is being filled in:
    /// nothing before the first letter, then the first rule it breaks.
    pub fn username_hint(&self) -> Option<Cow<'_, str>> {
        if self.created || self.username.is_empty() {
            return None;
        }
        self.name_fault()
    }

    /// The user password's fault to show in its own field group: nothing
    /// while the whole form is still blank, a nudge once the username is in,
    /// then the first rule the group breaks. The root group is separate.
    pub fn password_hint(&self) -> Option<Cow<'_, str>> {
        if self.created {
            return None;
        }
        if self.password.is_empty() && self.again.is_empty() {
            if self.username.is_empty() {
                return None;
            }
            return Some(Cow::Borrowed("Enter a password"));
        }
        self.password_fault()
    }

    /// The optional root password's fault to show in its own field group:
    /// nothing while both root fields are empty, then the first rule they
    /// break. The user password group is separate.
    pub fn root_password_hint(&self) -> Option<Cow<'_, str>> {
        if self.created {
            return None;
        }
        if self.root_password.is_empty() && self.root_again.is_empty() {
            return None;
        }
        self.root_password_fault()
    }

    /// Why the step cannot go on, in words; `None` when it can. A fault
    /// from a refused request is kept in words, since it came in words.
    pub fn fault(&self) -> Option<Cow<'_, str>> {
        if self.created {
            return None;
        }
        if self.busy {
            return Some(Cow::Borrowed("Creating the user…"));
        }
        if let Some(fault) = &self.fault {
            return Some(Cow::Borrowed(fault.as_str()));
        }
        if let Some(fault) = self.name_fault() {
            return Some(fault);
        }
        if let Some(fault) = self.password_fault() {
            return Some(fault);
        }
        if let Some(fault) = self.root_password_fault() {
            return Some(fault);
        }
        None
    }

    /// The request to send, or the reason it cannot be sent.
    pub fn request(&self, shell: &str, groups: &[String]) -> Result<NewUser, Cow<'_, str>> {
        if let Some(fault) = self.fault() {
            return Err(fault);
        }
        Ok(NewUser {
            name: self.username.clone(),
            // The full name is optional; an empty one is sent as empty so the
            // account shows its username rather than a made-up name.
            real_name: self.real_name.clone(),
            password: self.password.clone(),
            root_password: self.root_password.clone(),
            shell: shell.to_owned(),
            groups: groups.to_vec(),
        })
    }
}

/// What changed, for the view to decide whether to redraw and what to
/// animate.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Change {
    /// Nothing the user sees is different.
    Nothing,
    /// A step's own content changed.
    Content,
    /// The step changed: the view slides.
    Step,
    /// The window should close: the session is starting.
    Finished,
}

/// Where the wizard is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Flow {
    /// The steps shown, in order, as the configuration allows.
    steps: Vec<Step>,
    /// Where in `steps` the wizard is.
    pub at: usize,
    pub language: LanguageChoice,
    pub wifi: WifiChoice,
    pub updates: Updates,
    /// The package manager's output and whether its box is open.
    pub update_log: UpdateLog,
    pub account: Account,
    /// What the language step's last `set` said, in words, when it failed.
    pub language_fault: Option<String>,
    /// The session has been asked for and greetd agreed; the window closes.
    pub starting: bool,
    /// Why the session could not be started.
    pub start_fault: Option<String>,
}

/// Something that happened, as the app's tasks report it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event {
    /// The Wi-Fi state was read.
    Wireless(crate::platform::WirelessState),
    /// A scan finished.
    Scanned(Result<crate::platform::WirelessState, String>),
    /// A join finished.
    Joined(Result<(), JoinFault>),
    /// The language or time zone was set.
    Set { which: Which, result: Set },
    /// The update service reported.
    Update(Update),
    /// The account service answered.
    Created(Created),
    /// greetd answered the start request.
    Started(Result<(), crate::platform::StartFault>),
}

/// Which of the language step's two settings a [`Event::Set`] is about.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Which {
    Locale,
    Zone,
}

impl Flow {
    /// A wizard over the steps the configuration allows. The welcome step,
    /// turned off, still starts the wizard — at the first step that is on.
    pub fn new(show: impl Fn(Step) -> bool) -> Self {
        let steps: Vec<Step> = Step::ALL
            .iter()
            .copied()
            .filter(|step| show(*step))
            .collect();
        Self {
            steps,
            at: 0,
            language: LanguageChoice::default(),
            wifi: WifiChoice::default(),
            updates: Updates::default(),
            update_log: UpdateLog::default(),
            account: Account::default(),
            language_fault: None,
            starting: false,
            start_fault: None,
        }
    }

    /// The steps shown, in order.
    pub fn steps(&self) -> &[Step] {
        &self.steps
    }

    /// The step shown.
    pub fn step(&self) -> Step {
        self.steps[self.at.min(self.steps.len() - 1)]
    }

    /// The index of `step` among those shown, for the strip.
    pub fn index_of(&self, step: Step) -> Option<usize> {
        self.steps.iter().position(|shown| *shown == step)
    }

    pub fn is_last(&self) -> bool {
        self.at + 1 >= self.steps.len()
    }

    /// Whether the wizard knows of a network connection: a joined Wi-Fi
    /// network or a connected wired interface.
    pub fn online(&self) -> bool {
        self.wifi.state.connected.is_some() || self.wifi.state.wired.is_some()
    }

    /// Whether nothing in progress holds the wizard: a scan, a join or a
    /// package check can be waited on, but Next waits for it too.
    pub fn ready(&self) -> bool {
        self.wifi.joining.is_none() && !self.updates.busy()
    }

    /// Whether Next moves on: on the account step the user must exist and
    /// the session not be starting yet.
    pub fn can_go_on(&self) -> bool {
        match self.step() {
            Step::Account => self.account.created && !self.starting,
            _ => self.ready(),
        }
    }

    /// Whether the Next button takes a press. On the account step before
    /// the user exists that means the form is complete enough to send, not
    /// that the wizard may leave the step.
    pub fn next_live(&self) -> bool {
        match self.step() {
            Step::Account if !self.account.created => self.account.fault().is_none(),
            _ => self.can_go_on(),
        }
    }

    /// Goes on to the next step, or asks for the session on the last.
    #[allow(clippy::should_implement_trait)]
    pub fn next(&mut self) -> Change {
        if !self.can_go_on() {
            return Change::Nothing;
        }
        if self.is_last() {
            if self.starting {
                return Change::Nothing;
            }
            self.starting = true;
            self.start_fault = None;
            return Change::Content;
        }
        self.at += 1;
        Change::Step
    }

    /// Goes back a step; at the first, nothing.
    pub fn back(&mut self) -> Change {
        if self.at == 0 {
            return Change::Nothing;
        }
        self.at -= 1;
        self.wifi.fault = None;
        Change::Step
    }

    /// Jumps to a step shown; a step not shown does nothing.
    pub fn to(&mut self, step: Step) -> Change {
        match self.index_of(step) {
            Some(at) if at != self.at => {
                self.at = at;
                Change::Step
            }
            _ => Change::Nothing,
        }
    }

    /// Chooses a language.
    pub fn choose_language(&mut self, language: Language) -> Change {
        if self.language.language != language {
            self.language.language = language;
            Change::Content
        } else {
            Change::Nothing
        }
    }

    /// Chooses a time zone.
    pub fn choose_zone(&mut self, zone: Zone) -> Change {
        if self.language.zone != zone {
            self.language.zone = zone;
            Change::Content
        } else {
            Change::Nothing
        }
    }

    /// Notes that a setting the language step asked for failed.
    pub fn language_failed(&mut self, which: Which, result: Set) -> Change {
        match result {
            Set::Done => {
                let prefix = match which {
                    Which::Locale => "The language could not be set:",
                    Which::Zone => "The time zone could not be set:",
                };
                if self
                    .language_fault
                    .as_deref()
                    .is_some_and(|fault| fault.starts_with(prefix))
                {
                    self.language_fault = None;
                    Change::Content
                } else {
                    Change::Nothing
                }
            }
            Set::Unavailable(why) | Set::Refused(why) => {
                let fault = match which {
                    Which::Locale => format!("The language could not be set: {why}"),
                    Which::Zone => format!("The time zone could not be set: {why}"),
                };
                self.language_fault = Some(fault);
                Change::Content
            }
        }
    }

    /// Takes a report from a task. Every rule about how the wizard moves
    /// is here, so it can be tested; the view only draws what results.
    pub fn apply(&mut self, event: Event) -> Change {
        match event {
            Event::Wireless(state) => {
                if self.wifi.state == state {
                    return Change::Nothing;
                }
                self.wifi.state = state;
                Change::Content
            }
            Event::Scanned(Ok(state)) => {
                self.wifi.scan_fault = None;
                if self.wifi.state == state {
                    return Change::Content;
                }
                self.wifi.state = state;
                Change::Content
            }
            Event::Scanned(Err(why)) => {
                if self.wifi.scan_fault.as_deref() == Some(why.as_str()) {
                    return Change::Nothing;
                }
                self.wifi.scan_fault = Some(why);
                Change::Content
            }
            Event::Joined(result) => {
                let name = self.wifi.joining.take();
                match result {
                    Ok(()) => {
                        self.wifi.fault = None;
                        if let Some(name) = name {
                            self.wifi.state.connected = Some(name);
                        }
                    }
                    Err(JoinFault::WrongPassword) => {
                        self.wifi.fault = Some("The password was wrong".into());
                    }
                    Err(JoinFault::NotInRange) => {
                        self.wifi.fault = Some("The network is no longer in range".into());
                    }
                    Err(JoinFault::Other(why)) => self.wifi.fault = Some(why),
                }
                Change::Content
            }
            Event::Set { which, result } => self.language_failed(which, result),
            Event::Update(Update::Output(line)) => match self.update_log.push(&line) {
                Push::Ignored => Change::Nothing,
                Push::Added | Push::Trimmed => Change::Content,
            },
            Event::Update(update) => {
                if self.updates.take(update) {
                    Change::Content
                } else {
                    Change::Nothing
                }
            }
            Event::Created(Created::Ok { name }) => {
                if self.account.created || self.account.username != name {
                    return Change::Nothing;
                }
                self.account.busy = false;
                self.account.created = true;
                self.account.fault = None;
                // The password has done its work: the view's fields clear.
                self.account.password.clear();
                self.account.again.clear();
                self.account.root_password.clear();
                self.account.root_again.clear();
                Change::Content
            }
            Event::Created(Created::Taken) => {
                self.account.busy = false;
                self.account.fault = Some("That username is taken".into());
                Change::Content
            }
            Event::Created(Created::Refused(why)) | Event::Created(Created::Unavailable(why)) => {
                self.account.busy = false;
                self.account.fault = Some(why);
                Change::Content
            }
            Event::Started(Ok(())) => {
                self.starting = false;
                Change::Finished
            }
            Event::Started(Err(fault)) => {
                self.starting = false;
                self.start_fault = Some(match fault {
                    crate::platform::StartFault::NoGreeter => {
                        "The wizard is not running under greetd, so it cannot start a session"
                            .into()
                    }
                    crate::platform::StartFault::Failed(why) => why,
                });
                Change::Content
            }
        }
    }

    /// Marks the account step as sending; the view's Next waits.
    pub fn creating(&mut self) -> bool {
        if self.account.busy || self.account.created {
            return false;
        }
        self.account.busy = true;
        self.account.fault = None;
        true
    }

    /// Marks the Wi-Fi step as joining `name`.
    pub fn joining(&mut self, name: &str) -> bool {
        if self.wifi.joining.is_some() {
            return false;
        }
        self.wifi.joining = Some(name.to_owned());
        self.wifi.fault = None;
        true
    }

    /// The username as the account step's field changes it; a fault from a
    /// refused request goes away once the name is changed.
    pub fn username(&mut self, name: String) -> Change {
        if self.account.created || self.account.username == name {
            return Change::Nothing;
        }
        self.account.username = name;
        self.account.fault = None;
        Change::Content
    }

    pub fn real_name(&mut self, name: String) -> Change {
        if self.account.real_name == name {
            Change::Nothing
        } else {
            self.account.real_name = name;
            Change::Content
        }
    }

    pub fn password(&mut self, password: String) -> Change {
        if self.account.created || self.account.password == password {
            return Change::Nothing;
        }
        self.account.password = password;
        Change::Content
    }

    pub fn again(&mut self, again: String) -> Change {
        if self.account.created || self.account.again == again {
            return Change::Nothing;
        }
        self.account.again = again;
        Change::Content
    }

    pub fn root_password(&mut self, password: String) -> Change {
        if self.account.created || self.account.root_password == password {
            return Change::Nothing;
        }
        self.account.root_password = password;
        Change::Content
    }

    pub fn root_again(&mut self, again: String) -> Change {
        if self.account.created || self.account.root_again == again {
            return Change::Nothing;
        }
        self.account.root_again = again;
        Change::Content
    }

    /// The label Next carries on the step shown.
    pub fn onward(&self) -> &'static str {
        match self.step() {
            Step::Welcome => "Start",
            Step::Account => {
                if self.account.created {
                    "Get started"
                } else {
                    "Create account"
                }
            }
            Step::Updates if !self.is_last() => match self.updates {
                Updates::Idle | Updates::Offline | Updates::Failed(_) => "Skip for now",
                _ => "Next",
            },
            _ if self.is_last() => "Get started",
            _ => "Next",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn all() -> Flow {
        Flow::new(|_| true)
    }

    #[test]
    fn the_steps_are_the_configuration_s_allowance() {
        let flow = all();
        assert_eq!(flow.steps(), Step::ALL);
        assert_eq!(flow.step(), Step::Welcome);
        let some = Flow::new(|step| step != Step::Updates && step != Step::Welcome);
        assert_eq!(some.steps(), &[Step::Language, Step::Wifi, Step::Account]);
        assert_eq!(some.step(), Step::Language);
        assert_eq!(some.index_of(Step::Updates), None);
    }

    #[test]
    fn next_walks_the_steps_and_finishes_on_the_last() {
        let mut flow = all();
        assert_eq!(flow.next(), Change::Step);
        assert_eq!(flow.step(), Step::Language);
        assert_eq!(flow.next(), Change::Step);
        assert_eq!(flow.step(), Step::Wifi);
        assert_eq!(flow.next(), Change::Step);
        assert_eq!(flow.step(), Step::Updates);
        flow.updates = Updates::Finished;
        assert_eq!(flow.next(), Change::Step);
        assert_eq!(flow.step(), Step::Account);
        // Not created yet: Next does nothing, and says so.
        assert_eq!(flow.next(), Change::Nothing);
        assert!(!flow.can_go_on());
        flow.account.username = "alice".into();
        flow.account.password = "long enough".into();
        flow.account.again = "long enough".into();
        assert!(flow.account.fault().is_none(), "{:?}", flow.account.fault());
        assert!(
            !flow.can_go_on(),
            "a user that does not exist yet cannot log in"
        );
        flow.apply(Event::Created(Created::Ok {
            name: "alice".into(),
        }));
        assert!(flow.account.created);
        assert_eq!(flow.onward(), "Get started");
        assert_eq!(flow.next(), Change::Content);
        assert!(flow.starting);
        assert_eq!(flow.next(), Change::Nothing, "asked once at a time");
        assert_eq!(flow.apply(Event::Started(Ok(()))), Change::Finished);
        assert!(!flow.starting);
    }

    #[test]
    fn back_and_to_move_without_leaving_the_steps() {
        let mut flow = all();
        flow.next();
        flow.next();
        assert_eq!(flow.step(), Step::Wifi);
        assert_eq!(flow.back(), Change::Step);
        assert_eq!(flow.step(), Step::Language);
        flow.wifi.fault = Some("x".into());
        assert_eq!(flow.to(Step::Wifi), Change::Step);
        assert_eq!(flow.to(Step::Welcome), Change::Step);
        assert_eq!(flow.to(Step::Welcome), Change::Nothing);
        assert_eq!(flow.back(), Change::Nothing);
    }

    #[test]
    fn wifi_reports_clear_the_joining_state() {
        let mut flow = all();
        assert!(flow.joining("Cafe"));
        assert!(!flow.joining("Other"), "one join at a time");
        assert!(!flow.ready(), "a join in progress holds the step");
        assert_eq!(
            flow.apply(Event::Joined(Err(JoinFault::WrongPassword))),
            Change::Content
        );
        assert!(flow.wifi.joining.is_none());
        assert_eq!(flow.wifi.fault.as_deref(), Some("The password was wrong"));
        assert!(flow.ready());
        flow.joining("Cafe");
        assert_eq!(flow.apply(Event::Joined(Ok(()))), Change::Content);
        assert_eq!(flow.wifi.state.connected.as_deref(), Some("Cafe"));
        assert!(flow.wifi.fault.is_none());
        assert_eq!(
            flow.apply(Event::Joined(Err(JoinFault::NotInRange))),
            Change::Content
        );
        assert_eq!(
            flow.wifi.fault.as_deref(),
            Some("The network is no longer in range")
        );
    }

    #[test]
    fn a_scan_that_fails_is_kept_apart_from_the_state() {
        let mut flow = all();
        assert_eq!(
            flow.apply(Event::Scanned(Err("no radio".into()))),
            Change::Content
        );
        assert_eq!(flow.wifi.scan_fault.as_deref(), Some("no radio"));
        assert!(!flow.wifi.state.available);
        // The same fault twice is not a change.
        assert_eq!(
            flow.apply(Event::Scanned(Err("no radio".into()))),
            Change::Nothing
        );
    }

    #[test]
    fn online_means_a_joined_wifi_network_or_a_wired_link() {
        let mut flow = all();
        assert!(!flow.online());
        flow.wifi.state.wired = Some("enp5s0".into());
        assert!(flow.online());
        flow.wifi.state.wired = None;
        flow.wifi.state.connected = Some("Cafe".into());
        assert!(flow.online());
    }

    #[test]
    fn updates_finish_one_way_or_another_and_skip_is_allowed() {
        let mut flow = all();
        assert_eq!(flow.updates, Updates::Idle);
        assert!(flow.updates.done(), "the user may skip the update");
        flow.to(Step::Updates);
        assert_eq!(flow.onward(), "Skip for now");
        assert_eq!(flow.apply(Event::Update(Update::Checking)), Change::Content);
        assert_eq!(flow.onward(), "Next");
        assert!(flow.updates.busy());
        assert!(!flow.ready(), "a check in progress holds the step");
        assert_eq!(
            flow.apply(Event::Update(Update::Progress { done: 1, total: 4 })),
            Change::Content
        );
        assert_eq!(
            flow.apply(Event::Update(Update::Progress { done: 1, total: 4 })),
            Change::Nothing
        );
        assert_eq!(flow.apply(Event::Update(Update::Finished)), Change::Content);
        assert!(flow.updates.done());
        assert!(flow.ready());
        flow.apply(Event::Update(Update::Unavailable));
        assert!(matches!(flow.updates, Updates::Unavailable));
        assert!(flow.updates.done());
        assert_eq!(flow.apply(Event::Update(Update::Offline)), Change::Content);
        assert!(matches!(flow.updates, Updates::Offline));
        assert!(flow.updates.done());
        assert_eq!(flow.onward(), "Skip for now");
        flow.apply(Event::Update(Update::Failed("disk".into())));
        assert_eq!(flow.updates, Updates::Failed("disk".into()));
        assert!(flow.updates.done());
    }

    #[test]
    fn update_output_goes_to_the_log_without_changing_the_status() {
        let mut flow = all();
        flow.apply(Event::Update(Update::Progress { done: 1, total: 4 }));
        assert_eq!(
            flow.apply(Event::Update(Update::Output(
                "( 1/4) upgrading bash".into()
            ))),
            Change::Content
        );
        assert_eq!(flow.update_log.len(), 1);
        assert_eq!(flow.update_log.line(0), Some("( 1/4) upgrading bash"));
        assert_eq!(flow.updates, Updates::Progress { done: 1, total: 4 });
        assert_eq!(
            flow.apply(Event::Update(Update::Output("".into()))),
            Change::Nothing
        );
    }

    #[test]
    fn the_account_fault_names_what_is_missing() {
        let mut account = Account::default();
        assert_eq!(account.fault().as_deref(), Some("Enter a username"));
        account.username = "Alice".into();
        assert_eq!(
            account.fault().as_deref(),
            Some("The username must start with a letter")
        );
        account.username = "alice".into();
        assert_eq!(account.fault().as_deref(), Some("Enter a password"));
        account.password = "short".into();
        assert_eq!(
            account.fault().as_deref(),
            Some("The password is too short (8 characters at least)")
        );
        account.password = "long enough".into();
        assert_eq!(
            account.fault().as_deref(),
            Some("The passwords do not match")
        );
        account.again = "long enough".into();
        assert_eq!(account.fault(), None);
        account.root_password = "root secret".into();
        assert_eq!(
            account.fault().as_deref(),
            Some("The root passwords do not match")
        );
        account.root_again = "root secret".into();
        assert_eq!(account.fault(), None);
        account.root_password = "short".into();
        account.root_again = "short".into();
        assert_eq!(
            account.fault().as_deref(),
            Some("The root password is too short (8 characters at least)")
        );
        account.root_password.clear();
        account.root_again.clear();
        assert_eq!(account.fault(), None);
        let request = account.request("/bin/bash", &["wheel".into()]).unwrap();
        assert_eq!(request.root_password, "", "empty leaves root locked");
        assert_eq!(
            request.real_name, "",
            "an empty real name stays empty rather than copying the username"
        );
        account.real_name = "Alice Smith".into();
        account.root_password = "root secret".into();
        account.root_again = "root secret".into();
        let request = account.request("/bin/bash", &[]).unwrap();
        assert_eq!(request.real_name, "Alice Smith");
        assert_eq!(request.root_password, "root secret");
    }

    #[test]
    fn password_faults_are_reported_by_their_own_group() {
        let mut account = Account {
            username: "alice".into(),
            ..Default::default()
        };
        assert_eq!(
            account.name_fault().as_deref(),
            None,
            "the username is valid"
        );
        assert_eq!(
            account.password_fault().as_deref(),
            Some("Enter a password")
        );
        assert_eq!(account.root_password_fault(), None, "root stays optional");

        account.password = "short".into();
        assert_eq!(
            account.password_fault().as_deref(),
            Some("The password is too short (8 characters at least)")
        );
        account.password = "long enough".into();
        account.again = "long enough".into();
        assert_eq!(account.password_fault(), None);

        account.root_password = "root secret".into();
        assert_eq!(
            account.root_password_fault().as_deref(),
            Some("The root passwords do not match")
        );
        assert_eq!(
            account.password_fault(),
            None,
            "a root fault does not show in the user password box"
        );
        account.root_again = "root secret".into();
        assert_eq!(account.root_password_fault(), None);
    }

    #[test]
    fn hints_stay_quiet_until_their_group_is_used() {
        let mut account = Account::default();
        assert_eq!(account.username_hint(), None);
        assert_eq!(account.password_hint(), None);
        assert_eq!(account.root_password_hint(), None);

        account.username = "alice".into();
        assert_eq!(account.username_hint(), None);
        assert_eq!(
            account.password_hint().as_deref(),
            Some("Enter a password"),
            "once the username is in, the empty password group says what it needs"
        );
        assert_eq!(account.root_password_hint(), None);

        account.password = "short".into();
        assert_eq!(
            account.password_hint().as_deref(),
            Some("The password is too short (8 characters at least)")
        );
        account.root_again = "root secret".into();
        assert_eq!(
            account.root_password_hint().as_deref(),
            Some("The root passwords do not match"),
            "the root group explains itself in its own box"
        );
        assert_eq!(
            account.password_hint().as_deref(),
            Some("The password is too short (8 characters at least)"),
            "a root fault does not replace the user password's"
        );

        account.username.clear();
        assert_eq!(account.username_hint(), None);
    }

    #[test]
    fn a_taken_name_is_reported_and_keeps_the_step() {
        let mut flow = all();
        flow.account.username = "alice".into();
        flow.account.password = "long enough".into();
        flow.account.again = "long enough".into();
        assert!(flow.creating());
        assert!(!flow.creating(), "one request at a time");
        assert_eq!(flow.apply(Event::Created(Created::Taken)), Change::Content);
        assert!(!flow.account.busy);
        assert_eq!(
            flow.account.fault.as_deref(),
            Some("That username is taken")
        );
        assert!(!flow.account.created);
        // Changing the name clears the fault so it can be tried again.
        assert_eq!(flow.username("alicia".into()), Change::Content);
        assert!(flow.account.fault.is_none());
        assert!(flow.creating());
        assert_eq!(
            flow.apply(Event::Created(Created::Unavailable("no service".into()))),
            Change::Content
        );
        assert_eq!(flow.account.fault.as_deref(), Some("no service"));
    }

    #[test]
    fn a_user_created_for_another_name_is_ignored() {
        let mut flow = all();
        flow.account.username = "alice".into();
        flow.creating();
        assert_eq!(
            flow.apply(Event::Created(Created::Ok { name: "bob".into() })),
            Change::Nothing
        );
        assert!(!flow.account.created);
        assert!(flow.account.busy, "the request for alice is still out");
    }

    #[test]
    fn the_language_step_remembers_a_fault_and_clears_it_on_success() {
        let mut flow = all();
        assert_eq!(
            flow.apply(Event::Set {
                which: Which::Zone,
                result: Set::Refused("not allowed".into())
            }),
            Change::Content
        );
        assert_eq!(
            flow.language_fault.as_deref(),
            Some("The time zone could not be set: not allowed")
        );
        assert!(
            flow.ready(),
            "a time zone that did not set does not hold the wizard"
        );
        assert_eq!(
            flow.apply(Event::Set {
                which: Which::Zone,
                result: Set::Done
            }),
            Change::Content
        );
        assert!(flow.language_fault.is_none());
        assert_eq!(
            flow.apply(Event::Set {
                which: Which::Locale,
                result: Set::Done
            }),
            Change::Nothing
        );
        assert_eq!(flow.choose_language(LANGUAGES[1]), Change::Content);
        assert_eq!(flow.choose_language(LANGUAGES[1]), Change::Nothing);
        assert_eq!(flow.choose_zone(ZONES[7]), Change::Content);
    }

    #[test]
    fn a_greetd_failure_is_shown_and_the_step_can_be_tried_again() {
        let mut flow = all();
        flow.to(Step::Account);
        flow.account.created = true;
        flow.next();
        assert!(flow.starting);
        assert_eq!(
            flow.apply(Event::Started(Err(crate::platform::StartFault::NoGreeter))),
            Change::Content
        );
        assert!(!flow.starting);
        assert!(flow.start_fault.as_deref().unwrap().contains("greetd"));
        // Ready again.
        assert!(flow.can_go_on());
        assert_eq!(flow.next(), Change::Content);
    }

    #[test]
    fn onward_names_the_last_step() {
        let mut flow = Flow::new(|step| step != Step::Account);
        flow.to(*flow.steps().last().unwrap());
        assert_eq!(flow.onward(), "Get started");
        let flow = Flow::new(|_| true);
        assert_eq!(flow.onward(), "Start");
    }
}

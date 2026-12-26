//! A demo's worth of services for `--offline`: everything answers locally
//! and nothing on the system is touched — no D-Bus, no `useradd`, no
//! `chpasswd`, no Wi-Fi manager, no greetd. It is for trying the wizard on
//! a normal desktop before a test image is ready; the real run never uses
//! it.

use std::sync::Mutex;

use crate::platform::{
    Accounts, Created, Greeter, JoinFault, Network, NewUser, Session, Set, StartFault, Update,
    Wireless, WirelessState,
};

/// The demo's accounts: locale and time zone always succeed, the package
/// update walks a short progress bar and finishes, and any valid user name
/// except `root` and `greeter` is created.
pub struct OfflineAccounts;

impl Accounts for OfflineAccounts {
    fn create_user(&self, mut user: NewUser) -> futures_lite::future::Boxed<Created> {
        let answer = match NewUser::check_name(&user.name) {
            Err(fault) => Created::Refused(fault.message().to_owned()),
            Ok(()) if matches!(user.name.as_str(), "root" | "greeter") => Created::Taken,
            Ok(()) => Created::Ok {
                name: user.name.clone(),
            },
        };
        user.discard();
        Box::pin(async move { answer })
    }

    fn set_locale(&self, _: String) -> futures_lite::future::Boxed<Set> {
        Box::pin(async { Set::Done })
    }

    fn set_timezone(&self, _: String) -> futures_lite::future::Boxed<Set> {
        Box::pin(async { Set::Done })
    }

    fn update_packages(
        &self,
        report: async_channel::Sender<Update>,
    ) -> futures_lite::future::Boxed<()> {
        Box::pin(async move {
            let total = 3;
            let _ = report
                .send(Update::Output(
                    "$ pacman -Syu --noconfirm --color never".into(),
                ))
                .await;
            let _ = report
                .send(Update::Output(":: Starting full system upgrade...".into()))
                .await;
            for (done, package) in [(1, "bash"), (2, "coreutils"), (3, "linux")] {
                async_io::Timer::after(std::time::Duration::from_millis(350)).await;
                let _ = report
                    .send(Update::Output(format!(
                        "({done:2}/{total}) upgrading {package}"
                    )))
                    .await;
                let _ = report.send(Update::Progress { done, total }).await;
            }
            let _ = report
                .send(Update::Output(":: Update finished".into()))
                .await;
            let _ = report.send(Update::Finished).await;
        })
    }
}

/// A few made-up networks in range; joining one marks it connected.
pub struct OfflineWireless {
    state: Mutex<WirelessState>,
}

impl Default for OfflineWireless {
    fn default() -> Self {
        Self::new()
    }
}

impl OfflineWireless {
    pub fn new() -> Self {
        let network = |name: &str, secured: bool, strength: u8| Network {
            name: name.to_owned(),
            ssid: name.as_bytes().to_vec(),
            secured,
            strength,
            path: None,
        };
        Self {
            state: Mutex::new(WirelessState {
                available: true,
                scanning: false,
                connected: None,
                wired: crate::platform::ethernet::wired(),
                networks: vec![
                    network("Guest Wi-Fi", false, 88),
                    network("Home Wi-Fi", true, 74),
                    network("Cafe", true, 41),
                ],
            }),
        }
    }
}

impl Wireless for OfflineWireless {
    fn state(&self) -> futures_lite::future::Boxed<WirelessState> {
        let state = self.state.lock().unwrap().clone();
        Box::pin(async move { state })
    }

    fn scan(&self) -> futures_lite::future::Boxed<Result<WirelessState, String>> {
        let state = self.state.lock().unwrap().clone();
        Box::pin(async move { Ok(state) })
    }

    fn join(
        &self,
        network: Network,
        password: Option<String>,
    ) -> futures_lite::future::Boxed<Result<(), JoinFault>> {
        let answer = if network.secured && password.as_deref().is_none_or(str::is_empty) {
            Err(JoinFault::WrongPassword)
        } else {
            self.state.lock().unwrap().connected = Some(network.name);
            Ok(())
        };
        Box::pin(async move { answer })
    }
}

/// The demo's greeter: says the session started, without a greetd socket.
#[derive(Default)]
pub struct OfflineGreeter;

impl Greeter for OfflineGreeter {
    fn start(
        &self,
        username: &str,
        session: Session,
    ) -> futures_lite::future::Boxed<Result<(), StartFault>> {
        let mut password = crate::app::take_password();
        if let Some(password) = password.as_mut() {
            denial_greeter_oobe_protocol::wipe(password);
        }
        log::info!(
            "oobe: offline mode: would start {} for {username}",
            session.command
        );
        Box::pin(async { Ok(()) })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn user(name: &str) -> NewUser {
        NewUser {
            name: name.into(),
            real_name: "Test User".into(),
            password: "hunter2!".into(),
            root_password: String::new(),
            shell: "/bin/bash".into(),
            groups: vec!["wheel".into()],
        }
    }

    #[test]
    fn offline_accounts_answer_locally() {
        let accounts = OfflineAccounts;
        assert_eq!(
            futures_lite::future::block_on(accounts.create_user(user("alice"))),
            Created::Ok {
                name: "alice".into()
            }
        );
        assert_eq!(
            futures_lite::future::block_on(accounts.create_user(user("root"))),
            Created::Taken
        );
        assert!(matches!(
            futures_lite::future::block_on(accounts.create_user(user("Alice"))),
            Created::Refused(_)
        ));
        assert_eq!(
            futures_lite::future::block_on(accounts.set_locale("zh_CN.UTF-8".into())),
            Set::Done
        );
    }

    #[test]
    fn offline_wifi_joins_made_up_networks() {
        let wireless = OfflineWireless::new();
        let state = futures_lite::future::block_on(wireless.state());
        assert_eq!(state.networks.len(), 3);
        let secured = state.networks.iter().find(|n| n.secured).unwrap().clone();
        assert_eq!(
            futures_lite::future::block_on(wireless.join(secured.clone(), Some(String::new()))),
            Err(JoinFault::WrongPassword)
        );
        futures_lite::future::block_on(wireless.join(secured, Some("secret".into()))).unwrap();
        let state = futures_lite::future::block_on(wireless.state());
        assert_eq!(state.connected.as_deref(), Some("Home Wi-Fi"));
    }
}

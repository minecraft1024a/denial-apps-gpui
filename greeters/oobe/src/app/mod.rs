//! The wizard's window: one GPUI application, one window, one view. The
//! view draws [`Flow`] and the tasks here change it through events; nothing
//! in `render` does I/O.
//!
//! Before the first user there is no Denial session, so there is no
//! `SettingsWatch` to follow and no OSK: `Look::load()` takes the defaults
//! and text comes from a physical keyboard or from the compositor host's
//! keyboard (ADR-0001). The window fills the screen: the host draws nothing
//! around a greeter.

pub mod flow;
pub mod greeting;

use std::sync::Arc;
use std::time::Instant;

use denial_look::{Look, Spring, Tween, springs};
use denial_look_gpui::input::{Submitted, TextInput};
use denial_look_gpui::motion::{ContentEnter, Indicator, Launch, Overlay};
use denial_look_gpui::{list_state, zoom_app};
use gpui::{
    App, AppContext as _, Bounds, Context, Entity, FocusHandle, Focusable, KeyBinding,
    KeyboardInset, Subscription, TitlebarOptions, Window, WindowBackgroundAppearance, WindowBounds,
    WindowOptions, actions, px, size,
};
use gpui_platform::application;

use crate::app::flow::{Change, Event, Flow, Step, Updates, Which};
use crate::app::greeting::Greeting;
use crate::config::Config;
use crate::platform::{Accounts, Created, Greeter, Network, Wireless};
use crate::ui::view::render;

actions!(oobe, [Back]);

/// The password for greetd's one question, set when the user is created and
/// taken by the greeter's `start`. It lives here, in the process, for the
/// moments between the two, and nowhere else: not in the view, which clears
/// its fields once the user exists.
static PASSWORD: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);

pub(crate) fn give_password(password: String) {
    *PASSWORD.lock().unwrap() = Some(password);
}

/// Takes the password out, leaving nothing behind.
pub(crate) fn take_password() -> Option<String> {
    PASSWORD.lock().unwrap().take()
}

/// How much of the window the on-screen keyboard covers, in lp, as the host
/// moves it from `from` to `to` over `motion`.
pub struct Keyboard {
    from: f32,
    to: f32,
    motion: Tween,
}

impl Keyboard {
    /// The height now, decelerating like the host's keyboard.
    pub fn height(&self, now: Instant) -> f32 {
        denial_look::lerp(
            self.from,
            self.to,
            denial_look::ease_out_cubic(self.motion.progress(now)),
        )
    }

    fn running(&self, now: Instant) -> bool {
        self.motion.running(now)
    }
}

/// What the wizard has to work with.
pub struct Services {
    pub accounts: Arc<dyn Accounts>,
    pub wireless: Arc<dyn Wireless>,
    pub greeter: Arc<dyn Greeter>,
}

impl Clone for Services {
    fn clone(&self) -> Self {
        Self {
            accounts: self.accounts.clone(),
            wireless: self.wireless.clone(),
            greeter: self.greeter.clone(),
        }
    }
}

/// The window's view.
pub struct Oobe {
    pub look: Look,
    pub flow: Flow,
    pub config: Config,
    pub services: Services,
    pub focus: FocusHandle,
    /// The account step's fields.
    pub username: Entity<TextInput>,
    pub real_name: Entity<TextInput>,
    pub password: Entity<TextInput>,
    pub again: Entity<TextInput>,
    pub root_password: Entity<TextInput>,
    pub root_again: Entity<TextInput>,
    /// The Wi-Fi step's password, for the network being joined.
    pub wifi_password: Entity<TextInput>,
    /// The secured network the password sheet is for, while it opens or
    /// closes.
    pub sheet: Overlay<Network>,
    /// The networks' virtual list.
    pub wifi_list: gpui::ListState,
    pub launch: Launch,
    pub step_enter: ContentEnter,
    /// Slides the active step's mark along the strip.
    pub step_indicator: Indicator,
    /// Which way the last step change went: forward or back.
    pub nav_dir: f32,
    /// When the Wi-Fi rows last arrived, for their staggered entrance.
    pub wifi_enter: Instant,
    /// The update progress bar's current position, springing to the report.
    pub update_progress: Spring,
    /// When the window started, for steady pulses.
    pub started: Instant,
    /// When the account card appeared, for its entrance.
    pub created_at: Option<Instant>,
    pub greeting: Greeting,
    /// Height of the shell's status bar when the compositor keeps one.
    pub status_top: f32,
    /// The on-screen keyboard inset, animated over the host's motion.
    pub keyboard: Keyboard,
    /// Keeps the status bar and keyboard subscriptions alive.
    _subscriptions: Vec<Subscription>,
    pub now: Instant,
}

impl Focusable for Oobe {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

/// Runs the wizard until its window closes or the session starts.
pub fn run(config: Config, services: Services) {
    denial_look::words::register_chinese(crate::ui::words::CHINESE);
    application()
        .with_assets(denial_look_gpui::Assets)
        .run(move |cx: &mut App| {
            zoom_app(denial_look::Surface::Window);
            denial_look_gpui::input::bind_keys(cx);
            // Denial's Back gesture arrives as KEY_BACK, which GPUI names
            // `back`.
            cx.bind_keys([
                KeyBinding::new("back", Back, None),
                KeyBinding::new("escape", Back, None),
            ]);
            let bounds = Bounds::centered(None, size(px(1024.), px(768.)), cx);
            let open_window = cx.open_window(
                WindowOptions {
                    window_bounds: Some(WindowBounds::Fullscreen(bounds)),
                    window_background: WindowBackgroundAppearance::Opaque,
                    titlebar: Some(TitlebarOptions {
                        title: Some(denial_look_gpui::say("Welcome")),
                        ..Default::default()
                    }),
                    app_id: Some("org.denialwm.Oobe".into()),
                    ..Default::default()
                },
                move |window, cx| cx.new(|cx| Oobe::new(config, services, window, cx)),
            );
            cx.spawn(async move |cx| {
                let Ok(window) = open_window.await else {
                    cx.update(|cx| cx.quit());
                    return;
                };
                let _ = window.update(cx, |view, window, cx| {
                    window.focus(&view.focus, cx);
                });
                cx.update(|cx| cx.activate(true));
            })
            .detach();
        });
}

impl Oobe {
    pub fn new(
        config: Config,
        services: Services,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let look = Look::load();
        let flow = Flow::new(|step| step_allowed(&config, step));
        let username = cx.new(|cx| TextInput::new("Username", &look, 1, cx));
        let real_name = cx.new(|cx| TextInput::new("Your name", &look, 1, cx));
        let password = cx.new(|cx| secret("Password", &look, cx));
        let again = cx.new(|cx| secret("Repeat the password", &look, cx));
        let root_password = cx.new(|cx| secret("Root password", &look, cx));
        let root_again = cx.new(|cx| secret("Repeat root password", &look, cx));
        let wifi_password = cx.new(|cx| secret("Password", &look, cx));
        let launch = Launch::start(&look, 4);
        let now = Instant::now();
        let step_indicator = Indicator::new(flow.at, &look);
        let update_progress = look.spring(springs::SETTLE, 0.0);
        let (status_top, insets) =
            denial_look_gpui::under_status_bar(window, cx, |view| &mut view.status_top);
        let mut subscriptions: Vec<Subscription> = insets.into_iter().collect();
        if window.handle_keyboard_inset() {
            subscriptions.push(cx.observe_keyboard_inset(window, |view, window, cx| {
                view.keyboard_moved(window.keyboard_inset(), window, cx)
            }));
        }
        let keyboard = Keyboard {
            from: 0.0,
            to: 0.0,
            motion: look.tween(0),
        };
        let view = Self {
            focus: cx.focus_handle(),
            look,
            flow,
            config,
            services,
            username,
            real_name,
            password,
            again,
            root_password,
            root_again,
            wifi_password,
            sheet: Overlay::default(),
            wifi_list: list_state(0),
            launch,
            step_enter: ContentEnter::default(),
            step_indicator,
            nav_dir: 1.0,
            wifi_enter: now,
            update_progress,
            started: now,
            created_at: None,
            greeting: Greeting::start(now),
            status_top,
            keyboard,
            _subscriptions: subscriptions,
            now,
        };
        view.listen(window, cx);
        view.read_wireless(cx);
        window.focus(&view.focus, cx);
        view
    }

    /// Follows the on-screen keyboard to its new height, over the host's
    /// motion there. When the user puts the keyboard away, the field lets go
    /// of focus so a tap brings it back.
    fn keyboard_moved(
        &mut self,
        inset: KeyboardInset,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let now = Instant::now();
        let current = self.keyboard.height(now);
        if inset.height == px(0.) && self.keyboard.to > 0.0 {
            window.focus(&self.focus, cx);
        }
        self.keyboard = Keyboard {
            from: current,
            to: f32::from(inset.height),
            motion: self.look.tween(inset.duration.as_millis() as u64),
        };
        cx.notify();
    }

    /// Whether one of the wizard's text fields has focus.
    fn is_typing(&self, window: &Window, cx: &App) -> bool {
        [
            &self.username,
            &self.real_name,
            &self.password,
            &self.again,
            &self.root_password,
            &self.root_again,
            &self.wifi_password,
        ]
        .iter()
        .any(|field| field.read(cx).focus_handle(cx).is_focused(window))
    }

    /// Subscribes to the fields: Enter in any of them is Next, and a change
    /// keeps the flow's copy of the form current so the button knows when
    /// it is live.
    fn listen(&self, window: &mut Window, cx: &mut Context<Self>) {
        for field in [
            &self.username,
            &self.real_name,
            &self.password,
            &self.again,
            &self.root_password,
            &self.root_again,
        ] {
            cx.observe(field, |this, _, cx| {
                this.read_fields(cx);
                cx.notify();
            })
            .detach();
            cx.subscribe_in(field, window, |this, _, _: &Submitted, window, cx| {
                this.next(window, cx)
            })
            .detach();
        }
        cx.subscribe_in(
            &self.wifi_password,
            window,
            |this, _, _: &Submitted, window, cx| this.submit_wifi_password(window, cx),
        )
        .detach();
    }

    /// Whether anything is moving, so the window asks for frames only then.
    pub fn animating(&self) -> bool {
        let elapsed_ms =
            |from: Instant| self.now.saturating_duration_since(from).as_secs_f32() * 1000.0;
        let scale = self.look.duration_scale.max(0.01);
        let moving = !self.look.reduced_motion();
        self.launch.running(self.now)
            || self.step_enter.running(self.now)
            || self.step_indicator.running()
            || self.sheet.running(self.now)
            || self.keyboard.running(self.now)
            || !self.update_progress.at_rest()
            || (self.flow.step() == Step::Welcome && self.greeting.running(&self.look))
            || (self.flow.step() == Step::Wifi
                && moving
                && (self.flow.wifi.state.scanning
                    || self.flow.wifi.joining.is_some()
                    || elapsed_ms(self.wifi_enter) < 900.0 * scale))
            || (self.flow.step() == Step::Updates && moving && self.flow.updates.busy())
            || (self.flow.step() == Step::Account
                && moving
                && self
                    .created_at
                    .is_some_and(|at| elapsed_ms(at) < 420.0 * scale))
    }

    /// Applies an event from a task.
    pub fn apply(&mut self, event: Event, cx: &mut Context<Self>) {
        // A password only stays for a user that was made: any other answer
        // clears it from the process at once.
        if let Event::Created(Created::Taken | Created::Refused(_) | Created::Unavailable(_)) =
            &event
        {
            let _ = take_password();
        }
        if matches!(&event, Event::Wireless(_) | Event::Scanned(Ok(_))) {
            self.wifi_enter = Instant::now();
        }
        let was_created = self.flow.account.created;
        let change = self.flow.apply(event);
        if !was_created && self.flow.account.created {
            self.created_at = Some(Instant::now());
        }
        if let Updates::Progress { done, total } = self.flow.updates {
            let target = if total == 0 {
                0.0
            } else {
                done as f32 / total as f32
            };
            if (self.update_progress.target() - target).abs() > 0.001 {
                self.update_progress.set_target(target, Instant::now());
            }
        }
        if self.flow.account.created
            && !(self.password.read(cx).text().is_empty() && self.again.read(cx).text().is_empty())
        {
            self.clear_fields(cx);
        }
        self.settled(change, cx);
    }

    /// What to do after the flow changed.
    pub fn settled(&mut self, change: Change, cx: &mut Context<Self>) {
        match change {
            Change::Nothing => {}
            Change::Content => cx.notify(),
            Change::Step => {
                let step = self.flow.step();
                self.step_enter.slide(self.nav_dir, 34.0, 240, &self.look);
                self.step_indicator.set(self.flow.at, Instant::now());
                self.sheet.dismiss_now();
                if step == Step::Wifi {
                    self.wifi_enter = Instant::now();
                }
                match step {
                    Step::Language => self.apply_language(cx),
                    Step::Wifi => self.scan(cx),
                    _ => {}
                }
                cx.notify();
            }
            Change::Finished => {
                // greetd starts the session once this process ends.
                log::info!("oobe: the session is starting; closing the wizard");
                cx.quit();
            }
        }
    }

    /// Next, as the button and Enter on a field do it.
    pub fn next(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // Leaving the fields lets go of the on-screen keyboard.
        window.focus(&self.focus, cx);
        if self.flow.step() == Step::Account && !self.flow.account.created {
            self.create_user(cx);
            return;
        }
        self.nav_dir = 1.0;
        let change = self.flow.next();
        if self.flow.starting {
            self.start_session(cx);
        }
        self.settled(change, cx);
    }

    /// Previous, as the button and Back do it.
    pub fn back(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.sheet.is_visible() {
            self.dismiss_sheet(window, cx);
            return;
        }
        // A field with the keyboard up gives up focus first, so Back hides
        // the keyboard before it leaves the step.
        if self.is_typing(window, cx) {
            window.focus(&self.focus, cx);
            return;
        }
        self.nav_dir = -1.0;
        let change = self.flow.back();
        self.settled(change, cx);
    }

    /// Reads the fields into the flow, then asks the service for the user.
    fn create_user(&mut self, cx: &mut Context<Self>) {
        self.read_fields(cx);
        let shell = self.config.account.shell.display().to_string();
        let request = self
            .flow
            .account
            .request(&shell, &self.config.account.groups);
        let Ok(request) = request else {
            cx.notify();
            return;
        };
        if !self.flow.creating() {
            return;
        }
        // greetd asks for the password once, after the user exists; keep it
        // until then and send the service a copy it clears on the way.
        give_password(request.password.clone());
        // The flow's copy has been cloned into the request; drop it so the
        // password is in one place only.
        self.flow.account.password.clear();
        self.flow.account.again.clear();
        self.flow.account.root_password.clear();
        self.flow.account.root_again.clear();
        let accounts = self.services.accounts.clone();
        let answer = accounts.create_user(request);
        cx.notify();
        cx.spawn(async move |this, cx| {
            let created = answer.await;
            this.update(cx, |view, cx| view.apply(Event::Created(created), cx))
                .ok();
        })
        .detach();
    }

    /// Asks greetd to start the session for the new user.
    fn start_session(&mut self, cx: &mut Context<Self>) {
        let command = self
            .config
            .finish
            .command()
            .and_then(|path| path.to_str())
            .and_then(crate::platform::Session::new);
        let Some(session) = command else {
            self.flow.starting = false;
            self.flow.start_fault =
                Some("The configured session is not an absolute path".to_owned());
            cx.notify();
            return;
        };
        let username = self.flow.account.username.clone();
        let greeter = self.services.greeter.clone();
        cx.spawn(async move |this, cx| {
            let answer = greeter.start(&username, session).await;
            this.update(cx, |view, cx| view.apply(Event::Started(answer), cx))
                .ok();
        })
        .detach();
    }

    /// Copies the fields' text into the flow.
    fn read_fields(&mut self, cx: &mut Context<Self>) {
        let username = self.username.read(cx).text().to_owned();
        let real_name = self.real_name.read(cx).text().to_owned();
        let password = self.password.read(cx).text().to_owned();
        let again = self.again.read(cx).text().to_owned();
        let root_password = self.root_password.read(cx).text().to_owned();
        let root_again = self.root_again.read(cx).text().to_owned();
        self.flow.username(username);
        self.flow.real_name(real_name);
        self.flow.password(password);
        self.flow.again(again);
        self.flow.root_password(root_password);
        self.flow.root_again(root_again);
    }

    /// Clears the secret fields once the user exists, so no password stays
    /// on screen.
    fn clear_fields(&mut self, cx: &mut Context<Self>) {
        for field in [
            &self.password,
            &self.again,
            &self.root_password,
            &self.root_again,
        ] {
            field.update(cx, |input, cx| input.clear(cx));
        }
    }

    /// Reads the Wi-Fi state in the background.
    pub fn read_wireless(&self, cx: &mut Context<Self>) {
        let wireless = self.services.wireless.clone();
        cx.spawn(async move |this, cx| {
            let state = wireless.state().await;
            this.update(cx, |view, cx| view.apply(Event::Wireless(state), cx))
                .ok();
        })
        .detach();
    }

    pub fn scan(&self, cx: &mut Context<Self>) {
        let wireless = self.services.wireless.clone();
        cx.spawn(async move |this, cx| {
            let scanned = wireless.scan().await;
            this.update(cx, |view, cx| view.apply(Event::Scanned(scanned), cx))
                .ok();
        })
        .detach();
    }

    /// Asks for `network`'s password, or joins an open network at once.
    pub fn choose_network(&mut self, network: Network, cx: &mut Context<Self>) {
        if !network.secured {
            self.join(network, None, cx);
            return;
        }
        self.sheet.open(network, &self.look);
        self.wifi_password.update(cx, |input, cx| input.clear(cx));
        cx.notify();
    }

    /// Joins the network the sheet is for, with the password typed in it.
    pub fn submit_wifi_password(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(network) = self.sheet.active().cloned() else {
            return;
        };
        let password = self.wifi_password.read(cx).text().to_owned();
        window.focus(&self.focus, cx);
        self.join(network, Some(password), cx);
    }

    /// Joins `network` with `password`.
    pub fn join(&mut self, network: Network, password: Option<String>, cx: &mut Context<Self>) {
        if !self.flow.joining(&network.name) {
            return;
        }
        self.sheet.close(&self.look);
        let wireless = self.services.wireless.clone();
        let joined = wireless.join(network, password);
        cx.spawn(async move |this, cx| {
            let result = joined.await;
            this.update(cx, |view, cx| view.apply(Event::Joined(result), cx))
                .ok();
        })
        .detach();
        cx.notify();
    }

    /// Closes the password sheet without joining.
    pub fn dismiss_sheet(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.sheet.is_visible() {
            self.sheet.close(&self.look);
            window.focus(&self.focus, cx);
            cx.notify();
        }
    }

    /// Starts the update the user asked for and follows its reports.
    pub fn start_updates(&mut self, cx: &mut Context<Self>) {
        if self.flow.updates != Updates::Idle {
            return;
        }
        self.flow.updates = Updates::Checking;
        self.update_progress.jump(0.0);
        let (send, recv) = async_channel::bounded::<crate::platform::Update>(16);
        let accounts = self.services.accounts.clone();
        cx.spawn(async move |_this, _cx| {
            accounts.update_packages(send).await;
        })
        .detach();
        cx.spawn(async move |this, cx| {
            while let Ok(update) = recv.recv().await {
                let gone = this.update(cx, |view, cx| view.apply(Event::Update(update), cx));
                if gone.is_err() {
                    break;
                }
            }
        })
        .detach();
        cx.notify();
    }

    /// Tries the update again after it failed.
    pub fn retry_updates(&mut self, cx: &mut Context<Self>) {
        if !matches!(self.flow.updates, Updates::Failed(_)) {
            return;
        }
        self.flow.updates = Updates::Idle;
        self.start_updates(cx);
    }

    /// Sends the language and the time zone as chosen.
    pub fn apply_language(&mut self, cx: &mut Context<Self>) {
        let locale = self.flow.language.language.locale.to_owned();
        let zone = self.flow.language.zone.zone.to_owned();
        let accounts = self.services.accounts.clone();
        let accounts_for_zone = self.services.accounts.clone();
        cx.spawn(async move |this, cx| {
            let result = accounts.set_locale(locale).await;
            this.update(cx, |view, cx| {
                view.apply(
                    Event::Set {
                        which: Which::Locale,
                        result,
                    },
                    cx,
                )
            })
            .ok();
        })
        .detach();
        cx.spawn(async move |this, cx| {
            let result = accounts_for_zone.set_timezone(zone).await;
            this.update(cx, |view, cx| {
                view.apply(
                    Event::Set {
                        which: Which::Zone,
                        result,
                    },
                    cx,
                )
            })
            .ok();
        })
        .detach();
    }
}

fn secret(placeholder: &str, look: &Look, cx: &mut Context<TextInput>) -> TextInput {
    let mut input = TextInput::new(placeholder, look, 1, cx);
    input.set_secret(true, cx);
    input
}

fn step_allowed(config: &Config, step: Step) -> bool {
    match step {
        Step::Welcome => config.steps.welcome,
        Step::Language => config.steps.language,
        Step::Wifi => config.steps.wifi,
        Step::Updates => config.steps.updates,
        Step::Account => config.steps.account,
    }
}

impl gpui::Render for Oobe {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl gpui::IntoElement {
        self.now = Instant::now();
        self.step_enter.tick(self.now);
        self.sheet.tick(self.now);
        self.step_indicator.advance(self.now);
        self.update_progress.advance(self.now);
        let animating = self.animating();
        denial_look_gpui::motion::drive(window, animating);
        render(self, window, cx)
    }
}

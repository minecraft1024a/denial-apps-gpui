//! The wizard's window: one GPUI application, one window, one view. The
//! view draws [`Flow`] and the tasks here change it through events; nothing
//! in `render` does I/O.
//!
//! Before the first user there is no Denial session, so there is no
//! `SettingsWatch` to follow: `Look::load()` takes the defaults. A phone's
//! compositor has no keyboard of its own before login, so the wizard brings
//! its own on-screen keyboard (Denial's layout, ported to GPUI) and still
//! follows a host keyboard inset when one is provided. The window fills the
//! screen: the host draws nothing around a greeter.

pub mod flow;
pub mod greeting;
pub mod osk;
pub mod update_log;

use std::sync::Arc;
use std::time::Instant;

use denial_look::{Look, Spring, Tween, springs};
use denial_look_gpui::input::{Submitted, TextInput};
use denial_look_gpui::motion::{ContentEnter, Indicator, Launch, Overlay};
use denial_look_gpui::{OVERDRAW, list_state, zoom_app};
use gpui::{
    App, AppContext as _, Bounds, Context, Entity, EntityInputHandler as _, FocusHandle, Focusable,
    FollowMode, KeyBinding, KeyboardInset, ListAlignment, ListState, ScrollAnchor, ScrollHandle,
    SharedString, Subscription, TitlebarOptions, Window, WindowBackgroundAppearance, WindowBounds,
    WindowOptions, actions, px, size,
};
use gpui_platform::application;

use crate::app::flow::{Change, Event, Flow, Step, Updates, Which};
use crate::app::greeting::Greeting;
use crate::app::osk::{Field, Key, KeyAction, Osk};
use crate::config::{Config, ShowOsk};
use crate::platform::{Accounts, Created, Greeter, Network, Wireless};
use crate::ui::view::render;
use crate::ui::words;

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
    /// The updates step's output box, virtualized as a list.
    pub update_log_list: ListState,
    /// The monospace family for the command-output box.
    pub mono_font: SharedString,
    /// When the window started, for steady pulses.
    pub started: Instant,
    /// When the account card appeared, for its entrance.
    pub created_at: Option<Instant>,
    pub greeting: Greeting,
    /// Height of the shell's status bar when the compositor keeps one.
    pub status_top: f32,
    /// The on-screen keyboard inset, animated over the host's motion.
    pub keyboard: Keyboard,
    /// The wizard's own on-screen keyboard, shown while a field has focus.
    pub osk: Osk,
    /// Whether the on-screen keyboard can be shown at all; `false` only
    /// when the configuration says `never`.
    pub osk_available: bool,
    /// Whether a focused field shows the on-screen keyboard automatically.
    /// Off on a device with a physical keyboard in `auto` mode until the
    /// user pulls the keyboard up from the bottom gesture bar.
    pub osk_enabled: bool,
    /// A field to focus after the next frame, for a keyboard gesture that
    /// brought the panel back up.
    pub pending_focus: Option<Field>,
    /// Whether to let go of the focused field after the next frame, for a
    /// keyboard gesture that pulled the panel down.
    pub release_focus: bool,
    /// Where a mouse button went down in the bottom gesture gutter, before
    /// it has moved far enough to be a keyboard pull. A plain click there
    /// stays a click; it becomes a drag only once the pointer moves up.
    pub pending_osk_edge: Option<f32>,
    /// Set when a mouse press in the bottom gutter ends, so the click that
    /// finishes it is the keyboard's rather than a tap outside a sheet.
    pub osk_click_guard: bool,
    /// Per [`Field`], whether a password is shown in clear; every password
    /// starts masked and masks again when the step or network changes.
    pub revealed: [bool; 7],
    /// The step's scroll view, so a field can be brought above the keyboard.
    pub step_scroll: ScrollHandle,
    /// Where each account field sits in the step's scroll view.
    pub field_anchors: [ScrollAnchor; 6],
    /// Keeps the status bar, keyboard and field-focus subscriptions alive.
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
    // The wizard translates its own words so the language step changes them
    // at once; Denial's global words stay English so shared widgets pass
    // the placeholders the wizard hands them through untouched.
    denial_look::words::load();
    words::set_language(denial_look::words::language());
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
                        title: Some(words::say("Welcome")),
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
        let language = denial_look::words::language();
        words::set_language(language);
        let mut flow = Flow::new(|step| step_allowed(&config, step));
        if let Some(offered) = flow::LANGUAGES
            .iter()
            .find(|offered| words::language_of_locale(offered.locale) == language)
        {
            flow.language.language = *offered;
        }
        let username = cx.new(|cx| TextInput::new(words::say("Username"), &look, 1, cx));
        let real_name = cx.new(|cx| TextInput::new(words::say("Your name"), &look, 1, cx));
        let password = cx.new(|cx| secret(words::say("Password"), &look, cx));
        let again = cx.new(|cx| secret(words::say("Repeat the password"), &look, cx));
        let root_password = cx.new(|cx| secret(words::say("Root password"), &look, cx));
        let root_again = cx.new(|cx| secret(words::say("Repeat root password"), &look, cx));
        let wifi_password = cx.new(|cx| secret(words::say("Password"), &look, cx));
        let launch = Launch::start(&look, 4);
        let now = Instant::now();
        let step_indicator = Indicator::new(flow.at, &look);
        let update_progress = look.spring(springs::SETTLE, 0.0);
        let update_log_list = ListState::new(0, ListAlignment::Bottom, px(OVERDRAW))
            .with_uniform_item_height(px(update_log::ROW_HEIGHT));
        update_log_list.set_follow_mode(FollowMode::Tail);
        let mono_font = mono_font(window);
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
        let osk = Osk::new(&look);
        let physical_keyboard = crate::platform::keyboard::present();
        let (osk_available, osk_enabled) = match config.keyboard.show_osk {
            ShowOsk::Auto => {
                if physical_keyboard {
                    log::info!(
                        "oobe: a physical keyboard is present; the on-screen keyboard stays off until pulled up from the bottom gesture bar"
                    );
                }
                (true, !physical_keyboard)
            }
            ShowOsk::Always => (true, true),
            ShowOsk::Never => (false, false),
        };
        let step_scroll = ScrollHandle::new();
        let field_anchors = std::array::from_fn(|_| ScrollAnchor::for_handle(step_scroll.clone()));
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
            update_log_list,
            mono_font,
            started: now,
            created_at: None,
            greeting: Greeting::start(now, language),
            status_top,
            keyboard,
            osk,
            osk_available,
            osk_enabled,
            pending_focus: None,
            release_focus: false,
            pending_osk_edge: None,
            osk_click_guard: false,
            revealed: [false; 7],
            step_scroll,
            field_anchors,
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
        self.focused_field(window, cx).is_some()
    }

    /// The field that has focus, if any.
    fn focused_field(&self, window: &Window, cx: &App) -> Option<Field> {
        const FIELDS: [Field; 7] = [
            Field::Username,
            Field::RealName,
            Field::Password,
            Field::Again,
            Field::RootPassword,
            Field::RootAgain,
            Field::WifiPassword,
        ];
        FIELDS.into_iter().find(|field| {
            self.field_entity(*field)
                .read(cx)
                .focus_handle(cx)
                .is_focused(window)
        })
    }

    fn field_entity(&self, field: Field) -> &Entity<TextInput> {
        match field {
            Field::Username => &self.username,
            Field::RealName => &self.real_name,
            Field::Password => &self.password,
            Field::Again => &self.again,
            Field::RootPassword => &self.root_password,
            Field::RootAgain => &self.root_again,
            Field::WifiPassword => &self.wifi_password,
        }
    }

    /// Where an account field sits in the step's scroll view.
    pub fn field_anchor(&self, field: Field) -> Option<&ScrollAnchor> {
        let ix = match field {
            Field::Username => 0,
            Field::RealName => 1,
            Field::Password => 2,
            Field::Again => 3,
            Field::RootPassword => 4,
            Field::RootAgain => 5,
            Field::WifiPassword => return None,
        };
        self.field_anchors.get(ix)
    }

    /// Whether a password field is shown in clear rather than as dots.
    pub fn revealed(&self, field: Field) -> bool {
        self.revealed[field.index()]
    }

    /// Shows a password in clear, or covers it again. Only the field's own
    /// text changes: focus and the keyboard stay where they are.
    pub fn toggle_reveal(&mut self, field: Field, cx: &mut Context<Self>) {
        if !field.secret() {
            return;
        }
        let shown = !self.revealed(field);
        self.revealed[field.index()] = shown;
        let input = self.field_entity(field).clone();
        input.update(cx, |input, cx| input.set_secret(!shown, cx));
        cx.notify();
    }

    /// Covers every password again, for a new step or another network.
    fn mask_passwords(&mut self, cx: &mut Context<Self>) {
        if !self.revealed.iter().any(|shown| *shown) {
            return;
        }
        self.revealed = [false; 7];
        for field in Field::ALL.into_iter().filter(|field| field.secret()) {
            let input = self.field_entity(field).clone();
            input.update(cx, |input, cx| input.set_secret(true, cx));
        }
        cx.notify();
    }

    /// A field took focus: bring up the on-screen keyboard for it.
    fn field_focused(&mut self, field: Field, window: &mut Window, cx: &mut Context<Self>) {
        if !self.osk_enabled {
            self.osk.focus = None;
            // The wizard draws its own keyboard; keep a host's out of the way.
            window.dismiss_virtual_keyboard();
            return;
        }
        self.show_osk_for(field, window, cx);
        // The wizard draws its own keyboard; keep a host's out of the way.
        window.dismiss_virtual_keyboard();
        cx.notify();
    }

    /// Brings the keyboard up for `field`, keeping it clear of the field.
    fn show_osk_for(&mut self, field: Field, window: &mut Window, cx: &mut Context<Self>) {
        let viewport = window.viewport_size();
        self.osk
            .fit(f32::from(viewport.width), f32::from(viewport.height));
        self.osk.focus = Some(field);
        self.osk.last_field = Some(field);
        self.osk.show(&self.look, Instant::now());
        // The keyboard takes the lower part of the step; bring the field to
        // the top of the scroll view so it stays in sight.
        if let Some(anchor) = self.field_anchor(field) {
            anchor.scroll_to(window, cx);
        }
    }

    /// The field the bottom bar or an edge swipe should type into, if the
    /// step has one. On the first-run account step that is the field last
    /// typed in, or the username before anything was; the Wi-Fi password is
    /// reachable while its sheet is up. Steps without fields open the
    /// keyboard without a target, so it can be pulled up anywhere.
    fn swipe_field(&self) -> Option<Field> {
        match self.flow.step() {
            Step::Account if !self.flow.account.created => match self.osk.last_field {
                Some(
                    field @ (Field::Username
                    | Field::RealName
                    | Field::Password
                    | Field::Again
                    | Field::RootPassword
                    | Field::RootAgain),
                ) => Some(field),
                _ => Some(Field::Username),
            },
            Step::Wifi if self.sheet.is_visible() => Some(Field::WifiPassword),
            _ => None,
        }
    }

    /// Starts a drag of the on-screen keyboard: up from the bottom edge to
    /// bring it back (`opening`), or down from its handle to pull it away.
    /// Returns whether the drag started, so a touch only claims the gesture
    /// when it is for the keyboard.
    pub fn begin_osk_drag(&mut self, opening: bool, y: f32, cx: &mut Context<Self>) -> bool {
        if !self.osk_available {
            return false;
        }
        let now = Instant::now();
        if opening {
            if self.osk.visible(now) {
                return false;
            }
            if !self.osk.begin_drag(&self.look, now, true, y) {
                return false;
            }
            self.pending_osk_edge = None;
            let field = self.swipe_field();
            self.osk.focus = field;
            if let Some(field) = field {
                self.osk.last_field = Some(field);
            }
        } else if !self.osk.begin_drag(&self.look, now, false, y) {
            return false;
        }
        cx.notify();
        true
    }

    /// Notes where a mouse button went down in the bottom gesture gutter.
    /// A click that stays put is still a click; a pull upward opens the
    /// keyboard.
    pub fn arm_osk_edge(&mut self, y: f32) {
        self.pending_osk_edge = Some(y);
    }

    /// Lets go of a gutter press that never turned into a pull.
    pub fn disarm_osk_edge(&mut self) {
        self.pending_osk_edge = None;
    }

    /// Moves the dragged keyboard panel to `y`.
    pub fn drag_osk(&mut self, y: f32, cx: &mut Context<Self>) {
        if self.osk.drag_to(y, Instant::now()) {
            cx.notify();
        }
    }

    /// Ends a keyboard drag, settling it open or closed. A close lets go of
    /// the field so the panel does not come straight back; an open brings
    /// the field's keyboard focus back on the next frame.
    pub fn end_osk_drag(&mut self, cancelled: bool, cx: &mut Context<Self>) {
        let Some(outcome) = self.osk.end_drag(&self.look, Instant::now(), cancelled) else {
            return;
        };
        match outcome {
            crate::app::osk::DragOutcome::Open => {
                self.osk_enabled = true;
                if let Some(field) = self.osk.focus {
                    self.osk.last_field = Some(field);
                    self.pending_focus = Some(field);
                }
            }
            crate::app::osk::DragOutcome::Close => {
                self.osk.focus = None;
                self.release_focus = true;
            }
        }
        cx.notify();
    }

    /// Ends a key's press, starting its visible rebound.
    pub fn release_osk_key(&mut self, cx: &mut Context<Self>) {
        if self.osk.release_press(Instant::now()) {
            cx.notify();
        }
    }

    /// A field lost focus: put the keyboard away unless another field took
    /// focus.
    fn field_blurred(&mut self, field: Field, window: &mut Window, cx: &mut Context<Self>) {
        if self.osk.focus != Some(field) || self.focused_field(window, cx).is_some() {
            return;
        }
        self.osk.focus = None;
        self.osk.hide(&self.look, Instant::now());
        cx.notify();
    }

    /// A key of the on-screen keyboard was pressed.
    pub fn press_osk_key(&mut self, key: Key, window: &mut Window, cx: &mut Context<Self>) {
        let now = Instant::now();
        let action = self.osk.press(key, now);
        if let Some(action) = action {
            match action {
                KeyAction::Text(text) => self.type_text(text, window, cx),
                KeyAction::Backspace => {
                    window.dispatch_action(Box::new(denial_look_gpui::input::Backspace), cx);
                }
                KeyAction::Enter => {
                    window.dispatch_action(Box::new(denial_look_gpui::input::Enter), cx);
                }
            }
        }
        cx.notify();
    }

    /// Types `text` into the focused field, as the platform input would.
    fn type_text(&mut self, text: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(field) = self.focused_field(window, cx) else {
            return;
        };
        let input = self.field_entity(field).clone();
        input.update(cx, |input, cx| {
            input.replace_text_in_range(None, text, window, cx);
        });
    }

    /// Subscribes to the fields: Enter in any of them is Next, a change
    /// keeps the flow's copy of the form current so the button knows when
    /// it is live, and focus brings the on-screen keyboard up and down.
    fn listen(&self, window: &mut Window, cx: &mut Context<Self>) {
        let fields: [(Field, &Entity<TextInput>); 7] = [
            (Field::Username, &self.username),
            (Field::RealName, &self.real_name),
            (Field::Password, &self.password),
            (Field::Again, &self.again),
            (Field::RootPassword, &self.root_password),
            (Field::RootAgain, &self.root_again),
            (Field::WifiPassword, &self.wifi_password),
        ];
        for (field, input) in fields {
            cx.observe(input, |this, _, cx| {
                this.read_fields(cx);
                cx.notify();
            })
            .detach();
            if field == Field::WifiPassword {
                cx.subscribe_in(input, window, |this, _, _: &Submitted, window, cx| {
                    this.submit_wifi_password(window, cx)
                })
                .detach();
            } else {
                cx.subscribe_in(input, window, |this, _, _: &Submitted, window, cx| {
                    this.next(window, cx)
                })
                .detach();
            }
            let handle = input.read(cx).focus_handle(cx);
            cx.on_focus(&handle, window, move |this, window, cx| {
                this.field_focused(field, window, cx)
            })
            .detach();
            cx.on_blur(&handle, window, move |this, window, cx| {
                this.field_blurred(field, window, cx)
            })
            .detach();
        }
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
            || self.osk.running(self.now)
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
        let old_log = self.flow.update_log.len();
        let change = self.flow.apply(event);
        let new_log = self.flow.update_log.len();
        if new_log < old_log {
            self.update_log_list.reset(new_log);
        } else if new_log > old_log {
            self.update_log_list
                .splice(old_log..old_log, new_log - old_log);
        }
        if !was_created && self.flow.account.created {
            self.created_at = Some(Instant::now());
        }
        if let Updates::Progress { done, total } = self.flow.updates
            && total > 0
        {
            let target = (done as f32 / total as f32).clamp(0.0, 1.0);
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
                self.mask_passwords(cx);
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
        self.mask_passwords(cx);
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
        // Another network starts covered, whatever the last one was.
        if self.revealed[Field::WifiPassword.index()] {
            self.revealed[Field::WifiPassword.index()] = false;
            self.wifi_password
                .update(cx, |input, cx| input.set_secret(true, cx));
        }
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
        if !matches!(self.flow.updates, Updates::Idle | Updates::Offline) {
            return;
        }
        self.flow.updates = Updates::Checking;
        self.flow.update_log.clear();
        self.update_log_list.reset(0);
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

    /// Opens or collapses the updates step's command-output box.
    pub fn toggle_update_log(&mut self, cx: &mut Context<Self>) {
        self.flow.update_log.toggle();
        if self.flow.update_log.open && !self.flow.update_log.is_empty() {
            self.update_log_list.scroll_to_end();
        }
        cx.notify();
    }

    /// Tries the update again after it failed or found no network. Also
    /// called from the update step's pre-check when it is still `Idle`.
    pub fn retry_updates(&mut self, cx: &mut Context<Self>) {
        if !matches!(
            self.flow.updates,
            Updates::Idle | Updates::Failed(_) | Updates::Offline
        ) {
            return;
        }
        self.flow.updates = Updates::Idle;
        self.start_updates(cx);
    }

    /// Chooses the language the wizard shows, and sends it to the system.
    pub fn select_language(
        &mut self,
        language: flow::Language,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let change = self.flow.choose_language(language);
        let shown = words::language_of_locale(language.locale);
        if shown != words::language() {
            words::set_language(shown);
            self.greeting.set_language(shown);
            self.set_placeholders(cx);
            window.set_window_title(words::say("Welcome").as_ref());
            cx.notify();
        }
        self.settled(change, cx);
        self.apply_language(cx);
    }

    /// Updates the fields' placeholders after the language changed.
    fn set_placeholders(&self, cx: &mut Context<Self>) {
        let set = |input: &Entity<TextInput>, placeholder: &'static str, cx: &mut Context<Self>| {
            input.update(cx, |input, cx| {
                input.set_placeholder(words::say(placeholder), cx);
            });
        };
        set(&self.username, "Username", cx);
        set(&self.real_name, "Your name", cx);
        set(&self.password, "Password", cx);
        set(&self.again, "Repeat the password", cx);
        set(&self.root_password, "Root password", cx);
        set(&self.root_again, "Repeat root password", cx);
        set(&self.wifi_password, "Password", cx);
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

fn secret(
    placeholder: impl Into<gpui::SharedString>,
    look: &Look,
    cx: &mut Context<TextInput>,
) -> TextInput {
    let mut input = TextInput::new(placeholder, look, 1, cx);
    input.set_secret(true, cx);
    input
}

/// Families for the command-output box; the first installed one wins.
const MONOSPACE: &[&str] = &[
    "JetBrains Mono",
    "JetBrainsMono Nerd Font",
    "DejaVu Sans Mono",
    "Adwaita Mono",
    "Noto Sans Mono",
    "Liberation Mono",
];

fn mono_font(window: &Window) -> SharedString {
    let names = window.text_system().all_font_names();
    MONOSPACE
        .iter()
        .find(|family| names.iter().any(|name| name == *family))
        .map(|family| SharedString::from(*family))
        .unwrap_or_else(|| SharedString::from("monospace"))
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
        if self.release_focus {
            self.release_focus = false;
            cx.defer_in(window, |view, window, cx| {
                window.focus(&view.focus, cx);
            });
        }
        if let Some(field) = self.pending_focus.take() {
            let input = self.field_entity(field).clone();
            cx.defer_in(window, move |_view, window, cx| {
                let handle = input.read(cx).focus_handle(cx);
                window.focus(&handle, cx);
            });
        }
        let viewport = window.viewport_size();
        self.osk
            .fit(f32::from(viewport.width), f32::from(viewport.height));
        self.step_enter.tick(self.now);
        self.sheet.tick(self.now);
        self.step_indicator.advance(self.now);
        self.update_progress.advance(self.now);
        let animating = self.animating();
        denial_look_gpui::motion::drive(window, animating);
        render(self, window, cx)
    }
}

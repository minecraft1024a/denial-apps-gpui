//! The Panel view: extension list, search, pages and their widgets.

mod parts;

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::PathBuf;
use std::rc::Rc;
use std::time::{Duration, Instant};

use denial_look::mobile::bottom_inset;
use denial_look::{INSET, Look, SettingsWatch, Tween, ease_out_cubic, motion};
use denial_look_gpui::input::TextInput;
use denial_look_gpui::motion::{Notice, drive};
use denial_look_gpui::{Icon, backing, icon, say, solid};
use gpui::{
    AnyElement, App, AsyncApp, Context, ElementId, Entity, FocusHandle, Focusable, Font,
    KeyboardInset, ScrollHandle, SharedString, Subscription, Task, WeakEntity, Window, actions,
    div, prelude::*, px,
};

use crate::config::{Config, Loaded};
use crate::platform::command::{execute, expand_command};
use crate::platform::extensions::{self, Discovery, Extension, Source};
use crate::platform::manifest::{Item, Manifest, Page, Widget};
use crate::platform::paths;
use crate::platform::script;
use crate::platform::values::Values;
use crate::ui::icons;
use denial_look::words::{Language, fill, tr};

actions!(panel, [Back]);

pub(super) const DETAIL_MIN_WIDTH: f32 = 480.0;
pub(super) const DETAIL_MAX_WIDTH: f32 = 960.0;
pub(super) const ROW_PAD: f32 = 16.0;
pub(super) const ROW_GAP: f32 = 14.0;
pub(super) const TILE: f32 = 33.0;
pub(super) const ICON: f32 = 22.0;
const NOTICE_DURATION: Duration = Duration::from_millis(motion::NOTICE);

/// A short message shown in a chip near the bottom of the window.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Status {
    pub text: SharedString,
    pub error: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Screen {
    Home,
    Page { extension: String, page: String },
}

impl Screen {
    pub(super) fn key(&self) -> String {
        match self {
            Screen::Home => "home".to_owned(),
            Screen::Page { extension, page } => format!("page:{extension}/{page}"),
        }
    }
}

pub(super) struct SearchHit {
    pub(super) extension_id: String,
    pub(super) page_id: String,
    pub(super) icon: Icon,
    pub(super) page_title: SharedString,
    pub(super) detail: Option<SharedString>,
}

pub(super) struct SearchGroup {
    pub(super) name: SharedString,
    pub(super) hits: Vec<SearchHit>,
}

pub(super) struct Keyboard {
    pub(super) from: f32,
    pub(super) to: f32,
    pub(super) motion: Tween,
}

impl Keyboard {
    pub(super) fn height(&self, now: Instant) -> f32 {
        denial_look::lerp(
            self.from,
            self.to,
            ease_out_cubic(self.motion.progress(now)),
        )
    }
}

pub struct Panel {
    pub(super) look: Rc<Look>,
    pub(super) font: Font,
    pub(super) focus_handle: FocusHandle,
    pub(super) config: Config,
    pub(super) values: Values,
    pub(super) values_path: PathBuf,
    pub(super) discovery: Discovery,
    pub(super) visible: Vec<usize>,
    pub(super) script_warnings: BTreeMap<String, String>,
    pub(super) script_pending: HashSet<String>,
    pub(super) script_seq: HashMap<String, u64>,
    pub(super) search: Entity<TextInput>,
    pub(super) query: String,
    pub(super) search_groups: Vec<SearchGroup>,
    pub(super) searching: bool,
    pub(super) screen: Screen,
    pub(super) wide: bool,
    pub(super) scrolls: HashMap<String, ScrollHandle>,
    pub(super) sliding: Option<ElementId>,
    pub(super) sliding_level: Option<f32>,
    /// Per-row drag state for slider-list and curve rows, keyed by item id
    /// and row index; the row follows the pointer at full resolution until
    /// release snaps it to the row's step.
    pub(super) row_drag: Option<(ElementId, usize, f32)>,
    /// Curve drag state: item id, point or row index and the dragged value.
    pub(super) curve_drag: Option<(ElementId, usize, f64)>,
    /// The point or row a curve shows as selected (last touched).
    pub(super) curve_selected: Option<(String, usize)>,
    /// One shared text input entity per text item.
    pub(super) fields: HashMap<(String, String), TextField>,
    /// Text field that held focus on the previous frame, so leaving it can
    /// commit the typed value (persist and refresh dynamic pages).
    pub(super) focused_field: Option<(String, String)>,
    pub(super) language: Language,
    pub(super) notice: Notice<Status>,
    pub(super) notice_seq: u64,
    pub(super) notice_timer: Task<()>,
    pub(super) action_task: Task<()>,
    pub(super) running_action: Option<(String, String)>,
    pub(super) keyboard: Keyboard,
    pub(super) status_top: f32,
    pub(super) _subscriptions: Vec<Subscription>,
    pub(super) _settings: Task<()>,
}

impl Focusable for Panel {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

/// A text widget's input entity and the value it last synced with the store.
pub(super) struct TextField {
    pub input: Entity<TextInput>,
    pub synced: String,
    pub max_length: usize,
}

impl Panel {
    pub fn new(
        loaded: Loaded,
        page: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let look = Look::load();
        let font = gpui::font(look.font_family(&cx.text_system().all_font_names()));
        let search = cx.new(|cx| TextInput::new(tr("Search extensions"), &look, 1, cx));
        let (values, values_warning) = Values::load();
        let discovery = extensions::discover_current();
        for warning in &discovery.warnings {
            log::warn!("panel: {warning}");
        }
        let config = loaded.config;
        let initial_status = values_warning.map(|warning| (warning, true));
        let screen = page
            .as_deref()
            .and_then(|text| {
                let (extension, page) = text.split_once('/')?;
                discovery
                    .extensions
                    .iter()
                    .find(|candidate| {
                        candidate.manifest.id == extension
                            && candidate.manifest.find_page(page).is_some()
                    })
                    .map(|_| Screen::Page {
                        extension: extension.to_owned(),
                        page: page.to_owned(),
                    })
            })
            .unwrap_or(Screen::Home);
        let (status_top, insets) =
            denial_look_gpui::under_status_bar(window, cx, |view: &mut Panel| &mut view.status_top);
        let mut subscriptions: Vec<Subscription> = insets.into_iter().collect();
        subscriptions.push(cx.observe(&search, |view: &mut Panel, _, cx| {
            view.rebuild_search(cx);
            cx.notify();
        }));
        let motion = look.tween(0);
        let mut panel = Self {
            look: Rc::new(look),
            font,
            focus_handle: cx.focus_handle(),
            config,
            values,
            values_path: paths::values_path(),
            discovery,
            visible: Vec::new(),
            script_warnings: BTreeMap::new(),
            script_pending: HashSet::new(),
            script_seq: HashMap::new(),
            search,
            query: String::new(),
            search_groups: Vec::new(),
            searching: false,
            screen,
            wide: false,
            scrolls: HashMap::new(),
            sliding: None,
            sliding_level: None,
            row_drag: None,
            curve_drag: None,
            curve_selected: None,
            fields: HashMap::new(),
            focused_field: None,
            language: crate::words::language(),
            notice: Notice::default(),
            notice_seq: 0,
            notice_timer: Task::ready(()),
            action_task: Task::ready(()),
            running_action: None,
            keyboard: Keyboard {
                from: 0.0,
                to: 0.0,
                motion,
            },
            status_top,
            _subscriptions: subscriptions,
            _settings: cx.spawn(async move |this, cx| Self::follow_settings(this, cx).await),
        };
        panel.refresh_visible();
        panel.rebuild_search(cx);
        panel.refresh_scripts(cx);
        if let Some((text, error)) = initial_status {
            panel.set_status(text, error, cx);
        }
        if window.handle_keyboard_inset() {
            panel
                ._subscriptions
                .push(cx.observe_keyboard_inset(window, |view, window, cx| {
                    view.keyboard_moved(window.keyboard_inset(), window, cx)
                }));
        }
        panel
    }

    async fn follow_settings(this: WeakEntity<Self>, cx: &mut AsyncApp) {
        let mut watch = match SettingsWatch::new() {
            Ok(watch) => watch,
            Err(error) => {
                log::info!("panel: not following Denial settings: {error}");
                return;
            }
        };
        loop {
            if watch.changed().await.is_err() {
                return;
            }
            let look = cx.background_spawn(async { Look::load() }).await;
            if this
                .update_in(cx, |view, window, cx| view.take_look(look, window, cx))
                .is_err()
            {
                return;
            }
        }
    }

    fn take_look(&mut self, look: Look, window: &mut Window, cx: &mut Context<Self>) {
        let previous = self.language;
        self.font = gpui::font(look.font_family(&cx.text_system().all_font_names()));
        self.search.update(cx, |input, cx| {
            input.restyle(&look, cx);
            input.set_placeholder(tr("Search extensions"), cx);
        });
        window.set_window_title(tr("Panel"));
        self.look = Rc::new(look);
        self.language = crate::words::language();
        if self.language != previous {
            self.rebuild_search(cx);
            self.refresh_scripts(cx);
        }
        cx.notify();
    }

    fn keyboard_moved(
        &mut self,
        inset: KeyboardInset,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let now = Instant::now();
        if inset.height == px(0.) && self.keyboard.to > 0.0 {
            window.focus(&self.focus_handle, cx);
        }
        self.keyboard = Keyboard {
            from: self.keyboard.height(now),
            to: f32::from(inset.height),
            motion: self.look.tween(inset.duration.as_millis() as u64),
        };
        cx.notify();
    }

    pub(super) fn back(&mut self, _: &Back, window: &mut Window, cx: &mut Context<Self>) {
        if self.searching {
            return self.end_search(window, cx);
        }
        if !matches!(self.screen, Screen::Home) {
            self.screen = Screen::Home;
            cx.notify();
        }
    }

    pub(super) fn end_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.searching = false;
        self.search.update(cx, |input, cx| input.clear(cx));
        window.focus(&self.focus_handle, cx);
        cx.notify();
    }

    pub(super) fn start_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.searching = true;
        window.focus(&self.search.focus_handle(cx), cx);
        cx.notify();
    }

    pub(super) fn open_page(&mut self, extension: &str, page: &str, cx: &mut Context<Self>) {
        self.screen = Screen::Page {
            extension: extension.to_owned(),
            page: page.to_owned(),
        };
        self.searching = false;
        cx.notify();
    }

    pub(super) fn set_status(
        &mut self,
        text: impl Into<SharedString>,
        error: bool,
        cx: &mut Context<Self>,
    ) {
        self.notice_seq = self.notice_seq.wrapping_add(1);
        let seq = self.notice_seq;
        self.notice.show(
            Status {
                text: text.into(),
                error,
            },
            &self.look,
        );
        self.notice_timer = cx.spawn(async move |this, cx| {
            cx.background_executor().timer(NOTICE_DURATION).await;
            let _ = this.update(cx, |view, cx| {
                if view.notice_seq == seq {
                    view.notice.dismiss(&view.look);
                    cx.notify();
                }
            });
        });
        cx.notify();
    }

    pub(super) fn configured(&self, extension: &Extension) -> bool {
        let source_ok = self.config.extensions.show_system || extension.source == Source::User;
        source_ok && !self.config.is_hidden(&extension.manifest.id)
    }

    pub(super) fn visible(&self, extension: &Extension) -> bool {
        self.configured(extension) && !extension.manifest.pages.is_empty()
    }

    pub(super) fn refresh_visible(&mut self) {
        self.visible = self
            .discovery
            .extensions
            .iter()
            .enumerate()
            .filter(|(_, extension)| self.visible(extension))
            .map(|(index, _)| index)
            .collect();
    }

    pub(super) fn visible_extensions(&self) -> impl Iterator<Item = &Extension> {
        self.visible
            .iter()
            .filter_map(|index| self.discovery.extensions.get(*index))
    }

    pub(super) fn find_extension(&self, id: &str) -> Option<&Extension> {
        self.visible_extensions()
            .find(|extension| extension.manifest.id == id)
    }

    fn script_values(&self, extension: &Extension) -> BTreeMap<String, serde_json::Value> {
        if extension.manifest.pages.is_empty() {
            self.values
                .extensions
                .get(&extension.manifest.id)
                .cloned()
                .unwrap_or_default()
        } else {
            self.values.snapshot(&extension.manifest)
        }
    }

    fn refresh_scripts(&mut self, cx: &mut Context<Self>) {
        let ids: Vec<String> = self
            .discovery
            .extensions
            .iter()
            .filter(|extension| {
                self.configured(extension)
                    && extension.manifest.dynamic
                    && extension.manifest.script.is_some()
            })
            .map(|extension| extension.manifest.id.clone())
            .collect();
        for id in ids {
            self.spawn_describe(&id, cx);
        }
    }

    fn refresh_script_after_change(&mut self, extension_id: &str, cx: &mut Context<Self>) {
        let dynamic = self.discovery.extensions.iter().any(|extension| {
            extension.manifest.id == extension_id
                && self.configured(extension)
                && extension.manifest.dynamic
                && extension.manifest.script.is_some()
        });
        if dynamic {
            self.spawn_describe(extension_id, cx);
        }
    }

    fn spawn_describe(&mut self, id: &str, cx: &mut Context<Self>) {
        let Some(extension) = self
            .discovery
            .extensions
            .iter()
            .find(|extension| extension.manifest.id == id)
            .cloned()
        else {
            return;
        };
        if !self.configured(&extension)
            || !extension.manifest.dynamic
            || extension.manifest.script.is_none()
        {
            return;
        }
        let values = self.script_values(&extension);
        let language = crate::words::language_tag();
        let seq = {
            let entry = self.script_seq.entry(id.to_owned()).or_insert(0);
            *entry = entry.wrapping_add(1);
            *entry
        };
        self.script_pending.insert(id.to_owned());
        let timeout = Duration::from_secs(self.config.scripts.timeout_seconds);
        let id = id.to_owned();
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_spawn(
                    async move { script::describe(&extension, values, language, timeout) },
                )
                .await;
            let _ = this.update(cx, |view, cx| {
                view.apply_describe_result(&id, seq, result, cx)
            });
        })
        .detach();
    }

    fn apply_describe_result(
        &mut self,
        id: &str,
        seq: u64,
        result: Result<Vec<Page>, String>,
        cx: &mut Context<Self>,
    ) {
        if self.script_seq.get(id).copied() != Some(seq) {
            return;
        }
        self.script_pending.remove(id);
        match result {
            Ok(pages) => {
                let updated = if let Some(extension) = self
                    .discovery
                    .extensions
                    .iter_mut()
                    .find(|extension| extension.manifest.id == id)
                {
                    extension.manifest.pages = pages;
                    true
                } else {
                    false
                };
                self.script_warnings.remove(id);
                if updated {
                    self.refresh_visible();
                    if let Screen::Page { extension, page } = &self.screen {
                        let exists = self.find_page(extension, page).is_some();
                        if !exists {
                            self.screen = Screen::Home;
                        }
                    }
                    self.rebuild_search(cx);
                }
            }
            Err(error) => {
                log::warn!("panel: script for {id}: {error}");
                self.script_warnings
                    .insert(id.to_owned(), format!("{id}: script: {error}"));
                self.refresh_visible();
                self.rebuild_search(cx);
            }
        }
        cx.notify();
    }

    pub(super) fn rebuild_search(&mut self, cx: &Context<Self>) {
        let query = self.search.read(cx).text().trim().to_lowercase();
        self.search_groups = if query.is_empty() {
            Vec::new()
        } else {
            self.compute_search(&query)
        };
        self.query = query;
    }

    fn compute_search(&self, query: &str) -> Vec<SearchGroup> {
        let has = |text: &str| text.to_lowercase().contains(query);
        let language = self.language;
        let mut groups = Vec::new();
        for extension in self.visible_extensions() {
            let icon = self.icon_for_extension(&extension.manifest);
            let extension_name = extension.manifest.name.resolve(language);
            let mut hits = Vec::new();
            for page in &extension.manifest.pages {
                let page_title = page.title.resolve(language);
                let page_description = page.description.as_ref().map(|text| text.resolve(language));
                let page_matches =
                    has(page_title) || page_description.is_some_and(has) || has(extension_name);
                let item = page.sections.iter().find_map(|section| {
                    let section_matches = section
                        .title
                        .as_ref()
                        .is_some_and(|title| has(title.resolve(language)));
                    section.items.iter().find_map(|item| {
                        let item_title = item.title.resolve(language);
                        let item_matches = has(item_title)
                            || item
                                .description
                                .as_ref()
                                .is_some_and(|text| has(text.resolve(language)))
                            || section_matches;
                        item_matches.then(|| item_title.to_owned())
                    })
                });
                if page_matches || item.is_some() {
                    let detail = if page_matches {
                        page_description.map(str::to_owned)
                    } else {
                        item
                    };
                    hits.push(SearchHit {
                        extension_id: extension.manifest.id.clone(),
                        page_id: page.id.clone(),
                        icon,
                        page_title: page_title.to_owned().into(),
                        detail: detail.map(SharedString::from),
                    });
                }
            }
            if !hits.is_empty() {
                groups.push(SearchGroup {
                    name: extension_name.to_owned().into(),
                    hits,
                });
            }
        }
        groups
    }

    pub(super) fn find_page(&self, extension: &str, page: &str) -> Option<(&Extension, &Page)> {
        let extension = self.find_extension(extension)?;
        let page = extension.manifest.find_page(page)?;
        Some((extension, page))
    }

    pub(super) fn current_value(&self, extension: &str, item: &Item) -> Option<serde_json::Value> {
        self.values.get(extension, item)
    }

    pub(super) fn persist_values(&mut self, cx: &mut Context<Self>) {
        if let Err(error) = self.values.save_to(&self.values_path) {
            log::warn!("panel: {error}");
            self.set_status(error, true, cx);
        }
    }

    pub(super) fn set_toggle(
        &mut self,
        extension: &str,
        item: &str,
        on: bool,
        cx: &mut Context<Self>,
    ) {
        self.values
            .set(extension, item, serde_json::Value::Bool(on));
        self.persist_values(cx);
        self.refresh_script_after_change(extension, cx);
        cx.notify();
    }

    pub(super) fn set_choice(
        &mut self,
        extension: &str,
        item: &str,
        value: &str,
        cx: &mut Context<Self>,
    ) {
        self.values
            .set(extension, item, serde_json::Value::String(value.to_owned()));
        self.persist_values(cx);
        self.refresh_script_after_change(extension, cx);
        cx.notify();
    }

    pub(super) fn set_slider(
        &mut self,
        extension: &str,
        item: &str,
        value: f64,
        done: bool,
        cx: &mut Context<Self>,
    ) {
        self.values
            .set(extension, item, serde_json::Value::from(value));
        if done {
            self.persist_values(cx);
            self.refresh_script_after_change(extension, cx);
        }
        cx.notify();
    }

    /// Stores one row's value of a `slider-list` (or a curve's rows): the
    /// object is merged into the stored value so other rows keep their
    /// values. `done` commits, persists and refreshes dynamic pages.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn set_row_value(
        &mut self,
        extension: &str,
        item: &Item,
        row: &str,
        value: f64,
        done: bool,
        cx: &mut Context<Self>,
    ) {
        let current = self.values.get(extension, item);
        let mut object = current
            .and_then(|value| match value {
                serde_json::Value::Object(map) => Some(map),
                _ => None,
            })
            .unwrap_or_default();
        object.insert(row.to_owned(), serde_json::Value::from(value));
        self.values
            .set(extension, &item.id, serde_json::Value::Object(object));
        if done {
            self.persist_values(cx);
            self.refresh_script_after_change(extension, cx);
        }
        cx.notify();
    }

    /// Stores one entry of a curve's number list, or the whole list.
    pub(super) fn set_curve_entry(
        &mut self,
        extension: &str,
        item: &Item,
        index: usize,
        value: f64,
        done: bool,
        cx: &mut Context<Self>,
    ) {
        let mut values: Vec<serde_json::Value> = self
            .values
            .get(extension, item)
            .and_then(|value| match value {
                serde_json::Value::Array(values) => Some(values),
                _ => None,
            })
            .unwrap_or_default();
        if index >= values.len() {
            return;
        }
        values[index] = serde_json::Value::from(value);
        self.values
            .set(extension, &item.id, serde_json::Value::Array(values));
        if done {
            self.persist_values(cx);
            self.refresh_script_after_change(extension, cx);
        }
        cx.notify();
    }

    /// Stores a `text` value as typed. Only commits, persists and refreshes
    /// the script on blur/enter (`done`), so dragging a slider in the same
    /// dynamic page does not re-describe on every key.
    pub(super) fn set_text(
        &mut self,
        extension: &str,
        item: &str,
        value: String,
        done: bool,
        cx: &mut Context<Self>,
    ) {
        self.values
            .set(extension, item, serde_json::Value::String(value));
        if done {
            self.persist_values(cx);
            self.refresh_script_after_change(extension, cx);
        }
        cx.notify();
    }

    pub(super) fn run_action(&mut self, extension: &str, item: &str, cx: &mut Context<Self>) {
        if self.running_action.is_some() {
            self.set_status(tr("An action is already running"), true, cx);
            return;
        }
        let Some(ext) = self.find_extension(extension).cloned() else {
            return;
        };
        let Some(found) = ext.manifest.find_item(item) else {
            return;
        };
        let Widget::Action { command, handler } = &found.widget else {
            return;
        };
        let title = found.title.resolve(self.language).to_owned();
        let item_id = found.id.clone();
        let key = (ext.manifest.id.clone(), found.id.clone());
        if let Some(command) = command {
            let (program, args) = match expand_command(command, &ext, &self.values, &found.id) {
                Ok(expanded) => expanded,
                Err(error) => {
                    self.set_status(error, true, cx);
                    return;
                }
            };
            let timeout = Duration::from_secs(self.config.actions.timeout_seconds);
            self.running_action = Some(key.clone());
            self.set_status(fill("Running {title}…", &[("title", &title)]), false, cx);
            self.action_task = cx.spawn(async move |this, cx| {
                let result = cx
                    .background_spawn(async move { execute(&program, &args, timeout) })
                    .await;
                let _ = this.update(cx, |view, cx| {
                    if view.running_action.as_ref() == Some(&key) {
                        view.running_action = None;
                    }
                    match result {
                        Ok(()) => view.set_status(
                            fill("{title} finished", &[("title", &title)]),
                            false,
                            cx,
                        ),
                        Err(error) => view.set_status(error, true, cx),
                    }
                    cx.notify();
                });
            });
            cx.notify();
            return;
        }
        let Some(handler) = handler.clone() else {
            return;
        };
        let values = self.script_values(&ext);
        let language = crate::words::language_tag();
        let timeout = Duration::from_secs(self.config.actions.timeout_seconds);
        let script_timeout = Duration::from_secs(self.config.scripts.timeout_seconds);
        let dynamic = ext.manifest.dynamic;
        let seq = {
            let entry = self.script_seq.entry(ext.manifest.id.clone()).or_insert(0);
            *entry = entry.wrapping_add(1);
            *entry
        };
        self.script_pending.remove(&ext.manifest.id);
        self.running_action = Some(key.clone());
        self.set_status(fill("Running {title}…", &[("title", &title)]), false, cx);
        self.action_task = cx.spawn(async move |this, cx| {
            let (outcome, updates, described) = cx
                .background_spawn(async move {
                    let result =
                        script::action(&ext, &handler, &item_id, values.clone(), language, timeout);
                    let mut next_values = values;
                    let (outcome, updates) = match result {
                        Ok(action) => {
                            for (id, value) in &action.values {
                                next_values.insert(id.clone(), value.clone());
                            }
                            (Ok(action.message), action.values)
                        }
                        Err(error) => (Err(error), BTreeMap::new()),
                    };
                    let described = if dynamic && outcome.is_ok() {
                        Some(script::describe(
                            &ext,
                            next_values,
                            language,
                            script_timeout,
                        ))
                    } else {
                        None
                    };
                    (outcome, updates, described)
                })
                .await;
            let _ = this.update(cx, |view, cx| {
                if view.running_action.as_ref() == Some(&key) {
                    view.running_action = None;
                }
                let extension_id = key.0.clone();
                if !updates.is_empty() {
                    for (id, value) in &updates {
                        view.values.set(&extension_id, id, value.clone());
                    }
                    view.persist_values(cx);
                }
                match outcome {
                    Ok(message) => {
                        let text = message
                            .unwrap_or_else(|| fill("{title} finished", &[("title", &title)]));
                        view.set_status(text, false, cx);
                    }
                    Err(error) => {
                        view.set_status(error, true, cx);
                    }
                }
                if let Some(result) = described {
                    view.apply_describe_result(&extension_id, seq, result, cx);
                }
                cx.notify();
            });
        });
        cx.notify();
    }

    pub(super) fn scroll(&mut self, key: &str) -> ScrollHandle {
        self.scrolls.entry(key.to_owned()).or_default().clone()
    }

    pub(super) fn icon_for_extension(&self, manifest: &Manifest) -> Icon {
        icons::resolve(manifest.icon.as_deref())
    }
}

impl Render for Panel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let now = Instant::now();
        self.notice.tick(now);
        drive(
            window,
            self.keyboard.motion.running(now) || self.notice.running(now),
        );
        let viewport = window.viewport_size();
        let width = f32::from(viewport.width);
        let sidebar = self.config.ui.sidebar_width as f32;
        self.wide = width >= sidebar + DETAIL_MIN_WIDTH;
        let root = div()
            .size_full()
            .relative()
            .key_context("Panel")
            .track_focus(&self.focus_handle)
            .on_action(cx.listener(Self::back))
            .bg(backing(&self.look))
            .font(self.font.clone())
            .text_color(solid(self.look.palette.foreground));
        self.prepare_text_fields(window, cx);
        let content: AnyElement = if self.wide {
            self.wide_layout(width, now, cx).into_any_element()
        } else {
            self.narrow_layout(now, cx).into_any_element()
        };
        let notice = self.notice.value().map(|status| {
            let p = self.notice.progress(now);
            let dy = self.notice.offset(now);
            let ink = if status.error {
                self.look.palette.error
            } else {
                self.look.palette.foreground
            };
            let glyph = if status.error {
                Icon::Alert
            } else {
                Icon::Info
            };
            let keyboard = self.keyboard.height(now);
            div()
                .absolute()
                .left(px(INSET))
                .right(px(INSET))
                .bottom(px((bottom_inset(keyboard) + 8.0 - dy).max(0.0)))
                .opacity(p)
                .flex()
                .justify_center()
                .child(
                    denial_look_gpui::chip(&self.look)
                        .max_w(px(640.))
                        .px(px(14.))
                        .py(px(7.))
                        .text_size(px(13.))
                        .text_color(solid(ink))
                        .child(icon(glyph, px(15.), solid(ink)))
                        .child(say(status.text.clone())),
                )
        });
        root.child(content).children(notice)
    }
}

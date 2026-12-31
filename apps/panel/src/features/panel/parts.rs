//! Drawing pieces for the Panel view: layout, rows, controls and the top
//! group, following the Denial Settings visual language.

use std::rc::Rc;
use std::time::Instant;

use denial_look::mobile::{
    CONTENT_EDGE, GROUP_HEIGHT, ISLAND_GAP, TOUCH, content_bottom, content_top,
};
use denial_look::words::tr;
use denial_look::{HOVER_FILL, INSET, PRESSED_FILL, lerp_rgb, nested_radius};
use denial_look_gpui::input::{TextInput, press_anywhere};
use denial_look_gpui::{
    Icon, chip, color, control_fill, control_radius, glass_group, icon, island, motion, say, solid,
};
use gpui::{
    AnyElement, ClickEvent, Context, DispatchPhase, Div, ElementId, FontWeight, HitboxBehavior,
    MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, SharedString, Stateful,
    TouchDragEvent, TouchPhase, Window, canvas, div, prelude::*, px, relative,
};

use super::{DETAIL_MAX_WIDTH, ICON, Panel, ROW_GAP, ROW_PAD, Screen, SearchHit, TILE};
use crate::platform::extensions::Extension;
use crate::platform::manifest::{Item, Page, Widget};

const SEGMENT_GAP: f32 = 3.0;
const HOME_TILE: f32 = 40.0;
const BAR: f32 = 26.0;
const HANDLE: f32 = 3.0;
const HANDLE_PAD: f32 = 6.0;
const HANDLE_GAP: f32 = 2.0;

pub(super) type OnSlide = Rc<dyn Fn(&mut Panel, f32, bool, &mut Context<Panel>)>;
pub(super) type OnPick = Rc<dyn Fn(&mut Panel, usize, &mut Context<Panel>)>;

impl Panel {
    pub(super) fn wide_layout(&mut self, _width: f32, now: Instant, cx: &mut Context<Self>) -> Div {
        let sidebar_width = self.config.ui.sidebar_width as f32;
        let keyboard = self.keyboard.height(now);
        let bottom = INSET + keyboard;
        let home_scroll = self.scroll("home");
        let selected: Option<(String, String)> = match &self.screen {
            Screen::Page { extension, page } => Some((extension.clone(), page.clone())),
            Screen::Home => None,
        };
        let home = self.home_islands(
            selected
                .as_ref()
                .map(|(extension, page)| (extension.as_str(), page.as_str())),
            false,
            cx,
        );
        let sidebar = div()
            .w(px(sidebar_width))
            .flex_none()
            .h_full()
            .flex()
            .flex_col()
            .overflow_hidden()
            .child(
                div()
                    .flex_none()
                    .h(px(GROUP_HEIGHT))
                    .px(px(INSET))
                    .child(self.wide_sidebar_top(cx)),
            )
            .child(
                div()
                    .cull_offscreen()
                    .id("sidebar-scroll")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .track_scroll(&home_scroll)
                    .flex()
                    .flex_col()
                    .gap(px(INSET))
                    .px(px(INSET))
                    .pt(px(INSET))
                    .pb(px(bottom))
                    .children(home),
            );
        let detail = div()
            .id("panel-detail")
            .flex_1()
            .min_w_0()
            .h_full()
            .relative()
            .overflow_hidden();
        let detail = match &self.screen {
            Screen::Home => {
                if self.query.is_empty() && self.visible.is_empty() {
                    detail
                        .flex()
                        .items_center()
                        .justify_center()
                        .p(px(INSET))
                        .child(div().w_full().max_w(px(560.)).child(self.empty_state()))
                } else {
                    detail.child(
                        div()
                            .p(px(INSET))
                            .child(self.notice_row(tr("Select a page"))),
                    )
                }
            }
            Screen::Page { extension, page } => {
                let content = self
                    .find_page(extension, page)
                    .map(|(extension, page)| self.page_islands(extension, page, cx))
                    .unwrap_or_else(|| {
                        vec![
                            self.notice_row(tr("This page is no longer installed"))
                                .into_any_element(),
                        ]
                    });
                let key = self.screen.key();
                let scroll = self.scroll(&key);
                let pane = div()
                    .cull_offscreen()
                    .id("page-scroll")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .track_scroll(&scroll)
                    .flex()
                    .flex_col()
                    .gap(px(INSET))
                    .px(px(INSET))
                    .pt(px(INSET))
                    .pb(px(bottom))
                    .child(
                        div()
                            .w_full()
                            .max_w(px(DETAIL_MAX_WIDTH))
                            .mx_auto()
                            .flex()
                            .flex_col()
                            .gap(px(INSET))
                            .children(content),
                    );
                detail.child(div().size_full().flex().flex_col().child(pane))
            }
        };
        div()
            .size_full()
            .pt(px(self.status_top))
            .flex()
            .child(sidebar)
            .child(detail)
    }

    pub(super) fn narrow_layout(&mut self, now: Instant, cx: &mut Context<Self>) -> Div {
        let keyboard = self.keyboard.height(now);
        let key = self.screen.key();
        let scroll = self.scroll(&key);
        let content: Vec<AnyElement> = match &self.screen {
            Screen::Home => self.home_islands(None, true, cx),
            Screen::Page { extension, page } => self
                .find_page(extension, page)
                .map(|(extension, page)| self.page_islands(extension, page, cx))
                .unwrap_or_else(|| {
                    vec![
                        self.notice_row(tr("This page is no longer installed"))
                            .into_any_element(),
                    ]
                }),
        };
        let empty_home =
            matches!(self.screen, Screen::Home) && self.query.is_empty() && self.visible.is_empty();
        let layer = if empty_home {
            div()
                .absolute()
                .top(px(self.status_top + INSET))
                .left_0()
                .right_0()
                .bottom_0()
                .flex()
                .items_center()
                .justify_center()
                .px(px(CONTENT_EDGE))
                .pb(px(content_bottom(keyboard, 0.0, 0.0)))
                .child(div().w_full().max_w(px(560.)).child(self.empty_state()))
        } else {
            let pane = div()
                .cull_offscreen()
                .id("narrow-scroll")
                .size_full()
                .overflow_y_scroll()
                .track_scroll(&scroll)
                .px(px(CONTENT_EDGE))
                .pt(px(content_top()))
                .pb(px(content_bottom(keyboard, 0.0, 0.0)))
                .flex()
                .flex_col()
                .gap(px(ISLAND_GAP))
                .children(content);
            div()
                .absolute()
                .top(px(self.status_top + INSET))
                .left_0()
                .right_0()
                .bottom_0()
                .child(pane)
        };
        let top = div()
            .absolute()
            .top(px(self.status_top + INSET))
            .left(px(INSET))
            .right(px(INSET))
            .h(px(GROUP_HEIGHT))
            .child(
                glass_group(&self.look)
                    .size_full()
                    .child(self.narrow_top(now, cx)),
            );
        div().size_full().relative().child(layer).child(top)
    }

    fn wide_sidebar_top(&self, cx: &mut Context<Self>) -> Div {
        let typed = !self.query.is_empty();
        let field = self
            .field(
                icon(Icon::Search, px(ICON), solid(self.look.palette.secondary)),
                &self.search,
            )
            .h(px(40.));
        self.top_row().px_0().child(field).children(typed.then(|| {
            self.icon_button("end-search", Icon::Close, true, cx, |this, window, cx| {
                this.end_search(window, cx)
            })
        }))
    }

    fn narrow_top(&self, _now: Instant, cx: &mut Context<Self>) -> Div {
        match &self.screen {
            Screen::Home => {
                if self.searching {
                    return self
                        .top_row()
                        .child(self.field(
                            icon(Icon::Search, px(ICON), solid(self.look.palette.secondary)),
                            &self.search,
                        ))
                        .child(self.icon_button(
                            "end-search",
                            Icon::Close,
                            true,
                            cx,
                            |this, window, cx| this.end_search(window, cx),
                        ));
                }
                self.top_row()
                    .pl(px(17.))
                    .child(self.title(tr("Panel")))
                    .child(self.icon_button(
                        "search",
                        Icon::Search,
                        true,
                        cx,
                        |this, window, cx| this.start_search(window, cx),
                    ))
            }
            Screen::Page { extension, page } => {
                let language = crate::words::language();
                let title: SharedString = self
                    .find_page(extension, page)
                    .map(|(_, page)| page.title.resolve(language).into())
                    .unwrap_or_else(|| tr("Panel").into());
                self.top_row()
                    .child(
                        self.icon_button("back", Icon::Back, true, cx, |this, window, cx| {
                            this.back(&super::Back, window, cx)
                        }),
                    )
                    .child(self.title(title))
            }
        }
    }

    fn home_islands(
        &self,
        selected: Option<(&str, &str)>,
        show_empty: bool,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        if !self.query.is_empty() {
            return self.found(selected, cx);
        }
        if self.visible.is_empty() {
            return if show_empty {
                vec![self.empty_state()]
            } else {
                Vec::new()
            };
        }
        let mut parts = Vec::new();
        for extension in self.visible_extensions() {
            let count = extension.manifest.pages.len();
            let rows: Vec<AnyElement> = extension
                .manifest
                .pages
                .iter()
                .enumerate()
                .map(|(index, page)| {
                    self.page_row(
                        extension,
                        page,
                        index == 0,
                        index + 1 == count,
                        selected,
                        cx,
                    )
                })
                .collect();
            let name = extension.manifest.name.resolve(crate::words::language());
            let label: SharedString =
                match (&extension.manifest.version, self.config.ui.show_versions) {
                    (Some(version), true) => format!("{name} · {version}").into(),
                    _ => name.to_owned().into(),
                };
            parts.push(self.group(label, rows));
        }
        if !self.discovery.warnings.is_empty() || !self.script_warnings.is_empty() {
            parts.push(self.warnings_island());
        }
        parts
    }

    fn found(&self, selected: Option<(&str, &str)>, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let mut parts = Vec::new();
        for group in &self.search_groups {
            let count = group.hits.len();
            let rows: Vec<AnyElement> = group
                .hits
                .iter()
                .enumerate()
                .map(|(index, hit)| {
                    self.search_row(hit, index == 0, index + 1 == count, selected, cx)
                })
                .collect();
            parts.push(self.group(group.name.clone(), rows));
        }
        if parts.is_empty() {
            return vec![self.notice_row(tr("Nothing found")).into_any_element()];
        }
        parts
    }

    fn search_row(
        &self,
        hit: &SearchHit,
        first: bool,
        last: bool,
        selected: Option<(&str, &str)>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let is_selected = selected == Some((hit.extension_id.as_str(), hit.page_id.as_str()));
        let row = self
            .nav_row(
                ElementId::Name(format!("page-{}-{}", hit.extension_id, hit.page_id).into()),
                hit.icon,
                hit.page_title.clone(),
                hit.detail.clone(),
                (first, last),
            )
            .when(is_selected && self.wide, |row| {
                row.bg(control_fill(&self.look))
            });
        let extension_id = hit.extension_id.clone();
        let page_id = hit.page_id.clone();
        let row = self.tappable(row, cx, move |this, _, cx| {
            this.open_page(&extension_id, &page_id, cx)
        });
        let row = if is_selected { row } else { self.hovered(row) };
        row.into_any_element()
    }

    fn page_row(
        &self,
        extension: &Extension,
        page: &Page,
        first: bool,
        last: bool,
        selected: Option<(&str, &str)>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        self.page_row_with_detail(
            extension,
            page,
            page.description
                .as_ref()
                .map(|text| SharedString::from(text.resolve(crate::words::language()))),
            first,
            last,
            selected,
            cx,
        )
    }

    #[expect(clippy::too_many_arguments)]
    fn page_row_with_detail(
        &self,
        extension: &Extension,
        page: &Page,
        detail: Option<SharedString>,
        first: bool,
        last: bool,
        selected: Option<(&str, &str)>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let is_selected = selected == Some((extension.manifest.id.as_str(), page.id.as_str()));
        let row = self
            .nav_row(
                ElementId::Name(format!("page-{}-{}", extension.manifest.id, page.id).into()),
                self.icon_for_extension(&extension.manifest),
                page.title.resolve(crate::words::language()),
                detail,
                (first, last),
            )
            .when(is_selected && self.wide, |row| {
                row.bg(control_fill(&self.look))
            });
        let extension_id = extension.manifest.id.clone();
        let page_id = page.id.clone();
        let row = self.tappable(row, cx, move |this, _, cx| {
            this.open_page(&extension_id, &page_id, cx)
        });
        let row = if is_selected { row } else { self.hovered(row) };
        row.into_any_element()
    }

    fn group(&self, label: impl Into<SharedString>, rows: Vec<AnyElement>) -> AnyElement {
        let indent = self.nav_side() + self.home_tile() + ROW_GAP;
        if self.wide {
            let body =
                rows.into_iter()
                    .enumerate()
                    .fold(island(&self.look), |holder, (index, row)| {
                        holder
                            .when(index > 0, |holder| holder.child(self.separator(indent)))
                            .child(row)
                    });
            div()
                .flex()
                .flex_col()
                .gap(px(INSET))
                .child(self.chip_row(label).pl(px(self.nav_side())))
                .child(body)
                .into_any_element()
        } else {
            let holder = self.labelled(label);
            rows.into_iter()
                .enumerate()
                .fold(holder, |holder, (index, row)| {
                    holder
                        .when(index > 0, |holder| holder.child(self.separator(indent)))
                        .child(row)
                })
                .into_any_element()
        }
    }

    fn empty_state(&self) -> AnyElement {
        let (title, body) = if !self.script_pending.is_empty() {
            (
                tr("Loading extensions…"),
                tr("Running installed extension scripts to load their pages."),
            )
        } else if self.discovery.extensions.is_empty() {
            (
                tr("No extensions installed"),
                tr(
                    "Panel has no pages of its own. Install a .deb or .pkg.tar.zst extension package with your package manager to add pages here.",
                ),
            )
        } else if self
            .discovery
            .extensions
            .iter()
            .any(|extension| self.configured(extension) && extension.manifest.pages.is_empty())
        {
            (
                tr("Extensions could not be loaded"),
                tr("An installed extension script failed; check the warnings below."),
            )
        } else {
            (
                tr("No extensions visible"),
                tr("Every installed extension is hidden by the current configuration."),
            )
        };
        island(&self.look)
            .w_full()
            .flex()
            .flex_col()
            .items_center()
            .gap(px(10.))
            .px(px(24.))
            .py(px(28.))
            .child(icon(Icon::Extension, px(42.), solid(self.look.accent)))
            .child(
                div()
                    .text_size(px(18.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(say(title)),
            )
            .child(
                div()
                    .max_w(px(420.))
                    .text_align(gpui::TextAlign::Center)
                    .text_size(px(14.))
                    .text_color(solid(self.look.palette.secondary))
                    .child(say(body)),
            )
            .into_any_element()
    }

    fn warnings_island(&self) -> AnyElement {
        island(&self.look)
            .px(px(ROW_PAD))
            .py(px(12.))
            .flex()
            .flex_col()
            .gap(px(4.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(icon(Icon::Alert, px(18.), solid(self.look.palette.error)))
                    .child(
                        div()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(say(tr("Some extensions could not be loaded"))),
                    ),
            )
            .children(
                self.discovery
                    .warnings
                    .iter()
                    .cloned()
                    .chain(self.script_warnings.values().cloned())
                    .map(|warning| {
                        div()
                            .text_size(px(13.))
                            .text_color(solid(self.look.palette.secondary))
                            .child(say(warning))
                    }),
            )
            .into_any_element()
    }

    fn page_islands(
        &self,
        extension: &Extension,
        page: &Page,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let mut parts = Vec::new();
        parts.push(self.extension_card(extension, page).into_any_element());
        for section in &page.sections {
            let count = section.items.len();
            let rows: Vec<AnyElement> = section
                .items
                .iter()
                .enumerate()
                .map(|(index, item)| {
                    self.item_row(extension, item, index == 0, index + 1 == count, true, cx)
                })
                .collect();
            let body =
                rows.into_iter()
                    .enumerate()
                    .fold(island(&self.look), |holder, (index, row)| {
                        holder
                            .when(index > 0, |holder| holder.child(self.separator(0.)))
                            .child(row)
                    });
            let language = crate::words::language();
            parts.push(match &section.title {
                Some(title) => div()
                    .flex()
                    .flex_col()
                    .gap(px(INSET))
                    .child(self.chip_row(title.resolve(language)))
                    .child(body)
                    .into_any_element(),
                None => body.into_any_element(),
            });
        }
        parts
    }

    fn extension_card(&self, extension: &Extension, page: &Page) -> Div {
        let mut chips = div().flex().items_center().gap(px(6.));
        if let Some(version) = &extension.manifest.version
            && self.config.ui.show_versions
        {
            chips = chips.child(chip(&self.look).child(say(version.clone())));
        }
        let source = match extension.source {
            crate::platform::extensions::Source::User => tr("Installed"),
            crate::platform::extensions::Source::System => tr("System"),
        };
        chips = chips.child(chip(&self.look).child(say(source)));
        let language = crate::words::language();
        let description = page
            .description
            .as_ref()
            .or(extension.manifest.description.as_ref())
            .map(|text| SharedString::from(text.resolve(language)));
        island(&self.look)
            .px(px(ROW_PAD))
            .py(px(14.))
            .flex()
            .flex_col()
            .gap(px(6.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .child(icon(
                        self.icon_for_extension(&extension.manifest),
                        px(22.),
                        solid(self.look.accent),
                    ))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_size(px(16.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(say(extension.manifest.name.resolve(language))),
                    )
                    .child(chips),
            )
            .children(description.map(|text| {
                div()
                    .text_size(px(14.))
                    .text_color(solid(self.look.palette.secondary))
                    .child(say(text))
            }))
    }

    fn item_row(
        &self,
        extension: &Extension,
        item: &Item,
        first: bool,
        last: bool,
        live: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let extension_id = extension.manifest.id.clone();
        let item_id = item.id.clone();
        let key = ElementId::Name(format!("{extension_id}/{item_id}").into());
        let language = crate::words::language();
        let title: SharedString = item.title.resolve(language).into();
        let detail: Option<SharedString> = item
            .description
            .as_ref()
            .map(|text| SharedString::from(text.resolve(language)));
        match &item.widget {
            Widget::Toggle { .. } => {
                let on = self
                    .current_value(&extension_id, item)
                    .and_then(|value| value.as_bool())
                    .unwrap_or(false);
                let row = self.frame(key, (first, last)).child(
                    self.line(Some(Icon::Settings), title, detail)
                        .child(self.toggle(on)),
                );
                let ext = extension_id.clone();
                let id = item_id.clone();
                self.live(row, live, cx, move |this, _, cx| {
                    this.set_toggle(&ext, &id, !on, cx)
                })
                .into_any_element()
            }
            Widget::Choice { options, .. } => {
                let current = self
                    .current_value(&extension_id, item)
                    .and_then(|value| value.as_str().map(str::to_owned))
                    .unwrap_or_default();
                let labels: Vec<SharedString> = options
                    .iter()
                    .map(|option| option.label.resolve(language).into())
                    .collect();
                let values: Vec<String> =
                    options.iter().map(|option| option.value.clone()).collect();
                let picked = options
                    .iter()
                    .position(|option| option.value == current)
                    .unwrap_or(0);
                let ext = extension_id.clone();
                let id = item_id.clone();
                let pick: OnPick = Rc::new(move |this, index, cx| {
                    if let Some(value) = values.get(index) {
                        this.set_choice(&ext, &id, value, cx);
                    }
                });
                let row = self
                    .frame(key, (first, last))
                    .flex()
                    .flex_col()
                    .gap(px(10.))
                    .child(self.line(Some(Icon::List), title, detail))
                    .child(self.segmented(
                        &format!("seg-{extension_id}-{item_id}"),
                        &labels,
                        picked,
                        live,
                        cx,
                        pick,
                    ));
                row.into_any_element()
            }
            Widget::Slider { min, max, step, .. } => {
                let value = self
                    .current_value(&extension_id, item)
                    .and_then(|value| value.as_f64())
                    .unwrap_or(*min);
                let stored_level = (((value - min) / (max - min)) as f32).clamp(0.0, 1.0);
                // While the pointer is held, the handle follows it at full
                // resolution; the committed value still snaps to `step`.
                let dragging = self.sliding.as_ref() == Some(&key);
                let level = if dragging {
                    self.sliding_level.unwrap_or(stored_level)
                } else {
                    stored_level
                };
                let raw = min + (max - min) * f64::from(level);
                let snapped = (min + ((raw - min) / step).round() * step).clamp(*min, *max);
                let shown: SharedString = item
                    .value_text(&serde_json::Value::from(snapped), language)
                    .unwrap_or_default()
                    .into();
                let (min, max, step) = (*min, *max, *step);
                let ext = extension_id.clone();
                let id = item_id.clone();
                let slide: OnSlide = Rc::new(move |this, level, done, cx| {
                    let level = level.clamp(0.0, 1.0);
                    if done {
                        this.sliding_level = None;
                        let raw = min + (max - min) * f64::from(level);
                        let stepped = (min + ((raw - min) / step).round() * step).clamp(min, max);
                        this.set_slider(&ext, &id, stepped, true, cx);
                    } else {
                        this.sliding_level = Some(level);
                        cx.notify();
                    }
                });
                self.slider_row(
                    key,
                    Some(Icon::Sort),
                    title,
                    detail,
                    shown,
                    level,
                    live,
                    (first, last),
                    cx,
                    slide,
                )
                .into_any_element()
            }
            Widget::Action { .. } => {
                let busy = self
                    .running_action
                    .as_ref()
                    .is_some_and(|(ext, id)| *ext == extension_id && *id == item_id);
                let row = self
                    .frame(key, (first, last))
                    .child(self.line(Some(Icon::Send), title, detail).child(icon(
                        Icon::Chevron,
                        px(20.),
                        solid(self.look.palette.secondary),
                    )))
                    .text_color(solid(self.look.accent_text))
                    .font_weight(FontWeight::SEMIBOLD);
                let ext = extension_id.clone();
                let id = item_id.clone();
                let row = self.live(row, live && !busy, cx, move |this, _, cx| {
                    this.run_action(&ext, &id, cx)
                });
                if busy {
                    row.opacity(0.5).into_any_element()
                } else {
                    row.into_any_element()
                }
            }
            Widget::Info { .. } => {
                let value: SharedString = item
                    .value_text(&serde_json::Value::Null, language)
                    .unwrap_or_default()
                    .into();
                self.frame(key, (first, last))
                    .child(
                        self.line(Some(Icon::Info), title, detail).child(
                            div()
                                .flex_none()
                                .max_w(relative(0.5))
                                .text_color(solid(self.look.palette.secondary))
                                .child(say(value)),
                        ),
                    )
                    .into_any_element()
            }
        }
    }

    fn frame(&self, key: ElementId, (first, last): (bool, bool)) -> Stateful<Div> {
        let radius = px(self.look.group_radius());
        div()
            .id(key)
            .px(px(ROW_PAD))
            .py(px(12.))
            .when(first, |row| row.rounded_t(radius))
            .when(last, |row| row.rounded_b(radius))
    }

    fn line(
        &self,
        glyph: Option<Icon>,
        title: impl Into<SharedString>,
        detail: Option<SharedString>,
    ) -> Div {
        div()
            .flex()
            .items_center()
            .gap(px(ROW_GAP))
            .children(glyph.map(|glyph| self.tile(glyph, TILE)))
            .child(self.text_column(title, detail))
    }

    fn text_column(&self, title: impl Into<SharedString>, detail: Option<SharedString>) -> Div {
        div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .gap(px(2.))
            .child(say(title))
            .children(detail.map(|detail| {
                div()
                    .text_size(px(14.))
                    .text_color(solid(self.look.palette.secondary))
                    .child(say(detail))
            }))
    }

    fn tile(&self, glyph: Icon, size: f32) -> Div {
        div()
            .flex_none()
            .size(px(size))
            .flex()
            .items_center()
            .justify_center()
            .rounded(control_radius(&self.look))
            .bg(control_fill(&self.look))
            .child(icon(
                glyph,
                px(size * 0.58),
                solid(self.look.palette.foreground),
            ))
    }

    fn nav_row(
        &self,
        id: impl Into<ElementId>,
        glyph: Icon,
        title: impl Into<SharedString>,
        detail: Option<SharedString>,
        (first, last): (bool, bool),
    ) -> Stateful<Div> {
        let radius = px(self.look.group_radius());
        let side = self.nav_side();
        let (pad, least) = if self.wide {
            (4.0, self.home_tile() + 2.0 * side)
        } else {
            (12.0, 0.0)
        };
        div()
            .id(id)
            .flex()
            .items_center()
            .gap(px(ROW_GAP))
            .px(px(side))
            .py(px(pad))
            .min_h(px(least))
            .when(first, |row| row.rounded_t(radius))
            .when(last, |row| row.rounded_b(radius))
            .child(self.tile(glyph, self.home_tile()))
            .child(self.text_column(title, detail))
    }

    fn nav_side(&self) -> f32 {
        if self.wide { 12.0 } else { ROW_PAD }
    }

    fn home_tile(&self) -> f32 {
        if self.wide { TILE } else { HOME_TILE }
    }

    fn toggle(&self, on: bool) -> Div {
        const WIDTH: f32 = 45.;
        const KNOB: f32 = 20.;
        const PAD: f32 = 3.;
        let rest = control_fill(&self.look);
        let accent = solid(self.look.accent);
        let (off_knob, on_knob) = (self.look.palette.secondary, self.look.on_accent);
        let toggle = motion::eased("toggle", &self.look, on, move |at| {
            div()
                .relative()
                .w(px(WIDTH))
                .h(px(KNOB + 2. * PAD))
                .rounded_full()
                .bg(rest)
                .child(
                    div()
                        .absolute()
                        .top_0()
                        .left_0()
                        .size_full()
                        .rounded_full()
                        .bg(accent)
                        .opacity(at),
                )
                .child(
                    div()
                        .absolute()
                        .top(px(PAD))
                        .left(px(PAD + (WIDTH - KNOB - 2. * PAD) * at))
                        .size(px(KNOB))
                        .rounded_full()
                        .bg(solid(lerp_rgb(off_knob, on_knob, at))),
                )
        });
        div().flex_none().child(toggle)
    }

    #[expect(clippy::too_many_arguments)]
    fn slider_row(
        &self,
        key: ElementId,
        glyph: Option<Icon>,
        title: impl Into<SharedString>,
        detail: Option<SharedString>,
        shown: SharedString,
        level: f32,
        live: bool,
        ends: (bool, bool),
        cx: &mut Context<Self>,
        slide: OnSlide,
    ) -> Stateful<Div> {
        self.frame(key.clone(), ends)
            .flex()
            .flex_col()
            .gap(px(4.))
            .child(
                self.line(glyph, title, detail).child(
                    div()
                        .flex_none()
                        .text_color(solid(self.look.palette.secondary))
                        .child(say(shown)),
                ),
            )
            .child(self.slider(key, level, live, cx, slide))
    }

    fn slider(
        &self,
        key: ElementId,
        level: f32,
        live: bool,
        cx: &mut Context<Self>,
        slide: OnSlide,
    ) -> Div {
        let level = level.clamp(0.0, 1.0);
        let radius = control_radius(&self.look);
        let top = px((TOUCH - BAR) / 2.);
        let bar = div()
            .absolute()
            .left_0()
            .right_0()
            .top(top)
            .h(px(BAR))
            .rounded(radius)
            .bg(control_fill(&self.look));
        let travel = div()
            .absolute()
            .top(top)
            .h(px(BAR))
            .left(px(HANDLE_PAD))
            .right(px(HANDLE_PAD))
            .child(
                div()
                    .absolute()
                    .top_0()
                    .bottom_0()
                    .left_0()
                    .w(relative(level))
                    .child(
                        div()
                            .absolute()
                            .top_0()
                            .bottom_0()
                            .left(-px(HANDLE_PAD))
                            .right(px(HANDLE / 2. + HANDLE_GAP))
                            .rounded_l(radius)
                            .bg(solid(self.look.accent)),
                    ),
            )
            .child(
                div()
                    .absolute()
                    .left(relative(level))
                    .ml(-px(HANDLE / 2.))
                    .top(px(4.))
                    .bottom(px(4.))
                    .w(px(HANDLE))
                    .rounded_full()
                    .bg(solid(self.look.palette.foreground)),
            );
        let slider = div().relative().h(px(TOUCH)).child(bar).child(travel);
        if !live {
            return slider;
        }
        let view = cx.weak_entity();
        slider.child(
            canvas(
                |bounds, window, _| window.insert_hitbox(bounds, HitboxBehavior::Normal),
                move |bounds, hitbox, window, _| {
                    let pad = px(HANDLE_PAD);
                    let level_at =
                        move |x: Pixels| (x - bounds.left() - pad) / (bounds.size.width - pad * 2.);
                    let touch_view = view.clone();
                    let touch_hitbox = hitbox.clone();
                    let (touch_slide, down_slide, move_slide) =
                        (slide.clone(), slide.clone(), slide.clone());
                    let touch_key = key.clone();
                    window.on_mouse_event(move |event: &TouchDragEvent, phase, window, cx| {
                        if phase != DispatchPhase::Bubble {
                            return;
                        }
                        let started = event.phase == TouchPhase::Started;
                        if started && !touch_hitbox.is_hovered(window) {
                            return;
                        }
                        let done = matches!(event.phase, TouchPhase::Ended | TouchPhase::Cancelled);
                        let taken = touch_view.update(cx, |this, cx| {
                            if started {
                                this.sliding = Some(touch_key.clone());
                            } else if this.sliding.as_ref() != Some(&touch_key) {
                                return false;
                            }
                            if done {
                                this.sliding = None;
                            }
                            touch_slide(this, level_at(event.position.x), done, cx);
                            true
                        });
                        if started && taken.unwrap_or(false) {
                            window.prevent_default();
                            cx.stop_propagation();
                        }
                    });
                    let down_view = view.clone();
                    let down_key = key.clone();
                    window.on_mouse_event(move |event: &MouseDownEvent, phase, window, cx| {
                        if phase.bubble()
                            && event.button == MouseButton::Left
                            && hitbox.is_hovered(window)
                        {
                            let _ = down_view.update(cx, |this, cx| {
                                this.sliding = Some(down_key.clone());
                                down_slide(this, level_at(event.position.x), false, cx);
                            });
                        }
                    });
                    let move_view = view.clone();
                    let move_key = key.clone();
                    window.on_mouse_event(move |event: &MouseMoveEvent, phase, _, cx| {
                        if phase.bubble() && event.pressed_button == Some(MouseButton::Left) {
                            let _ = move_view.update(cx, |this, cx| {
                                if this.sliding.as_ref() == Some(&move_key) {
                                    move_slide(this, level_at(event.position.x), false, cx);
                                }
                            });
                        }
                    });
                    let up_key = key.clone();
                    window.on_mouse_event(move |event: &MouseUpEvent, phase, _, cx| {
                        if phase.bubble() && event.button == MouseButton::Left {
                            let _ = view.update(cx, |this, cx| {
                                if this.sliding.as_ref() == Some(&up_key) {
                                    this.sliding = None;
                                    slide(this, level_at(event.position.x), true, cx);
                                }
                            });
                        }
                    });
                },
            )
            .absolute()
            .inset_0(),
        )
    }

    fn segmented(
        &self,
        key: &str,
        options: &[SharedString],
        picked: usize,
        live: bool,
        cx: &mut Context<Self>,
        pick: OnPick,
    ) -> Stateful<Div> {
        let radius = px(nested_radius(control_radius(&self.look).as_f32(), 3.0));
        let count = options.len().max(1) as f32;
        let accent = solid(self.look.accent);
        let marker = (picked < options.len()).then(|| {
            div()
                .absolute()
                .top(px(SEGMENT_GAP))
                .bottom(px(SEGMENT_GAP))
                .left(px(SEGMENT_GAP))
                .right_0()
                .child(motion::sprung(
                    ElementId::Name(format!("picked-{key}").into()),
                    &self.look,
                    picked as f32,
                    move |at| {
                        div()
                            .absolute()
                            .top_0()
                            .bottom_0()
                            .left(relative(at.clamp(0.0, count - 1.0) / count))
                            .w(relative(1.0 / count))
                            .child(
                                div()
                                    .absolute()
                                    .top_0()
                                    .bottom_0()
                                    .left_0()
                                    .right(px(SEGMENT_GAP))
                                    .rounded(radius)
                                    .bg(accent),
                            )
                    },
                ))
        });
        let segments = options.iter().enumerate().map(|(index, option)| {
            let segment = div()
                .id(index)
                .flex_1()
                .min_w_0()
                .h(px(36.))
                .flex()
                .items_center()
                .justify_center()
                .rounded(radius)
                .truncate()
                .font_weight(FontWeight::SEMIBOLD)
                .child(say(option.clone()));
            if index == picked {
                segment.text_color(solid(self.look.on_accent))
            } else if live {
                let pick = pick.clone();
                self.tappable(segment, cx, move |this, _, cx| pick(this, index, cx))
            } else {
                segment
            }
        });
        div()
            .id(ElementId::Name(format!("seg-{key}").into()))
            .relative()
            .flex()
            .p(px(SEGMENT_GAP))
            .gap(px(SEGMENT_GAP))
            .rounded(control_radius(&self.look))
            .bg(control_fill(&self.look))
            .children(marker)
            .children(segments)
    }

    pub(super) fn tappable(
        &self,
        element: Stateful<Div>,
        cx: &mut Context<Self>,
        action: impl Fn(&mut Self, &mut Window, &mut Context<Self>) + 'static,
    ) -> Stateful<Div> {
        let pressed = color(self.look.palette.foreground, PRESSED_FILL);
        element
            .cursor_pointer()
            .active(move |style| style.bg(pressed))
            .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                cx.stop_propagation();
                action(this, window, cx)
            }))
    }

    pub(super) fn hovered(&self, element: Stateful<Div>) -> Stateful<Div> {
        let fill = color(self.look.palette.foreground, HOVER_FILL);
        element.when(self.wide, |element| {
            element.hover(move |style| style.bg(fill))
        })
    }

    pub(super) fn live(
        &self,
        element: Stateful<Div>,
        live: bool,
        cx: &mut Context<Self>,
        action: impl Fn(&mut Self, &mut Window, &mut Context<Self>) + 'static,
    ) -> Stateful<Div> {
        if live {
            self.hovered(self.tappable(element, cx, action))
        } else {
            element.opacity(0.5)
        }
    }

    fn icon_button(
        &self,
        id: &'static str,
        glyph: Icon,
        live: bool,
        cx: &mut Context<Self>,
        action: impl Fn(&mut Self, &mut Window, &mut Context<Self>) + 'static,
    ) -> Stateful<Div> {
        let button = div()
            .id(id)
            .flex_none()
            .size(px(TOUCH))
            .flex()
            .items_center()
            .justify_center()
            .rounded(control_radius(&self.look))
            .child(icon(glyph, px(ICON), solid(self.look.palette.foreground)));
        if live {
            self.hovered(self.tappable(button, cx, action))
        } else {
            button.opacity(0.4)
        }
    }

    fn top_row(&self) -> Div {
        div()
            .size_full()
            .flex()
            .items_center()
            .gap(px(8.))
            .px(px(4.))
    }

    fn title(&self, title: impl Into<SharedString>) -> Div {
        div()
            .flex_1()
            .min_w_0()
            .truncate()
            .text_size(px(20.))
            .font_weight(FontWeight::SEMIBOLD)
            .child(say(title))
    }

    fn field(&self, lead: impl IntoElement, input: &gpui::Entity<TextInput>) -> Div {
        press_anywhere(div(), input)
            .flex_1()
            .min_w_0()
            .h(px(TOUCH))
            .flex()
            .items_center()
            .gap(px(8.))
            .px(px(11.))
            .rounded(control_radius(&self.look))
            .bg(color(
                self.look.palette.foreground,
                denial_look::CONTROL_FILL,
            ))
            .text_color(solid(self.look.palette.secondary))
            .child(div().flex_none().child(lead))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .text_color(solid(self.look.palette.foreground))
                    .child(input.clone()),
            )
    }

    fn chip_row(&self, label: impl Into<SharedString>) -> Div {
        if self.wide {
            self.caption(label).pl(px(ROW_PAD)).pt(px(12.))
        } else {
            self.notice_row(label)
        }
    }

    fn notice_row(&self, label: impl Into<SharedString>) -> Div {
        div()
            .pt(px(6.))
            .flex()
            .child(chip(&self.look).child(say(label)))
    }

    fn labelled(&self, label: impl Into<SharedString>) -> Div {
        island(&self.look).child(self.caption(label).px(px(ROW_PAD)).pt(px(12.)).pb(px(2.)))
    }

    fn caption(&self, label: impl Into<SharedString>) -> Div {
        div()
            .text_size(px(12.))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(solid(self.look.accent_text))
            .child(say(label).to_uppercase())
    }

    fn separator(&self, indent: f32) -> Div {
        div().h(px(1.)).ml(px(indent)).bg(color(
            self.look.palette.separator,
            self.look.palette.separator_alpha,
        ))
    }
}

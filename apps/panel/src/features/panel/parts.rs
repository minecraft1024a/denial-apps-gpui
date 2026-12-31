//! Drawing pieces for the Panel view: layout, rows, controls and the top
//! group, following the Denial Settings visual language.

use std::rc::Rc;
use std::time::Instant;

use denial_look::mobile::{
    CONTENT_EDGE, GROUP_HEIGHT, ISLAND_GAP, TOUCH, content_bottom, content_top,
};
use denial_look::words::tr;
use denial_look::{HOVER_FILL, INSET, PRESSED_FILL, lerp_rgb, nested_radius};
use denial_look_gpui::input::{Submitted, TextInput, press_anywhere};
use denial_look_gpui::{
    Icon, chip, color, control_fill, control_radius, glass_group, icon, island, motion, say, solid,
};
use gpui::{
    AnyElement, ClickEvent, Context, DispatchPhase, Div, ElementId, Focusable, FontWeight,
    HitboxBehavior, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels,
    SharedString, Stateful, TouchDragEvent, TouchPhase, Window, canvas, div, prelude::*, px,
    relative,
};

use super::{DETAIL_MAX_WIDTH, ICON, Panel, ROW_GAP, ROW_PAD, Screen, SearchHit, TILE};
use crate::platform::extensions::Extension;
use crate::platform::manifest::{
    CurvePoint, CurveRow, Item, Localized, MAX_TEXT_LENGTH, Page, SliderRow, Widget, curve_len,
    format_value, snap,
};

const SEGMENT_GAP: f32 = 3.0;
const HOME_TILE: f32 = 40.0;
const BAR: f32 = 26.0;
const HANDLE: f32 = 3.0;
const HANDLE_PAD: f32 = 6.0;
const HANDLE_GAP: f32 = 2.0;

pub(super) type OnSlide = Rc<dyn Fn(&mut Panel, f32, bool, &mut Context<Panel>)>;
pub(super) type OnPick = Rc<dyn Fn(&mut Panel, usize, &mut Context<Panel>)>;

/// Parameters a curve widget renders: the shared vertical scale, the points
/// across x, and optional named rows shown as sliders when `show_rows`.
pub(super) struct CurveSpec<'a> {
    pub min: f64,
    pub max: f64,
    pub step: f64,
    pub unit: &'a Option<Localized>,
    pub points: &'a [CurvePoint],
    pub rows: &'a [CurveRow],
    pub show_rows: bool,
    pub default: &'a [f64],
}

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
            Widget::SliderList { rows } => self
                .slider_list_item(extension, item, rows, key, (first, last), live, cx)
                .into_any_element(),
            Widget::Curve {
                min,
                max,
                step,
                unit,
                points,
                rows,
                show_rows,
                default,
            } => self
                .curve_item(
                    extension,
                    item,
                    CurveSpec {
                        min: *min,
                        max: *max,
                        step: *step,
                        unit,
                        points,
                        rows,
                        show_rows: *show_rows,
                        default,
                    },
                    key,
                    (first, last),
                    live,
                    cx,
                )
                .into_any_element(),
            Widget::Text { .. } => self
                .text_item(extension, item, key, (first, last))
                .into_any_element(),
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

    /// The level (0..1) a slider-list or curve row is shown at, using the
    /// full-resolution drag value while the pointer holds it.
    fn row_level(&self, key: &ElementId, index: usize, stored: f32) -> f32 {
        match &self.row_drag {
            Some((drag_key, drag_index, level)) if drag_key == key && *drag_index == index => {
                *level
            }
            _ => stored,
        }
    }

    #[expect(clippy::too_many_arguments)]
    fn slider_list_item(
        &self,
        extension: &Extension,
        item: &Item,
        rows: &[SliderRow],
        key: ElementId,
        ends: (bool, bool),
        live: bool,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let extension_id = extension.manifest.id.clone();
        let language = crate::words::language();
        let title: SharedString = item.title.resolve(language).into();
        let detail: Option<SharedString> = item
            .description
            .as_ref()
            .map(|text| SharedString::from(text.resolve(language)));
        let stored = self
            .current_value(&extension_id, item)
            .and_then(|value| match value {
                serde_json::Value::Object(map) => Some(map),
                _ => None,
            })
            .unwrap_or_default();
        let mut body = div().flex().flex_col();
        for (index, row) in rows.iter().enumerate() {
            let value = stored
                .get(&row.id)
                .and_then(serde_json::Value::as_f64)
                .unwrap_or(row.default);
            let stored_level = (((value - row.min) / (row.max - row.min)) as f32).clamp(0.0, 1.0);
            let level = self.row_level(&key, index, stored_level);
            let raw = row.min + (row.max - row.min) * f64::from(level);
            let snapped = snap(raw, row.min, row.max, row.step);
            let shown: SharedString = format_value(snapped, row.unit.as_ref(), language).into();
            let row_title: SharedString = row.title.resolve(language).into();
            let row_detail: Option<SharedString> = row
                .description
                .as_ref()
                .map(|text| SharedString::from(text.resolve(language)));
            let min = row.min;
            let max = row.max;
            let step = row.step;
            let row_id = row.id.clone();
            let ext = extension_id.clone();
            let item = item.clone();
            let item_id_for_key = item.id.clone();
            let row_key = key.clone();
            let slide: OnSlide = Rc::new(move |this, level, done, cx| {
                let level = level.clamp(0.0, 1.0);
                if done {
                    if let Some((drag_key, drag_index, _)) = &this.row_drag
                        && drag_key == &row_key
                        && *drag_index == index
                    {
                        this.row_drag = None;
                    }
                    let raw = min + (max - min) * f64::from(level);
                    let stepped = snap(raw, min, max, step);
                    this.set_row_value(&ext, &item, &row_id, stepped, true, cx);
                } else {
                    this.row_drag = Some((row_key.clone(), index, level));
                    cx.notify();
                }
            });
            if index > 0 {
                body = body.child(self.separator(0.));
            }
            body = body.child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(4.))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(ROW_GAP))
                            .child(self.text_column(row_title, row_detail))
                            .child(
                                div()
                                    .flex_none()
                                    .text_color(solid(self.look.palette.secondary))
                                    .child(say(shown)),
                            ),
                    )
                    .child(self.slider(
                        ElementId::Name(
                            format!("{extension_id}/{item_id_for_key}#row{index}").into(),
                        ),
                        level,
                        live,
                        cx,
                        slide,
                    )),
            );
        }
        self.frame(key, ends)
            .flex()
            .flex_col()
            .gap(px(10.))
            .child(self.line(Some(Icon::List), title, detail))
            .child(body)
    }

    #[expect(clippy::too_many_arguments)]
    fn curve_item(
        &self,
        extension: &Extension,
        item: &Item,
        spec: CurveSpec<'_>,
        key: ElementId,
        ends: (bool, bool),
        live: bool,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let extension_id = extension.manifest.id.clone();
        let language = crate::words::language();
        let title: SharedString = item.title.resolve(language).into();
        let detail: Option<SharedString> = item
            .description
            .as_ref()
            .map(|text| SharedString::from(text.resolve(language)));
        let expected = curve_len(spec.points, spec.rows);
        let stored: Vec<f64> = self
            .current_value(&extension_id, item)
            .and_then(|value| match value {
                serde_json::Value::Array(values) => Some(
                    values
                        .iter()
                        .filter_map(serde_json::Value::as_f64)
                        .collect::<Vec<f64>>(),
                ),
                _ => None,
            })
            .filter(|values| values.len() == expected)
            .unwrap_or_else(|| spec.default.to_vec());
        let values: Vec<f64> = (0..expected)
            .map(|index| {
                if let Some((drag_key, drag_index, value)) = &self.curve_drag
                    && drag_key == &key
                    && *drag_index == index
                {
                    return *value;
                }
                stored.get(index).copied().unwrap_or(0.0)
            })
            .collect();
        let selected = self
            .curve_selected
            .as_ref()
            .and_then(|(selected_item, index)| {
                (selected_item == &item.id && *index < expected).then_some(*index)
            });
        let chart = self.curve_chart(
            extension,
            item,
            &spec,
            &values,
            selected,
            key.clone(),
            live,
            cx,
        );
        let mut column = div()
            .flex()
            .flex_col()
            .gap(px(10.))
            .child(self.line(Some(Icon::Audio), title, detail))
            .child(chart);
        if spec.show_rows && !spec.rows.is_empty() {
            let mut rows = div().flex().flex_col().gap(px(8.)).pt(px(4.));
            for (index, row) in spec.rows.iter().enumerate() {
                if index > 0 {
                    rows = rows.child(self.separator(0.));
                }
                rows = rows.child(self.curve_row(
                    extension,
                    item,
                    row,
                    index,
                    values.get(index).copied().unwrap_or(row.default),
                    key.clone(),
                    live,
                    cx,
                ));
            }
            column = column.child(rows);
        }
        self.frame(key, ends).child(column)
    }

    #[expect(clippy::too_many_arguments)]
    fn curve_row(
        &self,
        extension: &Extension,
        item: &Item,
        row: &CurveRow,
        index: usize,
        value: f64,
        key: ElementId,
        live: bool,
        cx: &mut Context<Self>,
    ) -> Div {
        let extension_id = extension.manifest.id.clone();
        let language = crate::words::language();
        let stored_level = (((value - row.min) / (row.max - row.min)) as f32).clamp(0.0, 1.0);
        let level = self.row_level(&key, index, stored_level);
        let raw = row.min + (row.max - row.min) * f64::from(level);
        let snapped = snap(raw, row.min, row.max, row.step);
        let shown: SharedString = format_value(snapped, row.unit.as_ref(), language).into();
        let row_title: SharedString = row.title.resolve(language).into();
        let min = row.min;
        let max = row.max;
        let step = row.step;
        let ext = extension_id.clone();
        let item = item.clone();
        let item_id_for_key = item.id.clone();
        let row_key = key.clone();
        let slide: OnSlide = Rc::new(move |this, level, done, cx| {
            let level = level.clamp(0.0, 1.0);
            if done {
                if let Some((drag_key, drag_index, _)) = &this.row_drag
                    && drag_key == &row_key
                    && *drag_index == index
                {
                    this.row_drag = None;
                }
                let raw = min + (max - min) * f64::from(level);
                let stepped = snap(raw, min, max, step);
                this.set_curve_entry(&ext, &item, index, stepped, true, cx);
                this.curve_selected = Some((item.id.clone(), index));
            } else {
                this.row_drag = Some((row_key.clone(), index, level));
                cx.notify();
            }
        });
        div()
            .flex()
            .flex_col()
            .gap(px(4.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(ROW_GAP))
                    .child(self.text_column(row_title, None))
                    .child(
                        div()
                            .flex_none()
                            .text_color(solid(self.look.palette.secondary))
                            .child(say(shown)),
                    ),
            )
            .child(self.slider(
                ElementId::Name(format!("{extension_id}/{item_id_for_key}#row{index}").into()),
                level,
                live,
                cx,
                slide,
            ))
    }

    #[expect(clippy::too_many_arguments)]
    fn curve_chart(
        &self,
        extension: &Extension,
        item: &Item,
        spec: &CurveSpec<'_>,
        values: &[f64],
        selected: Option<usize>,
        key: ElementId,
        live: bool,
        cx: &mut Context<Self>,
    ) -> Div {
        const HEIGHT: f32 = 220.0;
        const PAD_LEFT: f32 = 34.0;
        const PAD_RIGHT: f32 = 16.0;
        const PAD_TOP: f32 = 16.0;
        const PAD_BOTTOM: f32 = 28.0;
        let language = crate::words::language();
        let points = spec.points;
        let rows = spec.rows;
        let count = curve_len(points, rows);
        if count == 0 {
            return div();
        }
        let x_positions: Vec<f64> = (0..count)
            .map(|index| {
                if rows.is_empty() {
                    points.get(index).map(|point| point.x).unwrap_or(0.0)
                } else {
                    rows.get(index).map(|row| row.x).unwrap_or(0.0)
                }
            })
            .collect();
        let x_min = x_positions.iter().copied().fold(f64::INFINITY, f64::min);
        let x_max = x_positions
            .iter()
            .copied()
            .fold(f64::NEG_INFINITY, f64::max);
        let logarithmic = x_min > 0.0 && x_max > x_min;
        let x_frac = move |x: f64| -> f32 {
            if (x_max - x_min).abs() < 1e-9 {
                return 0.5;
            }
            let (low, high, value) = if logarithmic {
                (x_min.ln(), x_max.ln(), x.max(1e-9).ln())
            } else {
                (x_min, x_max, x)
            };
            (((value - low) / (high - low)) as f32).clamp(0.0, 1.0)
        };
        let min = spec.min;
        let max = spec.max;
        let step = spec.step;
        let y_frac =
            move |value: f64| -> f32 { (((value - min) / (max - min)) as f32).clamp(0.0, 1.0) };
        let grid_color = color(self.look.palette.foreground, 0.12);
        let accent = solid(self.look.accent);
        let foreground = solid(self.look.palette.foreground);
        let background = control_fill(&self.look);
        let radius = control_radius(&self.look);
        let x_positions_owned = x_positions.clone();
        let y_values: Vec<f32> = values.iter().map(|value| y_frac(*value)).collect();
        let points_for_canvas: Vec<(f32, String)> = (0..count)
            .map(|index| {
                let label = if rows.is_empty() {
                    points
                        .get(index)
                        .map(|point| point.label.resolve(language).to_owned())
                        .unwrap_or_default()
                } else {
                    rows.get(index)
                        .map(|row| row.title.resolve(language).to_owned())
                        .unwrap_or_default()
                };
                (x_frac(x_positions_owned[index]), label)
            })
            .collect();
        let grid_ticks: Vec<f64> = {
            let mut ticks = Vec::new();
            let mut value = (min / step).ceil() * step;
            while value <= max + 1e-9 && ticks.len() < 64 {
                ticks.push(value);
                value += step;
            }
            ticks
        };
        let bounds_view = cx.weak_entity();
        let key_for_canvas = key.clone();
        let item_id = item.id.clone();
        let extension_id = extension.manifest.id.clone();
        let points_paint = points_for_canvas.clone();
        let points_for_drag = points_for_canvas.clone();
        let y_paint = y_values.clone();
        let rows_for_drag = spec.rows.to_vec();
        let min_for_drag = min;
        let max_for_drag = max;
        let step_for_drag = step;
        let item_for_drag = item.clone();
        let extension_for_drag = extension.manifest.id.clone();
        let live_canvas = live;
        let chart = div()
            .id(ElementId::Name(
                format!("{extension_id}/{item_id}/chart").into(),
            ))
            .relative()
            .w_full()
            .h(px(HEIGHT))
            .rounded(radius)
            .bg(background)
            .overflow_hidden()
            .child(
                canvas(
                    move |bounds, _, _| bounds,
                    move |bounds, _, window, _| {
                        let left = bounds.left() + px(PAD_LEFT);
                        let right = bounds.right() - px(PAD_RIGHT);
                        let top = bounds.top() + px(PAD_TOP);
                        let bottom = bounds.bottom() - px(PAD_BOTTOM);
                        let width = right - left;
                        let height = bottom - top;
                        if width <= px(0.) || height <= px(0.) {
                            return;
                        }
                        let x_at = |fraction: f32| left + width * fraction;
                        let y_at = |fraction: f32| top + height * (1.0 - fraction);
                        for tick in &grid_ticks {
                            let y = y_at(((*tick - min) / (max - min)) as f32);
                            window.paint_quad(gpui::fill(
                                gpui::Bounds::new(gpui::point(left, y), gpui::size(width, px(1.))),
                                grid_color,
                            ));
                        }
                        for (fraction, _) in &points_paint {
                            let x = x_at(*fraction);
                            window.paint_quad(gpui::fill(
                                gpui::Bounds::new(gpui::point(x, top), gpui::size(px(1.), height)),
                                grid_color,
                            ));
                        }
                        if points_paint.len() >= 2 {
                            let mut path = gpui::PathBuilder::stroke(px(2.));
                            let mut started = false;
                            for (index, (fraction, _)) in points_paint.iter().enumerate() {
                                let position = gpui::point(x_at(*fraction), y_at(y_paint[index]));
                                if !started {
                                    path.move_to(position);
                                    started = true;
                                } else {
                                    path.line_to(position);
                                }
                            }
                            if let Ok(path) = path.build() {
                                window.paint_path(path, accent);
                            }
                        }
                        for (index, (fraction, _)) in points_paint.iter().enumerate() {
                            let center = gpui::point(x_at(*fraction), y_at(y_paint[index]));
                            let dot_radius = if selected == Some(index) {
                                px(7.)
                            } else {
                                px(5.)
                            };
                            let dot = gpui::Bounds::new(
                                gpui::point(center.x - dot_radius, center.y - dot_radius),
                                gpui::size(dot_radius * 2.0, dot_radius * 2.0),
                            );
                            let corner = px(dot_radius.as_f32());
                            if selected == Some(index) {
                                window.paint_quad(
                                    gpui::fill(dot, accent)
                                        .corner_radii(corner)
                                        .border_widths(px(2.))
                                        .border_color(foreground),
                                );
                            } else {
                                window.paint_quad(gpui::fill(dot, accent).corner_radii(corner));
                            }
                        }
                    },
                )
                .absolute()
                .size_full(),
            )
            .child(
                canvas(
                    move |bounds, _, _| bounds,
                    move |bounds, _, window, _cx| {
                        let left = bounds.left() + px(PAD_LEFT);
                        let right = bounds.right() - px(PAD_RIGHT);
                        let top = bounds.top() + px(PAD_TOP);
                        let bottom = bounds.bottom() - px(PAD_BOTTOM);
                        let width = right - left;
                        let height = bottom - top;
                        if width <= px(0.) || height <= px(0.) {
                            return;
                        }
                        let points_for_drag = points_for_drag.clone();
                        let fraction_at = move |x: gpui::Pixels| -> Option<usize> {
                            if points_for_drag.is_empty() {
                                return None;
                            }
                            let fraction = (f32::from(x - left) / f32::from(width)).clamp(0.0, 1.0);
                            points_for_drag
                                .iter()
                                .enumerate()
                                .min_by(|a, b| {
                                    (a.1.0 - fraction)
                                        .abs()
                                        .total_cmp(&(b.1.0 - fraction).abs())
                                })
                                .map(|(index, _)| index)
                        };
                        let fraction_for_touch = fraction_at.clone();
                        let fraction_for_down = fraction_at.clone();
                        let value_at = move |y: gpui::Pixels| -> f64 {
                            let fraction = (1.0
                                - (f32::from(y - top) / f32::from(height)).clamp(0.0, 1.0))
                            .clamp(0.0, 1.0);
                            min + (max - min) * f64::from(fraction)
                        };
                        let bounds_for_index = move |index: usize| -> (f64, f64, f64) {
                            match rows_for_drag.get(index) {
                                Some(row) => (row.min, row.max, row.step),
                                None => (min_for_drag, max_for_drag, step_for_drag),
                            }
                        };
                        let bounds_for_touch = bounds_for_index.clone();
                        let bounds_for_up = bounds_for_index.clone();
                        let view = bounds_view.clone();
                        let hit = bounds;
                        let key = key_for_canvas.clone();
                        let item = item_for_drag.clone();
                        let extension = extension_for_drag.clone();
                        window.on_mouse_event(move |event: &TouchDragEvent, phase, window, cx| {
                            if phase != DispatchPhase::Bubble {
                                return;
                            }
                            let started = event.phase == TouchPhase::Started;
                            if started && !hit.contains(&event.position) {
                                return;
                            }
                            let Some(index) = fraction_for_touch(event.position.x) else {
                                return;
                            };
                            let done =
                                matches!(event.phase, TouchPhase::Ended | TouchPhase::Cancelled);
                            let value = value_at(event.position.y);
                            let taken = view.update(cx, |this, cx| {
                                if started {
                                    this.curve_selected = Some((item.id.clone(), index));
                                }
                                if done {
                                    if let Some((drag_key, drag_index, _)) = &this.curve_drag
                                        && drag_key == &key
                                        && *drag_index == index
                                    {
                                        this.curve_drag = None;
                                    }
                                    let (low, high, step) = bounds_for_touch(index);
                                    let stepped = snap(value, low, high, step);
                                    this.set_curve_entry(
                                        &extension, &item, index, stepped, true, cx,
                                    );
                                } else {
                                    this.curve_drag = Some((key.clone(), index, value));
                                    cx.notify();
                                }
                                true
                            });
                            if started && taken.unwrap_or(false) {
                                window.prevent_default();
                                cx.stop_propagation();
                            }
                        });
                        let view = bounds_view.clone();
                        let hit = bounds;
                        let key = key_for_canvas.clone();
                        let item = item_for_drag.clone();
                        window.on_mouse_event(move |event: &MouseDownEvent, phase, _window, cx| {
                            if phase.bubble()
                                && event.button == MouseButton::Left
                                && hit.contains(&event.position)
                                && let Some(index) = fraction_for_down(event.position.x)
                            {
                                let value = value_at(event.position.y);
                                let _ = view.update(cx, |this, cx| {
                                    this.curve_selected = Some((item.id.clone(), index));
                                    this.curve_drag = Some((key.clone(), index, value));
                                    cx.notify();
                                });
                            }
                        });
                        let view = bounds_view.clone();
                        let key = key_for_canvas.clone();
                        window.on_mouse_event(move |event: &MouseMoveEvent, phase, _, cx| {
                            if phase.bubble() && event.pressed_button == Some(MouseButton::Left) {
                                let value = value_at(event.position.y);
                                let _ = view.update(cx, |this, cx| {
                                    if let Some((drag_key, drag_index, _)) = this.curve_drag.clone()
                                        && drag_key == key
                                    {
                                        this.curve_drag = Some((drag_key, drag_index, value));
                                        cx.notify();
                                    }
                                });
                            }
                        });
                        let view = bounds_view.clone();
                        let key = key_for_canvas.clone();
                        let item = item_for_drag.clone();
                        let extension = extension_for_drag.clone();
                        window.on_mouse_event(move |event: &MouseUpEvent, phase, _, cx| {
                            if phase.bubble() && event.button == MouseButton::Left {
                                let value = value_at(event.position.y);
                                let _ = view.update(cx, |this, cx| {
                                    if let Some((drag_key, drag_index, _)) = this.curve_drag.clone()
                                        && drag_key == key
                                    {
                                        this.curve_drag = None;
                                        let (low, high, step) = bounds_for_up(drag_index);
                                        let stepped = snap(value, low, high, step);
                                        this.set_curve_entry(
                                            &extension, &item, drag_index, stepped, true, cx,
                                        );
                                    }
                                });
                            }
                        });
                    },
                )
                .absolute()
                .size_full(),
            )
            .child(
                div()
                    .absolute()
                    .top(px(PAD_TOP))
                    .left(px(2.))
                    .bottom(px(PAD_BOTTOM))
                    .w(px(PAD_LEFT - 4.))
                    .flex()
                    .flex_col()
                    .justify_between()
                    .children([max, (min + max) / 2.0, min].iter().map(|value| {
                        div()
                            .text_size(px(10.))
                            .text_color(solid(self.look.palette.secondary))
                            .child(say(crate::platform::manifest::format_number(*value)))
                    })),
            )
            .child(
                div()
                    .absolute()
                    .left(px(PAD_LEFT))
                    .right(px(PAD_RIGHT))
                    .bottom(px(4.))
                    .h(px(18.))
                    .flex()
                    .justify_between()
                    .children(points_for_canvas.iter().map(|(_, label)| {
                        div()
                            .text_size(px(10.))
                            .text_color(solid(self.look.palette.secondary))
                            .child(say(label.clone()))
                    })),
            )
            .children(selected.map(|index| {
                let label = points_for_canvas
                    .get(index)
                    .map(|(_, label)| label.clone())
                    .unwrap_or_default();
                let value = values.get(index).copied().unwrap_or(0.0);
                let shown = format_value(value, spec.unit.as_ref(), language);
                div()
                    .absolute()
                    .top(px(6.))
                    .right(px(8.))
                    .text_size(px(11.))
                    .text_color(solid(self.look.palette.secondary))
                    .child(say(format!("{label}  {shown}")))
            }));
        let _ = live_canvas;
        div().relative().w_full().h(px(HEIGHT)).child(chart)
    }

    fn text_item(
        &self,
        extension: &Extension,
        item: &Item,
        key: ElementId,
        ends: (bool, bool),
    ) -> Stateful<Div> {
        let extension_id = extension.manifest.id.clone();
        let item_id = item.id.clone();
        let language = crate::words::language();
        let title: SharedString = item.title.resolve(language).into();
        let detail: Option<SharedString> = item
            .description
            .as_ref()
            .map(|text| SharedString::from(text.resolve(language)));
        let stored = self
            .current_value(&extension_id, item)
            .and_then(|value| value.as_str().map(str::to_owned))
            .unwrap_or_default();
        let field_key = (extension_id.clone(), item_id.clone());
        let max_length = match &item.widget {
            Widget::Text { max_length, .. } => *max_length,
            _ => MAX_TEXT_LENGTH,
        };
        let row = self.frame(key, ends).flex().flex_col().gap(px(8.)).child(
            self.line(Some(Icon::Document), title, detail).child(
                div()
                    .flex_none()
                    .text_size(px(12.))
                    .text_color(solid(self.look.palette.secondary))
                    .child(say(format!("{}/{}", stored.chars().count(), max_length))),
            ),
        );
        let body = match self.fields.get(&field_key) {
            Some(field) => press_anywhere(div(), &field.input)
                .flex()
                .items_center()
                .h(px(TOUCH))
                .px(px(11.))
                .rounded(control_radius(&self.look))
                .bg(control_fill(&self.look))
                .child(div().flex_1().min_w_0().child(field.input.clone())),
            None => div()
                .flex()
                .items_center()
                .h(px(TOUCH))
                .px(px(11.))
                .rounded(control_radius(&self.look))
                .bg(control_fill(&self.look))
                .text_color(solid(self.look.palette.secondary))
                .child(say(stored)),
        };
        row.child(body)
    }

    /// Makes sure every `text` item on the current page has a `TextInput`
    /// entity, and commits the previously focused field once focus leaves it.
    /// Called once per frame before layout; the layout itself only reads the
    /// entity map.
    pub(super) fn prepare_text_fields(&mut self, window: &Window, cx: &mut Context<Self>) {
        let Some((extension_id, page_id)) = (match &self.screen {
            Screen::Page { extension, page } => Some((extension.clone(), page.clone())),
            Screen::Home => None,
        }) else {
            return;
        };
        let needed: Vec<(String, String, String, Option<String>, usize)> = {
            let Some((extension, page)) = self.find_page(&extension_id, &page_id) else {
                return;
            };
            let _ = extension;
            let language = crate::words::language();
            let mut needed = Vec::new();
            for section in &page.sections {
                for item in &section.items {
                    if let Widget::Text {
                        placeholder,
                        max_length,
                        ..
                    } = &item.widget
                    {
                        let stored = self
                            .current_value(&extension_id, item)
                            .and_then(|value| value.as_str().map(str::to_owned))
                            .unwrap_or_default();
                        needed.push((
                            extension_id.clone(),
                            item.id.clone(),
                            stored,
                            placeholder
                                .as_ref()
                                .map(|text| text.resolve(language).to_owned()),
                            *max_length,
                        ));
                    }
                }
            }
            needed
        };
        for (extension_id, item_id, stored, placeholder, max_length) in needed {
            self.ensure_text_field(
                &extension_id,
                &item_id,
                &stored,
                placeholder.as_deref(),
                max_length,
                cx,
            );
        }
        let focused = self.fields.iter().find_map(|(key, field)| {
            field
                .input
                .read(cx)
                .focus_handle(cx)
                .is_focused(window)
                .then(|| key.clone())
        });
        if self.focused_field != focused {
            if let Some((extension_id, item_id)) = self.focused_field.take()
                && let Some(field) = self.fields.get(&(extension_id.clone(), item_id.clone()))
            {
                let text = field.input.read(cx).text().to_owned();
                let clean: String = text
                    .chars()
                    .filter(|character| !character.is_control())
                    .take(field.max_length)
                    .collect();
                self.set_text(&extension_id, &item_id, clean, true, cx);
            }
            self.focused_field = focused;
        }
    }

    /// Returns the shared `TextInput` entity for a text item, creating it on
    /// first use and keeping it in sync with values written from elsewhere
    /// (an action's `values` update, a describe refresh) unless the user is
    /// currently typing in it.
    pub(super) fn ensure_text_field(
        &mut self,
        extension_id: &str,
        item_id: &str,
        stored: &str,
        placeholder: Option<&str>,
        max_length: usize,
        cx: &mut Context<Self>,
    ) -> &super::TextField {
        let key = (extension_id.to_owned(), item_id.to_owned());
        let exists = self.fields.contains_key(&key);
        if !exists {
            let look = Rc::clone(&self.look);
            let placeholder = placeholder.unwrap_or_default().to_owned();
            let initial = stored.to_owned();
            let input = cx.new(move |cx| {
                let mut input = TextInput::new(placeholder, &look, 1, cx);
                input.set_text(initial, cx);
                input
            });
            let field = super::TextField {
                input: input.clone(),
                synced: stored.to_owned(),
                max_length,
            };
            self.fields.insert(key.clone(), field);
            let ext = extension_id.to_owned();
            let id = item_id.to_owned();
            let observe_ext = ext.clone();
            let observe_id = id.clone();
            cx.observe(&input, move |this: &mut Panel, input, cx| {
                let text = input.read(cx).text().to_owned();
                let clean: String = text
                    .chars()
                    .filter(|character| !character.is_control())
                    .take(max_length)
                    .collect();
                if clean != text {
                    input.update(cx, |input, cx| input.set_text(clean.clone(), cx));
                }
                if let Some(field) = this
                    .fields
                    .get_mut(&(observe_ext.clone(), observe_id.clone()))
                {
                    field.synced = clean.clone();
                }
                this.set_text(&observe_ext, &observe_id, clean, false, cx);
            })
            .detach();
            cx.subscribe(&input, move |this: &mut Panel, _, _: &Submitted, cx| {
                let key = (ext.clone(), id.clone());
                let Some(field) = this.fields.get(&key) else {
                    return;
                };
                let text = field.input.read(cx).text().to_owned();
                let clean: String = text
                    .chars()
                    .filter(|character| !character.is_control())
                    .take(field.max_length)
                    .collect();
                if clean != text {
                    let input = field.input.clone();
                    input.update(cx, |input, cx| input.set_text(clean.clone(), cx));
                }
                if let Some(field) = this.fields.get_mut(&key) {
                    field.synced = clean.clone();
                }
                this.set_text(&ext, &id, clean, true, cx);
            })
            .detach();
            return self.fields.get(&key).expect("just inserted");
        }
        // Only pull the stored value into the entity when it differs from
        // what the entity shows; the observer keeps `synced` equal to what
        // was typed, so a difference means a value came from an action or a
        // describe refresh.
        let synced = self.fields.get(&key).expect("present").synced.clone();
        let current_text = self
            .fields
            .get(&key)
            .expect("present")
            .input
            .read(cx)
            .text()
            .to_owned();
        // Only pull the stored value into the entity when it differs from
        // what the entity shows; the observer keeps `synced` equal to what
        // was typed, so a difference means a value came from an action or a
        // describe refresh.
        if synced != stored && current_text != stored {
            let input = self.fields.get(&key).expect("present").input.clone();
            input.update(cx, |input, cx| input.set_text(stored.to_owned(), cx));
            if let Some(field) = self.fields.get_mut(&key) {
                field.synced = stored.to_owned();
            }
        }
        self.fields.get(&key).expect("present")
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

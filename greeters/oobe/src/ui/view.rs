//! How the wizard looks: Denial's Islands materials through
//! `denial-look-gpui`, laid out as Denial Welcome is — a strip of numbered
//! steps at the top, a column of islands under it, and Previous / Next at
//! the bottom. Every colour, radius and duration comes from the `Look`;
//! the only numbers of its own are layout widths, the ones Welcome uses.
//!
//! The Wi-Fi networks are an `island_list`, so a place with a hundred
//! networks in range scrolls as smoothly as one with five.

use denial_look::mobile::{CONTENT_EDGE, ISLAND_GAP, TOUCH, bottom_inset};
use denial_look::motion::DIM_ALPHA;
use denial_look::{
    CONTROL_FILL, INSET, Look, PRESSED_FILL, ease_out_cubic, lerp_rgb, nested_radius,
};
use denial_look_gpui::input::TextInput;
use denial_look_gpui::motion::sprung;
use denial_look_gpui::{
    Icon, Item, Segment, backing, chip, color, control_fill, control_radius, icon, island,
    island_list, keep_count, modal_island, modal_layer, modal_sheet, solid,
};
use gpui::{
    AnyElement, BoxShadow, ClickEvent, Context, DispatchPhase, Div, FontWeight, IntoElement,
    MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, SharedString, Stateful,
    StatefulInteractiveElement, Styled, TouchDragEvent, TouchPhase, Window, canvas, div, list,
    prelude::*, px, relative,
};

use crate::app::flow::{Step, Updates};
use crate::app::greeting::SATELLITES;
use crate::app::osk::{self, Control, Field, Key, OskMetrics, Shift};
use crate::app::update_log;
use crate::app::{Back, Oobe};
use crate::platform::Network;
use crate::ui::words::{fill, say};

/// The widest a step's column gets, as in Welcome.
const COLUMN: f32 = 760.0;
/// A command at the bottom is this wide at most.
const COMMAND: f32 = 240.0;
/// An icon in a row's tile.
const ICON: f32 = 22.0;
/// A row's padding from its island's edge.
const ROW_PAD: f32 = 16.0;
/// Between a row's icon tile and its text.
const ROW_GAP: f32 = 14.0;
/// A setting's icon tile.
const TILE: f32 = 33.0;
/// How far a pointer must move up from the bottom gutter before it counts
/// as a pull for the keyboard, so a shaky click stays a click.
const PULL_SLOP: f32 = 6.0;
/// How much of the bottom edge answers a mouse pull, which may overlap a
/// command's lowest pixels: a drag that starts there still opens the
/// keyboard, while a click that stays put never does.
const MOUSE_EDGE: f32 = 24.0;

/// How the window is laid out at its current size: on a phone (or a tall
/// window) the mobile edges and gesture inset apply and the strip and
/// commands compact; on the desktop the Welcome-like layout stays.
#[derive(Clone, Copy)]
struct Layout {
    compact: bool,
    inset: f32,
    bottom: f32,
    column: f32,
    keyboard: f32,
}

impl Layout {
    fn of(window: &Window, keyboard: f32) -> Self {
        let viewport = window.viewport_size();
        let width = f32::from(viewport.width);
        let height = f32::from(viewport.height);
        let compact = width < 600.0 || height > width || height < 600.0;
        let inset = if compact { CONTENT_EDGE } else { INSET };
        let bottom = if compact {
            bottom_inset(keyboard)
        } else {
            inset + keyboard
        };
        let column = (width - 2.0 * inset).clamp(0.0, COLUMN);
        Self {
            compact,
            inset,
            bottom,
            column,
            keyboard,
        }
    }
}

/// Draw the window: the step strip, the step's body, the commands, and the
/// password sheet over them when it is up.
pub fn render(view: &Oobe, window: &mut Window, cx: &mut Context<Oobe>) -> AnyElement {
    let now = view.now;
    let step = view.flow.step();
    let (dx, dy) = view.step_enter.offset(now);
    let op = view.step_enter.opacity(now);
    let launch = view.launch;
    // The layout rides on whichever keyboard is taller: the wizard's own
    // panel or a host's inset.
    let keyboard = view.keyboard.height(now).max(view.osk.visible_height(now));
    let layout = Layout::of(window, keyboard);
    // The strip at the bottom edge that answers the keyboard's pull. It
    // belongs to the keyboard, not to whatever page or sheet is under it.
    let edge = if layout.compact {
        bottom_inset(0.0)
    } else {
        layout.inset
    };
    let mouse_edge = edge.max(MOUSE_EDGE);

    let body: AnyElement = match step {
        Step::Wifi => wifi_body(view, layout, cx).into_any_element(),
        Step::Welcome => welcome_body(view, layout).into_any_element(),
        _ => {
            let parts: Vec<AnyElement> = match step {
                Step::Language => language_step(view, layout, cx),
                Step::Updates => vec![updates_step(view, layout, cx).into_any_element()],
                Step::Account => account_step(view, layout, cx),
                Step::Welcome | Step::Wifi => unreachable!("this step has its own body"),
            };
            let page = div()
                .w_full()
                .max_w(px(layout.column))
                .mx_auto()
                .relative()
                .left(px(dx))
                .top(px(dy))
                .opacity(op)
                .flex()
                .flex_col()
                .gap(px(ISLAND_GAP))
                .children(parts.into_iter().enumerate().map(|(ix, part)| {
                    let (item_op, item_dy) = launch.item(ix, now);
                    div()
                        .relative()
                        .top(px(item_dy))
                        .opacity(item_op)
                        .child(part)
                }));
            div()
                .flex_1()
                .min_h_0()
                .px(px(layout.inset))
                .py(px(ISLAND_GAP))
                .cull_offscreen()
                .replay_scroll(|_, _, _| false)
                .id("step-scroll")
                .track_scroll(&view.step_scroll)
                .overflow_y_scroll()
                .restrict_scroll_to_axis()
                .child(page)
                .into_any_element()
        }
    };

    let mut root = div()
        .size_full()
        .relative()
        .flex()
        .flex_col()
        .key_context("Oobe")
        .track_focus(&view.focus)
        .bg(backing(&view.look))
        .text_color(solid(view.look.palette.foreground))
        .on_action(cx.listener(|view, _: &Back, window, cx| view.back(window, cx)))
        .child(
            div()
                .flex_none()
                .px(px(layout.inset))
                .pt(px(view.status_top + layout.inset))
                .opacity(launch.group(now))
                .child(steps_strip(view, layout)),
        )
        .child(body)
        .child(
            div()
                .flex_none()
                .px(px(layout.inset))
                .pb(px(layout.bottom))
                .opacity(launch.item(3, now).0)
                .child(commands(view, layout, cx)),
        );

    if let Some(network) = view.sheet.shown().cloned() {
        let progress = view.sheet.progress(now);
        let dim_click =
            div()
                .id("sheet-dim")
                .absolute()
                .inset_0()
                .when(view.sheet.is_open(), |d| {
                    d.on_click(cx.listener(move |view, event: &ClickEvent, window, cx| {
                        // A press in the bottom strip is the keyboard's: pulling
                        // up from there opens it, and the click it ends with is
                        // not a tap outside the sheet, so the sheet stays.
                        let guarded = std::mem::take(&mut view.osk_click_guard);
                        let height = f32::from(window.viewport_size().height);
                        let y = f32::from(event.position().y);
                        if guarded || y >= height - mouse_edge {
                            return;
                        }
                        view.dismiss_sheet(window, cx);
                    }))
                });
        let layer = if layout.compact {
            modal_layer(DIM_ALPHA * progress)
                .flex()
                .flex_col()
                .justify_end()
                .child(dim_click)
                .child(sheet(view, network, layout, progress, cx))
        } else {
            modal_layer(DIM_ALPHA * progress)
                .flex()
                .items_center()
                .justify_center()
                .pb(px(layout.keyboard))
                .child(dim_click)
                .child(sheet(view, network, layout, progress, cx))
        };
        root = root.child(layer);
    }
    // The keyboard is above the password sheet's modal layer, so its keys
    // stay reachable while the sheet is up.
    if view.osk.visible(now) {
        root = root.child(osk_panel(view, cx));
    }
    // The Android-like gesture pill is always there: at the bottom edge it
    // pulls the keyboard up, and it rides up with the panel to become the
    // keyboard's top handle, which pulls it back down.
    if view.osk_available {
        root = root.child(osk_gesture_bar(view, layout, now));
    }
    // A full-window, paint-only layer that follows drags: up from the bottom
    // gutter to bring the keyboard back, down from its handle to pull it
    // away. It has no hitbox, so taps reach the buttons under it. A touch
    // claims the gutter itself, the strip the commands leave free, so it
    // never swallows a button tap; a mouse is only remembered there and
    // becomes a pull once it moves, so a click stays a click even if it
    // starts on a button's edge.
    root = root.child(osk_gestures(cx, edge, mouse_edge));
    root.into_any_element()
}

/// The window-level listeners for the keyboard's gestures: the bottom edge
/// opens it (a touch claims it at once, a mouse only once it moves), and its
/// handle pulls it down, with a mouse too, for the desktop.
fn osk_gestures(cx: &mut Context<Oobe>, edge: f32, mouse_edge: f32) -> AnyElement {
    let view = cx.entity();
    canvas(
        |_, _, _| {},
        move |_, _, window, cx| {
            let _ = cx;
            let touches = view.clone();
            window.on_mouse_event(move |event: &TouchDragEvent, phase, window, cx| {
                if phase != DispatchPhase::Bubble {
                    return;
                }
                let y = f32::from(event.position.y);
                let start = f32::from(event.start_position.y);
                let height = f32::from(window.viewport_size().height);
                match event.phase {
                    TouchPhase::Started => {
                        let opening = start >= height - edge;
                        let top = touches.read_with(cx, |view, _| osk_top(view, height));
                        let on_handle = top.is_some_and(|top| {
                            start >= top
                                && start <= top + touches.read_with(cx, |view, _| osk_grab(view))
                        });
                        let began = if opening {
                            touches.update(cx, |view, cx| view.begin_osk_drag(true, start, cx))
                        } else if on_handle {
                            touches.update(cx, |view, cx| view.begin_osk_drag(false, start, cx))
                        } else {
                            false
                        };
                        if began {
                            window.prevent_default();
                            cx.stop_propagation();
                        }
                    }
                    TouchPhase::Moved => {
                        if touches.read(cx).osk.dragging() {
                            touches.update(cx, |view, cx| view.drag_osk(y, cx));
                        }
                    }
                    TouchPhase::Ended | TouchPhase::Cancelled => {
                        let dragging = touches.read(cx).osk.dragging();
                        if dragging {
                            let cancelled = event.phase == TouchPhase::Cancelled;
                            touches.update(cx, |view, cx| view.end_osk_drag(cancelled, cx));
                        }
                        touches.update(cx, |view, _| view.disarm_osk_edge());
                    }
                }
            });

            let mouse = view.clone();
            window.on_mouse_event(move |event: &MouseDownEvent, phase, window, cx| {
                if phase != DispatchPhase::Bubble || event.button != MouseButton::Left {
                    return;
                }
                // A new press starts a new gesture: any guard left from the
                // last one is spent.
                mouse.update(cx, |view, _| view.osk_click_guard = false);
                let y = f32::from(event.position.y);
                let height = f32::from(window.viewport_size().height);
                let top = mouse.read_with(cx, |view, _| osk_top(view, height));
                if let Some(top) = top {
                    let grab = mouse.read_with(cx, |view, _| osk_grab(view));
                    if y >= top && y <= top + grab {
                        let began = mouse.update(cx, |view, cx| view.begin_osk_drag(false, y, cx));
                        if began {
                            mouse.update(cx, |view, _| view.osk_click_guard = true);
                            window.prevent_default();
                            cx.stop_propagation();
                        }
                    }
                } else if y >= height - mouse_edge {
                    // A press in the gutter is only remembered: a click that
                    // stays put stays a click, and a pull upward opens the
                    // keyboard once the pointer has moved.
                    mouse.update(cx, |view, _| {
                        view.arm_osk_edge(y);
                        // The click this press may end in is the keyboard's,
                        // not a tap on the page or sheet under it.
                        view.osk_click_guard = view.osk_available;
                    });
                }
            });

            let moved = view.clone();
            window.on_mouse_event(move |event: &MouseMoveEvent, phase, _, cx| {
                if phase != DispatchPhase::Bubble || !event.dragging() {
                    return;
                }
                let y = f32::from(event.position.y);
                if moved.read(cx).osk.dragging() {
                    moved.update(cx, |view, cx| view.drag_osk(y, cx));
                } else if let Some(start) = moved.read(cx).pending_osk_edge
                    && y < start - PULL_SLOP
                {
                    moved.update(cx, |view, cx| {
                        view.begin_osk_drag(true, start, cx);
                        view.drag_osk(y, cx);
                    });
                }
            });

            let up = view.clone();
            window.on_mouse_event(move |event: &MouseUpEvent, phase, _, cx| {
                if phase != DispatchPhase::Bubble || event.button != MouseButton::Left {
                    return;
                }
                let dragging = up.read(cx).osk.dragging();
                up.update(cx, |view, cx| {
                    if dragging {
                        view.end_osk_drag(false, cx);
                    }
                    view.disarm_osk_edge();
                    view.release_osk_key(cx);
                });
            });
        },
    )
    .absolute()
    .inset_0()
    .into_any_element()
}

/// The top of the on-screen keyboard in window coordinates, if it is up.
fn osk_top(view: &Oobe, height: f32) -> Option<f32> {
    if !view.osk.visible(view.now) {
        return None;
    }
    Some(height - view.osk.metrics.panel_height * view.osk.progress(view.now))
}

/// How tall the keyboard's draggable top edge is: the handle and the padding
/// under it, before the keys begin.
fn osk_grab(view: &Oobe) -> f32 {
    view.osk.metrics.handle + view.osk.metrics.pad_top
}

/// The strip of steps: each a numbered circle over its name, the one shown
/// in the accent, the ones done marked, as Welcome's strip.
fn steps_strip(view: &Oobe, layout: Layout) -> Div {
    let look = &view.look;
    let accent = look.accent;
    let on_accent = look.on_accent;
    let accent_text = look.accent_text;
    let fg = look.palette.foreground;
    let sec = look.palette.secondary;
    let fill = control_fill(look);
    let current = view.flow.at;
    let pad = if layout.compact { 8.0 } else { ROW_PAD };
    let py = if layout.compact { 10.0 } else { 12.0 };
    let circle = if layout.compact { 26.0 } else { 30.0 };
    let gap = if layout.compact { 4.0 } else { 6.0 };
    let label = if layout.compact { 11.0 } else { 13.0 };
    let count = view.flow.steps().len().max(1);
    let pos = view.step_indicator.value().clamp(0.0, (count - 1) as f32);
    let strip = view.flow.steps().iter().enumerate().fold(
        island(look).relative().px(px(pad)).py(px(py)).flex(),
        |strip, (ix, step)| {
            let active = ix == current;
            let done = ix < current;
            let circle_el = div()
                .size(px(circle))
                .rounded_full()
                .bg(if active { solid(accent) } else { fill })
                .flex()
                .items_center()
                .justify_center()
                .text_size(px(if layout.compact { 12. } else { 14. }))
                .font_weight(FontWeight::SEMIBOLD);
            let circle_el = if done && !active {
                circle_el.child(icon(
                    Icon::Read,
                    px(if layout.compact { 14. } else { 16. }),
                    solid(accent_text),
                ))
            } else {
                circle_el
                    .text_color(solid(if active { on_accent } else { sec }))
                    .child((ix + 1).to_string())
            };
            strip.child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(gap))
                    .child(circle_el)
                    .child(
                        div()
                            .max_w_full()
                            .truncate()
                            .text_size(px(label))
                            .font_weight(if active {
                                FontWeight::SEMIBOLD
                            } else {
                                FontWeight::NORMAL
                            })
                            .text_color(solid(if active { fg } else { sec }))
                            .child(say(step.name())),
                    ),
            )
        },
    );
    strip.child(
        div()
            .absolute()
            // The island's padding is outside the step columns; line the
            // indicator up with the columns, not the padded island.
            .left(px(pad))
            .right(px(pad))
            .bottom(px(3.))
            .h(px(3.))
            .child(
                div()
                    .absolute()
                    .left(relative(pos / count as f32))
                    .w(relative(1.0 / count as f32))
                    .h_full()
                    .flex()
                    .justify_center()
                    .child(
                        div()
                            .w(px(if layout.compact { 16. } else { 22. }))
                            .h(px(3.))
                            .rounded_full()
                            .bg(solid(accent)),
                    ),
            ),
    )
}

/// A step's opening: what it is about, large, and a line under it.
fn intro(title: &'static str, line: &'static str, look: &Look, layout: Layout) -> Div {
    div()
        .px(px(if layout.compact { 12. } else { ROW_PAD }))
        .pt(px(if layout.compact { 4. } else { 8. }))
        .flex()
        .flex_col()
        .gap(px(if layout.compact { 6. } else { 8. }))
        .child(
            div()
                .text_size(px(if layout.compact { 22. } else { 26. }))
                .font_weight(FontWeight::BOLD)
                .child(say(title)),
        )
        .child(
            div()
                .text_size(px(if layout.compact { 14. } else { 15. }))
                .text_color(solid(look.palette.secondary))
                .child(say(line)),
        )
}

/// A notice chip with a fault, as Settings shows one.
fn notice(look: &Look, text: impl Into<SharedString>) -> Div {
    div()
        .px(px(ROW_PAD))
        .flex()
        .child(chip(look).child(say(text)))
}

/// A fault inside the island whose fields it is about: the field group's
/// own edge, a tint of the error colour and its icon, so the user password
/// and the root password each explain themselves in place.
fn fault_box(look: &Look, text: impl Into<SharedString>) -> Div {
    div()
        .mx(px(ROW_PAD))
        .mb(px(12.))
        .px(px(12.))
        .py(px(9.))
        .rounded(px(nested_radius(look.group_radius(), ROW_PAD)))
        .bg(color(look.palette.error, 0.12))
        .border_1()
        .border_color(color(look.palette.error, 0.35))
        .flex()
        .items_center()
        .gap(px(8.))
        .child(icon(Icon::Alert, px(16.), solid(look.palette.error)))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .text_size(px(12.5))
                .text_color(solid(look.palette.error))
                .child(say(text)),
        )
}

/// How wide `text` is at `size`, enough to keep the middle greeting clear
/// of the ones around it without laying text out twice.
fn text_width(text: &str, size: f32) -> f32 {
    text.chars()
        .map(|c| if c.is_ascii() { 0.62 } else { 1.0 })
        .sum::<f32>()
        * size
}

/// The welcome step: the current language's greeting centred on the page,
/// with the others drifting around it, and the short summary docked at the
/// bottom so it does not push the greeting off centre.
fn welcome_body(view: &Oobe, layout: Layout) -> Div {
    let look = &view.look;
    let now = view.now;
    let (dx, dy) = view.step_enter.offset(now);
    let op = view.step_enter.opacity(now);
    let (stage_op, stage_dy) = view.launch.item(0, now);
    let (desc_op, desc_dy) = view.launch.item(1, now);
    let tile = if layout.compact { 48.0 } else { 56.0 };
    let glyph = if layout.compact { 24.0 } else { 28.0 };
    let icons_gap = if layout.compact {
        ISLAND_GAP * 1.5
    } else {
        ISLAND_GAP * 2.0
    };
    div()
        .relative()
        .flex_1()
        .min_h_0()
        .w_full()
        .overflow_hidden()
        .left(px(dx))
        .top(px(dy))
        .opacity(op)
        .px(px(layout.inset))
        .flex()
        .items_center()
        .justify_center()
        .child(
            div()
                .relative()
                .top(px(stage_dy))
                .opacity(stage_op)
                .w_full()
                .max_w(px(layout.column))
                .flex()
                .justify_center()
                .child(welcome_stage(view, layout)),
        )
        .child(
            div()
                .absolute()
                .left(px(layout.inset))
                .right(px(layout.inset))
                .bottom(px(if layout.compact { 8. } else { 12. }))
                .flex()
                .justify_center()
                .child(
                    div()
                        .relative()
                        .top(px(desc_dy))
                        .opacity(desc_op)
                        .w_full()
                        .max_w(px(layout.column))
                        .flex()
                        .flex_col()
                        .items_center()
                        .gap(px(ISLAND_GAP))
                        .child(
                            div()
                                .text_size(px(if layout.compact { 14. } else { 15. }))
                                .text_color(solid(look.palette.secondary))
                                .text_center()
                                .child(say(
                                    "Let's set up your device: the language and time zone, Wi-Fi, the latest \
                                     updates, and your account. It takes a few minutes.",
                                )),
                        )
                        .child(
                            div()
                                .pt(px(if layout.compact { 8. } else { 12. }))
                                .flex()
                                .gap(px(icons_gap))
                                .children(
                                    [Icon::Language, Icon::Wifi, Icon::Update, Icon::Person].map(
                                        |glyph_icon| {
                                            div()
                                                .size(px(tile))
                                                .rounded(control_radius(look))
                                                .bg(control_fill(look))
                                                .flex()
                                                .items_center()
                                                .justify_center()
                                                .child(icon(
                                                    glyph_icon,
                                                    px(glyph),
                                                    solid(look.accent_text),
                                                ))
                                        },
                                    ),
                                ),
                        ),
                ),
        )
}

/// The middle greeting and the ring of other languages around it. Every
/// satellite is placed on an ellipse that starts just outside the middle
/// text and widens to the edge, so none of them crosses it.
fn welcome_stage(view: &Oobe, layout: Layout) -> Div {
    let look = &view.look;
    let now = view.now;
    let frame = view.greeting.frame(now, look);
    let greeting_size = if layout.compact { 48.0 } else { 88.0 };
    let stage_h = if layout.compact { 240.0 } else { 320.0 };
    let stage_w = layout.column;
    let sat_size = if layout.compact { 14.0 } else { 20.0 };
    let center_half_w = text_width(frame.text, greeting_size) * 0.5 + 6.0;
    let center_half_h = greeting_size * 0.62;
    let margin = if layout.compact { 6.0 } else { 12.0 };
    let mut satellites: Vec<AnyElement> = Vec::new();
    for slot in 0..SATELLITES {
        let Some(sat) = view.greeting.satellite(slot, now, look) else {
            continue;
        };
        let sat_w = text_width(sat.text, sat_size) + if layout.compact { 12.0 } else { 20.0 };
        let sat_h = sat_size * 1.6;
        let half_w = sat_w * 0.5;
        let half_h = sat_h * 0.5;
        let rx_in = center_half_w + half_w + margin;
        let ry_in = center_half_h + half_h + margin * 0.8;
        let rx_out = (stage_w * 0.5 - half_w - 2.0).max(rx_in + 8.0);
        let ry_out = (stage_h * 0.5 - half_h - 2.0).max(ry_in + 8.0);
        let rx = rx_in + (rx_out - rx_in) * sat.spread;
        let ry = ry_in + (ry_out - ry_in) * sat.spread;
        let x = stage_w * 0.5 + sat.angle.cos() * rx - half_w;
        let y = stage_h * 0.5 + sat.angle.sin() * ry - half_h;
        satellites.push(
            div()
                .absolute()
                .left(px(x))
                .top(px(y))
                .w(px(sat_w))
                .h(px(sat_h))
                .flex()
                .items_center()
                .justify_center()
                .text_center()
                .text_size(px(sat_size))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(solid(look.palette.secondary))
                .opacity(sat.opacity)
                .child(say(sat.text))
                .into_any_element(),
        );
    }
    div()
        .relative()
        .w_full()
        .h(px(stage_h))
        .overflow_hidden()
        .children(satellites)
        .child(
            div()
                .absolute()
                .left(px(0.))
                .top(px(0.))
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .child(
                    div()
                        .relative()
                        .top(px(frame.dy))
                        .opacity(frame.opacity)
                        .text_center()
                        .text_size(px(greeting_size))
                        .font_weight(FontWeight::BOLD)
                        .child(say(frame.text)),
                ),
        )
}

/// What a row of an island shows.
struct RowSpec {
    id: SharedString,
    glyph: Option<Icon>,
    title: SharedString,
    detail: Option<SharedString>,
    chosen: bool,
    /// Whether the row is the first or the last of its island, so its
    /// corners round to match.
    ends: (bool, bool),
}

/// A row of an island: an icon tile, the title and the line under it, and a
/// mark when it is chosen.
fn row(
    look: &Look,
    layout: Layout,
    spec: RowSpec,
    cx: &mut Context<Oobe>,
    action: impl Fn(&mut Oobe, &mut Window, &mut Context<Oobe>) + 'static,
) -> Stateful<Div> {
    let RowSpec {
        id,
        glyph,
        title,
        detail,
        chosen,
        ends: (first, last),
    } = spec;
    let radius = look.group_radius();
    let tile = |glyph: Icon| {
        div()
            .size(px(TILE))
            .rounded(px(nested_radius(radius, ROW_PAD)))
            .bg(control_fill(look))
            .flex()
            .items_center()
            .justify_center()
            .child(icon(glyph, px(ICON - 4.), solid(look.accent_text)))
    };
    let check_id = SharedString::from(format!("{id}-check"));
    let pressed = color(look.palette.foreground, PRESSED_FILL);
    let hovered = color(look.palette.foreground, 0.05);
    let title_color = if chosen {
        look.accent_text
    } else {
        look.palette.foreground
    };
    div()
        .id(id)
        .min_h(px(TOUCH))
        .px(px(ROW_PAD))
        .py(px(12.))
        .flex()
        .items_center()
        .gap(px(ROW_GAP))
        .when(first, |d| d.rounded_t(px(radius)))
        .when(last, |d| d.rounded_b(px(radius)))
        .when(!layout.compact, |d| {
            d.cursor_pointer().hover(move |s| s.bg(hovered))
        })
        .active(move |s| s.bg(pressed))
        .on_click(cx.listener(move |view, _: &ClickEvent, window, cx| {
            cx.stop_propagation();
            action(view, window, cx)
        }))
        .children(glyph.map(tile))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(px(2.))
                .child(
                    div()
                        .truncate()
                        .text_size(px(15.))
                        .font_weight(if chosen {
                            FontWeight::SEMIBOLD
                        } else {
                            FontWeight::NORMAL
                        })
                        .text_color(solid(title_color))
                        .child(say(title)),
                )
                .children(detail.map(|detail| {
                    div()
                        .truncate()
                        .text_size(px(13.))
                        .text_color(solid(look.palette.secondary))
                        .child(say(detail))
                })),
        )
        .child(sprung(check_id, look, if chosen { 1.0 } else { 0.0 }, {
            let accent = look.accent;
            move |at| {
                div()
                    .w(px(ICON))
                    .flex()
                    .justify_center()
                    .opacity(at.clamp(0.0, 1.0))
                    .child(icon(Icon::Read, px(ICON), solid(accent)))
            }
        }))
}

fn language_step(view: &Oobe, layout: Layout, cx: &mut Context<Oobe>) -> Vec<AnyElement> {
    let look = &view.look;
    let mut parts: Vec<AnyElement> = vec![
        intro(
            "Language and time zone",
            "The language the system and its apps show, and the clock's time zone. You can \
             change both later in Settings.",
            look,
            layout,
        )
        .into_any_element(),
    ];
    let languages = crate::app::flow::LANGUAGES;
    let chosen_language = view.flow.language.language;
    let mut language_island = island(look);
    for (ix, language) in languages.iter().enumerate() {
        language_island = language_island.child(row(
            look,
            layout,
            RowSpec {
                id: SharedString::from(format!("language-{ix}")),
                glyph: Some(Icon::Language),
                title: language.label.into(),
                detail: None,
                chosen: *language == chosen_language,
                ends: (ix == 0, ix + 1 == languages.len()),
            },
            cx,
            move |view, window, cx| view.select_language(*language, window, cx),
        ));
    }
    parts.push(language_island.into_any_element());
    parts.push(
        div()
            .px(px(ROW_PAD))
            .pt(px(4.))
            .text_size(px(12.))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(solid(look.accent_text))
            .child(say("Time zone").to_uppercase())
            .into_any_element(),
    );
    let zones = crate::app::flow::ZONES;
    let chosen_zone = view.flow.language.zone;
    let mut zones_island = island(look);
    for (ix, zone) in zones.iter().enumerate() {
        zones_island = zones_island.child(row(
            look,
            layout,
            RowSpec {
                id: SharedString::from(format!("zone-{ix}")),
                glyph: None,
                title: zone.label.into(),
                detail: None,
                chosen: *zone == chosen_zone,
                ends: (ix == 0, ix + 1 == zones.len()),
            },
            cx,
            move |view, _, cx| {
                let change = view.flow.choose_zone(*zone);
                view.settled(change, cx);
                view.apply_language(cx);
            },
        ));
    }
    parts.push(zones_island.into_any_element());
    if let Some(fault) = &view.flow.language_fault {
        parts.push(notice(look, fault.clone()).into_any_element());
    }
    parts
}

/// The Wi-Fi step: the intro and the status above a virtual list of
/// networks, which fills what is left of the window. A connected wired
/// interface is shown in the status too, even without Wi-Fi hardware.
fn wifi_body(view: &Oobe, layout: Layout, cx: &mut Context<Oobe>) -> Div {
    let look = &view.look;
    let now = view.now;
    let (dx, dy) = view.step_enter.offset(now);
    let op = view.step_enter.opacity(now);
    let wifi = &view.flow.wifi;
    let wired = wifi.state.wired.is_some();
    let available = wifi.state.available;
    let busy = wifi.state.scanning || wifi.joining.is_some();
    let status: SharedString = if let Some(name) = &wifi.state.connected {
        format!("{} {name}", say("Connected")).into()
    } else if wired && wifi.joining.is_none() {
        say("Connected via wired network")
    } else if wifi.joining.is_some() {
        say("Connecting…")
    } else if wifi.state.scanning {
        say("Scanning…")
    } else if available && wifi.state.networks.is_empty() {
        say("No networks found")
    } else {
        "".into()
    };
    let pulse = if busy && !look.reduced_motion() {
        let seconds = now.saturating_duration_since(view.started).as_secs_f32();
        0.55 + 0.45 * (seconds * 6.0).sin().abs()
    } else {
        1.0
    };
    let head = island(look)
        .px(px(ROW_PAD))
        .py(px(12.))
        .flex()
        .items_center()
        .gap(px(12.))
        .child(div().opacity(pulse).child(icon(
            if wired && wifi.state.connected.is_none() {
                Icon::Network
            } else {
                Icon::Wifi
            },
            px(ICON),
            solid(look.accent_text),
        )))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .text_size(px(15.))
                .child(status),
        )
        .when(available, |head| {
            head.child(
                button(
                    look,
                    layout,
                    "wifi-scan",
                    "Scan again",
                    false,
                    wifi.joining.is_none(),
                    cx,
                    |view, _, cx| view.scan(cx),
                )
                .flex_none(),
            )
        });
    let mut head_parts: Vec<AnyElement> = vec![
        intro(
            "Connect to a network",
            "Use a wired connection or join Wi-Fi to bring the device up to date now. You can \
             also go on and connect later.",
            look,
            layout,
        )
        .into_any_element(),
    ];
    if !available {
        if wired {
            head_parts.push(head.into_any_element());
        } else {
            head_parts
                .push(notice(look, "Wi-Fi is not available on this device").into_any_element());
        }
        return div()
            .flex_1()
            .min_h_0()
            .relative()
            .left(px(dx))
            .top(px(dy))
            .opacity(op)
            .flex()
            .flex_col()
            .gap(px(ISLAND_GAP))
            .py(px(ISLAND_GAP))
            .child(
                div().px(px(layout.inset)).child(
                    div()
                        .w_full()
                        .max_w(px(layout.column))
                        .mx_auto()
                        .flex()
                        .flex_col()
                        .gap(px(ISLAND_GAP))
                        .children(head_parts),
                ),
            );
    }
    head_parts.push(head.into_any_element());
    if let Some(fault) = &wifi.fault {
        head_parts.push(notice(look, fault.clone()).into_any_element());
    }
    if let Some(fault) = &wifi.scan_fault {
        head_parts.push(notice(look, fault.clone()).into_any_element());
    }

    let count = view.flow.wifi.state.networks.len();
    keep_count(&view.wifi_list, count);
    let list = island_list(
        &view.wifi_list,
        look,
        0.0,
        0.0,
        cx,
        move |view, ix, _window, cx| {
            let Some(network) = view.flow.wifi.state.networks.get(ix).cloned() else {
                return Item::None;
            };
            let count = view.flow.wifi.state.networks.len();
            let chosen = view.flow.wifi.state.connected.as_deref() == Some(network.name.as_str());
            let (row_op, row_dy) = row_enter(view, ix);
            let row = network_row(view, layout, ix, network, chosen, cx)
                .relative()
                .top(px(row_dy))
                .opacity(row_op);
            Item::row(Segment::at(ix, count), Some(ROW_PAD + TILE + ROW_GAP), row)
        },
    );
    div()
        .flex_1()
        .min_h_0()
        .relative()
        .left(px(dx))
        .top(px(dy))
        .opacity(op)
        .flex()
        .flex_col()
        .gap(px(ISLAND_GAP))
        .py(px(ISLAND_GAP))
        .child(
            div().px(px(layout.inset)).child(
                div()
                    .w_full()
                    .max_w(px(layout.column))
                    .mx_auto()
                    .flex()
                    .flex_col()
                    .gap(px(ISLAND_GAP))
                    .children(head_parts),
            ),
        )
        .child(
            div()
                .flex_1()
                .min_h_0()
                .w_full()
                .max_w(px(layout.column + 2.0 * CONTENT_EDGE))
                .mx_auto()
                .child(list),
        )
}

/// How far a Wi-Fi row has risen and faded in since its list arrived.
fn row_enter(view: &Oobe, ix: usize) -> (f32, f32) {
    if view.look.reduced_motion() {
        return (1.0, 0.0);
    }
    let scale = view.look.duration_scale.max(0.01);
    let elapsed = view
        .now
        .saturating_duration_since(view.wifi_enter)
        .as_secs_f32()
        * 1000.0;
    let delay = (ix.min(10) as f32) * 26.0 * scale;
    let span = 300.0 * scale;
    let t = ease_out_cubic(((elapsed - delay) / span).clamp(0.0, 1.0));
    (t, 14.0 * (1.0 - t))
}

fn network_row(
    view: &Oobe,
    layout: Layout,
    ix: usize,
    network: Network,
    chosen: bool,
    cx: &mut Context<Oobe>,
) -> Stateful<Div> {
    let look = &view.look;
    let glyph = match network.strength {
        0..=25 => Icon::WifiWeak,
        26..=60 => Icon::WifiFair,
        _ => Icon::WifiGood,
    };
    let count = view.flow.wifi.state.networks.len();
    row(
        look,
        layout,
        RowSpec {
            id: SharedString::from(format!("network-{ix}-{}", network.name)),
            glyph: Some(glyph),
            title: SharedString::from(network.name.clone()),
            detail: Some(say(if network.secured { "Secured" } else { "Open" })),
            chosen,
            ends: (ix == 0, ix + 1 == count),
        },
        cx,
        move |view, _, cx| view.choose_network(network.clone(), cx),
    )
}

fn updates_step(view: &Oobe, layout: Layout, cx: &mut Context<Oobe>) -> Div {
    let look = &view.look;
    if let Updates::Progress { done, total } = &view.flow.updates {
        let card = progress_card(view, *done, *total);
        return updates_page(view, layout, card, None, cx);
    }
    // Without a known network connection the step shows the offline state
    // before the user asks: no package manager is started for a download
    // that cannot happen. The service checks the route again when asked.
    let online = view.flow.online();
    let state = match (&view.flow.updates, online) {
        (Updates::Idle, false) | (Updates::Offline, false) => Updates::Offline,
        (Updates::Offline, true) => Updates::Idle,
        (state, _) => state.clone(),
    };
    let (line, fault): (&'static str, Option<String>) = match &state {
        Updates::Idle => ("Update the system now, or skip and do it later.", None),
        Updates::Checking => ("Checking…", None),
        Updates::Progress { .. } => unreachable!("progress returned above"),
        Updates::UpToDate => ("Everything is up to date", None),
        Updates::Finished => ("Updates installed", None),
        Updates::Unavailable => (
            "No supported package manager was found, so there is nothing to update here.",
            None,
        ),
        Updates::Offline => (
            "No network connection. Connect to a network to update, or skip for now.",
            None,
        ),
        Updates::Failed(why) => ("The update failed", Some(why.clone())),
    };
    let action = match &state {
        Updates::Idle => Some(button(
            look,
            layout,
            "updates-start",
            "Update now",
            true,
            true,
            cx,
            |view, _, cx| view.start_updates(cx),
        )),
        Updates::Offline | Updates::Failed(_) => Some(button(
            look,
            layout,
            "updates-retry",
            "Try again",
            false,
            true,
            cx,
            |view, _, cx| view.retry_updates(cx),
        )),
        _ => None,
    };
    let pulse = if view.flow.updates.busy() && !look.reduced_motion() {
        let seconds = view
            .now
            .saturating_duration_since(view.started)
            .as_secs_f32();
        0.55 + 0.45 * (seconds * 6.0).sin().abs()
    } else {
        1.0
    };
    let line_row = |stretch: bool| {
        let row = div().flex().items_center().gap(px(12.));
        let row = if stretch { row.flex_1().min_w_0() } else { row };
        row.child(
            div()
                .opacity(pulse)
                .child(icon(Icon::Update, px(ICON), solid(look.accent_text))),
        )
        .child(div().flex_1().min_w_0().text_size(px(15.)).child(say(line)))
    };
    let status = if layout.compact {
        island(look)
            .px(px(ROW_PAD))
            .py(px(14.))
            .flex()
            .flex_col()
            .gap(px(12.))
            .child(line_row(false))
            .children(action.map(|action| div().flex().child(action)))
    } else {
        island(look)
            .px(px(ROW_PAD))
            .py(px(14.))
            .flex()
            .items_center()
            .gap(px(12.))
            .child(line_row(true))
            .children(action.map(|action| action.flex_none()))
    };
    updates_page(view, layout, status, fault, cx)
}

fn updates_page(
    view: &Oobe,
    layout: Layout,
    card: Div,
    fault: Option<String>,
    cx: &mut Context<Oobe>,
) -> Div {
    let look = &view.look;
    let mut page = div()
        .flex()
        .flex_col()
        .gap(px(ISLAND_GAP))
        .child(intro(
            "Updates",
            "Bring the installed packages up to date before you start. This can take a while on \
             a fresh device.",
            look,
            layout,
        ))
        .child(card);
    if let Some(why) = fault {
        page = page.child(notice(look, why));
    }
    if !view.flow.update_log.is_empty() {
        page = page.child(update_log_island(view, layout, cx));
    }
    page
}

fn progress_card(view: &Oobe, done: u32, total: u32) -> Div {
    let look = &view.look;
    let seconds = view
        .now
        .saturating_duration_since(view.started)
        .as_secs_f32();
    let pulse = if !look.reduced_motion() {
        0.55 + 0.45 * (seconds * 6.0).sin().abs()
    } else {
        1.0
    };
    let bar = if total > 0 {
        let fraction = view.update_progress.value().clamp(0.0, 1.0);
        div()
            .h_full()
            .w(relative(fraction))
            .rounded_full()
            .bg(solid(look.accent))
    } else {
        // No total from this package manager: a segment slides back and
        // forth; with reduced motion it stays still at the start.
        let width = 0.35;
        let left = if look.reduced_motion() {
            0.0
        } else {
            let cycle = (seconds * 0.7).fract();
            let wave = 1.0 - (2.0 * cycle - 1.0).abs();
            (1.0 - width) * wave
        };
        div()
            .absolute()
            .h_full()
            .w(relative(width))
            .left(relative(left))
            .rounded_full()
            .bg(solid(look.accent))
    };
    let mut card = island(look)
        .px(px(ROW_PAD))
        .py(px(14.))
        .flex()
        .flex_col()
        .gap(px(10.))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(12.))
                .child(div().opacity(pulse).child(icon(
                    Icon::Update,
                    px(ICON),
                    solid(look.accent_text),
                )))
                .child(
                    div()
                        .flex_1()
                        .text_size(px(15.))
                        .child(say("Downloading and installing…")),
                ),
        )
        .child(
            div()
                .relative()
                .w_full()
                .h(px(6.))
                .rounded_full()
                .overflow_hidden()
                .bg(control_fill(look))
                .child(bar),
        );
    if total > 0 {
        card = card.child(
            div()
                .text_size(px(13.))
                .text_color(solid(look.palette.secondary))
                .child(format!("{done} / {total}")),
        );
    }
    card
}

/// The updates step's collapsible command-output box: the fixed commands
/// and the package manager's cleaned lines, in a virtualized list so a
/// long upgrade does not lay out every line.
fn update_log_island(view: &Oobe, layout: Layout, cx: &mut Context<Oobe>) -> Div {
    let look = &view.look;
    let open = view.flow.update_log.open;
    let hover = control_fill(look);
    let pressed = color(look.palette.foreground, PRESSED_FILL);
    let header = div()
        .id("update-log-toggle")
        .w_full()
        .h(px(if layout.compact { TOUCH } else { 44.0 }))
        .px(px(ROW_PAD))
        .flex()
        .items_center()
        .gap(px(10.))
        .rounded(px(look.group_radius()))
        .child(icon(Icon::Code, px(18.), solid(look.accent_text)))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .text_size(px(15.))
                .font_weight(FontWeight::MEDIUM)
                .child(say("Command output")),
        )
        .child(
            div()
                .text_size(px(13.))
                .text_color(solid(look.palette.secondary))
                .child(say(if open { "Hide" } else { "Show" })),
        )
        .child(icon(
            if open {
                Icon::ChevronUp
            } else {
                Icon::ChevronDown
            },
            px(18.),
            solid(look.palette.secondary),
        ))
        .when(!layout.compact, |d| {
            d.cursor_pointer().hover(move |s| s.bg(hover))
        })
        .active(move |s| s.bg(pressed))
        .on_click(cx.listener(|view, _, _, cx| view.toggle_update_log(cx)));
    let mut card = island(look)
        .flex()
        .flex_col()
        .overflow_hidden()
        .child(header);
    if open {
        let body = div()
            .mx(px(ROW_PAD))
            .mb(px(ROW_PAD))
            .h(px(if layout.compact { 150.0 } else { 190.0 }))
            .rounded(control_radius(look))
            .bg(control_fill(look))
            .overflow_hidden()
            .child(
                list(
                    view.update_log_list.clone(),
                    cx.processor(|view, ix, _window, _cx| {
                        let look = &view.look;
                        let line = view.flow.update_log.line(ix).unwrap_or("");
                        let ink = if line.starts_with("$ ") {
                            solid(look.accent_text)
                        } else {
                            solid(look.palette.secondary)
                        };
                        div()
                            .h(px(update_log::ROW_HEIGHT))
                            .w_full()
                            .flex()
                            .items_center()
                            .px(px(10.))
                            .font_family(view.mono_font.clone())
                            .text_size(px(12.))
                            .text_color(ink)
                            .truncate()
                            .child(SharedString::from(line.to_owned()))
                            .into_any_element()
                    }),
                )
                .size_full(),
            );
        card = card.child(body);
    }
    card
}

fn account_step(view: &Oobe, layout: Layout, cx: &mut Context<Oobe>) -> Vec<AnyElement> {
    let look = &view.look;
    let account = &view.flow.account;
    let mut parts: Vec<AnyElement> = vec![
        intro(
            "Your account",
            "The first account is an administrator: it can install software and change the \
             system. The system starts in it when setup is done.",
            look,
            layout,
        )
        .into_any_element(),
    ];
    if account.created {
        let (created_op, created_dy) = match view.created_at {
            Some(at) if !look.reduced_motion() => {
                let scale = look.duration_scale.max(0.01);
                let elapsed = view.now.saturating_duration_since(at).as_secs_f32() * 1000.0;
                let t = ease_out_cubic((elapsed / (420.0 * scale)).clamp(0.0, 1.0));
                (t, 14.0 * (1.0 - t))
            }
            _ => (1.0, 0.0),
        };
        parts.push(
            island(look)
                .relative()
                .top(px(created_dy))
                .opacity(created_op)
                .px(px(ROW_PAD))
                .py(px(16.))
                .flex()
                .items_center()
                .gap(px(ROW_GAP))
                .child(
                    div()
                        .size(px(TILE))
                        .rounded(px(nested_radius(look.group_radius(), ROW_PAD)))
                        .bg(control_fill(look))
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(icon(Icon::Person, px(ICON - 4.), solid(look.accent_text))),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .gap(px(2.))
                        .child(
                            div()
                                .truncate()
                                .text_size(px(15.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(SharedString::from(account.username.clone())),
                        )
                        .child(
                            div()
                                .text_size(px(13.))
                                .text_color(solid(look.palette.secondary))
                                .child(say("Account created")),
                        ),
                )
                .into_any_element(),
        );
    } else {
        let mut field = |field: Field,
                         label: &'static str,
                         hint: Option<&'static str>,
                         input: &gpui::Entity<TextInput>|
         -> Stateful<Div> {
            let row = div()
                .id(label)
                .px(px(ROW_PAD))
                .py(px(10.))
                .flex()
                .flex_col()
                .gap(px(6.))
                .child(
                    div()
                        .text_size(px(12.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(solid(look.accent_text))
                        .child(say(label).to_uppercase()),
                )
                .child(field_box(view, field, input.clone(), cx))
                .children(hint.map(|hint| {
                    div()
                        .text_size(px(12.))
                        .text_color(solid(look.palette.secondary))
                        .child(say(hint))
                }));
            if let Some(anchor) = view.field_anchor(field) {
                row.anchor_scroll(Some(anchor.clone()))
            } else {
                row
            }
        };
        let username_hint = account.username_hint();
        let password_hint = account.password_hint();
        let root_hint = account.root_password_hint();
        parts.push(
            island(look)
                .flex()
                .flex_col()
                .child(field(
                    Field::Username,
                    "Username",
                    Some("You sign in with this, and it names your home folder."),
                    &view.username,
                ))
                .child(field(
                    Field::RealName,
                    "Your name",
                    Some("Optional. The name the sign-in screen and apps show."),
                    &view.real_name,
                ))
                .children(username_hint.map(|fault| fault_box(look, fault)))
                .into_any_element(),
        );
        parts.push(
            island(look)
                .flex()
                .flex_col()
                .child(field(Field::Password, "Password", None, &view.password))
                .child(field(
                    Field::Again,
                    "Repeat the password",
                    None,
                    &view.again,
                ))
                .children(password_hint.map(|fault| fault_box(look, fault)))
                .into_any_element(),
        );
        parts.push(
            island(look)
                .flex()
                .flex_col()
                .child(
                    div()
                        .px(px(ROW_PAD))
                        .pt(px(14.))
                        .pb(px(4.))
                        .flex()
                        .items_center()
                        .gap(px(ROW_GAP))
                        .child(
                            div()
                                .size(px(TILE))
                                .rounded(px(nested_radius(look.group_radius(), ROW_PAD)))
                                .bg(control_fill(look))
                                .flex()
                                .items_center()
                                .justify_center()
                                .child(icon(Icon::Lock, px(ICON - 4.), solid(look.accent_text))),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .flex()
                                .flex_col()
                                .gap(px(2.))
                                .child(
                                    div()
                                        .text_size(px(15.))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .child(say("Root account")),
                                )
                                .child(
                                    div()
                                        .text_size(px(13.))
                                        .text_color(solid(look.palette.secondary))
                                        .child(say("Optional")),
                                ),
                        ),
                )
                .child(field(
                    Field::RootPassword,
                    "Root password",
                    None,
                    &view.root_password,
                ))
                .child(field(
                    Field::RootAgain,
                    "Repeat root password",
                    None,
                    &view.root_again,
                ))
                .children(root_hint.map(|fault| fault_box(look, fault)))
                .child(
                    div()
                        .px(px(ROW_PAD))
                        .pb(px(14.))
                        .text_size(px(12.))
                        .text_color(solid(look.palette.secondary))
                        .child(say(
                            "Leave the root password empty to keep root locked. The first \
                             account can use sudo.",
                        )),
                )
                .into_any_element(),
        );
        let fault = if account.busy {
            Some("Creating the user…".to_owned())
        } else {
            account.fault.as_ref().cloned()
        };
        if let Some(fault) = fault {
            parts.push(notice(look, fault).into_any_element());
        }
    }
    if let Some(fault) = &view.flow.start_fault {
        parts.push(notice(look, fault.clone()).into_any_element());
    }
    let _ = cx;
    parts
}

/// The Android-like gesture pill at the bottom edge: it hints that the
/// keyboard pulls up from there and widens and takes the accent while a
/// pull is in progress. It is paint-only, so the edge's gesture receives
/// the touch; it stays visible over a sheet or the keyboard.
fn osk_gesture_bar(view: &Oobe, layout: Layout, now: std::time::Instant) -> Div {
    let look = &view.look;
    let metrics = view.osk.metrics;
    let dragging = view.osk.dragging();
    let progress = view.osk.progress(now).clamp(0.0, 1.0);
    // Bottom gesture bar closed; the keyboard's top handle when it is up.
    let width = 104.0 - 68.0 * progress + if dragging { 10.0 * progress } else { 0.0 };
    let height = 4.0 + if dragging { 1.0 } else { 0.0 };
    let ink = if dragging {
        look.accent
    } else {
        lerp_rgb(look.palette.secondary, look.palette.foreground, progress)
    };
    let alpha = if dragging {
        0.62
    } else {
        0.42 - 0.18 * progress
    };
    let closed_bottom = layout.inset;
    let open_bottom = metrics.panel_height - metrics.handle * 0.5;
    let bottom = closed_bottom + (open_bottom - closed_bottom) * progress;
    div()
        .absolute()
        .left_0()
        .right_0()
        .bottom(px(bottom))
        .flex()
        .justify_center()
        .child(
            div()
                .w(px(width))
                .h(px(height))
                .rounded_full()
                .bg(color(ink, alpha)),
        )
}

/// The shared text input in its box, as Settings draws one. A password
/// field also carries a button that shows it in clear and covers it again,
/// so a mistyped password can be looked at rather than retyped.
fn field_box(
    view: &Oobe,
    field: Field,
    input: gpui::Entity<TextInput>,
    cx: &mut Context<Oobe>,
) -> Div {
    let look = &view.look;
    let secret = field.secret();
    let shown = view.revealed(field);
    let hover = color(look.palette.foreground, 0.06);
    let pressed = color(look.palette.foreground, PRESSED_FILL);
    let mut body = div()
        .w_full()
        .flex_none()
        .min_w_0()
        .h(px(TOUCH))
        .flex()
        .items_center()
        .gap(px(6.))
        .pl(px(11.))
        .rounded(control_radius(look))
        .bg(control_fill(look))
        .text_color(solid(look.palette.foreground))
        .child(
            denial_look_gpui::input::press_anywhere(div(), &input)
                .flex_1()
                .min_w_0()
                .h_full()
                .flex()
                .items_center()
                .text_color(solid(look.palette.foreground))
                .child(input),
        );
    if secret {
        body = body.child(
            div()
                .id(format!("reveal-{}", field.id()))
                .size(px(TOUCH - 8.0))
                .mr(px(4.))
                .flex_none()
                .flex()
                .items_center()
                .justify_center()
                .rounded_full()
                .cursor_pointer()
                .hover(move |s| s.bg(hover))
                .active(move |s| s.bg(pressed))
                .on_click(
                    cx.listener(move |view, _: &ClickEvent, _, cx| view.toggle_reveal(field, cx)),
                )
                .child(icon(
                    if shown { Icon::EyeOff } else { Icon::Eye },
                    px(ICON - 2.),
                    solid(if shown {
                        look.accent_text
                    } else {
                        look.palette.secondary
                    }),
                )),
        );
    } else {
        body = body.pr(px(11.));
    }
    body
}

/// A labelled button inside an island; not live shows faint and does nothing.
#[allow(clippy::too_many_arguments)]
fn button(
    look: &Look,
    layout: Layout,
    id: &'static str,
    label: impl Into<SharedString>,
    accent: bool,
    live: bool,
    cx: &mut Context<Oobe>,
    action: impl Fn(&mut Oobe, &mut Window, &mut Context<Oobe>) + 'static,
) -> Stateful<Div> {
    let foreground = look.palette.foreground;
    let ink = if accent { look.on_accent } else { foreground };
    let pressed = if accent {
        solid(lerp_rgb(look.accent, foreground, PRESSED_FILL))
    } else {
        color(foreground, PRESSED_FILL)
    };
    let under = if accent {
        solid(lerp_rgb(look.accent, foreground, PRESSED_FILL / 2.))
    } else {
        color(foreground, (CONTROL_FILL + PRESSED_FILL) / 2.)
    };
    let button = div()
        .id(id)
        .flex_1()
        .min_w_0()
        .h(px(TOUCH))
        .px(px(18.))
        .flex()
        .items_center()
        .justify_center()
        .gap(px(8.))
        .rounded(control_radius(look))
        .truncate()
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(solid(ink))
        .bg(if accent {
            solid(look.accent)
        } else {
            control_fill(look)
        })
        .child(say(label));
    if !live {
        return button.opacity(0.5);
    }
    button
        .when(!layout.compact, |d| {
            d.cursor_pointer().hover(move |s| s.bg(under))
        })
        .active(move |s| s.bg(pressed))
        .on_click(cx.listener(move |view, _: &ClickEvent, window, cx| {
            cx.stop_propagation();
            action(view, window, cx)
        }))
}

/// Previous / Next, as Welcome's commands.
fn commands(view: &Oobe, layout: Layout, cx: &mut Context<Oobe>) -> Div {
    let look = &view.look;
    let command = |button: Stateful<Div>| {
        let wrap = div().flex_1().flex().child(button);
        if layout.compact {
            wrap
        } else {
            wrap.max_w(px(COMMAND))
        }
    };
    let back = (view.flow.at > 0).then(|| {
        button(
            look,
            layout,
            "back",
            "Previous",
            false,
            true,
            cx,
            |view, window, cx| view.back(window, cx),
        )
    });
    let has_back = back.is_some();
    let onward = button(
        look,
        layout,
        "next",
        view.flow.onward(),
        true,
        view.flow.next_live(),
        cx,
        |view, window, cx| view.next(window, cx),
    );
    div()
        .flex()
        .when(has_back, |d| d.justify_between())
        .when(!has_back, |d| d.justify_end())
        .gap(px(if layout.compact { 10. } else { 16. }))
        .children(back.map(command))
        .child(command(onward))
}

/// The password sheet for a secured network: a bottom sheet on phones,
/// riding on the keyboard, and a centred island on the desktop.
fn sheet(
    view: &Oobe,
    network: Network,
    layout: Layout,
    progress: f32,
    cx: &mut Context<Oobe>,
) -> Stateful<Div> {
    let look = &view.look;
    let body = div()
        .flex()
        .flex_col()
        .gap(px(12.))
        .child(
            div()
                .text_size(px(18.))
                .font_weight(FontWeight::SEMIBOLD)
                .child(fill("Password for {name}", &[("name", &network.name)])),
        )
        .child(field_box(
            view,
            Field::WifiPassword,
            view.wifi_password.clone(),
            cx,
        ))
        .child(
            div()
                .flex()
                .gap(px(10.))
                .child(button(
                    look,
                    layout,
                    "sheet-cancel",
                    "Cancel",
                    false,
                    true,
                    cx,
                    |view, window, cx| view.dismiss_sheet(window, cx),
                ))
                .child(button(
                    look,
                    layout,
                    "sheet-join",
                    "Join",
                    true,
                    view.flow.wifi.joining.is_none(),
                    cx,
                    |view, window, cx| view.submit_wifi_password(window, cx),
                )),
        );
    if layout.compact {
        modal_sheet(look)
            .id("wifi-sheet")
            .w_full()
            .relative()
            .top(px(18.0 * (1.0 - progress)))
            .opacity(progress)
            .px(px(ROW_PAD))
            .pt(px(ROW_PAD))
            .pb(px(bottom_inset(layout.keyboard) + 8.0))
            .on_click(|_, _, cx| cx.stop_propagation())
            .child(body)
    } else {
        modal_island(look)
            .id("wifi-sheet")
            .w(px(420.))
            .max_w(px(layout.column))
            .p(px(ROW_PAD))
            .flex()
            .flex_col()
            .relative()
            .top(px(18.0 * (1.0 - progress)))
            .opacity(progress)
            .on_click(|_, _, cx| cx.stop_propagation())
            .child(body)
    }
}

/// The wizard's own on-screen keyboard: Denial's bottom panel and keycaps,
/// slid up from the bottom edge. It sits over the password sheet's modal
/// layer and keeps the field's focus.
fn osk_panel(view: &Oobe, cx: &mut Context<Oobe>) -> Stateful<Div> {
    let look = &view.look;
    let now = view.now;
    let osk = &view.osk;
    let metrics = osk.metrics;
    let progress = osk.progress(now);
    let layer = osk.layer;
    let rows = osk::rows(layer);
    let count = rows.len();
    modal_sheet(look)
        .id("osk")
        .absolute()
        .left_0()
        .right_0()
        .bottom(px(-metrics.panel_height * (1.0 - progress)))
        .h(px(metrics.panel_height))
        .flex()
        .flex_col()
        .overflow_hidden()
        .on_mouse_down(MouseButton::Left, |_, window, _| {
            window.prevent_default();
        })
        // The draggable top handle is the same gesture pill that sat at the
        // bottom before the panel rose; it is drawn over the panel by
        // `osk_gesture_bar`, so this row only reserves its grab area.
        .child(div().flex_none().h(px(metrics.handle)))
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(metrics.row_gap))
                .px(px(metrics.pad_x))
                .pt(px(metrics.pad_top))
                .pb(px(metrics.pad_bottom))
                .children(rows.iter().enumerate().map(|(row_ix, row)| {
                    let side = metrics.row_side(row);
                    div()
                        .flex()
                        .flex_none()
                        .items_stretch()
                        .gap(px(metrics.key_gap))
                        .h(px(metrics.row_height(row_ix, count)))
                        .pl(px(side))
                        .pr(px(side))
                        .children(
                            row.keys.iter().enumerate().map(|(key_ix, key)| {
                                osk_key(view, metrics, row_ix, key_ix, *key, cx)
                            }),
                        )
                })),
        )
}

fn osk_key(
    view: &Oobe,
    metrics: OskMetrics,
    row_ix: usize,
    key_ix: usize,
    key: Key,
    cx: &mut Context<Oobe>,
) -> Stateful<Div> {
    let look = &view.look;
    let fg = look.palette.foreground;
    let sec = look.palette.secondary;
    let control = key.control_kind();
    let shift = view.osk.shift;
    let locked = control == Some(Control::Shift) && shift == Shift::Locked;
    let selected = control == Some(Control::Shift) && shift.active();
    // A held key stays lit; a released one settles back through a small
    // springy overshoot, so even a quick tap reads as a press.
    let press = view.osk.key_press(key, view.now).clamp(-0.12, 1.0);
    let amount = press.max(0.0);
    let rebound = (-press).max(0.0);
    let ink = if locked {
        look.on_accent
    } else if selected {
        look.accent_text
    } else if control.is_some() {
        sec
    } else {
        fg
    };
    let ink = lerp_rgb(ink, look.on_accent, amount);
    let background = if locked {
        solid(look.accent)
    } else if selected {
        color(look.accent, 0.24)
    } else if control == Some(Control::Space) {
        color(fg, 0.14)
    } else if control.is_some() {
        color(fg, 0.04)
    } else {
        control_fill(look)
    };
    let content: AnyElement = match control {
        Some(Control::Shift) => {
            icon(Icon::ArrowUp, px(metrics.icon_size), solid(ink)).into_any_element()
        }
        Some(Control::Backspace) => {
            icon(Icon::Backspace, px(metrics.icon_size), solid(ink)).into_any_element()
        }
        Some(Control::Space) => div()
            .w(px(metrics.space_bar_w))
            .h(px(metrics.space_bar_h))
            .rounded_full()
            .bg(color(ink, 0.75))
            .into_any_element(),
        Some(Control::Enter) => say("Enter").into_any_element(),
        Some(Control::Symbols) => say("?123").into_any_element(),
        Some(Control::ExtraSymbols) => say("=<").into_any_element(),
        Some(Control::Letters) => say("ABC").into_any_element(),
        None => say(key.text(shift).unwrap_or("")).into_any_element(),
    };
    let id = SharedString::from(format!(
        "osk-{}-{}-{}",
        view.osk.layer.index(),
        row_ix,
        key_ix
    ));
    let radius = control_radius(look);
    let mut key_el = div()
        .id(id)
        .relative()
        .flex_grow(key.flex())
        .flex_basis(px(0.))
        .min_w_0()
        .rounded(radius)
        .bg(background)
        .border_1()
        .border_color(color(look.accent, 0.85 * amount))
        .text_color(solid(ink))
        .text_size(px(if control.is_some() {
            metrics.shortcut_text
        } else {
            metrics.key_text
        }))
        .font_weight(if control.is_some() {
            FontWeight::SEMIBOLD
        } else {
            FontWeight::MEDIUM
        })
        .flex()
        .items_center()
        .justify_center()
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(move |view, _, window, cx| {
                window.prevent_default();
                cx.stop_propagation();
                view.press_osk_key(key, window, cx);
            }),
        );
    if amount > 0.001 {
        key_el = key_el
            .shadow(vec![
                BoxShadow::new(px(0.), px(0.), color(look.accent, 0.26 * amount))
                    .blur_radius(px(12.))
                    .spread_radius(px(1.)),
            ])
            .child(
                div()
                    .absolute()
                    .inset_0()
                    .rounded(radius)
                    .bg(color(look.accent, 0.30 * amount)),
            );
    }
    key_el.child(
        div()
            .relative()
            .top(px(1.2 * amount - 0.8 * rebound))
            .flex()
            .items_center()
            .justify_center()
            .child(content),
    )
}

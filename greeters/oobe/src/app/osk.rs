//! The wizard's on-screen keyboard: Denial's software keyboard layout and
//! interaction, ported into GPUI so a touch-only device can type before any
//! Denial session exists.
//!
//! The layouts, Shift / Caps lock, layers, and key actions follow Denial's
//! `ShellOskPanel` and `OskLetterLayout` (US QWERTY, numbers and symbols).
//! Chinese input needs an input method service, which a greeter does not
//! have; the keyboard covers the ASCII letters, digits and symbols that
//! usernames, passwords and Wi-Fi keys use.
//!
//! Everything here is plain state and pure layout data, testable without a
//! window; [`crate::ui::osk`] draws it.

use std::time::Instant;

use denial_look::motion::{IN, OUT};
use denial_look::{Look, Tween, ease_out_cubic, lerp};

/// A text field the keyboard can type into.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Field {
    Username,
    RealName,
    Password,
    Again,
    RootPassword,
    RootAgain,
    WifiPassword,
}

impl Field {
    /// A stable name for element IDs.
    pub fn id(self) -> &'static str {
        match self {
            Field::Username => "username",
            Field::RealName => "real-name",
            Field::Password => "password",
            Field::Again => "again",
            Field::RootPassword => "root-password",
            Field::RootAgain => "root-again",
            Field::WifiPassword => "wifi-password",
        }
    }
}

/// Which layer of keys is shown.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Layer {
    Letters,
    Numbers,
    Symbols,
}

impl Layer {
    /// A stable number for element IDs, so a layer switch starts fresh
    /// key elements.
    pub fn index(self) -> usize {
        match self {
            Layer::Letters => 0,
            Layer::Numbers => 1,
            Layer::Symbols => 2,
        }
    }
}

/// Shift: off, for the next shifted key only, or locked (Caps lock).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shift {
    Off,
    Once,
    Locked,
}

impl Shift {
    pub fn active(self) -> bool {
        self != Shift::Off
    }
}

/// A non-character key.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Control {
    Shift,
    Symbols,
    ExtraSymbols,
    Letters,
    Space,
    Backspace,
    Enter,
}

/// One key. Flex is the key's share of its row, as in Denial's layout.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    Char {
        lower: &'static str,
        upper: &'static str,
        flex: u16,
    },
    Control {
        control: Control,
        flex: u16,
    },
}

impl Key {
    pub const fn ch(value: &'static str, flex: u16) -> Self {
        Self::Char {
            lower: value,
            upper: value,
            flex,
        }
    }

    pub const fn letter(lower: &'static str, upper: &'static str, flex: u16) -> Self {
        Self::Char { lower, upper, flex }
    }

    pub const fn control(control: Control, flex: u16) -> Self {
        Self::Control { control, flex }
    }

    pub fn flex(self) -> f32 {
        match self {
            Key::Char { flex, .. } | Key::Control { flex, .. } => f32::from(flex),
        }
    }

    pub fn control_kind(self) -> Option<Control> {
        match self {
            Key::Control { control, .. } => Some(control),
            Key::Char { .. } => None,
        }
    }

    /// Whether Shift changes what this key types.
    pub fn has_shift(self) -> bool {
        match self {
            Key::Char { lower, upper, .. } => lower != upper,
            Key::Control { .. } => false,
        }
    }

    /// What the key shows and types with `shift`.
    pub fn text(self, shift: Shift) -> Option<&'static str> {
        match self {
            Key::Char { lower, upper, .. } => Some(if shift.active() { upper } else { lower }),
            Key::Control { .. } => None,
        }
    }
}

/// A row of keys. `pad` is the inset at each side: below 1 it is a share
/// of the inner width (a shorter row lining up under a ten-letter row); at
/// or above 1 it is in lp, capped at Denial's share so short rows never
/// collapse.
#[derive(Clone, Copy, Debug)]
pub struct Row {
    pub keys: &'static [Key],
    pub pad: f32,
}

const QWERTY: &[Key] = &[
    Key::letter("q", "Q", 10),
    Key::letter("w", "W", 10),
    Key::letter("e", "E", 10),
    Key::letter("r", "R", 10),
    Key::letter("t", "T", 10),
    Key::letter("y", "Y", 10),
    Key::letter("u", "U", 10),
    Key::letter("i", "I", 10),
    Key::letter("o", "O", 10),
    Key::letter("p", "P", 10),
];

const ASDF: &[Key] = &[
    Key::letter("a", "A", 10),
    Key::letter("s", "S", 10),
    Key::letter("d", "D", 10),
    Key::letter("f", "F", 10),
    Key::letter("g", "G", 10),
    Key::letter("h", "H", 10),
    Key::letter("j", "J", 10),
    Key::letter("k", "K", 10),
    Key::letter("l", "L", 10),
];

const ZXCV: &[Key] = &[
    Key::control(Control::Shift, 15),
    Key::letter("z", "Z", 10),
    Key::letter("x", "X", 10),
    Key::letter("c", "C", 10),
    Key::letter("v", "V", 10),
    Key::letter("b", "B", 10),
    Key::letter("n", "N", 10),
    Key::letter("m", "M", 10),
    Key::control(Control::Backspace, 15),
];

const LETTER_BOTTOM: &[Key] = &[
    Key::control(Control::Symbols, 17),
    Key::ch(",", 10),
    Key::control(Control::Space, 46),
    Key::ch(".", 10),
    Key::control(Control::Enter, 17),
];

const LETTER_ROWS: [Row; 4] = [
    Row {
        keys: QWERTY,
        pad: 0.0,
    },
    Row {
        keys: ASDF,
        pad: 0.05,
    },
    Row {
        keys: ZXCV,
        pad: 0.0,
    },
    Row {
        keys: LETTER_BOTTOM,
        pad: 0.0,
    },
];

const NUMBER_ROW_1: &[Key] = &[
    Key::ch("1", 10),
    Key::ch("2", 10),
    Key::ch("3", 10),
    Key::ch("4", 10),
    Key::ch("5", 10),
    Key::ch("6", 10),
    Key::ch("7", 10),
    Key::ch("8", 10),
    Key::ch("9", 10),
    Key::ch("0", 10),
];

const NUMBER_ROW_2: &[Key] = &[
    Key::ch("@", 10),
    Key::ch("#", 10),
    Key::ch("$", 10),
    Key::ch("_", 10),
    Key::ch("&", 10),
    Key::ch("-", 10),
    Key::ch("+", 10),
    Key::ch("(", 10),
    Key::ch(")", 10),
];

const NUMBER_ROW_3: &[Key] = &[
    Key::control(Control::ExtraSymbols, 15),
    Key::ch("*", 10),
    Key::ch("\"", 10),
    Key::ch("'", 10),
    Key::ch(":", 10),
    Key::ch(";", 10),
    Key::ch("/", 10),
    Key::ch("\\", 10),
    Key::ch("!", 10),
    Key::ch("?", 10),
    Key::control(Control::Backspace, 15),
];

const NUMBER_BOTTOM: &[Key] = &[
    Key::control(Control::Letters, 17),
    Key::ch(",", 10),
    Key::control(Control::Space, 46),
    Key::ch(".", 10),
    Key::control(Control::Enter, 17),
];

const NUMBER_ROWS: [Row; 4] = [
    Row {
        keys: NUMBER_ROW_1,
        pad: 0.0,
    },
    Row {
        keys: NUMBER_ROW_2,
        pad: 28.0,
    },
    Row {
        keys: NUMBER_ROW_3,
        pad: 0.0,
    },
    Row {
        keys: NUMBER_BOTTOM,
        pad: 0.0,
    },
];

const SYMBOL_ROW_1: &[Key] = &[
    Key::ch("~", 10),
    Key::ch("`", 10),
    Key::ch("|", 10),
    Key::ch("^", 10),
    Key::ch("%", 10),
];

const SYMBOL_ROW_2: &[Key] = &[
    Key::ch("=", 10),
    Key::ch("<", 10),
    Key::ch(">", 10),
    Key::ch("[", 10),
    Key::ch("]", 10),
];

const SYMBOL_ROW_3: &[Key] = &[
    Key::control(Control::Symbols, 17),
    Key::ch("{", 10),
    Key::ch("}", 10),
    Key::control(Control::Backspace, 17),
];

const SYMBOL_ROWS: [Row; 4] = [
    Row {
        keys: SYMBOL_ROW_1,
        pad: 86.0,
    },
    Row {
        keys: SYMBOL_ROW_2,
        pad: 86.0,
    },
    Row {
        keys: SYMBOL_ROW_3,
        pad: 0.0,
    },
    Row {
        keys: NUMBER_BOTTOM,
        pad: 0.0,
    },
];

/// The rows of a layer.
pub fn rows(layer: Layer) -> &'static [Row] {
    match layer {
        Layer::Letters => &LETTER_ROWS,
        Layer::Numbers => &NUMBER_ROWS,
        Layer::Symbols => &SYMBOL_ROWS,
    }
}

/// What a key press asks the window to do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeyAction {
    Text(&'static str),
    Backspace,
    Enter,
}

/// How long between two Shift taps makes the second one Caps lock, as in
/// Denial's keyboard.
const SHIFT_DOUBLE_TAP_MS: u64 = 350;

/// The keyboard's state and its opening / closing motion.
pub struct Osk {
    pub layer: Layer,
    pub shift: Shift,
    last_shift: Option<Instant>,
    pub shown: bool,
    pub focus: Option<Field>,
    /// The panel's geometry for the current viewport, in lp.
    pub metrics: OskMetrics,
    from: f32,
    to: f32,
    motion: Tween,
}

impl Osk {
    pub fn new(look: &Look) -> Self {
        Self {
            layer: Layer::Letters,
            shift: Shift::Off,
            last_shift: None,
            shown: false,
            focus: None,
            metrics: OskMetrics::of(0.0, 0.0),
            from: 0.0,
            to: 0.0,
            motion: look.tween(0),
        }
    }

    /// Updates the geometry for the current viewport.
    pub fn fit(&mut self, width: f32, height: f32) {
        self.metrics = OskMetrics::of(width, height);
    }

    /// How much of the panel is up at `now`, `0..=1`.
    pub fn progress(&self, now: Instant) -> f32 {
        lerp(
            self.from,
            self.to,
            ease_out_cubic(self.motion.progress(now)),
        )
        .clamp(0.0, 1.0)
    }

    pub fn running(&self, now: Instant) -> bool {
        self.motion.running(now)
    }

    /// Whether any of the panel is still on screen, open or closing.
    pub fn visible(&self, now: Instant) -> bool {
        self.shown || self.progress(now) > 0.0
    }

    /// How much of the window the panel covers at `now`, in lp.
    pub fn visible_height(&self, now: Instant) -> f32 {
        if self.visible(now) {
            self.metrics.panel_height * self.progress(now)
        } else {
            0.0
        }
    }

    /// Starts opening; resets the layer and Shift for the field that took
    /// focus.
    pub fn show(&mut self, look: &Look, now: Instant) {
        let from = self.progress(now);
        self.from = from;
        self.to = 1.0;
        self.motion = look.tween(IN);
        self.shown = true;
        self.reset_keys();
    }

    /// Starts closing.
    pub fn hide(&mut self, look: &Look, now: Instant) {
        if !self.shown {
            return;
        }
        let from = self.progress(now);
        self.from = from;
        self.to = 0.0;
        self.motion = look.tween(OUT);
        self.shown = false;
        self.reset_keys();
    }

    /// Resets the keys when focus moves to another field.
    pub fn reset_keys(&mut self) {
        self.layer = Layer::Letters;
        self.shift = Shift::Off;
        self.last_shift = None;
    }

    /// Presses `key`: updates Shift and the layer, and returns what to type.
    pub fn press(&mut self, key: Key, now: Instant) -> Option<KeyAction> {
        match key {
            Key::Control { control, .. } => self.press_control(control, now),
            Key::Char { .. } => {
                let shift = self.shift;
                let text = key.text(shift)?;
                if shift == Shift::Once && key.has_shift() {
                    self.shift = Shift::Off;
                    self.last_shift = None;
                }
                Some(KeyAction::Text(text))
            }
        }
    }

    fn press_control(&mut self, control: Control, now: Instant) -> Option<KeyAction> {
        match control {
            Control::Shift => {
                let quick = self.last_shift.is_some_and(|last| {
                    now.saturating_duration_since(last).as_millis()
                        < u128::from(SHIFT_DOUBLE_TAP_MS)
                });
                self.last_shift = Some(now);
                self.shift = match (self.shift, quick) {
                    (Shift::Off, true) => Shift::Locked,
                    (Shift::Off, false) => Shift::Once,
                    (Shift::Once, true) => Shift::Locked,
                    (Shift::Once, false) => Shift::Off,
                    (Shift::Locked, _) => Shift::Off,
                };
                None
            }
            Control::Symbols => {
                self.set_layer(Layer::Numbers);
                None
            }
            Control::ExtraSymbols => {
                self.set_layer(Layer::Symbols);
                None
            }
            Control::Letters => {
                self.set_layer(Layer::Letters);
                None
            }
            Control::Space => {
                if self.layer != Layer::Letters {
                    self.set_layer(Layer::Letters);
                }
                Some(KeyAction::Text(" "))
            }
            Control::Backspace => {
                if self.shift == Shift::Once {
                    self.shift = Shift::Off;
                    self.last_shift = None;
                }
                Some(KeyAction::Backspace)
            }
            Control::Enter => {
                if self.shift == Shift::Once {
                    self.shift = Shift::Off;
                    self.last_shift = None;
                }
                Some(KeyAction::Enter)
            }
        }
    }

    fn set_layer(&mut self, layer: Layer) {
        self.layer = layer;
        self.shift = Shift::Off;
        self.last_shift = None;
    }
}

/// The keyboard's geometry for a viewport, in lp.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct OskMetrics {
    pub compact: bool,
    pub width: f32,
    pub height: f32,
    pub panel_height: f32,
    pub handle: f32,
    pub row_height: f32,
    pub tall_row_height: f32,
    pub key_gap: f32,
    pub row_gap: f32,
    pub pad_x: f32,
    pub pad_top: f32,
    pub pad_bottom: f32,
    pub key_text: f32,
    pub shortcut_text: f32,
    pub icon_size: f32,
    pub space_bar_w: f32,
    pub space_bar_h: f32,
}

/// Denial's handle above the keys.
const HANDLE: f32 = 24.0;
/// Every row but the bottom one is this much taller, as in Denial's panel.
const TALL_ROW: f32 = 1.067;
/// Denial's caps on the keys' share of the view.
const KEYS_MAX_HEIGHT: f32 = 338.0;
const SHORTEST_SIDE_SHARE: f32 = 0.30;
const LANDSCAPE_SHARE: f32 = 0.40;
/// Denial's cap on a shorter row's side inset, as a share of the keys.
const ROW_SIDE_MAX: f32 = 0.08;

impl OskMetrics {
    pub fn of(width: f32, height: f32) -> Self {
        let width = width.max(0.0);
        let height = height.max(0.0);
        let compact = width < 560.0 || height < 390.0;
        let touch = width < 600.0 || height < 600.0;
        let landscape = width > height;
        let share = if landscape {
            LANDSCAPE_SHARE
        } else {
            SHORTEST_SIDE_SHARE
        };
        let keys_height = (height * share).clamp(0.0, KEYS_MAX_HEIGHT);
        let key_gap = if compact { 5.0 } else { 6.0 };
        let row_gap = if compact { 6.0 } else { 7.0 };
        let pad_x = if compact { 8.0 } else { 12.0 };
        let pad_top = if compact { 4.0 } else { 6.0 };
        let pad_bottom = if touch {
            denial_look::mobile::GESTURE_INSET + 6.0
        } else {
            26.0
        };
        // Four rows, the bottom one at `row_height` and the others at
        // `TALL_ROW` times it.
        let units = 4.0 + 3.0 * (TALL_ROW - 1.0);
        let gaps = row_gap * 3.0;
        let max_row = if compact { 78.0 } else { 88.0 };
        let row_height = ((keys_height - gaps) / units).clamp(0.0, max_row);
        let tall_row_height = row_height * TALL_ROW;
        let body = HANDLE + pad_top + pad_bottom + row_height + tall_row_height * 3.0 + gaps;
        let panel_height = body.min(height);
        let key_text = (row_height * 0.38).clamp(16.0, 24.0);
        let shortcut_text = (row_height * 0.28).clamp(13.0, 17.0);
        let icon_size = (row_height * 0.42).clamp(18.0, 26.0);
        let space_bar_w = (row_height * 0.9).clamp(28.0, 54.0);
        let space_bar_h = (row_height * 0.08).clamp(3.0, 5.0);
        Self {
            compact,
            width,
            height,
            panel_height,
            handle: HANDLE,
            row_height,
            tall_row_height,
            key_gap,
            row_gap,
            pad_x,
            pad_top,
            pad_bottom,
            key_text,
            shortcut_text,
            icon_size,
            space_bar_w,
            space_bar_h,
        }
    }

    /// The height of row `ix` of `count` rows.
    pub fn row_height(&self, ix: usize, count: usize) -> f32 {
        if ix + 1 == count {
            self.row_height
        } else {
            self.tall_row_height
        }
    }

    pub fn inner_width(&self) -> f32 {
        (self.width - 2.0 * self.pad_x).max(0.0)
    }

    /// The side padding of `row` in pixels, lining shorter rows up under
    /// the longest one.
    pub fn row_side(&self, row: &Row) -> f32 {
        if row.pad <= 0.0 {
            return 0.0;
        }
        let inner = self.inner_width();
        if row.pad < 1.0 {
            inner * row.pad
        } else {
            row.pad.min(inner * ROW_SIDE_MAX)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layers_have_four_rows_and_the_expected_keys() {
        let letters = rows(Layer::Letters);
        assert_eq!(letters.len(), 4);
        assert_eq!(letters[0].keys.len(), 10);
        assert_eq!(letters[1].keys.len(), 9);
        assert_eq!(letters[2].keys.len(), 9);
        assert_eq!(letters[3].keys.len(), 5);
        assert!(letters[0].keys[0].text(Shift::Off) == Some("q"));
        assert!(letters[0].keys[0].text(Shift::Once) == Some("Q"));
        assert!(letters[0].keys[0].text(Shift::Locked) == Some("Q"));

        let numbers = rows(Layer::Numbers);
        assert_eq!(numbers[0].keys.len(), 10);
        assert!(
            numbers[0]
                .keys
                .iter()
                .any(|key| key.text(Shift::Off) == Some("0"))
        );
        assert!(
            numbers[1]
                .keys
                .iter()
                .any(|key| key.text(Shift::Off) == Some("@"))
        );
        assert!(
            numbers[2]
                .keys
                .iter()
                .any(|key| key.control_kind() == Some(Control::ExtraSymbols))
        );

        let symbols = rows(Layer::Symbols);
        assert_eq!(symbols.len(), 4);
        assert!(
            symbols[0]
                .keys
                .iter()
                .any(|key| key.text(Shift::Off) == Some("~"))
        );
        assert!(
            symbols[1]
                .keys
                .iter()
                .any(|key| key.text(Shift::Off) == Some("]"))
        );
        assert!(
            symbols[2]
                .keys
                .iter()
                .any(|key| key.text(Shift::Off) == Some("{"))
        );
    }

    #[test]
    fn shift_once_types_uppercase_then_releases() {
        let look = Look::from_settings(&serde_json::json!({}));
        let now = Instant::now();
        let mut osk = Osk::new(&look);
        let shift = Key::control(Control::Shift, 15);
        let q = Key::letter("q", "Q", 10);

        assert_eq!(osk.press(shift, now), None);
        assert_eq!(osk.shift, Shift::Once);
        assert_eq!(osk.press(q, now), Some(KeyAction::Text("Q")));
        assert_eq!(osk.shift, Shift::Off);
        assert_eq!(osk.press(q, now), Some(KeyAction::Text("q")));
    }

    #[test]
    fn double_tap_shift_locks_and_third_tap_clears() {
        let look = Look::from_settings(&serde_json::json!({}));
        let now = Instant::now();
        let mut osk = Osk::new(&look);
        let shift = Key::control(Control::Shift, 15);
        let a = Key::letter("a", "A", 10);

        osk.press(shift, now);
        osk.press(shift, now + std::time::Duration::from_millis(100));
        assert_eq!(osk.shift, Shift::Locked);
        assert_eq!(osk.press(a, now), Some(KeyAction::Text("A")));
        assert_eq!(osk.shift, Shift::Locked);
        osk.press(shift, now);
        assert_eq!(osk.shift, Shift::Off);
        assert_eq!(osk.press(a, now), Some(KeyAction::Text("a")));
    }

    #[test]
    fn punctuation_does_not_consume_shift_once() {
        let look = Look::from_settings(&serde_json::json!({}));
        let now = Instant::now();
        let mut osk = Osk::new(&look);
        let shift = Key::control(Control::Shift, 15);
        let comma = Key::ch(",", 10);
        let a = Key::letter("a", "A", 10);
        osk.press(shift, now);
        assert_eq!(osk.press(comma, now), Some(KeyAction::Text(",")));
        assert_eq!(osk.shift, Shift::Once);
        assert_eq!(osk.press(a, now), Some(KeyAction::Text("A")));
    }

    #[test]
    fn layers_switch_and_space_returns_to_letters() {
        let look = Look::from_settings(&serde_json::json!({}));
        let now = Instant::now();
        let mut osk = Osk::new(&look);
        let symbols = Key::control(Control::Symbols, 17);
        let extra = Key::control(Control::ExtraSymbols, 15);
        let letters = Key::control(Control::Letters, 17);
        let space = Key::control(Control::Space, 46);

        osk.press(symbols, now);
        assert_eq!(osk.layer, Layer::Numbers);
        osk.press(extra, now);
        assert_eq!(osk.layer, Layer::Symbols);
        osk.press(space, now);
        assert_eq!(osk.layer, Layer::Letters);
        assert_eq!(osk.press(space, now), Some(KeyAction::Text(" ")));
        osk.press(symbols, now);
        osk.press(letters, now);
        assert_eq!(osk.layer, Layer::Letters);
    }

    #[test]
    fn backspace_and_enter_release_shift_once() {
        let look = Look::from_settings(&serde_json::json!({}));
        let now = Instant::now();
        let mut osk = Osk::new(&look);
        let shift = Key::control(Control::Shift, 15);
        let backspace = Key::control(Control::Backspace, 15);
        let enter = Key::control(Control::Enter, 17);

        osk.press(shift, now);
        assert_eq!(osk.press(backspace, now), Some(KeyAction::Backspace));
        assert_eq!(osk.shift, Shift::Off);
        osk.press(shift, now);
        assert_eq!(osk.press(enter, now), Some(KeyAction::Enter));
        assert_eq!(osk.shift, Shift::Off);
    }

    #[test]
    fn metrics_fit_phone_and_desktop_viewports() {
        for (width, height) in [
            (390.0, 844.0),
            (844.0, 390.0),
            (1024.0, 768.0),
            (1280.0, 800.0),
        ] {
            let metrics = OskMetrics::of(width, height);
            assert!(metrics.panel_height > 0.0);
            assert!(metrics.panel_height <= height);
            assert!(metrics.row_height > 0.0);
            assert!(metrics.tall_row_height >= metrics.row_height);
            assert!(metrics.key_text >= 16.0);
            for row in rows(Layer::Letters) {
                let side = metrics.row_side(row);
                assert!(side >= 0.0);
                assert!(side < metrics.inner_width());
            }
            for row in rows(Layer::Numbers) {
                let side = metrics.row_side(row);
                assert!(side <= metrics.inner_width() * ROW_SIDE_MAX + 0.01);
            }
        }
    }

    #[test]
    fn panel_shows_and_hides_over_its_motion() {
        let look = Look::from_settings(&serde_json::json!({}));
        let now = Instant::now();
        let mut osk = Osk::new(&look);
        osk.fit(390.0, 844.0);
        assert!(!osk.visible(now));
        assert_eq!(osk.visible_height(now), 0.0);

        osk.show(&look, now);
        assert!(osk.visible(now));
        assert!(osk.running(now));
        assert_eq!(osk.layer, Layer::Letters);
        assert_eq!(
            osk.visible_height(now + std::time::Duration::from_millis(400)),
            osk.metrics.panel_height
        );

        osk.hide(&look, now);
        assert!(!osk.shown);
        assert_eq!(
            osk.visible_height(now + std::time::Duration::from_millis(400)),
            0.0
        );
        assert!(!osk.visible(now + std::time::Duration::from_millis(400)));
    }

    #[test]
    fn metrics_include_the_handle_and_safe_bottom() {
        let phone = OskMetrics::of(390.0, 844.0);
        assert!(phone.compact);
        assert!(phone.panel_height > phone.handle + phone.row_height);
        assert!(phone.pad_bottom > denial_look::mobile::GESTURE_INSET);

        let desktop = OskMetrics::of(1280.0, 800.0);
        assert!(!desktop.compact);
        assert!(desktop.pad_bottom < denial_look::mobile::GESTURE_INSET);
        assert!(desktop.panel_height <= desktop.height);
    }
}

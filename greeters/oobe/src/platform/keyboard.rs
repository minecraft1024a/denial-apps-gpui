//! Whether the device has a physical keyboard, so a device with one does
//! not get the wizard's on-screen keyboard. The kernel lists every input
//! device under `/sys/class/input`, with its key bitmap; a device that
//! carries the letter keys of a typing keyboard is one. Virtual devices a
//! host may create (uinput, sway, ...) are left out so they cannot hide the
//! keyboard on a touch-only phone.

use std::fs;
use std::path::Path;

/// Linux key codes (`input-event-codes.h`).
const KEY_BACKSPACE: u32 = 14;
const KEY_ENTER: u32 = 28;
const KEY_A: u32 = 30;
const KEY_Z: u32 = 44;
const KEY_SPACE: u32 = 57;

/// Names that are not a keyboard a person types on.
const NOT_A_KEYBOARD: &[&str] = &[
    "virtual",
    "uinput",
    "button",
    "gpio",
    "power",
    "sleep",
    "lid",
    "video",
    "hotkey",
    "consumer control",
    "pc speaker",
    "touchscreen",
    "touchpad",
    "camera",
    "xwayland",
    "sway",
    "wayland",
    "denial",
];

/// Whether a physical keyboard is attached, read once at start.
pub fn present() -> bool {
    present_in(Path::new("/sys/class/input"))
}

fn present_in(dir: &Path) -> bool {
    let Ok(entries) = fs::read_dir(dir) else {
        return false;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if !name.starts_with("input") {
            continue;
        }
        let path = entry.path();
        let device = fs::read_to_string(path.join("name")).unwrap_or_default();
        let keys = fs::read_to_string(path.join("capabilities/key")).unwrap_or_default();
        let words: Vec<&str> = keys.split_whitespace().collect();
        if is_keyboard(&device, &words) {
            return true;
        }
    }
    false
}

/// Whether `device`, whose key bitmap is `words`, is a typing keyboard.
fn is_keyboard(device: &str, words: &[&str]) -> bool {
    let name = device.trim().to_lowercase();
    if NOT_A_KEYBOARD.iter().any(|word| name.contains(word)) {
        return false;
    }
    [KEY_BACKSPACE, KEY_ENTER, KEY_A, KEY_Z, KEY_SPACE]
        .into_iter()
        .all(|code| has_key(words, code))
}

/// The kernel prints a key bitmap as 64-bit hexadecimal words, the highest
/// first, without leading zeroes.
fn has_key(words: &[&str], code: u32) -> bool {
    let index = words.len() as i64 - 1 - i64::from(code / 64);
    if index < 0 {
        return false;
    }
    let word = u64::from_str_radix(words[index as usize], 16).unwrap_or(0);
    (word >> (code % 64)) & 1 != 0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_typing_keyboard_is_found() {
        // KEY_BACKSPACE, KEY_ENTER, KEY_A, KEY_Z and KEY_SPACE set.
        let words = ["0", "0", "0", "200100050004000"];
        assert!(is_keyboard("AT Translated Set 2 keyboard", &words));
        assert!(is_keyboard("USB Keyboard", &words));
    }

    #[test]
    fn a_power_button_is_not_a_keyboard() {
        // KEY_POWER (116) alone.
        let words = ["0", "0", "10000000000000", "0"];
        assert!(!is_keyboard("Power Button", &words));
    }

    #[test]
    fn virtual_devices_are_left_out() {
        let words = ["0", "0", "0", "200100050004000"];
        assert!(!is_keyboard("sway virtual keyboard", &words));
        assert!(!is_keyboard("uinput keyboard", &words));
    }
}

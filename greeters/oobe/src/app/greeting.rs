//! The welcome greeting: the current system language's greeting stays in
//! the middle, while other languages are born on a ring around it, drift
//! outward, fade as they get further away, and then jump back to the ring
//! as another language.
//!
//! Everything is a pure function of the frame's `Instant`, so the view
//! stays a function of state and the math is testable without a compositor.
//! Reduced motion keeps only the middle greeting.

use std::time::Instant;

use denial_look::words::Language;
use denial_look::{Look, ease_out_cubic};

/// The greetings, in the order shown. Each is written in its own language
/// and script; none is translated by the app.
pub const GREETINGS: &[&str] = &[
    "Hello",
    "你好",
    "Bonjour",
    "Hola",
    "こんにちは",
    "Привет",
    "안녕하세요",
    "Hallo",
    "Ciao",
    "Olá",
    "Привіт",
    "Merhaba",
    "नमस्ते",
    "Γειά σου",
];

/// How many greetings drift around the middle at once.
pub const SATELLITES: usize = 9;

/// How long a greeting takes to travel from the ring around the middle to
/// the edge and vanish, before Denial's duration scale.
const CYCLE: f32 = 2800.0;
/// How long the middle greeting takes to fade in at the start.
const APPEAR: f32 = 500.0;
/// How far the middle greeting rises into place.
const RISE: f32 = 12.0;

const TAU: f32 = std::f32::consts::TAU;

/// The greeting the middle shows: the language the wizard is in.
pub fn center_greeting(language: Language) -> &'static str {
    match language {
        Language::Chinese => "你好",
        Language::English => "Hello",
    }
}

/// What the greeting in the middle shows at one frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Frame {
    pub text: &'static str,
    pub opacity: f32,
    /// How far below its resting place it sits.
    pub dy: f32,
}

/// One of the greetings drifting around the middle.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Satellite {
    pub text: &'static str,
    /// Direction from the centre, in radians.
    pub angle: f32,
    /// How far out from the inner ring it has travelled, `0..=1`.
    pub spread: f32,
    pub opacity: f32,
}

/// When the welcome greeting began, and the language it greets in.
#[derive(Clone, Copy, Debug)]
pub struct Greeting {
    started: Instant,
    language: Language,
}

impl Greeting {
    pub fn start(now: Instant, language: Language) -> Self {
        Self {
            started: now,
            language,
        }
    }

    /// Follows a language chosen in the language step.
    pub fn set_language(&mut self, language: Language) {
        self.language = language;
    }

    /// The greeting in the middle at `now`: always the current system
    /// language's, rising and fading into place once at the start.
    pub fn frame(&self, now: Instant, look: &Look) -> Frame {
        let text = center_greeting(self.language);
        if look.reduced_motion() {
            return Frame {
                text,
                opacity: 1.0,
                dy: 0.0,
            };
        }
        let scale = look.duration_scale.max(0.01);
        let elapsed = self.elapsed_ms(now);
        let t = (elapsed / (APPEAR * scale)).clamp(0.0, 1.0);
        let eased = ease_out_cubic(t);
        Frame {
            text,
            opacity: eased,
            dy: RISE * (1.0 - eased),
        }
    }

    /// Satellite `slot` at `now`, or `None` when motion is reduced.
    ///
    /// Each slot starts on the inner ring around the middle, travels
    /// outward while fading, and at the end of its cycle jumps back to the
    /// inner ring as a different language, never the middle one.
    pub fn satellite(&self, slot: usize, now: Instant, look: &Look) -> Option<Satellite> {
        if look.reduced_motion() || slot >= SATELLITES {
            return None;
        }
        let scale = look.duration_scale.max(0.01);
        let cycle_ms = CYCLE * scale;
        let elapsed = self.elapsed_ms(now);
        let turn = elapsed / cycle_ms + slot as f32 / SATELLITES as f32;
        let cycle = turn.floor() as u64;
        let phase = turn - turn.floor();

        // Each cycle shifts every slot by 4 among the 13 other languages:
        // within a cycle the slots show distinct languages, and on the next
        // cycle every slot has jumped to a different one.
        let center = center_greeting(self.language);
        let offset = GREETINGS
            .iter()
            .position(|text| *text == center)
            .unwrap_or(0);
        let others = (GREETINGS.len() - 1) as u32;
        let pick = (slot as u32 + cycle as u32 * 4) % others;
        let pick = pick as usize;
        let index = if pick < offset { pick } else { pick + 1 };
        let text = GREETINGS[index];

        // A deterministic angle per slot and cycle, near an even spread
        // around the circle so they do not pile up on one side.
        let jitter = hash(slot as u64, cycle) * (0.6 / SATELLITES as f32);
        let angle = (slot as f32 / SATELLITES as f32 + jitter + cycle as f32 * 0.13) * TAU;

        let fade_in = (phase / 0.14).clamp(0.0, 1.0);
        let fade_out = ((1.0 - phase) / 0.82).clamp(0.0, 1.0);
        let opacity = 0.85 * fade_in * fade_out.powf(1.3);
        Some(Satellite {
            text,
            angle,
            spread: phase,
            opacity,
        })
    }

    /// Whether the greeting needs frames: it does while motion is allowed.
    pub fn running(&self, look: &Look) -> bool {
        !look.reduced_motion()
    }

    fn elapsed_ms(&self, now: Instant) -> f32 {
        now.saturating_duration_since(self.started).as_secs_f32() * 1000.0
    }
}

/// A small deterministic hash in `0..1`.
fn hash(slot: u64, cycle: u64) -> f32 {
    let mut x = slot
        .wrapping_mul(0x9E37_79B9_7F4A_7C15)
        .wrapping_add(cycle.wrapping_mul(0xBF58_476D_1CE4_E5B9));
    x ^= x >> 30;
    x = x.wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x ^= x >> 27;
    x = x.wrapping_mul(0x94D0_49BB_1331_11EB);
    x ^= x >> 31;
    (x >> 40) as f32 / (1u32 << 24) as f32
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    #[test]
    fn reduced_motion_keeps_only_the_middle_greeting() {
        let mut look = Look::load();
        look.duration_scale = 0.0;
        let greeting = Greeting::start(Instant::now(), Language::English);
        let frame = greeting.frame(Instant::now(), &look);
        assert_eq!(frame.text, center_greeting(Language::English));
        assert_eq!(frame.opacity, 1.0);
        assert_eq!(frame.dy, 0.0);
        assert!(greeting.satellite(0, Instant::now(), &look).is_none());
        assert!(!greeting.running(&look));
    }

    #[test]
    fn the_middle_keeps_the_current_language() {
        let mut look = Look::load();
        look.duration_scale = 1.0;
        let start = Instant::now();
        let greeting = Greeting::start(start, Language::English);
        let center = center_greeting(Language::English);
        for ms in [0, 100, 250, 600, 3_000, 12_345] {
            let frame = greeting.frame(start + Duration::from_millis(ms), &look);
            assert_eq!(frame.text, center);
        }
        let early = greeting.frame(start, &look);
        assert!(early.opacity < 0.01, "{}", early.opacity);
        assert!(early.dy > 0.0);
        let settled = greeting.frame(start + Duration::from_millis(600), &look);
        assert_eq!(settled.opacity, 1.0);
        assert_eq!(settled.dy, 0.0);
        assert!(greeting.running(&look));
    }

    #[test]
    fn satellites_spread_out_fade_and_jump_to_another_language() {
        let mut look = Look::load();
        look.duration_scale = 1.0;
        let start = Instant::now();
        let greeting = Greeting::start(start, Language::English);
        let center = center_greeting(Language::English);
        let mut previous: Option<Satellite> = None;
        let mut saw_outward = false;
        let mut saw_teleport = false;
        let mut saw_faded_at_edge = false;
        for ms in (0..12_000u64).step_by(20) {
            let sat = greeting
                .satellite(0, start + Duration::from_millis(ms), &look)
                .expect("a satellite while motion is allowed");
            assert_ne!(
                sat.text, center,
                "the middle language never leaves the middle"
            );
            assert!((0.0..=0.85).contains(&sat.opacity), "{}", sat.opacity);
            assert!((0.0..=1.0).contains(&sat.spread), "{}", sat.spread);
            if sat.spread > 0.9 {
                saw_faded_at_edge |= sat.opacity < 0.2;
            }
            if let Some(before) = previous {
                if sat.text != before.text {
                    assert!(
                        sat.spread < before.spread,
                        "a new language starts back at the inner ring"
                    );
                    saw_teleport = true;
                } else if sat.spread > before.spread + 0.001 {
                    saw_outward = true;
                }
            }
            previous = Some(sat);
        }
        assert!(saw_outward, "satellites drift outward");
        assert!(saw_teleport, "satellites jump to another language");
        assert!(saw_faded_at_edge, "they fade out at the edge");
        assert!(greeting.satellite(SATELLITES, start, &look).is_none());
    }
}

//! The updates step's command-output box: a bounded buffer of the package
//! manager's lines and whether the user has it open. The view virtualizes
//! the lines with GPUI's list, so this only holds strings.

use denial_greeter_oobe_protocol::terminal_line;

/// The most lines kept; older lines are dropped in batches after this.
pub const MAX_LINES: usize = 1000;
/// How many oldest lines go when the buffer is full.
const DROP_LINES: usize = 250;
/// The most characters a line may have after cleaning.
const MAX_CHARS: usize = 500;
/// One line's height in the output box, for the virtualized list.
pub const ROW_HEIGHT: f32 = 18.0;

/// What [`UpdateLog::push`] did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Push {
    /// An empty line was ignored.
    Ignored,
    /// One line was added at the end.
    Added,
    /// One line was added and the oldest lines were dropped, so the view
    /// must reset its list instead of splicing.
    Trimmed,
}

/// The updates step's log and whether its box is open.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct UpdateLog {
    pub open: bool,
    lines: Vec<String>,
}

impl UpdateLog {
    pub fn toggle(&mut self) {
        self.open = !self.open;
    }

    pub fn clear(&mut self) {
        self.lines.clear();
    }

    pub fn len(&self) -> usize {
        self.lines.len()
    }

    pub fn is_empty(&self) -> bool {
        self.lines.is_empty()
    }

    pub fn line(&self, ix: usize) -> Option<&str> {
        self.lines.get(ix).map(String::as_str)
    }

    /// Adds one cleaned line; empty lines are ignored.
    pub fn push(&mut self, line: &str) -> Push {
        let cleaned = terminal_line(line, MAX_CHARS);
        if cleaned.is_empty() {
            return Push::Ignored;
        }
        if self.lines.len() >= MAX_LINES {
            self.lines.drain(..DROP_LINES);
            self.lines.push(cleaned);
            Push::Trimmed
        } else {
            self.lines.push(cleaned);
            Push::Added
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_are_cleaned_and_bounded() {
        let mut log = UpdateLog::default();
        assert_eq!(log.push(""), Push::Ignored);
        assert_eq!(log.push("   "), Push::Ignored);
        assert_eq!(
            log.push("\x1b[32m( 1/2) upgrading bash\x1b[0m\r"),
            Push::Added
        );
        assert_eq!(log.len(), 1);
        assert_eq!(log.line(0), Some("( 1/2) upgrading bash"));
        let long = "x".repeat(700);
        assert_eq!(log.push(&long), Push::Added);
        assert_eq!(log.line(1).unwrap().chars().count(), MAX_CHARS + 1);
        assert!(log.line(1).unwrap().ends_with('…'));
    }

    #[test]
    fn old_lines_are_dropped_in_batches() {
        let mut log = UpdateLog::default();
        for ix in 0..MAX_LINES {
            assert_eq!(log.push(&format!("line {ix}")), Push::Added);
        }
        assert_eq!(log.len(), MAX_LINES);
        assert_eq!(log.push("newest"), Push::Trimmed);
        assert_eq!(log.len(), MAX_LINES - DROP_LINES + 1);
        assert_eq!(log.line(0), Some(format!("line {DROP_LINES}").as_str()));
        assert_eq!(log.line(log.len() - 1), Some("newest"));
        log.clear();
        assert!(log.is_empty());
    }

    #[test]
    fn the_box_toggles_and_starts_closed() {
        let mut log = UpdateLog::default();
        assert!(!log.open);
        log.toggle();
        assert!(log.open);
        log.toggle();
        assert!(!log.open);
    }
}

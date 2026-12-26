//! The contract between the wizard (`denial-oobe`, the `greeter` user) and
//! the root service (`denial-oobe-service`): the D-Bus name and path, the
//! status words every method answers with, and the rules a request must
//! pass before either side acts on it.
//!
//! Keeping both sides on one crate means the wizard and the service cannot
//! drift apart on a status word or a name rule; it has no dependencies and
//! nothing in it touches the system.

/// The service's name on the system bus.
pub const NAME: &str = "org.denialwm.Oobe1";
/// The service's object.
pub const PATH: &str = "/org/denialwm/Oobe1";

/// The interface the service exports.
pub const INTERFACE: &str = "org.denialwm.Oobe1";

/// What the service says in its status strings.
pub mod said {
    pub const OK: &str = "ok";
    pub const TAKEN: &str = "taken";
    pub const UNAVAILABLE: &str = "unavailable";
    pub const CHECKING: &str = "checking";
    pub const UP_TO_DATE: &str = "up-to-date";
    pub const FINISHED: &str = "finished";
    pub const FAILED: &str = "failed";

    /// `progress <done> <total>`. A `total` of `0` means the package
    /// manager does not report a count: the wizard shows an indeterminate
    /// bar and ignores `done`.
    pub fn progress(done: u32, total: u32) -> String {
        format!("progress {done} {total}")
    }

    /// `failed <why>`.
    pub fn failed(why: impl std::fmt::Display) -> String {
        format!("{FAILED} {why}")
    }

    /// Parses a `progress` line; `None` for any other status.
    pub fn numbers(status: &str) -> Option<(u32, u32)> {
        let mut words = status.split(' ');
        if words.next() != Some("progress") {
            return None;
        }
        let done = words.next()?.parse().ok()?;
        let total = words.next()?.parse().ok()?;
        Some((done, total))
    }

    /// The text after `failed `, when `status` is a failure.
    pub fn failure(status: &str) -> Option<&str> {
        status
            .strip_prefix(FAILED)
            .map(str::trim_start)
            .filter(|rest| !rest.is_empty())
    }
}

/// Why a login name cannot be used.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NameFault {
    Empty,
    TooLong,
    /// Does not start with a lowercase letter.
    Start,
    /// Holds a character other than a lowercase letter, a digit, `_` or `-`.
    Character(char),
    /// Ends with a hyphen or an underscore.
    End,
}

impl NameFault {
    /// The fault as a sentence, in English; the view translates it.
    pub fn message(self) -> &'static str {
        match self {
            NameFault::Empty => "Enter a username",
            NameFault::TooLong => "The username is too long (32 characters at most)",
            NameFault::Start => "The username must start with a letter",
            NameFault::Character(_) => "Use lowercase letters, digits, - or _ only",
            NameFault::End => "The username cannot end with - or _",
        }
    }
}

/// The rules `useradd` and the shadow-utils NAME_REGEX apply, so a name the
/// service would refuse is refused by the wizard first, with the reason.
pub fn check_name(name: &str) -> Result<(), NameFault> {
    let bytes = name.as_bytes();
    if bytes.is_empty() {
        return Err(NameFault::Empty);
    }
    if bytes.len() > 32 {
        return Err(NameFault::TooLong);
    }
    if !bytes[0].is_ascii_lowercase() {
        return Err(NameFault::Start);
    }
    if let Some(bad) = bytes
        .iter()
        .find(|byte| !byte.is_ascii_lowercase() && !byte.is_ascii_digit() && !b"_-".contains(byte))
    {
        return Err(NameFault::Character(*bad as char));
    }
    if name.ends_with('-') || name.ends_with('_') {
        return Err(NameFault::End);
    }
    Ok(())
}

/// Whether `real_name` is acceptable as the GECOS comment: no control
/// characters (a newline would confuse a passwd line) and at most 128 bytes.
pub fn check_real_name(name: &str) -> Result<(), &'static str> {
    if name.len() > 128 {
        return Err("The name is too long (128 characters at most)");
    }
    if name.chars().any(char::is_control) {
        return Err("The name cannot contain control characters");
    }
    Ok(())
}

/// Whether a password can be sent to `chpasswd`: not empty, not absurdly
/// long, and no line break (which would split the `user:password` line).
pub fn check_password(password: &str) -> Result<(), &'static str> {
    if password.is_empty() {
        return Err("Enter a password");
    }
    if password.len() > 1024 {
        return Err("The password is too long");
    }
    if password.contains(['\n', '\r']) {
        return Err("The password cannot contain a line break");
    }
    Ok(())
}

/// Overwrites a secret's bytes with zeroes and releases the buffer, so a
/// password is not left in freed memory after it has been used.
pub fn wipe(secret: &mut String) {
    // SAFETY: replacing every byte with NUL keeps the buffer valid UTF-8.
    unsafe { secret.as_mut_vec().fill(0) };
    secret.clear();
    secret.shrink_to_fit();
}

/// A group name as `groupadd` writes it.
pub fn check_group(group: &str) -> Result<(), &'static str> {
    let bytes = group.as_bytes();
    if bytes.is_empty() || bytes.len() > 32 {
        return Err("A group name must be 1 to 32 characters");
    }
    if bytes[0] == b'-' {
        return Err("A group name cannot start with -");
    }
    if !bytes
        .iter()
        .all(|byte| byte.is_ascii_alphanumeric() || *byte == b'_' || *byte == b'-')
    {
        return Err("A group name uses letters, digits, _ or - only");
    }
    Ok(())
}

/// Whether `locale` looks like a locale name (`en_US.UTF-8`, `zh_CN.UTF-8`,
/// `C.UTF-8`): ASCII letters, digits and `_ - . @`, not starting with `-`.
pub fn check_locale(locale: &str) -> Result<(), &'static str> {
    if locale.is_empty() || locale.len() > 64 {
        return Err("The locale name must be 1 to 64 characters");
    }
    if locale.starts_with('-') {
        return Err("The locale name cannot start with -");
    }
    if !locale
        .bytes()
        .all(|byte| byte.is_ascii_alphanumeric() || b"_.-@".contains(&byte))
    {
        return Err("The locale name uses letters, digits, _ - . @ only");
    }
    Ok(())
}

/// Whether `zone` looks like an IANA time zone name (`Asia/Shanghai`,
/// `Europe/Berlin`, `UTC`): ASCII letters, digits and `/ _ - + .`, not
/// absolute and without `.` or `..` segments.
pub fn check_timezone(zone: &str) -> Result<(), &'static str> {
    if zone.is_empty() || zone.len() > 64 {
        return Err("The time zone name must be 1 to 64 characters");
    }
    if zone.starts_with('/') || zone.ends_with('/') {
        return Err("The time zone name cannot start or end with /");
    }
    if !zone
        .bytes()
        .all(|byte| byte.is_ascii_alphanumeric() || b"/_-+.".contains(&byte))
    {
        return Err("The time zone name uses letters, digits, / _ - + . only");
    }
    if zone
        .split('/')
        .any(|part| part.is_empty() || part == "." || part == "..")
    {
        return Err("The time zone name has an empty or relative part");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_follow_useradd_rules() {
        assert_eq!(check_name("alice"), Ok(()));
        assert_eq!(check_name("alice-2_x"), Ok(()));
        assert_eq!(check_name(""), Err(NameFault::Empty));
        assert_eq!(check_name("Alice"), Err(NameFault::Start));
        assert_eq!(check_name("9alice"), Err(NameFault::Start));
        assert_eq!(check_name("-alice"), Err(NameFault::Start));
        assert_eq!(check_name("alice."), Err(NameFault::Character('.')));
        assert_eq!(check_name("alice-"), Err(NameFault::End));
        assert_eq!(check_name(&"a".repeat(33)), Err(NameFault::TooLong));
    }

    #[test]
    fn passwords_have_no_line_breaks() {
        assert_eq!(check_password("long enough"), Ok(()));
        assert!(check_password("").is_err());
        assert!(check_password("a\nb").is_err());
        assert!(check_password("a\rb").is_err());
        assert!(check_password(&"a".repeat(1025)).is_err());
    }

    #[test]
    fn groups_are_simple_names() {
        assert_eq!(check_group("wheel"), Ok(()));
        assert_eq!(check_group("video-1"), Ok(()));
        assert!(check_group("").is_err());
        assert!(check_group("-wheel").is_err());
        assert!(check_group("a,b").is_err());
        assert!(check_group("a b").is_err());
    }

    #[test]
    fn locales_and_zones_are_bounded() {
        assert_eq!(check_locale("zh_CN.UTF-8"), Ok(()));
        assert_eq!(check_locale("en_US.UTF-8"), Ok(()));
        assert!(check_locale("").is_err());
        assert!(check_locale("en_US; rm -rf /").is_err());
        assert!(check_locale("-x").is_err());
        assert_eq!(check_timezone("Asia/Shanghai"), Ok(()));
        assert_eq!(check_timezone("UTC"), Ok(()));
        assert!(check_timezone("/etc/passwd").is_err());
        assert!(check_timezone("Asia/../etc").is_err());
        assert!(check_timezone("Asia//Shanghai").is_err());
        assert!(check_timezone("Asia Shanghai").is_err());
    }

    #[test]
    fn wiping_empties_a_secret() {
        let mut secret = String::from("hunter2!");
        wipe(&mut secret);
        assert!(secret.is_empty());
        assert_eq!(secret.capacity(), 0);
    }

    #[test]
    fn status_words_round_trip() {
        assert_eq!(said::numbers(&said::progress(3, 10)), Some((3, 10)));
        assert_eq!(said::numbers(&said::progress(0, 0)), Some((0, 0)));
        assert_eq!(said::numbers(said::CHECKING), None);
        assert_eq!(said::numbers("progress 3"), None);
        assert_eq!(said::numbers("progress a b"), None);
        assert_eq!(said::failure("failed disk full"), Some("disk full"));
        assert_eq!(said::failure(said::OK), None);
        assert_eq!(said::failure("failed "), None);
    }
}

//! Creating the first local user, as root, with the system's own tools:
//! `useradd` adds the account and its home, `chpasswd` sets the password
//! from stdin so it never appears in a process argument list or a log.
//!
//! Everything that can be decided without touching the system — the
//! arguments, whether a name or group exists, which requested groups are
//! real — is a pure function here and has a test.

use std::collections::HashSet;
use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};

use denial_greeter_oobe_protocol::{
    check_group, check_name, check_password, check_real_name, said, wipe,
};

/// The system tools, by absolute path: this runs as root, so it does not
/// search `PATH`.
pub const USERADD: &str = "/usr/bin/useradd";
pub const CHPASSWD: &str = "/usr/bin/chpasswd";
pub const USERDEL: &str = "/usr/bin/userdel";

/// The account request, as it comes over D-Bus.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Request {
    pub name: String,
    pub real_name: String,
    pub password: String,
    /// Empty leaves root as the system shipped it (locked).
    pub root_password: String,
    pub shell: String,
    pub groups: Vec<String>,
}

/// A request that passed every rule; ready to become a command.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Valid {
    pub name: String,
    pub real_name: String,
    pub password: String,
    pub root_password: String,
    pub shell: String,
    pub groups: Vec<String>,
}

/// Checks the request's bounds before any system call. The password is
/// checked here and kept only in memory until `chpasswd` reads it on stdin.
pub fn validate(mut request: Request) -> Result<Valid, String> {
    let checked: Result<(), String> = (|| {
        check_name(&request.name).map_err(|fault| fault.message().to_owned())?;
        check_real_name(&request.real_name).map_err(str::to_owned)?;
        check_password(&request.password).map_err(str::to_owned)?;
        if !request.root_password.is_empty() {
            check_password(&request.root_password)
                .map_err(|why| format!("root password: {why}"))?;
        }
        check_shell(&request.shell).map_err(str::to_owned)?;
        for group in &request.groups {
            check_group(group).map_err(str::to_owned)?;
        }
        Ok(())
    })();
    if let Err(why) = checked {
        wipe(&mut request.password);
        wipe(&mut request.root_password);
        return Err(why);
    }
    Ok(Valid {
        name: request.name,
        real_name: request.real_name,
        password: std::mem::take(&mut request.password),
        root_password: std::mem::take(&mut request.root_password),
        shell: request.shell,
        groups: request.groups,
    })
}

/// The shell must be an absolute path without control characters; the
/// caller also checks it exists before `useradd` runs.
pub fn check_shell(shell: &str) -> Result<(), &'static str> {
    if shell.is_empty() || shell.len() > 256 {
        return Err("The shell path must be 1 to 256 characters");
    }
    if !Path::new(shell).is_absolute() {
        return Err("The shell must be an absolute path");
    }
    if shell.chars().any(char::is_control) {
        return Err("The shell path cannot contain control characters");
    }
    Ok(())
}

/// Whether `name` already has a line in a passwd file.
pub fn existing_user(passwd: &str, name: &str) -> bool {
    passwd
        .lines()
        .any(|line| line.split(':').next() == Some(name))
}

/// The uid of `name` in a passwd file, for checking who is calling.
pub fn uid_of(passwd: &str, name: &str) -> Option<u32> {
    passwd.lines().find_map(|line| {
        let mut fields = line.split(':');
        if fields.next() != Some(name) {
            return None;
        }
        let _password = fields.next()?;
        fields.next()?.parse().ok()
    })
}

/// The groups named in an `/etc/group` file.
pub fn group_names(group_file: &str) -> HashSet<String> {
    group_file
        .lines()
        .filter_map(|line| line.split(':').next())
        .filter(|name| !name.is_empty())
        .map(str::to_owned)
        .collect()
}

/// The requested groups that exist on this system, in order, without
/// repeats. Requested names that are not on the system are left out rather
/// than failing the whole account: a minimal image may have no `wheel`.
pub fn present_groups(wanted: &[String], existing: &HashSet<String>) -> Vec<String> {
    let mut seen = HashSet::new();
    wanted
        .iter()
        .filter(|group| existing.contains(group.as_str()))
        .filter(|group| seen.insert((*group).clone()))
        .cloned()
        .collect()
}

/// The arguments `useradd` gets, after the program name. The name and
/// shell are passed as separate arguments after `--`, never through a
/// shell, and the password is not here at all.
pub fn useradd_args(user: &Valid, groups: &[String]) -> Vec<String> {
    let mut args = vec![
        "--create-home".to_owned(),
        "--shell".to_owned(),
        user.shell.clone(),
    ];
    if !user.real_name.is_empty() {
        args.push("--comment".to_owned());
        args.push(user.real_name.clone());
    }
    if !groups.is_empty() {
        args.push("--groups".to_owned());
        args.push(groups.join(","));
    }
    args.push("--".to_owned());
    args.push(user.name.clone());
    args
}

/// The one line `chpasswd` reads on stdin.
pub fn chpasswd_line(name: &str, password: &str) -> String {
    format!("{name}:{password}\n")
}

/// What `chpasswd` reads on stdin: the new user's password and, when one
/// was given, root's. An empty root password is left out so root stays
/// locked rather than being given an empty password.
pub fn chpasswd_input(user: &Valid) -> String {
    let mut input = chpasswd_line(&user.name, &user.password);
    if !user.root_password.is_empty() {
        input.push_str(&chpasswd_line("root", &user.root_password));
    }
    input
}

fn wipe_passwords(user: &mut Valid) {
    wipe(&mut user.password);
    wipe(&mut user.root_password);
}

/// Creates the user, sets the password and cleans up a half-made account
/// if setting the password fails. Returns one of the protocol's status
/// words; never includes the password in an error.
pub fn create_user(request: Request) -> String {
    let mut user = match validate(request) {
        Ok(user) => user,
        Err(why) => return said::failed(why),
    };
    let passwd = std::fs::read_to_string("/etc/passwd").unwrap_or_default();
    if existing_user(&passwd, &user.name) {
        wipe_passwords(&mut user);
        return said::TAKEN.to_owned();
    }
    if !Path::new(&user.shell).is_file() {
        wipe_passwords(&mut user);
        return said::failed("the configured shell does not exist");
    }
    let group_file = std::fs::read_to_string("/etc/group").unwrap_or_default();
    let existing = group_names(&group_file);
    let groups = present_groups(&user.groups, &existing);

    let added = Command::new(USERADD)
        .args(useradd_args(&user, &groups))
        .env("LC_ALL", "C")
        .stdin(Stdio::null())
        .output();
    let output = match added {
        Ok(output) => output,
        Err(error) => {
            wipe_passwords(&mut user);
            return said::failed(format!("could not run useradd: {error}"));
        }
    };
    if !output.status.success() {
        wipe_passwords(&mut user);
        // Exit code 9 is useradd's "username is already in use".
        if output.status.code() == Some(9) {
            return said::TAKEN.to_owned();
        }
        let why = String::from_utf8_lossy(&output.stderr);
        let why = why.trim();
        return said::failed(if why.is_empty() {
            "useradd failed".to_owned()
        } else {
            why.to_owned()
        });
    }

    let set = set_password(&user);
    wipe_passwords(&mut user);
    if let Err(why) = set {
        // Do not leave an account without a usable password behind.
        let _ = Command::new(USERDEL)
            .args(["--remove", "--", &user.name])
            .env("LC_ALL", "C")
            .stdin(Stdio::null())
            .output();
        return said::failed(why);
    }
    said::OK.to_owned()
}

/// Feeds `user:password` to `chpasswd` on stdin. The password is never an
/// argument, an environment value or a log line.
fn set_password(user: &Valid) -> Result<(), String> {
    let mut child = Command::new(CHPASSWD)
        .env("LC_ALL", "C")
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|error| format!("could not run chpasswd: {error}"))?;
    {
        let mut stdin = child
            .stdin
            .take()
            .ok_or_else(|| "could not write to chpasswd".to_owned())?;
        stdin
            .write_all(chpasswd_input(user).as_bytes())
            .map_err(|error| format!("could not write to chpasswd: {error}"))?;
        // Dropping stdin closes the pipe, so chpasswd sees the end of input.
    }
    let output = child
        .wait_with_output()
        .map_err(|error| format!("could not wait for chpasswd: {error}"))?;
    if output.status.success() {
        Ok(())
    } else {
        let why = String::from_utf8_lossy(&output.stderr);
        let why = why.trim();
        Err(if why.is_empty() {
            "chpasswd failed".to_owned()
        } else {
            why.to_owned()
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn request() -> Request {
        Request {
            name: "alice".into(),
            real_name: "Alice Smith".into(),
            password: "hunter2!".into(),
            root_password: String::new(),
            shell: "/bin/bash".into(),
            groups: vec!["wheel".into(), "audio".into()],
        }
    }

    #[test]
    fn a_request_is_checked_at_the_boundary() {
        let valid = validate(request()).unwrap();
        assert_eq!(valid.name, "alice");
        let mut bad = request();
        bad.name = "Alice".into();
        assert!(validate(bad).is_err());
        let mut bad = request();
        bad.password = "a\nb".into();
        assert!(validate(bad).is_err());
        let mut bad = request();
        bad.shell = "bash".into();
        assert!(validate(bad).is_err());
        let mut bad = request();
        bad.groups = vec!["bad group".into()];
        assert!(validate(bad).is_err());
        let mut bad = request();
        bad.real_name = "a\nb".into();
        assert!(validate(bad).is_err());
    }

    #[test]
    fn existing_accounts_are_found_in_passwd() {
        let passwd =
            "root:x:0:0::/root:/bin/bash\ngreeter:x:999:999::/var/lib/greeter:/usr/bin/nologin\n";
        assert!(existing_user(passwd, "greeter"));
        assert!(existing_user(passwd, "root"));
        assert!(!existing_user(passwd, "alice"));
        assert_eq!(uid_of(passwd, "greeter"), Some(999));
        assert_eq!(uid_of(passwd, "nobody"), None);
    }

    #[test]
    fn only_groups_that_exist_are_used() {
        let groups = group_names("root:x:0:\nwheel:x:998:alice\naudio:x:63:\n");
        assert_eq!(
            present_groups(
                &[
                    "wheel".into(),
                    "no-such-group".into(),
                    "audio".into(),
                    "wheel".into()
                ],
                &groups
            ),
            vec!["wheel".to_owned(), "audio".to_owned()]
        );
    }

    #[test]
    fn the_password_is_only_on_stdin() {
        let user = validate(request()).unwrap();
        let args = useradd_args(&user, &["wheel".to_owned(), "audio".to_owned()]);
        assert_eq!(
            args,
            vec![
                "--create-home",
                "--shell",
                "/bin/bash",
                "--comment",
                "Alice Smith",
                "--groups",
                "wheel,audio",
                "--",
                "alice",
            ]
        );
        assert!(!args.iter().any(|arg| arg.contains("hunter2")));
        assert_eq!(chpasswd_line("alice", "hunter2!"), "alice:hunter2!\n");
        assert_eq!(chpasswd_input(&user), "alice:hunter2!\n");
    }

    #[test]
    fn a_root_password_is_written_with_the_user_s() {
        let mut with_root = request();
        with_root.root_password = "root secret".into();
        let user = validate(with_root).unwrap();
        assert_eq!(chpasswd_input(&user), "alice:hunter2!\nroot:root secret\n");
        let mut bad = request();
        bad.root_password = "a\nb".into();
        let error = validate(bad).unwrap_err();
        assert!(error.starts_with("root password:"), "{error}");
    }

    #[test]
    fn an_empty_real_name_or_group_list_is_left_out() {
        let mut plain = request();
        plain.real_name.clear();
        plain.groups.clear();
        let user = validate(plain).unwrap();
        assert_eq!(
            useradd_args(&user, &[]),
            vec!["--create-home", "--shell", "/bin/bash", "--", "alice"]
        );
    }
}

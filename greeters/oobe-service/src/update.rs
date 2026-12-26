//! The package update, run with the distribution's own package manager.
//!
//! The wizard asks `org.denialwm.Oobe1` to update the system; this service
//! runs as root, so it does not need polkit or `org.denialwm.Packages1`.
//! It reads `/etc/os-release` to pick the distribution's manager, then runs
//! fixed, non-interactive commands with absolute paths and no shell.
//!
//! Where the manager reports a package count (`pacman`, `apk`), progress is
//! `progress <done> <total>`. The others do not report a total, so progress
//! is `progress 0 0` and the wizard shows an indeterminate bar. Every line
//! of output (and the fixed command before each step) is also sent as
//! `output <line>`, cleaned and bounded, for the wizard's command-output
//! box. A machine with none of the supported managers answers
//! `unavailable`, and one with no network connection answers `offline`
//! without starting the manager; the wizard skips or retries the step
//! rather than failing.

use std::io::{BufRead, BufReader, Read};
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;

use denial_greeter_oobe_protocol::{said, terminal_line};
use zbus::Connection;

use crate::bus::emit_progress;
use crate::network;

/// The most characters one output line may carry to the wizard.
const LOG_LINE_CHARS: usize = 500;

const C_ENV: &[(&str, &str)] = &[("LC_ALL", "C")];

const APT_ENV: &[(&str, &str)] = &[
    ("LC_ALL", "C"),
    ("DEBIAN_FRONTEND", "noninteractive"),
    ("APT_LISTCHANGES_FRONTEND", "none"),
];

const APT_UPGRADE_ENV: &[(&str, &str)] = &[
    ("LC_ALL", "C"),
    ("DEBIAN_FRONTEND", "noninteractive"),
    ("APT_LISTCHANGES_FRONTEND", "none"),
    ("NEEDRESTART_MODE", "a"),
    ("UCF_FORCE_CONFFOLD", "1"),
];

/// The package managers the service knows how to drive.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Pacman,
    Apt,
    Dnf,
    Zypper,
    Apk,
    Xbps,
}

impl Kind {
    /// The order used when `/etc/os-release` names no distribution we know:
    /// prefer the first manager that is installed.
    const ALL: [Kind; 6] = [
        Kind::Pacman,
        Kind::Apt,
        Kind::Dnf,
        Kind::Zypper,
        Kind::Apk,
        Kind::Xbps,
    ];

    fn candidates(self) -> &'static [&'static str] {
        match self {
            Kind::Pacman => &["/usr/bin/pacman"],
            Kind::Apt => &["/usr/bin/apt-get", "/bin/apt-get"],
            Kind::Dnf => &["/usr/bin/dnf", "/usr/bin/dnf5"],
            Kind::Zypper => &["/usr/bin/zypper", "/sbin/zypper"],
            Kind::Apk => &["/sbin/apk", "/usr/sbin/apk", "/usr/bin/apk"],
            Kind::Xbps => &["/usr/bin/xbps-install"],
        }
    }

    /// Whether the manager only tells us that work is happening, not how
    /// many packages there are.
    fn unknown_total(self) -> bool {
        matches!(self, Kind::Apt | Kind::Dnf | Kind::Zypper | Kind::Xbps)
    }
}

/// A detected manager and the absolute path of its program.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Manager {
    kind: Kind,
    program: &'static str,
}

impl Manager {
    fn detect() -> Option<Self> {
        let release = std::fs::read_to_string("/etc/os-release").unwrap_or_default();
        detect_in(&release, executable)
    }

    /// The commands to run, in order. All arguments are fixed: nothing from
    /// the wizard, the network or the filesystem is ever put on a command
    /// line.
    fn steps(&self) -> Vec<Step> {
        let program = self.program;
        match self.kind {
            Kind::Pacman => vec![Step {
                phase: Phase::Upgrade,
                invocation: Invocation {
                    program,
                    args: &["-Syu", "--noconfirm", "--color", "never"],
                    env: C_ENV,
                },
            }],
            Kind::Apt => vec![
                Step {
                    phase: Phase::Refresh,
                    invocation: Invocation {
                        program,
                        args: &["update"],
                        env: APT_ENV,
                    },
                },
                Step {
                    phase: Phase::Upgrade,
                    invocation: Invocation {
                        program,
                        args: &[
                            "-y",
                            "-o",
                            "Dpkg::Options::=--force-confdef",
                            "-o",
                            "Dpkg::Options::=--force-confold",
                            "full-upgrade",
                        ],
                        env: APT_UPGRADE_ENV,
                    },
                },
            ],
            Kind::Dnf => vec![Step {
                phase: Phase::Upgrade,
                invocation: Invocation {
                    program,
                    args: &["-y", "--refresh", "upgrade"],
                    env: C_ENV,
                },
            }],
            Kind::Zypper => vec![
                Step {
                    phase: Phase::Refresh,
                    invocation: Invocation {
                        program,
                        args: &["--non-interactive", "--gpg-auto-import-keys", "refresh"],
                        env: C_ENV,
                    },
                },
                Step {
                    phase: Phase::Upgrade,
                    invocation: Invocation {
                        program,
                        args: &["--non-interactive", "--auto-agree-with-licenses", "update"],
                        env: C_ENV,
                    },
                },
            ],
            Kind::Apk => vec![
                Step {
                    phase: Phase::Refresh,
                    invocation: Invocation {
                        program,
                        args: &["update"],
                        env: C_ENV,
                    },
                },
                Step {
                    phase: Phase::Upgrade,
                    invocation: Invocation {
                        program,
                        args: &["upgrade", "--available"],
                        env: C_ENV,
                    },
                },
            ],
            Kind::Xbps => vec![Step {
                phase: Phase::Upgrade,
                invocation: Invocation {
                    program,
                    args: &["-S", "-u", "-y"],
                    env: C_ENV,
                },
            }],
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Phase {
    Refresh,
    Upgrade,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Invocation {
    program: &'static str,
    args: &'static [&'static str],
    env: &'static [(&'static str, &'static str)],
}

impl Invocation {
    /// How the command reads in the wizard's output box. It is fixed, so
    /// showing it leaks nothing and helps the user see what is running.
    fn command_line(&self) -> String {
        if self.args.is_empty() {
            basename(self.program).to_owned()
        } else {
            format!("{} {}", basename(self.program), self.args.join(" "))
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Step {
    phase: Phase,
    invocation: Invocation,
}

/// How a single command's output is run. The real implementation starts a
/// child process; tests substitute a fake.
trait Runner {
    fn run(&mut self, invocation: &Invocation, on_line: &mut dyn FnMut(&str))
    -> Result<(), String>;
}

struct ProcessRunner;

impl Runner for ProcessRunner {
    fn run(
        &mut self,
        invocation: &Invocation,
        on_line: &mut dyn FnMut(&str),
    ) -> Result<(), String> {
        let mut child = Command::new(invocation.program)
            .args(invocation.args)
            .envs(invocation.env.iter().copied())
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|error| format!("could not run {}: {error}", invocation.program))?;
        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| "could not read the package manager's output".to_owned())?;
        let stderr = child
            .stderr
            .take()
            .ok_or_else(|| "could not read the package manager's errors".to_owned())?;
        let (sender, receiver) = mpsc::channel::<(bool, String)>();
        let out_sender = sender.clone();
        let out_reader = std::thread::spawn(move || read_lines(stdout, false, out_sender));
        let err_reader = std::thread::spawn(move || read_lines(stderr, true, sender));
        let mut last_error = String::new();
        let mut last_output = String::new();
        for (is_error, line) in receiver {
            let trimmed = line.trim();
            if !trimmed.is_empty() {
                if is_error {
                    last_error = summarize(trimmed);
                } else {
                    last_output = summarize(trimmed);
                }
            }
            on_line(&line);
        }
        let _ = out_reader.join();
        let _ = err_reader.join();
        let status = child
            .wait()
            .map_err(|error| format!("could not wait for {}: {error}", invocation.program))?;
        if status.success() {
            Ok(())
        } else if !last_error.is_empty() {
            Err(last_error)
        } else if !last_output.is_empty() {
            Err(last_output)
        } else {
            Err(format!(
                "{} failed ({status})",
                basename(invocation.program)
            ))
        }
    }
}

fn read_lines<R: Read>(reader: R, is_error: bool, sender: mpsc::Sender<(bool, String)>) {
    let mut reader = BufReader::new(reader);
    let mut buf = Vec::new();
    loop {
        buf.clear();
        match reader.read_until(b'\n', &mut buf) {
            Ok(0) | Err(_) => break,
            Ok(_) => {
                while buf
                    .last()
                    .is_some_and(|byte| *byte == b'\n' || *byte == b'\r')
                {
                    buf.pop();
                }
                let line = String::from_utf8_lossy(&buf).into_owned();
                if sender.send((is_error, line)).is_err() {
                    break;
                }
            }
        }
    }
}

fn basename(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

/// A failure line for the wizard: one line, no control characters, bounded.
fn summarize(line: &str) -> String {
    let cleaned = terminal_line(line, 1024);
    let joined = cleaned.split_whitespace().collect::<Vec<_>>().join(" ");
    const MAX: usize = 240;
    if joined.chars().count() <= MAX {
        joined
    } else {
        let mut short: String = joined.chars().take(MAX).collect();
        short.push('…');
        short
    }
}

fn executable(path: &str) -> bool {
    use std::os::unix::fs::PermissionsExt;
    std::fs::metadata(path)
        .map(|metadata| metadata.is_file() && metadata.permissions().mode() & 0o111 != 0)
        .unwrap_or(false)
}

/// Reads `/etc/os-release` as text, so detection can be tested without
/// touching the host's `/etc` or `/usr`.
fn detect_in(os_release: &str, exists: impl Fn(&str) -> bool) -> Option<Manager> {
    if let Some(kind) = kind_from_os_release(os_release) {
        return kind
            .candidates()
            .iter()
            .copied()
            .find(|path| exists(path))
            .map(|program| Manager { kind, program });
    }
    Kind::ALL.iter().copied().find_map(|kind| {
        kind.candidates()
            .iter()
            .copied()
            .find(|path| exists(path))
            .map(|program| Manager { kind, program })
    })
}

fn kind_from_os_release(text: &str) -> Option<Kind> {
    if let Some(kind) = os_release_value(text, "ID").and_then(kind_of_token) {
        return Some(kind);
    }
    os_release_value(text, "ID_LIKE")
        .unwrap_or("")
        .split_whitespace()
        .find_map(kind_of_token)
}

fn kind_of_token(token: &str) -> Option<Kind> {
    match token.trim().to_ascii_lowercase().as_str() {
        "arch" | "manjaro" | "endeavouros" | "cachyos" | "garuda" | "artix" | "arcolinux"
        | "parabola" => Some(Kind::Pacman),
        "debian" | "ubuntu" | "linuxmint" | "pop" | "elementary" | "zorin" | "kali"
        | "raspbian" | "devuan" | "neon" => Some(Kind::Apt),
        "fedora" | "rhel" | "centos" | "rocky" | "almalinux" | "ol" | "nobara" | "bazzite" => {
            Some(Kind::Dnf)
        }
        "opensuse"
        | "opensuse-leap"
        | "opensuse-tumbleweed"
        | "opensuse-microos"
        | "sles"
        | "sled"
        | "suse" => Some(Kind::Zypper),
        "alpine" | "postmarketos" => Some(Kind::Apk),
        "void" => Some(Kind::Xbps),
        _ => None,
    }
}

fn os_release_value<'a>(text: &'a str, key: &str) -> Option<&'a str> {
    for line in text.lines() {
        let line = line.trim();
        if line.starts_with('#') {
            continue;
        }
        let Some((name, value)) = line.split_once('=') else {
            continue;
        };
        if name.trim() != key {
            continue;
        }
        let value = value.trim();
        let value = value
            .strip_prefix('"')
            .and_then(|rest| rest.strip_suffix('"'))
            .or_else(|| {
                value
                    .strip_prefix('\'')
                    .and_then(|rest| rest.strip_suffix('\''))
            })
            .unwrap_or(value);
        return Some(value);
    }
    None
}

/// What one command's output has shown so far.
#[derive(Default)]
struct Observed {
    progress: Option<(u32, u32)>,
    saw_progress: bool,
    saw_work: bool,
    nothing_to_do: bool,
}

/// Reads a line of a manager's output. Returns a new `(done, total)` when
/// the manager reports one; sets flags for unknown-total managers and for
/// "nothing to do" summaries.
fn observe(kind: Kind, line: &str, seen: &mut Observed) -> Option<(u32, u32)> {
    let trimmed = line.trim();
    if trimmed.is_empty() {
        return None;
    }
    let lower = trimmed.to_ascii_lowercase();
    if lower.contains("nothing to do")
        || lower.contains("no updates found")
        || lower.contains("system is up-to-date")
        || lower.contains("up to date")
        || lower.contains("no packages")
    {
        seen.nothing_to_do = true;
    }
    match kind {
        Kind::Pacman | Kind::Apk => {
            if let Some(progress) = paren_progress(line) {
                seen.saw_progress = true;
                if seen.progress != Some(progress) {
                    seen.progress = Some(progress);
                    return Some(progress);
                }
            }
        }
        Kind::Apt => {
            if lower.contains("0 upgraded, 0 newly installed, 0 to remove") {
                seen.nothing_to_do = true;
                return None;
            }
            if lower.starts_with("unpacking ")
                || lower.starts_with("setting up ")
                || lower.starts_with("preparing to unpack ")
                || lower.starts_with("installing ")
                || lower.starts_with("removing ")
                || lower.starts_with("processing triggers")
                || lower.contains("will be upgraded")
                || lower.contains("will be installed")
                || lower.contains("will be removed")
                || lower.contains("will be newly installed")
            {
                seen.saw_work = true;
            }
        }
        Kind::Dnf => {
            if lower.starts_with("upgrading:")
                || lower.starts_with("installing:")
                || lower.starts_with("removing:")
                || lower.starts_with("upgrading ")
                || lower.starts_with("installing ")
                || lower.starts_with("removing ")
                || lower.contains("transaction summary")
                || lower.contains("running transaction")
                || lower.contains("upgrading packages")
            {
                seen.saw_work = true;
            }
        }
        Kind::Zypper => {
            if lower.starts_with("upgrading ")
                || lower.starts_with("installing ")
                || lower.starts_with("removing ")
                || lower.contains("are going to be upgraded")
                || lower.contains("are going to be installed")
                || lower.contains("are going to be removed")
                || lower.contains("packages to upgrade")
                || lower.contains("packages to install")
                || lower.contains("packages to remove")
                || lower.starts_with("retrieving package")
                || lower.contains("downloading package")
            {
                seen.saw_work = true;
            }
        }
        Kind::Xbps => {
            if (lower.starts_with("[*] updating") && !lower.contains("repository"))
                || lower.starts_with("[*] installing")
                || lower.starts_with("[*] removing")
                || lower.contains("following packages")
                || lower.contains("packages to update")
                || lower.contains("packages to install")
                || lower.contains("packages will be")
            {
                seen.saw_work = true;
            }
        }
    }
    None
}

/// Parses `( 1/12)` or `(1/12)` at the start of a line, as pacman and apk
/// print it. A zero total is not a count.
fn paren_progress(line: &str) -> Option<(u32, u32)> {
    let rest = line.trim_start().strip_prefix('(')?;
    let end = rest.find(')')?;
    let inside = rest[..end].trim();
    let (done, total) = inside.split_once('/')?;
    let done = done.trim().parse::<u32>().ok()?;
    let total = total.trim().parse::<u32>().ok()?;
    (total > 0).then_some((done, total))
}

fn up_to_date(kind: Kind, seen: &Observed) -> bool {
    if seen.nothing_to_do {
        return true;
    }
    match kind {
        Kind::Pacman | Kind::Apk => !seen.saw_progress,
        _ => !seen.saw_work,
    }
}

/// Runs the manager's steps and returns the terminal status. Progress is
/// passed to `report` as protocol status strings.
fn run_manager<R: Runner>(
    manager: &Manager,
    runner: &mut R,
    report: &mut dyn FnMut(&str),
) -> String {
    let kind = manager.kind;
    let unknown_total = kind.unknown_total();
    let mut last: Option<(u32, u32)> = None;
    let mut upgrade = Observed::default();
    for step in manager.steps() {
        let upgrade_step = step.phase == Phase::Upgrade;
        let mut seen = Observed::default();
        report(&said::output(&format!(
            "$ {}",
            step.invocation.command_line()
        )));
        let result = runner.run(&step.invocation, &mut |line| {
            let cleaned = terminal_line(line, LOG_LINE_CHARS);
            if cleaned.is_empty() {
                return;
            }
            let progress = observe(kind, &cleaned, &mut seen);
            report(&said::output(&cleaned));
            if !upgrade_step {
                return;
            }
            if unknown_total {
                if seen.saw_work && last.is_none() {
                    last = Some((0, 0));
                    report(&said::progress(0, 0));
                }
            } else if let Some(progress) = progress
                && last != Some(progress)
            {
                last = Some(progress);
                report(&said::progress(progress.0, progress.1));
            }
        });
        if let Err(why) = result {
            return said::failed(why);
        }
        if upgrade_step {
            upgrade = seen;
        }
    }
    if up_to_date(kind, &upgrade) {
        said::UP_TO_DATE.to_owned()
    } else {
        said::FINISHED.to_owned()
    }
}

fn perform<R: Runner>(
    manager: Option<Manager>,
    online: bool,
    runner: &mut R,
    report: &mut dyn FnMut(&str),
) -> String {
    let Some(manager) = manager else {
        return said::UNAVAILABLE.to_owned();
    };
    if !online {
        return said::OFFLINE.to_owned();
    }
    run_manager(&manager, runner, report)
}

/// Clears `busy` whichever way the update ends, even if a worker panics.
struct BusyGuard(Arc<AtomicBool>);

impl Drop for BusyGuard {
    fn drop(&mut self) {
        self.0.store(false, Ordering::SeqCst);
    }
}

/// Runs the update to its end, emitting progress and a terminal status on
/// `Progress`, and clears `busy` whichever way it ends.
pub fn run(connection: Connection, busy: Arc<AtomicBool>) {
    let _busy = BusyGuard(busy);
    let status = {
        let manager = Manager::detect();
        match &manager {
            Some(manager) => log::info!(
                "oobe-service: updating packages with {:?} ({})",
                manager.kind,
                manager.program
            ),
            None => log::info!("oobe-service: no supported package manager found"),
        }
        let online = network::available();
        if manager.is_some() && !online {
            log::info!("oobe-service: no network connection; not starting the package manager");
        }
        let mut runner = ProcessRunner;
        let mut report = |status: &str| {
            futures_lite::future::block_on(emit_progress(&connection, status));
        };
        perform(manager, online, &mut runner, &mut report)
    };
    futures_lite::future::block_on(emit_progress(&connection, &status));
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::VecDeque;

    fn manager(kind: Kind, program: &'static str) -> Manager {
        Manager { kind, program }
    }

    fn detected(os_release: &str, exists: impl Fn(&str) -> bool) -> Option<(Kind, &'static str)> {
        detect_in(os_release, exists).map(|manager| (manager.kind, manager.program))
    }

    #[test]
    fn distro_families_pick_their_package_manager() {
        let all = |_: &str| true;
        assert_eq!(
            detected("ID=arch\n", all),
            Some((Kind::Pacman, "/usr/bin/pacman"))
        );
        assert_eq!(
            detected("ID=ubuntu\nID_LIKE=\"debian\"\n", all),
            Some((Kind::Apt, "/usr/bin/apt-get"))
        );
        assert_eq!(
            detected("ID=linuxmint\nID_LIKE=\"ubuntu debian\"\n", all),
            Some((Kind::Apt, "/usr/bin/apt-get"))
        );
        assert_eq!(
            detected("ID=fedora\n", all),
            Some((Kind::Dnf, "/usr/bin/dnf"))
        );
        assert_eq!(
            detected(
                "ID=\"opensuse-tumbleweed\"\nID_LIKE=\"opensuse suse\"\n",
                all
            ),
            Some((Kind::Zypper, "/usr/bin/zypper"))
        );
        assert_eq!(
            detected("ID=postmarketos\nID_LIKE=\"alpine\"\n", all),
            Some((Kind::Apk, "/sbin/apk"))
        );
        assert_eq!(
            detected("ID=void\n", all),
            Some((Kind::Xbps, "/usr/bin/xbps-install"))
        );
        assert_eq!(
            detected("ID=some-new-distro\nID_LIKE=arch\n", all),
            Some((Kind::Pacman, "/usr/bin/pacman"))
        );
    }

    #[test]
    fn paths_and_missing_managers_are_handled() {
        assert_eq!(
            detected("ID=debian\n", |path| path == "/bin/apt-get"),
            Some((Kind::Apt, "/bin/apt-get"))
        );
        assert_eq!(
            detected("ID=fedora\n", |path| path == "/usr/bin/dnf5"),
            Some((Kind::Dnf, "/usr/bin/dnf5"))
        );
        assert_eq!(
            detected("ID=debian\n", |path| path == "/usr/bin/pacman"),
            None,
            "a known distribution does not fall back to another manager"
        );
        assert_eq!(
            detected("ID=unknown\n", |path| path == "/usr/bin/pacman"
                || path == "/usr/bin/apt-get"),
            Some((Kind::Pacman, "/usr/bin/pacman")),
            "an unknown distribution probes in a fixed order"
        );
        assert_eq!(detected("", |_| false), None);
    }

    #[test]
    fn each_distro_gets_fixed_noninteractive_commands() {
        let pacman = manager(Kind::Pacman, "/usr/bin/pacman");
        let steps = pacman.steps();
        assert_eq!(steps.len(), 1);
        assert_eq!(steps[0].phase, Phase::Upgrade);
        assert_eq!(
            steps[0].invocation.args,
            &["-Syu", "--noconfirm", "--color", "never"][..]
        );
        assert_eq!(steps[0].invocation.env, C_ENV);

        let apt = manager(Kind::Apt, "/usr/bin/apt-get");
        let steps = apt.steps();
        assert_eq!(steps.len(), 2);
        assert_eq!(steps[0].phase, Phase::Refresh);
        assert_eq!(steps[0].invocation.args, &["update"][..]);
        assert_eq!(steps[1].phase, Phase::Upgrade);
        assert_eq!(
            steps[1].invocation.args,
            &[
                "-y",
                "-o",
                "Dpkg::Options::=--force-confdef",
                "-o",
                "Dpkg::Options::=--force-confold",
                "full-upgrade",
            ][..]
        );
        assert_eq!(steps[1].invocation.env, APT_UPGRADE_ENV);
        assert!(
            steps[1]
                .invocation
                .env
                .contains(&("DEBIAN_FRONTEND", "noninteractive"))
        );
        assert!(steps[1].invocation.env.contains(&("NEEDRESTART_MODE", "a")));

        let dnf = manager(Kind::Dnf, "/usr/bin/dnf5");
        let steps = dnf.steps();
        assert_eq!(steps.len(), 1);
        assert_eq!(steps[0].invocation.program, "/usr/bin/dnf5");
        assert_eq!(
            steps[0].invocation.args,
            &["-y", "--refresh", "upgrade"][..]
        );

        let zypper = manager(Kind::Zypper, "/usr/bin/zypper");
        let steps = zypper.steps();
        assert_eq!(steps.len(), 2);
        assert_eq!(steps[0].phase, Phase::Refresh);
        assert_eq!(
            steps[0].invocation.args,
            &["--non-interactive", "--gpg-auto-import-keys", "refresh"][..]
        );
        assert_eq!(steps[1].phase, Phase::Upgrade);
        assert_eq!(
            steps[1].invocation.args,
            &["--non-interactive", "--auto-agree-with-licenses", "update"][..]
        );

        let apk = manager(Kind::Apk, "/sbin/apk");
        let steps = apk.steps();
        assert_eq!(steps.len(), 2);
        assert_eq!(steps[0].invocation.args, &["update"][..]);
        assert_eq!(steps[1].invocation.args, &["upgrade", "--available"][..]);

        let xbps = manager(Kind::Xbps, "/usr/bin/xbps-install");
        let steps = xbps.steps();
        assert_eq!(steps.len(), 1);
        assert_eq!(steps[0].invocation.args, &["-S", "-u", "-y"][..]);
    }

    #[test]
    fn package_counts_are_parsed_from_the_start_of_a_line() {
        assert_eq!(paren_progress("( 1/12) upgrading bash"), Some((1, 12)));
        assert_eq!(paren_progress("(2/5) Upgrading busybox"), Some((2, 5)));
        assert_eq!(paren_progress("(1/0) broken"), None);
        assert_eq!(paren_progress("something (1/2)"), None);
        assert_eq!(paren_progress("(a/b)"), None);
        assert_eq!(paren_progress("(1/2"), None);
    }

    #[test]
    fn unknown_total_output_is_recognized() {
        let mut seen = Observed::default();
        observe(Kind::Dnf, "Nothing to do.", &mut seen);
        assert!(up_to_date(Kind::Dnf, &seen));

        let mut seen = Observed::default();
        observe(Kind::Dnf, "Transaction Summary", &mut seen);
        assert!(seen.saw_work);
        assert!(!up_to_date(Kind::Dnf, &seen));

        let mut seen = Observed::default();
        observe(
            Kind::Apt,
            "0 upgraded, 0 newly installed, 0 to remove and 0 not upgraded.",
            &mut seen,
        );
        assert!(up_to_date(Kind::Apt, &seen));

        let mut seen = Observed::default();
        observe(
            Kind::Apt,
            "The following packages will be upgraded:",
            &mut seen,
        );
        assert!(seen.saw_work);
        assert!(!up_to_date(Kind::Apt, &seen));

        let mut seen = Observed::default();
        observe(
            Kind::Xbps,
            "[*] Updating repository `https://repo`",
            &mut seen,
        );
        assert!(!seen.saw_work);
        assert!(up_to_date(Kind::Xbps, &seen));
    }

    #[test]
    fn failure_lines_are_bounded_and_clean() {
        assert_eq!(
            summarize("  E: failed\x1b[31m to fetch\n"),
            "E: failed to fetch"
        );
        let long = "x".repeat(300);
        let short = summarize(&long);
        assert_eq!(short.chars().count(), 241);
        assert!(short.ends_with('…'));
    }

    struct FakeRunner {
        answers: VecDeque<Result<Vec<&'static str>, &'static str>>,
        calls: Vec<Invocation>,
    }

    impl FakeRunner {
        fn new(answers: impl IntoIterator<Item = Result<Vec<&'static str>, &'static str>>) -> Self {
            Self {
                answers: answers.into_iter().collect(),
                calls: Vec::new(),
            }
        }
    }

    impl Runner for FakeRunner {
        fn run(
            &mut self,
            invocation: &Invocation,
            on_line: &mut dyn FnMut(&str),
        ) -> Result<(), String> {
            self.calls.push(invocation.clone());
            match self.answers.pop_front().unwrap_or(Ok(Vec::new())) {
                Ok(lines) => {
                    for line in lines {
                        on_line(line);
                    }
                    Ok(())
                }
                Err(why) => Err(why.to_owned()),
            }
        }
    }

    fn run_report(manager: Option<Manager>, runner: &mut FakeRunner) -> (String, Vec<String>) {
        let mut statuses = Vec::new();
        let status = perform(manager, true, runner, &mut |status| {
            statuses.push(status.to_owned());
        });
        (status, statuses)
    }

    fn progress_of(statuses: &[String]) -> Vec<(u32, u32)> {
        statuses
            .iter()
            .filter_map(|status| said::numbers(status))
            .collect()
    }

    fn outputs_of(statuses: &[String]) -> Vec<&str> {
        statuses
            .iter()
            .filter_map(|status| said::output_line(status))
            .collect()
    }

    #[test]
    fn pacman_reports_its_package_counts() {
        let mut runner = FakeRunner::new([Ok(vec![
            ":: Starting full system upgrade...",
            "( 1/2) upgrading bash",
            "( 2/2) upgrading coreutils",
        ])]);
        let (status, statuses) =
            run_report(Some(manager(Kind::Pacman, "/usr/bin/pacman")), &mut runner);
        assert_eq!(status, said::FINISHED);
        assert_eq!(progress_of(&statuses), vec![(1, 2), (2, 2)]);
        assert_eq!(
            outputs_of(&statuses),
            vec![
                "$ pacman -Syu --noconfirm --color never",
                ":: Starting full system upgrade...",
                "( 1/2) upgrading bash",
                "( 2/2) upgrading coreutils",
            ]
        );
        assert_eq!(runner.calls.len(), 1);
    }

    #[test]
    fn pacman_with_nothing_to_do_is_up_to_date() {
        let mut runner = FakeRunner::new([Ok(vec![
            ":: Starting full system upgrade...",
            " there is nothing to do",
        ])]);
        let (status, statuses) =
            run_report(Some(manager(Kind::Pacman, "/usr/bin/pacman")), &mut runner);
        assert_eq!(status, said::UP_TO_DATE);
        assert!(progress_of(&statuses).is_empty());
        assert_eq!(
            outputs_of(&statuses),
            vec![
                "$ pacman -Syu --noconfirm --color never",
                ":: Starting full system upgrade...",
                " there is nothing to do",
            ]
        );
    }

    #[test]
    fn apt_refreshes_then_upgrades_with_an_unknown_total() {
        let mut runner = FakeRunner::new([
            Ok(vec!["Hit:1 http://deb.debian.org stable InRelease"]),
            Ok(vec![
                "The following packages will be upgraded:",
                "Unpacking bash (5.2)",
                "Setting up bash (5.2)",
            ]),
        ]);
        let (status, statuses) =
            run_report(Some(manager(Kind::Apt, "/usr/bin/apt-get")), &mut runner);
        assert_eq!(status, said::FINISHED);
        assert_eq!(progress_of(&statuses), vec![(0, 0)]);
        let outputs = outputs_of(&statuses);
        assert_eq!(outputs[0], "$ apt-get update");
        assert!(outputs.contains(&"Hit:1 http://deb.debian.org stable InRelease"));
        assert!(outputs.contains(&"The following packages will be upgraded:"));
        assert!(outputs.contains(&"Setting up bash (5.2)"));
        assert!(outputs.contains(
            &"$ apt-get -y -o Dpkg::Options::=--force-confdef -o Dpkg::Options::=--force-confold full-upgrade"
        ));
        assert_eq!(runner.calls.len(), 2);
        assert_eq!(runner.calls[0].args, &["update"][..]);
        assert_eq!(runner.calls[1].args[0], "-y");
        assert_eq!(runner.calls[1].args.last().copied(), Some("full-upgrade"));
    }

    #[test]
    fn apt_with_no_upgrades_is_up_to_date() {
        let mut runner = FakeRunner::new([
            Ok(vec!["Hit:1 http://deb.debian.org stable InRelease"]),
            Ok(vec![
                "Calculating upgrade...",
                "0 upgraded, 0 newly installed, 0 to remove and 0 not upgraded.",
            ]),
        ]);
        let (status, statuses) =
            run_report(Some(manager(Kind::Apt, "/usr/bin/apt-get")), &mut runner);
        assert_eq!(status, said::UP_TO_DATE);
        assert!(progress_of(&statuses).is_empty());
        assert!(
            outputs_of(&statuses)
                .contains(&"0 upgraded, 0 newly installed, 0 to remove and 0 not upgraded.")
        );
    }

    #[test]
    fn a_failed_refresh_stops_before_the_upgrade() {
        let mut runner = FakeRunner::new([Err("Temporary failure resolving 'deb.debian.org'")]);
        let (status, statuses) =
            run_report(Some(manager(Kind::Apt, "/usr/bin/apt-get")), &mut runner);
        assert_eq!(
            status,
            said::failed("Temporary failure resolving 'deb.debian.org'")
        );
        assert!(progress_of(&statuses).is_empty());
        assert_eq!(outputs_of(&statuses), vec!["$ apt-get update"]);
        assert_eq!(runner.calls.len(), 1);
    }

    #[test]
    fn a_failed_upgrade_reports_the_manager_s_error() {
        let mut runner = FakeRunner::new([Ok(Vec::new()), Err("E: Unable to fetch some archives")]);
        let (status, statuses) =
            run_report(Some(manager(Kind::Apt, "/usr/bin/apt-get")), &mut runner);
        assert_eq!(status, said::failed("E: Unable to fetch some archives"));
        assert!(progress_of(&statuses).is_empty());
        assert_eq!(outputs_of(&statuses).len(), 2, "one command line per step");
        assert_eq!(runner.calls.len(), 2);
    }

    #[test]
    fn no_supported_manager_is_unavailable() {
        let mut runner = FakeRunner::new([]);
        let (status, statuses) = run_report(None, &mut runner);
        assert_eq!(status, said::UNAVAILABLE);
        assert!(statuses.is_empty());
        assert!(runner.calls.is_empty());
    }

    #[test]
    fn without_network_the_manager_is_not_started() {
        let mut runner = FakeRunner::new([Ok(vec!["( 1/1) upgrading bash"])]);
        let mut statuses = Vec::new();
        let status = perform(
            Some(manager(Kind::Pacman, "/usr/bin/pacman")),
            false,
            &mut runner,
            &mut |status| statuses.push(status.to_owned()),
        );
        assert_eq!(status, said::OFFLINE);
        assert!(statuses.is_empty());
        assert!(runner.calls.is_empty(), "no package manager is spawned");

        // No manager still wins over no network: connecting would not help.
        let status = perform(None, false, &mut runner, &mut |_| {});
        assert_eq!(status, said::UNAVAILABLE);
    }
}

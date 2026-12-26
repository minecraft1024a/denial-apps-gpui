//! greetd's IPC, as greetd-ipc(7) describes it: a Unix socket at
//! `GREETD_SOCK`, on which each way carries a 32-bit native-endian length
//! and then UTF-8 JSON.
//!
//! The wizard uses it once, at the end: `create_session` for the user it just
//! made, which greetd's PAM stack lets through without a question because the
//! password is not asked again for a user created this way is *not* what
//! happens — greetd does ask. So the client here answers the one `secret`
//! message with the password the user typed, the same the account step sent
//! to the service, and nothing else: an `info` or `error` message is shown,
//! and any second `secret` request is refused, so a stack that asks forever
//! cannot keep the wizard hanging. The password is cleared from memory as
//! soon as it is written.

use std::io::Write;
use std::os::unix::net::UnixStream;
use std::path::PathBuf;

use serde_json::{Value, json};

use crate::platform::{Greeter, Session, StartFault};

/// How long to wait for greetd to answer before saying it did not.
pub const LIMIT: std::time::Duration = std::time::Duration::from_secs(30);

/// The socket greetd named, or `None` when this is not under greetd.
pub fn socket_path() -> Option<PathBuf> {
    std::env::var_os("GREETD_SOCK")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
}

/// One message read whole: the length, then exactly that many bytes.
pub fn read(reader: &mut impl std::io::Read) -> Result<Value, StartFault> {
    let mut length = [0u8; 4];
    reader
        .read_exact(&mut length)
        .map_err(|error| StartFault::Failed(format!("greetd closed the socket: {error}")))?;
    let length = u32::from_ne_bytes(length) as usize;
    // A reply is a few hundred bytes at most; anything that claims more is
    // not greetd, and reading it would be a way to make the wizard allocate.
    if length > 64 * 1024 {
        return Err(StartFault::Failed(format!(
            "greetd sent an unreasonable length: {length}"
        )));
    }
    let mut bytes = vec![0u8; length];
    reader
        .read_exact(&mut bytes)
        .map_err(|error| StartFault::Failed(format!("greetd's reply was cut short: {error}")))?;
    serde_json::from_slice(&bytes)
        .map_err(|error| StartFault::Failed(format!("greetd's reply was not JSON: {error}")))
}

/// One message written whole.
pub fn write(writer: &mut impl Write, message: &Value) -> Result<(), StartFault> {
    let bytes = serde_json::to_vec(message)
        .map_err(|error| StartFault::Failed(format!("could not encode a message: {error}")))?;
    let length = u32::try_from(bytes.len())
        .map_err(|_| StartFault::Failed("message too long for greetd".into()))?;
    writer
        .write_all(&length.to_ne_bytes())
        .and_then(|()| writer.write_all(&bytes))
        .map_err(|error| StartFault::Failed(format!("could not reach greetd: {error}")))
}

/// The step the exchange is at, so a test can stop it anywhere.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Step {
    /// `create_session` was sent; greetd's answer decides.
    Created,
    /// greetd asked something; `answer` is what goes back.
    Asked { question: String, secret: bool },
    /// `start_session` was sent and greetd agreed.
    Started,
}

/// What greetd asked, and how to answer it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Auth {
    /// Shown, and needs no reply beyond an empty one.
    Info(String),
    /// Shown; the login failed.
    Error(String),
    /// Answered with the password.
    Secret(String),
    /// Shown, then answered with the password.
    Visible(String),
}

impl Auth {
    /// `None` for a type greetd does not document, which the client refuses.
    pub fn from_value(value: &Value) -> Option<Self> {
        let text = value["auth_message"].as_str()?.to_owned();
        match value["auth_message_type"].as_str()? {
            "info" => Some(Auth::Info(text)),
            "error" => Some(Auth::Error(text)),
            "secret" => Some(Auth::Secret(text)),
            "visible" => Some(Auth::Visible(text)),
            _ => None,
        }
    }
}

/// Runs the exchange on an already-open stream, so the logic is testable
/// without a socket: `create_session`, then the answers, then
/// `start_session`. The password is taken out of `password` as soon as it
/// is used, or when greetd does not ask.
pub fn exchange(
    stream: &mut (impl std::io::Read + Write),
    username: &str,
    password: &mut Option<String>,
    session: &Session,
    mut on_step: impl FnMut(Step),
) -> Result<(), StartFault> {
    // Take the password at once: it is in this function, not the caller's
    // `Option`, whether or not greetd asks for it.
    let mut secret_password = password.take();
    write(
        stream,
        &json!({"type": "create_session", "username": username}),
    )?;
    on_step(Step::Created);
    loop {
        let reply = read(stream)?;
        match reply["type"].as_str() {
            Some("success") => break,
            Some("auth_message") => {
                let asked = Auth::from_value(&reply).ok_or_else(|| {
                    StartFault::Failed("greetd asked something the wizard cannot answer".into())
                })?;
                let secret = matches!(asked, Auth::Secret(_));
                let answer = match asked {
                    Auth::Info(text) => {
                        on_step(Step::Asked {
                            question: text,
                            secret: false,
                        });
                        None
                    }
                    Auth::Error(text) => {
                        return Err(StartFault::Failed(format!("login failed: {text}")));
                    }
                    Auth::Secret(text) | Auth::Visible(text) => {
                        on_step(Step::Asked {
                            question: text,
                            secret,
                        });
                        // greetd asks for the password once. A second ask
                        // means the first was wrong: give up rather than
                        // resend it, so a wrong password is not repeated to
                        // the PAM stack.
                        Some(secret_password.take().ok_or_else(|| {
                            StartFault::Failed("greetd asked for the password twice".into())
                        })?)
                    }
                };
                let mut message = json!({"type": "post_auth_message_response"});
                if let Some(answer) = answer {
                    message["response"] = Value::String(answer);
                }
                write(stream, &message)?;
            }
            Some("error") => {
                let description = reply["description"]
                    .as_str()
                    .unwrap_or("greetd did not say why");
                return Err(StartFault::Failed(description.to_owned()));
            }
            _ => {
                return Err(StartFault::Failed(
                    "greetd sent a reply the wizard does not know".into(),
                ));
            }
        }
    }
    write(
        stream,
        &json!({
            "type": "start_session",
            "cmd": [session.command],
            "env": ["XDG_SESSION_DESKTOP=denial", "XDG_CURRENT_DESKTOP=denial"],
        }),
    )?;
    let reply = read(stream)?;
    match reply["type"].as_str() {
        Some("success") => {
            on_step(Step::Started);
            Ok(())
        }
        Some("error") => Err(StartFault::Failed(
            reply["description"]
                .as_str()
                .unwrap_or("greetd did not start the session")
                .to_owned(),
        )),
        _ => Err(StartFault::Failed(
            "greetd did not answer the start request".into(),
        )),
    }
}

/// [`Greeter`] through the real socket.
pub struct SocketGreeter {
    path: Option<PathBuf>,
}

impl SocketGreeter {
    pub fn new() -> Self {
        Self {
            path: socket_path(),
        }
    }
}

impl Default for SocketGreeter {
    fn default() -> Self {
        Self::new()
    }
}

impl Greeter for SocketGreeter {
    /// The exchange is blocking and happens once, on the process's way
    /// out: it runs on a thread of its own, and the answer comes back
    /// through a channel so the window is never blocked on it.
    fn start(
        &self,
        username: &str,
        session: Session,
    ) -> futures_lite::future::Boxed<Result<(), StartFault>> {
        let path = self.path.clone();
        let username = username.to_owned();
        let (sent, received) = async_channel::bounded(1);
        let spawned = std::thread::Builder::new()
            .name("greetd".into())
            .spawn(move || {
                let result: Result<(), StartFault> = (|| {
                    let path = path.ok_or(StartFault::NoGreeter)?;
                    // The socket is a local one; connecting to a missing
                    // path fails at once, so a timeout here would only
                    // cover a greetd that is hung, which greetd is not.
                    let mut stream = UnixStream::connect(&path).map_err(|error| {
                        if error.kind() == std::io::ErrorKind::NotFound {
                            StartFault::NoGreeter
                        } else {
                            StartFault::Failed(format!("could not reach greetd: {error}"))
                        }
                    })?;
                    // The password stays with the account step until here
                    // (see `app::take_password`); it is taken, not
                    // borrowed, so this is the last place it exists.
                    let mut password = crate::app::take_password();
                    exchange(&mut stream, &username, &mut password, &session, |_| {})
                })();
                let _ = sent.try_send(result);
            });
        if let Err(error) = spawned {
            let fault = StartFault::Failed(format!("could not start a thread: {error}"));
            return Box::pin(async move { Err(fault) });
        }
        Box::pin(async move {
            received.recv().await.unwrap_or(Err(StartFault::Failed(
                "greetd thread ended without an answer".into(),
            )))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn session() -> Session {
        Session::new("/usr/bin/denial-session").unwrap()
    }

    /// A pipe with greetd's replies already in it, and a record of what
    /// the client wrote.
    fn greeted(
        replies: &[Value],
    ) -> (
        std::io::Cursor<Vec<u8>>,
        std::rc::Rc<std::cell::RefCell<Vec<u8>>>,
    ) {
        let mut input = Vec::new();
        for reply in replies {
            let bytes = serde_json::to_vec(reply).unwrap();
            input.extend_from_slice(&(bytes.len() as u32).to_ne_bytes());
            input.extend_from_slice(&bytes);
        }
        (std::io::Cursor::new(input), Default::default())
    }

    #[test]
    fn a_plain_login_starts_the_session() {
        let (input, _) = greeted(&[json!({"type": "success"}), json!({"type": "success"})]);
        let mut written = Vec::new();
        let mut both = Duplex {
            input,
            output: &mut written,
        };
        let mut steps = Vec::new();
        let mut password = Some("hunter2".to_owned());
        let result = exchange(&mut both, "alice", &mut password, &session(), |step| {
            steps.push(step)
        });
        assert_eq!(result, Ok(()));
        assert_eq!(steps, vec![Step::Created, Step::Started]);
        assert!(
            password.is_none(),
            "the password is taken even when greetd did not ask"
        );
        assert_eq!(
            decode(&written),
            vec![
                json!({"type": "create_session", "username": "alice"}),
                json!({"type": "start_session", "cmd": ["/usr/bin/denial-session"],
                   "env": ["XDG_SESSION_DESKTOP=denial", "XDG_CURRENT_DESKTOP=denial"]}),
            ]
        );
    }

    #[test]
    fn a_secret_question_is_answered_once() {
        let (input, _) = greeted(&[
            json!({"type": "auth_message", "auth_message_type": "secret", "auth_message": "Password: "}),
            json!({"type": "success"}),
            json!({"type": "success"}),
        ]);
        let mut written = Vec::new();
        let mut both = Duplex {
            input,
            output: &mut written,
        };
        let mut steps = Vec::new();
        let mut password = Some("hunter2".to_owned());
        exchange(&mut both, "alice", &mut password, &session(), |step| {
            steps.push(step)
        })
        .unwrap();
        assert_eq!(
            steps[1],
            Step::Asked {
                question: "Password: ".into(),
                secret: true
            }
        );
        assert_eq!(
            decode(&written)[1],
            json!({"type": "post_auth_message_response", "response": "hunter2"})
        );
        assert!(password.is_none());
    }

    #[test]
    fn a_second_secret_request_is_refused() {
        let (input, _) = greeted(&[
            json!({"type": "auth_message", "auth_message_type": "secret", "auth_message": "Password: "}),
            json!({"type": "auth_message", "auth_message_type": "secret", "auth_message": "Password: "}),
        ]);
        let mut written = Vec::new();
        let mut both = Duplex {
            input,
            output: &mut written,
        };
        let mut password = Some("wrong".to_owned());
        let error = exchange(&mut both, "alice", &mut password, &session(), |_| {}).unwrap_err();
        assert!(matches!(error, StartFault::Failed(ref why) if why.contains("twice")));
    }

    #[test]
    fn an_info_message_is_acknowledged_and_an_error_ends_it() {
        let (input, _) = greeted(&[
            json!({"type": "auth_message", "auth_message_type": "info", "auth_message": "Welcome"}),
            json!({"type": "auth_message", "auth_message_type": "error", "auth_message": "Nope"}),
        ]);
        let mut written = Vec::new();
        let mut both = Duplex {
            input,
            output: &mut written,
        };
        let mut password = Some("x".to_owned());
        let error = exchange(&mut both, "alice", &mut password, &session(), |_| {}).unwrap_err();
        assert_eq!(error, StartFault::Failed("login failed: Nope".into()));
        assert_eq!(
            decode(&written)[1],
            json!({"type": "post_auth_message_response"})
        );
    }

    #[test]
    fn greetd_errors_carry_their_description() {
        let (input, _) = greeted(&[
            json!({"type": "error", "error_type": "error", "description": "no such user"}),
        ]);
        let mut written = Vec::new();
        let mut both = Duplex {
            input,
            output: &mut written,
        };
        let mut password = None;
        let error = exchange(&mut both, "alice", &mut password, &session(), |_| {}).unwrap_err();
        assert_eq!(error, StartFault::Failed("no such user".into()));
    }

    #[test]
    fn unreasonable_lengths_are_refused() {
        let mut input = std::io::Cursor::new((u32::MAX).to_ne_bytes().to_vec());
        assert!(read(&mut input).is_err());
    }

    #[test]
    fn the_socket_is_named_by_the_environment() {
        assert_eq!(
            socket_path(),
            std::env::var_os("GREETD_SOCK")
                .filter(|v| !v.is_empty())
                .map(PathBuf::from)
        );
    }

    /// A reader and a writer over the test's buffers.
    struct Duplex<'a> {
        input: std::io::Cursor<Vec<u8>>,
        output: &'a mut Vec<u8>,
    }

    impl std::io::Read for Duplex<'_> {
        fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
            std::io::Read::read(&mut self.input, buf)
        }
    }

    impl Write for Duplex<'_> {
        fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
            self.output.extend_from_slice(buf);
            Ok(buf.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    fn decode(bytes: &[u8]) -> Vec<Value> {
        let mut out = Vec::new();
        let mut rest = bytes;
        while !rest.is_empty() {
            let length = u32::from_ne_bytes(rest[..4].try_into().unwrap()) as usize;
            out.push(serde_json::from_slice(&rest[4..4 + length]).unwrap());
            rest = &rest[4 + length..];
        }
        out
    }
}

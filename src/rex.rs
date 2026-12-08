//! The Rex terminal multiplexer, behind a trait so tests can use a fake.

use std::ffi::OsString;
use std::path::PathBuf;
use std::process::Command;

use anyhow::{Context, Result, bail};
use serde::Deserialize;

/// A Rex session as reported by `rex ls --json`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Session {
    pub id: String,
    pub label: String,
}

/// What to start in a new session.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewSession {
    pub label: String,
    pub cwd: PathBuf,
    /// `NAME=VALUE` pairs set in the session's terminal.
    pub env: Vec<(String, String)>,
    /// Program and arguments to run; empty means the user's shell.
    pub command: Vec<String>,
}

pub trait Rex {
    /// All sessions on the server.
    fn sessions(&self) -> Result<Vec<Session>>;
    /// Create a session and return its ID.
    fn create(&self, session: &NewSession) -> Result<String>;
    /// Kill the session with this ID.
    fn kill(&self, id: &str) -> Result<()>;

    /// Sessions whose label is `label`.
    fn find(&self, label: &str) -> Result<Vec<Session>> {
        Ok(self
            .sessions()?
            .into_iter()
            .filter(|s| s.label == label)
            .collect())
    }
}

/// Talks to Rex by running the `rex` executable.
#[derive(Debug, Clone)]
pub struct RexCli {
    program: OsString,
}

impl Default for RexCli {
    fn default() -> Self {
        RexCli {
            program: "rex".into(),
        }
    }
}

impl RexCli {
    fn run(&self, args: &[OsString]) -> Result<String> {
        let sub = args
            .first()
            .map(|a| a.to_string_lossy().into_owned())
            .unwrap_or_default();
        let out = Command::new(&self.program)
            .args(args)
            .output()
            .with_context(|| {
                format!("failed to run `rex {sub}` (is Rex installed and on PATH?)")
            })?;
        if !out.status.success() {
            let stderr = String::from_utf8_lossy(&out.stderr);
            bail!(
                "`rex {sub}` failed: {}",
                stderr.trim().trim_start_matches("Error: ")
            );
        }
        Ok(String::from_utf8_lossy(&out.stdout).into_owned())
    }
}

#[derive(Deserialize)]
struct LsOutput {
    #[serde(default)]
    sessions: Vec<LsSession>,
}

#[derive(Deserialize)]
struct LsSession {
    session_id: String,
    #[serde(default)]
    label: Option<String>,
}

/// Parse the output of `rex ls --json`.
pub fn parse_sessions(json: &str) -> Result<Vec<Session>> {
    let parsed: LsOutput =
        serde_json::from_str(json).context("could not parse `rex ls --json` output")?;
    Ok(parsed
        .sessions
        .into_iter()
        .map(|s| Session {
            id: s.session_id,
            label: s.label.unwrap_or_default(),
        })
        .collect())
}

/// Arguments for `rex new` that create `session`.
pub fn new_args(session: &NewSession) -> Vec<OsString> {
    let mut args: Vec<OsString> = vec![
        "new".into(),
        session.label.clone().into(),
        "--cwd".into(),
        session.cwd.clone().into(),
    ];
    for (name, value) in &session.env {
        args.push("--env".into());
        args.push(format!("{name}={value}").into());
    }
    if !session.command.is_empty() {
        args.push("--".into());
        args.extend(session.command.iter().map(OsString::from));
    }
    args
}

impl Rex for RexCli {
    fn sessions(&self) -> Result<Vec<Session>> {
        parse_sessions(&self.run(&["ls".into(), "--json".into()])?)
    }

    fn create(&self, session: &NewSession) -> Result<String> {
        let out = self.run(&new_args(session))?;
        let id = out.trim();
        if id.is_empty() {
            bail!("`rex new` did not print a session ID");
        }
        Ok(id.to_string())
    }

    fn kill(&self, id: &str) -> Result<()> {
        self.run(&["kill".into(), id.into()]).map(drop)
    }
}

/// An in-memory Rex for unit tests. Integration tests use a fake `rex`
/// executable instead (see `tests/common/mod.rs`).
#[cfg(test)]
#[derive(Debug, Default)]
pub struct FakeRex {
    pub sessions: std::cell::RefCell<Vec<(Session, NewSession)>>,
    next: std::cell::Cell<u32>,
}

#[cfg(test)]
impl FakeRex {
    /// The session spec created under `label`, if any.
    pub fn created(&self, label: &str) -> Option<NewSession> {
        self.sessions
            .borrow()
            .iter()
            .find(|(s, _)| s.label == label)
            .map(|(_, spec)| spec.clone())
    }
}

#[cfg(test)]
impl Rex for FakeRex {
    fn sessions(&self) -> Result<Vec<Session>> {
        Ok(self
            .sessions
            .borrow()
            .iter()
            .map(|(s, _)| s.clone())
            .collect())
    }

    fn create(&self, session: &NewSession) -> Result<String> {
        let n = self.next.get() + 1;
        self.next.set(n);
        let id = format!("session:fake-{n}");
        self.sessions.borrow_mut().push((
            Session {
                id: id.clone(),
                label: session.label.clone(),
            },
            session.clone(),
        ));
        Ok(id)
    }

    fn kill(&self, id: &str) -> Result<()> {
        let mut sessions = self.sessions.borrow_mut();
        let before = sessions.len();
        sessions.retain(|(s, _)| s.id != id);
        if sessions.len() == before {
            bail!("session target {id:?} not found");
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_ls_json() {
        let json = r#"{"sessions":[
            {"session_id":"session:1","label":"feat/x"},
            {"session_id":"session:2"}
        ]}"#;
        let sessions = parse_sessions(json).unwrap();
        assert_eq!(
            sessions,
            [
                Session {
                    id: "session:1".into(),
                    label: "feat/x".into()
                },
                Session {
                    id: "session:2".into(),
                    label: String::new()
                },
            ]
        );
        assert!(parse_sessions(r#"{"sessions":[]}"#).unwrap().is_empty());
        assert!(parse_sessions("not json").is_err());
    }

    #[test]
    fn builds_new_args() {
        let spec = NewSession {
            label: "feat/x".into(),
            cwd: PathBuf::from("wt"),
            env: vec![("A".into(), "1".into())],
            command: vec!["claude".into(), "--resume".into()],
        };
        let args: Vec<String> = new_args(&spec)
            .into_iter()
            .map(|a| a.into_string().unwrap())
            .collect();
        assert_eq!(
            args,
            [
                "new", "feat/x", "--cwd", "wt", "--env", "A=1", "--", "claude", "--resume"
            ]
        );
    }

    #[test]
    fn shell_session_has_no_command_separator() {
        let spec = NewSession {
            label: "b".into(),
            cwd: PathBuf::from("wt"),
            env: vec![],
            command: vec![],
        };
        assert!(!new_args(&spec).iter().any(|a| a == "--"));
    }

    #[test]
    fn fake_creates_finds_and_kills() {
        let rex = FakeRex::default();
        let spec = NewSession {
            label: "b".into(),
            cwd: PathBuf::from("wt"),
            env: vec![],
            command: vec![],
        };
        let id = rex.create(&spec).unwrap();
        assert_eq!(rex.find("b").unwrap().len(), 1);
        rex.kill(&id).unwrap();
        assert!(rex.find("b").unwrap().is_empty());
        assert!(rex.kill(&id).is_err());
    }
}

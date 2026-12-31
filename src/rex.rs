//! The Rex terminal multiplexer, behind a trait so tests can use a fake.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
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
    /// Whether the session with this ID contains `block`.
    fn has_block(&self, id: &str, block: &str) -> Result<bool>;

    /// Sessions whose label is `label`.
    fn find(&self, label: &str) -> Result<Vec<Session>> {
        Ok(self
            .sessions()?
            .into_iter()
            .filter(|s| s.label == label)
            .collect())
    }
}

/// Talks to Rex by running the `rex` executable (`rex.com` on Windows, see
/// `find_rex_com`).
#[derive(Debug, Clone)]
pub struct RexCli {
    program: OsString,
}

impl Default for RexCli {
    fn default() -> Self {
        RexCli {
            program: default_program(),
        }
    }
}

/// The program `RexCli` runs: on Windows, `rex.com` when it is the first Rex
/// that `Command::new("rex")` would find; otherwise `rex`.
fn default_program() -> OsString {
    if cfg!(windows) {
        // `Command` looks in the directory of the running executable, then in
        // the system directories (which hold no Rex), then on PATH.
        let exe_dir = std::env::current_exe()
            .ok()
            .and_then(|exe| exe.parent().map(Path::to_path_buf));
        let path = std::env::var_os("PATH").unwrap_or_default();
        if let Some(com) = find_rex_com(exe_dir.into_iter().chain(std::env::split_paths(&path))) {
            return com.into_os_string();
        }
    }
    "rex".into()
}

/// On Windows, Rex installs `rex.exe` (the GUI desktop app) next to `rex.com`
/// (the console CLI). Shells run `rex.com` because `PATHEXT` lists `.COM`
/// before `.EXE`, but `Command::new("rex")` only tries `rex.exe`. That process
/// has no console, so the console server it starts opens a terminal window.
///
/// Returns `rex.com` from the first directory in `dirs` that has `rex.com` or
/// `rex.exe`, or `None` if that directory has only `rex.exe` or no directory
/// has either. Rex found through an entry that is not absolute (such as `.`,
/// `bin` or an empty entry, which name the current directory) also gives
/// `None`: `rw` then runs `rex` as before rather than pick a `rex.com` from the
/// current directory or skip past that Rex to a later one.
fn find_rex_com(dirs: impl IntoIterator<Item = PathBuf>) -> Option<PathBuf> {
    for dir in dirs {
        let com = dir.join("rex.com");
        let has_com = exists(&com);
        if has_com && dir.is_absolute() {
            return Some(com);
        }
        if has_com || exists(&dir.join("rex.exe")) {
            return None;
        }
    }
    None
}

/// Whether `path` names a directory entry that is not a directory. Links count
/// even when they cannot be followed, such as the app execution aliases that
/// Store installs put in `WindowsApps`, which `Path::is_file` reports as
/// missing.
fn exists(path: &Path) -> bool {
    path.symlink_metadata().is_ok_and(|m| !m.is_dir())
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
                if self.program == "rex" {
                    format!("failed to run `rex {sub}` (is Rex installed and on PATH?)")
                } else {
                    format!(
                        "failed to run `rex {sub}` with {}",
                        Path::new(&self.program).display()
                    )
                }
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

#[derive(Deserialize)]
struct BlockLsOutput {
    blocks: Vec<LsBlock>,
}

#[derive(Deserialize)]
struct LsBlock {
    block_id: String,
}

/// Parse the block IDs in the output of `rex block ls --json`.
fn parse_block_ids(json: &str) -> Result<Vec<String>> {
    let parsed: BlockLsOutput =
        serde_json::from_str(json).context("could not parse `rex block ls --json` output")?;
    Ok(parsed.blocks.into_iter().map(|b| b.block_id).collect())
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

    fn has_block(&self, id: &str, block: &str) -> Result<bool> {
        let out = self.run(&[
            "block".into(),
            "ls".into(),
            "--session".into(),
            id.into(),
            "--json".into(),
        ])?;
        Ok(parse_block_ids(&out)?.iter().any(|b| b == block))
    }
}

/// An in-memory Rex for unit tests. Integration tests use a fake `rex`
/// executable instead (see `tests/common/mod.rs`).
#[cfg(test)]
#[derive(Default)]
pub struct FakeRex {
    pub sessions: std::cell::RefCell<Vec<(Session, NewSession)>>,
    next: std::cell::Cell<u32>,
    on_kill: std::cell::Cell<Option<Box<dyn FnOnce()>>>,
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

    /// Run `f` when the next session is killed.
    pub fn on_kill(&self, f: impl FnOnce() + 'static) {
        self.on_kill.set(Some(Box::new(f)));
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
        if let Some(f) = self.on_kill.take() {
            f();
        }
        Ok(())
    }

    /// Session `session:fake-1` has the single block `block:fake-1`.
    fn has_block(&self, id: &str, block: &str) -> Result<bool> {
        Ok(id.replace("session:", "block:") == block)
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
    fn parses_block_ls_json() {
        let json = r#"{"blocks":[
            {"block_id":"block:1","label":"","window_id":"window:1"},
            {"block_id":"block:2"}
        ]}"#;
        assert_eq!(parse_block_ids(json).unwrap(), ["block:1", "block:2"]);
        assert!(parse_block_ids("{}").is_err());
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

    /// Temporary directories `a`, `b`, … holding the given files.
    fn path_dirs(files: &[&[&str]]) -> (tempfile::TempDir, Vec<PathBuf>) {
        let tmp = tempfile::tempdir().unwrap();
        let dirs = files
            .iter()
            .enumerate()
            .map(|(i, names)| {
                // Absolute even when TMPDIR is relative.
                let dir = tmp
                    .path()
                    .canonicalize()
                    .unwrap()
                    .join(((b'a' + i as u8) as char).to_string());
                std::fs::create_dir(&dir).unwrap();
                for name in *names {
                    std::fs::write(dir.join(name), "").unwrap();
                }
                dir
            })
            .collect();
        (tmp, dirs)
    }

    #[test]
    fn finds_rex_com_in_first_rex_dir() {
        let (_tmp, dirs) = path_dirs(&[&[], &["rex.com"], &["rex.com"]]);
        assert_eq!(find_rex_com(dirs.clone()), Some(dirs[1].join("rex.com")));

        let (_tmp, dirs) = path_dirs(&[&["rex.exe", "rex.com"]]);
        assert_eq!(find_rex_com(dirs.clone()), Some(dirs[0].join("rex.com")));
    }

    #[test]
    fn earlier_rex_exe_without_rex_com_wins() {
        let (_tmp, dirs) = path_dirs(&[&["rex.exe"], &["rex.com"]]);
        assert_eq!(find_rex_com(dirs), None);
    }

    #[test]
    fn no_rex_com_without_rex() {
        let (_tmp, dirs) = path_dirs(&[&[], &["other.com"]]);
        assert_eq!(find_rex_com(dirs), None);
        assert_eq!(find_rex_com(Vec::new()), None);
    }

    /// `dir` spelled relative to the current directory (which tests must not
    /// change: it is shared by the whole process).
    #[cfg(unix)]
    fn relative_to_cwd(dir: &Path) -> PathBuf {
        let mut relative = PathBuf::new();
        for _ in std::env::current_dir().unwrap().components().skip(1) {
            relative.push("..");
        }
        relative.push(dir.strip_prefix("/").unwrap());
        assert!(relative.is_relative() && relative.is_dir());
        relative
    }

    #[test]
    #[cfg(unix)]
    fn rex_in_relative_dir_keeps_plain_rex() {
        let (_tmp, dirs) = path_dirs(&[&["rex.com"]]);
        assert_eq!(find_rex_com([relative_to_cwd(&dirs[0])]), None);

        let (_tmp, dirs) = path_dirs(&[&["rex.exe"], &["rex.com"]]);
        assert_eq!(
            find_rex_com([relative_to_cwd(&dirs[0]), dirs[1].clone()]),
            None
        );
    }

    #[test]
    #[cfg(unix)]
    fn relative_dir_without_rex_is_passed_over() {
        let (_tmp, dirs) = path_dirs(&[&[], &["rex.com"]]);
        assert_eq!(
            find_rex_com([relative_to_cwd(&dirs[0]), dirs[1].clone()]),
            Some(dirs[1].join("rex.com"))
        );
    }

    #[test]
    #[cfg(unix)]
    fn rex_exe_link_that_cannot_be_followed_counts() {
        // Like a Store app execution alias, which `is_file` reports as missing.
        let (_tmp, dirs) = path_dirs(&[&[], &["rex.com"]]);
        std::os::unix::fs::symlink(dirs[0].join("missing"), dirs[0].join("rex.exe")).unwrap();
        assert_eq!(find_rex_com(dirs), None);
    }

    #[test]
    fn directory_named_rex_exe_does_not_count() {
        let (_tmp, dirs) = path_dirs(&[&[], &["rex.com"]]);
        std::fs::create_dir(dirs[0].join("rex.exe")).unwrap();
        assert_eq!(find_rex_com(dirs.clone()), Some(dirs[1].join("rex.com")));
    }

    #[test]
    fn launch_error_names_resolved_program() {
        let tmp = tempfile::tempdir().unwrap();
        let program = tmp.path().join("rex.com");
        let rex = RexCli {
            program: program.clone().into_os_string(),
        };
        let err = format!("{:#}", rex.sessions().unwrap_err());
        assert!(
            err.starts_with(&format!(
                "failed to run `rex ls` with {}",
                program.display()
            )),
            "{err}"
        );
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

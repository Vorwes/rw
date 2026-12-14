//! The `rw` subcommands.

pub mod ls;
pub mod new;
pub mod open;
pub mod prune;
pub mod rm;

use std::path::{Path, PathBuf};

use anyhow::Result;

use crate::config::Config;
use crate::git::Repo;
use crate::rex::{NewSession, Rex};
use crate::shellwords;

/// Everything a command needs: the repository, the merged config and Rex.
pub struct Context<'a> {
    pub repo: Repo,
    pub config: Config,
    pub rex: &'a dyn Rex,
}

impl<'a> Context<'a> {
    /// Discover the repository containing `cwd` and load its config.
    pub fn load(cwd: &Path, rex: &'a dyn Rex) -> Result<Self> {
        let repo = Repo::discover(cwd)?;
        let config = Config::load(&repo.main_root)?;
        Ok(Context { repo, config, rex })
    }
}

/// What to run in a new session.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Agent {
    /// The agent command from the config.
    Configured,
    /// An agent command given on the command line.
    Command(String),
    /// A plain shell.
    None,
}

/// The resolved command to start in a new Rex session.
enum SessionCommand<'a> {
    Agent(&'a str),
    Shell(&'a str),
    DefaultShell,
}

impl Agent {
    /// Decide what to run: an explicit or configured agent, else the
    /// configured shell, else Rex's default shell.
    fn resolve<'a>(&'a self, config: &'a Config) -> SessionCommand<'a> {
        let agent_cmd = match self {
            Agent::Configured => Some(config.agent.as_str()),
            Agent::Command(cmd) => Some(cmd.as_str()),
            Agent::None => None,
        }
        .filter(|cmd| !cmd.trim().is_empty());

        if let Some(cmd) = agent_cmd {
            return SessionCommand::Agent(cmd);
        }
        if !config.shell.trim().is_empty() {
            return SessionCommand::Shell(config.shell.as_str());
        }
        SessionCommand::DefaultShell
    }
}

/// Open a Rex session labelled `branch` in `path`, unless one already exists.
pub fn open_session(ctx: &Context, branch: &str, path: &Path, agent: &Agent) -> Result<()> {
    if let Some(existing) = ctx.rex.find(branch)?.first() {
        println!("Rex session '{branch}' is already open ({})", existing.id);
        return Ok(());
    }
    let (command, what) = match agent.resolve(&ctx.config) {
        SessionCommand::Agent(line) => {
            let words = shellwords::split(line)
                .map_err(|e| anyhow::anyhow!("invalid agent command: {e}"))?;
            (words, format!("`{}`", line.trim()))
        }
        SessionCommand::Shell(line) => {
            let words = shellwords::split(line)
                .map_err(|e| anyhow::anyhow!("invalid shell command: {e}"))?;
            (words, format!("`{}`", line.trim()))
        }
        SessionCommand::DefaultShell => (Vec::new(), "a shell".to_string()),
    };
    let session = NewSession {
        label: branch.to_string(),
        cwd: path.to_path_buf(),
        env: ctx.config.session_env(&ctx.repo.main_root, branch, path),
        command,
    };
    let id = ctx.rex.create(&session)?;
    println!("Opened Rex session '{branch}' running {what} ({id})");
    Ok(())
}

fn remove_worktree(ctx: &Context, path: &Path, branch: &str, force: bool) -> Result<()> {
    // Git can remove a missing worktree by path. A repository-wide prune
    // would also forget unrelated checkouts on unmounted disks.
    ctx.repo.remove_worktree(path, force)?;
    remove_empty_parents(path, branch);
    close_sessions(ctx, branch);
    Ok(())
}

/// Close sessions only after Git succeeds. Rex failures are warnings.
fn close_sessions(ctx: &Context, branch: &str) {
    let sessions = match ctx.rex.find(branch) {
        Ok(sessions) => sessions,
        Err(err) => {
            warn(&format!("could not list Rex sessions: {err:#}"));
            return;
        }
    };
    for session in sessions {
        match ctx.rex.kill(&session.id) {
            Ok(()) => println!("Closed Rex session '{branch}' ({})", session.id),
            Err(err) => warn(&format!(
                "could not close Rex session {}: {err:#}",
                session.id
            )),
        }
    }
}

/// After removing the worktree for a slashed branch such as `feat/x`, remove the
/// directories its slashes created (`feat/`) if they are now empty.
fn remove_empty_parents(path: &Path, branch: &str) {
    let branch_path: PathBuf = branch.split('/').collect();
    if !path.ends_with(&branch_path) {
        return;
    }
    let mut dir = path.parent();
    for _ in 1..branch_path.components().count() {
        match dir {
            Some(d) if std::fs::remove_dir(d).is_ok() => dir = d.parent(),
            _ => break,
        }
    }
}

/// Left-aligned columns separated by two spaces, without trailing spaces.
pub fn render_table<const N: usize>(rows: &[[String; N]]) -> String {
    let mut widths = [0usize; N];
    for row in rows {
        for (w, cell) in widths.iter_mut().zip(row) {
            *w = (*w).max(cell.chars().count());
        }
    }
    let mut out = String::new();
    for row in rows {
        let mut line = String::new();
        for (i, cell) in row.iter().enumerate() {
            if i > 0 {
                line.push_str("  ");
            }
            line.push_str(cell);
            if i + 1 < N {
                line.extend(std::iter::repeat_n(' ', widths[i] - cell.chars().count()));
            }
        }
        out.push_str(line.trim_end());
        out.push('\n');
    }
    out
}

pub fn warn(msg: &str) {
    eprintln!("rw: warning: {msg}");
}

#[cfg(all(test, unix))]
mod tests {
    use std::process::Command;

    use super::*;
    use crate::rex::FakeRex;

    /// Run git for test setup, isolated from the developer's git config and
    /// from GIT_* variables inherited from a hook.
    fn git(dir: &Path, args: &[&str]) -> String {
        let empty_config = dir.parent().unwrap().join("empty.gitconfig");
        std::fs::write(&empty_config, "").unwrap();
        let out = Command::new("git")
            .arg("-C")
            .arg(dir)
            .args(["-c", "user.name=t", "-c", "user.email=t@example.com"])
            .args(args)
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_CONFIG_GLOBAL", &empty_config)
            .env_remove("GIT_DIR")
            .env_remove("GIT_WORK_TREE")
            .env_remove("GIT_INDEX_FILE")
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "git {args:?} failed: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        String::from_utf8_lossy(&out.stdout).trim().to_string()
    }

    pub(super) fn repo() -> (tempfile::TempDir, PathBuf) {
        let tmp = tempfile::TempDir::new().unwrap();
        let root = tmp.path().canonicalize().unwrap().join("proj");
        std::fs::create_dir_all(&root).unwrap();
        git(&root, &["init", "-q", "-b", "main"]);
        git(&root, &["config", "core.excludesFile", "/dev/null"]);
        git(&root, &["commit", "-q", "--allow-empty", "-m", "init"]);
        (tmp, root)
    }

    #[test]
    fn new_and_rm_drive_rex_through_the_trait() {
        let (_tmp, root) = repo();
        let rex = FakeRex::default();
        let config = Config {
            agent: "agent --flag 'two words'".to_string(),
            env: [("TARGET".to_string(), "{repo}/t".to_string())].into(),
            ..Config::default()
        };
        let ctx = Context {
            repo: Repo::discover(&root).unwrap(),
            config,
            rex: &rex,
        };

        let args = new::NewArgs {
            branch: "feat/x".into(),
            base: None,
            agent: Agent::Configured,
        };
        new::run(&ctx, &args).unwrap();
        let wt = root
            .parent()
            .unwrap()
            .join("proj-worktrees")
            .join("feat")
            .join("x");
        let spec = rex.created("feat/x").expect("session created");
        assert_eq!(spec.cwd, wt);
        assert_eq!(spec.command, ["agent", "--flag", "two words"]);
        assert_eq!(
            spec.env,
            [("TARGET".to_string(), format!("{}/t", root.display()))]
        );

        // A second open reuses the session instead of creating another.
        open::run(&ctx, "feat/x").unwrap();
        assert_eq!(rex.find("feat/x").unwrap().len(), 1);

        let rm_args = rm::RmArgs {
            branch: "feat/x".into(),
            force: false,
            delete_branch: true,
        };
        rm::run(&ctx, &rm_args).unwrap();
        assert!(rex.sessions().unwrap().is_empty());
        assert!(!wt.exists());
        assert!(!wt.parent().unwrap().exists(), "empty feat/ is removed");
        assert_eq!(git(&root, &["branch", "--list", "feat/x"]), "");
    }
}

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

impl Agent {
    /// The command line as written, or `None` for a plain shell.
    fn command_line<'a>(&'a self, config: &'a Config) -> Option<&'a str> {
        match self {
            Agent::Configured => Some(config.agent.as_str()),
            Agent::Command(cmd) => Some(cmd.as_str()),
            Agent::None => None,
        }
        .filter(|cmd| !cmd.trim().is_empty())
    }
}

/// Open a Rex session labelled `branch` in `path`, unless one already exists.
pub fn open_session(ctx: &Context, branch: &str, path: &Path, agent: &Agent) -> Result<()> {
    if let Some(existing) = ctx.rex.find(branch)?.first() {
        println!("Rex session '{branch}' is already open ({})", existing.id);
        return Ok(());
    }
    let line = agent.command_line(&ctx.config);
    let command = match line {
        Some(line) => {
            shellwords::split(line).map_err(|e| anyhow::anyhow!("invalid agent command: {e}"))?
        }
        None => Vec::new(),
    };
    let session = NewSession {
        label: branch.to_string(),
        cwd: path.to_path_buf(),
        env: ctx.config.session_env(&ctx.repo.main_root, branch, path),
        command,
    };
    let id = ctx.rex.create(&session)?;
    let what = line.map_or_else(|| "a shell".to_string(), |l| format!("`{}`", l.trim()));
    println!("Opened Rex session '{branch}' running {what} ({id})");
    Ok(())
}

/// Kill every Rex session labelled `branch`. Rex failures become warnings so a
/// missing or stopped Rex does not block removing a worktree.
pub fn close_sessions(ctx: &Context, branch: &str) {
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
pub fn remove_empty_parents(path: &Path, branch: &str) {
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

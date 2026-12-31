//! The `rw` subcommands.

pub mod ls;
pub mod new;
pub mod open;
pub mod prune;
pub mod rm;

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use anyhow::{Result, bail};

use crate::config::Config;
use crate::git::Repo;
use crate::rex::{NewSession, Rex};
use crate::shellwords;

/// Everything a command needs: the repository, the merged config and Rex.
pub struct Context<'a> {
    pub repo: Repo,
    pub config: Config,
    pub rex: &'a dyn Rex,
    /// On Windows, the Rex block `rw` runs in, if any (see
    /// `runs_in_session`).
    pub own_block: Option<String>,
}

impl<'a> Context<'a> {
    /// Discover the repository containing `cwd` and load its config.
    pub fn load(cwd: &Path, rex: &'a dyn Rex) -> Result<Self> {
        let repo = Repo::discover(cwd)?;
        let config = Config::load(&repo.main_root)?;
        let own_block = if cfg!(windows) {
            std::env::var("REX_BLOCK").ok().filter(|b| !b.is_empty())
        } else {
            None
        };
        Ok(Context {
            repo,
            config,
            rex,
            own_block,
        })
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

/// Whether `rw` runs in a session that removing `branch`'s worktree would close.
///
/// Killing a session ends every program in it. On Windows that must happen
/// before the folder can be deleted, so `rw` would end itself halfway.
fn runs_in_session(ctx: &Context, branch: &str) -> Result<bool> {
    let Some(block) = &ctx.own_block else {
        return Ok(false);
    };
    // Without a session list nothing can be closed either; `close_sessions`
    // warns about that.
    for session in ctx.rex.find(branch).unwrap_or_default() {
        if ctx.rex.has_block(&session.id, block)? {
            return Ok(true);
        }
    }
    Ok(false)
}

/// How long to keep trying to delete a folder Git left behind, since the
/// programs of a closed session need a moment to exit.
const LEFTOVER_TIMEOUT: Duration = Duration::from_secs(5);

/// Remove the worktree at `path`, as listed by Git, and close its sessions.
fn remove_worktree(ctx: &Context, path: &Path, branch: &str, force: bool) -> Result<()> {
    // Git can remove a missing worktree by path. A repository-wide prune
    // would also forget unrelated checkouts on unmounted disks.
    if let Err(err) = ctx.repo.remove_worktree(path, force) {
        // Once Git accepts a removal it drops the registration, even if it then
        // fails to delete the folder. Windows cannot delete the current
        // directory of a running program, such as the session's shell.
        // A branch that is still checked out means the worktree was moved after
        // rw listed it, and Git refused the old path.
        let accepted = ctx.repo.worktrees().is_ok_and(|list| {
            list.iter()
                .all(|wt| wt.path != path && wt.branch.as_deref() != Some(branch))
        });
        if !accepted {
            return Err(err);
        }
        close_sessions(ctx, branch);
        delete_leftover(path, LEFTOVER_TIMEOUT)?;
        remove_empty_parents(path, branch);
        return Ok(());
    }
    remove_empty_parents(path, branch);
    close_sessions(ctx, branch);
    Ok(())
}

/// Delete the folder of a worktree Git has already unregistered, retrying
/// until `timeout` has passed.
fn delete_leftover(path: &Path, timeout: Duration) -> Result<()> {
    let start = Instant::now();
    loop {
        let Err(err) = std::fs::remove_dir_all(path) else {
            return Ok(());
        };
        if err.kind() == std::io::ErrorKind::NotFound && path.symlink_metadata().is_err() {
            return Ok(());
        }
        if start.elapsed() >= timeout {
            bail!(
                "Git removed the worktree, but its folder {} could not be deleted: {err}; \
                 close any program that is using it, then delete the folder yourself \
                 (the branch was kept)",
                path.display()
            );
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}

/// Call this only once Git has accepted the removal: if Git refuses, the
/// sessions must stay open. Rex failures are warnings.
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

#[cfg(test)]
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
        let root = tmp.path().join("proj");
        std::fs::create_dir_all(&root).unwrap();
        git(&root, &["init", "-q", "-b", "main"]);
        git(&root, &["config", "core.excludesFile", "/dev/null"]);
        git(&root, &["commit", "-q", "--allow-empty", "-m", "init"]);
        // Spell the path as Git does: temporary directories can be behind a
        // symlink (macOS) or a short 8.3 name (Windows).
        let root = Repo::discover(&root).unwrap().main_root;
        (tmp, root)
    }

    /// A context whose worktree for branch `b` has an open session.
    fn with_worktree<'a>(root: &Path, rex: &'a FakeRex) -> (Context<'a>, PathBuf) {
        let ctx = Context {
            repo: Repo::discover(root).unwrap(),
            config: Config::default(),
            rex,
            own_block: None,
        };
        let args = new::NewArgs {
            branch: "b".into(),
            base: None,
            agent: Agent::None,
        };
        new::run(&ctx, &args).unwrap();
        let wt = ctx.repo.find_worktree("b").unwrap().unwrap().path;
        (ctx, wt)
    }

    /// Stop `wt` from being deleted until the returned closure is called: a
    /// program runs in it, like the shell of an open session.
    #[cfg(windows)]
    fn hold(wt: &Path) -> impl FnOnce() + Send + 'static {
        use std::io::{BufRead, BufReader};
        let mut child = Command::new("ping")
            .args(["-n", "60", "127.0.0.1"])
            .current_dir(wt)
            .stdout(std::process::Stdio::piped())
            .spawn()
            .unwrap();
        // A new process only holds its directory once it has started up, so
        // wait for its first output.
        let mut stdout = BufReader::new(child.stdout.take().unwrap());
        stdout.read_line(&mut String::new()).unwrap();
        move || {
            child.kill().unwrap();
            child.wait().unwrap();
            drop(stdout);
        }
    }

    /// Stop `wt` from being deleted until the returned closure is called. Unix
    /// can delete a program's current directory, so use a read-only one.
    #[cfg(unix)]
    fn hold(wt: &Path) -> impl FnOnce() + Send + 'static {
        use std::os::unix::fs::PermissionsExt;
        let dir = wt.join("held");
        std::fs::create_dir(&dir).unwrap();
        std::fs::write(dir.join("file"), "").unwrap();
        let set_mode = |dir: &Path, mode| {
            std::fs::set_permissions(dir, std::fs::Permissions::from_mode(mode)).unwrap()
        };
        set_mode(&dir, 0o555);
        move || set_mode(&dir, 0o755)
    }

    #[test]
    fn rm_finishes_once_the_session_releases_the_folder() {
        let (_tmp, root) = repo();
        let rex = FakeRex::default();
        let (ctx, wt) = with_worktree(&root, &rex);
        let release = hold(&wt);
        // The session's programs exit a moment after `rex kill` returns.
        let folder = wt.clone();
        rex.on_kill(move || {
            assert!(folder.exists(), "Git must have failed to delete it");
            std::thread::spawn(move || {
                std::thread::sleep(Duration::from_millis(300));
                release();
            });
        });

        let args = rm::RmArgs {
            branch: "b".into(),
            force: true,
            delete_branch: true,
        };
        rm::run(&ctx, &args).unwrap();
        assert!(rex.sessions().unwrap().is_empty());
        assert!(!wt.exists());
        assert_eq!(git(&root, &["branch", "--list", "b"]), "");
    }

    #[test]
    fn folder_that_stays_in_use_is_reported_with_its_path() {
        let (_tmp, root) = repo();
        let rex = FakeRex::default();
        let (_ctx, wt) = with_worktree(&root, &rex);
        let release = hold(&wt);
        let err = delete_leftover(&wt, Duration::from_millis(200)).unwrap_err();
        assert!(err.to_string().contains(&wt.display().to_string()), "{err}");
        assert!(wt.exists());

        release();
        delete_leftover(&wt, LEFTOVER_TIMEOUT).unwrap();
        assert!(!wt.exists());
        // Already gone is fine.
        delete_leftover(&wt, Duration::ZERO).unwrap();
    }

    #[test]
    fn refused_removal_keeps_the_folder_and_session() {
        let (_tmp, root) = repo();
        let rex = FakeRex::default();
        let (ctx, wt) = with_worktree(&root, &rex);

        let file = wt.join("untracked");
        std::fs::write(&file, "keep").unwrap();
        remove_worktree(&ctx, &wt, "b", false).unwrap_err();
        assert!(file.is_file());
        assert_eq!(rex.find("b").unwrap().len(), 1);

        git(&root, &["worktree", "lock", wt.to_str().unwrap()]);
        remove_worktree(&ctx, &wt, "b", true).unwrap_err();
        assert!(file.is_file());
        assert_eq!(rex.find("b").unwrap().len(), 1);
    }

    #[test]
    fn worktree_moved_after_listing_keeps_its_session() {
        let (_tmp, root) = repo();
        let rex = FakeRex::default();
        let (ctx, wt) = with_worktree(&root, &rex);
        let moved = wt.with_file_name("moved");
        let args = ["worktree", "move", wt.to_str().unwrap()];
        git(&root, &[&args[..], &[moved.to_str().unwrap()]].concat());

        remove_worktree(&ctx, &wt, "b", false).unwrap_err();
        assert!(moved.is_dir());
        assert_eq!(rex.find("b").unwrap().len(), 1);
    }

    #[test]
    fn rm_and_prune_refuse_to_close_the_session_they_run_in() {
        let (_tmp, root) = repo();
        let rex = FakeRex::default();
        let (mut ctx, wt) = with_worktree(&root, &rex);
        // Merged into main, so that prune would remove it.
        git(&wt, &["commit", "-q", "--allow-empty", "-m", "work"]);
        git(&root, &["merge", "-q", "b"]);
        let args = rm::RmArgs {
            branch: "b".into(),
            force: true,
            delete_branch: true,
        };

        ctx.own_block = Some("block:fake-1".into());
        let err = rm::run(&ctx, &args).unwrap_err();
        assert!(err.to_string().contains("another terminal"), "{err}");
        prune::run(&ctx, true).unwrap();
        assert!(wt.is_dir());
        assert_eq!(rex.find("b").unwrap().len(), 1);

        // Another session's terminal is fine.
        ctx.own_block = Some("block:fake-2".into());
        prune::run(&ctx, true).unwrap();
        assert!(!wt.exists());
        assert!(rex.sessions().unwrap().is_empty());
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
            own_block: None,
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

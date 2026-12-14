//! Thin wrapper around the `git` command line.

use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use anyhow::{Context, Result, bail};

/// Runs `git -C <dir> ...`.
#[derive(Debug, Clone)]
pub struct Git {
    dir: PathBuf,
}

impl Git {
    pub fn new(dir: impl Into<PathBuf>) -> Self {
        Git { dir: dir.into() }
    }

    fn output<I, S>(&self, args: I) -> Result<Output>
    where
        I: IntoIterator<Item = S>,
        S: AsRef<OsStr>,
    {
        let args: Vec<_> = args.into_iter().map(|a| a.as_ref().to_owned()).collect();
        Command::new("git")
            .arg("-C")
            .arg(&self.dir)
            .args(&args)
            // These override `-C` (e.g. when rw runs from a git hook), which
            // would point git at another repository than the one at `dir`.
            .env_remove("GIT_DIR")
            .env_remove("GIT_WORK_TREE")
            .env_remove("GIT_INDEX_FILE")
            .output()
            .with_context(|| {
                format!(
                    "failed to run `git {}` (is git installed and on PATH?)",
                    display_args(&args)
                )
            })
    }

    /// Run git and return trimmed stdout, failing with git's stderr on a non-zero exit.
    pub fn run<I, S>(&self, args: I) -> Result<String>
    where
        I: IntoIterator<Item = S> + Clone,
        S: AsRef<OsStr>,
    {
        let stdout = self.run_bytes(args)?;
        Ok(String::from_utf8_lossy(&stdout).trim_end().to_string())
    }

    /// Keep NUL-delimited paths intact, without lossy decoding or trimming.
    pub(crate) fn run_bytes<I, S>(&self, args: I) -> Result<Vec<u8>>
    where
        I: IntoIterator<Item = S> + Clone,
        S: AsRef<OsStr>,
    {
        let out = self.output(args.clone())?;
        if !out.status.success() {
            let args: Vec<_> = args.into_iter().map(|a| a.as_ref().to_owned()).collect();
            let stderr = String::from_utf8_lossy(&out.stderr);
            bail!(
                "`git {}` failed: {}",
                display_args(&args),
                stderr.trim().trim_start_matches("fatal: ")
            );
        }
        Ok(out.stdout)
    }

    /// Run git and report only whether it succeeded.
    pub fn succeeds<I, S>(&self, args: I) -> Result<bool>
    where
        I: IntoIterator<Item = S>,
        S: AsRef<OsStr>,
    {
        Ok(self.output(args)?.status.success())
    }
}

fn display_args(args: &[OsString]) -> String {
    args.iter()
        .map(|a| a.to_string_lossy().into_owned())
        .collect::<Vec<_>>()
        .join(" ")
}

/// One entry of `git worktree list --porcelain`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Worktree {
    pub path: PathBuf,
    pub head: Option<String>,
    /// Short branch name (without `refs/heads/`), if a branch is checked out.
    pub branch: Option<String>,
    pub bare: bool,
    pub detached: bool,
    pub locked: bool,
    pub prunable: bool,
}

/// Parse the output of `git worktree list --porcelain`.
pub fn parse_worktree_list(out: &str) -> Vec<Worktree> {
    let mut list = Vec::new();
    let mut current: Option<Worktree> = None;
    for line in out.lines() {
        if line.is_empty() {
            list.extend(current.take());
            continue;
        }
        let (key, value) = line.split_once(' ').unwrap_or((line, ""));
        if key == "worktree" {
            list.extend(current.take());
            current = Some(Worktree {
                path: PathBuf::from(value),
                ..Worktree::default()
            });
            continue;
        }
        let Some(wt) = current.as_mut() else { continue };
        match key {
            "HEAD" => wt.head = Some(value.to_string()),
            "branch" => {
                wt.branch = Some(
                    value
                        .strip_prefix("refs/heads/")
                        .unwrap_or(value)
                        .to_string(),
                )
            }
            "bare" => wt.bare = true,
            "detached" => wt.detached = true,
            "locked" => wt.locked = true,
            "prunable" => wt.prunable = true,
            _ => {}
        }
    }
    list.extend(current);
    list
}

/// The default branch: a display name such as `main` or `origin/main`, and the
/// full ref to resolve, so a tag with the same name cannot shadow it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DefaultBranch {
    pub name: String,
    pub refname: String,
}

/// How `git worktree add` should get its branch.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AddMode {
    /// Check out an existing local branch.
    Existing,
    /// Create a local branch tracking `origin/<branch>`.
    TrackRemote,
    /// Create a new branch from the given start point.
    NewFrom(String),
}

/// A repository, seen from the directory `rw` was run in.
#[derive(Debug, Clone)]
pub struct Repo {
    /// Root of the main working tree (the first entry of `git worktree list`).
    pub main_root: PathBuf,
    /// Git rooted at the directory `rw` was run in (so `HEAD` means that worktree's HEAD).
    here: Git,
    /// Git rooted at the main working tree.
    main: Git,
}

impl Repo {
    /// Find the repository containing `cwd`, which may be a linked worktree.
    pub fn discover(cwd: &Path) -> Result<Repo> {
        let here = Git::new(cwd);
        let inside = here.output(["rev-parse", "--is-inside-work-tree"])?;
        if !inside.status.success() || String::from_utf8_lossy(&inside.stdout).trim() != "true" {
            bail!(
                "{} is not inside a git working tree; run rw from a repository or one of its worktrees",
                cwd.display()
            );
        }
        let list = parse_worktree_list(&here.run(["worktree", "list", "--porcelain"])?);
        let Some(first) = list.into_iter().next() else {
            bail!("`git worktree list` returned no worktrees");
        };
        if first.bare {
            bail!("bare repositories are not supported; run rw from a non-bare checkout");
        }
        Ok(Repo {
            main: Git::new(&first.path),
            main_root: first.path,
            here,
        })
    }

    /// The repository directory's name, e.g. `myproj` for `/src/myproj`.
    pub fn name(&self) -> String {
        self.main_root
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| "repo".to_string())
    }

    /// Root of the worktree `rw` was run in.
    pub fn current_root(&self) -> Result<PathBuf> {
        Ok(PathBuf::from(
            self.here.run(["rev-parse", "--show-toplevel"])?,
        ))
    }

    pub fn worktrees(&self) -> Result<Vec<Worktree>> {
        Ok(parse_worktree_list(&self.main.run([
            "worktree",
            "list",
            "--porcelain",
        ])?))
    }

    /// The worktree that has `branch` checked out, if any.
    pub fn find_worktree(&self, branch: &str) -> Result<Option<Worktree>> {
        Ok(self
            .worktrees()?
            .into_iter()
            .find(|w| w.branch.as_deref() == Some(branch)))
    }

    /// Fail unless `branch` is a valid branch name.
    pub fn check_branch_name(&self, branch: &str) -> Result<()> {
        if branch.starts_with('-')
            || !self
                .main
                .succeeds(["check-ref-format", "--branch", branch])?
        {
            bail!("'{branch}' is not a valid branch name");
        }
        Ok(())
    }

    pub fn local_branch_exists(&self, branch: &str) -> Result<bool> {
        self.main.succeeds([
            "show-ref",
            "--verify",
            "--quiet",
            &format!("refs/heads/{branch}"),
        ])
    }

    pub fn remote_branch_exists(&self, branch: &str) -> Result<bool> {
        self.main.succeeds([
            "show-ref",
            "--verify",
            "--quiet",
            &format!("refs/remotes/origin/{branch}"),
        ])
    }

    /// Fail unless `rev` names a commit.
    pub fn check_commit(&self, rev: &str) -> Result<()> {
        let spec = format!("{rev}^{{commit}}");
        if !self
            .here
            .succeeds(["rev-parse", "--verify", "--quiet", &spec])?
        {
            bail!("'{rev}' does not name a commit");
        }
        Ok(())
    }

    /// The branch that "merged" and "ahead/behind" are measured against.
    ///
    /// Uses `origin/HEAD` if set (preferring the local branch of the same name),
    /// then a local `main` or `master`, then the main worktree's branch.
    pub fn default_branch(&self) -> Result<DefaultBranch> {
        let local = |name: &str| DefaultBranch {
            name: name.to_string(),
            refname: format!("refs/heads/{name}"),
        };
        if let Ok(remote_head) =
            self.main
                .run(["symbolic-ref", "--quiet", "refs/remotes/origin/HEAD"])
            && let Some(name) = remote_head.strip_prefix("refs/remotes/origin/")
        {
            if self.local_branch_exists(name)? {
                return Ok(local(name));
            }
            return Ok(DefaultBranch {
                name: format!("origin/{name}"),
                refname: remote_head.clone(),
            });
        }
        for name in ["main", "master"] {
            if self.local_branch_exists(name)? {
                return Ok(local(name));
            }
        }
        if let Some(branch) = self.worktrees()?.into_iter().next().and_then(|w| w.branch) {
            return Ok(local(&branch));
        }
        bail!("could not determine the default branch (no origin/HEAD, main or master)")
    }

    pub fn add_worktree(&self, path: &Path, branch: &str, mode: &AddMode) -> Result<()> {
        let mut args: Vec<OsString> = vec!["worktree".into(), "add".into()];
        match mode {
            AddMode::Existing => args.extend([path.into(), branch.into()]),
            AddMode::TrackRemote => args.extend([
                "--track".into(),
                "-b".into(),
                branch.into(),
                path.into(),
                format!("origin/{branch}").into(),
            ]),
            AddMode::NewFrom(base) => {
                args.extend(["-b".into(), branch.into(), path.into(), base.into()])
            }
        }
        self.here.run(args).map(drop)
    }

    pub fn remove_worktree(&self, path: &Path, force: bool) -> Result<()> {
        let mut args: Vec<&OsStr> = vec!["worktree".as_ref(), "remove".as_ref()];
        if force {
            args.push("--force".as_ref());
        }
        args.push(path.as_os_str());
        self.main.run(args).map(drop)
    }

    /// The full commit ID `rev` points to.
    pub fn rev_parse(&self, rev: &str) -> Result<String> {
        self.main
            .run(["rev-parse", "--verify", &format!("{rev}^{{commit}}")])
    }

    /// Whether `branch` has pointed at a single commit since it was created,
    /// i.e. it never got commits of its own. `None` when the reflog cannot
    /// tell: there is none (e.g. `core.logAllRefUpdates=false`), or its oldest
    /// entries have expired, so it no longer reaches back to the creation.
    pub fn branch_never_moved(&self, branch: &str) -> Result<Option<bool>> {
        let out = self.main.run([
            "reflog",
            "show",
            "--format=%H %gs",
            &format!("refs/heads/{branch}"),
            "--",
        ])?;
        Ok(never_moved_from_reflog(&out))
    }

    pub fn delete_branch(&self, branch: &str, force: bool) -> Result<()> {
        let flag = if force { "-D" } else { "-d" };
        self.main.run(["branch", flag, branch]).map(drop)
    }

    /// Whether local branch `branch` is fully merged into the commit `into`.
    pub fn is_merged(&self, branch: &str, into: &str) -> Result<bool> {
        self.main.succeeds([
            "merge-base",
            "--is-ancestor",
            &format!("refs/heads/{branch}"),
            into,
        ])
    }

    /// Commits `(ahead, behind)` of `branch` relative to `base`.
    pub fn ahead_behind(&self, base: &str, branch: &str) -> Result<(u64, u64)> {
        let out = self.main.run([
            "rev-list",
            "--left-right",
            "--count",
            &format!("{base}...{branch}"),
        ])?;
        let mut parts = out.split_whitespace().map(str::parse::<u64>);
        match (parts.next(), parts.next()) {
            (Some(Ok(behind)), Some(Ok(ahead))) => Ok((ahead, behind)),
            _ => bail!("unexpected `git rev-list --count` output: {out:?}"),
        }
    }

    /// Committer time of `rev` as seconds since the Unix epoch.
    pub fn commit_time(&self, rev: &str) -> Result<i64> {
        let out = self.main.run(["log", "-1", "--format=%ct", rev, "--"])?;
        out.trim()
            .parse()
            .with_context(|| format!("unexpected `git log` output: {out:?}"))
    }
}

/// Whether the worktree at `path` has uncommitted changes (including untracked files).
pub fn is_dirty(path: &Path) -> Result<bool> {
    // A user's status.showUntrackedFiles=no must not hide work from rw.
    Ok(!Git::new(path)
        .run(["status", "--porcelain", "--untracked-files=normal"])?
        .is_empty())
}

/// The verdict of [`Repo::branch_never_moved`] from `git reflog show
/// --format="%H %gs"` output (newest entry first).
fn never_moved_from_reflog(out: &str) -> Option<bool> {
    // The subject may be empty, and the output's trailing space trimmed.
    let entries: Vec<(&str, &str)> = out
        .lines()
        .map(|line| line.split_once(' ').unwrap_or((line, "")))
        .collect();
    let (&(newest, _), &(_, oldest_subject)) = (entries.first()?, entries.last()?);
    if entries.iter().any(|&(sha, _)| sha != newest) {
        return Some(false);
    }
    // One commit throughout. Only if the record starts with the branch's
    // creation does that mean it never moved; otherwise older entries expired.
    oldest_subject
        .starts_with("branch: Created from ")
        .then_some(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_porcelain_worktree_list() {
        let out = "worktree /src/proj\nHEAD 1111\nbranch refs/heads/main\n\n\
                   worktree /src/proj-worktrees/feat/x\nHEAD 2222\nbranch refs/heads/feat/x\n\n\
                   worktree /src/proj-worktrees/det\nHEAD 3333\ndetached\nprunable gitdir file points to non-existent location\n";
        let list = parse_worktree_list(out);
        assert_eq!(list.len(), 3);
        assert_eq!(list[0].path, PathBuf::from("/src/proj"));
        assert_eq!(list[0].branch.as_deref(), Some("main"));
        assert_eq!(list[1].branch.as_deref(), Some("feat/x"));
        assert_eq!(list[1].head.as_deref(), Some("2222"));
        assert!(list[2].detached);
        assert!(list[2].prunable);
        assert_eq!(list[2].branch, None);
    }

    #[test]
    fn parses_bare_entry() {
        let list = parse_worktree_list("worktree /src/proj.git\nbare\n");
        assert_eq!(list.len(), 1);
        assert!(list[0].bare);
    }

    #[test]
    fn parses_empty_output() {
        assert!(parse_worktree_list("").is_empty());
    }

    #[test]
    fn reflog_of_an_untouched_branch_shows_it_never_moved() {
        assert_eq!(
            never_moved_from_reflog("aaa branch: Created from HEAD"),
            Some(true)
        );
        // A rename adds an entry but does not move the branch.
        let renamed = "aaa Branch: renamed refs/heads/x to refs/heads/y\n\
                       aaa branch: Created from origin/x";
        assert_eq!(never_moved_from_reflog(renamed), Some(true));
    }

    #[test]
    fn reflog_with_several_commits_shows_the_branch_moved() {
        let out = "bbb commit: work\naaa branch: Created from HEAD";
        assert_eq!(never_moved_from_reflog(out), Some(false));
        // Even when the creation entry has expired.
        assert_eq!(
            never_moved_from_reflog("ccc commit: more\nbbb commit: work"),
            Some(false)
        );
    }

    #[test]
    fn reflog_that_cannot_tell() {
        assert_eq!(never_moved_from_reflog(""), None);
        // Only the newest entry is left after expiry.
        assert_eq!(never_moved_from_reflog("bbb commit: work"), None);
        // `update-ref` without a message: empty subject, trailing space trimmed.
        assert_eq!(never_moved_from_reflog("aaa"), None);
    }
}

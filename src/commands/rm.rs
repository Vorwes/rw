//! `rw rm`: remove a worktree and close its Rex session.

use std::io::{self, BufRead, IsTerminal, Write};
use std::path::Path;

use anyhow::{Context as _, Result, bail};

use super::{Context, remove_worktree, runs_in_session};
use crate::git::{Git, is_dirty};

pub struct RmArgs {
    pub branch: String,
    pub force: bool,
    pub delete_branch: bool,
}

pub fn run(ctx: &Context, args: &RmArgs) -> Result<()> {
    let repo = &ctx.repo;
    let branch = args.branch.as_str();
    let Some(wt) = repo.find_worktree(branch)? else {
        bail!("no worktree has branch '{branch}' checked out (see `rw ls`)");
    };
    if wt.path == repo.main_root {
        bail!(
            "'{branch}' is checked out in the main worktree {}; rw only removes linked worktrees",
            wt.path.display()
        );
    }

    if wt.locked {
        bail!(
            "worktree {} is locked; unlock it with `git worktree unlock` before removing it",
            wt.path.display()
        );
    }
    if runs_in_session(ctx, branch)? {
        bail!(
            "rw is running in Rex session '{branch}', which it must close to remove worktree {}; \
             run this from another terminal",
            wt.path.display()
        );
    }
    if !args.force && wt.path.is_dir() {
        if io::stdin().is_terminal() && io::stderr().is_terminal() {
            confirm_removal(&wt.path, io::stdin().lock(), io::stderr().lock())?;
        } else if is_dirty(&wt.path)? {
            refuse_dirty(&wt.path)?;
        }
    }

    remove_worktree(ctx, &wt.path, branch, args.force)?;
    println!("Removed worktree {}", wt.path.display());

    if args.delete_branch {
        repo.delete_branch(branch, args.force).with_context(|| {
            if args.force {
                format!("could not delete branch '{branch}'")
            } else {
                format!("could not delete branch '{branch}' (pass --force to delete it even if unmerged)")
            }
        })?;
        println!("Deleted branch {branch}");
    }
    Ok(())
}

fn refuse_dirty(path: &Path) -> Result<()> {
    bail!(
        "worktree {} has uncommitted changes; commit or stash them, or pass --force",
        path.display()
    )
}

fn confirm_removal(path: &Path, mut input: impl BufRead, mut output: impl Write) -> Result<()> {
    let git = Git::new(path);
    let status = || {
        git.run_bytes([
            "status",
            "--porcelain",
            "-z",
            "--untracked-files=all",
            "--ignore-submodules=none",
        ])
    };
    let snapshot = status()?;
    if snapshot.is_empty() {
        return Ok(());
    }

    // Only ?? records are eligible. Never pass a directory (e.g. a nested
    // repository) or a lossily decoded filename to git clean.
    let records =
        std::str::from_utf8(&snapshot).context("cannot display non-UTF-8 paths safely")?;
    let mut files = Vec::new();
    for record in records.split_terminator('\0') {
        let Some(file) = record.strip_prefix("?? ") else {
            return refuse_dirty(path);
        };
        if file.ends_with('/') {
            return refuse_dirty(path);
        }
        files.push(file);
    }

    writeln!(
        output,
        "Worktree {} contains untracked files:",
        path.display()
    )?;
    for file in &files {
        writeln!(output, "  {}", file.escape_debug())?;
    }
    write!(
        output,
        "Discard these files and remove the worktree? [y/N] "
    )?;
    output.flush()?;
    let mut answer = String::new();
    input.read_line(&mut answer)?;
    let answer = answer.trim();
    if !answer.eq_ignore_ascii_case("y") && !answer.eq_ignore_ascii_case("yes") {
        bail!("removal cancelled");
    }

    if status()? != snapshot {
        bail!("worktree status changed during confirmation; review it and try again");
    }
    // Limit cleanup to the reviewed paths. Leave Git's normal worktree
    // removal and branch deletion checks in force, even after a yes.
    git.run(
        ["--literal-pathspecs", "clean", "-q", "-f", "--"]
            .into_iter()
            .chain(files.iter().copied()),
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands::tests::repo;
    use std::fs;

    #[test]
    #[cfg(unix)] // Windows file names cannot contain a newline.
    fn only_explicit_confirmation_discards_the_listed_files() {
        let (_tmp, root) = repo();
        let config = root.join("vite.config.ts");
        let nested = root.join("results/[1]\noutput");
        fs::create_dir(root.join("results")).unwrap();
        fs::write(&config, "local").unwrap();
        fs::write(&nested, "test").unwrap();

        for answer in ["", "\n", "n\n", "yesterday\n"] {
            let mut output = Vec::new();
            let err = confirm_removal(&root, answer.as_bytes(), &mut output).unwrap_err();
            assert!(err.to_string().contains("cancelled"));
            let prompt = String::from_utf8(output).unwrap();
            assert!(prompt.contains("vite.config.ts"));
            assert!(prompt.contains(r"results/[1]\noutput"));
            assert!(prompt.ends_with("[y/N] "));
            assert!(config.is_file() && nested.is_file());
        }

        confirm_removal(&root, &b"YES\n"[..], io::sink()).unwrap();
        assert!(!config.exists() && !nested.exists());
    }

    #[test]
    fn staged_changes_block_confirmation_even_with_untracked_files() {
        let (_tmp, root) = repo();
        fs::write(root.join("staged"), "keep").unwrap();
        Git::new(&root).run(["add", "staged"]).unwrap();
        let config = root.join("vite.config.ts");
        fs::write(&config, "local").unwrap();

        let mut output = Vec::new();
        let err = confirm_removal(&root, &b"y\n"[..], &mut output).unwrap_err();
        assert!(err.to_string().contains("uncommitted changes"));
        assert!(output.is_empty());
        assert!(config.is_file());
    }
}

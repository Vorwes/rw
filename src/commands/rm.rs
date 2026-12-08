//! `rw rm`: remove a worktree and close its Rex session.

use anyhow::{Context as _, Result, bail};

use super::{Context, close_sessions, remove_empty_parents};
use crate::git::is_dirty;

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

    let exists = wt.path.is_dir();
    if exists && !args.force && is_dirty(&wt.path)? {
        bail!(
            "worktree {} has uncommitted changes; commit or stash them, or pass --force",
            wt.path.display()
        );
    }

    close_sessions(ctx, branch);

    if exists {
        repo.remove_worktree(&wt.path, args.force)?;
        remove_empty_parents(&wt.path, branch);
    } else {
        repo.prune_worktrees()?;
    }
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

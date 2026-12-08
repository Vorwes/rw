//! `rw open`: open a Rex session for an existing worktree.

use anyhow::{Result, bail};

use super::{Agent, Context, open_session};

pub fn run(ctx: &Context, branch: &str) -> Result<()> {
    let Some(wt) = ctx.repo.find_worktree(branch)? else {
        bail!("no worktree has branch '{branch}' checked out; create one with `rw new {branch}`");
    };
    if !wt.path.is_dir() {
        bail!(
            "the worktree for '{branch}' is missing at {}; run `git worktree prune` or `rw rm {branch}`",
            wt.path.display()
        );
    }
    open_session(ctx, branch, &wt.path, &Agent::Configured)
}

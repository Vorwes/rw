//! `rw prune`: remove worktrees whose branch is merged into the default branch.

use anyhow::{Result, bail};

use super::{Context, close_sessions, remove_empty_parents, render_table, warn};
use crate::git::{Worktree, is_dirty};

/// A merged worktree and whether it can be removed safely.
struct Candidate {
    branch: String,
    worktree: Worktree,
    dirty: bool,
}

pub fn run(ctx: &Context, yes: bool) -> Result<()> {
    let repo = &ctx.repo;
    let default = repo.default_branch()?;
    let default_tip = repo.rev_parse(&default.refname)?;

    let mut candidates = Vec::new();
    // The first worktree is the main checkout; it is never pruned.
    for wt in repo.worktrees()?.into_iter().skip(1) {
        let Some(branch) = wt.branch.clone() else {
            continue;
        };
        if branch == default.name || default.name == format!("origin/{branch}") {
            continue;
        }
        if !repo.is_merged(&branch, &default.refname)? {
            continue;
        }
        // A branch that never got commits of its own (typically an agent's
        // worktree that has not committed yet) is an ancestor of the default
        // branch, but it holds no merged work: keep it. The reflog tells; a
        // branch at the default tip may just have been fast-forward merged.
        // When the reflog cannot tell (missing, or its creation entry expired),
        // fall back to keeping a branch at the default tip.
        let never_moved = match repo.branch_never_moved(&branch)? {
            Some(never_moved) => never_moved,
            None => repo.rev_parse(&format!("refs/heads/{branch}"))? == default_tip,
        };
        if never_moved {
            continue;
        }
        let dirty = wt.path.is_dir() && is_dirty(&wt.path)?;
        candidates.push(Candidate {
            branch,
            worktree: wt,
            dirty,
        });
    }

    if candidates.is_empty() {
        println!("No worktrees are merged into {}.", default.name);
        return Ok(());
    }

    if !yes {
        println!("Worktrees merged into {}:", default.name);
        let rows: Vec<[String; 3]> = candidates
            .iter()
            .map(|c| {
                let note = if c.dirty {
                    "(uncommitted changes, will be kept)"
                } else {
                    ""
                };
                [
                    format!("  {}", c.branch),
                    c.worktree.path.display().to_string(),
                    note.to_string(),
                ]
            })
            .collect();
        print!("{}", render_table(&rows));
        println!("Run `rw prune --yes` to remove them.");
        return Ok(());
    }

    let mut failures = 0;
    for c in &candidates {
        let path = &c.worktree.path;
        if c.dirty {
            warn(&format!(
                "keeping {} ({}): it has uncommitted changes",
                c.branch,
                path.display()
            ));
            continue;
        }
        close_sessions(ctx, &c.branch);
        let removed = if path.is_dir() {
            repo.remove_worktree(path, false)
                .map(|()| remove_empty_parents(path, &c.branch))
        } else {
            repo.prune_worktrees()
        };
        match removed {
            Ok(()) => println!("Removed worktree {} ({})", path.display(), c.branch),
            Err(err) => {
                failures += 1;
                eprintln!("rw: could not remove {}: {err:#}", path.display());
            }
        }
    }
    if failures > 0 {
        bail!("{failures} worktree(s) could not be removed");
    }
    Ok(())
}

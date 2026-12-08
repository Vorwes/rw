//! `rw new`: create a worktree and open a Rex session in it.

use std::path::Path;
use std::process::Command;

use anyhow::{Context as _, Result, bail};

use super::{Agent, Context, open_session, warn};
use crate::git::AddMode;

pub struct NewArgs {
    pub branch: String,
    pub base: Option<String>,
    pub agent: Agent,
}

pub fn run(ctx: &Context, args: &NewArgs) -> Result<()> {
    let repo = &ctx.repo;
    let branch = args.branch.as_str();
    repo.check_branch_name(branch)?;

    if let Some(wt) = repo.find_worktree(branch)? {
        bail!(
            "branch '{branch}' is already checked out at {}; use `rw open {branch}`",
            wt.path.display()
        );
    }
    let path = ctx.config.worktree_path(&repo.main_root, branch);
    if path.exists() {
        bail!(
            "{} already exists; remove it or change worktree_dir",
            path.display()
        );
    }

    let mode = if repo.local_branch_exists(branch)? {
        if args.base.is_some() {
            bail!("branch '{branch}' already exists; --base only applies to new branches");
        }
        AddMode::Existing
    } else if let Some(base) = &args.base {
        repo.check_commit(base)?;
        AddMode::NewFrom(base.clone())
    } else if repo.remote_branch_exists(branch)? {
        AddMode::TrackRemote
    } else {
        AddMode::NewFrom("HEAD".to_string())
    };

    repo.add_worktree(&path, branch, &mode)
        .with_context(|| format!("could not create a worktree for '{branch}'"))?;
    let how = match &mode {
        AddMode::Existing => "existing branch".to_string(),
        AddMode::TrackRemote => format!("tracking origin/{branch}"),
        AddMode::NewFrom(base) => format!("new branch from {base}"),
    };
    println!("Created worktree {} ({how})", path.display());

    let created_note = || {
        format!(
            "the worktree was created at {}; fix the problem, then run `rw open {branch}`",
            path.display()
        )
    };
    copy_files(ctx, &path).with_context(created_note)?;
    run_setup(ctx, branch, &path).with_context(created_note)?;
    open_session(ctx, branch, &path, &args.agent).with_context(created_note)
}

/// Copy the configured files from the main checkout into the new worktree.
fn copy_files(ctx: &Context, worktree: &Path) -> Result<()> {
    for (src, dst) in &ctx.config.copy {
        let from = ctx.repo.main_root.join(src);
        let to = worktree.join(dst);
        if !from.is_file() {
            warn(&format!("not copying {}: file not found", from.display()));
            continue;
        }
        if to.exists() {
            warn(&format!(
                "not copying {src}: {} already exists",
                to.display()
            ));
            continue;
        }
        if let Some(parent) = to.parent() {
            std::fs::create_dir_all(parent)
                .with_context(|| format!("could not create {}", parent.display()))?;
        }
        std::fs::copy(&from, &to)
            .with_context(|| format!("could not copy {} to {}", from.display(), to.display()))?;
        println!("Copied {src} -> {dst}");
    }
    Ok(())
}

/// Run each setup step through the platform shell inside the new worktree.
fn run_setup(ctx: &Context, branch: &str, worktree: &Path) -> Result<()> {
    let env = ctx
        .config
        .session_env(&ctx.repo.main_root, branch, worktree);
    for step in &ctx.config.setup {
        println!("Running setup: {step}");
        let mut cmd = shell_command(step);
        cmd.current_dir(worktree)
            .envs(env.iter().map(|(k, v)| (k, v)))
            .env("RW_BRANCH", branch)
            .env("RW_WORKTREE", worktree)
            .env("RW_REPO", &ctx.repo.main_root);
        let status = cmd
            .status()
            .with_context(|| format!("could not run setup step `{step}`"))?;
        if !status.success() {
            let code = status
                .code()
                .map_or_else(|| "a signal".to_string(), |c| format!("exit code {c}"));
            bail!("setup step `{step}` failed with {code}");
        }
    }
    Ok(())
}

fn shell_command(script: &str) -> Command {
    if cfg!(windows) {
        let mut cmd = Command::new("cmd");
        cmd.arg("/C").arg(script);
        cmd
    } else {
        let mut cmd = Command::new("sh");
        cmd.arg("-c").arg(script);
        cmd
    }
}

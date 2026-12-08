//! Command-line interface definition.

use clap::{Parser, Subcommand};
use clap_complete::Shell;

/// Manage git worktrees and open Rex sessions with a coding agent in them.
#[derive(Debug, Parser)]
#[command(name = "rw", version, about, propagate_version = true)]
pub struct Cli {
    #[command(subcommand)]
    pub command: Command,
}

#[derive(Debug, Subcommand)]
pub enum Command {
    /// Create a worktree for BRANCH and open a Rex session running the agent
    New {
        /// Branch to create or check out
        branch: String,
        /// Start point for a new branch (default: HEAD)
        #[arg(long, value_name = "REF")]
        base: Option<String>,
        /// Agent command to run instead of the configured one
        #[arg(long, value_name = "CMD", conflicts_with = "no_agent")]
        agent: Option<String>,
        /// Open the session with a plain shell instead of an agent
        #[arg(long)]
        no_agent: bool,
    },
    /// Open a Rex session for an existing worktree
    Open {
        /// Branch whose worktree to open
        branch: String,
    },
    /// List worktrees with their status
    #[command(alias = "list")]
    Ls,
    /// Remove the worktree for BRANCH and close its Rex session
    Rm {
        /// Branch whose worktree to remove
        branch: String,
        /// Remove even if the worktree has uncommitted changes
        #[arg(long)]
        force: bool,
        /// Also delete the branch
        #[arg(long)]
        delete_branch: bool,
    },
    /// Remove worktrees whose branch is merged into the default branch
    Prune {
        /// Actually remove them (otherwise only list them)
        #[arg(long, short = 'y')]
        yes: bool,
    },
    /// Print a shell completion script
    Completions {
        /// Shell to generate completions for
        shell: Shell,
    },
}

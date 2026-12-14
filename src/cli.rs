//! Command-line interface definition.

use std::io::Write;

use clap::{Command as ClapCommand, Parser, Subcommand, ValueEnum};
use clap_complete::{Generator, Shell as ClapShell};
use clap_complete_nushell::Nushell;

/// Shells supported by `rw completions`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
#[value(rename_all = "lower")]
pub enum Shell {
    Bash,
    Elvish,
    Fish,
    Nushell,
    PowerShell,
    Zsh,
}

impl Generator for Shell {
    fn file_name(&self, name: &str) -> String {
        match self {
            Shell::Bash => ClapShell::Bash.file_name(name),
            Shell::Elvish => ClapShell::Elvish.file_name(name),
            Shell::Fish => ClapShell::Fish.file_name(name),
            Shell::Nushell => Nushell.file_name(name),
            Shell::PowerShell => ClapShell::PowerShell.file_name(name),
            Shell::Zsh => ClapShell::Zsh.file_name(name),
        }
    }

    fn generate(&self, cmd: &ClapCommand, buf: &mut dyn Write) {
        match self {
            Shell::Bash => ClapShell::Bash.generate(cmd, buf),
            Shell::Elvish => ClapShell::Elvish.generate(cmd, buf),
            Shell::Fish => ClapShell::Fish.generate(cmd, buf),
            Shell::Nushell => Nushell.generate(cmd, buf),
            Shell::PowerShell => ClapShell::PowerShell.generate(cmd, buf),
            Shell::Zsh => ClapShell::Zsh.generate(cmd, buf),
        }
    }
}

/// Manage git worktrees and open Rex sessions in them.
#[derive(Debug, Parser)]
#[command(name = "rw", version, about, propagate_version = true)]
pub struct Cli {
    #[command(subcommand)]
    pub command: Command,
}

#[derive(Debug, Subcommand)]
pub enum Command {
    /// Create a worktree for BRANCH and open a Rex session in it
    New {
        /// Branch to create or check out
        branch: String,
        /// Start point for a new branch (default: HEAD)
        #[arg(long, value_name = "REF")]
        base: Option<String>,
        /// Agent command to run instead of the shell or configured agent
        #[arg(long, value_name = "CMD", conflicts_with = "no_agent")]
        agent: Option<String>,
        /// Open the session with a shell, ignoring any configured agent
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
    ///
    /// If only untracked files remain, prompt before discarding them in a
    /// terminal. Tracked changes and non-interactive cleanup require --force
    /// for a dirty worktree.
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shell_file_names() {
        assert_eq!(Shell::Bash.file_name("rw"), "rw.bash");
        assert_eq!(Shell::Elvish.file_name("rw"), "rw.elv");
        assert_eq!(Shell::Fish.file_name("rw"), "rw.fish");
        assert_eq!(Shell::Nushell.file_name("rw"), "rw.nu");
        assert_eq!(Shell::PowerShell.file_name("rw"), "_rw.ps1");
        assert_eq!(Shell::Zsh.file_name("rw"), "_rw");
    }
}

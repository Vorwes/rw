use std::process::ExitCode;

use anyhow::{Context as _, Result};
use clap::{CommandFactory, Parser};

use rw::cli::{Cli, Command};
use rw::commands::{self, Agent, Context};
use rw::rex::RexCli;

fn main() -> ExitCode {
    let cli = Cli::parse();
    match run(cli) {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("rw: error: {err:#}");
            ExitCode::FAILURE
        }
    }
}

fn run(cli: Cli) -> Result<()> {
    if let Command::Completions { shell } = cli.command {
        let mut cmd = Cli::command();
        clap_complete::generate(shell, &mut cmd, "rw", &mut std::io::stdout());
        return Ok(());
    }

    let cwd = std::env::current_dir().context("could not determine the current directory")?;
    let rex = RexCli::default();
    let ctx = Context::load(&cwd, &rex)?;
    if matches!(cli.command, Command::Rm { .. } | Command::Prune { .. }) {
        // Windows cannot delete a running program's current directory, and rw
        // may have been started in the worktree it is about to remove.
        std::env::set_current_dir(&ctx.repo.main_root)
            .with_context(|| format!("could not enter {}", ctx.repo.main_root.display()))?;
    }
    match cli.command {
        Command::New {
            branch,
            base,
            agent,
            no_agent,
        } => {
            let agent = match (agent, no_agent) {
                (_, true) => Agent::None,
                (Some(cmd), false) => Agent::Command(cmd),
                (None, false) => Agent::Configured,
            };
            commands::new::run(
                &ctx,
                &commands::new::NewArgs {
                    branch,
                    base,
                    agent,
                },
            )
        }
        Command::Open { branch } => commands::open::run(&ctx, &branch),
        Command::Ls => commands::ls::run(&ctx),
        Command::Rm {
            branch,
            force,
            delete_branch,
        } => commands::rm::run(
            &ctx,
            &commands::rm::RmArgs {
                branch,
                force,
                delete_branch,
            },
        ),
        Command::Prune { yes } => commands::prune::run(&ctx, yes),
        Command::Completions { .. } => unreachable!("handled above"),
    }
}

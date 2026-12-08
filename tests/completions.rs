#![cfg(unix)]

mod common;

use common::Env;

#[test]
fn prints_completions_outside_a_repository() {
    let env = Env::new();
    for shell in ["bash", "zsh", "fish", "elvish", "powershell"] {
        let out = env
            .rw(&env.home, &["completions", shell])
            .success()
            .stdout();
        assert!(
            out.contains("prune"),
            "{shell} completions mention subcommands"
        );
    }
}

#[test]
fn unknown_shell_is_a_usage_error() {
    let env = Env::new();
    let out = env.rw(&env.home, &["completions", "tcsh"]);
    assert_eq!(out.0.status.code(), Some(2));
}

#[test]
fn missing_subcommand_is_a_usage_error() {
    let env = Env::new();
    assert_eq!(env.rw(&env.repo, &[]).0.status.code(), Some(2));
}

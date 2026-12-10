#![cfg(unix)]

mod common;

use common::Env;

#[test]
fn opens_session_for_existing_worktree() {
    let env = Env::new();
    env.ok(&["new", "feat/x", "--no-agent"]);
    let id = env.rex_calls_of("new").len();
    assert_eq!(id, 1);
    // Close the session behind rw's back, then reopen it.
    std::fs::write(env.root.join("rex.state"), "").unwrap();

    let out = env.ok(&["open", "feat/x"]);
    assert!(
        out.stdout()
            .contains("Opened Rex session 'feat/x' running a shell"),
        "{}",
        out.stdout()
    );
    let calls = env.rex_calls_of("new");
    assert_eq!(calls.len(), 2);
    let call = &calls[1];
    assert_eq!(call[1], "feat/x");
    let cwd = call.iter().position(|a| a == "--cwd").unwrap() + 1;
    assert_eq!(call[cwd], env.worktree("feat/x").to_str().unwrap());
    assert!(!call.iter().any(|a| a == "--"), "{call:?}");
}

#[test]
fn open_runs_configured_agent() {
    let env = Env::new();
    env.write(
        &env.repo.join(".rw.toml"),
        "agent = \"codex --full-auto\"\n",
    );
    env.ok(&["new", "feat/x", "--no-agent"]);
    std::fs::write(env.root.join("rex.state"), "").unwrap();

    let out = env.ok(&["open", "feat/x"]);
    assert!(
        out.stdout().contains("running `codex --full-auto`"),
        "{}",
        out.stdout()
    );
    let calls = env.rex_calls_of("new");
    assert_eq!(calls.len(), 2);
    let call = &calls[1];
    let sep = call.iter().position(|a| a == "--").unwrap();
    assert_eq!(&call[sep + 1..], ["codex", "--full-auto"]);
}

#[test]
fn open_runs_configured_shell() {
    let env = Env::new();
    env.write(
        &env.home.join(".config/rw/config.toml"),
        "shell = \"nu.exe\"\n",
    );
    env.ok(&["new", "feat/x"]);
    std::fs::write(env.root.join("rex.state"), "").unwrap();

    let out = env.ok(&["open", "feat/x"]);
    assert!(
        out.stdout().contains("running `nu.exe`"),
        "{}",
        out.stdout()
    );
    let calls = env.rex_calls_of("new");
    assert_eq!(calls.len(), 2);
    let call = &calls[1];
    let sep = call.iter().position(|a| a == "--").unwrap();
    assert_eq!(&call[sep + 1..], ["nu.exe"]);
}

#[test]
fn open_reuses_existing_session() {
    let env = Env::new();
    env.ok(&["new", "b"]);
    let out = env.ok(&["open", "b"]);
    assert!(out.stdout().contains("already open"));
    assert_eq!(env.rex_calls_of("new").len(), 1);
    assert_eq!(env.rex_sessions(), ["b"]);
}

#[test]
fn open_works_from_inside_another_worktree() {
    let env = Env::new();
    env.ok(&["new", "one", "--no-agent"]);
    env.ok(&["new", "two", "--no-agent"]);
    std::fs::write(env.root.join("rex.state"), "").unwrap();
    env.rw(&env.worktree("one"), &["open", "two"]).success();
    assert_eq!(env.rex_sessions(), ["two"]);
}

#[test]
fn open_without_worktree_is_an_error() {
    let env = Env::new();
    env.git(&env.repo, &["branch", "lonely"]);
    env.rw(&env.repo, &["open", "lonely"])
        .failure("no worktree has branch 'lonely' checked out");
    assert!(env.rex_calls_of("new").is_empty());
}

#[test]
fn open_with_missing_directory_is_an_error() {
    let env = Env::new();
    env.ok(&["new", "gone", "--no-agent"]);
    std::fs::remove_dir_all(env.worktree("gone")).unwrap();
    env.rw(&env.repo, &["open", "gone"]).failure("is missing");
}

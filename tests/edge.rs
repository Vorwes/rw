#![cfg(unix)]
//! Edge cases that cut across commands.

mod common;

use common::Env;

fn command_of(call: &[String]) -> Vec<String> {
    match call.iter().position(|a| a == "--") {
        Some(i) => call[i + 1..].to_vec(),
        None => Vec::new(),
    }
}

#[test]
fn new_tracks_a_branch_that_only_exists_on_origin() {
    let env = Env::new();
    let origin = env.root.join("origin.git");
    env.git(
        &env.root,
        &["init", "-q", "--bare", origin.to_str().unwrap()],
    );
    env.git(
        &env.repo,
        &["remote", "add", "origin", origin.to_str().unwrap()],
    );
    env.git(&env.repo, &["switch", "-q", "-c", "remote-only"]);
    env.commit(&env.repo, "r.txt", "r", "remote work");
    env.git(&env.repo, &["push", "-q", "origin", "remote-only"]);
    env.git(&env.repo, &["switch", "-q", "main"]);
    env.git(&env.repo, &["branch", "-q", "-D", "remote-only"]);
    env.git(&env.repo, &["fetch", "-q", "origin"]);

    let out = env.ok(&["new", "remote-only", "--no-agent"]);
    assert!(
        out.stdout().contains("tracking origin/remote-only"),
        "{}",
        out.stdout()
    );
    let wt = env.worktree("remote-only");
    assert!(wt.join("r.txt").is_file());
    assert_eq!(
        env.git(&wt, &["rev-parse", "--abbrev-ref", "@{upstream}"]),
        "origin/remote-only"
    );
}

#[test]
fn new_refuses_an_existing_target_directory() {
    let env = Env::new();
    let target = env.worktree("taken");
    env.write(&target.join("keep.txt"), "mine");
    env.rw(&env.repo, &["new", "taken"])
        .failure("already exists");
    assert_eq!(
        std::fs::read_to_string(target.join("keep.txt")).unwrap(),
        "mine"
    );
    assert_eq!(env.git(&env.repo, &["branch", "--list", "taken"]), "");
}

#[test]
fn absolute_worktree_dir_template() {
    let env = Env::new();
    let base = env.root.join("elsewhere");
    env.write(
        &env.repo.join(".rw.toml"),
        &format!(
            "worktree_dir = \"{}/{{repo_name}}--{{branch}}\"\n",
            base.display()
        ),
    );
    env.ok(&["new", "feat/x", "--no-agent"]);
    assert!(base.join("proj--feat").join("x").is_dir());
    env.ok(&["rm", "feat/x"]);
    assert!(!base.join("proj--feat").join("x").exists());
    // Only directories made purely of branch components are cleaned up; a
    // template prefix such as `proj--` makes rw leave the parent alone.
    assert!(base.join("proj--feat").is_dir());
}

#[test]
fn empty_agent_opens_a_shell() {
    let env = Env::new();
    env.write(
        &env.home.join(".config/rw/config.toml"),
        "agent = \"claude\"\n",
    );
    env.write(&env.repo.join(".rw.toml"), "agent = \"\"\n");
    let out = env.ok(&["new", "b"]);
    assert!(out.stdout().contains("running a shell"), "{}", out.stdout());
    assert!(command_of(&env.rex_calls_of("new")[0]).is_empty());
}

#[test]
fn empty_repo_agent_falls_back_to_user_shell() {
    let env = Env::new();
    env.write(
        &env.home.join(".config/rw/config.toml"),
        "agent = \"claude\"\nshell = \"nu.exe\"\n",
    );
    env.write(&env.repo.join(".rw.toml"), "agent = \"\"\n");
    let out = env.ok(&["new", "b"]);
    assert!(
        out.stdout().contains("running `nu.exe`"),
        "{}",
        out.stdout()
    );
    assert_eq!(command_of(&env.rex_calls_of("new")[0]), ["nu.exe"]);
}

#[test]
fn copy_does_not_overwrite_tracked_files() {
    let env = Env::new();
    env.write(
        &env.repo.join(".rw.toml"),
        "[copy]\n\"local.md\" = \"README.md\"\n",
    );
    env.write(&env.repo.join("local.md"), "local\n");
    let out = env.ok(&["new", "b", "--no-agent"]);
    assert!(out.stderr().contains("already exists"), "{}", out.stderr());
    assert_eq!(
        std::fs::read_to_string(env.worktree("b").join("README.md")).unwrap(),
        "hello\n"
    );
}

#[test]
fn invalid_repo_config_names_the_file() {
    let env = Env::new();
    env.write(&env.repo.join(".rw.toml"), "agent = [unclosed\n");
    env.rw(&env.repo, &["ls"]).failure(".rw.toml");
    env.write(&env.repo.join(".rw.toml"), "agnet = \"typo\"\n");
    env.rw(&env.repo, &["ls"]).failure("unknown field");
}

#[test]
fn unbalanced_quote_in_agent_is_an_error() {
    let env = Env::new();
    env.rw(&env.repo, &["new", "b", "--agent", "claude 'oops"])
        .failure("invalid agent command");
    assert!(env.rex_calls_of("new").is_empty());
}

#[test]
fn unbalanced_quote_in_shell_is_an_error() {
    let env = Env::new();
    env.write(&env.repo.join(".rw.toml"), "shell = \"nu 'oops\"\n");
    env.rw(&env.repo, &["new", "b"])
        .failure("invalid shell command");
    assert!(env.rex_calls_of("new").is_empty());
}

#[test]
fn missing_rex_is_reported_clearly() {
    let mut env = Env::new();
    env.without_rex();
    let ls = env.ok(&["ls"]);
    assert!(ls.stderr().contains("is Rex installed"), "{}", ls.stderr());

    env.rw(&env.repo, &["new", "b"]).failure("is Rex installed");
    assert!(env.worktree("b").is_dir(), "worktree is kept");

    // rm still removes the worktree, with a warning about Rex.
    let rm = env.ok(&["rm", "b"]);
    assert!(rm.stderr().contains("warning"), "{}", rm.stderr());
    assert!(!env.worktree("b").exists());
}

#[test]
fn prune_without_a_default_branch_is_an_error() {
    let env = Env::new();
    env.git(&env.repo, &["branch", "-m", "main", "trunk"]);
    env.git(&env.repo, &["switch", "-q", "--detach"]);
    env.rw(&env.repo, &["prune"])
        .failure("could not determine the default branch");
    // ls still works and leaves AHEAD/BEHIND empty.
    let out = env.ok(&["ls"]);
    assert!(out.stderr().contains("default branch"), "{}", out.stderr());
}

#[test]
fn delete_branch_from_inside_the_worktree() {
    let env = Env::new();
    env.ok(&["new", "feat/self", "--no-agent"]);
    let wt = env.worktree("feat/self");
    env.rw(&wt, &["rm", "feat/self", "--delete-branch"])
        .success();
    assert!(!wt.exists());
    assert_eq!(env.git(&env.repo, &["branch", "--list", "feat/self"]), "");
}

#[test]
fn inherited_git_dir_does_not_redirect_rw() {
    // Git hooks export GIT_DIR and GIT_INDEX_FILE for the repository running
    // the hook; rw must still act on the repository it is run in.
    let env = Env::new();
    let other = env.root.join("other");
    std::fs::create_dir_all(&other).unwrap();
    env.git(&other, &["init", "-q", "-b", "main"]);
    let other_git = other.join(".git");
    let other_index = other_git.join("index");
    env.rw_with_env(
        &env.repo,
        &["new", "hooked", "--no-agent"],
        &[
            ("GIT_DIR", &other_git),
            ("GIT_WORK_TREE", &other),
            ("GIT_INDEX_FILE", &other_index),
        ],
    )
    .success();
    assert!(env.worktree("hooked").is_dir());
    assert_eq!(
        env.git(
            &env.repo,
            &["branch", "--list", "--format=%(refname:short)", "hooked"]
        ),
        "hooked"
    );
    assert_eq!(env.git(&other, &["worktree", "list"]).lines().count(), 1);
}

#![cfg(unix)]

mod common;

use common::Env;

#[test]
fn removes_clean_worktree_and_closes_session() {
    let env = Env::new();
    env.ok(&["new", "b"]);
    let wt = env.worktree("b");
    let out = env.ok(&["rm", "b"]);
    assert!(!wt.exists());
    assert!(out.stdout().contains("Closed Rex session 'b'"));
    assert!(env.rex_sessions().is_empty());
    let kill = &env.rex_calls_of("kill")[0];
    assert!(kill[1].starts_with("session:"), "kills by ID: {kill:?}");
    // The branch is kept by default.
    env.git(&env.repo, &["rev-parse", "--verify", "refs/heads/b"]);
}

#[test]
fn refuses_dirty_worktree_without_force() {
    let env = Env::new();
    env.ok(&["new", "b"]);
    let wt = env.worktree("b");
    std::fs::write(wt.join("README.md"), "edited\n").unwrap();
    env.rw(&env.repo, &["rm", "b"])
        .failure("uncommitted changes");
    assert!(wt.exists());
    assert_eq!(env.rex_sessions(), ["b"], "session must stay open");
    assert!(env.rex_calls_of("kill").is_empty());
}

#[test]
fn refuses_untracked_files_without_force() {
    let env = Env::new();
    env.git(&env.repo, &["config", "status.showUntrackedFiles", "no"]);
    env.ok(&["new", "b", "--no-agent"]);
    std::fs::write(env.worktree("b").join("new.txt"), "x").unwrap();
    env.rw(&env.repo, &["rm", "b"])
        .failure("uncommitted changes");
}

#[test]
fn noninteractive_rm_keeps_untracked_files_branch_and_session() {
    let env = Env::new();
    env.ok(&["new", "vite"]);
    let config = env.worktree("vite").join("vite.config.ts");
    env.write(&config, "export default {}");
    let out = env
        .rw(&env.repo, &["rm", "vite", "--delete-branch"])
        .failure("uncommitted changes");
    assert!(!out.stderr().contains("[y/N]"));
    assert!(config.is_file());
    assert_eq!(env.rex_sessions(), ["vite"]);
    env.git(&env.repo, &["rev-parse", "--verify", "refs/heads/vite"]);
}

#[test]
fn force_removes_dirty_worktree() {
    let env = Env::new();
    env.ok(&["new", "b"]);
    let wt = env.worktree("b");
    std::fs::write(wt.join("README.md"), "edited\n").unwrap();
    std::fs::write(wt.join("untracked.txt"), "x").unwrap();
    env.ok(&["rm", "b", "--force"]);
    assert!(!wt.exists());
}

#[test]
fn slashed_branch_removes_empty_parent_directories() {
    let env = Env::new();
    env.ok(&["new", "feat/a/b", "--no-agent"]);
    env.ok(&["new", "feat/keep", "--no-agent"]);
    env.ok(&["rm", "feat/a/b"]);
    assert!(!env.root.join("proj-worktrees/feat/a").exists());
    assert!(env.worktree("feat/keep").is_dir());
    env.ok(&["rm", "feat/keep"]);
    assert!(!env.root.join("proj-worktrees/feat").exists());
    assert!(env.root.join("proj-worktrees").is_dir());
}

#[test]
fn delete_branch_deletes_merged_branch() {
    let env = Env::new();
    env.ok(&["new", "b", "--no-agent"]);
    env.ok(&["rm", "b", "--delete-branch"]);
    assert_eq!(env.git(&env.repo, &["branch", "--list", "b"]), "");
}

#[test]
fn delete_branch_refuses_unmerged_branch_without_force() {
    let env = Env::new();
    env.ok(&["new", "b", "--no-agent"]);
    env.commit(&env.worktree("b"), "w.txt", "w", "work");
    env.rw(&env.repo, &["rm", "b", "--delete-branch"])
        .failure("pass --force");
    // The worktree is gone but the branch and its commit survive.
    assert!(!env.worktree("b").exists());
    assert_eq!(env.git(&env.repo, &["branch", "--list", "b"]), "b");

    env.ok(&["new", "b", "--no-agent"]);
    env.ok(&["rm", "b", "--delete-branch", "--force"]);
    assert_eq!(env.git(&env.repo, &["branch", "--list", "b"]), "");
}

#[test]
fn rm_from_inside_the_worktree_being_removed() {
    let env = Env::new();
    env.ok(&["new", "b", "--no-agent"]);
    let wt = env.worktree("b");
    env.rw(&wt, &["rm", "b"]).success();
    assert!(!wt.exists());
}

#[test]
fn rm_refuses_main_worktree() {
    let env = Env::new();
    env.rw(&env.repo, &["rm", "main"]).failure("main worktree");
}

#[test]
fn rm_unknown_branch_is_an_error() {
    let env = Env::new();
    env.rw(&env.repo, &["rm", "nope"])
        .failure("no worktree has branch 'nope'");
}

#[test]
fn rm_missing_directory_only_forgets_the_requested_worktree() {
    let env = Env::new();
    for branch in ["gone", "offline"] {
        env.ok(&["new", branch]);
        std::fs::remove_dir_all(env.worktree(branch)).unwrap();
    }
    env.ok(&["rm", "gone"]);
    let list = env.git(&env.repo, &["worktree", "list", "--porcelain"]);
    assert!(!list.contains("refs/heads/gone"), "{list}");
    assert!(list.contains("refs/heads/offline"), "{list}");
    assert_eq!(env.rex_sessions(), ["offline"]);
}

#[test]
fn force_does_not_override_a_lock_or_close_its_session() {
    let env = Env::new();
    env.ok(&["new", "b"]);
    let wt = env.worktree("b");
    env.git(&env.repo, &["worktree", "lock", wt.to_str().unwrap()]);
    env.rw(&env.repo, &["rm", "b", "--force", "--delete-branch"])
        .failure("locked");
    assert!(wt.is_dir());
    assert_eq!(env.rex_sessions(), ["b"]);
}

#[test]
fn git_removal_failure_keeps_the_session_open() {
    let env = Env::new();
    env.ok(&["new", "b"]);
    let wt = env.worktree("b");
    // A directory without its .git link cannot be validated by Git.
    std::fs::remove_file(wt.join(".git")).unwrap();
    env.rw(&env.repo, &["rm", "b", "--force"])
        .failure("git worktree remove");
    assert!(wt.is_dir());
    assert_eq!(env.rex_sessions(), ["b"]);
}

#[test]
fn rm_continues_when_rex_fails() {
    let mut env = Env::new();
    env.ok(&["new", "b"]);
    env.rex_fail = Some("ls".into());
    let out = env.ok(&["rm", "b"]);
    assert!(
        out.stderr()
            .contains("warning: could not list Rex sessions")
    );
    assert!(!env.worktree("b").exists());
}

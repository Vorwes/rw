#![cfg(unix)]

mod common;

use common::Env;

/// Create a worktree for `branch` with one commit, merged into main.
fn merged(env: &Env, branch: &str) {
    env.ok(&["new", branch]);
    let file = format!("{}.txt", branch.replace('/', "-"));
    env.commit(&env.worktree(branch), &file, "x", "work");
    env.git(&env.repo, &["merge", "-q", "--no-ff", "--no-edit", branch]);
}

/// Whether `rw prune` output has a row for `branch`.
fn lists(out: &str, branch: &str) -> bool {
    out.lines().any(|l| l.starts_with(&format!("  {branch} ")))
}

/// Create a worktree for `branch` with one commit that main does not have.
fn unmerged(env: &Env, branch: &str) {
    env.ok(&["new", branch]);
    env.commit(&env.worktree(branch), "u.txt", "u", "unmerged work");
}

#[test]
fn lists_merged_worktrees_without_removing_them() {
    let env = Env::new();
    merged(&env, "done");
    unmerged(&env, "wip");
    env.ok(&["new", "fresh"]);

    let out = env.ok(&["prune"]).stdout();
    assert!(out.contains("Worktrees merged into main:"), "{out}");
    assert!(out.contains("done"), "{out}");
    assert!(!out.contains("wip"), "{out}");
    assert!(
        !out.contains("fresh"),
        "a branch with no commits is not merged: {out}"
    );
    assert!(out.contains("rw prune --yes"));
    assert!(env.worktree("done").is_dir());
    assert!(env.rex_calls_of("kill").is_empty());
}

#[test]
fn yes_removes_merged_worktrees_and_sessions() {
    let env = Env::new();
    merged(&env, "done");
    merged(&env, "feat/also-done");
    unmerged(&env, "wip");
    env.ok(&["new", "fresh"]);

    let out = env.ok(&["prune", "--yes"]).stdout();
    assert!(out.contains("Removed worktree"), "{out}");
    assert!(!env.worktree("done").exists());
    assert!(!env.worktree("feat/also-done").exists());
    assert!(!env.root.join("proj-worktrees/feat").exists());
    assert!(env.worktree("wip").is_dir());
    assert!(env.worktree("fresh").is_dir());

    let mut sessions = env.rex_sessions();
    sessions.sort();
    assert_eq!(sessions, ["fresh", "wip"]);
    // Branches are kept; only worktrees are pruned.
    assert_eq!(env.git(&env.repo, &["branch", "--list", "done"]), "done");
}

#[test]
fn yes_keeps_dirty_merged_worktree() {
    let env = Env::new();
    env.git(&env.repo, &["config", "status.showUntrackedFiles", "no"]);
    merged(&env, "done");
    std::fs::write(env.worktree("done").join("scratch.txt"), "x").unwrap();

    let listed = env.ok(&["prune"]).stdout();
    assert!(listed.contains("will be kept"), "{listed}");

    let out = env.ok(&["prune", "--yes"]);
    assert!(out.stderr().contains("uncommitted changes"));
    assert!(env.worktree("done").is_dir());
    assert_eq!(env.rex_sessions(), ["done"]);
}

#[test]
fn prune_keeps_locked_worktrees_and_removes_other_candidates() {
    let env = Env::new();
    merged(&env, "protected");
    merged(&env, "done");
    let wt = env.worktree("protected");
    env.git(
        &env.repo,
        &[
            "worktree",
            "lock",
            "--reason",
            "in use",
            wt.to_str().unwrap(),
        ],
    );

    let listed = env.ok(&["prune"]).stdout();
    assert!(listed.contains("(locked, will be kept)"), "{listed}");
    let out = env.ok(&["prune", "--yes"]);
    assert!(out.stderr().contains("locked"));
    assert!(wt.is_dir());
    assert!(!env.worktree("done").exists());
    assert_eq!(env.rex_sessions(), ["protected"]);
}

#[test]
fn prune_only_forgets_missing_worktrees_that_were_merged() {
    let env = Env::new();
    merged(&env, "done");
    unmerged(&env, "wip");
    for branch in ["done", "wip"] {
        std::fs::remove_dir_all(env.worktree(branch)).unwrap();
    }

    env.ok(&["prune", "--yes"]);
    let list = env.git(&env.repo, &["worktree", "list", "--porcelain"]);
    assert!(!list.contains("refs/heads/done"), "{list}");
    assert!(list.contains("refs/heads/wip"), "{list}");
    assert_eq!(env.rex_sessions(), ["wip"]);
}

#[test]
fn nothing_to_prune() {
    let env = Env::new();
    unmerged(&env, "wip");
    let out = env.ok(&["prune", "--yes"]).stdout();
    assert!(out.contains("No worktrees are merged into main."), "{out}");
}

#[test]
fn prune_works_from_inside_a_worktree() {
    let env = Env::new();
    merged(&env, "done");
    unmerged(&env, "wip");
    env.rw(&env.worktree("wip"), &["prune", "--yes"]).success();
    assert!(!env.worktree("done").exists());
    assert!(env.worktree("wip").is_dir());
}

#[test]
fn prune_measures_against_master_when_there_is_no_main() {
    let env = Env::new();
    env.git(&env.repo, &["branch", "-m", "main", "master"]);
    merged(&env, "done");
    let out = env.ok(&["prune"]).stdout();
    assert!(out.contains("merged into master"), "{out}");
    assert!(out.contains("done"), "{out}");
}

#[test]
fn fresh_branch_is_kept_after_main_moves_on() {
    let env = Env::new();
    env.ok(&["new", "fresh"]);
    env.commit(&env.repo, "m.txt", "m", "main moves on");
    let out = env.ok(&["prune", "--yes"]).stdout();
    assert!(out.contains("No worktrees are merged"), "{out}");
    assert!(env.worktree("fresh").is_dir());
    assert_eq!(env.rex_sessions(), ["fresh"]);
}

#[test]
fn fast_forward_merged_branch_is_pruned() {
    let env = Env::new();
    env.ok(&["new", "ff"]);
    env.commit(&env.worktree("ff"), "ff.txt", "x", "work");
    env.git(&env.repo, &["merge", "-q", "--ff-only", "ff"]);
    env.commit(&env.repo, "m.txt", "m", "main moves on");
    env.ok(&["prune", "--yes"]);
    assert!(!env.worktree("ff").exists());
}

#[test]
fn fast_forward_merged_branch_at_the_default_tip_is_pruned() {
    let env = Env::new();
    env.ok(&["new", "ff"]);
    env.commit(&env.worktree("ff"), "ff.txt", "x", "work");
    env.git(&env.repo, &["merge", "-q", "--ff-only", "ff"]);
    // main has not moved past the branch: both point at the same commit.
    assert_eq!(
        env.git(&env.repo, &["rev-parse", "refs/heads/ff"]),
        env.git(&env.repo, &["rev-parse", "refs/heads/main"])
    );

    let out = env.ok(&["prune"]).stdout();
    assert!(out.contains("Worktrees merged into main:"), "{out}");
    assert!(lists(&out, "ff"), "{out}");

    env.ok(&["prune", "--yes"]);
    assert!(!env.worktree("ff").exists());
    assert!(env.rex_sessions().is_empty());
}

#[test]
fn fresh_branch_without_a_reflog_is_kept() {
    let env = Env::new();
    env.git(&env.repo, &["config", "core.logAllRefUpdates", "false"]);
    env.ok(&["new", "fresh"]);
    assert_eq!(
        env.git(
            &env.repo,
            &["reflog", "show", "--format=%H", "refs/heads/fresh", "--"]
        ),
        "",
        "the branch must have no reflog for this test to mean anything"
    );

    let out = env.ok(&["prune", "--yes"]).stdout();
    assert!(out.contains("No worktrees are merged"), "{out}");
    assert!(env.worktree("fresh").is_dir());
    assert_eq!(env.rex_sessions(), ["fresh"]);
}

#[test]
fn tag_with_the_same_name_does_not_shadow_the_branch() {
    let env = Env::new();
    let root_commit = env.git(&env.repo, &["rev-parse", "HEAD"]);
    unmerged(&env, "wip");
    // A tag named like the branch, pointing at a commit that main contains.
    env.git(&env.repo, &["tag", "wip", &root_commit]);
    env.commit(&env.repo, "m.txt", "m", "main moves on");

    let out = env.ok(&["prune", "--yes"]).stdout();
    assert!(out.contains("No worktrees are merged"), "{out}");
    assert!(env.worktree("wip").is_dir());
}

#[test]
fn fresh_branch_fast_forwarded_to_main_is_listed() {
    // The branch has no commits of its own, but it moved (by fast-forward), so
    // the reflog no longer shows it as untouched. Nothing is lost by pruning it.
    let env = Env::new();
    env.ok(&["new", "synced"]);
    env.commit(&env.repo, "m.txt", "m", "main moves on");
    env.git(
        &env.worktree("synced"),
        &["merge", "-q", "--ff-only", "main"],
    );

    let out = env.ok(&["prune"]).stdout();
    assert!(lists(&out, "synced"), "{out}");
}

#[test]
fn fast_forward_merged_branch_without_a_reflog_waits_for_main_to_move() {
    let env = Env::new();
    env.git(&env.repo, &["config", "core.logAllRefUpdates", "false"]);
    env.ok(&["new", "ff"]);
    env.commit(&env.worktree("ff"), "ff.txt", "x", "work");
    env.git(&env.repo, &["merge", "-q", "--ff-only", "ff"]);

    let out = env.ok(&["prune"]).stdout();
    assert!(out.contains("No worktrees are merged"), "{out}");

    env.commit(&env.repo, "m.txt", "m", "main moves on");
    let out = env.ok(&["prune"]).stdout();
    assert!(lists(&out, "ff"), "{out}");
}

#[test]
fn merged_branch_whose_reflog_expired_is_listed() {
    let env = Env::new();
    merged(&env, "old");
    // Expire the creation entry, as `git gc` does once it is old enough. The
    // one entry left (the commit) has the branch's current commit.
    env.git(&env.repo, &["reflog", "delete", "refs/heads/old@{1}"]);
    let reflog = env.git(
        &env.repo,
        &["reflog", "show", "--format=%gs", "refs/heads/old", "--"],
    );
    assert_eq!(reflog.lines().count(), 1, "{reflog}");
    assert!(!reflog.starts_with("branch: Created from"), "{reflog}");

    let out = env.ok(&["prune"]).stdout();
    assert!(lists(&out, "old"), "{out}");
}

#[test]
fn merged_origin_branch_without_local_commits_is_kept() {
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
    env.git(&env.repo, &["switch", "-q", "-c", "theirs"]);
    env.commit(&env.repo, "t.txt", "t", "their work");
    env.git(&env.repo, &["push", "-q", "origin", "theirs"]);
    env.git(&env.repo, &["switch", "-q", "main"]);
    env.git(&env.repo, &["branch", "-q", "-D", "theirs"]);
    env.git(&env.repo, &["fetch", "-q", "origin"]);
    env.ok(&["new", "theirs", "--no-agent"]);
    env.git(
        &env.repo,
        &["merge", "-q", "--no-ff", "--no-edit", "origin/theirs"],
    );

    let out = env.ok(&["prune"]).stdout();
    assert!(out.contains("No worktrees are merged"), "{out}");
    assert!(env.worktree("theirs").is_dir());
}

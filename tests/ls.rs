#![cfg(unix)]

mod common;

use common::Env;

/// The `rw ls` row for `branch`, split into columns.
fn row(out: &str, branch: &str) -> Vec<String> {
    out.lines()
        .map(|l| l.split_whitespace().map(str::to_string).collect::<Vec<_>>())
        .find(|cols| cols.first().map(String::as_str) == Some(branch))
        .unwrap_or_else(|| panic!("no row for {branch} in:\n{out}"))
}

#[test]
fn lists_worktrees_with_status_and_sessions() {
    let env = Env::new();
    env.ok(&["new", "feat/a", "--no-agent"]);
    env.ok(&["new", "b", "--no-agent"]);

    // feat/a: two commits ahead and dirty. main: one commit ahead of b.
    let a = env.worktree("feat/a");
    env.commit(&a, "a1.txt", "1", "a1");
    env.commit(&a, "a2.txt", "2", "a2");
    std::fs::write(a.join("README.md"), "changed\n").unwrap();
    env.commit(&env.repo, "main.txt", "m", "main moves on");
    // b's session goes away.
    std::fs::write(env.root.join("rex.state"), "session:x\tfeat/a\n").unwrap();

    let out = env.ok(&["ls"]).stdout();
    let header = out.lines().next().unwrap();
    for col in ["BRANCH", "PATH", "STATUS", "AHEAD/BEHIND", "AGE", "SESSION"] {
        assert!(header.contains(col), "{header}");
    }
    let main_row = row(&out, "main");
    assert_eq!(
        main_row[1..5],
        [env.repo.to_str().unwrap(), "clean", "+0", "-0"],
        "{out}"
    );
    assert!(main_row[5].ends_with('s'), "fresh commit age: {out}");
    assert_eq!(main_row[6], "no");
    let a_row = row(&out, "feat/a");
    assert_eq!(a_row[1], a.to_str().unwrap());
    assert_eq!(a_row[2..5], ["dirty", "+2", "-1"]);
    assert_eq!(a_row[6], "yes");
    let b_row = row(&out, "b");
    assert_eq!(b_row[2..5], ["clean", "+0", "-1"]);
    assert_eq!(b_row[6], "no");
}

#[test]
fn ls_works_from_inside_a_worktree() {
    let env = Env::new();
    env.ok(&["new", "x", "--no-agent"]);
    let out = env.rw(&env.worktree("x"), &["ls"]).success().stdout();
    assert_eq!(out.lines().count(), 3, "{out}");
    row(&out, "main");
    row(&out, "x");
}

#[test]
fn ls_shows_detached_and_missing_worktrees() {
    let env = Env::new();
    let det = env.root.join("detached");
    env.git(
        &env.repo,
        &["worktree", "add", "-q", "--detach", det.to_str().unwrap()],
    );
    env.ok(&["new", "gone", "--no-agent"]);
    std::fs::remove_dir_all(env.worktree("gone")).unwrap();

    let out = env.ok(&["ls"]).stdout();
    let sha = env.git(&env.repo, &["rev-parse", "--short=7", "HEAD"]);
    let det_row = row(&out, &format!("({sha})"));
    assert_eq!(det_row[2], "clean");
    assert_eq!(det_row[6], "-");
    assert_eq!(row(&out, "gone")[2], "missing");
}

#[test]
fn ls_survives_rex_failure() {
    let mut env = Env::new();
    env.rex_fail = Some("ls".into());
    let out = env.ok(&["ls"]);
    assert!(out.stderr().contains("could not list Rex sessions"));
    assert_eq!(row(&out.stdout(), "main")[6], "?");
}

#[test]
fn ahead_behind_uses_origin_head_when_set() {
    let env = Env::new();
    // Make "trunk" the default branch through origin/HEAD.
    env.git(&env.repo, &["branch", "trunk"]);
    env.git(
        &env.repo,
        &["update-ref", "refs/remotes/origin/trunk", "trunk"],
    );
    env.git(
        &env.repo,
        &[
            "symbolic-ref",
            "refs/remotes/origin/HEAD",
            "refs/remotes/origin/trunk",
        ],
    );
    env.commit(&env.repo, "m.txt", "m", "main ahead of trunk");
    let out = env.ok(&["ls"]).stdout();
    assert_eq!(row(&out, "main")[3..5], ["+1", "-0"]);
}

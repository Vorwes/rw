#![cfg(windows)]
//! Windows-only behaviour of the `rw` executable. The other integration tests
//! need a POSIX shell for their fake `rex`; these run without Rex, whose
//! absence is only a warning for `rw rm`.

use std::path::Path;
use std::process::{Command, Output};

fn run(program: &str, dir: &Path, home: &Path, args: &[&str]) -> Output {
    let out = Command::new(program)
        .current_dir(dir)
        .args(args)
        .env("HOME", home)
        .env("XDG_CONFIG_HOME", home)
        .env("GIT_CONFIG_GLOBAL", home.join("empty.gitconfig"))
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_AUTHOR_NAME", "Test")
        .env("GIT_AUTHOR_EMAIL", "test@example.com")
        .env("GIT_COMMITTER_NAME", "Test")
        .env("GIT_COMMITTER_EMAIL", "test@example.com")
        .env_remove("GIT_DIR")
        .env_remove("GIT_WORK_TREE")
        .env_remove("GIT_INDEX_FILE")
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{program} {args:?} failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    out
}

#[test]
fn rm_from_inside_the_worktree_being_removed() {
    let tmp = tempfile::TempDir::new().unwrap();
    let home = tmp.path();
    let repo = home.join("proj");
    let wt = home.join("wt");
    std::fs::create_dir(&repo).unwrap();
    std::fs::write(home.join("empty.gitconfig"), "").unwrap();
    let git = |args: &[&str]| run("git", &repo, home, args);
    git(&["init", "-q", "-b", "main"]);
    git(&["commit", "-q", "--allow-empty", "-m", "init"]);
    git(&["worktree", "add", "-q", "-b", "b", "../wt"]);

    let rw = env!("CARGO_BIN_EXE_rw");
    run(rw, &wt, home, &["rm", "b", "--delete-branch"]);
    assert!(!wt.exists());
    assert!(git(&["branch", "--list", "b"]).stdout.is_empty());
}

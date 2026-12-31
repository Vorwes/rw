#![cfg(windows)]
//! Windows-only behaviour of the `rw` executable. The other integration tests
//! need a POSIX shell for their fake `rex`; these hide any installed Rex, whose
//! absence is only a warning for `rw rm`, so they cannot close real sessions.

use std::path::Path;
use std::process::{Command, Output};

/// PATH without the directories that hold a Rex. Entries are compared by name,
/// as Store aliases cannot be followed.
fn path_without_rex() -> std::ffi::OsString {
    let path = std::env::var_os("PATH").unwrap_or_default();
    let has_rex = |dir: &Path| {
        std::fs::read_dir(dir).is_ok_and(|entries| {
            entries.flatten().any(|entry| {
                let name = entry.file_name().to_string_lossy().to_lowercase();
                name == "rex" || name.starts_with("rex.")
            })
        })
    };
    std::env::join_paths(
        std::env::split_paths(&path).filter(|dir| dir.is_absolute() && !has_rex(dir)),
    )
    .unwrap()
}

fn run(program: &str, dir: &Path, home: &Path, args: &[&str]) -> Output {
    let out = Command::new(program)
        .current_dir(dir)
        .args(args)
        .env("PATH", path_without_rex())
        .env_remove("REX_BLOCK")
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
    // Sessions are matched by branch name, so use one no real session has.
    let branch = format!("rw-test-{}", std::process::id());
    git(&["worktree", "add", "-q", "-b", &branch, "../wt"]);

    let rw = env!("CARGO_BIN_EXE_rw");
    let out = run(rw, &wt, home, &["rm", &branch, "--delete-branch"]);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("could not list Rex sessions"), "{stderr}");
    assert!(!wt.exists());
    assert!(git(&["branch", "--list", &branch]).stdout.is_empty());
}

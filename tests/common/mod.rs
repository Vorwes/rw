//! Shared helpers for integration tests: a temporary git repository, an isolated
//! HOME, and a fake `rex` executable on PATH that records its arguments.
#![allow(dead_code)]

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use tempfile::TempDir;

/// A POSIX-shell stand-in for `rex`. Every invocation is logged as one line of
/// tab-terminated arguments. Sessions live in a state file as `id<TAB>label`.
const FAKE_REX: &str = r#"#!/bin/sh
printf '%s\t' "$@" >> "$FAKE_REX_LOG"
printf '\n' >> "$FAKE_REX_LOG"
touch "$FAKE_REX_STATE"
if [ -n "$FAKE_REX_FAIL" ] && [ "$1" = "$FAKE_REX_FAIL" ]; then
    echo "Error: fake rex failure" >&2
    exit 3
fi
tab=$(printf '\t')
case "$1" in
new)
    n=$(wc -l < "$FAKE_REX_LOG" | tr -d ' ')
    id="session:fake-$n"
    printf '%s\t%s\n' "$id" "$2" >> "$FAKE_REX_STATE"
    echo "$id"
    ;;
ls)
    printf '{"sessions":['
    sep=''
    while IFS="$tab" read -r id label; do
        printf '%s{"session_id":"%s","label":"%s"}' "$sep" "$id" "$label"
        sep=','
    done < "$FAKE_REX_STATE"
    printf ']}\n'
    ;;
kill)
    if ! grep -q "^$2$tab" "$FAKE_REX_STATE"; then
        echo "Error: session target \"$2\" not found" >&2
        exit 3
    fi
    grep -v "^$2$tab" "$FAKE_REX_STATE" > "$FAKE_REX_STATE.tmp" || true
    mv "$FAKE_REX_STATE.tmp" "$FAKE_REX_STATE"
    ;;
*)
    echo "Error: fake rex does not support $1" >&2
    exit 2
    ;;
esac
"#;

pub struct Env {
    _tmp: TempDir,
    pub root: PathBuf,
    pub home: PathBuf,
    pub repo: PathBuf,
    bin: PathBuf,
    rex_log: PathBuf,
    rex_state: PathBuf,
    pub rex_fail: Option<String>,
    /// When set, PATH is exactly this directory (see `without_rex`).
    path_only: Option<PathBuf>,
}

impl Env {
    /// A fresh repository at `<tmp>/proj` with one commit on `main`.
    pub fn new() -> Env {
        let tmp = TempDir::new().unwrap();
        let root = tmp.path().canonicalize().unwrap();
        let home = root.join("home");
        let bin = root.join("bin");
        let repo = root.join("proj");
        for dir in [&home, &bin, &repo] {
            fs::create_dir_all(dir).unwrap();
        }
        fs::write(home.join(".gitconfig"), "").unwrap();
        let rex = bin.join("rex");
        fs::write(&rex, FAKE_REX).unwrap();
        fs::set_permissions(&rex, fs::Permissions::from_mode(0o755)).unwrap();

        let env = Env {
            _tmp: tmp,
            rex_log: root.join("rex.log"),
            rex_state: root.join("rex.state"),
            root,
            home,
            repo,
            bin,
            rex_fail: None,
            path_only: None,
        };
        env.git(&env.repo, &["init", "-q", "-b", "main"]);
        env.commit(&env.repo, "README.md", "hello\n", "initial commit");
        env
    }

    /// Make `rex` unavailable: PATH becomes a directory holding only `git` and
    /// `sh`, so neither the fake nor a real `rex` can be found.
    pub fn without_rex(&mut self) {
        let dir = self.root.join("bin-no-rex");
        fs::create_dir_all(&dir).unwrap();
        for tool in ["git", "sh"] {
            let found = std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default())
                .map(|d| d.join(tool))
                .find(|p| p.is_file())
                .unwrap_or_else(|| panic!("{tool} not found on PATH"));
            std::os::unix::fs::symlink(found, dir.join(tool)).unwrap();
        }
        self.path_only = Some(dir);
    }

    fn apply_env(&self, cmd: &mut Command) {
        let path = match &self.path_only {
            Some(dir) => dir.clone().into_os_string(),
            None => {
                let path = std::env::var_os("PATH").unwrap_or_default();
                let mut paths = vec![self.bin.clone()];
                paths.extend(std::env::split_paths(&path));
                std::env::join_paths(paths).unwrap()
            }
        };
        cmd.env("PATH", path)
            .env("HOME", &self.home)
            .env("XDG_CONFIG_HOME", self.home.join(".config"))
            .env("GIT_CONFIG_GLOBAL", self.home.join(".gitconfig"))
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_AUTHOR_NAME", "Test")
            .env("GIT_AUTHOR_EMAIL", "test@example.com")
            .env("GIT_COMMITTER_NAME", "Test")
            .env("GIT_COMMITTER_EMAIL", "test@example.com")
            .env("FAKE_REX_LOG", &self.rex_log)
            .env("FAKE_REX_STATE", &self.rex_state)
            .env_remove("GIT_DIR")
            .env_remove("GIT_WORK_TREE")
            .env_remove("FAKE_REX_FAIL");
        if let Some(fail) = &self.rex_fail {
            cmd.env("FAKE_REX_FAIL", fail);
        }
    }

    /// Run git in `dir`, panicking on failure; returns trimmed stdout.
    pub fn git(&self, dir: &Path, args: &[&str]) -> String {
        let mut cmd = Command::new("git");
        cmd.arg("-C").arg(dir).args(args);
        self.apply_env(&mut cmd);
        let out = cmd.output().unwrap();
        assert!(
            out.status.success(),
            "git {args:?} failed: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        String::from_utf8_lossy(&out.stdout).trim().to_string()
    }

    /// Write `file` in `dir` and commit it.
    pub fn commit(&self, dir: &Path, file: &str, content: &str, msg: &str) {
        let path = dir.join(file);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).unwrap();
        }
        fs::write(path, content).unwrap();
        self.git(dir, &["add", file]);
        self.git(dir, &["commit", "-q", "-m", msg]);
    }

    /// Run `rw` in `dir`.
    pub fn rw(&self, dir: &Path, args: &[&str]) -> Run {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_rw"));
        cmd.current_dir(dir).args(args);
        self.apply_env(&mut cmd);
        Run(cmd.output().unwrap())
    }

    /// Run `rw` in `dir` with extra environment variables.
    pub fn rw_with_env(&self, dir: &Path, args: &[&str], vars: &[(&str, &Path)]) -> Run {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_rw"));
        cmd.current_dir(dir).args(args);
        self.apply_env(&mut cmd);
        cmd.envs(vars.iter().copied());
        Run(cmd.output().unwrap())
    }

    /// Run `rw` in the main checkout and assert it succeeds.
    pub fn ok(&self, args: &[&str]) -> Run {
        self.rw(&self.repo, args).success()
    }

    /// Where `rw new <branch>` puts a worktree by default.
    pub fn worktree(&self, branch: &str) -> PathBuf {
        let mut path = self.root.join("proj-worktrees");
        for part in branch.split('/') {
            path.push(part);
        }
        path
    }

    /// Every recorded `rex` invocation, as argument lists.
    pub fn rex_calls(&self) -> Vec<Vec<String>> {
        let log = fs::read_to_string(&self.rex_log).unwrap_or_default();
        log.lines()
            .map(|line| {
                line.strip_suffix('\t')
                    .unwrap_or(line)
                    .split('\t')
                    .map(str::to_string)
                    .collect()
            })
            .collect()
    }

    /// Recorded `rex` invocations of one subcommand.
    pub fn rex_calls_of(&self, sub: &str) -> Vec<Vec<String>> {
        self.rex_calls()
            .into_iter()
            .filter(|c| c.first().map(String::as_str) == Some(sub))
            .collect()
    }

    /// Labels of the sessions the fake Rex currently holds.
    pub fn rex_sessions(&self) -> Vec<String> {
        fs::read_to_string(&self.rex_state)
            .unwrap_or_default()
            .lines()
            .filter_map(|l| l.split_once('\t').map(|(_, label)| label.to_string()))
            .collect()
    }

    /// Add a session to the fake Rex without going through `rw`.
    pub fn add_rex_session(&self, id: &str, label: &str) {
        let mut state = fs::read_to_string(&self.rex_state).unwrap_or_default();
        state.push_str(&format!("{id}\t{label}\n"));
        fs::write(&self.rex_state, state).unwrap();
    }

    pub fn write(&self, path: &Path, content: &str) {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).unwrap();
        }
        fs::write(path, content).unwrap();
    }
}

/// The output of an `rw` run.
pub struct Run(pub Output);

impl Run {
    pub fn stdout(&self) -> String {
        String::from_utf8_lossy(&self.0.stdout).into_owned()
    }

    pub fn stderr(&self) -> String {
        String::from_utf8_lossy(&self.0.stderr).into_owned()
    }

    pub fn success(self) -> Run {
        assert!(
            self.0.status.success(),
            "rw failed ({}):\nstdout:\n{}\nstderr:\n{}",
            self.0.status,
            self.stdout(),
            self.stderr()
        );
        self
    }

    /// Assert failure with exit code 1 and an error mentioning `needle`.
    pub fn failure(self, needle: &str) -> Run {
        assert_eq!(
            self.0.status.code(),
            Some(1),
            "expected exit code 1:\nstdout:\n{}\nstderr:\n{}",
            self.stdout(),
            self.stderr()
        );
        assert!(
            self.stderr().contains(needle),
            "stderr does not mention {needle:?}:\n{}",
            self.stderr()
        );
        self
    }
}

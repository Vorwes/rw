#![cfg(unix)]

mod common;

use common::Env;

fn session_new_call(env: &Env, label: &str) -> Vec<String> {
    env.rex_calls_of("new")
        .into_iter()
        .find(|c| c.get(1).map(String::as_str) == Some(label))
        .unwrap_or_else(|| panic!("no `rex new {label}` call in {:?}", env.rex_calls()))
}

fn arg_after<'a>(call: &'a [String], flag: &str) -> Option<&'a str> {
    let i = call.iter().position(|a| a == flag)?;
    call.get(i + 1).map(String::as_str)
}

fn command_of(call: &[String]) -> Vec<String> {
    match call.iter().position(|a| a == "--") {
        Some(i) => call[i + 1..].to_vec(),
        None => Vec::new(),
    }
}

#[test]
fn creates_worktree_and_opens_session_with_default_shell() {
    let env = Env::new();
    let out = env.ok(&["new", "feature"]);
    let wt = env.worktree("feature");
    assert!(wt.join("README.md").is_file());
    assert_eq!(env.git(&wt, &["branch", "--show-current"]), "feature");
    assert!(out.stdout().contains("Created worktree"));
    assert!(out.stdout().contains("running a shell"), "{}", out.stdout());

    let call = session_new_call(&env, "feature");
    assert_eq!(arg_after(&call, "--cwd"), Some(wt.to_str().unwrap()));
    assert!(command_of(&call).is_empty(), "{call:?}");
    assert!(!call.iter().any(|a| a == "--"), "{call:?}");
    assert_eq!(env.rex_sessions(), ["feature"]);
}

#[test]
fn new_branch_starts_from_base() {
    let env = Env::new();
    let first = env.git(&env.repo, &["rev-parse", "HEAD"]);
    env.commit(&env.repo, "two.txt", "2\n", "second");
    env.ok(&["new", "old", "--base", &first]);
    let wt = env.worktree("old");
    assert_eq!(env.git(&wt, &["rev-parse", "HEAD"]), first);
    assert!(!wt.join("two.txt").exists());
}

#[test]
fn existing_branch_is_checked_out() {
    let env = Env::new();
    env.git(&env.repo, &["branch", "topic"]);
    env.git(&env.repo, &["switch", "-q", "topic"]);
    env.commit(&env.repo, "topic.txt", "t\n", "topic work");
    let topic_head = env.git(&env.repo, &["rev-parse", "HEAD"]);
    env.git(&env.repo, &["switch", "-q", "main"]);

    let out = env.ok(&["new", "topic"]);
    assert!(out.stdout().contains("existing branch"));
    let wt = env.worktree("topic");
    assert_eq!(env.git(&wt, &["rev-parse", "HEAD"]), topic_head);
}

#[test]
fn base_is_rejected_for_existing_branch() {
    let env = Env::new();
    env.git(&env.repo, &["branch", "topic"]);
    env.rw(&env.repo, &["new", "topic", "--base", "main"])
        .failure("already exists");
    assert!(!env.worktree("topic").exists());
}

#[test]
fn slashed_branch_gets_nested_directory_and_label() {
    let env = Env::new();
    env.ok(&["new", "feat/deep/thing", "--no-agent"]);
    let wt = env.worktree("feat/deep/thing");
    assert!(wt.is_dir());
    assert_eq!(
        env.git(&wt, &["branch", "--show-current"]),
        "feat/deep/thing"
    );
    let call = session_new_call(&env, "feat/deep/thing");
    assert!(command_of(&call).is_empty(), "{call:?}");
}

#[test]
fn works_from_inside_a_worktree() {
    let env = Env::new();
    env.ok(&["new", "first", "--no-agent"]);
    let first = env.worktree("first");
    let sub = first.join("sub");
    std::fs::create_dir_all(&sub).unwrap();

    env.rw(&sub, &["new", "second", "--no-agent"]).success();
    let second = env.worktree("second");
    assert!(second.is_dir(), "worktree should sit next to the main repo");
    assert!(!first.join("..").join("first-worktrees").exists());
    // HEAD defaults to the HEAD of the worktree rw ran in.
    assert_eq!(
        env.git(&second, &["rev-parse", "HEAD"]),
        env.git(&first, &["rev-parse", "HEAD"])
    );
}

#[test]
fn agent_flag_is_split_into_words() {
    let env = Env::new();
    env.ok(&["new", "b", "--agent", "aider --message 'fix the bug'"]);
    let call = session_new_call(&env, "b");
    assert_eq!(command_of(&call), ["aider", "--message", "fix the bug"]);
}

#[test]
fn agent_flag_overrides_configured_agent() {
    let env = Env::new();
    env.write(&env.repo.join(".rw.toml"), "agent = \"claude\"\n");
    let out = env.ok(&["new", "b", "--agent", "codex --full-auto"]);
    assert!(
        out.stdout().contains("running `codex --full-auto`"),
        "{}",
        out.stdout()
    );
    let call = session_new_call(&env, "b");
    assert_eq!(command_of(&call), ["codex", "--full-auto"]);
}

#[test]
fn whitespace_only_agent_opens_a_shell() {
    let env = Env::new();
    env.write(&env.repo.join(".rw.toml"), "agent = \"   \\t  \"\n");
    let out = env.ok(&["new", "b"]);
    assert!(out.stdout().contains("running a shell"), "{}", out.stdout());
    let call = session_new_call(&env, "b");
    assert!(command_of(&call).is_empty(), "{call:?}");
    assert!(!call.iter().any(|a| a == "--"), "{call:?}");
}

#[test]
fn no_agent_overrides_configured_agent() {
    let env = Env::new();
    env.write(&env.repo.join(".rw.toml"), "agent = \"claude\"\n");
    let out = env.ok(&["new", "b", "--no-agent"]);
    assert!(out.stdout().contains("running a shell"), "{}", out.stdout());
    let call = session_new_call(&env, "b");
    assert!(command_of(&call).is_empty(), "{call:?}");
    assert!(!call.iter().any(|a| a == "--"), "{call:?}");
}

#[test]
fn configured_shell_runs_when_no_agent_is_set() {
    let env = Env::new();
    env.write(
        &env.home.join(".config/rw/config.toml"),
        "shell = \"nu.exe --login\"\n",
    );
    let out = env.ok(&["new", "b"]);
    assert!(
        out.stdout().contains("running `nu.exe --login`"),
        "{}",
        out.stdout()
    );
    let call = session_new_call(&env, "b");
    assert_eq!(command_of(&call), ["nu.exe", "--login"]);
}

#[test]
fn no_agent_uses_configured_shell() {
    let env = Env::new();
    env.write(
        &env.home.join(".config/rw/config.toml"),
        "shell = \"nu.exe\"\n",
    );
    env.write(&env.repo.join(".rw.toml"), "agent = \"claude\"\n");
    let out = env.ok(&["new", "b", "--no-agent"]);
    assert!(
        out.stdout().contains("running `nu.exe`"),
        "{}",
        out.stdout()
    );
    let call = session_new_call(&env, "b");
    assert_eq!(command_of(&call), ["nu.exe"]);
}

#[test]
fn agent_takes_precedence_over_configured_shell() {
    let env = Env::new();
    env.write(
        &env.home.join(".config/rw/config.toml"),
        "shell = \"nu.exe\"\n",
    );
    env.write(&env.repo.join(".rw.toml"), "agent = \"claude\"\n");
    env.ok(&["new", "a"]);
    assert_eq!(command_of(&session_new_call(&env, "a")), ["claude"]);

    env.ok(&["new", "b", "--agent", "codex"]);
    assert_eq!(command_of(&session_new_call(&env, "b")), ["codex"]);
}

#[test]
fn whitespace_only_shell_opens_default_shell() {
    let env = Env::new();
    env.write(&env.repo.join(".rw.toml"), "shell = \"   \\t  \"\n");
    let out = env.ok(&["new", "b"]);
    assert!(out.stdout().contains("running a shell"), "{}", out.stdout());
    let call = session_new_call(&env, "b");
    assert!(command_of(&call).is_empty(), "{call:?}");
    assert!(!call.iter().any(|a| a == "--"), "{call:?}");
}

#[test]
fn repo_shell_overrides_user_shell() {
    let env = Env::new();
    env.write(
        &env.home.join(".config/rw/config.toml"),
        "shell = \"nu.exe\"\n",
    );
    env.write(&env.repo.join(".rw.toml"), "shell = \"fish\"\n");
    env.ok(&["new", "one"]);
    assert_eq!(command_of(&session_new_call(&env, "one")), ["fish"]);

    env.write(&env.repo.join(".rw.toml"), "shell = \"\"\n");
    let out = env.ok(&["new", "two"]);
    assert!(out.stdout().contains("running a shell"), "{}", out.stdout());
    let call = session_new_call(&env, "two");
    assert!(command_of(&call).is_empty(), "{call:?}");
    assert!(!call.iter().any(|a| a == "--"), "{call:?}");
}

#[test]
fn agent_and_no_agent_conflict() {
    let env = Env::new();
    let out = env.rw(&env.repo, &["new", "b", "--agent", "x", "--no-agent"]);
    assert_eq!(out.0.status.code(), Some(2));
}

#[test]
fn repo_config_drives_copy_setup_env_and_agent() {
    let env = Env::new();
    env.write(
        &env.repo.join(".rw.toml"),
        r#"
agent = "codex --full-auto"
setup = ["echo \"$RW_BRANCH:$SHARED\" > setup-ran.txt", "true"]
[copy]
".env.example" = ".env"
"secrets/dev.key" = "config/dev.key"
[env]
SHARED = "{repo}/shared-target"
"#,
    );
    env.write(&env.repo.join(".env.example"), "KEY=1\n");
    env.write(&env.repo.join("secrets/dev.key"), "k\n");

    env.ok(&["new", "cfg"]);
    let wt = env.worktree("cfg");
    assert_eq!(std::fs::read_to_string(wt.join(".env")).unwrap(), "KEY=1\n");
    assert_eq!(
        std::fs::read_to_string(wt.join("config/dev.key")).unwrap(),
        "k\n"
    );
    let shared = format!("{}/shared-target", env.repo.display());
    assert_eq!(
        std::fs::read_to_string(wt.join("setup-ran.txt")).unwrap(),
        format!("cfg:{shared}\n")
    );

    let call = session_new_call(&env, "cfg");
    assert_eq!(command_of(&call), ["codex", "--full-auto"]);
    assert_eq!(
        arg_after(&call, "--env"),
        Some(format!("SHARED={shared}").as_str())
    );
}

#[test]
fn user_config_applies_and_repo_config_overrides_it() {
    let env = Env::new();
    env.write(
        &env.home.join(".config/rw/config.toml"),
        "agent = \"user-agent\"\nworktree_dir = \"{repo}-wt/{branch}\"\n[env]\nA = \"user\"\n",
    );
    env.ok(&["new", "one"]);
    assert!(env.root.join("proj-wt/one").is_dir());
    let call = session_new_call(&env, "one");
    assert_eq!(command_of(&call), ["user-agent"]);
    assert_eq!(arg_after(&call, "--env"), Some("A=user"));

    env.write(&env.repo.join(".rw.toml"), "agent = \"repo-agent\"\n");
    env.ok(&["new", "two"]);
    assert_eq!(command_of(&session_new_call(&env, "two")), ["repo-agent"]);
    assert!(env.root.join("proj-wt/two").is_dir());
}

#[test]
fn missing_copy_source_is_a_warning() {
    let env = Env::new();
    env.write(&env.repo.join(".rw.toml"), "[copy]\n\"nope\" = \"x\"\n");
    let out = env.ok(&["new", "b", "--no-agent"]);
    assert!(out.stderr().contains("warning: not copying"));
}

#[test]
fn failing_setup_stops_before_opening_a_session() {
    let env = Env::new();
    env.write(&env.repo.join(".rw.toml"), "setup = \"exit 7\"\n");
    env.rw(&env.repo, &["new", "b"])
        .failure("setup step `exit 7` failed with exit code 7");
    assert!(env.worktree("b").is_dir());
    assert!(env.rex_calls_of("new").is_empty());
}

#[test]
fn branch_already_checked_out_is_refused() {
    let env = Env::new();
    env.ok(&["new", "b", "--no-agent"]);
    env.rw(&env.repo, &["new", "b"])
        .failure("already checked out");
    env.rw(&env.repo, &["new", "main"])
        .failure("already checked out");
}

#[test]
fn invalid_branch_name_is_refused() {
    let env = Env::new();
    env.rw(&env.repo, &["new", "bad..name"])
        .failure("not a valid branch name");
}

#[test]
fn unknown_base_is_refused() {
    let env = Env::new();
    env.rw(&env.repo, &["new", "b", "--base", "nope"])
        .failure("'nope' does not name a commit");
}

#[test]
fn existing_session_is_reused() {
    let env = Env::new();
    env.add_rex_session("session:pre", "b");
    let out = env.ok(&["new", "b"]);
    assert!(out.stdout().contains("already open"));
    assert!(env.rex_calls_of("new").is_empty());
}

#[test]
fn rex_failure_is_reported() {
    let mut env = Env::new();
    env.rex_fail = Some("new".into());
    env.rw(&env.repo, &["new", "b"]).failure("fake rex failure");
    assert!(env.worktree("b").is_dir());
}

#[test]
fn outside_a_repository_is_an_error() {
    let env = Env::new();
    env.rw(&env.home, &["new", "b"])
        .failure("not inside a git working tree");
}

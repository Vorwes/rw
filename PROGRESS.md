# Progress

## Done
- Crate skeleton (library + thin binary), clap commands, `rw completions`.
- CI workflow (fmt, clippy, test on ubuntu-latest).
- Modules: `git` (wrapper, worktree list parsing, repo discovery), `shellwords`
  (agent command splitting), `rex` (trait, `rex` CLI implementation, in-memory
  fake), `config` (user + repo layers, placeholders).
- Commands: `new`, `open`, `ls`, `rm`, `prune`, `completions`, each with
  integration tests using a fake `rex` on PATH (`tests/common/mod.rs`), and each
  smoke-tested against the real `rex` (verified with `rex ls --json`, sessions
  killed afterwards).

- README (install, download, usage, config format, limitations).
- Release workflow (`.github/workflows/release.yml`).

- Released v0.1.0 (https://github.com/Vorwes/rw/releases/tag/v0.1.0): Linux
  tarball, Windows zip and SHA256SUMS; checksums and `rw --version` verified.

- Polish after the release: `rw ls` marks the current worktree, shortens paths
  with `~`, sorts rows and hints at `rw new`; edge-case tests (remote-only
  branches, config errors, missing rex, no default branch, same-named tags);
  CHANGELOG.md.
- Fixed after the release: a tag with the same name as a branch shadowed it in
  prune and ls (refs are now resolved as `refs/heads/...`).
- Fixed after a code review: inherited `GIT_DIR`/`GIT_WORK_TREE`/
  `GIT_INDEX_FILE` (set by git hooks) overrode `-C`; rw now strips them. The
  trait-level unit test is isolated from user git config, and `FakeRex` is
  compiled only for tests.
- CI and release workflows use actions/checkout@v5 (v4 triggered a Node 20
  deprecation warning). release.yml has since run successfully for v0.1.1.

- Released v0.1.1 (https://github.com/Vorwes/rw/releases/tag/v0.1.1) with the
  post-0.1.0 fixes and `rw ls` polish; the release workflow ran cleanly with
  actions/checkout@v5. Checksums and `rw --version` verified.

- Licensed under MIT (LICENSE, `license = "MIT"` in Cargo.toml, README
  section); release archives include LICENSE from the next release on.

- Fixed issue #2: on Windows `rw` ran the GUI `rex.exe` instead of the
  `rex.com` CLI, so every Rex call flashed a terminal window. Type-checked and
  linted for x86_64-pc-windows-msvc; not run on Windows.

- Released v0.1.2 (https://github.com/Vorwes/rw/releases/tag/v0.1.2) with the
  MIT license, the Windows `rex.com` fix and the `rw prune` fast-forward and
  expired-reflog fixes (PRs #3 and #4). Archives include LICENSE; checksums
  and `rw --version` verified.
- Releases are not automatic: release.yml runs only when a `v*` tag is pushed.
  To release: bump the version in Cargo.toml (and Cargo.lock), point the README
  download example at the new tag, date the changelog section, commit
  `chore: release X.Y.Z` on main, then push an annotated tag `vX.Y.Z`.
- Added Nushell completion support (`rw completions nushell`, issue #5) via
  `clap_complete_nushell` and a custom `cli::Shell` enum implementing
  `clap_complete::Generator`. Verified with unit/integration tests and against
  `nu 0.117.0` (`source`, `nu --ide-complete`, and `vendor/autoload` in an
  interactive REPL).
- Released v0.2.0 (https://github.com/Vorwes/rw/releases/tag/v0.2.0) with
  Nushell completion support (PR #6). Archives include LICENSE; checksums,
  `rw --version`, and `rw completions nushell` verified.
- Changed default `agent` from `"claude"` to `""` (issue #7) so `rw new` and
  `rw open` open the user's default shell by default unless `agent` is
  configured or `--agent` is passed.
- Released v0.3.0 (https://github.com/Vorwes/rw/releases/tag/v0.3.0) with the
  default-shell change (PR #8). Archives include LICENSE; checksums,
  `rw --version`, and `rw new --help` verified.
- Added `shell` config option (issue #9) so users can configure the shell
  command opened when no `agent` runs or `--no-agent` is passed (e.g.
  `shell = "nu.exe"` on Windows, where Rex's CLI ignores the desktop app's
  client-side custom startup command and defaults to PowerShell).
- Released v0.4.0 (https://github.com/Vorwes/rw/releases/tag/v0.4.0) with the
  `shell` config option (PR #10). Archives include LICENSE; checksums,
  `rw --version`, and `rw new --help` verified.

- Fixed `rw rm` and `rw prune --yes` stopping halfway on Windows when the
  worktree's session is open. CI now also runs on windows-latest.

## In progress
- Nothing.

## Next
- Nothing pending. Everything in the brief is implemented; no new features.

## Decisions
- Version is 0.0.0 until the first release, then 0.1.0.
- Rex facts (rex 1.0.1, checked with `--help` and experiments):
  - `rex new LABEL --cwd DIR --env NAME=VALUE -- ARGV...` prints `session:<uuid>`.
    ARGV is exec'd directly (a single string with spaces fails), so `rw` splits the
    agent command into words itself, honouring quotes.
  - Labels may contain slashes. Duplicate labels are allowed, so `rw` checks
    `rex ls --json` before creating a session and reuses an existing one.
  - `rex kill LABEL` exits 3 when the label is ambiguous or missing, so `rw` kills
    by full session ID.
  - There is no attach or switch-session action, so "open a session" means create
    one if no session with that label exists.
- Sessions are matched to worktrees by label (= branch name).
- The main checkout is the first entry of `git worktree list --porcelain`; `.rw.toml`
  is read from the main checkout's root, even when run from a linked worktree.
- `rw new`: `HEAD` (the default base) means the HEAD of the worktree `rw` runs in.
  An existing local branch is checked out; otherwise `origin/<branch>` is tracked
  if it exists; otherwise a new branch is made from `--base`/HEAD. `--base` with an
  existing branch is an error.
- `rw open` runs the configured agent, else the configured shell, else Rex's
  default shell (it has no flags in the spec).
- `setup` is a string or a list of strings, each run with `sh -c` (`cmd /C` on
  Windows) in the new worktree, with the session env plus `RW_BRANCH`,
  `RW_WORKTREE` and `RW_REPO`. A failing step stops `rw new` before the session
  opens; the worktree is kept.
- `copy` sources are relative to the main checkout (so untracked files such as
  `.env` can be copied); destinations relative to the new worktree. A missing
  source or an existing destination is a warning, not an error.
- Placeholders `{repo}`, `{repo_name}`, `{branch}` (and `{worktree}` in env) are
  substituted; other braces are left as written.
- The user config is `$XDG_CONFIG_HOME/rw/config.toml`, else
  `~/.config/rw/config.toml` (HOME, or USERPROFILE on Windows).
- `rw rm` checks for uncommitted changes (including untracked files) before
  closing the session, so a refused rm changes nothing. Rex errors during rm or
  prune are warnings. Empty parent directories left by slashed branches are
  removed.
- Removal runs Git first, so a refusal leaves the session open. If Git fails but
  no longer lists the worktree, it accepted the removal and only deleting the
  folder failed (on Windows, a program's current directory cannot be deleted):
  `rw` closes the session and deletes the folder itself, retrying for 5 seconds.
  A second `git worktree remove` cannot work, as the registration is gone.
  If the branch is still checked out somewhere, the worktree was moved after `rw`
  listed it: that counts as a refusal.
- On Windows, `rw rm` refuses and `rw prune` keeps a worktree when `rw` runs in the
  session it would close, as `rex kill` ends every program in the session. Rex
  sets `REX_BLOCK` in its terminals, and `rex block ls --session ID --json` lists a
  session's blocks.
- `rw prune` only removes worktrees (never branches), never the main worktree,
  never dirty worktrees, and skips branches that never got commits of their own
  (single commit in the branch reflog), so a fresh agent worktree survives main
  moving on. A branch at the default tip is not skipped for that alone (it may
  have just been fast-forward merged, issue #1). "Never moved" means every
  reflog entry has one commit and the oldest is a `branch: Created from`
  entry. If the reflog is missing or no longer reaches back to the creation
  (expired entries, branch made by a fetch or `update-ref`), prune falls back
  to skipping a branch at the default tip.
- `rw ls` lists every worktree including the main checkout.
- Release flow: only actions/checkout, rustup and gh are allowed, so there is no
  artifact passing. The Linux job runs `gh release create "$GITHUB_REF_NAME"
  --generate-notes --draft` with the tarball, the Windows job (needs: linux)
  uploads its zip, and a final job downloads both, writes SHA256SUMS, uploads it
  and publishes the draft. If `windows` or `publish` fails transiently, rerun
  only the failed jobs (`gh run rerun <id> --failed`); never rerun `linux` once
  the draft exists. Real defects get new commits and a new version tag.
- Rex on Windows ships `rex.exe` (GUI desktop app) next to `rex.com` (console
  CLI). Shells pick `rex.com` via PATHEXT, but `Command::new("rex")` only tries
  `.exe`, and the GUI process gives `rex-server.exe` a new, visible console
  (issue #2). `RexCli` therefore searches where `Command` would (rw.exe's
  directory, then PATH; the system directories hold no Rex) and runs the
  first Rex directory's `rex.com`. It runs `rex` as before if that directory
  has only `rex.exe`, if it is a relative PATH entry (`.`, `bin`, empty), or
  if there is no Rex. Any non-directory entry counts as present, so Store app
  execution aliases (which `is_file` misses) stop the search. Non-Windows
  platforms always run `rex`.
- The musl target builds without `musl-tools` (verified locally), so the release
  workflow installs no apt packages.

## Known issues
- On Linux, `rw rm --delete-branch` in the worktree's own Rex session may end before
  it deletes the branch, since the session is closed first.
- Two repos with a worktree on the same branch name share a session label; `rw`
  cannot tell their sessions apart (Rex exposes no static cwd per session).
- If a branch's reflog is missing (e.g. `core.logAllRefUpdates=false`) or no
  longer reaches back to its creation, prune keeps a branch at the default tip
  but may list a fresh branch once main has moved on; dirty worktrees are
  still kept. A fast-forward merged branch in
  that state is not listed until main moves past it.
- A worktree with no commits of its own that fast-forwards to the default
  branch (e.g. `git merge main`) has two SHAs in its reflog, so prune lists it
  and `--yes` removes it and closes its session. No work is lost.
- `rw prune` skips any branch whose local ref never moved since creation, so a
  branch checked out from `origin/<branch>` and merged upstream without local
  commits is never listed (fails safe; `rw rm` removes it).
- Windows: CI runs only the unit tests and `tests/windows.rs` there. The other
  integration tests need a POSIX shell for the fake `rex`.

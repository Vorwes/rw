# Changelog

All notable changes to this project are documented here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and the project uses
[Semantic Versioning](https://semver.org/).

## [Unreleased]

### Fixed
- On Windows, `rw rm` and `rw prune --yes` no longer stop halfway when the
  worktree's Rex session is open. Windows cannot delete a folder that a running
  program is in, so `rw` now closes the session once Git has accepted the
  removal, then deletes the folder Git left behind. If another program keeps
  the folder in use, the error names it.
- On Windows, `rw rm` can remove the worktree it is run from, unless the shell
  or another program keeps the folder in use. In the worktree's own Rex session,
  `rw rm` refuses and `rw prune --yes` keeps the worktree, since closing the
  session would end `rw` halfway.

## [0.5.0] - 2026-12-14

### Added
- In a terminal, `rw rm` lists untracked files and asks before discarding
  them when there are no tracked changes. The default is to keep them.

### Fixed
- `rw rm` and `rw prune --yes` no longer forget unrelated missing worktrees
  or close Rex sessions when Git refuses removal.
- `rw ls` shows Git worktree locks, `rw prune` keeps locked worktrees, and
  `rw rm` explains how to unlock them.
- Untracked files count as changes even when Git is configured to hide them.

## [0.4.0] - 2026-12-10

### Added
- `shell` config option in `~/.config/rw/config.toml` and `.rw.toml` to specify
  the shell command opened when no `agent` is configured or `--no-agent` is
  passed (for example `shell = "nu.exe"` on Windows, where `rex new` otherwise
  defaults to PowerShell).

## [0.3.0] - 2026-12-10

### Changed
- `rw new` and `rw open` now open the user's default shell by default instead of
  running `claude`. Set `agent` in `~/.config/rw/config.toml` or `.rw.toml` (or
  pass `--agent`) to launch an agent automatically.

## [0.2.0] - 2026-12-09

### Added
- `rw completions nushell` generates a Nushell completion script.

## [0.1.2] - 2026-12-09

### Added
- `rw` is licensed under the MIT License; the LICENSE file ships in the
  release archives.

### Fixed
- On Windows, `rw` no longer opens a terminal window for each Rex call. It
  ran `rex.exe`, the Rex desktop app, instead of the `rex.com` CLI that shells
  run; it now runs `rex.com`, as shells do.
- `rw prune` lists worktrees whose branch was fast-forward merged into the
  default branch. Previously it skipped them until the default branch moved
  past the branch tip.
- `rw prune` lists a merged branch whose reflog has lost its oldest entries
  (for example after `git gc` expired them). Previously, when the entries left
  all had one commit, it took the branch for one that never moved and never
  listed it.

### Changed
- `rw prune` lists, and `--yes` removes, a worktree whose branch has no
  commits of its own but was fast-forwarded to the default branch (for
  example by `git merge main`), and closes its Rex session.
- A branch with no local commits that was not created by `git branch`,
  `git switch -c` or `git worktree add -b` (for example by a fetch refspec) is
  listed once it is merged and the default branch has moved past it.
  Previously it was never listed.

## [0.1.1] - 2026-12-08

### Changed
- `rw ls` marks the worktree you are in with `*`, shows paths under your home
  directory as `~/…`, lists linked worktrees sorted by branch after the main
  checkout, and hints at `rw new` when there are none.

### Fixed
- A tag with the same name as a branch no longer shadows it. Previously
  `rw prune` could treat an unmerged branch as merged, and remove its worktree,
  when a same-named tag pointed at a commit on the default branch.
- `rw` ignores `GIT_DIR`, `GIT_WORK_TREE` and `GIT_INDEX_FILE` inherited from
  the environment (as in git hooks), which made it act on the wrong repository
  or fail with "not inside a git working tree".

## [0.1.0] - 2026-12-08

### Added
- `rw new <branch> [--base REF] [--agent CMD] [--no-agent]`: create a worktree,
  copy configured files, run setup steps and open a Rex session running the
  agent.
- `rw open <branch>`: open a Rex session for an existing worktree.
- `rw ls`: table of worktrees with status, ahead/behind, last commit age and
  Rex session.
- `rw rm <branch> [--force] [--delete-branch]`: remove a worktree and close its
  Rex session, refusing dirty worktrees without `--force`.
- `rw prune [--yes]`: list, and with `--yes` remove, worktrees merged into the
  default branch.
- `rw completions <shell>`.
- Configuration in `~/.config/rw/config.toml` and `.rw.toml`: agent command,
  worktree directory template, setup steps, files to copy and session
  environment.
- Release binaries for x86_64 Linux (static musl) and Windows.

[Unreleased]: https://github.com/Vorwes/rw/compare/v0.5.0...HEAD
[0.5.0]: https://github.com/Vorwes/rw/compare/v0.4.0...v0.5.0
[0.4.0]: https://github.com/Vorwes/rw/compare/v0.3.0...v0.4.0
[0.3.0]: https://github.com/Vorwes/rw/compare/v0.2.0...v0.3.0
[0.2.0]: https://github.com/Vorwes/rw/compare/v0.1.2...v0.2.0
[0.1.2]: https://github.com/Vorwes/rw/compare/v0.1.1...v0.1.2
[0.1.1]: https://github.com/Vorwes/rw/compare/v0.1.0...v0.1.1
[0.1.0]: https://github.com/Vorwes/rw/releases/tag/v0.1.0

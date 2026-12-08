# Changelog

All notable changes to this project are documented here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and the project uses
[Semantic Versioning](https://semver.org/).

## [Unreleased]

### Added
- `rw` is licensed under the MIT License; the LICENSE file ships in the
  release archives.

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

[Unreleased]: https://github.com/Vorwes/rw/compare/v0.1.1...HEAD
[0.1.1]: https://github.com/Vorwes/rw/compare/v0.1.0...v0.1.1
[0.1.0]: https://github.com/Vorwes/rw/releases/tag/v0.1.0

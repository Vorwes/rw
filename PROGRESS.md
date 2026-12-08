# Progress

## Done
- Crate skeleton: clap command definitions, `rw completions`.
- CI workflow (fmt, clippy, test on ubuntu-latest).

## In progress
- git module (repo discovery, worktree list parsing).

## Next
- rex module (trait + real implementation), config module.
- Commands: new, open, ls, rm, prune; integration tests with a fake `rex`.
- README, release workflow, v0.1.0.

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

## Known issues
- Two repos with a worktree on the same branch name share a session label; `rw`
  cannot tell their sessions apart (Rex exposes no static cwd per session).

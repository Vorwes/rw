# rw

`rw` is a git worktree manager for the Rex terminal multiplexer. One command
creates a worktree for a branch and opens a Rex session in it, labelled with
the branch, running your default shell (or a configured coding agent).

```console
$ rw new fix/login-timeout
Created worktree /src/myapp-worktrees/fix/login-timeout (new branch from HEAD)
Copied .env.example -> .env
Running setup: npm ci
...
Opened Rex session 'fix/login-timeout' running a shell (session:01a2…)
```

## Download

Prebuilt binaries are attached to each release on the
[Releases page](https://github.com/Vorwes/rw/releases):

- `rw-<version>-x86_64-unknown-linux-musl.tar.gz`: static Linux binary
- `rw-<version>-x86_64-pc-windows-msvc.zip`: Windows binary

Each release also has a `SHA256SUMS` file. Windows builds are provided but are
less tested than the Linux build.

```sh
curl -LO https://github.com/Vorwes/rw/releases/download/v0.5.0/rw-0.5.0-x86_64-unknown-linux-musl.tar.gz
tar xzf rw-0.5.0-x86_64-unknown-linux-musl.tar.gz
install -m 755 rw ~/.local/bin/
```

## Install from source

With a Rust toolchain ([rustup](https://rustup.rs)):

```sh
cargo install --git https://github.com/Vorwes/rw
# or, from a clone:
cargo install --path .
```

`rw` shells out to `git` (2.17 or newer) and `rex`, so both must be on your
`PATH`.

## Usage

```sh
rw new <branch> [--base REF] [--agent CMD] [--no-agent]
rw open <branch>
rw ls
rw rm <branch> [--force] [--delete-branch]
rw prune [--yes]
rw completions <shell>
```

`rw` works from the main checkout or from inside any of its worktrees, and
branch names may contain slashes (`feat/x` becomes `<repo>-worktrees/feat/x`).

### `rw new`

Creates a worktree at `<repo>-worktrees/<branch>` (configurable), copies the
configured files into it, runs the setup steps, and opens a Rex session labelled
with the branch, in the worktree, running your default shell (or the configured
agent).

- If the branch exists locally, it is checked out. If only `origin/<branch>`
  exists, a local branch tracking it is created. Otherwise a new branch is made
  from `--base` (default: `HEAD` of the worktree you run `rw` in).
- `--agent CMD` runs `CMD` instead of the shell or configured agent. The
  command is split into words like a shell would (quotes and backslashes work).
- `--no-agent` opens the session with a shell (the configured `shell`, or Rex's
  default shell), overriding any configured agent.
- If a Rex session with that label already exists, it is reused.

```sh
rw new feat/search                     # new branch from HEAD, default shell (or configured agent)
rw new hotfix --base v1.4.2            # new branch from a tag
rw new review/pr-88 --no-agent         # existing branch, plain shell even if agent is configured
rw new spike --agent 'codex --full-auto'
```

### `rw open`

Opens a Rex session (running the configured `agent`, else the configured
`shell`, else Rex's default shell) for a branch that already has a worktree,
unless a session with that label is already open.

```sh
rw open feat/search
```

### `rw ls`

Lists every worktree of the repository:

```console
$ rw ls
  BRANCH       PATH                               STATUS  AHEAD/BEHIND  AGE  SESSION
  main         ~/src/myapp                        clean   +0 -0         2h   no
* feat/search  ~/src/myapp-worktrees/feat/search  dirty   +3 -1         5m   yes
  hotfix       ~/src/myapp-worktrees/hotfix       clean   +1 -12        3d   no
```

`*` marks the worktree you are in. The main checkout comes first, then the
other worktrees sorted by branch. Paths under your home directory start with `~`.

- **STATUS**: `clean`, `dirty` (uncommitted or untracked files) or `missing`
  (the directory was deleted). A `,locked` suffix marks a Git worktree lock.
- **AHEAD/BEHIND**: commits ahead of and behind the default branch, which is
  `origin/HEAD` if set (preferring the local branch of that name), else `main`,
  else `master`.
- **AGE**: time since the last commit.
- **SESSION**: whether a Rex session with the branch's label exists.

### `rw rm`

Removes the worktree for a branch and closes its Rex session.

- If only untracked files remain, `rw rm` lists them in a terminal and asks
  `Discard these files and remove the worktree? [y/N]`. Enter `y` or `yes`
  to delete them. Pressing Enter cancels and leaves the Rex session open.
- Tracked changes (including staged files) still require `--force`. When
  stdin or stderr is not a terminal, any uncommitted changes or untracked
  files require `--force`. This flag discards changes without prompting.
- `--delete-branch` also deletes the branch; an unmerged branch needs `--force`
  as well.
- It never removes the main checkout or a locked worktree, even with `--force`.
  Use `git worktree unlock <path>` to release a lock first.
- If the directory is already gone, only that worktree's registration is
  removed. The Rex session stays open if Git refuses removal.
- On Windows, a folder cannot be deleted while a program is running in it. `rw`
  closes the Rex session and retries for a few seconds; if another program still
  uses the folder, `rw` fails with its path and keeps the branch. Run `rw rm`
  from another terminal, not from the session it would close; `rw` refuses that,
  and `rw prune --yes` keeps such a worktree.

```sh
rw rm feat/search
rw rm spike --force --delete-branch
```

### `rw prune`

Lists worktrees whose branch is merged into the default branch. With `--yes`,
removes them and closes their Rex sessions.

- Locked worktrees and those with uncommitted changes are listed but never
  removed. Untracked files count even if `status.showUntrackedFiles` is `no`.
- A branch whose local ref has never moved since it was created (its reflog
  starts with the creation and holds a single commit) is not considered
  merged, so a freshly created worktree whose agent has not committed yet is
  safe. The same rule also skips a branch you checked out from
  `origin/<branch>` and never committed to locally, even after it is merged;
  remove such worktrees with `rw rm`.
- A branch that moved only by fast-forwarding to the default branch (for
  example `git merge main` in a worktree with no commits of its own) counts as
  merged, and `--yes` removes its worktree and closes its session. Nothing is
  lost, since the branch holds no work of its own.
- If the reflog cannot tell (`core.logAllRefUpdates=false`, old entries
  expired, or the branch was made by other means than `git branch`,
  `git switch -c` or `git worktree add -b`), a branch at the tip of the default
  branch is kept, and one the default branch has moved past is listed.
- Branches themselves are kept; delete them with `git branch -d` if you like.

```sh
rw prune          # show what would be removed
rw prune --yes    # remove it
```

### `rw completions`

Prints a completion script for `bash`, `zsh`, `fish`, `elvish`, `powershell` or
`nushell`:

```sh
rw completions bash > ~/.local/share/bash-completion/completions/rw
rw completions zsh > ~/.zfunc/_rw
rw completions fish > ~/.config/fish/completions/rw.fish
```

In Nushell:

```nu
mkdir ($nu.data-dir | path join "vendor/autoload")
rw completions nushell | save -f ($nu.data-dir | path join "vendor/autoload/rw.nu")
```

## Configuration

`rw` reads `~/.config/rw/config.toml` (or `$XDG_CONFIG_HOME/rw/config.toml`;
on Windows, `%USERPROFILE%\.config\rw\config.toml`), then `.rw.toml` in the
root of the main checkout. Settings in `.rw.toml` override the user config:
`agent`, `shell`, `worktree_dir` and `setup` are replaced, while the `copy` and
`env` tables are merged key by key. Every key is optional.

```toml
# Agent command run in new sessions. Default: "" (open a shell).
# Set it to a command such as "claude" to launch an agent automatically.
agent = "claude"

# Shell command run when no agent is configured or --no-agent is passed.
# Default: "" (Rex's server default shell: $SHELL on Unix, PowerShell on
# Windows). Set this if you use a custom shell (e.g. "nu.exe" on Windows,
# where Rex's CLI does not read the Rex desktop app's startup command setting).
shell = "nu.exe"

# Where worktrees go. Relative paths are relative to the main checkout.
# Default: "{repo}-worktrees/{branch}"
worktree_dir = "{repo}-worktrees/{branch}"

# Commands run in a new worktree, in order, before the session opens.
# A single string or a list. Run with `sh -c` (`cmd /C` on Windows).
setup = ["npm ci", "cp ../shared/config.json ."]

# Files to copy into a new worktree: source (relative to the main checkout)
# = destination (relative to the new worktree). Existing files are not
# overwritten.
[copy]
".env.example" = ".env"
"config/local.toml" = "config/local.toml"

# Environment variables for the Rex session and the setup commands.
[env]
CARGO_TARGET_DIR = "{repo}/target"
```

Placeholders in `worktree_dir` and `env` values:

| Placeholder   | Value                                              |
| ------------- | -------------------------------------------------- |
| `{repo}`      | absolute path of the main checkout                 |
| `{repo_name}` | its directory name                                 |
| `{branch}`    | the branch name (slashes become subdirectories)    |
| `{worktree}`  | absolute path of the worktree (`env` only)         |

Setup commands also get `RW_BRANCH`, `RW_WORKTREE` and `RW_REPO` in their
environment.

Rex stores session environment variables with the session, so do not put
secrets in `env`.

## Limitations

Rex sessions are matched to worktrees by label, which is the branch name. If
two repositories both have a worktree for a branch with the same name, they
share a label: `rw ls` shows a session for both, and `rw rm` or `rw prune --yes`
closes every session with that label.

## Exit codes

`0` on success, `1` on errors (with a message on stderr), `2` on usage errors.

## Development

```sh
cargo fmt --check
cargo clippy -- -D warnings
cargo test
```

The integration tests create temporary git repositories and put a fake `rex`
script on `PATH` that records its arguments, so they do not need Rex installed.
They run on Linux and other Unix systems. On Windows, `cargo test` runs the unit
tests and `tests/windows.rs`.

## License

`rw` is released under the [MIT License](LICENSE).

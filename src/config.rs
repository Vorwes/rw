//! Configuration: `~/.config/rw/config.toml`, overridden by `.rw.toml` in the repo root.

use std::collections::BTreeMap;
use std::path::{Component, Path, PathBuf};

use anyhow::{Context, Result, bail};
use serde::Deserialize;

pub const DEFAULT_AGENT: &str = "";
pub const DEFAULT_SHELL: &str = "";
pub const DEFAULT_WORKTREE_DIR: &str = "{repo}-worktrees/{branch}";
pub const REPO_CONFIG_FILE: &str = ".rw.toml";

/// One config file as written on disk. Every field is optional.
#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct Layer {
    agent: Option<String>,
    shell: Option<String>,
    worktree_dir: Option<String>,
    setup: Option<Steps>,
    #[serde(default)]
    copy: BTreeMap<String, String>,
    #[serde(default)]
    env: BTreeMap<String, String>,
}

/// `setup` may be a single command or a list of commands.
#[derive(Debug, Deserialize)]
#[serde(untagged)]
enum Steps {
    One(String),
    Many(Vec<String>),
}

impl From<Steps> for Vec<String> {
    fn from(steps: Steps) -> Self {
        match steps {
            Steps::One(s) => vec![s],
            Steps::Many(v) => v,
        }
    }
}

/// The effective configuration after merging all layers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Config {
    /// Agent command line, split into words when a session is opened (empty opens a shell).
    pub agent: String,
    /// Shell command line used when no agent runs (empty lets Rex pick its default shell).
    pub shell: String,
    /// Template for a new worktree's path (relative paths are relative to the repo root).
    pub worktree_dir: String,
    /// Shell commands run in a new worktree, in order.
    pub setup: Vec<String>,
    /// Files to copy into a new worktree: source (relative to the repo root) to
    /// destination (relative to the worktree).
    pub copy: BTreeMap<String, String>,
    /// Environment variables for the Rex session and setup commands.
    pub env: BTreeMap<String, String>,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            agent: DEFAULT_AGENT.to_string(),
            shell: DEFAULT_SHELL.to_string(),
            worktree_dir: DEFAULT_WORKTREE_DIR.to_string(),
            setup: Vec::new(),
            copy: BTreeMap::new(),
            env: BTreeMap::new(),
        }
    }
}

impl Config {
    /// Load the user config and the repo's `.rw.toml`, if they exist.
    pub fn load(repo_root: &Path) -> Result<Config> {
        let mut config = Config::default();
        if let Some(path) = user_config_path() {
            config.apply_file(&path)?;
        }
        config.apply_file(&repo_root.join(REPO_CONFIG_FILE))?;
        Ok(config)
    }

    fn apply_file(&mut self, path: &Path) -> Result<()> {
        let text = match std::fs::read_to_string(path) {
            Ok(text) => text,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
            Err(e) => return Err(e).with_context(|| format!("could not read {}", path.display())),
        };
        self.apply_str(&text)
            .with_context(|| format!("invalid config file {}", path.display()))
    }

    /// Merge one layer of TOML over this config. Scalars and `setup` replace;
    /// `copy` and `env` are merged key by key.
    pub fn apply_str(&mut self, text: &str) -> Result<()> {
        let layer: Layer = toml::from_str(text)?;
        if let Some(agent) = layer.agent {
            self.agent = agent;
        }
        if let Some(shell) = layer.shell {
            self.shell = shell;
        }
        if let Some(dir) = layer.worktree_dir {
            if dir.trim().is_empty() {
                bail!("worktree_dir must not be empty");
            }
            self.worktree_dir = dir;
        }
        if let Some(setup) = layer.setup {
            self.setup = setup.into();
        }
        self.copy.extend(layer.copy);
        self.env.extend(layer.env);
        Ok(())
    }

    /// Where the worktree for `branch` goes.
    pub fn worktree_path(&self, repo_root: &Path, branch: &str) -> PathBuf {
        let vars = Vars {
            repo: repo_root,
            branch,
            worktree: None,
        };
        let expanded = PathBuf::from(vars.expand(&self.worktree_dir));
        normalize(&repo_root.join(expanded))
    }

    /// Session environment with placeholders expanded.
    pub fn session_env(
        &self,
        repo_root: &Path,
        branch: &str,
        worktree: &Path,
    ) -> Vec<(String, String)> {
        let vars = Vars {
            repo: repo_root,
            branch,
            worktree: Some(worktree),
        };
        self.env
            .iter()
            .map(|(k, v)| (k.clone(), vars.expand(v)))
            .collect()
    }
}

/// Values for `{repo}`, `{repo_name}`, `{branch}` and `{worktree}` placeholders.
struct Vars<'a> {
    repo: &'a Path,
    branch: &'a str,
    worktree: Option<&'a Path>,
}

impl Vars<'_> {
    /// Replace known placeholders; anything else in braces is left as written.
    fn expand(&self, template: &str) -> String {
        let repo_name = self
            .repo
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let mut out = template
            .replace("{repo_name}", &repo_name)
            .replace("{repo}", &self.repo.to_string_lossy())
            .replace("{branch}", self.branch);
        if let Some(wt) = self.worktree {
            out = out.replace("{worktree}", &wt.to_string_lossy());
        }
        out
    }
}

/// Resolve `.` and `..` components lexically and use the platform's separators.
fn normalize(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for comp in path.components() {
        match comp {
            Component::CurDir => {}
            Component::ParentDir => {
                if !out.pop() {
                    out.push(comp);
                }
            }
            other => out.push(other),
        }
    }
    out
}

fn non_empty_env(name: &str) -> Option<std::ffi::OsString> {
    std::env::var_os(name).filter(|v| !v.is_empty())
}

/// The user's home directory: `HOME`, or `USERPROFILE` on Windows.
pub fn home_dir() -> Option<PathBuf> {
    non_empty_env("HOME")
        .or_else(|| non_empty_env("USERPROFILE"))
        .map(PathBuf::from)
}

/// `$XDG_CONFIG_HOME/rw/config.toml`, else `~/.config/rw/config.toml`.
pub fn user_config_path() -> Option<PathBuf> {
    let base = non_empty_env("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| home_dir().map(|home| home.join(".config")))?;
    Some(base.join("rw").join("config.toml"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults() {
        let c = Config::default();
        assert_eq!(c.agent, "");
        assert_eq!(c.shell, "");
        assert!(c.setup.is_empty());
    }

    #[test]
    fn repo_empty_agent_overrides_user_agent() {
        let mut c = Config::default();
        c.apply_str("agent = \"aider\"\n").unwrap();
        c.apply_str("agent = \"\"\n").unwrap();
        assert_eq!(c.agent, "");
    }

    #[test]
    fn repo_shell_overrides_user_shell() {
        let mut c = Config::default();
        c.apply_str("shell = \"nu.exe\"\n").unwrap();
        assert_eq!(c.shell, "nu.exe");
        c.apply_str("shell = \"fish\"\n").unwrap();
        assert_eq!(c.shell, "fish");
        c.apply_str("shell = \"\"\n").unwrap();
        assert_eq!(c.shell, "");
    }

    #[test]
    fn repo_layer_overrides_user_layer() {
        let mut c = Config::default();
        c.apply_str(
            r#"
            agent = "aider"
            setup = "make deps"
            [copy]
            ".env.example" = ".env"
            [env]
            A = "user"
            B = "user"
            "#,
        )
        .unwrap();
        c.apply_str(
            r#"
            setup = ["npm ci", "npm run build"]
            [env]
            B = "repo"
            "#,
        )
        .unwrap();
        assert_eq!(c.agent, "aider");
        assert_eq!(c.setup, ["npm ci", "npm run build"]);
        assert_eq!(c.copy.get(".env.example").unwrap(), ".env");
        assert_eq!(c.env.get("A").unwrap(), "user");
        assert_eq!(c.env.get("B").unwrap(), "repo");
    }

    #[test]
    fn rejects_unknown_keys_and_bad_types() {
        assert!(Config::default().apply_str("agnet = \"x\"").is_err());
        assert!(Config::default().apply_str("setup = 3").is_err());
        assert!(Config::default().apply_str("worktree_dir = \"\"").is_err());
    }

    #[test]
    fn default_worktree_path_is_sibling_dir() {
        let base = std::env::current_dir().unwrap();
        let root = base.join("proj");
        let path = Config::default().worktree_path(&root, "feat/x");
        assert_eq!(path, base.join("proj-worktrees").join("feat").join("x"));
    }

    #[test]
    fn relative_template_is_relative_to_repo_root() {
        let mut c = Config::default();
        c.apply_str("worktree_dir = \"../wt/{repo_name}/{branch}\"")
            .unwrap();
        let base = std::env::current_dir().unwrap();
        let root = base.join("proj");
        assert_eq!(
            c.worktree_path(&root, "b"),
            base.join("wt").join("proj").join("b")
        );
    }

    #[test]
    fn expands_env_placeholders() {
        let mut c = Config::default();
        c.apply_str("[env]\nT = \"{repo}/target\"\nW = \"{worktree}:{branch}:{other}\"")
            .unwrap();
        let env = c.session_env(Path::new("R"), "b", Path::new("WT"));
        assert_eq!(
            env,
            [
                ("T".to_string(), "R/target".to_string()),
                ("W".to_string(), "WT:b:{other}".to_string())
            ]
        );
    }
}

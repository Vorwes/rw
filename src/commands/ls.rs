//! `rw ls`: a table of worktrees and their state.

use std::collections::HashSet;
use std::path::{MAIN_SEPARATOR, Path};
use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::Result;

use super::{Context, render_table, warn};
use crate::config::home_dir;
use crate::git::{DefaultBranch, Worktree, is_dirty};

pub fn run(ctx: &Context) -> Result<()> {
    let repo = &ctx.repo;
    let mut worktrees = repo.worktrees()?;
    // Keep the main checkout first; sort linked worktrees by branch, then path.
    if worktrees.len() > 1 {
        worktrees[1..].sort_by(|a, b| (&a.branch, &a.path).cmp(&(&b.branch, &b.path)));
    }
    let current = repo.current_root().ok();
    let default = match repo.default_branch() {
        Ok(b) => Some(b),
        Err(err) => {
            warn(&format!("{err:#}"));
            None
        }
    };
    let sessions: Option<HashSet<String>> = match ctx.rex.sessions() {
        Ok(list) => Some(list.into_iter().map(|s| s.label).collect()),
        Err(err) => {
            warn(&format!("could not list Rex sessions: {err:#}"));
            None
        }
    };
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64);

    let mut rows = vec![
        [
            "  BRANCH",
            "PATH",
            "STATUS",
            "AHEAD/BEHIND",
            "AGE",
            "SESSION",
        ]
        .map(String::from),
    ];
    for wt in &worktrees {
        let mut cells = row(ctx, wt, default.as_ref(), sessions.as_ref(), now);
        let here = current.as_deref().is_some_and(|c| same_path(c, &wt.path));
        cells[0] = format!("{} {}", if here { '*' } else { ' ' }, cells[0]);
        rows.push(cells);
    }
    print!("{}", render_table(&rows));
    if worktrees.len() == 1 {
        println!("No linked worktrees yet; create one with `rw new <branch>`.");
    }
    Ok(())
}

fn row(
    ctx: &Context,
    wt: &Worktree,
    default: Option<&DefaultBranch>,
    sessions: Option<&HashSet<String>>,
    now: i64,
) -> [String; 6] {
    let repo = &ctx.repo;
    let branch = match (&wt.branch, &wt.head) {
        (Some(b), _) => b.clone(),
        (None, Some(head)) => format!("({})", short(head)),
        (None, None) => "(none)".to_string(),
    };
    let mut status = if !wt.path.is_dir() {
        "missing".to_string()
    } else {
        match is_dirty(&wt.path) {
            Ok(true) => "dirty".to_string(),
            Ok(false) => "clean".to_string(),
            Err(_) => "?".to_string(),
        }
    };
    if wt.locked {
        status.push_str(",locked");
    }
    let rev = wt.head.clone().unwrap_or_else(|| "HEAD".to_string());
    let ahead_behind = match default {
        Some(default) => match repo.ahead_behind(&default.refname, &rev) {
            Ok((ahead, behind)) => format!("+{ahead} -{behind}"),
            Err(_) => "?".to_string(),
        },
        None => "-".to_string(),
    };
    let age = repo
        .commit_time(&rev)
        .map_or_else(|_| "?".to_string(), |t| format_age(now - t));
    let session = match (sessions, &wt.branch) {
        (None, _) => "?",
        (Some(_), None) => "-",
        (Some(set), Some(b)) if set.contains(b) => "yes",
        (Some(_), Some(_)) => "no",
    };
    [
        branch,
        display_path(&wt.path),
        status,
        ahead_behind,
        age,
        session.to_string(),
    ]
}

fn same_path(a: &Path, b: &Path) -> bool {
    a == b
        || match (a.canonicalize(), b.canonicalize()) {
            (Ok(a), Ok(b)) => a == b,
            _ => false,
        }
}

/// `path` with the home directory shown as `~`.
pub fn display_path(path: &Path) -> String {
    display_path_from(path, home_dir().as_deref())
}

fn display_path_from(path: &Path, home: Option<&Path>) -> String {
    match home.and_then(|home| path.strip_prefix(home).ok()) {
        Some(rest) if rest.as_os_str().is_empty() => "~".to_string(),
        Some(rest) => format!("~{}{}", MAIN_SEPARATOR, rest.display()),
        None => path.display().to_string(),
    }
}

fn short(sha: &str) -> &str {
    sha.get(..7).unwrap_or(sha)
}

/// A compact age such as `45s`, `12m`, `3h`, `5d`, `2w`, `4mo` or `1y`.
pub fn format_age(secs: i64) -> String {
    let secs = secs.max(0);
    let (n, unit) = match secs {
        s if s < 60 => (s, "s"),
        s if s < 3600 => (s / 60, "m"),
        s if s < 86_400 => (s / 3600, "h"),
        s if s < 14 * 86_400 => (s / 86_400, "d"),
        s if s < 60 * 86_400 => (s / (7 * 86_400), "w"),
        s if s < 365 * 86_400 => (s / (30 * 86_400), "mo"),
        s => (s / (365 * 86_400), "y"),
    };
    format!("{n}{unit}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands::render_table;

    #[test]
    fn shortens_paths_under_home() {
        let home = std::env::current_dir().unwrap().join("home");
        let inside = home.join("src").join("proj");
        assert_eq!(
            display_path_from(&inside, Some(&home)),
            format!("~{MAIN_SEPARATOR}src{MAIN_SEPARATOR}proj")
        );
        assert_eq!(display_path_from(&home, Some(&home)), "~");
        let outside = std::env::current_dir().unwrap().join("homework");
        assert_eq!(
            display_path_from(&outside, Some(&home)),
            outside.display().to_string()
        );
        assert_eq!(
            display_path_from(&inside, None),
            inside.display().to_string()
        );
    }

    #[test]
    fn formats_ages() {
        assert_eq!(format_age(-5), "0s");
        assert_eq!(format_age(59), "59s");
        assert_eq!(format_age(60), "1m");
        assert_eq!(format_age(3 * 3600 + 5), "3h");
        assert_eq!(format_age(2 * 86_400), "2d");
        assert_eq!(format_age(15 * 86_400), "2w");
        assert_eq!(format_age(90 * 86_400), "3mo");
        assert_eq!(format_age(800 * 86_400), "2y");
    }

    #[test]
    fn renders_aligned_table() {
        let rows = [
            ["A".to_string(), "BB".to_string(), "C".to_string()],
            ["long".to_string(), "x".to_string(), "".to_string()],
        ];
        assert_eq!(render_table(&rows), "A     BB  C\nlong  x\n");
    }
}

//! `rw ls`: a table of worktrees and their state.

use std::collections::HashSet;
use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::Result;

use super::{Context, warn};
use crate::git::{Worktree, is_dirty};

pub fn run(ctx: &Context) -> Result<()> {
    let repo = &ctx.repo;
    let worktrees = repo.worktrees()?;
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

    let mut rows =
        vec![["BRANCH", "PATH", "STATUS", "AHEAD/BEHIND", "AGE", "SESSION"].map(String::from)];
    for wt in &worktrees {
        rows.push(row(ctx, wt, default.as_deref(), sessions.as_ref(), now));
    }
    print!("{}", render_table(&rows));
    Ok(())
}

fn row(
    ctx: &Context,
    wt: &Worktree,
    default: Option<&str>,
    sessions: Option<&HashSet<String>>,
    now: i64,
) -> [String; 6] {
    let repo = &ctx.repo;
    let branch = match (&wt.branch, &wt.head) {
        (Some(b), _) => b.clone(),
        (None, Some(head)) => format!("({})", short(head)),
        (None, None) => "(none)".to_string(),
    };
    let status = if !wt.path.is_dir() {
        "missing".to_string()
    } else {
        match is_dirty(&wt.path) {
            Ok(true) => "dirty".to_string(),
            Ok(false) => "clean".to_string(),
            Err(_) => "?".to_string(),
        }
    };
    let rev = wt.head.clone().unwrap_or_else(|| "HEAD".to_string());
    let ahead_behind = match default {
        Some(default) => match repo.ahead_behind(default, &rev) {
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
        wt.path.display().to_string(),
        status,
        ahead_behind,
        age,
        session.to_string(),
    ]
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

/// Left-aligned columns separated by two spaces, without trailing spaces.
pub fn render_table<const N: usize>(rows: &[[String; N]]) -> String {
    let mut widths = [0usize; N];
    for row in rows {
        for (w, cell) in widths.iter_mut().zip(row) {
            *w = (*w).max(cell.chars().count());
        }
    }
    let mut out = String::new();
    for row in rows {
        let mut line = String::new();
        for (i, cell) in row.iter().enumerate() {
            if i > 0 {
                line.push_str("  ");
            }
            line.push_str(cell);
            if i + 1 < N {
                line.extend(std::iter::repeat_n(' ', widths[i] - cell.chars().count()));
            }
        }
        out.push_str(line.trim_end());
        out.push('\n');
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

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

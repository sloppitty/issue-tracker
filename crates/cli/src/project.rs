//! Git-based project auto-detection.

use shared::{normalize_repo_url, ProjectDto};
use std::process::Command;

#[derive(Debug, Default, Clone, PartialEq)]
pub struct GitInfo {
    /// Normalized `origin` remote, e.g. `github.com/ops/repo`.
    pub origin: Option<String>,
    /// Basename of the repo's top-level directory.
    pub folder: Option<String>,
}

fn git(args: &[&str]) -> Option<String> {
    let out = Command::new("git").args(args).output().ok()?;
    if !out.status.success() {
        return None;
    }
    let s = String::from_utf8(out.stdout).ok()?.trim().to_string();
    (!s.is_empty()).then_some(s)
}

/// Raw `git remote get-url origin`, if any.
pub fn origin_url() -> Option<String> {
    git(&["remote", "get-url", "origin"])
}

impl GitInfo {
    pub fn detect() -> Self {
        let folder = git(&["rev-parse", "--show-toplevel"])
            .and_then(|p| std::path::Path::new(&p).file_name().map(|f| f.to_string_lossy().into_owned()));
        GitInfo { origin: origin_url().map(|u| normalize_repo_url(&u)).filter(|u| !u.is_empty()), folder }
    }
}

/// Matches by normalized repo URL first, then by folder name == slug.
pub fn match_project<'a>(projects: &'a [ProjectDto], git: &GitInfo) -> Option<&'a ProjectDto> {
    if let Some(origin) = &git.origin {
        if let Some(p) = projects
            .iter()
            .find(|p| !p.repo.is_empty() && normalize_repo_url(&p.repo) == *origin)
        {
            return Some(p);
        }
    }
    let folder = git.folder.as_deref()?.to_ascii_lowercase();
    projects.iter().find(|p| p.slug == folder)
}

pub fn unmatched_error(git: &GitInfo) -> String {
    let what = match (&git.origin, &git.folder) {
        (Some(o), _) => format!("repo {o}"),
        (None, Some(f)) => format!("folder {f}"),
        (None, None) => "this directory (not a git repo)".to_string(),
    };
    format!("no project matches {what}; run `trk init <slug>` or pass -p <slug>")
}

/// Hostname from `hostname`, `$HOSTNAME`, or `/etc/hostname`.
pub fn hostname() -> Option<String> {
    Command::new("hostname")
        .output()
        .ok()
        .filter(|o| o.status.success())
        .and_then(|o| String::from_utf8(o.stdout).ok())
        .or_else(|| std::env::var("HOSTNAME").ok())
        .or_else(|| std::fs::read_to_string("/etc/hostname").ok())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::format::tests::project;

    fn info(origin: Option<&str>, folder: Option<&str>) -> GitInfo {
        GitInfo { origin: origin.map(Into::into), folder: folder.map(Into::into) }
    }

    #[test]
    fn matches_by_repo_then_folder() {
        let projects = vec![
            project("other", ""),
            project("tracker", "git@github.com:ops/issue-tracker.git"),
            project("issue-tracker", "github.com/ops/fork"),
        ];
        let by_repo = match_project(&projects, &info(Some("github.com/ops/issue-tracker"), Some("issue-tracker")));
        assert_eq!(by_repo.unwrap().slug, "tracker");

        let by_folder = match_project(&projects, &info(Some("github.com/x/unknown"), Some("Issue-Tracker")));
        assert_eq!(by_folder.unwrap().slug, "issue-tracker");

        let no_origin = match_project(&projects, &info(None, Some("other")));
        assert_eq!(no_origin.unwrap().slug, "other");

        assert!(match_project(&projects, &info(Some("github.com/x/y"), Some("nope"))).is_none());
        assert!(match_project(&projects, &info(None, None)).is_none());
    }

    #[test]
    fn empty_repo_never_matches_origin() {
        let projects = vec![project("a", "")];
        assert!(match_project(&projects, &info(Some(""), None)).is_none());
    }

    #[test]
    fn unmatched_error_is_one_line() {
        let e = unmatched_error(&info(Some("github.com/x/y"), None));
        assert_eq!(e, "no project matches repo github.com/x/y; run `trk init <slug>` or pass -p <slug>");
        assert!(!unmatched_error(&info(None, None)).contains('\n'));
    }
}

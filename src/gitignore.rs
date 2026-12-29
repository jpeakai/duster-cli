//! Gitignore semantics come from git itself: asking git is exact (nested
//! `.gitignore` files, negations, `.git/info/exclude`, the global
//! excludes file) where a reimplementation would only be close.

use std::collections::HashSet;
use std::path::Path;
use std::process::{Command, Output};

fn git(dir: &Path, args: &[&str]) -> Result<Output, String> {
    Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(args)
        .env("GIT_OPTIONAL_LOCKS", "0")
        .output()
        .map_err(|e| format!("cannot run git (required by --gitignored): {e}"))
}

/// `git version 2.x`, or an error when git cannot be run at all.
pub fn version() -> Result<String, String> {
    let out = Command::new("git")
        .arg("--version")
        .output()
        .map_err(|e| format!("cannot run git (required by --gitignored): {e}"))?;
    if !out.status.success() {
        return Err(format!(
            "git --version failed (required by --gitignored): {}",
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }
    Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
}

/// Every ignored path under `dir`, relative to it. A directory that is
/// ignored as a whole appears once, with a trailing `/`.
pub fn ignored_paths(dir: &Path) -> Result<HashSet<Vec<u8>>, String> {
    let out = git(
        dir,
        &[
            "ls-files",
            "--others",
            "--ignored",
            "--exclude-standard",
            "--directory",
            "-z",
        ],
    )?;
    if !out.status.success() {
        return Err(format!(
            "{}: git ls-files failed: {}",
            dir.display(),
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }
    Ok(out
        .stdout
        .split(|b| *b == 0)
        .filter(|p| !p.is_empty())
        .map(|p| p.to_vec())
        .collect())
}

/// Ignored paths under a directory, and whether the directory itself is ignored.
pub type Enclosing = (HashSet<Vec<u8>>, bool);

/// For a scan root that is not itself a repository root: if it sits
/// inside a work tree, returns its ignored paths and whether the root
/// itself is ignored. `None` when no repository encloses it.
pub fn enclosing(dir: &Path) -> Result<Option<Enclosing>, String> {
    let inside = git(dir, &["rev-parse", "--is-inside-work-tree"])?;
    if !inside.status.success() || String::from_utf8_lossy(&inside.stdout).trim() != "true" {
        return Ok(None);
    }
    let root_ignored = git(dir, &["check-ignore", "-q", "."])?.status.code() == Some(0);
    Ok(Some((ignored_paths(dir)?, root_ignored)))
}

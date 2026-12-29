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
        .map(<[u8]>::to_vec)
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
    if root_ignored {
        // Everything below an ignored directory is ignored, so there is
        // nothing to list; git also refuses `ls-files` from inside one
        // ("directory entry not superset of prefix").
        return Ok(Some((HashSet::new(), true)));
    }
    Ok(Some((ignored_paths(dir)?, false)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil;

    #[test]
    fn git_reports_a_version() {
        assert!(version().unwrap().starts_with("git version "));
    }

    #[test]
    fn ignored_paths_collapse_whole_directories() {
        let root = testutil::fixture("gitignore-paths");
        let set = ignored_paths(&root).unwrap();
        assert!(set.contains(b"node_modules/".as_slice()), "{set:?}");
        assert!(set.contains(b"debug.log".as_slice()), "{set:?}");
        assert!(!set.contains(b"src/".as_slice()), "{set:?}");
        // The nested repository answers for itself.
        assert!(!set.contains(b"nested/build/".as_slice()), "{set:?}");
        let nested = ignored_paths(&root.join("nested")).unwrap();
        assert!(nested.contains(b"build/".as_slice()), "{nested:?}");
    }

    #[test]
    fn ignored_paths_fails_outside_a_repository() {
        let err = ignored_paths(Path::new("/")).unwrap_err();
        assert!(err.contains("git ls-files failed"), "{err}");
    }

    #[test]
    fn enclosing_distinguishes_ignored_roots() {
        let root = testutil::fixture("gitignore-enclosing");
        let (set, ignored) = enclosing(&root.join("src")).unwrap().unwrap();
        assert!(!ignored);
        assert!(set.is_empty(), "{set:?}");
        // Inside an ignored directory, at any depth: ignored, nothing listed.
        for sub in ["node_modules", "node_modules/a"] {
            let (set, ignored) = enclosing(&root.join(sub)).unwrap().unwrap();
            assert!(ignored, "{sub}");
            assert!(set.is_empty(), "{sub}: {set:?}");
        }
        assert!(enclosing(Path::new("/")).unwrap().is_none());
    }
}

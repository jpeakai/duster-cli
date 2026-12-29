//! Shared fixture for unit tests: a real directory tree under the
//! project's `tmp/`, with nested git repositories.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

/// Builds, under `tmp/test-fixtures/unit-<name>`:
///
/// ```text
/// .git/                     (repository root)
/// .gitignore                node_modules/ and *.log        20 bytes
/// src/main.rs               100 bytes
/// debug.log                 500 bytes, ignored
/// node_modules/a/x.js       1000 bytes, ignored
/// node_modules/b/y.js       2000 bytes, ignored
/// many/f0 .. f49            50 files of 10 bytes
/// nested/.git/              (a second repository)
/// nested/.gitignore         build/                         7 bytes
/// nested/build/out.bin      4000 bytes, ignored
/// nested/keep.txt           300 bytes
/// ```
///
/// The root must be a repository itself: the project ignores `tmp/`, and
/// everything below an ignored directory is ignored.
pub fn fixture(name: &str) -> PathBuf {
    let root = scratch(name);
    write(&root, ".gitignore", b"node_modules/\n*.log\n");
    fill(&root, "src/main.rs", 100);
    fill(&root, "debug.log", 500);
    fill(&root, "node_modules/a/x.js", 1000);
    fill(&root, "node_modules/b/y.js", 2000);
    for i in 0..50 {
        fill(&root, &format!("many/f{i}"), 10);
    }
    write(&root, "nested/.gitignore", b"build/\n");
    fill(&root, "nested/build/out.bin", 4000);
    fill(&root, "nested/keep.txt", 300);
    git_init(&root);
    git_init(&root.join("nested"));
    root
}

/// An empty directory under `tmp/test-fixtures/unit-<name>`.
pub fn scratch(name: &str) -> PathBuf {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tmp/test-fixtures")
        .join(format!("unit-{name}"));
    if root.exists() {
        fs::remove_dir_all(&root).unwrap();
    }
    fs::create_dir_all(&root).unwrap();
    root
}

pub fn write(root: &Path, rel: &str, bytes: &[u8]) {
    let path = root.join(rel);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, bytes).unwrap();
}

pub fn fill(root: &Path, rel: &str, len: usize) {
    write(root, rel, &vec![b'x'; len]);
}

pub fn git_init(dir: &Path) {
    let status = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(["init", "-q"])
        .status()
        .unwrap();
    assert!(status.success(), "git init failed in {}", dir.display());
}

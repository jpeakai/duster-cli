//! Scan benchmark: `make bench`.
//!
//! A plain `fn main` (`harness = false`), so it runs on stable Rust with
//! no benchmarking crate. It generates a tree under the project's `tmp/`,
//! then times the optimised binary over it in each scan mode.
//!
//! Numbers are wall-clock and specific to this machine and filesystem.
//! Compare runs on the same machine, before and after a change.

#![expect(
    clippy::print_stdout,
    reason = "a benchmark report is read at a terminal, never piped into a reader that leaves early"
)]

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

const BIN: &str = env!("CARGO_BIN_EXE_duster");
const REPOS: usize = 40;
const DIRS_PER_REPO: usize = 25;
const FILES_PER_DIR: usize = 40;
const RUNS: usize = 15;

fn git_init(dir: &Path) {
    let status = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(["init", "-q"])
        .status()
        .expect("run git init");
    assert!(status.success(), "git init failed in {}", dir.display());
}

/// `REPOS` git repositories, each with tracked-looking source directories
/// and an ignored `node_modules/` of the same shape: 80,000 files in all.
///
/// The root is a repository too. The project ignores `tmp/`, and anything
/// below an ignored directory is simply ignored; a `.git` at the root
/// gives the fixture its own rules, so each nested repository is consulted.
fn build_fixture() -> PathBuf {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tmp/bench-fixture");
    if root.join(".complete-v2").exists() {
        return root;
    }
    if root.exists() {
        fs::remove_dir_all(&root).expect("clear a half-built fixture");
    }
    for repo in 0..REPOS {
        let repo_dir = root.join(format!("repo-{repo:02}"));
        for top in ["src", "node_modules"] {
            for dir in 0..DIRS_PER_REPO {
                let leaf = repo_dir.join(top).join(format!("dir-{dir:02}"));
                fs::create_dir_all(&leaf).expect("create fixture directory");
                for file in 0..FILES_PER_DIR {
                    fs::write(leaf.join(format!("file-{file:02}")), [b'x'; 64])
                        .expect("write fixture file");
                }
            }
        }
        fs::write(repo_dir.join(".gitignore"), "node_modules/\n").expect("write .gitignore");
        git_init(&repo_dir);
    }
    git_init(&root);
    fs::write(root.join(".complete-v2"), "").expect("mark fixture complete");
    root
}

fn time_scan(root: &Path, args: &[&str]) -> Duration {
    let start = Instant::now();
    let status = Command::new(BIN)
        .args(args)
        .arg(root)
        .stdout(Stdio::null())
        .status()
        .expect("run duster");
    let elapsed = start.elapsed();
    assert!(status.success(), "duster {args:?} failed");
    elapsed
}

fn main() {
    let root = build_fixture();
    let cases: [(&str, &[&str]); 5] = [
        ("tree, everything", &[]),
        ("flat, by file count", &["--flat", "--sort", "count"]),
        ("gitignored only, flat", &["--gitignored", "only", "--flat"]),
        ("gitignored exclude", &["--gitignored", "exclude"]),
        ("json, depth 3", &["--json", "--depth", "3"]),
    ];
    println!(
        "{} files in {} repositories, {RUNS} runs each",
        REPOS * 2 * DIRS_PER_REPO * FILES_PER_DIR + REPOS,
        REPOS
    );
    println!("{:<24} {:>10} {:>10}", "CASE", "MEDIAN", "FASTEST");
    for (name, args) in cases {
        time_scan(&root, args); // warm the filesystem cache
        let mut runs: Vec<Duration> = (0..RUNS).map(|_| time_scan(&root, args)).collect();
        runs.sort();
        println!(
            "{name:<24} {:>8.1}ms {:>8.1}ms",
            runs[RUNS / 2].as_secs_f64() * 1000.0,
            runs[0].as_secs_f64() * 1000.0
        );
    }
}

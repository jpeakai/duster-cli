//! End-to-end tests: build a fixture tree under the project's `tmp/`,
//! run the real binary against it, and assert on its JSON.
//!
//! `--apparent` makes sizes exact (file lengths), so assertions do not
//! depend on the filesystem's block size.

use serde_json::{Value, json};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const BIN: &str = env!("CARGO_BIN_EXE_duster");

struct Fixture {
    root: PathBuf,
}

impl Fixture {
    /// Lays out:
    ///
    /// ```text
    /// .git/                     (repository root)
    /// .gitignore                node_modules/ and *.log
    /// src/main.rs               100 bytes
    /// debug.log                 500 bytes, ignored
    /// node_modules/a/x.js       1000 bytes, ignored
    /// node_modules/b/y.js       2000 bytes, ignored
    /// many/f0 .. f49            50 files of 10 bytes
    /// nested/.git/              (a second repository)
    /// nested/.gitignore         build/
    /// nested/build/out.bin      4000 bytes, ignored
    /// nested/keep.txt           300 bytes
    /// ```
    fn new(name: &str) -> Fixture {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tmp")
            .join("test-fixtures")
            .join(name);
        if root.exists() {
            fs::remove_dir_all(&root).unwrap();
        }
        let f = Fixture { root };
        f.write(".gitignore", b"node_modules/\n*.log\n");
        f.fill("src/main.rs", 100);
        f.fill("debug.log", 500);
        f.fill("node_modules/a/x.js", 1000);
        f.fill("node_modules/b/y.js", 2000);
        for i in 0..50 {
            f.fill(&format!("many/f{i}"), 10);
        }
        f.write("nested/.gitignore", b"build/\n");
        f.fill("nested/build/out.bin", 4000);
        f.fill("nested/keep.txt", 300);
        Fixture::git(&f.root);
        Fixture::git(&f.root.join("nested"));
        f
    }

    fn write(&self, rel: &str, bytes: &[u8]) {
        let path = self.root.join(rel);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, bytes).unwrap();
    }

    fn fill(&self, rel: &str, len: usize) {
        self.write(rel, &vec![b'x'; len]);
    }

    fn git(dir: &Path) {
        let ok = hermetic(Command::new("git").arg("-C").arg(dir).args(["init", "-q"]))
            .status()
            .unwrap()
            .success();
        assert!(ok, "git init failed in {}", dir.display());
    }

    fn duster(&self, args: &[&str]) -> Output {
        hermetic(
            Command::new(BIN)
                .args(args)
                .arg(&self.root)
                .env("DUSTER_HOME", self.root.join("cfg")),
        )
        .output()
        .unwrap()
    }

    fn json(&self, args: &[&str]) -> String {
        let out = self.duster(args);
        assert!(
            out.status.success(),
            "duster {args:?} failed: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        String::from_utf8(out.stdout).unwrap()
    }
}

/// Keeps the developer's own git config (global excludes) out of the test.
fn hermetic(command: &mut Command) -> &mut Command {
    command
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
}

fn parse(out: &str) -> Value {
    serde_json::from_str(out).unwrap_or_else(|e| panic!("not JSON ({e}): {out}"))
}

fn rows(report: &Value) -> &Vec<Value> {
    report["rows"].as_array().unwrap()
}

/// Where the row for `path` sits in display order.
fn position(report: &Value, path: &str) -> Option<usize> {
    rows(report).iter().position(|row| row["path"] == path)
}

/// True when a row with exactly these fields exists (other fields are free).
fn has_row(report: &Value, path: &str, kind: &str, bytes: u64, files: u64) -> bool {
    rows(report).iter().any(|row| {
        row["path"] == path && row["kind"] == kind && row["bytes"] == bytes && row["files"] == files
    })
}

fn totals(report: &Value) -> (u64, u64) {
    (
        report["total_bytes"].as_u64().unwrap(),
        report["total_files"].as_u64().unwrap(),
    )
}

#[test]
fn include_counts_everything() {
    let f = Fixture::new("include");
    let out = parse(&f.json(&["--apparent", "--json", "--exclude", ".git", "-d", "2"]));
    let gitignores = 20 + 7;
    let total = 100 + 500 + 3000 + 500 + 4000 + 300 + gitignores;
    assert_eq!(totals(&out), (total, 58), "{out}");
    assert!(has_row(&out, "nested/", "dir", 4307, 3), "{out}");
    assert!(has_row(&out, "nested/build/", "dir", 4000, 1), "{out}");
    assert!(has_row(&out, "node_modules/", "dir", 3000, 2), "{out}");
    assert!(has_row(&out, "debug.log", "file", 500, 1), "{out}");
    // Biggest first.
    assert!(position(&out, "nested/").unwrap() < position(&out, "node_modules/").unwrap());
}

#[test]
fn only_finds_gitignored_across_nested_repositories() {
    let f = Fixture::new("only");
    let out = parse(&f.json(&["--gitignored", "only", "--flat", "--apparent", "--json"]));
    assert_eq!(totals(&out), (7500, 4), "{out}");
    let build = json!({
        "path": "nested/build/", "kind": "dir", "bytes": 4000, "files": 1,
        "depth": 2, "gitignored": true
    });
    let modules = json!({
        "path": "node_modules/", "kind": "dir", "bytes": 3000, "files": 2,
        "depth": 1, "gitignored": true
    });
    // debug.log is an ignored file in a directory that is not itself ignored.
    let loose = json!({
        "path": ".", "kind": "dir", "bytes": 500, "files": 1,
        "depth": 0, "gitignored": false
    });
    let at = |expected: &Value| {
        rows(&out)
            .iter()
            .position(|row| row == expected)
            .unwrap_or_else(|| panic!("missing {expected} in {out}"))
    };
    assert!(at(&build) < at(&modules));
    assert!(at(&modules) < at(&loose));
    // A collapsed directory's children are not listed separately.
    assert!(position(&out, "node_modules/a/").is_none(), "{out}");
}

#[test]
fn exclude_drops_gitignored() {
    let f = Fixture::new("exclude");
    let text = f.json(&["-g", "exclude", "--apparent", "--json", "-e", ".git"]);
    let out = parse(&text);
    assert_eq!(totals(&out), (927, 54), "{out}");
    assert!(!text.contains("node_modules"), "{out}");
    assert!(!text.contains("debug.log"), "{out}");
    assert!(has_row(&out, "nested/", "dir", 307, 2), "{out}");
}

#[test]
fn sort_by_count_surfaces_many_small_files() {
    let f = Fixture::new("count");
    let args = ["--apparent", "--json", "-e", ".git", "--sort"];
    let by_count = parse(&f.json(&[&args[..], &["count"]].concat()));
    let by_size = parse(&f.json(&[&args[..], &["size"]].concat()));
    assert!(has_row(&by_count, "many/", "dir", 500, 50), "{by_count}");
    assert!(has_row(&by_size, "nested/", "dir", 4307, 3), "{by_size}");
    assert!(position(&by_count, "many/").unwrap() < position(&by_count, "nested/").unwrap());
    assert!(position(&by_size, "nested/").unwrap() < position(&by_size, "many/").unwrap());
}

#[test]
fn top_and_min_size_trim_rows() {
    let f = Fixture::new("trim");
    let out = parse(&f.json(&["--apparent", "--json", "-e", ".git", "--top", "2"]));
    let dirs = rows(&out).iter().filter(|row| row["kind"] == "dir").count();
    assert_eq!(dirs, 3, "{out}"); // root + 2
    let more = rows(&out).iter().find(|row| row["kind"] == "more").unwrap();
    assert_eq!(more["bytes"], 1120, "{out}");
    assert_eq!(more["files"], 53, "{out}");
    assert_eq!(more["hidden"], 4, "{out}");
    let out = parse(&f.json(&["--apparent", "--json", "-e", ".git", "--min-size", "1K"]));
    assert!(position(&out, "nested/").is_some(), "{out}");
    assert!(position(&out, "node_modules/").is_some(), "{out}");
    assert!(position(&out, "many/").is_none(), "{out}");
    assert!(position(&out, "debug.log").is_none(), "{out}");
}

#[test]
fn scanning_inside_a_repository_uses_its_ignores() {
    let f = Fixture::new("inside");
    // The ignored directory itself, a directory below it, and a
    // non-ignored directory that holds nothing ignored.
    for (sub, mode, bytes, files) in [
        ("node_modules", "only", 3000, 2),
        ("node_modules/a", "only", 1000, 1),
        ("node_modules/a", "exclude", 0, 0),
        ("src", "only", 0, 0),
        ("src", "exclude", 100, 1),
    ] {
        let out = hermetic(
            Command::new(BIN)
                .args(["-g", mode, "--apparent", "--json"])
                .arg(f.root.join(sub)),
        )
        .output()
        .unwrap();
        let text = String::from_utf8(out.stdout).unwrap();
        assert!(
            out.status.success(),
            "{sub} {mode}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        assert_eq!(
            totals(&parse(&text)),
            (bytes, files),
            "{sub} {mode}: {text}"
        );
    }
}

#[test]
fn presets_save_list_and_replay() {
    let f = Fixture::new("presets");
    let flags = [
        "--gitignored",
        "only",
        "--flat",
        "--apparent",
        "--json",
        "-e",
        "*.tmp",
    ];
    let saved = f.json(&[&flags[..], &["--save-preset", "cruft"]].concat());
    let replayed = f.json(&["--preset", "cruft"]);
    assert_eq!(saved, replayed);

    let file = fs::read_to_string(f.root.join("cfg/presets/cruft.yaml")).unwrap();
    assert!(file.contains("gitignored: only\n"), "{file}");
    assert!(file.contains("exclude:\n  - \"*.tmp\"\n"), "{file}");

    // A flag beside --preset overrides the preset.
    let overridden = f.json(&["--preset", "cruft", "--gitignored", "exclude"]);
    assert_eq!(parse(&overridden)["gitignored"], "exclude", "{overridden}");

    let list = hermetic(
        Command::new(BIN)
            .arg("presets")
            .env("DUSTER_HOME", f.root.join("cfg")),
    )
    .output()
    .unwrap();
    assert!(list.status.success());
    assert!(String::from_utf8_lossy(&list.stdout).contains("cruft"));

    // A broken preset is an error, never a silent fallback to defaults.
    f.write("cfg/presets/broken.yaml", b"version: 1\ncolour: red\n");
    let bad = f.duster(&["--preset", "broken"]);
    assert_eq!(bad.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&bad.stderr).contains("colour"));
}

#[test]
fn unreadable_directories_are_reported_and_exit_1() {
    use std::os::unix::fs::PermissionsExt;
    let f = Fixture::new("unreadable");
    let locked = f.root.join("many");
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o000)).unwrap();
    let out = f.duster(&["--apparent", "--json", "-e", ".git"]);
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o755)).unwrap();
    assert_eq!(out.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&out.stderr).contains("many"));
    assert_eq!(parse(&String::from_utf8_lossy(&out.stdout))["errors"], 1);
}

#[test]
fn usage_errors_exit_2() {
    let out = Command::new(BIN).arg("--no-such-flag").output().unwrap();
    assert_eq!(out.status.code(), Some(2));
    let out = Command::new(BIN).arg("/no/such/dir").output().unwrap();
    assert_eq!(out.status.code(), Some(1));
    let out = Command::new(BIN).arg("--help").output().unwrap();
    assert!(out.status.success());
    assert!(String::from_utf8_lossy(&out.stdout).contains("--gitignored"));
}

#[test]
fn shipped_example_presets_are_valid() {
    let f = Fixture::new("examples");
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/presets");
    let mut seen = 0;
    for entry in fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        f.json(&["--json", "--preset", path.to_str().unwrap()]);
        seen += 1;
    }
    assert_eq!(seen, 3);
}

#[test]
fn a_closed_pipe_ends_quietly() {
    use std::io::Read;
    use std::process::Stdio;
    let f = Fixture::new("pipe");
    // Enough rows to overflow the pipe buffer once the reader has gone.
    for i in 0..4000 {
        f.fill(
            &format!("wide/some-quite-long-file-name-to-fill-the-pipe-{i}"),
            1,
        );
    }
    let mut child = Command::new(BIN)
        .args(["-d", "2", "-n", "5000"])
        .arg(&f.root)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut first = [0u8; 16];
    child.stdout.take().unwrap().read_exact(&mut first).unwrap();
    let out = child.wait_with_output().unwrap();
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(!stderr.contains("panicked"), "{stderr}");
    // A graceful end: an ordinary exit 0, not a signal and not an error.
    assert_eq!(out.status.code(), Some(0), "{stderr}");
    assert_eq!(stderr, "");
}

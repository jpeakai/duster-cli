//! End-to-end tests: build a fixture tree under the project's `tmp/`,
//! run the real binary against it, and assert on its JSON.
//!
//! `--apparent` makes sizes exact (file lengths), so assertions do not
//! depend on the filesystem's block size.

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

fn row(path: &str, kind: &str, bytes: u64, files: u64) -> String {
    format!("{{\"path\":\"{path}\",\"kind\":\"{kind}\",\"bytes\":{bytes},\"files\":{files},")
}

#[test]
fn include_counts_everything() {
    let f = Fixture::new("include");
    let out = f.json(&["--apparent", "--json", "--exclude", ".git", "-d", "2"]);
    let gitignores = 20 + 7;
    let total = 100 + 500 + 3000 + 500 + 4000 + 300 + gitignores;
    assert!(
        out.contains(&format!("\"total_bytes\":{total},\"total_files\":58,")),
        "{out}"
    );
    assert!(out.contains(&row("nested/", "dir", 4307, 3)), "{out}");
    assert!(out.contains(&row("nested/build/", "dir", 4000, 1)), "{out}");
    assert!(out.contains(&row("node_modules/", "dir", 3000, 2)), "{out}");
    assert!(out.contains(&row("debug.log", "file", 500, 1)), "{out}");
    // Biggest first.
    assert!(out.find("nested/").unwrap() < out.find("node_modules/").unwrap());
}

#[test]
fn only_finds_gitignored_across_nested_repositories() {
    let f = Fixture::new("only");
    let out = f.json(&["--gitignored", "only", "--flat", "--apparent", "--json"]);
    assert!(
        out.contains("\"total_bytes\":7500,\"total_files\":4,"),
        "{out}"
    );
    let build = format!(
        "{}\"depth\":2,\"gitignored\":true}}",
        row("nested/build/", "dir", 4000, 1)
    );
    let modules = format!(
        "{}\"depth\":1,\"gitignored\":true}}",
        row("node_modules/", "dir", 3000, 2)
    );
    // debug.log is an ignored file in a directory that is not itself ignored.
    let loose = format!(
        "{}\"depth\":0,\"gitignored\":false}}",
        row(".", "dir", 500, 1)
    );
    for expected in [&build, &modules, &loose] {
        assert!(
            out.contains(expected.as_str()),
            "missing {expected} in {out}"
        );
    }
    assert!(out.find(&build).unwrap() < out.find(&modules).unwrap());
    assert!(out.find(&modules).unwrap() < out.find(&loose).unwrap());
    // A collapsed directory's children are not listed separately.
    assert!(!out.contains("node_modules/a/"), "{out}");
}

#[test]
fn exclude_drops_gitignored() {
    let f = Fixture::new("exclude");
    let out = f.json(&["-g", "exclude", "--apparent", "--json", "-e", ".git"]);
    assert!(
        out.contains("\"total_bytes\":927,\"total_files\":54,"),
        "{out}"
    );
    assert!(!out.contains("node_modules"), "{out}");
    assert!(!out.contains("debug.log"), "{out}");
    assert!(out.contains(&row("nested/", "dir", 307, 2)), "{out}");
}

#[test]
fn sort_by_count_surfaces_many_small_files() {
    let f = Fixture::new("count");
    let args = ["--apparent", "--json", "-e", ".git", "--sort"];
    let by_count = f.json(&[&args[..], &["count"]].concat());
    let by_size = f.json(&[&args[..], &["size"]].concat());
    let many = row("many/", "dir", 500, 50);
    let nested = row("nested/", "dir", 4307, 3);
    assert!(by_count.find(&many).unwrap() < by_count.find(&nested).unwrap());
    assert!(by_size.find(&nested).unwrap() < by_size.find(&many).unwrap());
}

#[test]
fn top_and_min_size_trim_rows() {
    let f = Fixture::new("trim");
    let out = f.json(&["--apparent", "--json", "-e", ".git", "--top", "2"]);
    assert_eq!(out.matches("\"kind\":\"dir\"").count(), 3, "{out}"); // root + 2
    assert!(
        out.contains("\"kind\":\"more\",\"bytes\":1120,\"files\":53,"),
        "{out}"
    );
    assert!(out.contains("\"hidden\":4}"), "{out}");
    let out = f.json(&["--apparent", "--json", "-e", ".git", "--min-size", "1K"]);
    assert!(
        out.contains("nested/") && out.contains("node_modules/"),
        "{out}"
    );
    assert!(
        !out.contains("many/") && !out.contains("debug.log"),
        "{out}"
    );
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
        let expected = format!("\"total_bytes\":{bytes},\"total_files\":{files},");
        assert!(text.contains(&expected), "{sub} {mode}: {text}");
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
    assert!(
        overridden.contains("\"gitignored\":\"exclude\""),
        "{overridden}"
    );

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
    assert!(String::from_utf8_lossy(&out.stdout).contains("\"errors\":1,"));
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
}

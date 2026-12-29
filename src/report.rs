//! Turning a finished scan into ranked rows, as text or JSON.

use crate::options::{GitMode, Options, Sort};
use crate::scan::Scan;
use crate::size;
use serde_json::{Value, json};
use std::fmt::Write as _;

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Dir,
    File,
    /// Stands in for the rows `--top` cut from one directory.
    More,
}

struct Row {
    depth: usize,
    /// Path below the scan root (`.` for the root itself).
    path: String,
    /// What the text view prints: the leaf name in a tree, `path` when flat.
    label: String,
    kind: Kind,
    bytes: u64,
    files: u64,
    ignored: bool,
    /// For `Kind::More`: how many rows were cut.
    hidden: u64,
    node: Option<usize>,
}

fn rank(opts: &Options, rows: &mut [Row]) {
    rows.sort_by(|a, b| {
        let by_size = b.bytes.cmp(&a.bytes);
        let by_count = b.files.cmp(&a.files);
        match opts.sort {
            Sort::Size => by_size.then(by_count),
            Sort::Count => by_count.then(by_size),
        }
        .then_with(|| a.path.cmp(&b.path))
    });
}

fn visible(opts: &Options, row: &Row) -> bool {
    (row.bytes > 0 || row.files > 0) && row.bytes >= opts.min_size && row.files >= opts.min_files
}

fn tree_rows(scan: &Scan, opts: &Options) -> Vec<Row> {
    let mut children: Vec<Vec<usize>> = vec![Vec::new(); scan.nodes.len()];
    for (i, n) in scan.nodes.iter().enumerate() {
        if let Some(p) = n.parent
            && n.depth <= opts.depth
        {
            children[p].push(i);
        }
    }
    let root = &scan.nodes[0];
    let mut rows = vec![Row {
        depth: 0,
        path: ".".into(),
        label: root.name.clone(),
        kind: Kind::Dir,
        bytes: root.total_bytes,
        files: root.total_files,
        ignored: root.ignored_root,
        hidden: 0,
        node: Some(0),
    }];
    descend(scan, opts, &children, 0, "", &mut rows);
    rows
}

fn descend(
    scan: &Scan,
    opts: &Options,
    children: &[Vec<usize>],
    node: usize,
    prefix: &str,
    rows: &mut Vec<Row>,
) {
    let parent = &scan.nodes[node];
    if parent.depth >= opts.depth {
        return;
    }
    let depth = parent.depth + 1;
    let mut level: Vec<Row> = Vec::new();
    for &c in &children[node] {
        let n = &scan.nodes[c];
        level.push(Row {
            depth,
            path: format!("{prefix}{}/", n.name),
            label: format!("{}/", n.name),
            kind: Kind::Dir,
            bytes: n.total_bytes,
            files: n.total_files,
            ignored: n.ignored_root,
            hidden: 0,
            node: Some(c),
        });
    }
    for f in &parent.files {
        level.push(Row {
            depth,
            path: format!("{prefix}{}", f.name),
            label: f.name.clone(),
            kind: Kind::File,
            bytes: f.bytes,
            files: 1,
            ignored: f.ignored && !parent.in_ignored,
            hidden: 0,
            node: None,
        });
    }
    // Everything this directory holds, whether or not a row survives for
    // it: the scan keeps only the largest files, and --min-size, --min-files
    // and --top all drop rows. The remainder row accounts for the rest, so
    // a level's rows always add up to its parent.
    let entries = parent.direct_files
        + children[node]
            .iter()
            .filter(|&&c| scan.nodes[c].total_bytes > 0 || scan.nodes[c].total_files > 0)
            .count() as u64;
    level.retain(|r| visible(opts, r));
    rank(opts, &mut level);
    level.truncate(opts.top);
    let hidden = entries.saturating_sub(level.len() as u64);
    let shown_bytes: u64 = level.iter().map(|r| r.bytes).sum();
    let shown_files: u64 = level.iter().map(|r| r.files).sum();
    for row in level {
        let next = row.node;
        let path = row.path.clone();
        rows.push(row);
        if let Some(c) = next {
            descend(scan, opts, children, c, &path, rows);
        }
    }
    if hidden > 0 {
        rows.push(Row {
            depth,
            path: if prefix.is_empty() {
                ".".into()
            } else {
                prefix.to_string()
            },
            label: format!("... {} more", size::commas(hidden)),
            kind: Kind::More,
            bytes: (parent.total_bytes - parent.own_bytes).saturating_sub(shown_bytes),
            files: parent.total_files.saturating_sub(shown_files),
            ignored: false,
            hidden,
            node: None,
        });
    }
}

fn rel_path(scan: &Scan, mut index: usize) -> String {
    let mut parts = Vec::new();
    while let Some(parent) = scan.nodes[index].parent {
        parts.push(scan.nodes[index].name.as_str());
        index = parent;
    }
    if parts.is_empty() {
        return ".".into();
    }
    parts.reverse();
    format!("{}/", parts.join("/"))
}

/// One row per directory, carrying only its own direct contents, so a
/// parent never outranks its children just by containing them. A wholly
/// gitignored directory is one row carrying its entire subtree.
fn flat_rows(scan: &Scan, opts: &Options) -> Vec<Row> {
    let mut rows: Vec<Row> = Vec::new();
    for (i, n) in scan.nodes.iter().enumerate() {
        let (bytes, files) = if n.ignored_root {
            (n.total_bytes, n.total_files)
        } else if n.in_ignored {
            continue;
        } else {
            (n.direct_bytes, n.direct_files)
        };
        let row = Row {
            depth: n.depth,
            path: String::new(),
            label: String::new(),
            kind: Kind::Dir,
            bytes,
            files,
            ignored: n.ignored_root,
            hidden: 0,
            node: Some(i),
        };
        if visible(opts, &row) {
            rows.push(row);
        }
    }
    // Rank before building paths: only the survivors need one.
    rows.sort_by(|a, b| {
        let by_size = b.bytes.cmp(&a.bytes);
        let by_count = b.files.cmp(&a.files);
        match opts.sort {
            Sort::Size => by_size.then(by_count),
            Sort::Count => by_count.then(by_size),
        }
        .then(a.node.cmp(&b.node))
    });
    rows.truncate(opts.top);
    for row in &mut rows {
        row.path = rel_path(scan, row.node.unwrap());
        row.label = row.path.clone();
    }
    rank(opts, &mut rows);
    rows
}

/// The report for a finished scan, as a text table or as JSON.
pub fn render(scan: &Scan, opts: &Options) -> String {
    let rows = if opts.flat {
        flat_rows(scan, opts)
    } else {
        tree_rows(scan, opts)
    };
    if opts.json {
        render_json(scan, opts, &rows)
    } else {
        render_text(scan, opts, &rows)
    }
}

fn render_text(scan: &Scan, opts: &Options, rows: &[Row]) -> String {
    let root = &scan.nodes[0];
    let percent = |bytes: u64| {
        if root.total_bytes == 0 {
            0.0
        } else {
            size::approx(bytes) * 100.0 / size::approx(root.total_bytes)
        }
    };
    let mut out = String::new();
    if opts.flat {
        let what = match opts.gitignored {
            GitMode::Include => "directories ranked by their own direct contents",
            GitMode::Exclude => "directories ranked by their own non-ignored contents",
            GitMode::Only => "gitignored directories, and directories holding ignored files",
        };
        let _ = writeln!(
            out,
            "{}: {} in {} files ({what})",
            root.name,
            size::human(root.total_bytes),
            size::commas(root.total_files)
        );
    }
    let _ = writeln!(out, "{:>8} {:>11} {:>6}  PATH", "SIZE", "FILES", "%");
    for row in rows {
        let tag = if row.ignored { "  [gitignored]" } else { "" };
        let _ = writeln!(
            out,
            "{:>8} {:>11} {:>5.1}%  {}{}{}",
            size::human(row.bytes),
            size::commas(row.files),
            percent(row.bytes),
            "  ".repeat(if opts.flat { 0 } else { row.depth }),
            row.label,
            tag
        );
    }
    out
}

fn row_json(row: &Row) -> Value {
    let kind = match row.kind {
        Kind::Dir => "dir",
        Kind::File => "file",
        Kind::More => "more",
    };
    let mut value = json!({
        "path": row.path,
        "kind": kind,
        "bytes": row.bytes,
        "files": row.files,
        "depth": row.depth,
        "gitignored": row.ignored,
    });
    if row.kind == Kind::More {
        value["hidden"] = json!(row.hidden);
    }
    value
}

/// One line of compact JSON. `serde_json` writes an object's keys in
/// alphabetical order; rows keep their display order.
fn render_json(scan: &Scan, opts: &Options, rows: &[Row]) -> String {
    let root = &scan.nodes[0];
    let report = json!({
        "path": root.name,
        "view": if opts.flat { "flat" } else { "tree" },
        "gitignored": opts.gitignored_name(),
        "sort": opts.sort_name(),
        "total_bytes": root.total_bytes,
        "total_files": root.total_files,
        "errors": scan.errors.len(),
        "rows": rows.iter().map(row_json).collect::<Vec<Value>>(),
    });
    format!("{report}\n")
}

/// What to say on stderr about unreadable paths, or `None` when every
/// path was read. Like `du`, a scan that could not read everything exits
/// 1: the totals are a lower bound and the caller should know.
pub fn render_errors(scan: &Scan, opts: &Options) -> Option<String> {
    if scan.errors.is_empty() {
        return None;
    }
    let shown = if opts.verbose {
        scan.errors.len()
    } else {
        scan.errors.len().min(10)
    };
    let mut out = String::new();
    let _ = writeln!(
        out,
        "duster: {} path(s) could not be read; totals are a lower bound",
        size::commas(scan.errors.len() as u64)
    );
    for e in &scan.errors[..shown] {
        let _ = writeln!(out, "  {e}");
    }
    if shown < scan.errors.len() {
        let _ = writeln!(
            out,
            "  ... and {} more (--verbose lists them; duster doctor checks Full Disk Access)",
            size::commas((scan.errors.len() - shown) as u64)
        );
    }
    Some(out)
}

#[cfg(test)]
mod render_tests {
    use super::*;
    use crate::{scan, testutil};

    fn rendered(name: &str, settings: &[(&str, &str)]) -> String {
        let root = testutil::fixture(name);
        let mut opts = Options::default();
        opts.set("apparent", "true").unwrap();
        opts.set("exclude", ".git").unwrap();
        for (k, v) in settings {
            opts.set(k, v).unwrap();
        }
        let scan = scan::scan(&root, &opts).unwrap();
        render(&scan, &opts)
    }

    #[test]
    fn tree_lists_children_largest_first_with_percentages() {
        let text = rendered("report-tree", &[]);
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines[0], "    SIZE       FILES      %  PATH");
        assert!(
            lines[1].starts_with("    8.2K          58 100.0%  /"),
            "{text}"
        );
        assert_eq!(lines[2], "    4.2K           3  51.1%    nested/");
        assert_eq!(lines[3], "    2.9K           2  35.6%    node_modules/");
        assert!(
            text.contains("    500B          50   5.9%    many/\n"),
            "{text}"
        );
        assert!(
            text.contains("    500B           1   5.9%    debug.log\n"),
            "{text}"
        );
    }

    #[test]
    fn deeper_trees_indent_and_follow_each_directory_with_its_children() {
        let text = rendered("report-depth", &[("depth", "2"), ("top", "2")]);
        let nested = text.find("  nested/\n").unwrap();
        let build = text.find("    build/\n").unwrap();
        let modules = text.find("  node_modules/\n").unwrap();
        assert!(nested < build && build < modules, "{text}");
        // 8427 - 4307 - 3000 at the top level, hidden behind --top 2.
        assert!(
            text.contains("    1.1K          53  13.3%    ... 4 more\n"),
            "{text}"
        );
    }

    #[test]
    fn sorting_by_count_puts_many_small_files_first() {
        let text = rendered("report-count", &[("sort", "count")]);
        let many = text.find("many/").unwrap();
        assert!(many < text.find("nested/").unwrap(), "{text}");
    }

    #[test]
    fn min_size_and_min_files_hide_rows_but_keep_the_level_adding_up() {
        let text = rendered("report-min", &[("min-size", "1K")]);
        assert!(
            text.contains("nested/") && text.contains("node_modules/"),
            "{text}"
        );
        assert!(
            !text.contains("many/") && !text.contains("debug.log"),
            "{text}"
        );
        assert!(text.contains("... 4 more"), "{text}");
        let text = rendered("report-min-files", &[("min-files", "10")]);
        assert!(
            text.contains("many/") && !text.contains("nested/"),
            "{text}"
        );
    }

    #[test]
    fn flat_only_collapses_ignored_directories_and_tags_them() {
        let text = rendered("report-flat", &[("gitignored", "only"), ("flat", "true")]);
        let lines: Vec<&str> = text.lines().collect();
        assert!(
            lines[0].ends_with(
                ": 7.3K in 4 files (gitignored directories, and directories holding ignored files)"
            ),
            "{text}"
        );
        assert_eq!(
            lines[2],
            "    3.9K           1  53.3%  nested/build/  [gitignored]"
        );
        assert_eq!(
            lines[3],
            "    2.9K           2  40.0%  node_modules/  [gitignored]"
        );
        assert_eq!(
            lines[4], "    500B           1   6.7%  .",
            "the loose debug.log"
        );
        assert_eq!(
            lines.len(),
            5,
            "children of a collapsed directory are not rows"
        );
    }

    #[test]
    fn flat_headers_name_the_mode() {
        let include = rendered("report-flat-include", &[("flat", "true"), ("top", "1")]);
        assert!(include.contains("(directories ranked by their own direct contents)"));
        assert!(include.contains("nested/build/\n"), "{include}");
        let exclude = rendered(
            "report-flat-exclude",
            &[("flat", "true"), ("gitignored", "exclude")],
        );
        assert!(exclude.contains("non-ignored contents"), "{exclude}");
        assert!(!exclude.contains("node_modules"), "{exclude}");
    }

    #[test]
    fn json_carries_totals_rows_and_the_remainder() {
        let text = rendered("report-json", &[("json", "true"), ("top", "2")]);
        assert!(text.ends_with("}\n"), "{text}");
        assert_eq!(text.lines().count(), 1, "{text}");
        let report: Value = serde_json::from_str(&text).unwrap();
        assert!(report["path"].as_str().unwrap().starts_with('/'), "{text}");
        assert_eq!(report["view"], "tree");
        assert_eq!(report["gitignored"], "include");
        assert_eq!(report["sort"], "size");
        assert_eq!(report["total_bytes"], 8427);
        assert_eq!(report["total_files"], 58);
        assert_eq!(report["errors"], 0);
        let rows = report["rows"].as_array().unwrap();
        assert!(rows.contains(&json!({
            "path": "nested/", "kind": "dir", "bytes": 4307, "files": 3,
            "depth": 1, "gitignored": false
        })));
        assert!(rows.contains(&json!({
            "path": ".", "kind": "more", "bytes": 1120, "files": 53,
            "depth": 1, "gitignored": false, "hidden": 4
        })));

        let files = rendered("report-json-files", &[("json", "true")]);
        let files: Value = serde_json::from_str(&files).unwrap();
        let log = files["rows"]
            .as_array()
            .unwrap()
            .iter()
            .find(|row| row["path"] == "debug.log")
            .unwrap();
        assert_eq!(log["kind"], "file");
        assert_eq!(log["bytes"], 500);
        assert_eq!(log["files"], 1);

        let flat = rendered("report-json-flat", &[("json", "true"), ("flat", "true")]);
        let flat: Value = serde_json::from_str(&flat).unwrap();
        assert_eq!(flat["view"], "flat");
    }

    #[test]
    fn json_escapes_awkward_names() {
        let root = testutil::scratch("report-json-escape");
        testutil::fill(&root, "quote\"back\\slash\nline/f", 10);
        let mut opts = Options::default();
        opts.set("json", "true").unwrap();
        opts.set("apparent", "true").unwrap();
        let text = render(&scan::scan(&root, &opts).unwrap(), &opts);
        assert_eq!(text.lines().count(), 1, "{text}");
        let report: Value = serde_json::from_str(&text).unwrap();
        let rows = report["rows"].as_array().unwrap();
        assert!(
            rows.iter()
                .any(|row| row["path"] == "quote\"back\\slash\nline/"),
            "{text}"
        );
    }

    #[test]
    fn an_empty_directory_renders_zero_percent() {
        let root = testutil::scratch("report-empty");
        let opts = Options::default();
        let scan = scan::scan(&root, &opts).unwrap();
        let text = render(&scan, &opts);
        assert!(text.contains("      0B           0   0.0%  /"), "{text}");
        assert!(render_errors(&scan, &opts).is_none());
    }

    #[test]
    fn error_reports_truncate_unless_verbose() {
        let root = testutil::scratch("report-errors");
        let mut opts = Options::default();
        let mut scan = scan::scan(&root, &opts).unwrap();
        scan.errors = (0..12).map(|i| format!("path-{i:02}: denied")).collect();
        let brief = render_errors(&scan, &opts).unwrap();
        assert!(
            brief.starts_with("duster: 12 path(s) could not be read"),
            "{brief}"
        );
        assert!(
            brief.contains("  path-09: denied\n") && !brief.contains("path-10"),
            "{brief}"
        );
        assert!(brief.contains("... and 2 more"), "{brief}");
        opts.set("verbose", "true").unwrap();
        let full = render_errors(&scan, &opts).unwrap();
        assert!(full.contains("path-11") && !full.contains("more"), "{full}");
    }
}

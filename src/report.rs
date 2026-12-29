//! Turning a finished scan into ranked rows, as text or JSON.

use crate::options::{GitMode, Options, Sort};
use crate::scan::Scan;
use crate::size;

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
    hidden: usize,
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
        if let Some(p) = n.parent {
            if n.depth <= opts.depth {
                children[p].push(i);
            }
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
            hidden: hidden as usize,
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
    for row in rows.iter_mut() {
        row.path = rel_path(scan, row.node.unwrap());
        row.label = row.path.clone();
    }
    rank(opts, &mut rows);
    rows
}

fn json_string(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

pub fn print(scan: &Scan, opts: &Options) {
    let rows = if opts.flat {
        flat_rows(scan, opts)
    } else {
        tree_rows(scan, opts)
    };
    let root = &scan.nodes[0];
    if opts.json {
        print_json(scan, opts, &rows);
        return;
    }
    let percent = |bytes: u64| {
        if root.total_bytes == 0 {
            0.0
        } else {
            bytes as f64 * 100.0 / root.total_bytes as f64
        }
    };
    if opts.flat {
        let what = match opts.gitignored {
            GitMode::Include => "directories ranked by their own direct contents",
            GitMode::Exclude => "directories ranked by their own non-ignored contents",
            GitMode::Only => "gitignored directories, and directories holding ignored files",
        };
        println!(
            "{}: {} in {} files ({what})",
            root.name,
            size::human(root.total_bytes),
            size::commas(root.total_files)
        );
    }
    println!("{:>8} {:>11} {:>6}  PATH", "SIZE", "FILES", "%");
    for row in &rows {
        let tag = if row.ignored { "  [gitignored]" } else { "" };
        println!(
            "{:>8} {:>11} {:>5.1}%  {}{}{}",
            size::human(row.bytes),
            size::commas(row.files),
            percent(row.bytes),
            "  ".repeat(if opts.flat { 0 } else { row.depth }),
            row.label,
            tag
        );
    }
}

fn print_json(scan: &Scan, opts: &Options, rows: &[Row]) {
    let root = &scan.nodes[0];
    let mut out = String::new();
    out.push_str(&format!(
        "{{\"path\":{},\"view\":\"{}\",\"gitignored\":\"{}\",\"sort\":\"{}\",\"total_bytes\":{},\"total_files\":{},\"errors\":{},\"rows\":[",
        json_string(&root.name),
        if opts.flat { "flat" } else { "tree" },
        opts.gitignored_name(),
        opts.sort_name(),
        root.total_bytes,
        root.total_files,
        scan.errors.len()
    ));
    for (i, row) in rows.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        let kind = match row.kind {
            Kind::Dir => "dir",
            Kind::File => "file",
            Kind::More => "more",
        };
        out.push_str(&format!(
            "\n{{\"path\":{},\"kind\":\"{kind}\",\"bytes\":{},\"files\":{},\"depth\":{},\"gitignored\":{}",
            json_string(&row.path),
            row.bytes,
            row.files,
            row.depth,
            row.ignored
        ));
        if row.kind == Kind::More {
            out.push_str(&format!(",\"hidden\":{}", row.hidden));
        }
        out.push('}');
    }
    out.push_str("\n]}");
    println!("{out}");
}

/// Reports unreadable paths on stderr; returns the process exit code.
/// Like `du`, a scan that could not read everything exits 1: the numbers
/// above are a lower bound and the caller should know.
pub fn print_errors(scan: &Scan, opts: &Options) -> i32 {
    if scan.errors.is_empty() {
        return 0;
    }
    let shown = if opts.verbose {
        scan.errors.len()
    } else {
        scan.errors.len().min(10)
    };
    eprintln!(
        "duster: {} path(s) could not be read; totals are a lower bound",
        size::commas(scan.errors.len() as u64)
    );
    for e in &scan.errors[..shown] {
        eprintln!("  {e}");
    }
    if shown < scan.errors.len() {
        eprintln!(
            "  ... and {} more (--verbose lists them; duster doctor checks Full Disk Access)",
            size::commas((scan.errors.len() - shown) as u64)
        );
    }
    1
}

#[cfg(test)]
mod tests {
    use super::json_string;

    #[test]
    fn json_escaping() {
        assert_eq!(json_string("a\"b\\c\n\u{1}"), "\"a\\\"b\\\\c\\n\\u0001\"");
    }
}

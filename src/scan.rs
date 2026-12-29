//! The parallel directory walk.
//!
//! Every directory becomes a `Node` holding the usage of its own direct
//! entries; totals are rolled up afterwards. Which files count is decided
//! here, per file, by the `--gitignored` mode, so the report layer only
//! ranks numbers.

use crate::gitignore;
use crate::options::{GitMode, Options};
use std::collections::HashSet;
use std::fs;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex};

pub struct FileEntry {
    pub name: String,
    pub bytes: u64,
    pub ignored: bool,
}

pub struct Node {
    pub name: String,
    pub parent: Option<usize>,
    pub depth: usize,
    /// Usage of this directory's own entries (and its own blocks).
    pub direct_bytes: u64,
    /// The directory's own blocks, already included in `direct_bytes`.
    pub own_bytes: u64,
    pub direct_files: u64,
    /// Usage of the whole subtree; filled in after the walk.
    pub total_bytes: u64,
    pub total_files: u64,
    /// Gitignored as a whole, and its parent is not.
    pub ignored_root: bool,
    /// Gitignored, either itself or through an ancestor.
    pub in_ignored: bool,
    /// The largest counted files, kept only for directories the tree shows.
    pub files: Vec<FileEntry>,
}

pub struct Scan {
    pub nodes: Vec<Node>,
    pub errors: Vec<String>,
}

type IgnoreSet = Arc<HashSet<Vec<u8>>>;

struct Item {
    node: usize,
    path: PathBuf,
    depth: usize,
    /// Ignored paths of the enclosing repository, relative to its root.
    repo: Option<IgnoreSet>,
    /// This directory's path inside that repository, with a trailing `/`.
    rel: Vec<u8>,
    in_ignored: bool,
}

struct Child {
    name: String,
    path: PathBuf,
    own_bytes: u64,
    ignored: bool,
    rel: Vec<u8>,
}

#[derive(Default)]
struct Outcome {
    direct_bytes: u64,
    direct_files: u64,
    files: Vec<FileEntry>,
    children: Vec<Child>,
    errors: Vec<String>,
    repo: Option<IgnoreSet>,
}

struct Shared {
    nodes: Vec<Node>,
    queue: Vec<Item>,
    active: usize,
    errors: Vec<String>,
}

struct Ctx<'a> {
    opts: &'a Options,
    root: &'a Path,
    root_dev: u64,
    path_excludes: bool,
    state: Mutex<Shared>,
    wake: Condvar,
    /// (device, inode) of every multiply-linked file already counted.
    hardlinks: Mutex<HashSet<(u64, u64)>>,
}

fn counts(mode: GitMode, ignored: bool) -> bool {
    match mode {
        GitMode::Include => true,
        GitMode::Exclude => !ignored,
        GitMode::Only => ignored,
    }
}

pub fn scan(root: &Path, opts: &Options) -> Result<Scan, String> {
    let meta = fs::metadata(root).map_err(|e| format!("{}: {e}", root.display()))?;
    if !meta.is_dir() {
        return Err(format!("{}: not a directory", root.display()));
    }
    let mut root_repo = None;
    let mut root_ignored = false;
    if opts.gitignored != GitMode::Include {
        gitignore::version()?;
        // A root holding `.git` is picked up by the walk like any other
        // repository; only a root *inside* one needs asking about here.
        if fs::symlink_metadata(root.join(".git")).is_err()
            && let Some((set, ignored)) = gitignore::enclosing(root)?
        {
            root_repo = Some(Arc::new(set));
            root_ignored = ignored;
        }
    }
    let root_node = Node {
        name: root.display().to_string(),
        parent: None,
        depth: 0,
        direct_bytes: 0,
        own_bytes: 0,
        direct_files: 0,
        total_bytes: 0,
        total_files: 0,
        ignored_root: root_ignored,
        in_ignored: root_ignored,
        files: Vec::new(),
    };
    let ctx = Ctx {
        opts,
        root,
        root_dev: meta.dev(),
        path_excludes: opts.exclude.iter().any(|p| p.as_str().contains('/')),
        state: Mutex::new(Shared {
            nodes: vec![root_node],
            queue: vec![Item {
                node: 0,
                path: root.to_path_buf(),
                depth: 0,
                repo: root_repo,
                rel: Vec::new(),
                in_ignored: root_ignored,
            }],
            active: 0,
            errors: Vec::new(),
        }),
        wake: Condvar::new(),
        hardlinks: Mutex::new(HashSet::new()),
    };
    let threads = std::thread::available_parallelism()
        .map_or(4, std::num::NonZero::get)
        .min(8);
    std::thread::scope(|s| {
        for _ in 0..threads {
            s.spawn(|| worker(&ctx));
        }
    });
    let Shared {
        mut nodes,
        mut errors,
        ..
    } = ctx.state.into_inner().unwrap();

    // Children are always created after their parent, so one reverse pass
    // rolls every subtree up.
    for n in &mut nodes {
        n.total_bytes = n.direct_bytes;
        n.total_files = n.direct_files;
    }
    for i in (1..nodes.len()).rev() {
        let (bytes, files) = (nodes[i].total_bytes, nodes[i].total_files);
        let parent = nodes[i].parent.expect("non-root node has a parent");
        nodes[parent].total_bytes += bytes;
        nodes[parent].total_files += files;
    }
    errors.sort();
    Ok(Scan { nodes, errors })
}

fn worker(ctx: &Ctx) {
    loop {
        let item = {
            let mut st = ctx.state.lock().unwrap();
            loop {
                if let Some(item) = st.queue.pop() {
                    st.active += 1;
                    break item;
                }
                if st.active == 0 {
                    ctx.wake.notify_all();
                    return;
                }
                st = ctx.wake.wait(st).unwrap();
            }
        };
        let out = process(ctx, &item);
        let mut st = ctx.state.lock().unwrap();
        let node = &mut st.nodes[item.node];
        node.direct_bytes += out.direct_bytes;
        node.direct_files += out.direct_files;
        node.files = out.files;
        for child in out.children {
            let index = st.nodes.len();
            st.nodes.push(Node {
                name: child.name,
                parent: Some(item.node),
                depth: item.depth + 1,
                direct_bytes: child.own_bytes,
                own_bytes: child.own_bytes,
                direct_files: 0,
                total_bytes: 0,
                total_files: 0,
                ignored_root: child.ignored && !item.in_ignored,
                in_ignored: child.ignored,
                files: Vec::new(),
            });
            st.queue.push(Item {
                node: index,
                path: child.path,
                depth: item.depth + 1,
                repo: out.repo.clone(),
                rel: child.rel,
                in_ignored: child.ignored,
            });
        }
        st.errors.extend(out.errors);
        st.active -= 1;
        ctx.wake.notify_all();
    }
}

fn excluded(ctx: &Ctx, dir: &Path, name: &str) -> bool {
    let below_root = ctx.path_excludes.then(|| {
        let rel = dir.strip_prefix(ctx.root).unwrap_or(dir).join(name);
        rel.to_string_lossy().into_owned()
    });
    ctx.opts.exclude.iter().any(|pattern| {
        if pattern.as_str().contains('/') {
            pattern.matches(below_root.as_deref().unwrap_or(name))
        } else {
            pattern.matches(name)
        }
    })
}

/// Reads one directory and classifies each entry. Runs without any lock.
fn process(ctx: &Ctx, item: &Item) -> Outcome {
    let mut out = Outcome {
        repo: item.repo.clone(),
        ..Outcome::default()
    };
    let Some(entries) = read_entries(item, &mut out.errors) else {
        return out;
    };
    let rel = enter_repository(ctx, item, &entries, &mut out);
    for entry in entries {
        visit(ctx, item, &rel, &entry, &mut out);
    }
    let top = ctx.opts.top;
    if out.files.len() > top {
        out.files
            .sort_by(|a, b| b.bytes.cmp(&a.bytes).then_with(|| a.name.cmp(&b.name)));
        out.files.truncate(top);
    }
    out
}

/// `None` when the directory itself cannot be read; unreadable individual
/// entries are reported and skipped.
fn read_entries(item: &Item, errors: &mut Vec<String>) -> Option<Vec<fs::DirEntry>> {
    let reader = match fs::read_dir(&item.path) {
        Ok(r) => r,
        Err(e) => {
            errors.push(format!("{}: {e}", item.path.display()));
            return None;
        }
    };
    let mut entries = Vec::new();
    for entry in reader {
        match entry {
            Ok(e) => entries.push(e),
            Err(e) => errors.push(format!("{}: {e}", item.path.display())),
        }
    }
    Some(entries)
}

/// Entering a repository (or a nested one) swaps the ignore context.
/// Returns this directory's path inside the repository now in force.
fn enter_repository(
    ctx: &Ctx,
    item: &Item,
    entries: &[fs::DirEntry],
    out: &mut Outcome,
) -> Vec<u8> {
    let consult_git = ctx.opts.gitignored != GitMode::Include && !item.in_ignored;
    if !consult_git || !entries.iter().any(|e| e.file_name() == ".git") {
        return item.rel.clone();
    }
    out.repo = match gitignore::ignored_paths(&item.path) {
        Ok(set) => Some(Arc::new(set)),
        Err(e) => {
            out.errors.push(e);
            None
        }
    };
    Vec::new()
}

/// Whether git ignores the entry at `key` (its path inside the repository).
/// Git lists a wholly ignored directory with a trailing `/`.
fn is_ignored(repo: Option<&IgnoreSet>, key: &mut Vec<u8>, is_dir: bool) -> bool {
    let Some(set) = repo else {
        return false;
    };
    if set.contains(key.as_slice()) {
        return true;
    }
    key.push(b'/');
    let hit = is_dir && set.contains(key.as_slice());
    key.pop();
    hit
}

fn visit(ctx: &Ctx, item: &Item, rel: &[u8], entry: &fs::DirEntry, out: &mut Outcome) {
    let opts = ctx.opts;
    let os_name = entry.file_name();
    let name = os_name.to_string_lossy().into_owned();
    if !opts.exclude.is_empty() && excluded(ctx, &item.path, &name) {
        return;
    }
    let meta = match entry.metadata() {
        Ok(m) => m,
        Err(e) => {
            out.errors.push(format!("{}: {e}", entry.path().display()));
            return;
        }
    };
    let mut key = rel.to_vec();
    key.extend_from_slice(os_name.as_bytes());
    let ignored = item.in_ignored || is_ignored(out.repo.as_ref(), &mut key, meta.is_dir());
    let counted = counts(opts.gitignored, ignored);

    if meta.is_dir() {
        if !opts.cross_device && meta.dev() != ctx.root_dev {
            return;
        }
        key.push(b'/');
        // --apparent sums file lengths only; a directory's own length is
        // filesystem bookkeeping, not content.
        let own_bytes = if counted && !opts.apparent {
            meta.blocks() * 512
        } else {
            0
        };
        out.children.push(Child {
            name,
            path: entry.path(),
            own_bytes,
            ignored,
            rel: key,
        });
    } else if counted && first_link(ctx, &meta) {
        let bytes = if opts.apparent {
            meta.len()
        } else {
            meta.blocks() * 512
        };
        out.direct_bytes += bytes;
        out.direct_files += 1;
        if !opts.flat && item.depth < opts.depth {
            out.files.push(FileEntry {
                name,
                bytes,
                ignored,
            });
        }
    }
}

/// False for a hard link to a file that has already been counted.
fn first_link(ctx: &Ctx, meta: &fs::Metadata) -> bool {
    meta.nlink() == 1
        || ctx
            .hardlinks
            .lock()
            .unwrap()
            .insert((meta.dev(), meta.ino()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil;

    fn options(settings: &[(&str, &str)]) -> Options {
        let mut opts = Options::default();
        opts.set("apparent", "true").unwrap();
        opts.set("exclude", ".git").unwrap();
        for (k, v) in settings {
            opts.set(k, v).unwrap();
        }
        opts
    }

    fn node<'a>(scan: &'a Scan, name: &str) -> &'a Node {
        scan.nodes
            .iter()
            .find(|n| n.name == name)
            .unwrap_or_else(|| panic!("no node named {name}"))
    }

    #[test]
    fn include_counts_everything_and_rolls_up() {
        let root = testutil::fixture("scan-include");
        let scan = scan(&root, &options(&[])).unwrap();
        assert!(scan.errors.is_empty(), "{:?}", scan.errors);
        assert_eq!(scan.nodes[0].total_bytes, 8427);
        assert_eq!(scan.nodes[0].total_files, 58);
        assert_eq!(scan.nodes[0].direct_bytes, 520, "debug.log + .gitignore");
        assert_eq!(node(&scan, "nested").total_bytes, 4307);
        assert_eq!(node(&scan, "node_modules").total_files, 2);
        assert_eq!(node(&scan, "many").direct_files, 50);
        assert!(
            !node(&scan, "node_modules").ignored_root,
            "git not consulted"
        );
    }

    #[test]
    fn only_counts_what_each_repository_ignores() {
        let root = testutil::fixture("scan-only");
        let scan = scan(&root, &options(&[("gitignored", "only")])).unwrap();
        assert_eq!(scan.nodes[0].total_bytes, 7500);
        assert_eq!(scan.nodes[0].total_files, 4);
        assert_eq!(scan.nodes[0].direct_bytes, 500, "debug.log only");
        let modules = node(&scan, "node_modules");
        assert!(modules.ignored_root && modules.in_ignored);
        let inner = node(&scan, "a");
        assert!(inner.in_ignored && !inner.ignored_root);
        assert!(
            node(&scan, "build").ignored_root,
            "nested repository's rule"
        );
        assert_eq!(node(&scan, "src").total_bytes, 0);
    }

    #[test]
    fn exclude_drops_what_is_ignored() {
        let root = testutil::fixture("scan-exclude");
        let scan = scan(&root, &options(&[("gitignored", "exclude")])).unwrap();
        assert_eq!(scan.nodes[0].total_bytes, 927);
        assert_eq!(scan.nodes[0].total_files, 54);
        assert_eq!(node(&scan, "node_modules").total_bytes, 0);
        assert_eq!(node(&scan, "nested").total_bytes, 307);
    }

    #[test]
    fn a_root_inside_an_ignored_directory_is_wholly_ignored() {
        let root = testutil::fixture("scan-inside");
        let inside = root.join("node_modules/a");
        let only = scan(&inside, &options(&[("gitignored", "only")])).unwrap();
        assert_eq!(only.nodes[0].total_bytes, 1000);
        assert!(only.nodes[0].ignored_root);
        let exclude = scan(&inside, &options(&[("gitignored", "exclude")])).unwrap();
        assert_eq!(exclude.nodes[0].total_bytes, 0);
    }

    #[test]
    fn excludes_match_names_or_paths_below_the_root() {
        let root = testutil::fixture("scan-excludes");
        let by_name = scan(&root, &options(&[("exclude", "*.js")])).unwrap();
        assert_eq!(by_name.nodes[0].total_bytes, 8427 - 3000);
        let by_path = scan(&root, &options(&[("exclude", "node_modules/a")])).unwrap();
        assert_eq!(by_path.nodes[0].total_bytes, 8427 - 1000);
        assert!(by_path.nodes.iter().all(|n| n.name != "a"));
    }

    #[test]
    fn excludes_follow_standard_glob_syntax() {
        let root = testutil::fixture("scan-glob-syntax");
        let total = |pattern| {
            scan(&root, &options(&[("exclude", pattern)]))
                .unwrap()
                .nodes[0]
                .total_bytes
        };
        // A character class: node_modules/a goes, node_modules/b stays.
        assert_eq!(total("node_modules/[a]"), 8427 - 1000);
        assert_eq!(total("node_modules/[!a]"), 8427 - 2000);
        // `?` is exactly one character; `*` also crosses `/`.
        assert_eq!(total("node_module?"), 8427 - 3000);
        assert_eq!(total("node_module??"), 8427);
        assert_eq!(total("node_modules/*"), 8427 - 3000);
        // A leading dot needs no special treatment.
        assert_eq!(total("*ignore"), 8427 - 27);
    }

    #[test]
    fn hard_links_count_once() {
        let root = testutil::scratch("scan-hardlinks");
        testutil::fill(&root, "original", 700);
        fs::hard_link(root.join("original"), root.join("alias")).unwrap();
        let scan = scan(&root, &options(&[])).unwrap();
        assert_eq!(scan.nodes[0].total_bytes, 700);
        assert_eq!(scan.nodes[0].total_files, 1);
    }

    #[test]
    fn block_sizes_are_at_least_the_file_lengths() {
        let root = testutil::scratch("scan-blocks");
        testutil::fill(&root, "sub/file", 5000);
        let mut opts = Options::default();
        let blocks = scan(&root, &opts).unwrap().nodes[0].total_bytes;
        opts.set("apparent", "true").unwrap();
        let apparent = scan(&root, &opts).unwrap().nodes[0].total_bytes;
        assert_eq!(apparent, 5000);
        assert!(blocks >= apparent && blocks % 512 == 0, "{blocks}");
    }

    #[test]
    fn the_tree_keeps_only_the_largest_files_per_directory() {
        let root = testutil::fixture("scan-top");
        let opts = options(&[("depth", "2"), ("top", "3")]);
        let scan = scan(&root, &opts).unwrap();
        let many = node(&scan, "many");
        assert_eq!(many.files.len(), 3, "truncated to --top");
        assert_eq!(many.direct_files, 50, "but every file is counted");
        let flat = super::scan(&root, &options(&[("flat", "true")])).unwrap();
        assert!(flat.nodes.iter().all(|n| n.files.is_empty()));
    }

    #[test]
    fn unreadable_directories_are_reported_not_fatal() {
        use std::os::unix::fs::PermissionsExt;
        let root = testutil::scratch("scan-unreadable");
        testutil::fill(&root, "open/file", 100);
        testutil::fill(&root, "locked/file", 100);
        let locked = root.join("locked");
        fs::set_permissions(&locked, fs::Permissions::from_mode(0o000)).unwrap();
        let result = scan(&root, &options(&[]));
        fs::set_permissions(&locked, fs::Permissions::from_mode(0o755)).unwrap();
        let scan = result.unwrap();
        assert_eq!(scan.errors.len(), 1, "{:?}", scan.errors);
        assert!(scan.errors[0].contains("locked"), "{:?}", scan.errors);
        assert_eq!(scan.nodes[0].total_bytes, 100);
    }

    #[test]
    fn the_root_must_be_a_readable_directory() {
        let root = testutil::scratch("scan-root");
        testutil::fill(&root, "file", 1);
        let opts = Options::default();
        assert!(scan(&root.join("missing"), &opts).is_err());
        let err = scan(&root.join("file"), &opts).err().unwrap();
        assert!(err.contains("not a directory"), "{err}");
    }
}

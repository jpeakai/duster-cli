//! The parallel directory walk.
//!
//! Every directory becomes a `Node` holding the usage of its own direct
//! entries; totals are rolled up afterwards. Which files count is decided
//! here, per file, by the `--gitignored` mode, so the report layer only
//! ranks numbers.

use crate::gitignore;
use crate::glob;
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
        if fs::symlink_metadata(root.join(".git")).is_err() {
            if let Some((set, ignored)) = gitignore::enclosing(root)? {
                root_repo = Some(Arc::new(set));
                root_ignored = ignored;
            }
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
        path_excludes: opts.exclude.iter().any(|p| p.contains('/')),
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
        .map_or(4, |n| n.get())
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
    for n in nodes.iter_mut() {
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
        if pattern.contains('/') {
            glob::matches(pattern, below_root.as_deref().unwrap_or(name))
        } else {
            glob::matches(pattern, name)
        }
    })
}

fn process(ctx: &Ctx, item: &Item) -> Outcome {
    let opts = ctx.opts;
    let mut out = Outcome {
        repo: item.repo.clone(),
        ..Outcome::default()
    };
    let reader = match fs::read_dir(&item.path) {
        Ok(r) => r,
        Err(e) => {
            out.errors.push(format!("{}: {e}", item.path.display()));
            return out;
        }
    };
    let mut entries = Vec::new();
    for entry in reader {
        match entry {
            Ok(e) => entries.push(e),
            Err(e) => out.errors.push(format!("{}: {e}", item.path.display())),
        }
    }

    // Entering a repository (or a nested one) swaps the ignore context.
    let mut rel = item.rel.clone();
    let consult_git = opts.gitignored != GitMode::Include && !item.in_ignored;
    if consult_git && entries.iter().any(|e| e.file_name() == ".git") {
        rel.clear();
        out.repo = match gitignore::ignored_paths(&item.path) {
            Ok(set) => Some(Arc::new(set)),
            Err(e) => {
                out.errors.push(e);
                None
            }
        };
    }

    let keep_files = !opts.flat && item.depth < opts.depth;
    for entry in entries {
        let os_name = entry.file_name();
        let name = os_name.to_string_lossy().into_owned();
        if !opts.exclude.is_empty() && excluded(ctx, &item.path, &name) {
            continue;
        }
        let meta = match entry.metadata() {
            Ok(m) => m,
            Err(e) => {
                out.errors.push(format!("{}: {e}", entry.path().display()));
                continue;
            }
        };
        let is_dir = meta.is_dir();
        let mut key = rel.clone();
        key.extend_from_slice(os_name.as_bytes());
        let ignored = item.in_ignored
            || out.repo.as_ref().is_some_and(|set| {
                if set.contains(&key) {
                    return true;
                }
                key.push(b'/');
                let hit = is_dir && set.contains(&key);
                key.pop();
                hit
            });
        let counted = counts(opts.gitignored, ignored);

        if is_dir {
            if !opts.cross_device && meta.dev() != ctx.root_dev {
                continue;
            }
            key.push(b'/');
            out.children.push(Child {
                name,
                path: entry.path(),
                // --apparent sums file lengths only; a directory's own
                // length is filesystem bookkeeping, not content.
                own_bytes: if counted && !opts.apparent {
                    meta.blocks() * 512
                } else {
                    0
                },
                ignored,
                rel: key,
            });
            continue;
        }
        if !counted {
            continue;
        }
        if meta.nlink() > 1
            && !ctx
                .hardlinks
                .lock()
                .unwrap()
                .insert((meta.dev(), meta.ino()))
        {
            continue;
        }
        let bytes = if opts.apparent {
            meta.len()
        } else {
            meta.blocks() * 512
        };
        out.direct_bytes += bytes;
        out.direct_files += 1;
        if keep_files {
            out.files.push(FileEntry {
                name,
                bytes,
                ignored,
            });
        }
    }
    if out.files.len() > opts.top {
        out.files
            .sort_by(|a, b| b.bytes.cmp(&a.bytes).then_with(|| a.name.cmp(&b.name)));
        out.files.truncate(opts.top);
    }
    out
}

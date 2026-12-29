---
name: duster
description: Find what is using disk space on macOS with the duster CLI. Use when asked what is taking up space, to find large or file-heavy directories, to find large gitignored build output and caches (node_modules, .venv, target), or to save and replay a disk usage scan as a preset. duster only reports; it never deletes.
---

# duster

`duster` is a read-only disk usage scanner for macOS. It ranks directories
by size or by file count, and can count only what git ignores, only what
git does not ignore, or everything.

This text is baked into the binary and matches the version that printed it.
`duster --help` is the full flag reference.

## Rules for agents

- **Always pass `--json`.** The text table is for people; its layout is not a contract.
- **duster never deletes.** It finds candidates. Deleting is a separate action: show the user the paths and sizes and get their confirmation first.
- **Gitignored does not mean disposable.** `.env` files, local databases and downloaded datasets are gitignored too. Recommend deleting only what can be regenerated (`node_modules/`, `.venv/`, `target/`, `dist/`, `__pycache__/`, caches), and say how to regenerate it.
- **Exit 1 with output is a partial result, not a failure.** Some paths were unreadable; the rows are valid and the totals are a lower bound. Report that to the user.
- **Scan the narrowest directory that answers the question.** A whole home directory is millions of files.

## Recipes

```sh
# What is using space here? Children of DIR, largest first.
duster DIR --json

# Drill down: two levels, ten rows per directory.
duster DIR --json -d 2 -n 10

# Largest gitignored directories anywhere under DIR (the usual cruft hunt).
duster DIR --json --gitignored only --flat -n 30 --min-size 100M

# What the code weighs without anything git ignores.
duster DIR --json --gitignored exclude

# Directories holding the most files, wherever they sit.
duster DIR --json --flat --sort count -n 20

# Skip names, hide small rows.
duster DIR --json -e .git -e '*.photoslibrary' -m 50M
```

## Flags

| Flag | Meaning |
|------|---------|
| `-d, --depth N` | Levels of the tree to show (default 1). Ignored by `--flat`. |
| `-n, --top N` | Rows per directory, or in total with `--flat` (default 20). |
| `-s, --sort size\|count` | Rank by disk usage or by number of files. |
| `-g, --gitignored include\|exclude\|only` | Which files count. Default `include`. |
| `-f, --flat` | One row per directory, ranked by its own direct contents. |
| `-e, --exclude GLOB` | Skip entries whose name matches (`*`, `?`, `[abc]`, `[!abc]`; `*` also crosses `/`). Repeatable. A GLOB containing `/` matches the path below the scan root. |
| `-m, --min-size SIZE` | Hide rows smaller than SIZE (`512K`, `100M`, `1.5G`; 1024-based). |
| `--min-files N` | Hide rows with fewer than N files. |
| `-a, --apparent` | Sum file lengths instead of allocated blocks. |
| `-x, --cross-device` | Descend into other mounted filesystems (off by default). |
| `--json` | Machine-readable output. |
| `-v, --verbose` | List every unreadable path on stderr, not the first 10. |
| `-p, --preset NAME` | Start from a saved preset. |
| `--save-preset NAME` | Save this command's flags as a preset, then run it. |

Switches take an optional `=false` to override a preset: `--json=false`.

## Choosing a view

- **Tree (default)** answers "which child of this directory is biggest". Each row is a whole subtree. Raise `--depth` to see further down.
- **`--flat`** answers "where exactly is the weight". Each row is one directory's *own* direct files, at any depth, so a parent never outranks its children by containing them.
- **`--flat --gitignored only`** is the cruft view. A directory ignored as a whole is one row carrying its entire subtree, tagged `"gitignored": true`. A row with `"gitignored": false` is a directory that is not ignored but holds ignored files directly; its numbers cover only those files.

## Gitignore modes

- `include`: git is not consulted. Fastest.
- `exclude` and `only`: every repository under the scan root is discovered, nested ones included, and each is judged by its own rules by asking `git` itself. Global excludes and `.git/info/exclude` apply.
- Files outside any repository are never "ignored", so `only` skips them.
- A scan root that sits inside an ignored directory is entirely ignored.
- These modes need `git` on `PATH`; without it the command fails rather than guessing.

## JSON output

```json
{"errors":0,"gitignored":"only","path":"/Users/me/code","rows":[
 {"bytes":24803999744,"depth":2,"files":17613,"gitignored":true,"kind":"dir","path":"maps/data/"},
 {"bytes":1181116,"depth":1,"files":53,"gitignored":false,"hidden":4,"kind":"more","path":"."}
],"sort":"size","total_bytes":98357346304,"total_files":1749700,"view":"flat"}
```

- The real output is one line; it is wrapped here to read. Keys within an object are in alphabetical order, and rows keep their display order. Read fields by name, never by position.
- `total_bytes`, `total_files`: everything counted under the root, after the gitignore mode and excludes. Not affected by `--top` or `--min-size`.
- `errors`: paths that could not be read. Non-zero means exit status 1.
- `rows[].path`: relative to the top-level `path`. Directories end in `/`. `.` is the root.
- `rows[].kind`: `dir`, `file`, or `more`.
- `rows[].bytes`: allocated bytes (or file lengths with `--apparent`). `files` counts non-directory entries.
- `rows[].depth`: levels below the root. In the tree view rows arrive in display order, each directory followed by its children.
- `more` rows appear only in the tree view (the example above mixes both views to show each shape).
- A `more` row sums what `--top`, `--min-size` and `--min-files` hid at that level; `hidden` is how many entries, and its `path` is the directory they are in. Rows at one level plus its `more` row add up to their parent.

## Exit status

| Code | Meaning |
|------|---------|
| 0 | Success. |
| 1 | The scan ran but some paths were unreadable (output is still valid), or the scan could not run at all (no output), or a `doctor`/`presets` check failed. |
| 2 | Usage error: unknown flag, bad value, invalid preset. Nothing was scanned. |

Unreadable paths under `~/Library` usually mean the terminal lacks Full Disk
Access. `duster doctor` confirms it. Do not retry with `sudo`; tell the user.

## Presets

A preset is a YAML file whose keys are the flag names without dashes.

```sh
duster ~/code -g only -f -m 100M --save-preset big-ignored   # save, then run
duster -p big-ignored --json                                 # replay
duster -p big-ignored --json -n 5 ~/work                     # override
duster presets                                               # list
```

```yaml
version: 1
name: big-ignored
description: Largest gitignored directories under ~/code
path: ~/code
gitignored: only
flat: true
min-size: 100M
exclude:
  - .git
  - '*.photoslibrary'
```

- Stored in `$DUSTER_HOME/presets`, else `$XDG_CONFIG_HOME/duster/presets`, else `~/.config/duster/presets`.
- `--preset` also takes a file path: any NAME containing `/` or ending `.yaml`.
- Flags and a PATH given alongside `--preset` override it; `--exclude` adds to its list.
- `version: 1` is required. An unknown key or bad value is an error naming the key, never a silent default.
- Any valid YAML mapping of scalars and lists works. Quote values starting with `*` (a bare `*` is a YAML alias).
- `--save-preset` overwrites a preset of the same name and saves every flag of that command, including `--json`.

## Other commands

```sh
duster doctor           # check the install; exit 1 if something is broken
duster update --check   # is a newer release available? Changes nothing.
duster update           # self-update; replaces the binary, so ask the user first
duster version
duster agentskill       # print this text
```

A directory named like a subcommand needs a prefix: `duster ./update`.

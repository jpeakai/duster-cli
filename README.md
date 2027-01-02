# Duster

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/assets/logo-dark.svg">
  <img src="docs/assets/logo-light.svg" alt="duster logo: a feather duster sweeping cobwebs off a folder" width="420">
</picture>

Like the `du` CLI, but built to find the cruft worth cleaning out.

```console
$ duster ~/code --gitignored only --flat --top 5
/Users/me/code: 91.6G in 1,749,700 files (gitignored directories, and directories holding ignored files)
    SIZE       FILES      %  PATH
   23.1G      17,613  25.2%  maps/data/  [gitignored]
    7.9G       9,611   8.6%  sessions/cache/  [gitignored]
    2.1G     114,523   2.2%  dashboard/node_modules/  [gitignored]
    1.9G      12,452   2.1%  trainer/node_modules/  [gitignored]
    1.6G      31,999   1.8%  memes/.venv/  [gitignored]
```

Duster reports. It never deletes anything.

## Key Features

- Find what is taking up the most disk space.
- This includes folders of lots of small files (`--sort count`).
- Start from a target directory and focus on only the subtrees.
- Filter to include, exclude or focus on what each subtree's gitignores match, to find large gitignored directories (`--gitignored include|exclude|only`).
- YAML presets for every CLI flag combination (`--save-preset`, `--preset`).

## Install

Download the latest release with the GitHub CLI.
`gh` downloads never set the quarantine attribute, so the unsigned binary runs as is.

```sh
mkdir -p ~/.work/bin
gh release download --repo jpeakai/duster-cli \
  --pattern '*darwin_arm64.tar.gz' --output - | tar -xz -C ~/.work/bin duster
export PATH=$HOME/.work/bin:$PATH
duster doctor
```

Intel Macs use `--pattern '*darwin_amd64.tar.gz'`.
A browser download is quarantined; `duster doctor` prints the `xattr` command that clears it.

To build from source instead: `make install` (needs a Rust toolchain).

## Usage

```sh
duster                         # the current directory, one level deep
duster ~/code -d 2 -n 10       # two levels, ten rows per directory
duster ~ --sort count --flat   # directories holding the most files
duster ~/code -g only -f       # the largest gitignored directories
duster ~/code -g exclude       # what the code weighs without them
duster . -m 100M -e .git       # hide rows under 100M, skip .git
duster . --json                # machine-readable
```

| Flag | Meaning |
|------|---------|
| `-d, --depth N` | Levels of the tree to show (default 1) |
| `-n, --top N` | Rows per directory, or in total with `--flat` (default 20) |
| `-s, --sort size\|count` | Rank by disk usage or by number of files |
| `-g, --gitignored MODE` | `include` everything (default), `exclude` what git ignores, or count `only` that |
| `-f, --flat` | Rank every directory by its own direct contents |
| `-e, --exclude GLOB` | Skip entries whose name matches (`*`, `?`, `[abc]`); repeatable |
| `-m, --min-size SIZE` | Hide rows smaller than `SIZE` (`512K`, `100M`, `1.5G`) |
| `--min-files N` | Hide rows with fewer than `N` files |
| `-a, --apparent` | Sum file lengths instead of allocated blocks |
| `-x, --cross-device` | Descend into other mounted filesystems |
| `--json` | JSON output |
| `-v, --verbose` | List every unreadable path |

How it counts:

- **Sizes are allocated blocks**, like `du`. `--apparent` sums file lengths instead.
- **Hard links count once**, and symlinks are never followed.
- **A level always adds up.** Rows cut by `--top` or `--min-size` are summed in a `... N more` row.
- **Unreadable paths are listed on stderr** and the exit status is 1, because the totals are then a lower bound.

### Two views

The default **tree** shows each directory's children, largest first.

`--flat` ranks every directory by its *own* direct contents, at any depth.
A parent no longer outranks its children just by containing them, which is what surfaces a folder of 12,000 small files buried six levels down.

### Gitignores

`--gitignored` decides which files count:

| Mode | Counts |
|------|--------|
| `include` | Everything. Git is not consulted. |
| `exclude` | Only what git does not ignore. |
| `only` | Only what git ignores. |

Every repository under the target is discovered, nested ones included, and each is judged by its own rules.
Duster asks `git` itself, so nested `.gitignore` files, negations, `.git/info/exclude` and your global excludes file all apply exactly as they do for `git status`.

With `--flat`, a directory that is ignored as a whole (`node_modules/`, `.venv/`, `target/`) is one row carrying its entire subtree.

## Presets

A preset is a YAML file whose keys are the CLI flag names.
Add `--save-preset NAME` to a command that worked, and replay it with `--preset NAME`.

```sh
duster ~/code -g only -f -m 100M --save-preset big-ignored
duster -p big-ignored               # the same scan, any time
duster -p big-ignored -n 5 ~/work   # flags and PATH override the preset
duster presets                      # list what is saved
```

```yaml
# ~/.config/duster/presets/big-ignored.yaml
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

- **Presets live in a dotfiles-friendly place:** `$DUSTER_HOME`, else `$XDG_CONFIG_HOME/duster`, else `~/.config/duster`, under `presets/`.
- **A preset can be a path:** `--preset ./team.yaml` reads that file directly.
- **Flags override, `--exclude` adds:** anything given alongside `--preset` wins, and extra excludes extend the preset's list.
- **Mistakes fail loudly:** an unknown key or bad value is an error naming the key, never a silent default.
- **It is ordinary YAML:** a mapping of scalars and lists. Quote values that start with `*`, which YAML reads as an alias.

Ready-made presets are in [examples/presets/](examples/presets/).

## For AI agents

`duster agentskill` prints an agent skill baked into the binary: recipes, the JSON output contract, exit codes and safety rules (duster finds candidates; deleting needs your say-so).
`duster --help` opens by pointing agents at it.

```sh
duster agentskill                                             # read it
mkdir -p ~/.claude/skills/duster && duster agentskill > ~/.claude/skills/duster/SKILL.md   # or install it
```

Because the text ships inside the binary, it always describes the version that printed it.

## Update and doctor

```sh
duster update --check   # is there a newer release?
duster update           # download, verify the checksum, swap atomically
duster doctor           # check the install; exits 1 if something is broken
```

`update` verifies the download against the release's `checksums.txt`, then renames it over the running binary, so a failed update never leaves a truncated executable.
It checks only when you run it. Duster never phones home on its own.

`doctor` checks the binary (including quarantine), `git`, the tools `update` needs, the config directory, every saved preset, and whether your terminal has Full Disk Access.

## Design Principles

- macOS only (for now)
- Precompiled binary (Rust)
- As few third-party libraries as is reasonable: `std` first, and a crate only for a fundamental primitive that should never be re-implemented. Today that is two: `clap` for arguments and `yaml-rust2` for presets. `git` answers ignore questions, and the `curl`, `shasum` and `tar` that ship with macOS do the self-update.
- MIT License, Free Open Source Software
- Binary releases via GitHub Releases
- The CLI checks for updates via `duster update`
- Self-diagnoses issues via the `duster doctor` subcommand

## Development

```sh
make setup   # the pinned toolchain (Rust 1.101.0, also the minimum supported version)
make check   # format check, lint, 80% unit-test coverage gate, all tests
make bench   # time each scan mode over a generated 80,000-file tree
make dist    # both architectures plus checksums.txt, as CI releases them
```

Every lint is an error, including a cognitive complexity limit of 15 per function.
See [CONTRIBUTING.md](CONTRIBUTING.md) for setup, the gate and the release steps, [CODING_STANDARDS.md](CODING_STANDARDS.md) for the house rules, and [CHANGELOG.md](CHANGELOG.md) for what changed.

## License

[MIT](LICENSE)

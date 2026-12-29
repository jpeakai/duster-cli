# Changelog

All notable changes to duster are recorded here.
The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and versions follow [Semantic Versioning](https://semver.org/).

## [0.2.0] - 2026-12-29

### Changed

- Argument parsing is now `clap`, replacing a hand-written parser. `--help` is generated, each subcommand has its own `--help`, and usage errors follow clap's format. Exit status 2 for misuse is unchanged.
- Presets are parsed and written by `yaml-rust2`, replacing a hand-written YAML subset. Any valid YAML mapping of scalars and lists is accepted.
- Short switches can be combined: `-fa`.
- A preset error names the offending key. It no longer carries a line number.
- Saved presets quote strings with double quotes.
- `--json` output is written by `serde_json`, replacing a hand-written writer. It is now a single line, and the keys of each object are in alphabetical order. Field names, values and row order are unchanged.
- `--exclude` patterns are matched by the `glob` crate, replacing a hand-written `*` and `?` matcher. Character classes such as `[abc]` and `[!abc]` now work. A malformed pattern, such as an unclosed `[`, is a usage error.
- The dependency policy changed from "no third-party crates" to "`std` first, and a crate only for a fundamental primitive". duster now depends on two crates directly and ten in total.
- `duster | head` now exits 0 when the reader closes the pipe, where it used to die from SIGPIPE (status 141 in a shell). The write error is handled as ripgrep handles it, and the hand-declared `signal` binding is gone: the crate contains no `unsafe`.

### Added

- `make audit` and a CI job run `cargo audit` against the RustSec advisory database on every push and weekly.

### Removed

- The hidden `duster scan` alias and the `duster help`-only help text; clap provides `duster help [COMMAND]`.

## [0.1.3] - 2026-12-29

### Fixed

- `--gitignored only` and `--gitignored exclude` failed with a git "directory entry not superset of prefix" error when the scan root was a subdirectory of a gitignored directory. Everything below an ignored directory is now treated as ignored without asking git to list it.

### Changed

- The minimum supported Rust version is declared: 1.101.0. It is also the pinned toolchain (`rust-toolchain.toml`), so CI verifies it on every run.
- The crate moved to the 2024 edition.
- Every lint is an error: `rustc` warnings, `clippy::all`, `clippy::pedantic` and a cognitive complexity limit of 15 per function.
- `duster doctor` is built from small independent checks. Its output is unchanged.

### Added

- A coverage gate: `make coverage` fails unless the unit tests alone cover 80% of lines. It uses rustc's own instrumentation, with no third-party tool.
- Unit tests for the scanner, the report, preset storage and the doctor checks, which were covered only end to end before.
- Offline tests for the self-update path (download, checksum verification, atomic swap) against a local `file://` release.
- `make bench`: wall-clock benchmarks of each scan mode over a generated 80,000-file tree.
- CI jobs that run the tests on Intel hardware and on the beta toolchain.
- Dependabot for the GitHub Actions the workflows use.
- `CONTRIBUTING.md` and this changelog.

## [0.1.2] - 2026-12-29

### Added

- `duster agentskill` prints an agent skill baked into the binary: recipes, the JSON output contract, exit codes and safety rules. `duster --help` opens by pointing agents at it.
- `--help` and `--version` are listed in the help text.

## [0.1.1] - 2026-12-29

### Fixed

- `duster | head` no longer panics when the reader closes the pipe. The process now ends quietly, as `du` does.

## [0.1.0] - 2026-12-29

### Added

- Parallel disk usage scan, ranked by size or by file count, as a tree or as a flat list of directories.
- `--gitignored include|exclude|only`, answered by `git` for every repository under the scan root, nested ones included.
- Filters: `--exclude`, `--min-size`, `--min-files`, `--top`, `--depth`, `--apparent`, `--cross-device`.
- YAML presets whose keys are the CLI flag names: `--save-preset`, `--preset`, `duster presets`.
- `--json` output.
- `duster update`: checksum-verified self-update from GitHub Releases.
- `duster doctor`: checks the install and its environment.

[0.2.0]: https://github.com/jpeakai/duster-cli/compare/v0.1.3...v0.2.0
[0.1.3]: https://github.com/jpeakai/duster-cli/compare/v0.1.2...v0.1.3
[0.1.2]: https://github.com/jpeakai/duster-cli/compare/v0.1.1...v0.1.2
[0.1.1]: https://github.com/jpeakai/duster-cli/compare/v0.1.0...v0.1.1
[0.1.0]: https://github.com/jpeakai/duster-cli/releases/tag/v0.1.0

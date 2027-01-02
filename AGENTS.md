# AGENTS.md

duster is a macOS-only `du` for finding cruft, shipped as one precompiled Rust binary.
This file routes; the linked documents hold the rules.

## Commands

Run every command from the project root, through the Makefile. Never `cd` away from the root.

| Command | Does |
|---|---|
| `make setup` | Installs the pinned toolchain, components and both targets |
| `make check` | The full gate: format check, lint, unit coverage, all tests |
| `make fmt` | Formats the code |
| `make lint` | Clippy, every lint an error |
| `make coverage` | Unit tests with the 80% line coverage gate |
| `make test` | Unit and end-to-end tests |
| `make audit` | Checks `Cargo.lock` against the RustSec advisory database |
| `make lock` | Refreshes `Cargo.lock` after `Cargo.toml` changes |
| `make bench` | Times each scan mode over a generated tree |
| `make install` | Builds a release binary into `~/.work/bin` |
| `make dist` | Builds both release tarballs and `checksums.txt` |

`make help` lists the rest.

## Layout

| Path | Holds |
|---|---|
| `src/` | The binary crate; unit tests sit beside the code in `#[cfg(test)]` modules |
| `src/agentskill.md` | The Agent Skill compiled into the binary, printed by `duster agentskill` |
| `tests/cli.rs` | End-to-end tests against the real binary |
| `benches/scan.rs` | The benchmark harness |
| `examples/presets/` | Example Preset files |
| `docs/` | Documentation conventions, and the logo files in `docs/assets/` |
| `.github/` | CI, release and Dependabot configuration |
| `tmp/` | Scratch, fixtures and local tools; ignored by git |

## Hard boundaries

- **macOS only.** The crate refuses to compile elsewhere; do not add portability shims.
- **No new dependency without the Maintainer's agreement.** See [CODING_STANDARDS.md](CODING_STANDARDS.md).
- **Requirements fail loudly.** No silent fallback, no skip-with-warning, no pre-emptive skip flag.
- **Temporary files go under `tmp/`**, never the system temp directory.
- **Never lower a lint level or the coverage minimum** to make a change pass.
- **Never rename release assets.** `duster update` downloads those exact names.
- **A flag change touches three texts:** the help strings in `src/cli.rs`, `src/agentskill.md` and the README.
- **Work in the current working directory.** Create a git worktree only when the Maintainer asks for one.

## Where the rules live

- **Documentation layout:** [docs/CONVENTIONS.md](docs/CONVENTIONS.md). Consult it before creating, moving or renaming a document.
- **Vocabulary:** [GLOSSARY.md](GLOSSARY.md). Use its canonical terms for all naming, in code and prose. When a new domain term enters the code or the conversation, add it there in the same change.
- **How code is written:** [CODING_STANDARDS.md](CODING_STANDARDS.md).
- **How a change gets accepted:** [CONTRIBUTING.md](CONTRIBUTING.md), including the pull request size rule and release steps.
- **How work is tracked:** [TICKETING.md](TICKETING.md). GitHub issues, written `DSTR-<n>`.
- **Decisions:** this project keeps no ADR surface. Past decisions are in `CHANGELOG.md`, [CODING_STANDARDS.md](CODING_STANDARDS.md) and closed GitHub issues; check them before raising an open question.

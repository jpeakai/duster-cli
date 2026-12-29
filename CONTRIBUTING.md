# Contributing to duster

duster is macOS only and refuses to compile anywhere else.

## Set up

You need `rustup` and `git`. Everything else comes from the pinned toolchain.

```sh
make setup   # installs the pinned toolchain, rustfmt, clippy, llvm-tools, both targets
make check   # what CI runs: format check, lint, unit coverage gate, all tests
```

Run every command from the project root, through the Makefile. `make help` lists the targets.

The toolchain is pinned in `rust-toolchain.toml`. The Makefile puts it first on `PATH`, so a Homebrew or system Rust is never picked up by accident.

## House rules

- **`std` first, then as few crates as is reasonable.** Never re-implement a fundamental primitive (argument parsing, YAML): adopt the established crate, with features trimmed. Everything else stays `std`. A new dependency needs a conversation first, and evidence: how widely it is used, who maintains it, when it last shipped, and what it pulls in.
- **Every dependency is audited.** `make audit` checks `Cargo.lock` against the RustSec advisory database; CI runs it on every push and weekly.
- **Every lint is an error.** `Cargo.toml` denies `rustc` warnings, `clippy::all` and `clippy::pedantic`. Fix the code; do not lower the level.
- **Functions stay under a cognitive complexity of 15** (`clippy.toml`). Split a function that crosses it.
- **Exceptions are `#[expect(..., reason = "...")]`, never `#[allow]`.** `expect` fails the build once the exception is no longer needed, and the reason is mandatory.
- **Unit tests alone cover at least 80% of lines.** `make coverage` enforces it and prints a per-file table. End-to-end tests do not count towards it.
- **Requirements fail loudly.** An unknown preset key, a missing `git`, an unreadable directory: each is an error or a non-zero exit, never a silent fallback.
- **Temporary files go under `tmp/`** in the project, never the system temp directory. Test fixtures land in `tmp/test-fixtures/`.

## Tests

| Kind | Where | Covers |
|------|-------|--------|
| Unit | `#[cfg(test)]` modules beside the code | Parsers, the scanner and report over a generated tree (`src/testutil.rs`), preset storage, doctor checks, the update path against a local `file://` release |
| End to end | `tests/cli.rs` | The real binary against a generated tree with nested git repositories |

End-to-end tests use `--apparent`, so sizes are exact file lengths and do not depend on the filesystem's block size.

`make test-intel` runs the suite as x86_64. It needs an Intel Mac, or Rosetta on Apple Silicon; CI runs it on Intel hardware.

## Benchmarks

`make bench` times each scan mode over a generated 80,000-file tree in `tmp/bench-fixture`.
Numbers are wall-clock and machine-specific: compare before and after on the same machine.

## Keeping the docs in step

Three texts describe the flags: the help strings in `src/cli.rs` (clap generates `--help` from them), the agent skill (`src/agentskill.md`) and the README.
A test fails if a flag exists in the parser but is missing from the agent skill. The README is on you.

Add a line to `CHANGELOG.md` for anything a user would notice.

## Releasing

1. Set `version` in `Cargo.toml` and run `make build` to refresh `Cargo.lock`.
2. Move the changelog entries under the new version heading.
3. Commit, then push a matching tag: `git tag vX.Y.Z && git push origin vX.Y.Z`.

The release workflow checks that the tag matches `Cargo.toml`, runs `make check`, builds both architectures and publishes them with `checksums.txt`.
`duster update` downloads exactly those asset names, so do not rename them.

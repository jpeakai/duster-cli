# Coding standards

How code in `duster-cli` is written.
Process (setup, validation, pull requests, releases) lives in [CONTRIBUTING.md](CONTRIBUTING.md).
A rule a tool enforces is a pointer to that tool's config here, never restated prose.

## Baseline tenets

1. **Autoformatting is a must.** No hand-formatted code; CI fails on any unformatted file.
2. **Linting runs on the strictest rule set, and every warning is an error.**
3. **Type checking runs on the strictest rule set.**
4. **Unit test coverage stays above 80%.** CI fails below the threshold.

   The Maintainer set this threshold. It counts unit tests only; end-to-end tests do not contribute.
5. **Test real code without mocks.**

   Use real dependencies, real temporary files and dependency injection; code that cannot be tested for real is not tested at all.
6. **Never write tests that are tautologies of the implementation.**

   A test asserts observable behaviour against an independently known expected value.

   It never re-derives that value with the code under test.

   It never asserts that the code calls what the code calls.
7. **Cognitive complexity is measured and capped for all project code.**

   The cognitive complexity check runs in CI.

   Its threshold lives in the checker's configuration, and a breach fails the build.

## Rust

| Tenet | Enforced by |
|---|---|
| Autoformatting | `rustfmt`: `make fmt-check` (`cargo fmt --check`) |
| Strict linting, warnings as errors | `clippy` with `[lints]` in `Cargo.toml`: `rust.warnings`, `clippy::all` and `clippy::pedantic` all `deny`; `make lint` |
| Strict type checking | `rustc` itself, with `rust.warnings = "deny"` and `unsafe_code = "forbid"` in `Cargo.toml`: the crate has no `unsafe` |
| Coverage above 80% | rustc `-C instrument-coverage` with `llvm-cov` from the `llvm-tools` component; `COVERAGE_MIN` in the `Makefile`; `make coverage` |
| No mocks | Code review. Tests build real trees under `tmp/test-fixtures/` (`src/testutil.rs`), run real `git`, and update from a real `file://` release |
| No tautological tests | Code review |
| Cognitive complexity capped | `clippy::cognitive_complexity = "deny"` in `Cargo.toml`; threshold 15 in `clippy.toml` |

### Toolchain

- The toolchain is pinned in `rust-toolchain.toml`. It is also the minimum supported Rust version (`rust-version` in `Cargo.toml`), so every CI run verifies that minimum.
- The Makefile puts the pinned toolchain first on `PATH`, so a Homebrew or system Rust is never picked up by accident.
- duster is macOS only and refuses to compile anywhere else.

### Dependencies

- **`std` first, then as few crates as is reasonable.**
- **Never re-implement a fundamental primitive** (argument parsing, YAML, JSON, glob matching): adopt the established crate, with features trimmed.
- **A new dependency needs evidence first:** how widely it is used, who maintains it, when it last shipped, and what it pulls in.
- **Every dependency is audited.** `make audit` checks `Cargo.lock` against the RustSec advisory database; CI runs it on every push and weekly.

### Lint exceptions

- **Exceptions are `#[expect(..., reason = "...")]`, never `#[allow]`.** `expect` fails the build once the exception is no longer needed, and the reason is mandatory.
- **Fix the code; do not lower a lint level.**
- **Split a function that crosses the complexity threshold.**

### Errors

- **Requirements fail loudly.** An unknown preset key, a missing `git`, an unreadable directory: each is an error or a non-zero exit, never a silent fallback.
- Usage errors exit 2 through clap; runtime failures exit 1 with a `duster:` message on stderr.
- **Program output never goes through `print!` or `println!`**, which panic on a failed write; `clippy::print_stdout` denies them. Output goes through `emit` in `src/main.rs`, which returns the error.
- **A closed pipe is a graceful end.** `duster | head` exits 0 on `BrokenPipe`, following ripgrep. The signal is never reset.

### Tests

| Kind | Where | Covers |
|------|-------|--------|
| Unit | `#[cfg(test)]` modules beside the code | Parsers, the scanner and report over a generated tree (`src/testutil.rs`), preset storage, doctor checks, the update path against a local `file://` release |
| End to end | `tests/cli.rs` | The real binary against a generated tree with nested git repositories |

- End-to-end tests use `--apparent`, so sizes are exact file lengths and do not depend on the filesystem's block size.
- A test fixture's root must be its own git repository: the project ignores `tmp/`, and everything below an ignored directory is ignored.

### Files

- **Temporary files go under `tmp/`** in the project, never the system temp directory.
- Run every command from the project root, through the Makefile.

# Contributing to duster

Follow [CODING_STANDARDS.md](CODING_STANDARDS.md) before writing code.

## Setup

You need `rustup` and `git`. Everything else comes from the pinned toolchain.

```sh
make setup   # installs the pinned toolchain, rustfmt, clippy, llvm-tools, both targets
```

Run every command from the project root, through the Makefile. `make help` lists the targets.

## Validate

```sh
make check   # what CI runs: format check, lint, unit coverage gate, all tests
make audit   # Cargo.lock against the RustSec advisory database
```

`make test-intel` runs the suite as x86_64. It needs an Intel Mac, or Rosetta on Apple Silicon; CI runs it on Intel hardware.

`make bench` times each scan mode over a generated 80,000-file tree in `tmp/bench-fixture`.
Numbers are wall-clock and machine-specific: compare before and after on the same machine.

## Keep each pull request reviewable

- Aim for under 1000 changed lines and under 20 changed files per pull request.
- When planned work would exceed either limit, split it into a parent issue with sub-issues.
- When a branch grows past either limit, ask whether to split or continue; continuing is the maintainer's call.
- Deliver the sub-issues one pull request at a time, each passing the full gate on its own.

## Keeping the docs in step

Three texts describe the flags: the help strings in `src/cli.rs` (clap generates `--help` from them), the agent skill (`src/agentskill.md`) and the README.
A test fails if a flag exists in the parser but is missing from the agent skill. The README is on you.

Add a line to `CHANGELOG.md` for anything a user would notice.

## Submit

Issues, branches, pull requests and cleanup follow [TICKETING.md](TICKETING.md).
Issues are written `DSTR-<n>`.

## Releasing

1. Set `version` in `Cargo.toml` and run `make build` to refresh `Cargo.lock`.
2. Move the changelog entries under the new version heading.
3. Commit, then push a matching tag: `git tag vX.Y.Z && git push origin vX.Y.Z`.

The release workflow checks that the tag matches `Cargo.toml`, runs `make check`, builds both architectures and publishes them with `checksums.txt`.
`duster update` downloads exactly those asset names, so do not rename them.

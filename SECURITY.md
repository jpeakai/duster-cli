# Security

## Supported versions

Only the latest release is supported.
`duster update` moves an installed Release Build to it, and fixes are not backported.

## Reporting a vulnerability

Report privately through GitHub: open the repository's **Security** tab and choose **Report a vulnerability**, or go straight to <https://github.com/jpeakai/duster-cli/security/advisories/new>.

Do not open a public issue for a vulnerability.

Include:

- the version (`duster version`) and macOS version,
- what an attacker can do, and what they need to do it,
- steps or a small directory tree that reproduce it.

## What is in scope

- **The update path.** `duster update` downloads a release tarball and `checksums.txt` from GitHub Releases with the system `curl`, verifies the SHA-256 with `shasum`, and replaces the running binary.
- **The scan.** duster reads directory metadata and runs `git` in the directories it scans. A crafted tree or repository that makes it write, execute or leak something is in scope.
- **Presets.** A crafted preset file that does more than set Settings is in scope.
- **Dependencies.** `make audit` checks `Cargo.lock` against the RustSec advisory database on every push and weekly. An advisory it misses is worth a report.

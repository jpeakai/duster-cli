//! `duster update`: self-update from GitHub Releases.
//!
//! std has no TLS, and duster takes no third-party crates, so the network
//! and archive work is done by tools every macOS install ships:
//! `/usr/bin/curl`, `/usr/bin/shasum` and `/usr/bin/tar`. `duster doctor`
//! verifies they are present.

use crate::{RELEASE, REPO, VERSION};
use std::fs;
use std::path::Path;
use std::process::Command;

pub const CURL: &str = "/usr/bin/curl";
pub const SHASUM: &str = "/usr/bin/shasum";
pub const TAR: &str = "/usr/bin/tar";

fn run(program: &str, args: &[&str]) -> Result<String, String> {
    let out = Command::new(program)
        .args(args)
        .output()
        .map_err(|e| format!("cannot run {program}: {e}"))?;
    if !out.status.success() {
        return Err(format!(
            "{program} failed ({}): {}",
            out.status,
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

/// The tag `releases/latest` redirects to. Reading the redirect needs no
/// API token, no rate-limited API call and no JSON parser.
pub fn latest_tag() -> Result<String, String> {
    let url = format!("https://github.com/{REPO}/releases/latest");
    let effective = run(
        CURL,
        &[
            "-fsSL",
            "--max-time",
            "30",
            "-o",
            "/dev/null",
            "-w",
            "%{url_effective}",
            &url,
        ],
    )
    .map_err(|e| format!("cannot find the latest release at {url}: {e}"))?;
    tag_from_url(effective.trim()).ok_or_else(|| {
        format!(
            "no published release found at {url} (got {})",
            effective.trim()
        )
    })
}

fn tag_from_url(url: &str) -> Option<String> {
    let tag = url.split_once("/releases/tag/")?.1;
    (!tag.is_empty() && !tag.contains('/')).then(|| tag.to_string())
}

fn numbers(version: &str) -> Option<Vec<u64>> {
    version
        .trim_start_matches('v')
        .split('.')
        .map(|p| p.parse().ok())
        .collect()
}

/// True when `latest` is a strictly higher version than `current`.
fn is_newer(latest: &str, current: &str) -> bool {
    match (numbers(latest), numbers(current)) {
        (Some(l), Some(c)) => l > c,
        // An unparseable tag is not something to guess about.
        _ => latest.trim_start_matches('v') != current.trim_start_matches('v'),
    }
}

pub fn arch() -> Result<&'static str, String> {
    match std::env::consts::ARCH {
        "aarch64" => Ok("arm64"),
        "x86_64" => Ok("amd64"),
        other => Err(format!("no release is built for architecture {other}")),
    }
}

/// The hex digest `checksums.txt` records for `name`.
fn expected_checksum(checksums: &str, name: &str) -> Option<String> {
    checksums.lines().find_map(|line| {
        let mut fields = line.split_whitespace();
        let digest = fields.next()?;
        let file = fields.next()?.trim_start_matches('*');
        (file == name).then(|| digest.to_ascii_lowercase())
    })
}

/// Checks for, or installs, the latest release. Returns the line to print.
pub fn run_update(check: bool, force: bool) -> Result<String, String> {
    let tag = latest_tag()?;
    if !is_newer(&tag, VERSION) && (check || !force) {
        return Ok(format!(
            "duster v{VERSION} is up to date (latest release: {tag})\n"
        ));
    }
    if check {
        return Ok(format!(
            "update available: v{VERSION} -> {tag} (run: duster update)\n"
        ));
    }
    if !RELEASE && !force {
        return Err(format!(
            "this is a source build; refusing to replace it with release {tag} (pass --force to do it anyway)"
        ));
    }

    let exe = std::env::current_exe()
        .and_then(|p| p.canonicalize())
        .map_err(|e| format!("cannot locate the running binary: {e}"))?;
    let dir = exe
        .parent()
        .ok_or_else(|| format!("{} has no parent directory", exe.display()))?;
    // Staged beside the binary so the final rename stays on one filesystem
    // and is therefore atomic.
    let staging = dir.join(format!(".duster-update-{}", std::process::id()));
    fs::create_dir_all(&staging).map_err(|e| {
        format!(
            "cannot write to {} ({e}); re-run with permission to write there",
            dir.display()
        )
    })?;
    let base = format!("https://github.com/{REPO}/releases/download/{tag}");
    let result = install(&base, &tag, &staging, &exe);
    let cleanup = fs::remove_dir_all(&staging);
    result?;
    cleanup.map_err(|e| format!("updated, but could not remove {}: {e}", staging.display()))?;
    Ok(format!(
        "updated duster v{VERSION} -> {tag} ({})\n",
        exe.display()
    ))
}

/// Downloads the release for `tag` from `base`, verifies it against the
/// release checksums and swaps it over `exe`. `base` is a parameter so the
/// whole path can be exercised offline against a `file://` release.
fn install(base: &str, tag: &str, staging: &Path, exe: &Path) -> Result<(), String> {
    let asset = format!("duster_{tag}_darwin_{}.tar.gz", arch()?);
    let utf8 = |p: &Path| {
        p.to_str()
            .map(String::from)
            .ok_or_else(|| format!("{} is not valid UTF-8", p.display()))
    };
    let archive = utf8(&staging.join(&asset))?;
    let sums = utf8(&staging.join("checksums.txt"))?;
    let stage = utf8(staging)?;
    for (url, dest) in [
        (format!("{base}/{asset}"), &archive),
        (format!("{base}/checksums.txt"), &sums),
    ] {
        run(CURL, &["-fsSL", "--max-time", "300", "-o", dest, &url])
            .map_err(|e| format!("download of {url} failed: {e}"))?;
    }

    let checksums = fs::read_to_string(&sums).map_err(|e| format!("cannot read {sums}: {e}"))?;
    let want = expected_checksum(&checksums, &asset)
        .ok_or_else(|| format!("checksums.txt of {tag} has no entry for {asset}"))?;
    let got = run(SHASUM, &["-a", "256", &archive])?
        .split_whitespace()
        .next()
        .unwrap_or_default()
        .to_ascii_lowercase();
    if got != want {
        return Err(format!(
            "checksum mismatch for {asset}: expected {want}, got {got}; nothing was replaced"
        ));
    }

    run(TAR, &["-xzf", &archive, "-C", &stage, "duster"])?;
    // rename(2) swaps the directory entry in one step: a failed update can
    // never leave a truncated binary on PATH.
    fs::rename(staging.join("duster"), exe)
        .map_err(|e| format!("cannot replace {}: {e}", exe.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tags_from_redirects() {
        assert_eq!(
            tag_from_url("https://github.com/o/r/releases/tag/v1.2.3").as_deref(),
            Some("v1.2.3")
        );
        assert_eq!(tag_from_url("https://github.com/o/r/releases"), None);
        assert_eq!(tag_from_url("https://github.com/o/r/releases/tag/"), None);
    }

    #[test]
    fn version_ordering() {
        assert!(is_newer("v0.2.0", "0.1.9"));
        assert!(is_newer("v0.10.0", "0.9.0"));
        assert!(is_newer("v1.0.0.1", "1.0.0"));
        assert!(!is_newer("v0.1.0", "0.1.0"));
        assert!(!is_newer("v0.1.0", "0.2.0"));
        assert!(is_newer("nightly", "0.1.0"));
    }

    #[test]
    fn checksum_lookup() {
        let sums = "ABC123  duster_v1_darwin_arm64.tar.gz\ndef456 *duster_v1_darwin_amd64.tar.gz\n";
        assert_eq!(
            expected_checksum(sums, "duster_v1_darwin_arm64.tar.gz").as_deref(),
            Some("abc123")
        );
        assert_eq!(
            expected_checksum(sums, "duster_v1_darwin_amd64.tar.gz").as_deref(),
            Some("def456")
        );
        assert_eq!(expected_checksum(sums, "other.tar.gz"), None);
    }
}

#[cfg(test)]
mod install_tests {
    use super::*;
    use std::path::PathBuf;

    /// A local stand-in for a GitHub release: a tarball holding a `duster`
    /// file with `payload`, and a checksums.txt. Returns (root, base URL).
    fn fake_release(name: &str, tag: &str, payload: &str, honest: bool) -> (PathBuf, String) {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tmp/test-fixtures")
            .join(format!("update-{name}"));
        if root.exists() {
            fs::remove_dir_all(&root).unwrap();
        }
        let release = root.join("release");
        let build = root.join("build");
        for dir in [&release, &build, &root.join("staging")] {
            fs::create_dir_all(dir).unwrap();
        }
        fs::write(build.join("duster"), payload).unwrap();
        let asset = format!("duster_{tag}_darwin_{}.tar.gz", arch().unwrap());
        let archive = release.join(&asset);
        run(
            TAR,
            &[
                "-czf",
                archive.to_str().unwrap(),
                "-C",
                build.to_str().unwrap(),
                "duster",
            ],
        )
        .unwrap();
        let digest = if honest {
            run(SHASUM, &["-a", "256", archive.to_str().unwrap()])
                .unwrap()
                .split_whitespace()
                .next()
                .unwrap()
                .to_string()
        } else {
            "0".repeat(64)
        };
        fs::write(
            release.join("checksums.txt"),
            format!("{digest}  {asset}\n"),
        )
        .unwrap();
        fs::write(root.join("installed"), "old").unwrap();
        let base = format!("file://{}", release.display());
        (root, base)
    }

    #[test]
    fn install_downloads_verifies_and_swaps() {
        let (root, base) = fake_release("good", "v9.9.9", "new", true);
        let exe = root.join("installed");
        install(&base, "v9.9.9", &root.join("staging"), &exe).unwrap();
        assert_eq!(fs::read_to_string(&exe).unwrap(), "new");
    }

    #[test]
    fn a_checksum_mismatch_replaces_nothing() {
        let (root, base) = fake_release("tampered", "v9.9.9", "evil", false);
        let exe = root.join("installed");
        let err = install(&base, "v9.9.9", &root.join("staging"), &exe).unwrap_err();
        assert!(err.contains("checksum mismatch"), "{err}");
        assert_eq!(fs::read_to_string(&exe).unwrap(), "old");
    }

    #[test]
    fn a_release_without_this_asset_is_an_error() {
        let (root, base) = fake_release("missing", "v9.9.9", "new", true);
        let exe = root.join("installed");
        let err = install(&base, "v0.0.1", &root.join("staging"), &exe).unwrap_err();
        assert!(err.contains("download of"), "{err}");
        assert_eq!(fs::read_to_string(&exe).unwrap(), "old");
    }
}

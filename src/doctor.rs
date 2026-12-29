//! `duster doctor`: check everything duster relies on and say how to fix
//! what is wrong. Exits 1 when any check fails; warnings do not fail.

use crate::{gitignore, preset, update, version_string};
use std::fmt::Write as _;
use std::path::Path;
use std::process::Command;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Level {
    Ok,
    Warn,
    Fail,
}

/// One finished check: its severity, its name and what was found. A
/// multi-line detail carries the fix on the following lines.
#[derive(Debug, PartialEq)]
pub struct Check {
    pub level: Level,
    pub name: &'static str,
    pub detail: String,
}

fn check(level: Level, name: &'static str, detail: impl Into<String>) -> Check {
    Check {
        level,
        name,
        detail: detail.into(),
    }
}

fn stdout_of(program: &str, args: &[&str]) -> Option<String> {
    let out = Command::new(program).args(args).output().ok()?;
    out.status
        .success()
        .then(|| String::from_utf8_lossy(&out.stdout).trim().to_string())
}

fn version_check() -> Check {
    let version = version_string();
    match update::arch() {
        Ok(arch) => check(Level::Ok, "duster", format!("{version} ({arch})")),
        Err(e) => check(
            Level::Warn,
            "duster",
            format!(
                "{version} ({})\n{e}; duster update cannot work here",
                std::env::consts::ARCH
            ),
        ),
    }
}

fn macos_check() -> Check {
    match stdout_of("/usr/bin/sw_vers", &["-productVersion"]) {
        Some(v) => check(Level::Ok, "macos", v),
        None => check(Level::Fail, "macos", "cannot run /usr/bin/sw_vers"),
    }
}

/// Browser downloads carry the quarantine xattr and Gatekeeper refuses the
/// unsigned binary; gh and curl downloads never set it.
fn binary_check() -> Check {
    let exe = match std::env::current_exe().and_then(|p| p.canonicalize()) {
        Ok(exe) => exe.display().to_string(),
        Err(e) => {
            return check(
                Level::Fail,
                "binary",
                format!("cannot locate the running binary: {e}"),
            );
        }
    };
    let quarantined = Command::new("/usr/bin/xattr")
        .args(["-p", "com.apple.quarantine", &exe])
        .output()
        .is_ok_and(|o| o.status.success());
    if quarantined {
        check(
            Level::Warn,
            "binary",
            format!("{exe} is quarantined\nclear it with: xattr -d com.apple.quarantine '{exe}'"),
        )
    } else {
        check(Level::Ok, "binary", exe)
    }
}

fn git_check() -> Check {
    match gitignore::version() {
        Ok(v) => check(Level::Ok, "git", format!("{v} (answers --gitignored)")),
        Err(e) => check(
            Level::Fail,
            "git",
            format!("{e}\ninstall it with: xcode-select --install"),
        ),
    }
}

fn update_tools_check(tools: &[&str]) -> Check {
    let missing: Vec<&str> = tools
        .iter()
        .copied()
        .filter(|tool| !Path::new(tool).exists())
        .collect();
    if missing.is_empty() {
        check(
            Level::Ok,
            "update tools",
            "curl, shasum and tar present (used by duster update)",
        )
    } else {
        check(
            Level::Fail,
            "update tools",
            format!("missing {}; duster update cannot work", missing.join(", ")),
        )
    }
}

fn config_check() -> Check {
    match preset::config_dir() {
        Ok((dir, rule)) => check(
            Level::Ok,
            "config",
            format!("{} (from {rule})", dir.display()),
        ),
        Err(e) => check(Level::Fail, "config", e),
    }
}

fn presets_check(listed: Result<Vec<preset::Listed>, String>) -> Check {
    let presets = match listed {
        Ok(p) => p,
        Err(e) => return check(Level::Fail, "presets", e),
    };
    let bad: Vec<String> = presets
        .iter()
        .filter_map(|(n, p)| p.as_ref().err().map(|e| format!("{n}: {e}")))
        .collect();
    if bad.is_empty() {
        check(
            Level::Ok,
            "presets",
            format!("{} found, all valid", presets.len()),
        )
    } else {
        check(
            Level::Fail,
            "presets",
            format!(
                "{} of {} invalid\n{}",
                bad.len(),
                presets.len(),
                bad.join("\n")
            ),
        )
    }
}

/// `probe` is a TCC-protected folder (`~/Library/Safari`): readable only
/// when the app hosting this shell holds Full Disk Access.
fn full_disk_access_check(probe: &Path) -> Check {
    const NAME: &str = "full disk access";
    match std::fs::read_dir(probe) {
        Ok(_) => check(Level::Ok, NAME, "granted to this terminal"),
        Err(e) if e.kind() == std::io::ErrorKind::PermissionDenied => check(
            Level::Warn,
            NAME,
            "not granted; protected folders (Mail, Safari, Messages, ...) are skipped and reported\n\
             grant it to your terminal app: System Settings > Privacy & Security > Full Disk Access",
        ),
        Err(e) => check(Level::Warn, NAME, format!("could not probe ({e})")),
    }
}

fn all_checks() -> Vec<Check> {
    let home = std::env::var("HOME").unwrap_or_default();
    vec![
        version_check(),
        macos_check(),
        binary_check(),
        git_check(),
        update_tools_check(&[update::CURL, update::SHASUM, update::TAR]),
        config_check(),
        presets_check(preset::list()),
        full_disk_access_check(&Path::new(&home).join("Library/Safari")),
    ]
}

fn render(checks: &[Check]) -> (String, i32) {
    let mut out = String::new();
    for c in checks {
        let mark = match c.level {
            Level::Ok => "ok  ",
            Level::Warn => "warn",
            Level::Fail => "FAIL",
        };
        let mut lines = c.detail.lines();
        // Writing to a String cannot fail.
        let _ = writeln!(out, "{mark}  {}: {}", c.name, lines.next().unwrap_or(""));
        for extra in lines {
            let _ = writeln!(out, "      {extra}");
        }
    }
    if checks.iter().any(|c| c.level == Level::Fail) {
        out.push_str("\ndoctor: problems found (see FAIL lines)\n");
        (out, 1)
    } else {
        out.push_str("\ndoctor: ready (check for a newer release with: duster update --check)\n");
        (out, 0)
    }
}

/// Prints the report; returns the process exit code.
pub fn run() -> i32 {
    let (text, code) = render(&all_checks());
    print!("{text}");
    code
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn render_marks_levels_indents_fixes_and_sets_the_exit_code() {
        let healthy = [
            check(Level::Ok, "git", "git version 2"),
            check(Level::Warn, "binary", "quarantined\nclear it"),
        ];
        let (text, code) = render(&healthy);
        assert_eq!(code, 0, "warnings do not fail");
        assert!(text.contains("ok    git: git version 2\n"), "{text}");
        assert!(
            text.contains("warn  binary: quarantined\n      clear it\n"),
            "{text}"
        );
        assert!(text.contains("doctor: ready"), "{text}");

        let broken = [check(Level::Fail, "git", "missing")];
        let (text, code) = render(&broken);
        assert_eq!(code, 1);
        assert!(text.contains("FAIL  git: missing\n"), "{text}");
        assert!(text.contains("problems found"), "{text}");
    }

    #[test]
    fn update_tools_names_what_is_missing() {
        assert_eq!(update_tools_check(&["/usr/bin/tar"]).level, Level::Ok);
        let c = update_tools_check(&["/usr/bin/tar", "/no/such/tool"]);
        assert_eq!(c.level, Level::Fail);
        assert!(c.detail.contains("/no/such/tool"), "{}", c.detail);
    }

    #[test]
    fn presets_check_fails_on_any_invalid_preset() {
        assert_eq!(presets_check(Ok(Vec::new())).level, Level::Ok);
        assert_eq!(presets_check(Err("unreadable".into())).level, Level::Fail);
        let mixed = vec![
            ("good".to_string(), preset::parse("version: 1\n")),
            ("bad".to_string(), preset::parse("colour: red\n")),
        ];
        let c = presets_check(Ok(mixed));
        assert_eq!(c.level, Level::Fail);
        assert!(
            c.detail.starts_with("1 of 2 invalid\nbad: "),
            "{}",
            c.detail
        );
    }

    #[test]
    fn full_disk_access_probe() {
        let here = Path::new(env!("CARGO_MANIFEST_DIR"));
        assert_eq!(full_disk_access_check(here).level, Level::Ok);
        let c = full_disk_access_check(&here.join("no-such-dir"));
        assert_eq!(c.level, Level::Warn);
        assert!(c.detail.starts_with("could not probe"), "{}", c.detail);
    }

    #[test]
    fn environment_checks_pass_on_a_development_machine() {
        for c in [
            version_check(),
            macos_check(),
            binary_check(),
            git_check(),
            config_check(),
        ] {
            assert_ne!(c.level, Level::Fail, "{c:?}");
        }
    }
}

//! `duster doctor`: check everything duster relies on and say how to fix
//! what is wrong. Exits 1 when any check fails; warnings do not fail.

use crate::{gitignore, preset, update, version_string};
use std::path::Path;
use std::process::Command;

#[derive(PartialEq)]
enum Level {
    Ok,
    Warn,
    Fail,
}

struct Report {
    failed: bool,
}

impl Report {
    fn line(&mut self, level: Level, name: &str, detail: &str) {
        let mark = match level {
            Level::Ok => "ok  ",
            Level::Warn => "warn",
            Level::Fail => "FAIL",
        };
        self.failed |= level == Level::Fail;
        let mut lines = detail.lines();
        println!("{mark}  {name}: {}", lines.next().unwrap_or(""));
        for extra in lines {
            println!("      {extra}");
        }
    }
}

fn stdout_of(program: &str, args: &[&str]) -> Option<String> {
    let out = Command::new(program).args(args).output().ok()?;
    out.status
        .success()
        .then(|| String::from_utf8_lossy(&out.stdout).trim().to_string())
}

pub fn run() -> Result<i32, String> {
    let mut r = Report { failed: false };

    let arch = std::env::consts::ARCH;
    match update::arch() {
        Ok(a) => r.line(Level::Ok, "duster", &format!("{} ({a})", version_string())),
        Err(e) => r.line(
            Level::Warn,
            "duster",
            &format!(
                "{} ({arch})\n{e}; duster update cannot work here",
                version_string()
            ),
        ),
    }

    match stdout_of("/usr/bin/sw_vers", &["-productVersion"]) {
        Some(v) => r.line(Level::Ok, "macos", &v),
        None => r.line(Level::Fail, "macos", "cannot run /usr/bin/sw_vers"),
    }

    match std::env::current_exe().and_then(|p| p.canonicalize()) {
        Ok(exe) => {
            let path = exe.display().to_string();
            // Browser downloads carry this xattr and Gatekeeper refuses the
            // unsigned binary; gh and curl downloads never set it.
            let quarantined = Command::new("/usr/bin/xattr")
                .args(["-p", "com.apple.quarantine", &path])
                .output()
                .map(|o| o.status.success())
                .unwrap_or(false);
            if quarantined {
                r.line(
                    Level::Warn,
                    "binary",
                    &format!("{path} is quarantined\nclear it with: xattr -d com.apple.quarantine '{path}'"),
                );
            } else {
                r.line(Level::Ok, "binary", &path);
            }
        }
        Err(e) => r.line(
            Level::Fail,
            "binary",
            &format!("cannot locate the running binary: {e}"),
        ),
    }

    match gitignore::version() {
        Ok(v) => r.line(Level::Ok, "git", &format!("{v} (answers --gitignored)")),
        Err(e) => r.line(
            Level::Fail,
            "git",
            &format!("{e}\ninstall it with: xcode-select --install"),
        ),
    }

    let missing: Vec<&str> = [update::CURL, update::SHASUM, update::TAR]
        .into_iter()
        .filter(|tool| !Path::new(tool).exists())
        .collect();
    if missing.is_empty() {
        r.line(
            Level::Ok,
            "update tools",
            "curl, shasum and tar present (used by duster update)",
        );
    } else {
        r.line(
            Level::Fail,
            "update tools",
            &format!("missing {}; duster update cannot work", missing.join(", ")),
        );
    }

    match preset::config_dir() {
        Ok((dir, rule)) => {
            r.line(
                Level::Ok,
                "config",
                &format!("{} (from {rule})", dir.display()),
            );
            match preset::list() {
                Ok(presets) => {
                    let bad: Vec<String> = presets
                        .iter()
                        .filter_map(|(n, p)| p.as_ref().err().map(|e| format!("{n}: {e}")))
                        .collect();
                    if bad.is_empty() {
                        r.line(
                            Level::Ok,
                            "presets",
                            &format!("{} found, all valid", presets.len()),
                        );
                    } else {
                        r.line(
                            Level::Fail,
                            "presets",
                            &format!(
                                "{} of {} invalid\n{}",
                                bad.len(),
                                presets.len(),
                                bad.join("\n")
                            ),
                        );
                    }
                }
                Err(e) => r.line(Level::Fail, "presets", &e),
            }
        }
        Err(e) => r.line(Level::Fail, "config", &e),
    }

    // ~/Library/Safari is TCC-protected: readable only when the app hosting
    // this shell holds Full Disk Access.
    match std::env::var("HOME") {
        Ok(home) => match std::fs::read_dir(Path::new(&home).join("Library/Safari")) {
            Ok(_) => r.line(Level::Ok, "full disk access", "granted to this terminal"),
            Err(e) if e.kind() == std::io::ErrorKind::PermissionDenied => r.line(
                Level::Warn,
                "full disk access",
                "not granted; protected folders (Mail, Safari, Messages, ...) are skipped and reported\n\
                 grant it to your terminal app: System Settings > Privacy & Security > Full Disk Access",
            ),
            Err(e) => r.line(Level::Warn, "full disk access", &format!("could not probe ({e})")),
        },
        Err(_) => r.line(Level::Fail, "full disk access", "HOME is not set"),
    }

    println!();
    if r.failed {
        println!("doctor: problems found (see FAIL lines)");
        Ok(1)
    } else {
        println!("doctor: ready (check for a newer release with: duster update --check)");
        Ok(0)
    }
}

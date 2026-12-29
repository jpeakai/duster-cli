//! duster: like `du`, but built for finding cruft on macOS.

#[cfg(not(target_os = "macos"))]
compile_error!("duster supports macOS only (for now)");

mod cli;
mod doctor;
mod gitignore;
mod glob;
mod options;
mod preset;
mod report;
mod scan;
mod size;
#[cfg(test)]
mod testutil;
mod update;
mod yaml;

use std::path::PathBuf;

/// The crate version, without a leading `v`.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
/// True only for binaries built by the release workflow (`make dist`).
pub const RELEASE: bool = option_env!("DUSTER_RELEASE").is_some();
/// The GitHub repository releases are published to.
pub const REPO: &str = "jpeakai/duster-cli";

#[must_use]
pub fn version_string() -> String {
    if RELEASE {
        format!("duster v{VERSION}")
    } else {
        format!("duster v{VERSION}-dev (source build)")
    }
}

unsafe extern "C" {
    /// `signal(3)` from libSystem, which every macOS binary already links.
    fn signal(signum: i32, handler: usize) -> usize;
}

fn main() {
    // Rust ignores SIGPIPE, which turns `duster | head` into a panic on the
    // first write after head exits. Restore the default (SIG_DFL = 0) so a
    // closed pipe ends the process quietly, as it does for du.
    const SIGPIPE: i32 = 13;
    // SAFETY: `signal` is async-signal-safe to install, SIGPIPE and SIG_DFL
    // are valid arguments, and no other thread exists yet to race with.
    unsafe { signal(SIGPIPE, 0) };

    let args: Vec<String> = std::env::args().skip(1).collect();
    let command = match cli::parse(&args) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("duster: {e}");
            std::process::exit(2);
        }
    };
    let code = match run(command) {
        Ok(code) => code,
        Err(e) => {
            eprintln!("duster: {e}");
            1
        }
    };
    std::process::exit(code);
}

fn run(command: cli::Command) -> Result<i32, String> {
    match command {
        cli::Command::Help => {
            print!("{}", cli::HELP);
            Ok(0)
        }
        cli::Command::Version => {
            println!("{}", version_string());
            Ok(0)
        }
        cli::Command::Doctor => Ok(doctor::run()),
        cli::Command::Update { check, force } => update::run_update(check, force),
        cli::Command::Presets => preset::print_list(),
        cli::Command::AgentSkill => {
            print!("{}", cli::AGENT_SKILL);
            Ok(0)
        }
        cli::Command::Scan(args) => {
            if let Some(name) = &args.save_preset {
                let path = preset::save(name, &args.opts)?;
                eprintln!("duster: saved preset {name} to {}", path.display());
            }
            let root = PathBuf::from(preset::expand_tilde(
                args.opts.path.as_deref().unwrap_or("."),
            )?);
            let result = scan::scan(&root, &args.opts)?;
            print!("{}", report::render(&result, &args.opts));
            Ok(
                report::render_errors(&result, &args.opts).map_or(0, |errors| {
                    eprint!("{errors}");
                    1
                }),
            )
        }
    }
}

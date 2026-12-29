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

use std::fmt;
use std::io::{self, Write as _};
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

/// Why a command stopped early.
#[derive(Debug)]
enum Failure {
    /// Standard output could not be written.
    Output(io::Error),
    /// Anything else, already worded for the user.
    Message(String),
}

impl From<io::Error> for Failure {
    fn from(error: io::Error) -> Self {
        Self::Output(error)
    }
}

impl From<String> for Failure {
    fn from(message: String) -> Self {
        Self::Message(message)
    }
}

impl fmt::Display for Failure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Output(error) => write!(f, "cannot write output: {error}"),
            Self::Message(message) => f.write_str(message),
        }
    }
}

/// Writes program output. `print!` would panic on a failed write; this
/// hands the error back so `main` can decide what it means.
fn emit(text: &str) -> io::Result<()> {
    let mut out = io::stdout().lock();
    out.write_all(text.as_bytes())?;
    out.flush()
}

/// The process exit code for a finished command.
///
/// Rust ignores SIGPIPE, so writing to a closed pipe (`duster | head`)
/// comes back as a `BrokenPipe` error. The reader has what it wanted, so
/// that is a graceful end, as it is in ripgrep.
fn exit_code(outcome: Result<i32, Failure>) -> i32 {
    match outcome {
        Ok(code) => code,
        Err(Failure::Output(error)) if error.kind() == io::ErrorKind::BrokenPipe => 0,
        Err(failure) => {
            eprintln!("duster: {failure}");
            1
        }
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let command = cli::parse(&args).unwrap_or_else(|e| e.exit());
    std::process::exit(exit_code(run(command)));
}

fn run(command: cli::Command) -> Result<i32, Failure> {
    match command {
        cli::Command::Version => {
            emit(&format!("{}\n", version_string()))?;
            Ok(0)
        }
        cli::Command::Doctor => {
            let (text, code) = doctor::report();
            emit(&text)?;
            Ok(code)
        }
        cli::Command::Update { check, force } => {
            emit(&update::run_update(check, force)?)?;
            Ok(0)
        }
        cli::Command::Presets => {
            let (text, code) = preset::listing()?;
            emit(&text)?;
            Ok(code)
        }
        cli::Command::AgentSkill => {
            emit(cli::AGENT_SKILL)?;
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
            emit(&report::render(&result, &args.opts))?;
            Ok(
                report::render_errors(&result, &args.opts).map_or(0, |errors| {
                    eprint!("{errors}");
                    1
                }),
            )
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_closed_pipe_is_a_graceful_end() {
        let closed = io::Error::from(io::ErrorKind::BrokenPipe);
        assert_eq!(exit_code(Err(closed.into())), 0);
    }

    #[test]
    fn other_failures_exit_1_and_codes_pass_through() {
        let full = io::Error::from(io::ErrorKind::StorageFull);
        assert_eq!(exit_code(Err(full.into())), 1);
        assert_eq!(exit_code(Err(String::from("no such preset").into())), 1);
        assert_eq!(exit_code(Ok(0)), 0);
        assert_eq!(exit_code(Ok(1)), 1);
    }

    #[test]
    fn failures_are_worded_for_the_user() {
        let full = Failure::from(io::Error::from(io::ErrorKind::StorageFull));
        assert!(full.to_string().starts_with("cannot write output: "));
        assert_eq!(Failure::from(String::from("boom")).to_string(), "boom");
    }
}

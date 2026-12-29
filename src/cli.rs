//! Argument parsing, built on clap's builder API.
//!
//! Every scan flag's id is also its `Options::set` key and its preset
//! key, so the command line and a preset file go through one validator.

use crate::options::Options;
use crate::preset;
use clap::error::ErrorKind;
use clap::parser::ValueSource;
use clap::{Arg, ArgAction, ArgMatches};

#[derive(Debug)]
pub struct ScanArgs {
    pub opts: Options,
    pub save_preset: Option<String>,
}

#[derive(Debug)]
pub enum Command {
    Scan(ScanArgs),
    Presets,
    Update { check: bool, force: bool },
    Doctor,
    Version,
    AgentSkill,
}

/// The agent skill, baked in so it always matches the binary that prints it.
pub const AGENT_SKILL: &str = include_str!("agentskill.md");

const AGENTS: &str = "\
AI AGENTS: run `duster agentskill` first. It prints the skill for driving
this CLI: recipes, the JSON output contract, exit codes and safety rules.";

const NOTES: &str = "\
Presets:
  Presets are YAML whose keys are these flag names (min-size: 100M).
  Flags given alongside --preset override it; --exclude adds to it.
  A switch can be turned off again with =false (--json=false).

Paths:
  A PATH named like a subcommand needs a prefix: duster ./update

Exit status:
  0 success   1 something could not be read or a check failed   2 usage";

/// The scan settings, in the order they are applied. Each is an argument
/// id here, an `Options::set` key, and a preset key.
const SETTINGS: [&str; 13] = [
    "path",
    "depth",
    "top",
    "sort",
    "gitignored",
    "flat",
    "exclude",
    "min-size",
    "min-files",
    "apparent",
    "cross-device",
    "json",
    "verbose",
];

fn value(id: &'static str, short: Option<char>, name: &'static str, help: &'static str) -> Arg {
    let arg = Arg::new(id).long(id).value_name(name).help(help);
    match short {
        Some(c) => arg.short(c),
        None => arg,
    }
}

/// An on/off flag. It takes an optional `=true|false` so that a command
/// line can switch off something a preset switched on.
fn switch(id: &'static str, short: Option<char>, help: &'static str) -> Arg {
    value(id, short, "BOOL", help)
        .num_args(0..=1)
        .require_equals(true)
        .default_missing_value("true")
        .value_parser(["true", "false"])
        .hide_possible_values(true)
}

fn flag(id: &'static str, help: &'static str) -> Arg {
    Arg::new(id).long(id).action(ArgAction::SetTrue).help(help)
}

pub fn command() -> clap::Command {
    clap::Command::new("duster")
        .about("Like du, but built for finding cruft (macOS)")
        .before_help(AGENTS)
        .after_help(NOTES)
        .disable_version_flag(true)
        .args_conflicts_with_subcommands(true)
        .args(scan_flags())
        .subcommands(subcommands())
}

fn scan_flags() -> Vec<Arg> {
    vec![
        Arg::new("path")
            .value_name("PATH")
            .help("Directory to scan [default: the current directory]"),
        value(
            "depth",
            Some('d'),
            "N",
            "Levels of the tree to show [default: 1]",
        ),
        value(
            "top",
            Some('n'),
            "N",
            "Rows per directory, or in total with --flat [default: 20]",
        ),
        value(
            "sort",
            Some('s'),
            "size|count",
            "Rank by disk usage or by number of files; count finds folders of many small files",
        ),
        value(
            "gitignored",
            Some('g'),
            "MODE",
            "include: count everything (default, no git); exclude: only what git does not ignore; only: only what git ignores",
        ),
        switch(
            "flat",
            Some('f'),
            "Rank every directory by its own direct contents; a wholly gitignored directory counts as one unit",
        ),
        value(
            "exclude",
            Some('e'),
            "GLOB",
            "Skip entries whose name matches (*, ?, [abc]); a GLOB containing / matches the path below PATH; repeatable",
        )
        .action(ArgAction::Append),
        value(
            "min-size",
            Some('m'),
            "SIZE",
            "Hide rows smaller than SIZE (512K, 100M, 1.5G)",
        ),
        value("min-files", None, "N", "Hide rows with fewer than N files"),
        switch(
            "apparent",
            Some('a'),
            "Sum file lengths instead of allocated blocks",
        ),
        switch(
            "cross-device",
            Some('x'),
            "Descend into other mounted filesystems",
        ),
        switch("json", None, "Machine-readable output"),
        switch(
            "verbose",
            Some('v'),
            "List every unreadable path, not the first 10",
        ),
        value(
            "preset",
            Some('p'),
            "NAME",
            "Start from a saved preset; a NAME containing / or ending .yaml is read as a file path",
        ),
        value(
            "save-preset",
            None,
            "NAME",
            "Save this command's flags as a preset, then run it",
        ),
        flag("version", "Print the version").short('V'),
    ]
}

fn subcommands() -> Vec<clap::Command> {
    vec![
        clap::Command::new("presets").about("List saved presets"),
        clap::Command::new("update")
            .about("Self-update from GitHub Releases")
            .arg(flag(
                "check",
                "Report whether a newer release exists; change nothing",
            ))
            .arg(flag(
                "force",
                "Reinstall the latest release, or replace a source build",
            )),
        clap::Command::new("doctor").about("Diagnose the install and its environment"),
        clap::Command::new("version").about("Print the version"),
        clap::Command::new("agentskill").about("Print the agent skill (agents: read this first)"),
    ]
}

/// Parses the arguments after the program name. The error, when there is
/// one, is clap's: `exit()` on it prints help or a usage message and
/// leaves with the conventional status (0 for help, 2 for misuse).
pub fn parse(args: &[String]) -> Result<Command, clap::Error> {
    let mut cli = command();
    let full = std::iter::once("duster".to_string()).chain(args.iter().cloned());
    let matches = cli.try_get_matches_from_mut(full)?;
    match matches.subcommand() {
        Some(("presets", _)) => Ok(Command::Presets),
        Some(("doctor", _)) => Ok(Command::Doctor),
        Some(("version", _)) => Ok(Command::Version),
        Some(("agentskill", _)) => Ok(Command::AgentSkill),
        Some(("update", sub)) => Ok(Command::Update {
            check: sub.get_flag("check"),
            force: sub.get_flag("force"),
        }),
        _ if matches.get_flag("version") => Ok(Command::Version),
        _ => scan_args(&matches)
            .map(Command::Scan)
            .map_err(|message| cli.error(ErrorKind::ValueValidation, message)),
    }
}

/// Defaults, then the preset, then whatever the command line gave.
fn scan_args(matches: &ArgMatches) -> Result<ScanArgs, String> {
    let mut opts = Options::default();
    if let Some(name) = matches.get_one::<String>("preset") {
        preset::load(name)?.apply(&mut opts)?;
    }
    for key in SETTINGS {
        if matches.value_source(key) != Some(ValueSource::CommandLine) {
            continue;
        }
        for value in matches.get_many::<String>(key).into_iter().flatten() {
            opts.set(key, value)?;
        }
    }
    Ok(ScanArgs {
        opts,
        save_preset: matches.get_one::<String>("save-preset").cloned(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::options::{GitMode, Sort};

    fn excludes(opts: &Options) -> Vec<&str> {
        opts.exclude.iter().map(glob::Pattern::as_str).collect()
    }

    fn parsed(args: &[&str]) -> Result<Command, clap::Error> {
        parse(&args.iter().map(ToString::to_string).collect::<Vec<_>>())
    }

    fn scan(args: &[&str]) -> ScanArgs {
        match parsed(args) {
            Ok(Command::Scan(s)) => s,
            other => panic!("{args:?} is not a scan: {other:?}"),
        }
    }

    fn kind(args: &[&str]) -> ErrorKind {
        parsed(args).unwrap_err().kind()
    }

    #[test]
    fn flag_spellings() {
        let s = scan(&[
            "-d",
            "3",
            "--top=5",
            "-scount",
            "--gitignored",
            "only",
            "-fa",
            "-e",
            "*.log",
            "--exclude=Library",
            "-m",
            "1G",
            "--json=false",
            "some/dir",
            "--save-preset",
            "x",
        ]);
        assert_eq!(s.opts.depth, 3);
        assert_eq!(s.opts.top, 5);
        assert_eq!(s.opts.sort, Sort::Count);
        assert_eq!(s.opts.gitignored, GitMode::Only);
        assert!(s.opts.flat && s.opts.apparent);
        assert_eq!(excludes(&s.opts), vec!["*.log", "Library"]);
        assert_eq!(s.opts.min_size, 1 << 30);
        assert!(!s.opts.json);
        assert_eq!(s.opts.path.as_deref(), Some("some/dir"));
        assert_eq!(s.save_preset.as_deref(), Some("x"));
    }

    #[test]
    fn no_arguments_is_a_default_scan() {
        let s = scan(&[]);
        assert_eq!(s.opts, Options::default());
        assert!(s.save_preset.is_none());
    }

    #[test]
    fn a_switch_does_not_swallow_the_path_and_dashes_can_be_escaped() {
        let s = scan(&["--flat", "some/dir"]);
        assert!(s.opts.flat);
        assert_eq!(s.opts.path.as_deref(), Some("some/dir"));
        assert_eq!(scan(&["--", "-odd"]).opts.path.as_deref(), Some("-odd"));
    }

    #[test]
    fn a_preset_is_applied_before_the_command_line() {
        let preset = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/examples/presets/source-only.yaml"
        );
        let s = scan(&["--preset", preset]);
        assert_eq!(s.opts.gitignored, GitMode::Exclude);
        assert_eq!(s.opts.depth, 2);
        assert_eq!(excludes(&s.opts), vec![".git"]);
        let s = scan(&["-p", preset, "-d", "5", "-e", "target"]);
        assert_eq!(s.opts.depth, 5, "the command line wins");
        assert_eq!(excludes(&s.opts), vec![".git", "target"], "excludes add up");
    }

    #[test]
    fn usage_errors_carry_clap_kinds() {
        assert_eq!(kind(&["--nope"]), ErrorKind::UnknownArgument);
        assert_eq!(kind(&["--depth"]), ErrorKind::InvalidValue);
        assert_eq!(kind(&["a", "b"]), ErrorKind::ArgumentConflict);
        assert_eq!(kind(&["--flat=maybe"]), ErrorKind::InvalidValue);
        assert_eq!(kind(&["doctor", "x"]), ErrorKind::UnknownArgument);
        assert_eq!(kind(&["update", "--nope"]), ErrorKind::UnknownArgument);
        assert_eq!(kind(&["--help"]), ErrorKind::DisplayHelp);
        assert_eq!(kind(&["doctor", "-h"]), ErrorKind::DisplayHelp);
    }

    #[test]
    fn our_own_validation_reports_through_clap() {
        for bad in [
            &["--depth", "deep"][..],
            &["--sort", "name"],
            &["--gitignored", "maybe"],
            &["--min-size", "big"],
            &["--preset", "no/such/preset.yaml"],
        ] {
            let err = parsed(bad).unwrap_err();
            assert_eq!(err.kind(), ErrorKind::ValueValidation, "{bad:?}");
            assert_eq!(err.exit_code(), 2, "{bad:?}");
        }
    }

    #[test]
    fn subcommands() {
        assert!(matches!(
            parsed(&["update", "--check"]),
            Ok(Command::Update {
                check: true,
                force: false
            })
        ));
        assert!(matches!(
            parsed(&["update", "--force"]),
            Ok(Command::Update {
                check: false,
                force: true
            })
        ));
        assert!(matches!(parsed(&["doctor"]), Ok(Command::Doctor)));
        assert!(matches!(parsed(&["presets"]), Ok(Command::Presets)));
        assert!(matches!(parsed(&["agentskill"]), Ok(Command::AgentSkill)));
        assert!(matches!(parsed(&["version"]), Ok(Command::Version)));
        assert!(matches!(parsed(&["--version"]), Ok(Command::Version)));
        assert!(matches!(parsed(&["-V"]), Ok(Command::Version)));
    }

    #[test]
    fn every_scan_flag_is_a_setting_and_every_setting_is_a_flag() {
        let cli = command();
        let ids: Vec<&str> = cli.get_arguments().map(|a| a.get_id().as_str()).collect();
        for id in &ids {
            let other = ["preset", "save-preset", "version", "help"];
            assert!(
                SETTINGS.contains(id) || other.contains(id),
                "--{id} is neither a setting nor a known extra"
            );
        }
        for key in SETTINGS {
            assert!(ids.contains(&key), "setting {key} has no flag");
            let value = match key {
                "sort" => "size",
                "gitignored" => "only",
                "flat" | "apparent" | "cross-device" | "json" | "verbose" => "true",
                _ => "1",
            };
            Options::default()
                .set(key, value)
                .unwrap_or_else(|e| panic!("{key}: {e}"));
        }
    }

    /// The agent skill is hand-written; a flag added to the parser must
    /// be documented there too.
    #[test]
    fn every_flag_is_documented_in_the_agent_skill() {
        for arg in command().get_arguments() {
            let Some(long) = arg.get_long() else { continue };
            if long != "version" && long != "help" {
                let spelled = format!("--{long}");
                assert!(
                    AGENT_SKILL.contains(&spelled),
                    "{spelled} missing from agentskill.md"
                );
            }
        }
        assert!(AGENT_SKILL.starts_with("---\nname: duster\ndescription: "));
    }

    #[test]
    fn help_points_agents_at_the_skill_before_anything_else() {
        let help = command().render_long_help().to_string();
        let pointer = help.find("duster agentskill").expect("help mentions it");
        assert!(pointer < help.find("Usage:").unwrap(), "{help}");
        for expected in [
            "--gitignored",
            "--save-preset",
            "agentskill",
            "Exit status:",
        ] {
            assert!(help.contains(expected), "{expected} missing from help");
        }
    }
}

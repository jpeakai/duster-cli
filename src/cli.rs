//! Hand-rolled argument parsing (no third-party parser, by design).

use crate::options::Options;
use crate::preset;

pub struct ScanArgs {
    pub opts: Options,
    pub save_preset: Option<String>,
}

pub enum Command {
    Scan(ScanArgs),
    Presets,
    AgentSkill,
    Update { check: bool, force: bool },
    Doctor,
    Version,
    Help,
}

/// The agent skill, baked in so it always matches the binary that prints it.
pub const AGENT_SKILL: &str = include_str!("agentskill.md");

pub const HELP: &str = "\
duster: like du, but built for finding cruft (macOS)

AI AGENTS: run `duster agentskill` first. It prints the skill for driving
this CLI: recipes, the JSON output contract, exit codes and safety rules.

USAGE
  duster [PATH] [FLAGS]      scan PATH (default: the current directory)
  duster presets             list saved presets
  duster update [--check] [--force]
                             self-update from GitHub Releases
  duster doctor              diagnose the install and its environment
  duster version             print the version
  duster agentskill          print the agent skill (agents: read this first)
  duster -h, --help          print this help
  duster -V, --version       print the version

  A PATH named like a subcommand needs a prefix: duster ./update

SCAN FLAGS
  -d, --depth N              levels of the tree to show (default 1)
  -n, --top N                rows per directory, or in total with --flat
                             (default 20)
  -s, --sort size|count      rank by disk usage or by number of files;
                             count finds folders of many small files
  -g, --gitignored MODE      include  count everything (default, no git)
                             exclude  count only what git does not ignore
                             only     count only what git ignores
  -f, --flat                 rank every directory by its own direct
                             contents; a wholly gitignored directory
                             counts as one unit
  -e, --exclude GLOB         skip entries whose name matches (* and ?);
                             a GLOB containing / matches the path below
                             PATH instead; repeatable
  -m, --min-size SIZE        hide rows smaller than SIZE (512K, 100M, 1.5G)
      --min-files N          hide rows with fewer than N files
  -a, --apparent             sum file lengths instead of allocated blocks
  -x, --cross-device         descend into other mounted filesystems
      --json                 machine-readable output
  -v, --verbose              list every unreadable path, not the first 10

PRESETS
  -p, --preset NAME          start from a saved preset; a NAME containing /
                             or ending .yaml is read as a file path
      --save-preset NAME     save this command's flags as a preset, then
                             run it

  Presets are YAML whose keys are these flag names (min-size: 100M).
  Flags given alongside --preset override it; --exclude adds to it.

EXIT STATUS
  0 success   1 something could not be read or a check failed   2 usage
";

struct Flag {
    long: &'static str,
    short: Option<char>,
    takes_value: bool,
}

const fn flag(long: &'static str, short: Option<char>, takes_value: bool) -> Flag {
    Flag {
        long,
        short,
        takes_value,
    }
}

/// Every long name except `help`, `version`, `preset` and `save-preset`
/// is an `Options::set` key.
const FLAGS: &[Flag] = &[
    flag("depth", Some('d'), true),
    flag("top", Some('n'), true),
    flag("sort", Some('s'), true),
    flag("gitignored", Some('g'), true),
    flag("flat", Some('f'), false),
    flag("exclude", Some('e'), true),
    flag("min-size", Some('m'), true),
    flag("min-files", None, true),
    flag("apparent", Some('a'), false),
    flag("cross-device", Some('x'), false),
    flag("json", None, false),
    flag("verbose", Some('v'), false),
    flag("preset", Some('p'), true),
    flag("save-preset", None, true),
    flag("help", Some('h'), false),
    flag("version", Some('V'), false),
];

pub fn parse(args: &[String]) -> Result<Command, String> {
    let rest = args.get(1..).unwrap_or(&[]);
    let wants_help = rest.iter().any(|a| a == "--help" || a == "-h");
    let bare = |name: &str, command: Command| {
        if wants_help {
            Ok(Command::Help)
        } else if let Some(extra) = rest.first() {
            Err(format!("{name} takes no arguments (got {extra:?})"))
        } else {
            Ok(command)
        }
    };
    match args.first().map(String::as_str) {
        Some("help") => Ok(Command::Help),
        Some("version") => bare("version", Command::Version),
        Some("doctor") => bare("doctor", Command::Doctor),
        Some("presets") => bare("presets", Command::Presets),
        Some("agentskill") => bare("agentskill", Command::AgentSkill),
        Some("update") => {
            let (mut check, mut force) = (false, false);
            for a in rest {
                match a.as_str() {
                    "--check" => check = true,
                    "--force" => force = true,
                    "--help" | "-h" => return Ok(Command::Help),
                    other => return Err(format!("update: unknown argument {other:?}")),
                }
            }
            Ok(Command::Update { check, force })
        }
        Some("scan") => parse_scan(rest),
        _ => parse_scan(args),
    }
}

fn parse_scan(args: &[String]) -> Result<Command, String> {
    let mut settings: Vec<(String, String)> = Vec::new();
    let mut preset_name = None;
    let mut save_preset = None;
    let mut positional_only = false;
    let mut i = 0;
    while i < args.len() {
        let arg = &args[i];
        i += 1;
        if positional_only || !arg.starts_with('-') || arg == "-" {
            if settings.iter().any(|(k, _)| k == "path") {
                return Err(format!("only one PATH is accepted (extra: {arg:?})"));
            }
            settings.push(("path".into(), arg.clone()));
            continue;
        }
        if arg == "--" {
            positional_only = true;
            continue;
        }
        let is_long = arg.starts_with("--");
        let (found, inline) = if is_long {
            let (name, value) = match arg[2..].split_once('=') {
                Some((n, v)) => (n, Some(v.to_string())),
                None => (&arg[2..], None),
            };
            (FLAGS.iter().find(|f| f.long == name), value)
        } else {
            let mut chars = arg[1..].chars();
            let c = chars.next();
            let tail = chars.as_str();
            (
                FLAGS.iter().find(|f| f.short == c),
                (!tail.is_empty()).then(|| tail.to_string()),
            )
        };
        let found = found.ok_or_else(|| format!("unknown flag {arg:?} (see duster --help)"))?;
        let value = match (found.takes_value, inline) {
            (true, Some(v)) => v,
            (true, None) => {
                let v = args
                    .get(i)
                    .ok_or_else(|| format!("--{} needs a value", found.long))?;
                i += 1;
                v.clone()
            }
            (false, None) => "true".to_string(),
            (false, Some(v)) if is_long => v,
            (false, Some(_)) => {
                return Err(format!(
                    "short flags cannot be combined ({arg:?}); write them separately"
                ));
            }
        };
        match found.long {
            "help" => return Ok(Command::Help),
            "version" => return Ok(Command::Version),
            "preset" => preset_name = Some(value),
            "save-preset" => save_preset = Some(value),
            key => settings.push((key.to_string(), value)),
        }
    }
    let mut opts = Options::default();
    if let Some(name) = preset_name {
        preset::load(&name)?.apply(&mut opts)?;
    }
    for (key, value) in settings {
        opts.set(&key, &value)?;
    }
    Ok(Command::Scan(ScanArgs { opts, save_preset }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::options::{GitMode, Sort};

    fn scan(args: &[&str]) -> Result<ScanArgs, String> {
        let owned: Vec<String> = args.iter().map(std::string::ToString::to_string).collect();
        match parse(&owned)? {
            Command::Scan(s) => Ok(s),
            _ => Err("not a scan".into()),
        }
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
            "-f",
            "-e",
            "*.log",
            "--exclude=Library",
            "-m",
            "1G",
            "--json=false",
            "some/dir",
            "--save-preset",
            "x",
        ])
        .unwrap();
        assert_eq!(s.opts.depth, 3);
        assert_eq!(s.opts.top, 5);
        assert_eq!(s.opts.sort, Sort::Count);
        assert_eq!(s.opts.gitignored, GitMode::Only);
        assert!(s.opts.flat);
        assert_eq!(s.opts.exclude, vec!["*.log", "Library"]);
        assert_eq!(s.opts.min_size, 1 << 30);
        assert!(!s.opts.json);
        assert_eq!(s.opts.path.as_deref(), Some("some/dir"));
        assert_eq!(s.save_preset.as_deref(), Some("x"));
    }

    #[test]
    fn every_setting_flag_is_an_options_key() {
        for f in FLAGS {
            if ["help", "version", "preset", "save-preset"].contains(&f.long) {
                continue;
            }
            let value = match f.long {
                "sort" => "size",
                "gitignored" => "only",
                _ if f.takes_value => "1",
                _ => "true",
            };
            Options::default()
                .set(f.long, value)
                .unwrap_or_else(|e| panic!("--{}: {e}", f.long));
        }
    }

    #[test]
    fn usage_errors() {
        assert!(scan(&["--nope"]).is_err());
        assert!(scan(&["--depth"]).is_err());
        assert!(scan(&["a", "b"]).is_err());
        assert!(scan(&["-fa"]).is_err());
        assert_eq!(
            scan(&["--", "-odd-dir"]).unwrap().opts.path.as_deref(),
            Some("-odd-dir")
        );
    }

    #[test]
    fn subcommands() {
        let p = |args: &[&str]| {
            parse(
                &args
                    .iter()
                    .map(std::string::ToString::to_string)
                    .collect::<Vec<_>>(),
            )
        };
        assert!(matches!(
            p(&["update", "--check"]),
            Ok(Command::Update {
                check: true,
                force: false
            })
        ));
        assert!(matches!(p(&["doctor"]), Ok(Command::Doctor)));
        assert!(matches!(p(&["presets"]), Ok(Command::Presets)));
        assert!(matches!(p(&["agentskill"]), Ok(Command::AgentSkill)));
        assert!(matches!(p(&["--version"]), Ok(Command::Version)));
        assert!(matches!(p(&["doctor", "-h"]), Ok(Command::Help)));
        assert!(p(&["doctor", "x"]).is_err());
        assert!(p(&["update", "--nope"]).is_err());
        assert!(matches!(p(&[]), Ok(Command::Scan(_))));
    }
}

#[cfg(test)]
mod agent_skill_tests {
    use super::*;

    /// The skill and the help text are both hand-written; a flag added to
    /// the parser must be documented in each.
    #[test]
    fn every_flag_is_documented_for_people_and_agents() {
        for f in FLAGS {
            let long = format!("--{}", f.long);
            assert!(HELP.contains(&long), "{long} missing from --help");
            if f.long != "help" && f.long != "version" {
                assert!(
                    AGENT_SKILL.contains(&long),
                    "{long} missing from agentskill.md"
                );
            }
        }
    }

    #[test]
    fn skill_has_frontmatter_and_help_points_agents_at_it() {
        assert!(AGENT_SKILL.starts_with("---\nname: duster\ndescription: "));
        let pointer = HELP
            .find("duster agentskill")
            .expect("help mentions agentskill");
        assert!(
            pointer < HELP.find("USAGE").unwrap(),
            "pointer must come before USAGE"
        );
    }
}

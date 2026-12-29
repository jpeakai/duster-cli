//! Presets: saved flag combinations as YAML files.
//!
//! A preset key is a CLI flag name without the leading dashes, so
//! `--gitignored only --min-size 100M` is `gitignored: only` and
//! `min-size: 100M`. Three extra keys carry metadata: `version` (must be
//! 1), `name` and `description`.

use crate::options::{Options, Value};

use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};
use yaml_rust2::{Yaml, YamlEmitter, YamlLoader};

#[derive(Debug)]
pub struct Preset {
    pub description: String,
    pub settings: Vec<(String, String)>,
}

impl Preset {
    pub fn apply(&self, opts: &mut Options) -> Result<(), String> {
        for (k, v) in &self.settings {
            opts.set(k, v)?;
        }
        Ok(())
    }
}

fn home() -> Result<String, String> {
    std::env::var("HOME")
        .ok()
        .filter(|h| !h.is_empty())
        .ok_or_else(|| "HOME is not set".to_string())
}

/// Expands a leading `~` or `~/` (presets cannot rely on the shell for it).
pub fn expand_tilde(path: &str) -> Result<String, String> {
    if path == "~" {
        home()
    } else if let Some(rest) = path.strip_prefix("~/") {
        Ok(format!("{}/{rest}", home()?))
    } else {
        Ok(path.to_string())
    }
}

/// The config directory and which rule chose it: `$DUSTER_HOME`, then
/// `$XDG_CONFIG_HOME/duster`, then `~/.config/duster`. Dotfiles-first, and
/// never `~/Library/Application Support` (a path with a space).
pub fn config_dir() -> Result<(PathBuf, &'static str), String> {
    let env = |k: &str| std::env::var(k).ok().filter(|v| !v.is_empty());
    if let Some(d) = env("DUSTER_HOME") {
        return Ok((PathBuf::from(d), "$DUSTER_HOME"));
    }
    if let Some(x) = env("XDG_CONFIG_HOME") {
        return Ok((Path::new(&x).join("duster"), "$XDG_CONFIG_HOME/duster"));
    }
    Ok((
        Path::new(&home()?).join(".config").join("duster"),
        "~/.config/duster",
    ))
}

pub fn presets_dir() -> Result<PathBuf, String> {
    Ok(config_dir()?.0.join("presets"))
}

fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && !name.starts_with('.')
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "._-".contains(c))
}

/// A preset argument is a file path when it contains `/` or ends in
/// `.yaml`/`.yml`; otherwise it names a file in the presets directory.
fn resolve(name: &str) -> Result<PathBuf, String> {
    let yaml_file = Path::new(name)
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("yaml") || e.eq_ignore_ascii_case("yml"));
    if name.contains('/') || yaml_file {
        return Ok(PathBuf::from(expand_tilde(name)?));
    }
    if !valid_name(name) {
        return Err(format!(
            "invalid preset name {name:?} (letters, digits, '.', '_' and '-' only)"
        ));
    }
    Ok(presets_dir()?.join(format!("{name}.yaml")))
}

/// A YAML scalar as the text a command-line flag would have carried.
fn scalar(key: &str, value: &Yaml) -> Result<String, String> {
    match value {
        Yaml::String(s) | Yaml::Real(s) => Ok(s.clone()),
        Yaml::Integer(i) => Ok(i.to_string()),
        Yaml::Boolean(b) => Ok(b.to_string()),
        _ => Err(format!("{key}: expected a plain value or a list of them")),
    }
}

/// The values one key stands for: a list gives one per item, an empty
/// value gives none.
fn values(key: &str, value: &Yaml) -> Result<Vec<String>, String> {
    match value {
        Yaml::Array(items) => items.iter().map(|item| scalar(key, item)).collect(),
        Yaml::Null => Ok(Vec::new()),
        other => Ok(vec![scalar(key, other)?]),
    }
}

pub fn parse(src: &str) -> Result<Preset, String> {
    let docs = YamlLoader::load_from_str(src).map_err(|e| format!("invalid YAML: {e}"))?;
    let [Yaml::Hash(map)] = docs.as_slice() else {
        return Err("expected one YAML mapping of `key: value` settings".into());
    };
    let mut preset = Preset {
        description: String::new(),
        settings: Vec::new(),
    };
    let mut version_seen = false;
    let mut scratch = Options::default();
    for (key, value) in map {
        let key = scalar("a key", key)?;
        let values = values(&key, value)?;
        match key.as_str() {
            "version" => {
                if values != ["1"] {
                    return Err(format!(
                        "unsupported preset version {:?} (this duster reads version 1)",
                        values.join(", ")
                    ));
                }
                version_seen = true;
            }
            "name" => {}
            "description" => preset.description = values.join(" "),
            _ => {
                for value in values {
                    scratch.set(&key, &value)?;
                    preset.settings.push((key.clone(), value));
                }
            }
        }
    }
    if !version_seen {
        return Err("missing `version: 1`".into());
    }
    Ok(preset)
}

fn load_file(path: &Path) -> Result<Preset, String> {
    let src = fs::read_to_string(path)
        .map_err(|e| format!("cannot read preset {}: {e}", path.display()))?;
    parse(&src).map_err(|e| format!("{}: {e}", path.display()))
}

pub fn load(name: &str) -> Result<Preset, String> {
    load_file(&resolve(name)?)
}

/// A setting's text as the YAML type that reads back as the same text,
/// so the file says `flat: true` and `top: 20`, not quoted strings.
fn typed(value: &str) -> Yaml {
    if let Ok(b) = value.parse::<bool>() {
        Yaml::Boolean(b)
    } else if let Ok(i) = value.parse::<i64>() {
        Yaml::Integer(i)
    } else {
        Yaml::String(value.to_string())
    }
}

pub fn render(name: &str, opts: &Options) -> Result<String, String> {
    let key = |k: &str| Yaml::String(k.to_string());
    let mut map = yaml_rust2::yaml::Hash::new();
    map.insert(key("version"), Yaml::Integer(1));
    map.insert(key("name"), Yaml::String(name.to_string()));
    for (setting, value) in opts.settings() {
        match value {
            Value::Scalar(v) => {
                map.insert(key(setting), typed(&v));
            }
            Value::List(items) if items.is_empty() => {}
            Value::List(items) => {
                let items = items.into_iter().map(Yaml::String).collect();
                map.insert(key(setting), Yaml::Array(items));
            }
        }
    }
    let mut body = String::new();
    YamlEmitter::new(&mut body)
        .dump(&Yaml::Hash(map))
        .map_err(|e| format!("cannot render preset {name}: {e}"))?;
    Ok(format!(
        "# duster preset \"{name}\" -- written by: duster --save-preset {name}\n\
         # Run with: duster --preset {name}\n\
         # Keys are the CLI flag names; flags given alongside --preset override them.\n\
         {}\n",
        body.trim_start_matches("---\n")
    ))
}

/// Writes the preset, replacing any earlier one of the same name.
pub fn save(name: &str, opts: &Options) -> Result<PathBuf, String> {
    save_in(&presets_dir()?, name, opts)
}

fn save_in(dir: &Path, name: &str, opts: &Options) -> Result<PathBuf, String> {
    if !valid_name(name) {
        return Err(format!(
            "invalid preset name {name:?} (letters, digits, '.', '_' and '-' only)"
        ));
    }
    fs::create_dir_all(dir).map_err(|e| format!("cannot create {}: {e}", dir.display()))?;
    let path = dir.join(format!("{name}.yaml"));
    fs::write(&path, render(name, opts)?)
        .map_err(|e| format!("cannot write {}: {e}", path.display()))?;
    Ok(path)
}

/// A preset name and what loading it produced.
pub type Listed = (String, Result<Preset, String>);

/// Every `*.yaml` in the presets directory, sorted, each parsed.
pub fn list() -> Result<Vec<Listed>, String> {
    list_in(&presets_dir()?)
}

fn list_in(dir: &Path) -> Result<Vec<Listed>, String> {
    let entries = match fs::read_dir(dir) {
        Ok(rd) => rd,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(format!("cannot read {}: {e}", dir.display())),
    };
    let mut names: Vec<String> = entries
        .filter_map(std::result::Result::ok)
        .filter_map(|e| e.file_name().to_str().map(String::from))
        .filter_map(|f| f.strip_suffix(".yaml").map(String::from))
        .collect();
    names.sort();
    Ok(names
        .into_iter()
        .map(|n| {
            let loaded = load_file(&dir.join(format!("{n}.yaml")));
            (n, loaded)
        })
        .collect())
}

/// The `duster presets` listing and its exit code: 1 if any preset fails
/// to parse.
fn render_list(dir: &Path, presets: Vec<Listed>) -> (String, i32) {
    if presets.is_empty() {
        return (
            format!(
                "no presets in {}\ncreate one by adding --save-preset NAME to a duster command\n",
                dir.display()
            ),
            0,
        );
    }
    let width = presets.iter().map(|(n, _)| n.len()).max().unwrap_or(0);
    let mut out = String::new();
    let mut code = 0;
    for (name, loaded) in presets {
        let summary = match loaded {
            Ok(p) if p.description.is_empty() => p
                .settings
                .iter()
                .map(|(k, v)| format!("{k}={v}"))
                .collect::<Vec<_>>()
                .join(" "),
            Ok(p) => p.description,
            Err(e) => {
                code = 1;
                format!("INVALID: {e}")
            }
        };
        let _ = writeln!(out, "{name:<width$}  {summary}");
    }
    (out, code)
}

/// `duster presets`.
pub fn print_list() -> Result<i32, String> {
    let dir = presets_dir()?;
    let (text, code) = render_list(&dir, list_in(&dir)?);
    print!("{text}");
    Ok(code)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn render_parse_round_trip() {
        let mut opts = Options::default();
        for (k, v) in [
            ("path", "~/my code"),
            ("gitignored", "only"),
            ("flat", "true"),
            ("exclude", "*.log"),
            ("exclude", "Library"),
            ("min-size", "100M"),
        ] {
            opts.set(k, v).unwrap();
        }
        let text = render("big-ignored", &opts).unwrap();
        let mut back = Options::default();
        parse(&text).unwrap().apply(&mut back).unwrap();
        assert_eq!(opts, back);
    }

    #[test]
    fn strict_about_version_and_keys() {
        assert!(parse("depth: 2\n").unwrap_err().contains("version"));
        assert!(
            parse("version: 2\n")
                .unwrap_err()
                .contains("unsupported preset version")
        );
        let err = parse("version: 1\ncolour: red\n").unwrap_err();
        assert!(
            err.contains("unknown setting") && err.contains("colour"),
            "{err}"
        );
        let p = parse("version: 1\nname: x\ndescription: hello there\ndepth: 2\n").unwrap();
        assert_eq!(p.description, "hello there");
        assert_eq!(p.settings, vec![("depth".to_string(), "2".to_string())]);
    }

    #[test]
    fn names() {
        assert!(valid_name("big-ignored_2.0"));
        assert!(!valid_name(""));
        assert!(!valid_name(".hidden"));
        assert!(!valid_name("a b"));
    }
}

#[cfg(test)]
mod storage_tests {
    use super::*;
    use crate::testutil;

    #[test]
    fn save_list_and_load_round_trip() {
        let dir = testutil::scratch("preset-storage").join("presets");
        assert!(
            list_in(&dir).unwrap().is_empty(),
            "a missing directory is empty"
        );

        let mut opts = Options::default();
        opts.set("gitignored", "only").unwrap();
        opts.set("exclude", "*.log").unwrap();
        let path = save_in(&dir, "cruft", &opts).unwrap();
        assert_eq!(path, dir.join("cruft.yaml"));
        save_in(&dir, "another", &Options::default()).unwrap();

        let listed = list_in(&dir).unwrap();
        let names: Vec<&str> = listed.iter().map(|(n, _)| n.as_str()).collect();
        assert_eq!(names, ["another", "cruft"], "sorted");

        let mut back = Options::default();
        load_file(&path).unwrap().apply(&mut back).unwrap();
        assert_eq!(back, opts);
        // A path-like --preset argument is read directly.
        let mut by_path = Options::default();
        load(path.to_str().unwrap())
            .unwrap()
            .apply(&mut by_path)
            .unwrap();
        assert_eq!(by_path, opts);
    }

    #[test]
    fn saving_rejects_bad_names_and_loading_names_the_file() {
        let dir = testutil::scratch("preset-errors");
        let err = save_in(&dir, "../escape", &Options::default()).unwrap_err();
        assert!(err.contains("invalid preset name"), "{err}");
        let err = load_file(&dir.join("absent.yaml")).unwrap_err();
        assert!(
            err.contains("cannot read preset") && err.contains("absent.yaml"),
            "{err}"
        );
        testutil::write(&dir, "bad.yaml", b"version: 1\ncolour: red\n");
        let err = load_file(&dir.join("bad.yaml")).unwrap_err();
        assert!(err.contains("bad.yaml: unknown setting"), "{err}");
        assert!(
            load("no spaces allowed")
                .unwrap_err()
                .contains("invalid preset name")
        );
    }

    #[test]
    fn the_listing_summarises_and_flags_invalid_presets() {
        let dir = Path::new("/cfg/presets");
        let (text, code) = render_list(dir, Vec::new());
        assert_eq!(code, 0);
        assert!(text.starts_with("no presets in /cfg/presets\n"), "{text}");

        let presets = vec![
            (
                "described".to_string(),
                parse("version: 1\ndescription: Big things\n"),
            ),
            ("plain".to_string(), parse("version: 1\ndepth: 2\ntop: 5\n")),
        ];
        let (text, code) = render_list(dir, presets);
        assert_eq!(code, 0);
        assert_eq!(text, "described  Big things\nplain      depth=2 top=5\n");

        let (text, code) = render_list(dir, vec![("bad".to_string(), parse("depth: 2\n"))]);
        assert_eq!(code, 1);
        assert!(text.starts_with("bad  INVALID: "), "{text}");
    }

    #[test]
    fn tilde_expands_to_home_and_resolution_follows_the_name() {
        let home = std::env::var("HOME").unwrap();
        assert_eq!(expand_tilde("~").unwrap(), home);
        assert_eq!(expand_tilde("~/code").unwrap(), format!("{home}/code"));
        assert_eq!(expand_tilde("/abs/~/x").unwrap(), "/abs/~/x");
        assert_eq!(resolve("./team.yaml").unwrap(), Path::new("./team.yaml"));
        assert_eq!(resolve("TEAM.YML").unwrap(), Path::new("TEAM.YML"));
        let named = resolve("cruft").unwrap();
        assert!(named.ends_with("presets/cruft.yaml"), "{}", named.display());
        let (dir, rule) = config_dir().unwrap();
        assert!(
            dir.ends_with("duster") || rule == "$DUSTER_HOME",
            "{}",
            dir.display()
        );
    }
}

#[cfg(test)]
mod yaml_tests {
    use super::*;

    fn settings(src: &str) -> Vec<(String, String)> {
        parse(src).unwrap().settings
    }

    fn pair(k: &str, v: &str) -> (String, String) {
        (k.to_string(), v.to_string())
    }

    #[test]
    fn yaml_types_become_the_text_a_flag_would_carry() {
        let src = "version: 1\ndepth: 3\nflat: true\nmin-size: 1.5G\npath: ~/code\n\
                   exclude:\n  - .git\n  - '*.log'\n";
        assert_eq!(
            settings(src),
            vec![
                pair("depth", "3"),
                pair("flat", "true"),
                pair("min-size", "1.5G"),
                pair("path", "~/code"),
                pair("exclude", ".git"),
                pair("exclude", "*.log"),
            ]
        );
        assert_eq!(
            settings("version: 1\nexclude: [a, \"b c\"]\n"),
            vec![pair("exclude", "a"), pair("exclude", "b c")]
        );
        assert_eq!(settings("version: 1\nexclude:\n"), vec![], "empty list");
        assert_eq!(settings("# only a comment\nversion: 1\n"), vec![]);
    }

    #[test]
    fn malformed_documents_are_errors() {
        for (src, expected) in [
            ("", "expected one YAML mapping"),
            ("- just\n- a list\n", "expected one YAML mapping"),
            ("version: 1\ndepth: {a: 1}\n", "expected a plain value"),
            (
                "version: 1\nexclude:\n  - [nested]\n",
                "expected a plain value",
            ),
            ("version: 1\ndepth: [unclosed\n", "invalid YAML"),
            ("version: 1\nflat: yes\n", "expected true or false"),
            ("version: [1, 2]\n", "unsupported preset version"),
        ] {
            let err = parse(src).unwrap_err();
            assert!(err.contains(expected), "{src:?} gave {err:?}");
        }
    }

    #[test]
    fn rendered_presets_are_typed_and_quote_what_needs_quoting() {
        let mut opts = Options::default();
        opts.set("gitignored", "only").unwrap();
        opts.set("flat", "true").unwrap();
        opts.set("exclude", "*.tmp").unwrap();
        opts.set("path", "~/my code").unwrap();
        let text = render("cruft", &opts).unwrap();
        assert!(text.starts_with("# duster preset \"cruft\""), "{text}");
        for line in [
            "\nversion: 1\n",
            "\nname: cruft\n",
            "\ngitignored: only\n",
            "\nflat: true\n",
            "\ntop: 20\n",
            "\nmin-size: 0\n",
        ] {
            assert!(text.contains(line), "{line:?} missing from:\n{text}");
        }
        assert!(text.ends_with('\n') && !text.contains("---"), "{text}");
        let mut back = Options::default();
        parse(&text).unwrap().apply(&mut back).unwrap();
        assert_eq!(back, opts);
    }
}

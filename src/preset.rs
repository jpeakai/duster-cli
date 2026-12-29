//! Presets: saved flag combinations as YAML files.
//!
//! A preset key is a CLI flag name without the leading dashes, so
//! `--gitignored only --min-size 100M` is `gitignored: only` and
//! `min-size: 100M`. Three extra keys carry metadata: `version` (must be
//! 1), `name` and `description`.

use crate::options::{Options, Value};
use crate::yaml;
use std::fs;
use std::path::{Path, PathBuf};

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
    if name.contains('/') || name.ends_with(".yaml") || name.ends_with(".yml") {
        return Ok(PathBuf::from(expand_tilde(name)?));
    }
    if !valid_name(name) {
        return Err(format!(
            "invalid preset name {name:?} (letters, digits, '.', '_' and '-' only)"
        ));
    }
    Ok(presets_dir()?.join(format!("{name}.yaml")))
}

pub fn parse(src: &str) -> Result<Preset, String> {
    let mut preset = Preset {
        description: String::new(),
        settings: Vec::new(),
    };
    let mut version_seen = false;
    let mut scratch = Options::default();
    for e in yaml::parse(src)? {
        match e.key.as_str() {
            "version" => {
                if e.value != "1" {
                    return Err(format!(
                        "line {}: unsupported preset version {:?} (this duster reads version 1)",
                        e.line, e.value
                    ));
                }
                version_seen = true;
            }
            "name" => {}
            "description" => preset.description = e.value,
            _ => {
                scratch
                    .set(&e.key, &e.value)
                    .map_err(|m| format!("line {}: {m}", e.line))?;
                preset.settings.push((e.key, e.value));
            }
        }
    }
    if !version_seen {
        return Err("missing `version: 1`".into());
    }
    Ok(preset)
}

pub fn load(name: &str) -> Result<Preset, String> {
    let path = resolve(name)?;
    let src = fs::read_to_string(&path)
        .map_err(|e| format!("preset {name:?}: cannot read {}: {e}", path.display()))?;
    parse(&src).map_err(|e| format!("{}: {e}", path.display()))
}

pub fn render(name: &str, opts: &Options) -> String {
    let mut out = format!(
        "# duster preset \"{name}\" -- written by: duster --save-preset {name}\n\
         # Run with: duster --preset {name}\n\
         # Keys are the CLI flag names; flags given alongside --preset override them.\n\
         version: 1\n\
         name: {}\n",
        yaml::quote(name)
    );
    for (key, value) in opts.settings() {
        match value {
            Value::Scalar(v) => out.push_str(&format!("{key}: {}\n", yaml::quote(&v))),
            Value::List(items) if items.is_empty() => {}
            Value::List(items) => {
                out.push_str(&format!("{key}:\n"));
                for item in items {
                    out.push_str(&format!("  - {}\n", yaml::quote(&item)));
                }
            }
        }
    }
    out
}

/// Writes the preset, replacing any earlier one of the same name.
pub fn save(name: &str, opts: &Options) -> Result<PathBuf, String> {
    if !valid_name(name) {
        return Err(format!(
            "invalid preset name {name:?} (letters, digits, '.', '_' and '-' only)"
        ));
    }
    let dir = presets_dir()?;
    fs::create_dir_all(&dir).map_err(|e| format!("cannot create {}: {e}", dir.display()))?;
    let path = dir.join(format!("{name}.yaml"));
    fs::write(&path, render(name, opts))
        .map_err(|e| format!("cannot write {}: {e}", path.display()))?;
    Ok(path)
}

/// A preset name and what loading it produced.
pub type Listed = (String, Result<Preset, String>);

/// Every `*.yaml` in the presets directory, sorted, each parsed.
pub fn list() -> Result<Vec<Listed>, String> {
    let dir = presets_dir()?;
    let entries = match fs::read_dir(&dir) {
        Ok(rd) => rd,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(format!("cannot read {}: {e}", dir.display())),
    };
    let mut names: Vec<String> = entries
        .filter_map(|e| e.ok())
        .filter_map(|e| e.file_name().to_str().map(String::from))
        .filter_map(|f| f.strip_suffix(".yaml").map(String::from))
        .collect();
    names.sort();
    Ok(names
        .into_iter()
        .map(|n| {
            let loaded = load(&n);
            (n, loaded)
        })
        .collect())
}

/// `duster presets`: exit 1 if any preset fails to parse.
pub fn print_list() -> Result<i32, String> {
    let dir = presets_dir()?;
    let presets = list()?;
    if presets.is_empty() {
        println!("no presets in {}", dir.display());
        println!("create one by adding --save-preset NAME to a duster command");
        return Ok(0);
    }
    let width = presets.iter().map(|(n, _)| n.len()).max().unwrap_or(0);
    let mut code = 0;
    for (name, loaded) in presets {
        match loaded {
            Ok(p) => {
                let summary = if p.description.is_empty() {
                    p.settings
                        .iter()
                        .map(|(k, v)| format!("{k}={v}"))
                        .collect::<Vec<_>>()
                        .join(" ")
                } else {
                    p.description
                };
                println!("{name:<width$}  {summary}");
            }
            Err(e) => {
                println!("{name:<width$}  INVALID: {e}");
                code = 1;
            }
        }
    }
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
        let text = render("big-ignored", &opts);
        let mut back = Options::default();
        parse(&text).unwrap().apply(&mut back).unwrap();
        assert_eq!(opts, back);
    }

    #[test]
    fn strict_about_version_and_keys() {
        assert!(parse("depth: 2\n").unwrap_err().contains("version"));
        assert!(parse("version: 2\n").unwrap_err().contains("line 1"));
        let err = parse("version: 1\ncolour: red\n").unwrap_err();
        assert!(err.contains("line 2") && err.contains("colour"), "{err}");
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

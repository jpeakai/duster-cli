//! Scan settings. Every setting has one name, used both as the CLI flag
//! (`--min-size 100M`) and as the YAML preset key (`min-size: 100M`), and
//! both routes go through `Options::set`, so the two can never drift apart.

use crate::size;
use glob::Pattern;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sort {
    Size,
    Count,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GitMode {
    /// Count everything; git is never consulted.
    Include,
    /// Count only what git does not ignore.
    Exclude,
    /// Count only what git ignores.
    Only,
}

#[derive(Clone, Debug, PartialEq)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "each bool is one independent CLI switch, mirrored one-to-one by a preset key"
)]
pub struct Options {
    pub path: Option<String>,
    pub depth: usize,
    pub top: usize,
    pub sort: Sort,
    pub gitignored: GitMode,
    pub flat: bool,
    pub exclude: Vec<Pattern>,
    pub min_size: u64,
    pub min_files: u64,
    pub apparent: bool,
    pub cross_device: bool,
    pub json: bool,
    pub verbose: bool,
}

impl Default for Options {
    fn default() -> Self {
        Options {
            path: None,
            depth: 1,
            top: 20,
            sort: Sort::Size,
            gitignored: GitMode::Include,
            flat: false,
            exclude: Vec::new(),
            min_size: 0,
            min_files: 0,
            apparent: false,
            cross_device: false,
            json: false,
            verbose: false,
        }
    }
}

/// A setting's value as written to a preset file.
pub enum Value {
    Scalar(String),
    List(Vec<String>),
}

fn number<T: std::str::FromStr>(key: &str, value: &str) -> Result<T, String> {
    value
        .parse()
        .map_err(|_| format!("{key}: expected a whole number, got {value:?}"))
}

fn boolean(key: &str, value: &str) -> Result<bool, String> {
    match value {
        "true" => Ok(true),
        "false" => Ok(false),
        _ => Err(format!("{key}: expected true or false, got {value:?}")),
    }
}

impl Options {
    /// Applies one setting by name. List settings (`exclude`) accumulate.
    pub fn set(&mut self, key: &str, value: &str) -> Result<(), String> {
        match key {
            "path" => self.path = Some(value.to_string()),
            "depth" => self.depth = number(key, value)?,
            "top" => {
                self.top = number(key, value)?;
                if self.top == 0 {
                    return Err("top: must be at least 1".into());
                }
            }
            "sort" => {
                self.sort = match value {
                    "size" => Sort::Size,
                    "count" => Sort::Count,
                    _ => return Err(format!("sort: expected size or count, got {value:?}")),
                }
            }
            "gitignored" => {
                self.gitignored = match value {
                    "include" => GitMode::Include,
                    "exclude" => GitMode::Exclude,
                    "only" => GitMode::Only,
                    _ => {
                        return Err(format!(
                            "gitignored: expected include, exclude or only, got {value:?}"
                        ));
                    }
                }
            }
            "flat" => self.flat = boolean(key, value)?,
            "exclude" => {
                if value.is_empty() {
                    return Err("exclude: pattern must not be empty".into());
                }
                let pattern = Pattern::new(value)
                    .map_err(|e| format!("exclude: {value:?} is not a valid glob: {e}"))?;
                self.exclude.push(pattern);
            }
            "min-size" => self.min_size = size::parse(value).map_err(|e| format!("{key}: {e}"))?,
            "min-files" => self.min_files = number(key, value)?,
            "apparent" => self.apparent = boolean(key, value)?,
            "cross-device" => self.cross_device = boolean(key, value)?,
            "json" => self.json = boolean(key, value)?,
            "verbose" => self.verbose = boolean(key, value)?,
            _ => return Err(format!("unknown setting {key:?}")),
        }
        Ok(())
    }

    pub fn sort_name(&self) -> &'static str {
        match self.sort {
            Sort::Size => "size",
            Sort::Count => "count",
        }
    }

    pub fn gitignored_name(&self) -> &'static str {
        match self.gitignored {
            GitMode::Include => "include",
            GitMode::Exclude => "exclude",
            GitMode::Only => "only",
        }
    }

    /// Every setting, in preset-file order. Feeding these back through
    /// `set` on a default `Options` reproduces `self`.
    pub fn settings(&self) -> Vec<(&'static str, Value)> {
        let s = |v: String| Value::Scalar(v);
        let mut out = Vec::new();
        if let Some(p) = &self.path {
            out.push(("path", s(p.clone())));
        }
        out.push(("gitignored", s(self.gitignored_name().into())));
        out.push(("flat", s(self.flat.to_string())));
        out.push(("sort", s(self.sort_name().into())));
        out.push(("depth", s(self.depth.to_string())));
        out.push(("top", s(self.top.to_string())));
        out.push(("min-size", s(size::compact(self.min_size))));
        out.push(("min-files", s(self.min_files.to_string())));
        out.push((
            "exclude",
            Value::List(self.exclude.iter().map(ToString::to_string).collect()),
        ));
        out.push(("apparent", s(self.apparent.to_string())));
        out.push(("cross-device", s(self.cross_device.to_string())));
        out.push(("json", s(self.json.to_string())));
        out.push(("verbose", s(self.verbose.to_string())));
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_round_trip_through_set() {
        let mut o = Options::default();
        for (k, v) in [
            ("path", "/tmp/x"),
            ("depth", "3"),
            ("top", "7"),
            ("sort", "count"),
            ("gitignored", "only"),
            ("flat", "true"),
            ("exclude", "*.log"),
            ("exclude", "Library"),
            ("min-size", "100M"),
            ("min-files", "50"),
            ("apparent", "true"),
            ("cross-device", "true"),
            ("json", "true"),
            ("verbose", "true"),
        ] {
            o.set(k, v).unwrap();
        }
        let mut back = Options::default();
        for (k, v) in o.settings() {
            match v {
                Value::Scalar(v) => back.set(k, &v).unwrap(),
                Value::List(items) => items.iter().for_each(|i| back.set(k, i).unwrap()),
            }
        }
        assert_eq!(o, back);
    }

    #[test]
    fn rejects_bad_values() {
        let mut o = Options::default();
        assert!(o.set("depth", "deep").is_err());
        assert!(o.set("top", "0").is_err());
        assert!(o.set("sort", "name").is_err());
        assert!(o.set("gitignored", "maybe").is_err());
        assert!(o.set("flat", "yes").is_err());
        assert!(o.set("colour", "red").is_err());
        assert!(o.set("exclude", "").is_err());
        assert!(o.set("exclude", "[unclosed").is_err());
    }
}

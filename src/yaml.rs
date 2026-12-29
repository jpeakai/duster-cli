//! A deliberately small YAML subset, enough for preset files and nothing
//! more (duster carries no third-party parser):
//!
//! ```yaml
//! # comment
//! key: scalar            # plain, 'single-quoted' or "double-quoted"
//! list:
//!   - item
//! inline: [a, 'b c']
//! ```
//!
//! Anything else (nested mappings, anchors, block scalars, flow mappings)
//! is rejected with the line number rather than guessed at. Everything
//! this module writes is also valid for a full YAML parser.

#[derive(Debug, PartialEq)]
pub struct Entry {
    pub key: String,
    pub value: String,
    pub line: usize,
}

/// Parses a document into ordered `key, value` entries. A list yields one
/// entry per item, all under the list's key.
pub fn parse(src: &str) -> Result<Vec<Entry>, String> {
    let mut out = Vec::new();
    let mut list_key: Option<String> = None;
    for (i, raw) in src.lines().enumerate() {
        let line = i + 1;
        let text = strip_comment(raw).trim_end();
        let trimmed = text.trim_start();
        if trimmed.is_empty() || trimmed == "---" {
            continue;
        }
        if trimmed == "-" || trimmed.starts_with("- ") {
            let key = list_key
                .clone()
                .ok_or_else(|| format!("line {line}: list item without a `key:` above it"))?;
            let value = scalar(trimmed[1..].trim(), line)?;
            out.push(Entry { key, value, line });
            continue;
        }
        if text.len() != trimmed.len() {
            return Err(format!("line {line}: nested mappings are not supported"));
        }
        let (key, rest) = trimmed
            .split_once(':')
            .ok_or_else(|| format!("line {line}: expected `key: value`"))?;
        let key = key.trim();
        if key.is_empty()
            || !key
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
        {
            return Err(format!("line {line}: invalid key {key:?}"));
        }
        if !rest.is_empty() && !rest.starts_with(' ') {
            return Err(format!("line {line}: expected a space after `{key}:`"));
        }
        let rest = rest.trim();
        if rest.is_empty() {
            list_key = Some(key.to_string());
            continue;
        }
        list_key = None;
        if let Some(inner) = rest.strip_prefix('[') {
            let inner = inner
                .strip_suffix(']')
                .ok_or_else(|| format!("line {line}: inline list must close with `]`"))?;
            for item in split_items(inner) {
                let value = scalar(item.trim(), line)?;
                out.push(Entry {
                    key: key.to_string(),
                    value,
                    line,
                });
            }
        } else {
            let value = scalar(rest, line)?;
            out.push(Entry {
                key: key.to_string(),
                value,
                line,
            });
        }
    }
    Ok(out)
}

/// Removes a trailing `# comment`, honouring quotes.
fn strip_comment(line: &str) -> &str {
    let mut quote: Option<char> = None;
    let mut prev_space = true; // a comment needs whitespace before its `#`
    let mut can_open = true; // a quote opens only at the start of a value
    let mut escaped = false;
    for (i, c) in line.char_indices() {
        if escaped {
            escaped = false;
            continue;
        }
        let mut closed = false;
        match quote {
            Some('"') if c == '\\' => escaped = true,
            Some(q) if c == q => {
                quote = None;
                closed = true;
            }
            Some(_) => {}
            None if c == '#' && prev_space => return &line[..i],
            None if (c == '"' || c == '\'') && can_open => quote = Some(c),
            None => {}
        }
        prev_space = c.is_whitespace();
        // `''` inside a single-quoted string closes and reopens it.
        can_open = prev_space || c == '[' || c == ',' || closed;
    }
    line
}

/// Splits the inside of `[a, 'b, c']` on commas outside quotes.
fn split_items(inner: &str) -> Vec<&str> {
    let mut items = Vec::new();
    let mut quote: Option<char> = None;
    let mut start = 0;
    for (i, c) in inner.char_indices() {
        match quote {
            Some(q) if c == q => quote = None,
            Some(_) => {}
            None if c == '"' || c == '\'' => quote = Some(c),
            None if c == ',' => {
                items.push(&inner[start..i]);
                start = i + 1;
            }
            None => {}
        }
    }
    if !inner[start..].trim().is_empty() {
        items.push(&inner[start..]);
    }
    items
}

fn scalar(s: &str, line: usize) -> Result<String, String> {
    if let Some(body) = s.strip_prefix('\'') {
        let inner = body
            .strip_suffix('\'')
            .ok_or_else(|| format!("line {line}: unterminated single-quoted string"))?;
        return Ok(inner.replace("''", "'"));
    }
    if let Some(body) = s.strip_prefix('"') {
        let inner = body
            .strip_suffix('"')
            .filter(|b| !b.ends_with('\\') || b.ends_with("\\\\"))
            .ok_or_else(|| format!("line {line}: unterminated double-quoted string"))?;
        let mut out = String::new();
        let mut chars = inner.chars();
        while let Some(c) = chars.next() {
            if c != '\\' {
                out.push(c);
                continue;
            }
            match chars.next() {
                Some('\\') => out.push('\\'),
                Some('"') => out.push('"'),
                other => {
                    return Err(format!(
                        "line {line}: unsupported escape \\{} (only \\\\ and \\\" are)",
                        other.map(String::from).unwrap_or_default()
                    ))
                }
            }
        }
        return Ok(out);
    }
    if s.is_empty() {
        return Err(format!("line {line}: empty value"));
    }
    if s.starts_with(['|', '>', '{', '&', '*', '!', '%', '@', '`', '[']) {
        return Err(format!(
            "line {line}: {s:?} must be quoted (plain values cannot start with {:?})",
            s.chars().next().unwrap()
        ));
    }
    Ok(s.to_string())
}

/// Renders a value so that both this parser and a full YAML parser read it
/// back as the same string.
pub fn quote(s: &str) -> String {
    let plain = !s.is_empty()
        && s.chars()
            .all(|c| c.is_ascii_alphanumeric() || "_./~+-".contains(c))
        && !s.starts_with('-')
        && s != "~";
    if plain {
        s.to_string()
    } else {
        format!("'{}'", s.replace('\'', "''"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pairs(src: &str) -> Vec<(String, String)> {
        parse(src)
            .unwrap()
            .into_iter()
            .map(|e| (e.key, e.value))
            .collect()
    }

    fn p(k: &str, v: &str) -> (String, String) {
        (k.to_string(), v.to_string())
    }

    #[test]
    fn scalars_lists_and_comments() {
        let src = "# header\nversion: 1\nname: big  # trailing\n\nexclude:\n  - '*.log'\n  - \"a b\"\n  - plain#not-comment\ninline: [x, 'y, z', \"w\"]\npath: ~/code\n";
        assert_eq!(
            pairs(src),
            vec![
                p("version", "1"),
                p("name", "big"),
                p("exclude", "*.log"),
                p("exclude", "a b"),
                p("exclude", "plain#not-comment"),
                p("inline", "x"),
                p("inline", "y, z"),
                p("inline", "w"),
                p("path", "~/code"),
            ]
        );
    }

    #[test]
    fn quoting_details() {
        assert_eq!(pairs("a: 'it''s # here'"), vec![p("a", "it's # here")]);
        assert_eq!(pairs(r#"a: "q\"uo\\te""#), vec![p("a", r#"q"uo\te"#)]);
        assert_eq!(pairs("a: /x:y"), vec![p("a", "/x:y")]);
        assert_eq!(pairs("a: []"), vec![]);
        assert_eq!(pairs("a:\n"), vec![]);
    }

    #[test]
    fn line_numbers_in_errors() {
        assert!(parse("a: 1\n  b: 2").unwrap_err().starts_with("line 2:"));
        assert!(parse("- orphan").unwrap_err().starts_with("line 1:"));
        assert!(parse("a: *.log").unwrap_err().contains("must be quoted"));
        assert!(parse("a: 'open").unwrap_err().contains("unterminated"));
        assert!(parse("a: [x").unwrap_err().contains("]"));
        assert!(parse("just words").is_err());
        assert!(parse("a:b").is_err());
        assert!(parse("a: {b: c}").is_err());
    }

    #[test]
    fn quote_round_trips() {
        for v in [
            "plain",
            "~/code",
            "*.log",
            "a b",
            "it's",
            "-n",
            "",
            "~",
            "x: y",
            "a#b",
            " lead",
            "100M",
            "[x]",
            "say \"hi\"",
        ] {
            let doc = format!("k: {}\nl:\n  - {}\n", quote(v), quote(v));
            assert_eq!(pairs(&doc), vec![p("k", v), p("l", v)], "value {v:?}");
        }
        assert_eq!(quote("~/code"), "~/code");
        assert_eq!(quote("*.log"), "'*.log'");
    }
}

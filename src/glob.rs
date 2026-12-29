//! Minimal wildcard matching for `--exclude`: `*` matches any run of
//! characters (including `/`), `?` matches exactly one.

pub fn matches(pattern: &str, text: &str) -> bool {
    let p: Vec<char> = pattern.chars().collect();
    let t: Vec<char> = text.chars().collect();
    let (mut pi, mut ti) = (0, 0);
    let mut star: Option<(usize, usize)> = None;
    while ti < t.len() {
        if pi < p.len() && (p[pi] == '?' || p[pi] == t[ti]) {
            pi += 1;
            ti += 1;
        } else if pi < p.len() && p[pi] == '*' {
            star = Some((pi, ti));
            pi += 1;
        } else if let Some((sp, st)) = star {
            pi = sp + 1;
            ti = st + 1;
            star = Some((sp, st + 1));
        } else {
            return false;
        }
    }
    p[pi..].iter().all(|c| *c == '*')
}

#[cfg(test)]
mod tests {
    use super::matches;

    #[test]
    fn wildcards() {
        assert!(matches("node_modules", "node_modules"));
        assert!(!matches("node_modules", "node_modules2"));
        assert!(matches("*.log", "debug.log"));
        assert!(!matches("*.log", "debug.log.gz"));
        assert!(matches("a?c", "abc"));
        assert!(!matches("a?c", "ac"));
        assert!(matches("*", ""));
        assert!(matches("vendor/*", "vendor/x/y"));
        assert!(matches("*cache*", ".pytest_cache"));
        assert!(!matches("", "x"));
    }
}

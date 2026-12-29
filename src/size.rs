//! Byte-size parsing and formatting (binary units, like `du -h`).

const UNITS: [&str; 5] = ["B", "K", "M", "G", "T"];

/// `1536` becomes `1.5K`.
pub fn human(bytes: u64) -> String {
    if bytes < 1024 {
        return format!("{bytes}B");
    }
    let mut v = bytes as f64;
    let mut u = 0;
    while v >= 1024.0 && u < UNITS.len() - 1 {
        v /= 1024.0;
        u += 1;
    }
    if v >= 100.0 {
        format!("{v:.0}{}", UNITS[u])
    } else {
        format!("{v:.1}{}", UNITS[u])
    }
}

/// Parses `4096`, `512K`, `1.5G`, `100MB`, `2GiB` (case-insensitive, 1024-based).
pub fn parse(s: &str) -> Result<u64, String> {
    let bad = || format!("invalid size {s:?} (examples: 4096, 512K, 100M, 1.5G)");
    let upper = s.trim().to_ascii_uppercase();
    let body = upper
        .strip_suffix("IB")
        .or_else(|| upper.strip_suffix('B'))
        .unwrap_or(&upper);
    let (number, shift) = match body.chars().last() {
        Some(c) if c.is_ascii_alphabetic() => {
            let unit = UNITS.iter().position(|u| u.starts_with(c) && *u != "B");
            (&body[..body.len() - 1], 10 * unit.ok_or_else(bad)? as u32)
        }
        _ => (body, 0),
    };
    let value: f64 = number.trim().parse().map_err(|_| bad())?;
    if !value.is_finite() || value < 0.0 {
        return Err(bad());
    }
    Ok((value * (1u64 << shift) as f64) as u64)
}

/// The shortest exact spelling: `104857600` becomes `100M`, `1000` stays `1000`.
pub fn compact(bytes: u64) -> String {
    for u in (1..UNITS.len()).rev() {
        let unit = 1u64 << (10 * u);
        if bytes > 0 && bytes.is_multiple_of(unit) {
            return format!("{}{}", bytes / unit, UNITS[u]);
        }
    }
    bytes.to_string()
}

/// `1234567` becomes `1,234,567`.
pub fn commas(n: u64) -> String {
    let digits = n.to_string();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3);
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn human_sizes() {
        assert_eq!(human(0), "0B");
        assert_eq!(human(1023), "1023B");
        assert_eq!(human(1536), "1.5K");
        assert_eq!(human(200 * 1024 * 1024), "200M");
        assert_eq!(human(3 * 1024 * 1024 * 1024), "3.0G");
    }

    #[test]
    fn parse_sizes() {
        assert_eq!(parse("4096").unwrap(), 4096);
        assert_eq!(parse("512K").unwrap(), 512 * 1024);
        assert_eq!(parse("100mb").unwrap(), 100 * 1024 * 1024);
        assert_eq!(parse("2GiB").unwrap(), 2 * 1024 * 1024 * 1024);
        assert_eq!(parse("1.5G").unwrap(), 1024 * 1024 * 1024 * 3 / 2);
        assert_eq!(parse("10B").unwrap(), 10);
        assert!(parse("big").is_err());
        assert!(parse("-1").is_err());
        assert!(parse("5X").is_err());
        assert!(parse("").is_err());
    }

    #[test]
    fn compact_round_trips() {
        for n in [0, 1000, 1024, 100 * 1024 * 1024, 3 << 30, 1025] {
            assert_eq!(parse(&compact(n)).unwrap(), n);
        }
        assert_eq!(compact(100 * 1024 * 1024), "100M");
    }

    #[test]
    fn comma_grouping() {
        assert_eq!(commas(0), "0");
        assert_eq!(commas(999), "999");
        assert_eq!(commas(1000), "1,000");
        assert_eq!(commas(1234567), "1,234,567");
    }
}

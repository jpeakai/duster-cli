//! Byte-size parsing and formatting (binary units, like `du -h`).

const UNITS: [&str; 5] = ["B", "K", "M", "G", "T"];

/// A byte count as a float, for display arithmetic only.
#[expect(
    clippy::cast_precision_loss,
    reason = "sizes are shown to three significant figures; f64 holds 15"
)]
pub fn approx(bytes: u64) -> f64 {
    bytes as f64
}

/// `1536` becomes `1.5K`.
pub fn human(bytes: u64) -> String {
    if bytes < 1024 {
        return format!("{bytes}B");
    }
    let mut v = approx(bytes);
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
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "the value is checked finite and non-negative; a fractional byte rounds down and an absurdly large size saturates"
)]
pub fn parse(s: &str) -> Result<u64, String> {
    let bad = || format!("invalid size {s:?} (examples: 4096, 512K, 100M, 1.5G)");
    let upper = s.trim().to_ascii_uppercase();
    let body = upper
        .strip_suffix("IB")
        .or_else(|| upper.strip_suffix('B'))
        .unwrap_or(&upper);
    let (number, shift) = match body.chars().last() {
        Some(c) if c.is_ascii_alphabetic() => {
            // K is 2^10, M is 2^20, and so on up the table.
            let shift = (10..)
                .step_by(10)
                .zip(&UNITS[1..])
                .find_map(|(shift, unit)| unit.starts_with(c).then_some(shift));
            (&body[..body.len() - 1], shift.ok_or_else(bad)?)
        }
        _ => (body, 0u32),
    };
    let value: f64 = number.trim().parse().map_err(|_| bad())?;
    if !value.is_finite() || value < 0.0 {
        return Err(bad());
    }
    Ok((value * approx(1u64 << shift)) as u64)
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
        assert_eq!(commas(1_234_567), "1,234,567");
    }
}

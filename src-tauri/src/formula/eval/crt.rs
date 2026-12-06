//! Behaviors of the C runtime that the original DLL inherits and that show up
//! in its results. Reproduced here so values match what SDX displayed.

/// `atoi` in MSVCR100, which the DLL links: skips whitespace, takes an optional
/// sign and the leading digits, and saturates at the `i32` limits.
pub fn atoi(s: &str) -> i32 {
    let s = s.trim_start();
    let (negative, digits) = match s.as_bytes().first() {
        Some(b'-') => (true, &s[1..]),
        Some(b'+') => (false, &s[1..]),
        _ => (false, s),
    };
    let magnitude = digits
        .bytes()
        .take_while(u8::is_ascii_digit)
        .fold(0i64, |acc, d| (acc * 10 + (d - b'0') as i64).min(1 << 32));
    let value = if negative { -magnitude } else { magnitude };
    value.clamp(i32::MIN as i64, i32::MAX as i64) as i32
}

/// `strtoul(s, NULL, 10)` on a digits-only operand: empty gives 0 and values
/// above `u32::MAX` saturate.
pub fn strtoul10(s: &str) -> u32 {
    s.bytes()
        .take_while(u8::is_ascii_digit)
        .try_fold(0u32, |acc, d| acc.checked_mul(10)?.checked_add((d - b'0') as u32))
        .unwrap_or(u32::MAX)
}

/// `strtol(s, NULL, 16)`: the leading hex digits, ignoring anything after the
/// first character that is not one. Saturates at `i32::MAX`.
pub fn strtol16(s: &str) -> i32 {
    s.chars()
        .map_while(|c| c.to_digit(16))
        .try_fold(0i32, |acc, d| acc.checked_mul(16)?.checked_add(d as i32))
        .unwrap_or(i32::MAX)
}

/// `atof`: parses the longest numeric prefix, 0.0 if there is none.
pub fn atof(s: &str) -> f64 {
    let s = s.trim_start();
    let b = s.as_bytes();
    let mut end = 0;
    let digits = |from: usize| b[from..].iter().take_while(|c| c.is_ascii_digit()).count();
    if matches!(b.first(), Some(b'+' | b'-')) {
        end += 1;
    }
    let int_digits = digits(end);
    end += int_digits;
    let mut frac_digits = 0;
    if b.get(end) == Some(&b'.') {
        frac_digits = digits(end + 1);
        end += 1 + frac_digits;
    }
    if int_digits + frac_digits == 0 {
        return 0.0;
    }
    if matches!(b.get(end), Some(b'e' | b'E')) {
        let mut e = end + 1;
        if matches!(b.get(e), Some(b'+' | b'-')) {
            e += 1;
        }
        let exp_digits = digits(e);
        if exp_digits > 0 {
            end = e + exp_digits;
        }
    }
    s[..end].parse().unwrap_or(0.0)
}

/// `sprintf("%.*f", decimals, x)` as the old Microsoft CRT prints it: the
/// value is first converted to 17 significant digits and then rounded half
/// away from zero. That differs from exact formatting, e.g. 44.5 prints as
/// "45" and 1.5605 as "1.561" at three decimals.
pub fn format_fixed(x: f64, decimals: usize) -> String {
    if !x.is_finite() {
        return x.to_string();
    }
    let sci = format!("{:.16e}", x.abs());
    let (mantissa, exp) = sci.split_once('e').unwrap();
    let exp: i32 = exp.parse().unwrap();
    let digits: Vec<u8> = mantissa.bytes().filter(u8::is_ascii_digit).map(|d| d - b'0').collect();

    // value = digits × 10^(exp - 16); we want round(value × 10^decimals).
    let shift = exp - 16 + decimals as i32;
    let scaled: Vec<u8> = if shift >= 0 {
        digits.iter().copied().chain(std::iter::repeat(0).take(shift as usize)).collect()
    } else {
        let drop = (-shift) as usize;
        if drop > digits.len() {
            vec![0]
        } else {
            let keep = digits.len() - drop;
            let mut kept = digits[..keep].to_vec();
            if digits[keep] >= 5 {
                let mut i = kept.len();
                loop {
                    if i == 0 {
                        kept.insert(0, 1);
                        break;
                    }
                    i -= 1;
                    if kept[i] == 9 {
                        kept[i] = 0;
                    } else {
                        kept[i] += 1;
                        break;
                    }
                }
            }
            if kept.is_empty() { vec![0] } else { kept }
        }
    };

    let mut text: String = scaled.iter().map(|d| (b'0' + d) as char).collect();
    let text_trimmed = text.trim_start_matches('0');
    text = if text_trimmed.is_empty() { "0".to_string() } else { text_trimmed.to_string() };
    while text.len() <= decimals {
        text.insert(0, '0');
    }
    let point = text.len() - decimals;
    let mut out = String::new();
    if x.is_sign_negative() {
        out.push('-');
    }
    out.push_str(&text[..point]);
    if decimals > 0 {
        out.push('.');
        out.push_str(&text[point..]);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn atoi_saturates() {
        assert_eq!(atoi("123abc"), 123);
        assert_eq!(atoi("-5"), -5);
        assert_eq!(atoi(""), 0);
        assert_eq!(atoi("0FF"), 0);
        assert_eq!(atoi("4294967295"), i32::MAX);
        assert_eq!(atoi("-4294967295"), i32::MIN);
        assert_eq!(atoi("99999999999999999999999"), i32::MAX);
    }

    #[test]
    fn strtoul_and_strtol() {
        assert_eq!(strtoul10(""), 0);
        assert_eq!(strtoul10("42"), 42);
        assert_eq!(strtoul10("99999999999"), u32::MAX);
        assert_eq!(strtol16("00$01"), 0);
        assert_eq!(strtol16("1F"), 0x1F);
        assert_eq!(strtol16("ZZ"), 0);
    }

    #[test]
    fn atof_takes_the_numeric_prefix() {
        assert_eq!(atof("12.5abc"), 12.5);
        assert_eq!(atof("-0.5"), -0.5);
        assert_eq!(atof(".5"), 0.5);
        assert_eq!(atof("abc"), 0.0);
        assert_eq!(atof("1e3x"), 1000.0);
        assert_eq!(atof("1e"), 1.0);
    }

    #[test]
    fn format_fixed_rounds_half_away_on_17_digits() {
        assert_eq!(format_fixed(44.5, 0), "45");
        assert_eq!(format_fixed(1.5605, 3), "1.561");
        assert_eq!(format_fixed(9830.25, 1), "9830.3");
        assert_eq!(format_fixed(0.0, 2), "0.00");
        assert_eq!(format_fixed(-0.75, 1), "-0.8");
        assert_eq!(format_fixed(5.0, 6), "5.000000");
        assert_eq!(format_fixed(0.000003121, 6), "0.000003");
        assert_eq!(format_fixed(0.0000004, 6), "0.000000");
        assert_eq!(format_fixed(0.0000005, 6), "0.000000"); // 4.99999999999999977e-07
        assert_eq!(format_fixed(0.0000015, 6), "0.000002");
        assert_eq!(format_fixed(999.9996, 3), "1000.000");
        assert_eq!(format_fixed(123456789.0, 0), "123456789");
    }
}

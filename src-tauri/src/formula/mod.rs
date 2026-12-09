//! Evaluation of `Parameter`/`Info` rows into human-readable values.
//!
//! Each `Parameter`/`Info` row has a `local_id` string (e.g. `"$19 $27"`)
//! naming one or more K-Line requests to issue (see
//! [`crate::kwp::read_multi_local_id`]), plus a `data_type` and an optional
//! `formula` describing how to turn the concatenated response bytes into a
//! value:
//!
//! - `data_type == "lookup"`: the formula column is unused; instead each
//!   candidate value has a row in `parameter_lookup_entries`/
//!   `fault_detail_lookup_entries` with a `condition` string (e.g.
//!   `"(b{0} & $0F) ?==$04"`) evaluated via [`eval_check`] against
//!   the response bytes; the first matching row's `label` is the result.
//!   This matches SDX's `ID_TYPE == 0` (informative) parameters.
//! - `data_type == "float"`: formula is evaluated via [`eval_value`]
//!   wrapped as `f(...)`, formatted to `decimals` places.
//! - `data_type` anything else with a formula (`int`, `hex`, `binary`): formula
//!   is evaluated via `eval_value` wrapped as `i(...)`.
//! - `data_type == "ascii"`: response bytes decoded as best-effort ASCII text
//!   (matches how SDX renders raw byte buffers for VIN-like fields).
//! - `data_type == "date"`: response bytes decoded via [`decode_date_bytes`]
//!   (used for Info's `@c`-prefixed rows and the `ID_INFO == 9` row, which is
//!   always a date regardless of prefix).
//! - `data_type == "hex"` with a blank/missing formula (Info's `@b`-prefixed
//!   rows): rendered via [`format_hex_bytes`] — uppercase, space-separated
//!   byte pairs with no `0x` prefix (matches SDX's display format).
//! - Blank/missing formula otherwise (a genuinely-blank Parameter
//!   `FORMULA_READ`): SDX shows `"No Conversion Formula! Received <hex>"`,
//!   using the same [`format_hex_bytes`] convention.

pub mod eval;

use crate::kwp;
use crate::transport::KwpTransport;

/// SDX's `INFOs` table has no `LOCAL_ID` column at all — only `ID_INFO`,
/// `COD_NAME`, and `FORMULA` (e.g. `"@a($1A $91)"` or, for ~140 rows,
/// `"@a(2-12)"` with no `$` tokens at all). SDX builds the request in one of
/// two ways:
///
/// - For ECUs whose Info rows *all* contain `$` tokens, those tokens are
///   parsed literally (byte-for-byte) out of `FORMULA` and sent as one raw
///   request — this applies uniformly whether the embedded SID is `$1A`
///   (`ReadEcuIdentification`), `$21` (`ReadDataByLocalIdentifier`), or `$22`
///   (`ReadDataByCommonIdentifier`); no special-casing between them.
/// - Whenever *any* row lacks a `$` token, the whole ECU falls back to a
///   per-row scheme that ignores `FORMULA`'s text for request-building
///   entirely and instead computes the request positionally from the row's
///   own `ID_INFO` as `[$1A, $90 + ID_INFO]`.
///
/// Either way, `FORMULA`'s leading `@x` prefix selects display type: `a`/`v`
/// → ASCII text; `b` → hex bytes; `c` → date. `ID_INFO == 9` is a hard
/// override that always forces date decoding regardless of the prefix
/// character (it is checked before the prefix is looked at). The parenthesized text after the prefix may
/// additionally specify a `start[-end]` byte range to slice out of the
/// response (relative to the first true data byte, i.e. right after the
/// 2-byte echo header); no range present means a single byte at that base
/// offset.
pub fn derive_info_request(
    formula: &str,
    info_id: i64,
) -> Result<(String, &'static str, (usize, usize)), String> {
    let chars: Vec<char> = formula.chars().collect();
    let mut tokens = Vec::new();
    let mut i = 0;
    while i + 2 < chars.len() {
        if chars[i] == '$' && chars[i + 1].is_ascii_hexdigit() && chars[i + 2].is_ascii_hexdigit() {
            tokens.push(format!("${}{}", chars[i + 1], chars[i + 2]));
            i += 3;
        } else {
            i += 1;
        }
    }
    let data_type = if info_id == 9 {
        "date"
    } else {
        match formula.as_bytes().get(1) {
            Some(b'a') | Some(b'v') => "ascii",
            Some(b'c') => "date",
            _ => "hex",
        }
    };
    let local_id = if tokens.is_empty() {
        let sub_option = 0x90u32 + info_id as u32;
        if sub_option > 0xFF {
            return Err(format!(
                "cannot derive Info request for info_id {info_id}: $90 + info_id overflows a byte"
            ));
        }
        format!("$1A ${sub_option:02X}")
    } else {
        tokens.join(" ")
    };
    let range = parse_range(formula);
    Ok((local_id, data_type, range))
}

/// Parses the optional `start[-end]` byte-range from an Info row's `FORMULA`
/// text, e.g. `"@a(2-12)"` → `(2, 12)`, `"@a($1A $91)"` → `(0, 0)` (no digits
/// before the first non-digit `$`/`)`, so `start == end == 0`: a single byte
/// at the base offset). Parses leading digits, stopping at the first
/// non-digit character, for `start`, and the same after the first `-` (if
/// any) for `end`.
fn parse_range(formula: &str) -> (usize, usize) {
    let body = formula.get(3..).unwrap_or("");
    let start = leading_digits(body);
    let end = match body.find('-') {
        Some(idx) => leading_digits(&body[idx + 1..]),
        None => start,
    };
    (start, end)
}

fn leading_digits(s: &str) -> usize {
    let digits: String = s.chars().take_while(|c| c.is_ascii_digit()).collect();
    digits.parse().unwrap_or(0)
}

/// A candidate lookup-table row: `condition` is an `eval_check`-compatible
/// string like `"(b{0} & $0F) ?==$04"`; `label` is the human string to show
/// when it matches.
pub struct LookupCandidate<'a> {
    pub condition: &'a str,
    pub label: &'a str,
}

/// Read and evaluate a Parameter/Info-style row over an open connection.
///
/// `local_id` is the row's `LOCAL_ID` string (e.g. `"$19 $27"`); `data_type`
/// is the row's `data_type` column; `formula` is the row's `formula` column
/// (may be blank/`None`); `decimals` controls float formatting; `lookups` are
/// the candidate rows for `data_type == "lookup"` (ignored otherwise).
pub fn evaluate(
    kline: &mut dyn KwpTransport,
    local_id: &str,
    data_type: &str,
    formula: Option<&str>,
    decimals: i64,
    lookups: &[LookupCandidate],
) -> Result<String, String> {
    let ids = kwp::parse_local_id_tokens(local_id)?;
    if ids.is_empty() {
        return Err(format!("no $-prefixed tokens found in local_id {local_id:?}"));
    }
    let data = kwp::read_multi_local_id(kline, &ids)?;
    evaluate_from_bytes(&data, data_type, formula, decimals, lookups)
}

/// Read and evaluate an Info-tab row whose `local_id` was recovered via
/// [`derive_info_request`] (i.e. `"$1A $91"`-style tokens that together form
/// one *raw* KWP request, not one `ReadDataByLocalIdentifier` argument per
/// token).
///
/// The request is sent as the bare two-byte payload `[$1A, $90 + ID_INFO]`
/// (SID `0x1A` = `ReadEcuIdentification`, not wrapped in SID `0x21` like
/// Parameters/RLIs are) — the same "send tokens as one raw payload" shape
/// [`kwp::run_bare_local_id_request`] already implements for bare
/// procedures. The positive response echoes the SID (`+0x40`) and the
/// sub-option byte before the actual identification data, so we strip the
/// leading 2 bytes here exactly like [`kwp::read_data_by_local_id`] strips
/// `[0x61, local_id]` for Parameters.
/// `range` is the FORMULA-derived `(start, end)` byte range (inclusive) —
/// see [`derive_info_request`]/[`parse_range`] — used only as an *expected
/// width* (`end - start + 1`) sanity check, not as absolute slice indices.
///
/// Hardware testing (ECU 210, STEERING WHEEL NODE [NVO]) showed that
/// FORMULA's `(start, end)` numbers do not index into this row's own
/// response the way SDX's original handling does (it indexes into a shared,
/// reused device buffer whose reuse semantics don't translate to opensdx's
/// fresh-per-request response buffers). Instead, every response's real-data length already exactly
/// matches the expected width. So the entire real-data body (everything
/// after the 2-byte echo header) is used as the value; a length mismatch is
/// only logged as a warning, never a hard error, so a truncated/short
/// response still decodes whatever bytes did arrive.
pub fn evaluate_bare(
    kline: &mut dyn KwpTransport,
    local_id: &str,
    data_type: &str,
    range: (usize, usize),
) -> Result<String, String> {
    let resp = kwp::run_bare_local_id_request(kline, local_id)?;
    evaluate_bare_response(&resp, data_type, range)
}

/// Same as [`evaluate_bare`], but operates on an already-received raw
/// response (including its 2-byte echo header). Split out for unit testing.
fn evaluate_bare_response(
    resp: &[u8],
    data_type: &str,
    range: (usize, usize),
) -> Result<String, String> {
    if resp.len() < 2 {
        return Err(format!(
            "Info response too short ({} bytes): {}",
            resp.len(),
            hex::encode(resp),
        ));
    }
    let data = &resp[2..];
    let (start, end) = range;
    let expected_len = end.saturating_sub(start) + 1;
    if data.len() != expected_len {
        log::warn!(
            "Info response length mismatch: FORMULA range ({start}-{end}) expects {expected_len} byte(s), got {} ({})",
            data.len(),
            hex::encode_upper(data),
        );
    }
    evaluate_from_bytes(data, data_type, None, 0, &[])
}

/// Scans a formula string for all `{...}` bracket groups (as used by
/// `b{...}`/`s{...}` buffer-access patterns) and returns the minimum buffer
/// length required to satisfy the largest offset referenced, or `None` if
/// the formula has no bracket groups (nothing to pad for). Mirrors
/// `eval::buffer::parse_buffer_pattern`'s supported syntax (bare,
/// comma-separated integers only — no arithmetic expressions).
///
/// SDX's real ECUs sometimes have a genuine width mismatch between the
/// response an ECU actually sends and the number of bytes `FORMULA_READ`
/// references (e.g. `RLIs.LOCAL_ID="$2A", FORMULA_READ="s{1,0}"` needs 2
/// bytes but the ECU only ever replies with 1). SDX does no bounds-checking
/// on these offsets and reads whatever is in an internal shared buffer. We
/// can't (and shouldn't) replicate that undefined read, but we can replicate
/// its practical effect — SDX never hard-errors here — via a well-defined,
/// safe zero-pad up to exactly the width the formula needs.
fn required_len(formula: &str) -> Option<usize> {
    let mut max_offset: Option<usize> = None;
    let mut chars = formula.chars().peekable();
    while let Some(c) = chars.next() {
        if c != '{' {
            continue;
        }
        let mut group = String::new();
        for c2 in chars.by_ref() {
            if c2 == '}' {
                break;
            }
            group.push(c2);
        }
        for part in group.split(',') {
            if let Ok(n) = part.trim().parse::<usize>() {
                max_offset = Some(max_offset.map_or(n, |m| m.max(n)));
            }
        }
    }
    max_offset.map(|n| n + 1)
}

/// Formats bytes the way SDX displays them: uppercase two-digit hex per byte,
/// single-space-separated, no `0x` prefix (e.g. `[0x9D, 0x07]` → `"9D 07"`).
fn format_hex_bytes(data: &[u8]) -> String {
    data.iter().map(|b| format!("{b:02X}")).collect::<Vec<_>>().join(" ")
}

/// Decodes a packed-BCD byte to its decimal value (e.g. `0x12` → `12`), or
/// `-1` if either nibble isn't a valid BCD digit (0-9).
fn bcd_decode_byte(b: u8) -> i32 {
    let hi = b >> 4;
    let lo = b & 0x0F;
    if hi > 9 || lo > 9 {
        -1
    } else {
        (hi as i32) * 10 + lo as i32
    }
}

/// Decodes an Info row's date bytes, following SDX's behavior. When exactly 4
/// bytes are given and
/// the first byte is a recognized century marker (`19`/`20` = raw
/// year/month/day; `25`/`32` i.e. `0x19`/`0x20` = BCD-encoded year/month/day
/// once BCD-decoded), decodes a real calendar date, clamping out-of-range
/// components (year → 2000 if outside `[1, 9999]`, month → 1 if outside
/// `[1, 12]`, day → 1 if outside `[1, days_in_month]`) like SDX does, and
/// formats it as a portable `"YYYY-MM-DD"` string (SDX's own formatting is
/// locale-dependent, so this is a deliberate deviation rather than an exact
/// 1:1 port). Otherwise (or for any other byte count) falls back to: each
/// byte BCD-decoded to a 2-digit string (or `"-1"` for an invalid BCD byte), concatenated with no
/// separator.
fn decode_date_bytes(data: &[u8]) -> String {
    if data.len() == 4 {
        match data[0] {
            19 | 20 => {
                let year = data[0] as i32 * 100 + data[1] as i32;
                return format_ymd(year, data[2] as i32, data[3] as i32);
            }
            25 | 32 => {
                let year = bcd_decode_byte(data[0]) * 100 + bcd_decode_byte(data[1]);
                let month = bcd_decode_byte(data[2]);
                let day = bcd_decode_byte(data[3]);
                return format_ymd(year, month, day);
            }
            _ => {}
        }
    }
    data.iter()
        .map(|&b| format!("{:02}", bcd_decode_byte(b)))
        .collect::<Vec<_>>()
        .join("")
}

fn days_in_month(year: i32, month: i32) -> i32 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 => {
            if (year % 4 == 0 && year % 100 != 0) || year % 400 == 0 {
                29
            } else {
                28
            }
        }
        _ => 31,
    }
}

fn format_ymd(year: i32, month: i32, day: i32) -> String {
    let year = if (1..=9999).contains(&year) { year } else { 2000 };
    let month = if (1..=12).contains(&month) { month } else { 1 };
    let day = if (1..=days_in_month(year, month)).contains(&day) { day } else { 1 };
    format!("{year:04}-{month:02}-{day:02}")
}

/// Same as [`evaluate`], but operates on already-read response bytes. Split
/// out for unit testing without a real K-Line connection.
fn evaluate_from_bytes(
    data: &[u8],
    data_type: &str,
    formula: Option<&str>,
    decimals: i64,
    lookups: &[LookupCandidate],
) -> Result<String, String> {
    if data.is_empty() {
        return Err("no data received".to_string());
    }

    // Zero-pad (never truncate) the data up to the widest offset any
    // formula/lookup-condition text below references, so a genuinely
    // short-but-valid ECU response doesn't hard-error — see `required_len`.
    let mut needed = 0usize;
    if data_type == "lookup" {
        for cand in lookups {
            needed = needed.max(required_len(cand.condition).unwrap_or(0));
        }
    } else if let Some(f) = formula {
        needed = required_len(f).unwrap_or(0);
    }
    let padded;
    let data: &[u8] = if needed > data.len() {
        padded = {
            let mut v = data.to_vec();
            v.resize(needed, 0);
            v
        };
        &padded
    } else {
        data
    };

    if data_type == "lookup" {
        for cand in lookups {
            match eval::eval_check("i", cand.condition, data) {
                Ok(true) => return Ok(cand.label.to_string()),
                Ok(false) => continue,
                // SDX treats an unevaluable condition as "not matched" and moves
                // on; the data has a few malformed rows (see the DB corpus test).
                Err(e) => {
                    log::warn!("skipping lookup condition {:?}: {e}", cand.condition);
                    continue;
                }
            }
        }
        return Ok(format!("Unknown (raw: {})", hex::encode_upper(data)));
    }

    if data_type == "ascii" {
        let text: String = data
            .iter()
            .map(|&b| if b.is_ascii_graphic() || b == b' ' { b as char } else { ' ' })
            .collect();
        return Ok(text.trim().to_string());
    }

    if data_type == "date" {
        return Ok(decode_date_bytes(data));
    }

    let formula = match formula {
        Some(f) if !f.trim().is_empty() => f.trim(),
        _ => {
            // Blank formula: Info's `@b`-prefixed rows show plain hex, while
            // a genuinely-blank Parameter FORMULA_READ shows an explanatory
            // message alongside the hex — both use the same byte format.
            return Ok(if data_type == "hex" {
                format_hex_bytes(data)
            } else {
                format!("No Conversion Formula! Received {}", format_hex_bytes(data))
            });
        }
    };

    let wrapped = if data_type == "float" {
        format!("f({formula})")
    } else {
        format!("i({formula})")
    };

    eval::eval_value(&wrapped, data, decimals as i32)
        .map_err(|e| format!("error evaluating formula {formula:?}: {e}"))
}


#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lookup_skips_malformed_condition_and_uses_next_match() {
        let lookups = [
            LookupCandidate { condition: "b{0}&FF ?== $01", label: "malformed" },
            LookupCandidate { condition: "(b{0} & $0F) ?== $01", label: "ok" },
        ];
        let v = evaluate_from_bytes(&[0x01], "lookup", None, 0, &lookups).unwrap();
        assert_eq!(v, "ok");
    }

    #[test]
    fn evaluate_bare_response_uses_entire_body_matching_expected_width() {
        // response = [echoed SID+0x40, echoed sub-option, ...data]; when the
        // body length matches the FORMULA range's expected width exactly
        // (the normal case, confirmed by hardware testing), the whole body
        // is used as the value.
        let resp = [0x5A, 0x91, b'A'];
        let v = evaluate_bare_response(&resp, "ascii", (0, 0)).unwrap();
        assert_eq!(v, "A");
    }

    #[test]
    fn evaluate_bare_response_ignores_range_uses_whole_body_regardless_of_length() {
        // FORMULA's (start, end) numbers don't index into this row's own
        // response (see doc comment on evaluate_bare) — even when the body
        // is longer than the naive range width would imply, the entire body
        // is used, not a slice at absolute (start, end) positions.
        let resp = [0x5A, 0x91, b'A', b'B', b'C'];
        let v = evaluate_bare_response(&resp, "ascii", (0, 0)).unwrap();
        assert_eq!(v, "ABC");
    }

    #[test]
    fn evaluate_bare_response_hex_fallback() {
        let resp = [0x5A, 0x93, 0x01];
        let v = evaluate_bare_response(&resp, "hex", (0, 0)).unwrap();
        assert_eq!(v, "01");
    }

    #[test]
    fn evaluate_bare_response_too_short_errors() {
        let resp = [0x5A];
        assert!(evaluate_bare_response(&resp, "ascii", (0, 0)).is_err());
    }

    #[test]
    fn evaluate_bare_response_short_body_no_longer_errors() {
        // A response shorter than the FORMULA range's expected width (e.g.
        // width 6 expected, only 1 byte actually received) no longer errors
        // — the bytes that did arrive are decoded directly.
        let resp = [0x5A, 0x91, 0x00];
        let v = evaluate_bare_response(&resp, "hex", (0, 5)).unwrap();
        assert_eq!(v, "00");
    }

    #[test]
    fn evaluate_blank_formula_hex_type_shows_plain_hex() {
        // Info's `@b`-prefixed rows: blank formula, data_type "hex".
        let v = evaluate_from_bytes(&[0xDE, 0xAD], "hex", None, 0, &[]).unwrap();
        assert_eq!(v, "DE AD");
    }

    #[test]
    fn evaluate_blank_formula_non_hex_type_shows_message() {
        // A genuinely-blank Parameter FORMULA_READ (not Info's hex fallback).
        let v = evaluate_from_bytes(&[0xDE, 0xAD], "float", None, 0, &[]).unwrap();
        assert_eq!(v, "No Conversion Formula! Received DE AD");
    }

    #[test]
    fn format_hex_bytes_cases() {
        assert_eq!(format_hex_bytes(&[0x07]), "07");
        assert_eq!(format_hex_bytes(&[0x9D, 0x07, 0x01, 0x83, 0xFD]), "9D 07 01 83 FD");
        assert_eq!(format_hex_bytes(&[]), "");
    }

    #[test]
    fn bcd_decode_byte_cases() {
        assert_eq!(bcd_decode_byte(0x12), 12);
        assert_eq!(bcd_decode_byte(0x00), 0);
        assert_eq!(bcd_decode_byte(0x99), 99);
        assert_eq!(bcd_decode_byte(0xAB), -1);
    }

    #[test]
    fn decode_date_bytes_all_zero_falls_back_to_bcd_string() {
        // Matches the observed hardware sample for ECU 210's PRODUCTION DATE
        // (@c(59-62)): data[0]==0 matches neither century check.
        assert_eq!(decode_date_bytes(&[0x00, 0x00, 0x00, 0x00]), "00000000");
    }

    #[test]
    fn decode_date_bytes_raw_year_month_day() {
        assert_eq!(decode_date_bytes(&[20, 25, 6, 15]), "2025-06-15");
    }

    #[test]
    fn decode_date_bytes_bcd_year_month_day() {
        // data[0] == 0x20 == 32 decimal (BCD-decodes to century 20).
        assert_eq!(decode_date_bytes(&[0x20, 0x25, 0x06, 0x15]), "2025-06-15");
    }

    #[test]
    fn decode_date_bytes_non_four_byte_uses_bcd_string_fallback() {
        assert_eq!(decode_date_bytes(&[0x12]), "12");
    }

    #[test]
    fn derive_info_request_info_id_9_forces_date_regardless_of_prefix() {
        let (_, data_type, _) = derive_info_request("@a($1A $99)", 9).unwrap();
        assert_eq!(data_type, "date");
    }

    #[test]
    fn derive_info_request_c_prefix_forces_date() {
        let (_, data_type, _) = derive_info_request("@c(59-62)", 8).unwrap();
        assert_eq!(data_type, "date");
    }

    #[test]
    fn required_len_two_offset_signed_formula() {
        assert_eq!(required_len("s{1,0}"), Some(2));
    }

    #[test]
    fn required_len_single_offset_formula() {
        assert_eq!(required_len("b{0}"), Some(1));
    }

    #[test]
    fn required_len_with_trailing_expression() {
        assert_eq!(required_len("b{0,1} / 78.1"), Some(2));
    }

    #[test]
    fn required_len_no_braces_is_none() {
        assert_eq!(required_len("1"), None);
    }

    #[test]
    fn evaluate_short_response_zero_pads_instead_of_erroring() {
        // Reproduces RLIs.ID_ECU=209/325, LOCAL_ID="$2A", FORMULA_READ="s{1,0}":
        // the ECU only ever sends 1 data byte, but the formula needs 2.
        let v = evaluate_from_bytes(&[0x00], "int", Some("s{1,0}"), 0, &[]).unwrap();
        assert_eq!(v, "0");
    }

    #[test]
    fn evaluate_float_formula() {
        // matches PERCENTAGE CLUTCH WEAR-style single-request formula shape
        let v = evaluate_from_bytes(&[0x01, 0x00], "float", Some("b{0,1} / 78.1"), 2, &[]).unwrap();
        assert_eq!(v, "3.28");
    }

    #[test]
    fn evaluate_lookup_first_match_wins() {
        let lookups = vec![
            LookupCandidate { condition: "(b{0} & $0F) ?==$04", label: "NEUTRAL" },
            LookupCandidate { condition: "(b{0} & $0F) ?==$06", label: "UP" },
        ];
        let v = evaluate_from_bytes(&[0x06], "lookup", None, 0, &lookups).unwrap();
        assert_eq!(v, "UP");
    }

    #[test]
    fn evaluate_lookup_no_match_reports_raw() {
        let lookups = vec![LookupCandidate { condition: "(b{0} & $0F) ?==$04", label: "NEUTRAL" }];
        let v = evaluate_from_bytes(&[0xFF], "lookup", None, 0, &lookups).unwrap();
        assert!(v.starts_with("Unknown"));
        assert!(v.contains("FF"));
    }

    #[test]
    fn evaluate_ascii() {
        let v = evaluate_from_bytes(b"ZFA1", "ascii", None, 0, &[]).unwrap();
        assert_eq!(v, "ZFA1");
    }

    #[test]
    fn derive_info_request_ascii_prefix() {
        let (local_id, data_type, range) = derive_info_request("@a($1A $91)", 1).unwrap();
        assert_eq!(local_id, "$1A $91");
        assert_eq!(data_type, "ascii");
        assert_eq!(range, (0, 0));
    }

    #[test]
    fn derive_info_request_v_prefix_is_ascii() {
        let (_, data_type, _) = derive_info_request("@v($1A $92)", 2).unwrap();
        assert_eq!(data_type, "ascii");
    }

    #[test]
    fn derive_info_request_b_prefix_is_hex() {
        assert_eq!(derive_info_request("@b($1A $93)", 3).unwrap().1, "hex");
    }

    #[test]
    fn derive_info_request_no_dollar_tokens_computes_from_info_id() {
        // matches ECU 204/210-style no-`$` FORMULA rows, e.g. "@a(2-12)":
        // the request is computed positionally from ID_INFO, not FORMULA.
        let (local_id, data_type, range) = derive_info_request("@a(2-12)", 1).unwrap();
        assert_eq!(local_id, "$1A $91");
        assert_eq!(data_type, "ascii");
        assert_eq!(range, (2, 12));
    }

    #[test]
    fn derive_info_request_no_dollar_no_range_defaults_to_single_byte() {
        let (_, _, range) = derive_info_request("@b(7)", 5).unwrap();
        assert_eq!(range, (7, 7));
    }
}

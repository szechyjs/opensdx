//! Generic KWP2000 (ISO 14230-3) service layer over the [`crate::kline`]
//! transport.
//!
//! Ported from `ncr-tools/src-tauri/src/kwp.rs`, stripped of ECU-specific
//! logic (self-calibration local IDs, per-parameter formulas, etc.) — those
//! belong in higher-level, DB-driven code (see later phases) since opensdx
//! is meant to support any K-Line ECU in `opensdx.sqlite`, not just one.
//!
//! # Services implemented
//!
//! | SID  | Service                       |
//! |------|-------------------------------|
//! | 0x10 | StartDiagnosticSession        |
//! | 0x21 | ReadDataByLocalIdentifier     |
//! | 0x3E | TesterPresent                 |
//!
//! Positive response SID = request SID | 0x40.
//! Negative response format: `[0x7F, request_sid, NRC]`.
//!
//! # LOCAL_ID string parsing
//!
//! SDX (and the SDx.sqlite database this project is built from) encodes
//! wire requests as `LOCAL_ID` strings like `"$31 $C0"` or `"$19 $27 5"`.
//! Each `$XX` token is a *separate* request; bare numerals without a `$` prefix are not requests
//! (their purpose, if any, is not consumed by this parsing). See
//! [`parse_local_id_tokens`].

use automotive_diag::kwp2000::{KwpCommand, KwpError, KwpSessionType};
use crate::transport::KwpTransport;

const SID_NEGATIVE_RESPONSE: u8 = 0x7F;

// TesterPresent is available for callers that need keepalives during long
// operations, but not used yet by any caller in this phase.
#[allow(dead_code)]
const SID_TESTER_PRESENT: u8 = KwpCommand::TesterPresent as u8;

// ---------------------------------------------------------------------------
// Public API
// ---------------------------------------------------------------------------

/// Open a KWP2000 default diagnostic session.
pub fn start_session(kline: &mut dyn KwpTransport) -> Result<(), String> {
    let sid = KwpCommand::StartDiagnosticSession as u8;
    let resp = kline.transact(&[sid, KwpSessionType::Normal as u8])?;
    check_positive(&resp, sid)
}

/// Send a TesterPresent keepalive to prevent session timeout.
///
/// Uses sub-function 0x02 (suppressPosRspMsgIndicationBit), so the ECU does
/// not send a response. Call this periodically (every ~2 s) during long
/// operations.
#[allow(dead_code)]
pub fn tester_present(kline: &mut dyn KwpTransport) -> Result<(), String> {
    let sid = KwpCommand::TesterPresent as u8;
    kline
        .transact(&[sid, 0x02])
        .map(|_| ())
        .or_else(|e| {
            // A timeout is acceptable since we suppressed the positive response.
            if e.contains("timeout") { Ok(()) } else { Err(e) }
        })
}

/// Read a data block by local identifier.
///
/// Returns the raw data bytes, stripping the response header `[0x61, local_id]`.
pub fn read_data_by_local_id(kline: &mut dyn KwpTransport, local_id: u8) -> Result<Vec<u8>, String> {
    let sid = KwpCommand::ReadDataByLocalIdentifier as u8;
    let resp = kline.transact(&[sid, local_id])?;
    check_positive(&resp, sid)?;

    if resp.len() < 2 {
        return Err(format!(
            "ReadDataByLocalIdentifier response too short ({} bytes): {}",
            resp.len(),
            hex::encode(&resp),
        ));
    }
    if resp[1] != local_id {
        return Err(format!(
            "ReadDataByLocalIdentifier echo mismatch: sent 0x{local_id:02X}, \
             got 0x{:02X} in response: {}",
            resp[1],
            hex::encode(&resp),
        ));
    }
    Ok(resp[2..].to_vec())
}

/// Issue one `ReadDataByLocalIdentifier` request per byte in `local_ids`,
/// concatenating the response data payloads in order.
///
/// This matches SDX's behavior: each `$XX` token in an RLI's/Parameter's `LOCAL_ID` string is a
/// *separate* wire request, and the responses are appended into one buffer
/// that `FORMULA_READ`'s `b{n}` indices reference across the whole
/// concatenation.
pub fn read_multi_local_id(kline: &mut dyn KwpTransport, local_ids: &[u8]) -> Result<Vec<u8>, String> {
    let mut buf = Vec::new();
    for &id in local_ids {
        let mut data = read_data_by_local_id(kline, id)?;
        buf.append(&mut data);
    }
    Ok(buf)
}

/// Send a raw KWP2000 request built directly from a `LOCAL_ID`-style
/// string (e.g. `"$31 $C0"`), and return the raw response bytes.
///
/// Used for "bare" procedures (no guided `procedure_steps`) whose
/// `local_id` string already encodes the complete request payload —
/// e.g. Procedure id 23 ("SELF-CALIBRATION OF ACTUATION TIMES FOR FAST
/// GEARSHIFTING") on ECU 322/406, whose `local_id` is `"$31 $C0"`
/// (StartRoutineByLocalIdentifier, routine 0xC0).
///
/// Unlike [`read_multi_local_id`], this does not issue one request per
/// token — the tokens here together form a *single* request payload (this
/// matches how SDX sends a bare IOLI's `LOCAL_ID` string: parsed byte-by-byte
/// into one raw payload, then transmitted as one request).
pub fn run_bare_local_id_request(kline: &mut dyn KwpTransport, local_id: &str) -> Result<Vec<u8>, String> {
    let payload = parse_local_id_tokens(local_id)?;
    if payload.is_empty() {
        return Err(format!("no $-prefixed tokens found in local_id {local_id:?}"));
    }
    let sid = payload[0];
    let resp = kline.transact(&payload)?;
    check_positive(&resp, sid)?;
    Ok(resp)
}

/// Parse a `LOCAL_ID`-style string (e.g. `"$31 $C0"` or `"$19 $27 5"`) into
/// its `$XX` hex-byte tokens, in order. Bare numerals without a `$` prefix
/// (e.g. the trailing `5` in `"$19 $27 5"`) are ignored, matching SDX's own
/// parsing behavior, which only recognizes `$`-prefixed tokens as wire data.
pub fn parse_local_id_tokens(local_id: &str) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    for token in local_id.split_whitespace() {
        if let Some(hex) = token.strip_prefix('$') {
            let byte = u8::from_str_radix(hex, 16)
                .map_err(|e| format!("invalid hex token {token:?} in local_id {local_id:?}: {e}"))?;
            out.push(byte);
        }
    }
    Ok(out)
}

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

/// Verify that `resp` is the expected positive response for `request_sid`.
pub(crate) fn check_positive(resp: &[u8], request_sid: u8) -> Result<(), String> {
    if resp.is_empty() {
        return Err(format!("empty response to service 0x{request_sid:02X}"));
    }
    if resp[0] == SID_NEGATIVE_RESPONSE {
        let nrc = resp.get(2).copied().unwrap_or(0xFF);
        return Err(format!(
            "negative response to 0x{request_sid:02X}: NRC 0x{nrc:02X} ({})",
            nrc_name(nrc),
        ));
    }
    let expected = request_sid | 0x40;
    if resp[0] != expected {
        return Err(format!(
            "unexpected response SID 0x{:02X} (expected 0x{expected:02X}): {}",
            resp[0],
            hex::encode(resp),
        ));
    }
    Ok(())
}

/// Return the name of a KWP2000 NRC using `automotive_diag`, falling back to
/// `"unknown"` for codes not in the standard enum.
pub(crate) fn nrc_name(nrc: u8) -> String {
    match KwpError::from_repr(nrc) {
        Some(e) => format!("{e:?}"),
        None    => "unknown".to_string(),
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn check_positive_ok() {
        assert!(check_positive(&[0x50, 0x81], 0x10).is_ok());
        assert!(check_positive(&[0x61, 0x24, 0x40, 0x81], 0x21).is_ok());
        assert!(check_positive(&[0x71, 0x00], 0x31).is_ok());
    }

    #[test]
    fn check_positive_empty() {
        let e = check_positive(&[], 0x10).unwrap_err();
        assert!(e.contains("empty"));
    }

    #[test]
    fn check_positive_negative_response() {
        let e = check_positive(&[0x7F, 0x10, 0x22], 0x10).unwrap_err();
        assert!(e.contains("0x22"));
        assert!(e.contains("ConditionsNotCorrectRequestSequenceError"));
    }

    #[test]
    fn check_positive_wrong_sid() {
        let e = check_positive(&[0x61, 0x22], 0x10).unwrap_err();
        assert!(e.contains("unexpected response SID 0x61"));
        assert!(e.contains("expected 0x50"));
    }

    #[test]
    fn nrc_name_known() {
        assert!(nrc_name(0x22).contains("ConditionsNotCorrect"));
        assert!(nrc_name(0x33).contains("SecurityAccessDenied"));
        assert!(nrc_name(0x35).contains("InvalidKey"));
        assert!(nrc_name(0x78).contains("RequestCorrectlyReceived"));
    }

    #[test]
    fn nrc_name_unknown() {
        assert_eq!(nrc_name(0xFF), "unknown");
        assert_eq!(nrc_name(0x00), "unknown");
    }

    #[test]
    fn kwp_command_sids_correct() {
        assert_eq!(KwpCommand::StartDiagnosticSession as u8, 0x10);
        assert_eq!(KwpCommand::ReadDataByLocalIdentifier as u8, 0x21);
        assert_eq!(KwpCommand::TesterPresent as u8, 0x3E);
    }

    #[test]
    fn parse_local_id_tokens_self_calibration() {
        assert_eq!(parse_local_id_tokens("$31 $C0").unwrap(), vec![0x31, 0xC0]);
    }

    #[test]
    fn parse_local_id_tokens_ignores_bare_numerals() {
        // Trailing bare numerals (no `$` prefix) are not wire tokens.
        assert_eq!(parse_local_id_tokens("$19 $27 5").unwrap(), vec![0x19, 0x27]);
        assert_eq!(parse_local_id_tokens("$83 2 4 0").unwrap(), vec![0x83]);
    }

    #[test]
    fn parse_local_id_tokens_single() {
        assert_eq!(parse_local_id_tokens("$90").unwrap(), vec![0x90]);
    }

    #[test]
    fn parse_local_id_tokens_invalid_hex() {
        assert!(parse_local_id_tokens("$ZZ").is_err());
    }
}

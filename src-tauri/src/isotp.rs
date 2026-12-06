//! ISO-TP (ISO 15765-2) framing for KWP2000 physical addressing over CAN.
//!
//! # KWP2000 physical addressing on CAN
//!
//! Ferrari/Maserati CAN-B/CAN-C ECUs use KWP2000 physical addressing embedded
//! in CAN frames. Confirmed by disassembly of the SDX VCI firmware
//! (`sdxCanWrite` in `swBaseSdx.asm`): the ECU address byte precedes the
//! ISO-TP PCI byte in every CAN frame payload.
//!
//! ```text
//! Tester → ECU:  [ecu_addr, PCI, SID, data..., 0x00 padding]
//! ECU → Tester:  [tester_addr, PCI, SID, data..., 0x00 padding]
//! ```
//!
//! This module handles the address byte transparently: it is prepended on TX
//! and stripped on RX. Callers work with plain KWP2000 payloads
//! (`[SID, data...]`).
//!
//! # Frame layout with addressing
//!
//! | Frame type         | CAN data bytes                                        |
//! |--------------------|-------------------------------------------------------|
//! | Single Frame (SF)  | `[addr, 0x0N, d0..d5]`  (N = payload length, ≤ 6)   |
//! | First Frame (FF)   | `[addr, 0x1n, len_lo, d0..d4]`  (n = len high nibble) |
//! | Consecutive Frame  | `[addr, 0x2n, d0..d5]`  (n = sequence counter)        |
//! | Flow Control (FC)  | `[addr, 0x30, 0, 0]`                                  |

use std::time::Duration;
use crate::slcan::{CanFrame, Slcan};

/// Per-ECU ISO-TP/KWP2000-over-CAN addressing configuration.
#[derive(Debug, Clone, Copy)]
pub struct IsoTpConfig {
    /// CAN ID used by the tester to send requests to the ECU.
    pub tx_id: u16,
    /// CAN ID on which the ECU sends its responses.
    pub rx_id: u16,
    /// KWP2000 physical address of the ECU.
    pub ecu_addr: u8,
    /// KWP2000 physical address of the tester.
    pub tester_addr: u8,
}

/// Maximum time to wait for the first response frame from the ECU.
///
/// KWP2000 P2 max is 50 ms; 1 000 ms allows for slow ECU startup and any
/// `0x78` response-pending retries without hitting the outer timeout.
const RESPONSE_TIMEOUT: Duration = Duration::from_millis(1_000);

/// Maximum time to wait for each consecutive frame after sending flow control.
const CF_TIMEOUT: Duration = Duration::from_millis(500);

/// Maximum number of `0x78` (responsePending) retries before giving up.
const MAX_PENDING_RETRIES: usize = 10;

/// Maximum number of extra Flow Control re-sends if the ECU stops sending
/// Consecutive Frames before the declared payload length is reached. Some
/// ECUs (confirmed by hardware testing against the Steering Wheel Node [NVO]
/// over CAN-B) send only one CF per Flow Control and then wait to be
/// prompted again, rather than sending every remaining CF after a single FC
/// as ISO 15765-2's `BlockSize=0` normally implies.
const MAX_FC_RETRIES: usize = 3;

/// Send a KWP2000 payload to the ECU and return the response payload.
///
/// The ECU address byte is prepended to the payload before ISO-TP framing and
/// stripped from the response before returning. Callers provide and receive
/// plain KWP2000 payloads (`[SID, data...]`).
///
/// Handles single-frame and multi-frame exchanges transparently, including
/// `0x78` (requestCorrectlyReceivedResponsePending) retries.
pub fn transact(slcan: &mut Slcan, cfg: &IsoTpConfig, payload: &[u8]) -> Result<Vec<u8>, String> {
    log::debug!(
        "isotp transact tx_id={:#05X} rx_id={:#05X} ecu_addr={:#04X} tester_addr={:#04X} payload={:02X?}",
        cfg.tx_id, cfg.rx_id, cfg.ecu_addr, cfg.tester_addr, payload
    );
    send(slcan, cfg, payload)?;
    let result = receive(slcan, cfg);
    match &result {
        Ok(data) => log::debug!("isotp transact result={:02X?}", data),
        Err(e) => log::debug!("isotp transact error: {e}"),
    }
    result
}

// ---------------------------------------------------------------------------
// Transmit
// ---------------------------------------------------------------------------

fn send(slcan: &mut Slcan, cfg: &IsoTpConfig, payload: &[u8]) -> Result<(), String> {
    // With the address byte occupying byte 0 and the PCI occupying byte 1,
    // a single frame holds at most 6 payload bytes (8 - 1 addr - 1 PCI = 6).
    if payload.len() <= 6 {
        log::trace!("isotp send: single frame ({} bytes)", payload.len());
        send_single_frame(slcan, cfg, payload)
    } else {
        log::trace!("isotp send: multi frame ({} bytes)", payload.len());
        send_multi_frame(slcan, cfg, payload)
    }
}

/// Build and transmit a single-frame: `[ecu_addr, 0x0N, payload..., 0x00...]`.
fn send_single_frame(slcan: &mut Slcan, cfg: &IsoTpConfig, payload: &[u8]) -> Result<(), String> {
    let mut data = vec![0u8; 8];
    data[0] = cfg.ecu_addr;
    data[1] = payload.len() as u8; // PCI: SF, length
    data[2..2 + payload.len()].copy_from_slice(payload);
    slcan.transmit(&CanFrame { id: cfg.tx_id, data })
}

/// Segment and transmit a multi-frame message.
///
/// FF carries 5 payload bytes; each CF carries 6 payload bytes.
fn send_multi_frame(slcan: &mut Slcan, cfg: &IsoTpConfig, payload: &[u8]) -> Result<(), String> {
    let total = payload.len();
    if total > 0xFFF {
        return Err(format!("ISO-TP payload too large: {total} bytes (max 4095)"));
    }

    // First Frame: [ecu_addr, 0x1n, len_lo, d0..d4]
    let mut ff = vec![0u8; 8];
    ff[0] = cfg.ecu_addr;
    ff[1] = 0x10 | ((total >> 8) as u8 & 0x0F);
    ff[2] = (total & 0xFF) as u8;
    ff[3..8].copy_from_slice(&payload[0..5]);
    slcan.transmit(&CanFrame { id: cfg.tx_id, data: ff })?;

    // Wait for Flow Control from ECU.
    let fc = slcan.read_until(|f| f.id == cfg.rx_id, RESPONSE_TIMEOUT)?;
    let fc_pci_offset = addr_offset(&fc.data, cfg);
    if fc.data.len() <= fc_pci_offset
        || (fc.data[fc_pci_offset] & 0xF0) != 0x30
    {
        return Err(format!(
            "expected Flow Control (0x3x), got: {}",
            hex::encode(&fc.data),
        ));
    }

    // Consecutive Frames: [ecu_addr, 0x2n, d0..d5]
    let mut sn: u8 = 1;
    let mut offset = 5usize;
    while offset < total {
        let chunk_end = (offset + 6).min(total);
        let chunk = &payload[offset..chunk_end];
        let mut cf = vec![0u8; 8];
        cf[0] = cfg.ecu_addr;
        cf[1] = 0x20 | (sn & 0x0F);
        cf[2..2 + chunk.len()].copy_from_slice(chunk);
        slcan.transmit(&CanFrame { id: cfg.tx_id, data: cf })?;
        sn = sn.wrapping_add(1);
        offset += 6;
    }

    Ok(())
}

// ---------------------------------------------------------------------------
// Receive
// ---------------------------------------------------------------------------

/// Receive and reassemble an ISO-TP response, handling `0x78` pending retries.
///
/// The tester address byte is stripped from every received frame before the
/// PCI byte is examined.
fn receive(slcan: &mut Slcan, cfg: &IsoTpConfig) -> Result<Vec<u8>, String> {
    for attempt in 0..=MAX_PENDING_RETRIES {
        let frame = slcan.read_until(|f| f.id == cfg.rx_id, RESPONSE_TIMEOUT)?;
        let result = decode_response(slcan, cfg, &frame)?;

        // Check for 0x78 NRC (requestCorrectlyReceivedResponsePending).
        // The ECU is still processing; wait for the real response.
        if is_response_pending(&result) {
            if attempt == MAX_PENDING_RETRIES {
                return Err(format!(
                    "ECU sent 0x78 responsePending {MAX_PENDING_RETRIES} times; giving up"
                ));
            }
            log::debug!("isotp: 0x78 responsePending, retry {}/{}", attempt + 1, MAX_PENDING_RETRIES);
            continue; // re-enter loop, read next frame
        }

        return Ok(result);
    }
    unreachable!()
}

/// Decode a single received CAN frame (SF or start of FF) into the full payload.
fn decode_response(slcan: &mut Slcan, cfg: &IsoTpConfig, frame: &CanFrame) -> Result<Vec<u8>, String> {
    let offset = addr_offset(&frame.data, cfg);
    let data = frame
        .data
        .get(offset..)
        .filter(|d| !d.is_empty())
        .ok_or_else(|| format!("response frame too short: {}", hex::encode(&frame.data)))?;

    let pci_type = (data[0] & 0xF0) >> 4;

    match pci_type {
        0x0 => {
            // Single Frame: [PCI=0x0N, d0..d(N-1)]
            let len = (data[0] & 0x0F) as usize;
            if len == 0 || data.len() < 1 + len {
                return Err(format!(
                    "invalid SF length 0x{:02X} in frame: {}",
                    data[0],
                    hex::encode(&frame.data),
                ));
            }
            Ok(data[1..1 + len].to_vec())
        }

        0x1 => {
            // First Frame: [0x1n, len_lo, d0..d4]
            if data.len() < 3 {
                return Err(format!("FF too short: {}", hex::encode(&frame.data)));
            }
            let total = (((data[0] & 0x0F) as usize) << 8) | data[1] as usize;
            log::trace!("isotp rx: first frame, total={total} bytes");
            let mut payload = Vec::with_capacity(total);
            payload.extend_from_slice(&data[2..]);

            // Send Flow Control: ContinueToSend, no block limit, no STmin.
            let fc = CanFrame {
                id: cfg.tx_id,
                data: vec![cfg.ecu_addr, 0x30, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00],
            };
            slcan.transmit(&fc)?;

            // Collect consecutive frames. Real ECUs on this bus (confirmed by
            // hardware testing against the Instrument Panel Node [NQS] over
            // CAN-B) don't reliably follow ISO 15765-2's SN numbering: the
            // first CF has been observed starting at SN=0 instead of the
            // standard SN=1, and SDX's own VCI firmware reassembly ignores the
            // CF sequence number entirely. So we track it only for diagnostics (logging a
            // mismatch) rather than treating it as a hard error — frames are
            // reassembled strictly in arrival order.
            //
            // Some ECUs (confirmed via hardware testing against the Steering
            // Wheel Node [NVO] over CAN-B) also stop sending CFs partway
            // through a message — e.g. after just one CF — and wait to be
            // prompted with another Flow Control before continuing, rather
            // than sending every remaining CF after a single FC. If a CF wait
            // times out before the declared payload length is reached, we
            // re-send the same Flow Control frame and keep waiting, up to
            // `MAX_FC_RETRIES` extra attempts, before giving up.
            let mut expected_sn: Option<u8> = None;
            let mut fc_retries = 0usize;
            while payload.len() < total {
                let cf = match slcan.read_until(|f| f.id == cfg.rx_id, CF_TIMEOUT) {
                    Ok(cf) => cf,
                    Err(e) if fc_retries < MAX_FC_RETRIES => {
                        fc_retries += 1;
                        log::debug!(
                            "isotp: CF wait timed out with {}/{total} bytes ({e}), re-sending Flow Control (retry {fc_retries}/{MAX_FC_RETRIES})",
                            payload.len(),
                        );
                        slcan.transmit(&fc)?;
                        continue;
                    }
                    Err(e) => return Err(e),
                };
                let cf_offset = addr_offset(&cf.data, cfg);
                let cf_data = cf
                    .data
                    .get(cf_offset..)
                    .filter(|d| !d.is_empty())
                    .ok_or_else(|| format!("CF too short: {}", hex::encode(&cf.data)))?;

                if (cf_data[0] & 0xF0) != 0x20 {
                    return Err(format!(
                        "expected consecutive frame (0x2x), got: {}",
                        hex::encode(&cf.data),
                    ));
                }

                let sn = cf_data[0] & 0x0F;
                expected_sn = Some(check_cf_sequence(expected_sn, sn));

                let remaining = total - payload.len();
                let chunk_len = remaining.min(cf_data.len() - 1);
                payload.extend_from_slice(&cf_data[1..1 + chunk_len]);
            }

            Ok(payload)
        }

        _ => Err(format!(
            "unexpected ISO-TP PCI type 0x{pci_type:X} in response: {}",
            hex::encode(&frame.data),
        )),
    }
}

/// Tracks the running Consecutive Frame sequence-number baseline for
/// diagnostics only. `expected` is `None` for the first CF of a message (any
/// SN establishes the baseline — some ECUs, e.g. the Instrument Panel Node
/// [NQS] over CAN-B, start at 0 rather than the ISO 15765-2-standard 1), and
/// `Some(sn)` for every CF after that. Mismatches are logged, not treated as
/// errors, since SDX's own VCI firmware reassembly ignores CF sequence
/// numbers entirely — frames are always reassembled strictly in arrival
/// order regardless. Returns the new
/// baseline (current SN + 1, wrapping at the 4-bit boundary).
fn check_cf_sequence(expected: Option<u8>, sn: u8) -> u8 {
    match expected {
        None => {
            log::debug!("isotp: first CF has SN={sn} (baseline)");
        }
        Some(expected) if sn != expected => {
            log::debug!("isotp: CF sequence mismatch (expected SN {expected}, got {sn}), ignoring");
        }
        _ => {}
    }
    sn.wrapping_add(1) & 0x0F
}

/// Returns the index of the PCI byte in a received CAN frame's data, skipping
/// the tester address byte if present.
///
/// Using a function rather than an inline conditional ensures the stripping
/// logic is applied consistently across SF, FF, and CF paths.
#[inline]
fn addr_offset(data: &[u8], cfg: &IsoTpConfig) -> usize {
    if data.first() == Some(&cfg.tester_addr) { 1 } else { 0 }
}

/// Returns `true` if `payload` is a KWP2000 negative response with NRC `0x78`
/// (requestCorrectlyReceivedResponsePending).
#[inline]
fn is_response_pending(payload: &[u8]) -> bool {
    payload.len() >= 3 && payload[0] == 0x7F && payload[2] == 0x78
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    fn cfg() -> IsoTpConfig {
        IsoTpConfig {
            tx_id: 0x7B0,
            rx_id: 0x7C3,
            ecu_addr: 0x85,
            tester_addr: 0xF1,
        }
    }

    #[test]
    fn addr_offset_strips_tester_addr() {
        let c = cfg();
        assert_eq!(addr_offset(&[0xF1, 0x02], &c), 1);
        assert_eq!(addr_offset(&[0x02, 0x10], &c), 0);
    }

    #[test]
    fn is_response_pending_detects_0x78() {
        assert!(is_response_pending(&[0x7F, 0x21, 0x78]));
        assert!(!is_response_pending(&[0x7F, 0x21, 0x11]));
        assert!(!is_response_pending(&[0x61, 0x00]));
    }

    #[test]
    fn check_cf_sequence_accepts_zero_indexed_first_cf() {
        // Instrument Panel Node [NQS] over CAN-B sends its first CF with
        // SN=0, deviating from the ISO 15765-2-standard SN=1.
        let next = check_cf_sequence(None, 0);
        assert_eq!(next, 1);
    }

    #[test]
    fn check_cf_sequence_accepts_one_indexed_first_cf() {
        // Standard ISO 15765-2 behavior must still work.
        let next = check_cf_sequence(None, 1);
        assert_eq!(next, 2);
    }

    #[test]
    fn check_cf_sequence_matching_advances_baseline() {
        let next = check_cf_sequence(Some(2), 2);
        assert_eq!(next, 3);
    }

    #[test]
    fn check_cf_sequence_mismatch_does_not_error_still_advances() {
        // SDX's own VCI firmware ignores CF sequence numbers entirely, so a
        // mismatch is logged for diagnostics only, never treated as fatal.
        let next = check_cf_sequence(Some(5), 9);
        assert_eq!(next, 10);
    }

    #[test]
    fn check_cf_sequence_wraps_at_4_bit_boundary() {
        let next = check_cf_sequence(Some(15), 15);
        assert_eq!(next, 0);
    }
}

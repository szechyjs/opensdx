//! Raw K-Line (ISO 14230-2) transport for KWP2000 over a serial FTDI
//! passthrough cable — no CAN/ISO-TP involved.
//!
//! Unlike CAN, K-Line requires an explicit initialization handshake before
//! any KWP2000 traffic can flow. This module implements both variants
//! defined by ISO 14230-2 and tries them in order (fast init, then 5-baud
//! slow init), since which one a given ECU requires varies.
//!
//! Ported from `ncr-tools/src-tauri/src/kline.rs`, generalized to take the
//! ECU physical address and tester address as parameters (sourced from the
//! `ecus.kline_ecu_address` / `ecus.tester_address` DB columns) rather
//! than hardcoding them for a single ECU pair.
//!
//! # Framing
//!
//! KWP2000-over-K-Line frames (ISO 14230-2, "header without length"
//! variant used here) look like:
//!
//! ```text
//! [fmt] [target] [source] [data...] [checksum]
//! ```
//!
//! - `fmt`: 0x80 | length, when length <= 0x3F (63 bytes of data)
//! - `target`: the ECU's physical address (`kline_ecu_address`)
//! - `source`: the tester address (`tester_address`)
//! - `checksum`: sum of all preceding bytes, mod 256
//!
//! # Fast init (ISO 14230-2 5.2.2)
//!
//! 1. Drive K-Line low (break) for 25 ms, then high (idle) for 25 ms (the
//!    "fast init pulse").
//! 2. Immediately send a StartCommunication request frame
//!    `[0xC1, target, source, 0x81, checksum]` at 10400 baud.
//! 3. ECU responds with a StartCommunication positive response frame.
//!
//! # 5-baud slow init (ISO 14230-2 5.2.1 / ISO 9141-2)
//!
//! 1. Bit-bang the target address byte at 5 baud on the K-Line (start bit,
//!    8 data bits LSB-first, stop bit — 200 ms per bit).
//! 2. ECU responds at 10400 baud with a sync byte `0x55`, then two key
//!    bytes (`KB1`, `KB2`).
//! 3. Tester echoes `KB2` inverted (`!KB2`) within W4 (25-50 ms).
//! 4. ECU responds with the target address byte inverted.
//! 5. Communication is established; a StartDiagnosticSession request
//!    normally follows immediately.
//!
//! Bit-banging 5-baud on a generic FTDI UART requires toggling the port at
//! the OS level (most FTDI serial chips can't be configured for 5 baud
//! directly) — see [`KLine::try_slow_init`] for the current approach and
//! its caveats.
//!
//! # Half-duplex echo
//!
//! K-Line is a single-wire, half-duplex bus: every byte the tester
//! transmits is looped back on RX before the ECU's actual response bytes
//! arrive. This is universal K-Line/ISO 14230-2/ISO 9141-2 behavior, not
//! specific to any one ECU. Every write in this module is therefore
//! followed by a [`discard_echo`] call to read back and discard our own
//! transmitted bytes before parsing whatever comes next as a real response.

use serialport::SerialPort;
use std::io::{Read, Write};
use std::time::{Duration, Instant};

/// K-Line baud rate for KWP2000 data traffic once a session is established.
const KLINE_BAUD: u32 = 10_400;

/// Which init variant succeeded, for diagnostics/logging.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InitMethod {
    Fast,
    Slow,
}

pub struct KLine {
    port: Box<dyn SerialPort>,
    pub init_method: InitMethod,
    target_addr: u8,
    tester_addr: u8,
}

impl KLine {
    /// Open `port_path` and attempt to establish a K-Line session with an
    /// ECU at `target_addr`, identifying ourselves as `tester_addr`.
    ///
    /// Tries fast init first; if the ECU does not respond within the
    /// expected window, falls back to 5-baud slow init. Returns an error if
    /// neither succeeds.
    pub fn open(port_path: &str, target_addr: u8, tester_addr: u8) -> Result<Self, String> {
        match Self::try_fast_init(port_path, target_addr, tester_addr) {
            Ok(port) => {
                return Ok(Self {
                    port,
                    init_method: InitMethod::Fast,
                    target_addr,
                    tester_addr,
                });
            }
            Err(e) => {
                log::warn!("fast init failed ({e}), falling back to 5-baud slow init");
            }
        }

        let port = Self::try_slow_init(port_path, target_addr)?;
        Ok(Self {
            port,
            init_method: InitMethod::Slow,
            target_addr,
            tester_addr,
        })
    }

    fn try_fast_init(
        port_path: &str,
        target_addr: u8,
        tester_addr: u8,
    ) -> Result<Box<dyn SerialPort>, String> {
        // The fast-init wake-up pulse (25ms low / 25ms high) must be sent
        // before the port is opened at data baud rate. serialport-rs does
        // not expose direct line-level (break) control across platforms in
        // a portable way, so this is implemented via `set_break`/`clear_break`
        // on a port opened at the init baud rate, then reopened at data baud.
        //
        // On macOS, AppleUSBFTDI (and most other FTDI-based USB-serial
        // drivers) does not reliably honor `set_break`/`clear_break` timing,
        // so this pulse is unlikely to produce a valid wake-up signal on the
        // wire. This is a known driver limitation, not a bug in this code.
        #[cfg(target_os = "macos")]
        log::warn!(
            "fast init (set_break/clear_break) is unlikely to work on macOS due to \
             AppleUSBFTDI/USB-serial driver limitations with BREAK timing; \
             falling back to slow init is expected on this platform"
        );

        let init_port = serialport::new(port_path, 360) // arbitrary; break-driven
            .timeout(Duration::from_millis(500))
            .open()
            .map_err(|e| format!("open for fast init: {e}"))?;

        init_port
            .set_break()
            .map_err(|e| format!("set_break: {e}"))?;
        std::thread::sleep(Duration::from_millis(25));
        init_port
            .clear_break()
            .map_err(|e| format!("clear_break: {e}"))?;
        std::thread::sleep(Duration::from_millis(25));
        drop(init_port);

        let mut port = serialport::new(port_path, KLINE_BAUD)
            .timeout(Duration::from_millis(300))
            .open()
            .map_err(|e| format!("reopen at data baud: {e}"))?;

        // StartCommunication request per ISO 14230-2.
        let req = build_frame(target_addr, tester_addr, &[0x81]);
        port.write_all(&req).map_err(|e| format!("write init req: {e}"))?;

        // K-Line is half-duplex: our own transmission is echoed back first.
        discard_echo(
            port.as_mut(),
            req.len(),
            Instant::now() + Duration::from_millis(300),
        )?;

        let resp = read_frame(port.as_mut(), Duration::from_millis(300))?;
        if resp.len() < 4 {
            return Err(format!("fast init response too short: {}", hex::encode(&resp)));
        }

        Ok(port)
    }

    fn try_slow_init(port_path: &str, target_addr: u8) -> Result<Box<dyn SerialPort>, String> {
        // 5-baud bit-banging via a real UART is not portable (most USB-serial
        // chips, including common FTDI ones, cannot be clocked at 5 baud).
        // As a stopgap, we open at a very low baud rate that some adapters
        // accept, and rely on the OS/driver to approximate the timing.
        //
        // TODO: bit-bang manually via RTS/DTR toggling if the adapter
        // exposes GPIO-style control, or use a dedicated 5-baud-capable
        // adapter (e.g. one with a PIC/FTDI bitbang mode).
        let mut port = serialport::new(port_path, 5)
            .timeout(Duration::from_millis(600))
            .open()
            .map_err(|e| format!("open for slow init: {e}"))?;

        // Send the target address byte as a single "byte" at 5 baud; the
        // UART hardware handles start/stop bits if 5 baud is actually
        // supported.
        port.write_all(&[target_addr])
            .map_err(|e| format!("write addr byte: {e}"))?;

        // Reopen at K-Line data baud rate to read the key bytes.
        drop(port);
        let mut port = serialport::new(port_path, KLINE_BAUD)
            .timeout(Duration::from_millis(2000))
            .open()
            .map_err(|e| format!("reopen at data baud: {e}"))?;

        let mut sync = [0u8; 1];
        port.read_exact(&mut sync)
            .map_err(|e| format!("read sync byte: {e}"))?;
        if sync[0] != 0x55 {
            return Err(format!("unexpected sync byte 0x{:02X} (expected 0x55)", sync[0]));
        }

        let mut key = [0u8; 2];
        port.read_exact(&mut key)
            .map_err(|e| format!("read key bytes: {e}"))?;

        // Echo inverted KB2 within W4 (25-50ms).
        std::thread::sleep(Duration::from_millis(30));
        port.write_all(&[!key[1]])
            .map_err(|e| format!("write inverted key: {e}"))?;

        // K-Line is half-duplex: our own transmission is echoed back first.
        discard_echo(port.as_mut(), 1, Instant::now() + Duration::from_millis(300))?;

        // ECU should reply with the inverted target address.
        let mut addr_echo = [0u8; 1];
        port.read_exact(&mut addr_echo)
            .map_err(|e| format!("read addr echo: {e}"))?;
        if addr_echo[0] != !target_addr {
            return Err(format!(
                "unexpected addr echo 0x{:02X} (expected 0x{:02X})",
                addr_echo[0],
                !target_addr
            ));
        }

        Ok(port)
    }

    /// Send a KWP2000 request and wait for the response frame.
    pub fn transact(&mut self, data: &[u8]) -> Result<Vec<u8>, String> {
        let frame = build_frame(self.target_addr, self.tester_addr, data);
        self.port
            .write_all(&frame)
            .map_err(|e| format!("write: {e}"))?;
        // K-Line is half-duplex: our own transmission is echoed back first.
        discard_echo(
            self.port.as_mut(),
            frame.len(),
            Instant::now() + Duration::from_millis(1000),
        )?;
        read_frame(self.port.as_mut(), Duration::from_millis(1000))
    }
}

impl crate::transport::KwpTransport for KLine {
    fn transact(&mut self, data: &[u8]) -> Result<Vec<u8>, String> {
        KLine::transact(self, data)
    }
}

/// Build a KWP2000-over-K-Line frame: `[fmt, target, source, data..., checksum]`.
fn build_frame(target: u8, source: u8, data: &[u8]) -> Vec<u8> {
    assert!(data.len() <= 0x3F, "K-Line frame data too long ({} bytes)", data.len());
    let fmt = 0x80 | (data.len() as u8);
    let mut frame = Vec::with_capacity(3 + data.len() + 1);
    frame.push(fmt);
    frame.push(target);
    frame.push(source);
    frame.extend_from_slice(data);
    let checksum: u8 = frame.iter().fold(0u8, |acc, b| acc.wrapping_add(*b));
    frame.push(checksum);
    frame
}

/// Read and validate a single K-Line frame, stripping the header/checksum
/// and returning only the data payload.
fn read_frame(port: &mut dyn SerialPort, timeout: Duration) -> Result<Vec<u8>, String> {
    let deadline = Instant::now() + timeout;

    let mut fmt = [0u8; 1];
    read_exact_with_deadline(port, &mut fmt, deadline)?;
    let len = (fmt[0] & 0x3F) as usize;

    let mut header = [0u8; 2]; // target, source
    read_exact_with_deadline(port, &mut header, deadline)?;

    let mut data = vec![0u8; len];
    if len > 0 {
        read_exact_with_deadline(port, &mut data, deadline)?;
    }

    let mut checksum = [0u8; 1];
    read_exact_with_deadline(port, &mut checksum, deadline)?;

    let mut all = Vec::with_capacity(3 + len);
    all.push(fmt[0]);
    all.extend_from_slice(&header);
    all.extend_from_slice(&data);
    let computed: u8 = all.iter().fold(0u8, |acc, b| acc.wrapping_add(*b));
    if computed != checksum[0] {
        return Err(format!(
            "checksum mismatch: computed 0x{computed:02X}, got 0x{:02X}",
            checksum[0]
        ));
    }

    Ok(data)
}

/// Read and discard `len` bytes representing the half-duplex echo of our
/// own transmission. K-Line is a single-wire bus, so every byte we write
/// loops back on RX before the ECU's actual response arrives.
fn discard_echo(port: &mut dyn SerialPort, len: usize, deadline: Instant) -> Result<(), String> {
    if len == 0 {
        return Ok(());
    }
    let mut echo = vec![0u8; len];
    read_exact_with_deadline(port, &mut echo, deadline)
        .map_err(|e| format!("discard echo ({len} bytes): {e}"))
}

fn read_exact_with_deadline(
    port: &mut dyn SerialPort,
    buf: &mut [u8],
    deadline: Instant,
) -> Result<(), String> {
    let mut read = 0;
    while read < buf.len() {
        if Instant::now() > deadline {
            return Err("timeout".to_string());
        }
        match port.read(&mut buf[read..]) {
            Ok(0) => continue,
            Ok(n) => read += n,
            Err(e) if e.kind() == std::io::ErrorKind::TimedOut => continue,
            Err(e) => return Err(format!("read error: {e}")),
        }
    }
    Ok(())
}

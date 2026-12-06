//! Per-ECU connection lifecycle (K-Line or CAN).
//!
//! Real SDX opens a connection to an ECU when it's selected in the UI and
//! keeps it open until the user navigates away. We mirror that concretely
//! as: `EcuDetail` loads immediately without any connection, the user picks
//! a serial port and clicks "Connect" (calling [`connect_ecu`]), and the
//! frontend calls [`disconnect_ecu`] on navigating away from that ECU
//! (route unmount).
//!
//! Connections are stored in Tauri-managed state, keyed by `ecu_id`, so at
//! most one open connection exists per ECU at a time. Only ECUs with
//! `protocol == "kwp2000"` are supported, over either a K-Line bus (`bus`
//! starting with `"k_line"`) or a CAN bus (`bus` == `"can_b"`/`"can_c"`,
//! via a CANable-family SLCAN adapter) — anything else (other protocols) is
//! rejected with an error.

use std::collections::HashMap;
use std::sync::Mutex;

use sea_orm::EntityTrait;
use serde::Serialize;
use tauri::State;

use crate::db::DbState;
use crate::entities::prelude::*;
use crate::isotp::IsoTpConfig;
use crate::kline::{InitMethod, KLine};
use crate::kwp;
use crate::slcan::Slcan;
use crate::transport::{CanTransport, KwpTransport};

/// Default KWP2000 tester (diagnostic tool) address, used only as a
/// fallback when the database has no `tester_address` for an ECU.
const DEFAULT_TESTER_ADDR: u8 = 0xF1;

/// Which physical transport an open connection is using. Reported to the
/// frontend so it can show a "K-Line" vs "CAN" badge.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TransportKind {
    KLine,
    Can,
}

impl TransportKind {
    fn as_str(&self) -> &'static str {
        match self {
            TransportKind::KLine => "kline",
            TransportKind::Can => "can",
        }
    }
}

struct OpenConnection {
    transport: Box<dyn KwpTransport + Send>,
    kind: TransportKind,
    init_method: Option<InitMethod>,
}

impl ConnectionManager {
    /// Run `f` with mutable access to the open transport for `ecu_id`, or
    /// an error if it isn't connected. Used by read/write commands that
    /// don't need to know whether the underlying transport is K-Line or CAN.
    pub fn with_transport<T>(
        &self,
        ecu_id: i32,
        f: impl FnOnce(&mut dyn KwpTransport) -> Result<T, String>,
    ) -> Result<T, String> {
        let mut guard = self.0.lock().map_err(|_| "connection lock poisoned".to_string())?;
        let open = guard
            .get_mut(&ecu_id)
            .ok_or_else(|| format!("ECU {ecu_id} is not connected"))?;
        f(open.transport.as_mut())
    }
}

/// Tauri-managed state holding at most one open connection per ECU.
#[derive(Default)]
pub struct ConnectionManager(pub Mutex<HashMap<i32, OpenConnection>>);

#[derive(Debug, Serialize)]
pub struct ConnectResult {
    pub ecu_id: i32,
    pub transport: String,
    pub init_method: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct ConnectionStatus {
    pub connected: bool,
    pub transport: Option<String>,
    pub init_method: Option<String>,
}

fn init_method_str(m: &InitMethod) -> String {
    match m {
        InitMethod::Fast => "fast".to_string(),
        InitMethod::Slow => "slow".to_string(),
    }
}

/// Map an ECU's `baud` column to an SLCAN bitrate index (see
/// `slcan::Slcan::open`), erroring on any value we don't recognize instead
/// of silently guessing.
fn slcan_bitrate_index(baud: Option<i32>) -> Result<u8, String> {
    match baud {
        Some(50_000) => Ok(2),
        Some(500_000) => Ok(6),
        other => Err(format!(
            "unsupported CAN baud rate {other:?}: only 50000 (CAN-B) and 500000 (CAN-C) are implemented"
        )),
    }
}

/// Open a connection to `ecu_id` over `port`, looking up the ECU's
/// transport parameters from the database. Replaces any existing
/// connection for this ECU.
#[tauri::command]
pub async fn connect_ecu(
    ecu_id: i32,
    port: String,
    db: State<'_, DbState>,
    conn: State<'_, ConnectionManager>,
) -> Result<ConnectResult, String> {
    let ecu = Ecus::find_by_id(ecu_id)
        .one(&db.0)
        .await
        .map_err(|e| e.to_string())?
        .ok_or_else(|| format!("ECU {ecu_id} not found"))?;

    if ecu.protocol != "kwp2000" {
        return Err(format!(
            "unsupported protocol '{}': only kwp2000 is implemented",
            ecu.protocol
        ));
    }

    let tester_addr = ecu.tester_address.unwrap_or(DEFAULT_TESTER_ADDR as i32) as u8;

    let (mut boxed_transport, kind, init_method): (
        Box<dyn KwpTransport + Send>,
        TransportKind,
        Option<InitMethod>,
    ) = if ecu.bus.starts_with("k_line") {
        let target_addr = ecu
            .kline_ecu_address
            .ok_or("ECU has no kline_ecu_address configured")? as u8;

        let kline = KLine::open(&port, target_addr, tester_addr)?;
        let init_method = kline.init_method;
        (Box::new(kline), TransportKind::KLine, Some(init_method))
    } else if ecu.bus == "can_b" || ecu.bus == "can_c" {
        let bitrate_index = slcan_bitrate_index(ecu.baud)?;
        let tx_id = ecu.can_tx_id.ok_or("ECU has no can_tx_id configured")? as u16;
        let rx_id = ecu.can_rx_id.ok_or("ECU has no can_rx_id configured")? as u16;
        let ecu_addr = ecu
            .can_ecu_address
            .ok_or("ECU has no can_ecu_address configured")? as u8;

        // Request an exact-match hardware Host Filter on the ECU's RX ID;
        // `Slcan::open` only applies it when the connected firmware is
        // Elmue CANable 2.5+ with Host Filter support, and otherwise falls
        // back silently to today's software-only filtering in `isotp.rs`.
        let slcan = Slcan::open(&port, bitrate_index, Some((rx_id as u32, 0x7FF, false)))?;
        log::debug!("slcan firmware: {:?}", slcan.firmware());
        let cfg = IsoTpConfig {
            tx_id,
            rx_id,
            ecu_addr,
            tester_addr,
        };
        (
            Box::new(CanTransport::new(slcan, cfg)),
            TransportKind::Can,
            None,
        )
    } else {
        return Err(format!(
            "unsupported bus '{}': only K-Line and CAN (can_b/can_c) are implemented",
            ecu.bus
        ));
    };

    kwp::start_session(boxed_transport.as_mut())?;

    let init_method_string = init_method.as_ref().map(init_method_str);

    let mut guard = conn.0.lock().map_err(|_| "connection lock poisoned".to_string())?;
    guard.insert(
        ecu_id,
        OpenConnection {
            transport: boxed_transport,
            kind,
            init_method,
        },
    );

    Ok(ConnectResult {
        ecu_id,
        transport: kind.as_str().to_string(),
        init_method: init_method_string,
    })
}

/// Close the connection (if any) for `ecu_id`.
#[tauri::command]
pub fn disconnect_ecu(ecu_id: i32, conn: State<'_, ConnectionManager>) -> Result<(), String> {
    let mut guard = conn.0.lock().map_err(|_| "connection lock poisoned".to_string())?;
    guard.remove(&ecu_id);
    Ok(())
}

/// Report whether `ecu_id` currently has an open connection.
#[tauri::command]
pub fn connection_status(ecu_id: i32, conn: State<'_, ConnectionManager>) -> Result<ConnectionStatus, String> {
    let guard = conn.0.lock().map_err(|_| "connection lock poisoned".to_string())?;
    Ok(match guard.get(&ecu_id) {
        Some(open) => ConnectionStatus {
            connected: true,
            transport: Some(open.kind.as_str().to_string()),
            init_method: open.init_method.as_ref().map(init_method_str),
        },
        None => ConnectionStatus {
            connected: false,
            transport: None,
            init_method: None,
        },
    })
}

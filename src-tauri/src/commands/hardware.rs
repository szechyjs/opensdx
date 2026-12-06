//! Hardware/serial-port commands, backing K-Line (and eventually CAN)
//! communication with ECUs. Phase 1: port enumeration only — connection
//! lifecycle and live reads/procedure execution are added in later phases.

use serialport::SerialPortType;

fn is_ftdi_usb(info: &serialport::UsbPortInfo) -> bool {
    // FTDI's official VID is 0x0403; most generic K-Line passthrough cables
    // use an FTDI chip (e.g. FT232R) under the hood.
    if info.vid == 0x0403 {
        return true;
    }

    let matches_str = |opt: &Option<String>| {
        if let Some(s) = opt {
            let lower = s.to_lowercase();
            lower.contains("ftdi") || lower.contains("kline") || lower.contains("k-line")
        } else {
            false
        }
    };

    matches_str(&info.product) || matches_str(&info.manufacturer)
}

fn is_canable_usb(info: &serialport::UsbPortInfo) -> bool {
    // CANable adapters (and clones) commonly enumerate under VID 0x1D50
    // (OpenMoko-allocated, used by dfu-util/CANable-style open hardware).
    if info.vid == 0x1D50 {
        return true;
    }

    let matches_str = |opt: &Option<String>| {
        if let Some(s) = opt {
            let lower = s.to_lowercase();
            lower.contains("canable")
                || lower.contains("slcan")
                || lower.contains("openlight")
                || lower.contains("candlelight")
        } else {
            false
        }
    };

    matches_str(&info.product) || matches_str(&info.manufacturer)
}

/// Which adapter family to prefer when listing ports, derived from an ECU's
/// `bus` column (e.g. `k_line_iso1`/`k_line_iso2` vs `can_b`/`can_c`).
enum AdapterKind {
    KLine,
    Can,
    /// Bus type unknown/unrecognized — don't filter, just exclude obviously
    /// non-serial ports.
    Any,
}

fn adapter_kind_for_bus(bus: &str) -> AdapterKind {
    if bus.starts_with("k_line") {
        AdapterKind::KLine
    } else if bus.starts_with("can") {
        AdapterKind::Can
    } else {
        AdapterKind::Any
    }
}

fn all_usb_serial_ports() -> Vec<serialport::SerialPortInfo> {
    serialport::available_ports()
        .unwrap_or_default()
        .into_iter()
        .filter(|p| {
            if !matches!(p.port_type, SerialPortType::UsbPort(_)) {
                return false;
            }
            #[cfg(target_os = "macos")]
            {
                if p.port_name.contains("tty.") {
                    return false;
                }
            }
            true
        })
        .collect()
}

/// List candidate serial ports, optionally filtered by the comm type an ECU
/// uses. Pass the ECU's `bus` value (e.g. `"k_line_iso1"`, `"can_b"`) to
/// restrict results to the matching adapter family: FTDI-based cables for
/// K-Line, CANable (or clone) adapters for CAN. If a bus is given but no
/// port of that family is currently connected, an empty list is returned
/// (we do NOT fall back to unrelated ports, since that would let e.g. an
/// FTDI K-Line cable show up for a CAN ECU). If `bus` is omitted entirely,
/// all USB serial ports are listed unfiltered.
#[tauri::command]
pub fn list_ports(bus: Option<String>) -> Vec<String> {
    let all_usb_ports = all_usb_serial_ports();

    let kind = bus
        .as_deref()
        .map(adapter_kind_for_bus)
        .unwrap_or(AdapterKind::Any);

    let matches_kind = |info: &serialport::UsbPortInfo| match kind {
        AdapterKind::KLine => is_ftdi_usb(info),
        AdapterKind::Can => is_canable_usb(info),
        AdapterKind::Any => false,
    };

    let preferred_ports: Vec<String> = all_usb_ports
        .iter()
        .filter(|p| {
            if let SerialPortType::UsbPort(info) = &p.port_type {
                matches_kind(info)
            } else {
                false
            }
        })
        .map(|p| p.port_name.clone())
        .collect();

    match kind {
        // No bus/kind filter requested — return all USB serial ports.
        AdapterKind::Any => all_usb_ports.into_iter().map(|p| p.port_name).collect(),
        // A specific adapter family was requested: only return ports that
        // actually match it, even if that list is empty. Falling back to
        // "all ports" here would leak devices of the wrong family (e.g. an
        // FTDI K-Line cable showing up for a CAN ECU) into the dropdown.
        AdapterKind::KLine | AdapterKind::Can => preferred_ports,
    }
}

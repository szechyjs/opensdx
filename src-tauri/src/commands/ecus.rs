use sea_orm::{ColumnTrait, EntityTrait, QueryFilter, QueryOrder, QuerySelect};
use serde::Serialize;
use tauri::State;

use crate::db::DbState;
use crate::entities::{prelude::*, vehicle_ecus, ecus};

#[derive(Debug, Serialize)]
pub struct EcuSummary {
    pub id: i32,
    pub name: String,
    pub supplier: Option<String>,
    pub protocol: String,
    pub bus: String,
    pub tester_present: bool,
    pub eol_order: i32,
}

#[derive(Debug, Serialize)]
pub struct EcuDetail {
    pub id: i32,
    pub name: String,
    pub supplier: Option<String>,
    pub protocol: String,
    pub bus: String,
    pub baud: Option<i32>,
    pub tester_present: bool,
    pub module_function: i32,
    // K-Line params
    pub kline_ecu_address: Option<i32>,
    pub tester_address: Option<i32>,
    pub kline_session_byte: Option<i32>,
    // CAN params
    pub can_ecu_address: Option<i32>,
    pub can_tx_id: Option<i32>,
    pub can_rx_id: Option<i32>,
    pub can_extended_addr: bool,
    // Security access
    pub has_security_access: bool,
    pub sa_seed_bytes: Option<i32>,
}

#[tauri::command]
pub async fn get_ecus_for_vehicle(
    vehicle_id: i32,
    db: State<'_, DbState>,
) -> Result<Vec<EcuSummary>, String> {
    // Join vehicle_ecus → ecus, ordered by display_order
    let rows = VehicleEcus::find()
        .filter(vehicle_ecus::Column::VehicleId.eq(vehicle_id))
        .order_by_asc(vehicle_ecus::Column::DisplayOrder)
        .find_also_related(Ecus)
        .all(&db.0)
        .await
        .map_err(|e| e.to_string())?;

    Ok(rows
        .into_iter()
        .filter_map(|(ve, ecu)| {
            ecu.map(|e| EcuSummary {
                id: e.id,
                name: e.name,
                supplier: e.supplier,
                protocol: e.protocol,
                bus: e.bus,
                tester_present: e.tester_present != 0,
                eol_order: ve.eol_order,
            })
        })
        .collect())
}

#[tauri::command]
pub async fn get_ecu(ecu_id: i32, db: State<'_, DbState>) -> Result<EcuDetail, String> {
    let ecu = Ecus::find_by_id(ecu_id)
        .one(&db.0)
        .await
        .map_err(|e| e.to_string())?
        .ok_or_else(|| format!("ECU {ecu_id} not found"))?;

    Ok(EcuDetail {
        id: ecu.id,
        name: ecu.name,
        supplier: ecu.supplier,
        protocol: ecu.protocol,
        bus: ecu.bus,
        baud: ecu.baud,
        tester_present: ecu.tester_present != 0,
        module_function: ecu.module_function,
        kline_ecu_address: ecu.kline_ecu_address,
        tester_address: ecu.tester_address,
        kline_session_byte: ecu.kline_session_byte,
        can_ecu_address: ecu.can_ecu_address,
        can_tx_id: ecu.can_tx_id,
        can_rx_id: ecu.can_rx_id,
        can_extended_addr: ecu.can_extended_addr != 0,
        has_security_access: ecu.sa_seed_request.is_some(),
        sa_seed_bytes: ecu.sa_seed_bytes,
    })
}

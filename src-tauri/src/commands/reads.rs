//! Live parameter/info reads over an already-open per-ECU K-Line connection.

use sea_orm::{ColumnTrait, EntityTrait, QueryFilter};
use tauri::State;

use crate::connection::ConnectionManager;
use crate::db::DbState;
use crate::entities::prelude::*;
use crate::entities::{infos, parameters, parameter_lookup_entries};
use crate::formula::{self, LookupCandidate};

/// Read and evaluate a single Parameter row (from the "Parameters" tab).
#[tauri::command]
pub async fn read_parameter(
    ecu_id: i64,
    parameter_id: i64,
    db: State<'_, DbState>,
    conn: State<'_, ConnectionManager>,
) -> Result<String, String> {
    let param = Parameters::find()
        .filter(parameters::Column::EcuId.eq(ecu_id))
        .filter(parameters::Column::Id.eq(parameter_id))
        .one(&db.0)
        .await
        .map_err(|e| e.to_string())?
        .ok_or_else(|| format!("parameter {parameter_id} not found for ECU {ecu_id}"))?;

    let lookup_rows = ParameterLookupEntries::find()
        .filter(parameter_lookup_entries::Column::EcuId.eq(ecu_id))
        .filter(parameter_lookup_entries::Column::ParameterId.eq(parameter_id))
        .all(&db.0)
        .await
        .map_err(|e| e.to_string())?;
    let lookups: Vec<LookupCandidate> = lookup_rows
        .iter()
        .map(|r| LookupCandidate { condition: &r.condition, label: &r.label })
        .collect();

    conn.with_transport(ecu_id, |kline| {
        formula::evaluate(
            kline,
            &param.local_id,
            &param.data_type,
            param.formula.as_deref(),
            param.decimals,
            &lookups,
        )
    })
}

/// Read and evaluate a single Info row (from the "Info" tab).
#[tauri::command]
pub async fn read_info(
    ecu_id: i64,
    info_id: i64,
    db: State<'_, DbState>,
    conn: State<'_, ConnectionManager>,
) -> Result<String, String> {
    let info = Infos::find()
        .filter(infos::Column::EcuId.eq(ecu_id))
        .filter(infos::Column::Id.eq(info_id))
        .one(&db.0)
        .await
        .map_err(|e| e.to_string())?
        .ok_or_else(|| format!("info {info_id} not found for ECU {ecu_id}"))?;

    // SDX's own `INFOs` table has no `LOCAL_ID` column, so opensdx's import
    // leaves it empty; derive the request + display type from the raw
    // `FORMULA` text instead (see `formula::derive_info_request`).
    let (local_id, data_type, effective_formula, is_bare, range): (
        String,
        String,
        Option<String>,
        bool,
        (usize, usize),
    ) = if info.local_id.trim().is_empty() {
        match info.formula.as_deref().filter(|f| !f.trim().is_empty()) {
            Some(f) => {
                let (local_id, data_type, range) = formula::derive_info_request(f, info.id)?;
                (local_id, data_type.to_string(), None, true, range)
            }
            None => (info.local_id.clone(), info.data_type.clone(), info.formula.clone(), false, (0, 0)),
        }
    } else {
        (info.local_id.clone(), info.data_type.clone(), info.formula.clone(), false, (0, 0))
    };

    // Rows whose `local_id` was recovered from `FORMULA` (see
    // `derive_info_request`) encode a single *raw* KWP request (e.g.
    // `[$1A, $9X]`, SID `ReadEcuIdentification`) rather than one
    // `ReadDataByLocalIdentifier` argument per token — send them via
    // `formula::evaluate_bare` instead of `formula::evaluate`.
    if is_bare {
        conn.with_transport(ecu_id, |kline| formula::evaluate_bare(kline, &local_id, &data_type, range))
    } else {
        conn.with_transport(ecu_id, |kline| {
            formula::evaluate(
                kline,
                &local_id,
                &data_type,
                effective_formula.as_deref(),
                info.decimals.unwrap_or(0),
                &[],
            )
        })
    }
}

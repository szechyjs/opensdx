//! Execution of "bare" diagnostic procedures (no guided multi-step sequence)
//! over an already-open per-ECU K-Line connection.

use sea_orm::{ColumnTrait, EntityTrait, PaginatorTrait, QueryFilter};
use tauri::State;

use crate::connection::ConnectionManager;
use crate::db::DbState;
use crate::entities::prelude::*;
use crate::entities::{procedure_steps, procedures};
use crate::kwp;

use super::diagnostics::ecu_supports_bare_procedures;

/// Execute a bare procedure's `local_id` request (e.g. `$31 $C0`) as a
/// single raw KWP2000 transaction over the already-connected K-Line
/// session for `ecu_id`.
///
/// Deliberately restricted to ECUs where `protocol == "kwp2000"` and
/// `bus == "k_line_iso1"`, and to procedures with zero `procedure_steps`
/// rows (a "bare" procedure, matching e.g. procedure 23 "SELF-CALIBRATION
/// OF ACTUATION TIMES FOR FAST GEARSHIFTING" on ECUs 322/406). This is a
/// protocol/bus-based check, not a hardcoded procedure allow-list.
/// Guided multi-step procedures (real `procedure_steps` rows) are not yet
/// supported and are rejected.
#[tauri::command]
pub async fn run_procedure(
    ecu_id: i32,
    procedure_id: i32,
    db: State<'_, DbState>,
    conn: State<'_, ConnectionManager>,
) -> Result<Vec<u8>, String> {
    let ecu = Ecus::find_by_id(ecu_id)
        .one(&db.0)
        .await
        .map_err(|e| e.to_string())?
        .ok_or_else(|| format!("ECU {ecu_id} not found"))?;

    if !ecu_supports_bare_procedures(&ecu.protocol, &ecu.bus) {
        return Err(format!(
            "unsupported protocol/bus '{}/{}': bare procedure execution is only \
             implemented for kwp2000 over k_line_iso1",
            ecu.protocol, ecu.bus
        ));
    }

    let procedure = Procedures::find()
        .filter(procedures::Column::EcuId.eq(ecu_id))
        .filter(procedures::Column::Id.eq(procedure_id))
        .one(&db.0)
        .await
        .map_err(|e| e.to_string())?
        .ok_or_else(|| format!("procedure {procedure_id} not found for ECU {ecu_id}"))?;

    let step_count = ProcedureSteps::find()
        .filter(procedure_steps::Column::EcuId.eq(ecu_id))
        .filter(procedure_steps::Column::ProcedureId.eq(procedure_id))
        .count(&db.0)
        .await
        .map_err(|e| e.to_string())?;
    if step_count > 0 {
        return Err(
            "guided multi-step procedures are not yet supported".to_string(),
        );
    }

    let local_id = procedure
        .local_id
        .ok_or("procedure has no local_id to send")?;

    conn.with_transport(ecu_id, |kline| kwp::run_bare_local_id_request(kline, &local_id))
}

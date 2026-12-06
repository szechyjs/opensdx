use sea_orm::{ColumnTrait, EntityTrait, QueryFilter, QueryOrder};
use serde::Serialize;
use tauri::State;

use crate::db::DbState;
use crate::entities::{prelude::*, infos, faults, fault_details, fault_detail_lookup_entries,
                       parameters, parameter_lookup_entries, groups, group_parameters,
                       procedures, procedure_steps, step_branches, ecus};

#[derive(Debug, Serialize)]
pub struct InfoRow {
    pub id: i32,
    pub name: String,
    pub local_id: String,
    pub service: String,
    pub formula: Option<String>,
    pub data_type: String,
    pub unit: Option<String>,
    pub decimals: Option<i32>,
}

#[derive(Debug, Serialize, Clone)]
pub struct LookupEntry {
    pub idx: i32,
    pub condition: String,
    pub label: String,
}

#[derive(Debug, Serialize, Clone)]
pub struct FaultDetailRow {
    pub id: i32,
    pub name: String,
    pub local_id: String,
    pub service: String,
    pub data_type: String,
    pub formula: Option<String>,
    pub unit: Option<String>,
    pub decimals: Option<i32>,
    pub lookup_entries: Vec<LookupEntry>,
}

#[derive(Debug, Serialize)]
pub struct FaultRow {
    pub id: i32,
    pub name: String,
    pub local_id: String,
    pub details: Vec<FaultDetailRow>,
}

#[derive(Debug, Serialize, Clone)]
pub struct ParameterRow {
    pub id: i32,
    pub name: String,
    pub local_id: String,
    pub service: String,
    pub data_type: String,
    pub formula: Option<String>,
    pub unit: Option<String>,
    pub decimals: i32,
    pub writable: bool,
    pub lookup_entries: Vec<LookupEntry>,
}

#[derive(Debug, Serialize)]
pub struct GroupRow {
    pub id: i32,
    pub name: String,
    pub parameters: Vec<ParameterRow>,
}

#[derive(Debug, Serialize)]
pub struct StepBranchRow {
    pub idx: i32,
    pub condition: String,
    pub target_seq: i32,
    pub status: i32,
}

#[derive(Debug, Serialize)]
pub struct ProcedureStepRow {
    pub seq: i32,
    pub title: String,
    pub instruction: Option<String>,
    pub reference: Option<String>,
    pub request_type: i32,
    pub local_id: Option<String>,
    pub wait_time_ms: Option<i32>,
    pub ends_cycle: bool,
    pub branches: Vec<StepBranchRow>,
}

#[derive(Debug, Serialize)]
pub struct ProcedureRow {
    pub id: i32,
    pub name: String,
    pub local_id: Option<String>,
    pub reboot_after: bool,
    pub steps: Vec<ProcedureStepRow>,
    /// True if this procedure can be executed by [`super::procedures::run_procedure`]:
    /// the ECU uses KWP2000 over K-Line ISO1, and the procedure has no guided
    /// multi-step sequence (a "bare" procedure, sent as a single raw request).
    pub is_runnable: bool,
}

/// Whether `run_procedure` is able to execute procedures for this ECU at all.
/// Deliberately based on protocol/bus rather than a hardcoded ECU/procedure
/// allow-list.
pub(crate) fn ecu_supports_bare_procedures(protocol: &str, bus: &str) -> bool {
    protocol == "kwp2000" && bus == "k_line_iso1"
}

// ── Commands ──────────────────────────────────────────────────────────────────

#[tauri::command]
pub async fn get_infos(ecu_id: i32, db: State<'_, DbState>) -> Result<Vec<InfoRow>, String> {
    let rows = Infos::find()
        .filter(infos::Column::EcuId.eq(ecu_id))
        .order_by_asc(infos::Column::Id)
        .all(&db.0)
        .await
        .map_err(|e| e.to_string())?;

    Ok(rows
        .into_iter()
        .map(|r| InfoRow {
            id: r.id,
            name: r.name,
            local_id: r.local_id,
            service: r.service,
            formula: r.formula,
            data_type: r.data_type,
            unit: r.unit,
            decimals: r.decimals,
        })
        .collect())
}

#[tauri::command]
pub async fn get_faults(ecu_id: i32, db: State<'_, DbState>) -> Result<Vec<FaultRow>, String> {
    let fault_rows = Faults::find()
        .filter(faults::Column::EcuId.eq(ecu_id))
        .order_by_asc(faults::Column::Id)
        .all(&db.0)
        .await
        .map_err(|e| e.to_string())?;

    let detail_rows = FaultDetails::find()
        .filter(fault_details::Column::EcuId.eq(ecu_id))
        .order_by_asc(fault_details::Column::Id)
        .all(&db.0)
        .await
        .map_err(|e| e.to_string())?;

    let detail_lookup_rows = FaultDetailLookupEntries::find()
        .filter(fault_detail_lookup_entries::Column::EcuId.eq(ecu_id))
        .order_by_asc(fault_detail_lookup_entries::Column::Idx)
        .all(&db.0)
        .await
        .map_err(|e| e.to_string())?;

    // Build detail lookup map: detail_id → Vec<LookupEntry>
    let mut detail_lookups: std::collections::HashMap<i32, Vec<LookupEntry>> =
        std::collections::HashMap::new();
    for e in detail_lookup_rows {
        detail_lookups.entry(e.fault_detail_id).or_default().push(LookupEntry {
            idx: e.idx,
            condition: e.condition,
            label: e.label,
        });
    }

    // Build detail list (all details for this ECU)
    let details: Vec<FaultDetailRow> = detail_rows
        .into_iter()
        .map(|d| FaultDetailRow {
            id: d.id,
            name: d.name,
            local_id: d.local_id,
            service: d.service,
            data_type: d.data_type,
            formula: d.formula,
            unit: d.unit,
            decimals: d.decimals,
            lookup_entries: detail_lookups.remove(&d.id).unwrap_or_default(),
        })
        .collect();

    // Faults don't have a direct FK to details in our schema (details are ECU-level),
    // so we include all details under each fault that shares the ECU.
    // In practice details are referenced via fault_detail_lookup_entries — include all.
    Ok(fault_rows
        .into_iter()
        .map(|f| FaultRow {
            id: f.id,
            name: f.name,
            local_id: f.local_id,
            details: details.clone(),
        })
        .collect())
}

#[tauri::command]
pub async fn get_parameters(ecu_id: i32, db: State<'_, DbState>) -> Result<Vec<GroupRow>, String> {
    let group_rows = Groups::find()
        .filter(groups::Column::EcuId.eq(ecu_id))
        .order_by_asc(groups::Column::Id)
        .all(&db.0)
        .await
        .map_err(|e| e.to_string())?;

    let group_param_rows = GroupParameters::find()
        .filter(group_parameters::Column::EcuId.eq(ecu_id))
        .order_by_asc(group_parameters::Column::DisplayOrder)
        .all(&db.0)
        .await
        .map_err(|e| e.to_string())?;

    let param_rows = Parameters::find()
        .filter(parameters::Column::EcuId.eq(ecu_id))
        .order_by_asc(parameters::Column::Id)
        .all(&db.0)
        .await
        .map_err(|e| e.to_string())?;

    let lookup_rows = ParameterLookupEntries::find()
        .filter(parameter_lookup_entries::Column::EcuId.eq(ecu_id))
        .order_by_asc(parameter_lookup_entries::Column::Idx)
        .all(&db.0)
        .await
        .map_err(|e| e.to_string())?;

    // Build lookup map: param_id → Vec<LookupEntry>
    let mut param_lookups: std::collections::HashMap<i32, Vec<LookupEntry>> =
        std::collections::HashMap::new();
    for e in lookup_rows {
        param_lookups.entry(e.parameter_id).or_default().push(LookupEntry {
            idx: e.idx,
            condition: e.condition,
            label: e.label,
        });
    }

    // Build param map: param_id → ParameterRow
    let mut param_map: std::collections::HashMap<i32, ParameterRow> =
        std::collections::HashMap::new();
    for p in param_rows {
        param_map.insert(p.id, ParameterRow {
            id: p.id,
            name: p.name,
            local_id: p.local_id,
            service: p.service,
            data_type: p.data_type,
            formula: p.formula,
            unit: p.unit,
            decimals: p.decimals,
            writable: p.writable != 0,
            lookup_entries: param_lookups.remove(&p.id).unwrap_or_default(),
        });
    }

    // Build group_id → ordered param_ids map
    let mut group_params: std::collections::HashMap<i32, Vec<i32>> =
        std::collections::HashMap::new();
    for gp in group_param_rows {
        group_params.entry(gp.group_id).or_default().push(gp.parameter_id);
    }

    Ok(group_rows
        .into_iter()
        .map(|g| {
            let param_ids = group_params.get(&g.id).cloned().unwrap_or_default();
            let parameters = param_ids
                .into_iter()
                .filter_map(|pid| param_map.get(&pid).cloned())
                .collect();
            GroupRow { id: g.id, name: g.name, parameters }
        })
        .collect())
}

#[tauri::command]
pub async fn get_procedures(
    ecu_id: i32,
    db: State<'_, DbState>,
) -> Result<Vec<ProcedureRow>, String> {
    let ecu = Ecus::find_by_id(ecu_id)
        .one(&db.0)
        .await
        .map_err(|e| e.to_string())?
        .ok_or_else(|| format!("ECU {ecu_id} not found"))?;
    let ecu_runnable = ecu_supports_bare_procedures(&ecu.protocol, &ecu.bus);

    let proc_rows = Procedures::find()
        .filter(procedures::Column::EcuId.eq(ecu_id))
        .order_by_asc(procedures::Column::Id)
        .all(&db.0)
        .await
        .map_err(|e| e.to_string())?;

    let step_rows = ProcedureSteps::find()
        .filter(procedure_steps::Column::EcuId.eq(ecu_id))
        .order_by_asc(procedure_steps::Column::Seq)
        .all(&db.0)
        .await
        .map_err(|e| e.to_string())?;

    let branch_rows = StepBranches::find()
        .filter(step_branches::Column::EcuId.eq(ecu_id))
        .order_by_asc(step_branches::Column::Idx)
        .all(&db.0)
        .await
        .map_err(|e| e.to_string())?;

    // Build branch map: (procedure_id, step_seq) → Vec<StepBranchRow>
    let mut branch_map: std::collections::HashMap<(i32, i32), Vec<StepBranchRow>> =
        std::collections::HashMap::new();
    for b in branch_rows {
        branch_map.entry((b.procedure_id, b.step_seq)).or_default().push(StepBranchRow {
            idx: b.idx,
            condition: b.condition,
            target_seq: b.target_seq,
            status: b.status,
        });
    }

    // Build step map: procedure_id → Vec<ProcedureStepRow>
    let mut step_map: std::collections::HashMap<i32, Vec<ProcedureStepRow>> =
        std::collections::HashMap::new();
    for s in step_rows {
        let branches = branch_map.remove(&(s.procedure_id, s.seq)).unwrap_or_default();
        step_map.entry(s.procedure_id).or_default().push(ProcedureStepRow {
            seq: s.seq,
            title: s.title,
            instruction: s.instruction,
            reference: s.reference,
            request_type: s.request_type,
            local_id: s.local_id,
            wait_time_ms: s.wait_time_ms,
            ends_cycle: s.ends_cycle != 0,
            branches,
        });
    }

    Ok(proc_rows
        .into_iter()
        .map(|p| {
            let steps = step_map.remove(&p.id).unwrap_or_default();
            let is_runnable = ecu_runnable && steps.is_empty();
            ProcedureRow {
                id: p.id,
                name: p.name,
                local_id: p.local_id,
                reboot_after: p.reboot_after != 0,
                steps,
                is_runnable,
            }
        })
        .collect())
}

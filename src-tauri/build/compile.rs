use anyhow::{Context, Result};
use rusqlite::{params, Connection};
use std::path::Path;
use walkdir::WalkDir;

use crate::models::*;

pub fn compile(data_dir: &Path, schema_path: &Path, db_path: &Path) -> Result<()> {
    let schema = std::fs::read_to_string(schema_path)
        .with_context(|| format!("reading migration {:?}", schema_path))?;

    if db_path.exists() {
        std::fs::remove_file(db_path)?;
    }
    // Ensure parent directory exists
    if let Some(parent) = db_path.parent() {
        std::fs::create_dir_all(parent)?;
    }

    let conn = Connection::open(db_path)?;
    conn.execute_batch(&schema)?;
    conn.execute_batch("PRAGMA foreign_keys=OFF;")?;

    conn.execute_batch("BEGIN")?;
    insert_shared(&conn, data_dir)?;

    insert_ecus(&conn, &data_dir.join("ecus"))?;
    insert_vehicles(&conn, &data_dir.join("vehicles"))?;
    conn.execute_batch("COMMIT")?;

    Ok(())
}

// ── Shared reference tables ───────────────────────────────────────────────────

#[derive(serde::Deserialize)]
struct ProtocolRow { id: i64, name: String }
#[derive(serde::Deserialize)]
struct ModuleFunctionRow { id: i64, name: String }
#[derive(serde::Deserialize)]
struct NakResponseRow { code: i64, description: String }
#[derive(serde::Deserialize)]
struct StepRequestTypeRow { id: i64, name: String }

fn insert_shared(conn: &Connection, data_dir: &Path) -> Result<()> {
    let yaml = std::fs::read_to_string(data_dir.join("shared/protocols.yaml"))?;
    for p in serde_yaml::from_str::<Vec<ProtocolRow>>(&yaml)? {
        conn.execute("INSERT OR REPLACE INTO protocols (id,name) VALUES(?1,?2)", params![p.id, p.name])?;
    }
    let yaml = std::fs::read_to_string(data_dir.join("shared/module-functions.yaml"))?;
    for m in serde_yaml::from_str::<Vec<ModuleFunctionRow>>(&yaml)? {
        conn.execute("INSERT OR REPLACE INTO module_functions (id,name) VALUES(?1,?2)", params![m.id, m.name])?;
    }
    let yaml = std::fs::read_to_string(data_dir.join("shared/nak-responses.yaml"))?;
    for n in serde_yaml::from_str::<Vec<NakResponseRow>>(&yaml)? {
        conn.execute("INSERT OR REPLACE INTO nak_responses (code,description) VALUES(?1,?2)", params![n.code, n.description])?;
    }
    let yaml = std::fs::read_to_string(data_dir.join("shared/step-request-types.yaml"))?;
    for s in serde_yaml::from_str::<Vec<StepRequestTypeRow>>(&yaml)? {
        conn.execute("INSERT OR REPLACE INTO step_request_types (id,name) VALUES(?1,?2)", params![s.id, s.name])?;
    }
    Ok(())
}

// ── ECUs ──────────────────────────────────────────────────────────────────────

fn insert_ecus(conn: &Connection, ecu_dir: &Path) -> Result<usize> {
    let mut count = 0;
    for entry in yaml_files(ecu_dir) {
        let yaml = std::fs::read_to_string(entry.path())
            .with_context(|| format!("reading {:?}", entry.path()))?;
        let ecu: EcuFile = serde_yaml::from_str(&yaml)
            .with_context(|| format!("parsing {:?}", entry.path()))?;
        insert_ecu(conn, &ecu)?;
        count += 1;
    }
    Ok(count)
}

fn insert_ecu(conn: &Connection, ecu: &EcuFile) -> Result<()> {
    let k = ecu.kline.as_ref();
    let t = k.and_then(|k| k.timing.as_ref());
    let c = ecu.can.as_ref();
    let iso = c.and_then(|c| c.isotp.as_ref());
    let sa = ecu.security_access.as_ref();

    conn.execute(
        "INSERT OR REPLACE INTO ecus (
            id,name,supplier,protocol,bus,baud,tester_present,module_function,tester_address,
            kline_ecu_address,kline_keyword,kline_session_byte,
            kline_w0_min,kline_w0_max,kline_w1_min,kline_w1_max,
            kline_w2_min,kline_w2_max,kline_w3_min,kline_w3_max,
            kline_w4_min,kline_w4_max,kline_w5_min,kline_w5_max,
            kline_p1_min,kline_p1_max,kline_p2_min,kline_p2_max,
            kline_p3_min,kline_p3_max,kline_p4_min,kline_p4_max,
            kline_max_block_length,kline_init_retry,kline_char_retry,kline_block_retry,
            can_ecu_address,can_tx_id,can_rx_id,can_extended_addr,
            can_isotp_block_size,can_isotp_st_min,can_isotp_wft_max,
            can_isotp_use_padding,can_isotp_padding_byte,
            sa_seed_request,sa_key_send,sa_seed_bytes,sa_access_param,sa_access_allowed
        ) VALUES (
            ?1,?2,?3,?4,?5,?6,?7,?8,
            ?9,?10,?11,?12,
            ?13,?14,?15,?16,?17,?18,?19,?20,?21,?22,?23,?24,
            ?25,?26,?27,?28,?29,?30,?31,?32,
            ?33,?34,?35,?36,
            ?37,?38,?39,?40,
            ?41,?42,?43,?44,?45,
            ?46,?47,?48,?49,?50
        )",
        params![
            ecu.id, ecu.name, ecu.supplier, ecu.protocol, ecu.bus,
            ecu.baud, ecu.tester_present.unwrap_or(false) as i64,
            ecu.module_function.unwrap_or(0),
            ecu.tester_address,
            k.map(|k| k.ecu_address),
            k.and_then(|k| k.keyword), k.and_then(|k| k.session_byte),
            t.and_then(|t| t.w0_min), t.and_then(|t| t.w0_max),
            t.and_then(|t| t.w1_min), t.and_then(|t| t.w1_max),
            t.and_then(|t| t.w2_min), t.and_then(|t| t.w2_max),
            t.and_then(|t| t.w3_min), t.and_then(|t| t.w3_max),
            t.and_then(|t| t.w4_min), t.and_then(|t| t.w4_max),
            t.and_then(|t| t.w5_min), t.and_then(|t| t.w5_max),
            t.and_then(|t| t.p1_min), t.and_then(|t| t.p1_max),
            t.and_then(|t| t.p2_min), t.and_then(|t| t.p2_max),
            t.and_then(|t| t.p3_min), t.and_then(|t| t.p3_max),
            t.and_then(|t| t.p4_min), t.and_then(|t| t.p4_max),
            k.and_then(|k| k.max_block_length),
            k.and_then(|k| k.init_retry),
            k.and_then(|k| k.char_retry),
            k.and_then(|k| k.block_retry),
            c.map(|c| c.ecu_address), c.map(|c| c.tx_id), c.map(|c| c.rx_id),
            c.and_then(|c| c.extended_addressing).unwrap_or(false) as i64,
            iso.and_then(|i| i.block_size),
            iso.and_then(|i| i.st_min),
            iso.and_then(|i| i.wft_max),
            iso.and_then(|i| i.use_padding).map(|v| v as i64),
            iso.and_then(|i| i.padding_byte),
            sa.map(|s| s.seed_request), sa.map(|s| s.key_send),
            sa.map(|s| s.seed_bytes), sa.and_then(|s| s.access_parameter),
            sa.and_then(|s| s.access_allowed),
        ],
    )?;

    let eid = ecu.id;

    for group in &ecu.groups {
        conn.execute(
            "INSERT OR REPLACE INTO groups (ecu_id,id,name) VALUES(?1,?2,?3)",
            params![eid, group.id, group.name],
        )?;
        for (order, &pid) in group.parameter_ids.iter().enumerate() {
            conn.execute(
                "INSERT OR REPLACE INTO group_parameters (ecu_id,group_id,parameter_id,display_order) VALUES(?1,?2,?3,?4)",
                params![eid, group.id, pid, order as i64],
            )?;
        }
    }

    for info in &ecu.infos {
        conn.execute(
            "INSERT OR REPLACE INTO infos (ecu_id,id,name,local_id,service,formula,data_type,unit,decimals) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9)",
            params![eid, info.id, info.name, info.local_id, info.service, info.formula, info.data_type, info.unit, info.decimals],
        )?;
    }

    for param in &ecu.parameters {
        conn.execute(
            "INSERT OR REPLACE INTO parameters
             (ecu_id,id,name,local_id,service,data_type,formula,unit,decimals,writable,min_value,max_value,formula_write,unit_write)
             VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14)",
            params![eid, param.id, param.name, param.local_id, param.service,
                    param.data_type, param.formula, param.unit, param.decimals.unwrap_or(0),
                    param.writable.unwrap_or(false) as i64, param.min_value, param.max_value,
                    param.formula_write, param.unit_write],
        )?;
        for e in &param.lookup_entries {
            conn.execute(
                "INSERT OR REPLACE INTO parameter_lookup_entries (ecu_id,parameter_id,idx,condition,label) VALUES(?1,?2,?3,?4,?5)",
                params![eid, param.id, e.index, e.condition, e.label],
            )?;
        }
    }

    for fault in &ecu.faults {
        conn.execute(
            "INSERT OR REPLACE INTO faults (ecu_id,id,name,local_id) VALUES(?1,?2,?3,?4)",
            params![eid, fault.id, fault.name, fault.local_id],
        )?;
        for detail in &fault.details {
            conn.execute(
                "INSERT OR REPLACE INTO fault_details (ecu_id,id,name,local_id,service,data_type,formula,unit,decimals) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9)",
                params![eid, detail.id, detail.name, detail.local_id, detail.service,
                        detail.data_type, detail.formula, detail.unit, detail.decimals],
            )?;
            for e in &detail.lookup_entries {
                conn.execute(
                    "INSERT OR REPLACE INTO fault_detail_lookup_entries (ecu_id,fault_detail_id,idx,condition,label) VALUES(?1,?2,?3,?4,?5)",
                    params![eid, detail.id, e.index, e.condition, e.label],
                )?;
            }
        }
        for &ec_id in &fault.environmental_conditions {
            conn.execute(
                "INSERT OR REPLACE INTO fault_environmental_conditions (ecu_id,fault_id,environmental_condition_id) VALUES(?1,?2,?3)",
                params![eid, fault.id, ec_id],
            )?;
        }
    }

    for ec in &ecu.environmental_conditions {
        conn.execute(
            "INSERT OR REPLACE INTO environmental_conditions (ecu_id,id,name,local_id,service,data_type,formula,unit,decimals) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9)",
            params![eid, ec.id, ec.name, ec.local_id, ec.service, ec.data_type, ec.formula, ec.unit, ec.decimals],
        )?;
        for e in &ec.lookup_entries {
            conn.execute(
                "INSERT OR REPLACE INTO environmental_condition_lookup_entries (ecu_id,environmental_condition_id,idx,condition,label) VALUES(?1,?2,?3,?4,?5)",
                params![eid, ec.id, e.index, e.condition, e.label],
            )?;
        }
    }

    for proc in &ecu.procedures {
        conn.execute(
            "INSERT OR REPLACE INTO procedures (ecu_id,id,name,local_id,init_bytes,reboot_after) VALUES(?1,?2,?3,?4,?5,?6)",
            params![eid, proc.id, proc.name, proc.local_id, proc.init_bytes, proc.reboot_after.unwrap_or(false) as i64],
        )?;
        for step in &proc.steps {
            conn.execute(
                "INSERT OR REPLACE INTO procedure_steps
                 (ecu_id,procedure_id,seq,title,instruction,reference,request_type,local_id,wait_time_ms,min_value,max_value,ends_cycle,phase)
                 VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13)",
                params![eid, proc.id, step.seq, step.title, step.instruction, step.reference,
                        step.request_type, step.local_id, step.wait_time_ms,
                        step.min_value, step.max_value,
                        step.ends_cycle.unwrap_or(false) as i64, step.phase],
            )?;
            for b in &step.branches {
                conn.execute(
                    "INSERT OR REPLACE INTO step_branches (ecu_id,procedure_id,step_seq,idx,condition,target_seq,status) VALUES(?1,?2,?3,?4,?5,?6,?7)",
                    params![eid, proc.id, step.seq, b.index, b.condition, b.target_seq, b.status],
                )?;
            }
        }
    }

    Ok(())
}

// ── Vehicles ──────────────────────────────────────────────────────────────────

fn insert_vehicles(conn: &Connection, vehicle_dir: &Path) -> Result<usize> {
    let mut count = 0;
    for entry in yaml_files(vehicle_dir) {
        let yaml = std::fs::read_to_string(entry.path())
            .with_context(|| format!("reading {:?}", entry.path()))?;
        let v: VehicleFile = serde_yaml::from_str(&yaml)
            .with_context(|| format!("parsing {:?}", entry.path()))?;

        conn.execute(
            "INSERT OR REPLACE INTO vehicles (id,name,code,make,cable,key_ecu_id,dashboard_ecu_id,vin_ecu_id,vin_rli_id)
             VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9)",
            params![v.id, v.name, v.code, v.make, v.cable,
                    v.key_ecu_id, v.dashboard_ecu_id,
                    v.vin.as_ref().map(|r| r.ecu_id),
                    v.vin.as_ref().map(|r| r.rli_id)],
        )?;

        for (idx, ecu_ref) in v.ecus.iter().enumerate() {
            conn.execute(
                "INSERT OR REPLACE INTO vehicle_ecus (vehicle_id,ecu_id,display_order,eol_order) VALUES(?1,?2,?3,?4)",
                params![v.id, ecu_ref.ecu_id, idx as i64, ecu_ref.eol_order],
            )?;
        }
        count += 1;
    }
    Ok(count)
}

fn yaml_files(dir: &Path) -> impl Iterator<Item = walkdir::DirEntry> + use<> {
    WalkDir::new(dir)
        .sort_by_file_name()
        .into_iter()
        .filter_map(|e| e.ok())
        .filter(|e| e.path().extension().is_some_and(|x| x == "yaml"))
}

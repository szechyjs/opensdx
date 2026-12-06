use serde::{Deserialize, Serialize};

// ── YAML output models ──────────────────────────────────────────────────────
// These mirror the JSON Schema definitions and are serialized directly to YAML.

#[derive(Debug, Serialize, Deserialize)]
pub struct EcuFile {
    pub id: i64,
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub supplier: Option<String>,
    pub protocol: String,
    pub bus: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub baud: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tester_present: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub module_function: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tester_address: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub kline: Option<KlineParams>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub can: Option<CanParams>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub security_access: Option<SecurityAccess>,
    #[serde(skip_serializing_if = "Vec::is_empty", default)]
    pub groups: Vec<Group>,
    #[serde(skip_serializing_if = "Vec::is_empty", default)]
    pub infos: Vec<InfoItem>,
    #[serde(skip_serializing_if = "Vec::is_empty", default)]
    pub parameters: Vec<Parameter>,
    #[serde(skip_serializing_if = "Vec::is_empty", default)]
    pub faults: Vec<Fault>,
    #[serde(skip_serializing_if = "Vec::is_empty", default)]
    pub environmental_conditions: Vec<EnvironmentalCondition>,
    #[serde(skip_serializing_if = "Vec::is_empty", default)]
    pub procedures: Vec<Procedure>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct KlineParams {
    pub ecu_address: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub keyword: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub session_byte: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub timing: Option<KlineTiming>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_block_length: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub init_retry: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub char_retry: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub block_retry: Option<i64>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct KlineTiming {
    #[serde(skip_serializing_if = "Option::is_none")] pub w0_min: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")] pub w0_max: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")] pub w1_min: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")] pub w1_max: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")] pub w2_min: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")] pub w2_max: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")] pub w3_min: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")] pub w3_max: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")] pub w4_min: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")] pub w4_max: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")] pub w5_min: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")] pub w5_max: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")] pub p1_min: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")] pub p1_max: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")] pub p2_min: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")] pub p2_max: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")] pub p3_min: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")] pub p3_max: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")] pub p4_min: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")] pub p4_max: Option<i64>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct CanParams {
    pub ecu_address: i64,
    pub tx_id: i64,
    pub rx_id: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub extended_addressing: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub isotp: Option<IsotpParams>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct IsotpParams {
    #[serde(skip_serializing_if = "Option::is_none")] pub block_size: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")] pub st_min: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")] pub wft_max: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")] pub use_padding: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")] pub padding_byte: Option<i64>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct SecurityAccess {
    pub seed_request: i64,
    pub key_send: i64,
    pub seed_bytes: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub access_parameter: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub access_allowed: Option<i64>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct Group {
    pub id: i64,
    pub name: String,
    #[serde(skip_serializing_if = "Vec::is_empty", default)]
    pub parameter_ids: Vec<i64>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct InfoItem {
    pub id: i64,
    pub name: String,
    pub local_id: String,
    pub service: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub formula: Option<String>,
    #[serde(rename = "type")]
    pub data_type: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub unit: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub decimals: Option<i64>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct Parameter {
    pub id: i64,
    pub name: String,
    pub local_id: String,
    pub service: String,
    #[serde(rename = "type")]
    pub data_type: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub formula: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub unit: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub decimals: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub writable: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub min_value: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_value: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub formula_write: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub unit_write: Option<String>,
    #[serde(skip_serializing_if = "Vec::is_empty", default)]
    pub lookup_entries: Vec<LookupEntry>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct LookupEntry {
    pub index: i64,
    pub condition: String,
    pub label: String,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct Fault {
    pub id: i64,
    pub name: String,
    pub local_id: String,
    #[serde(skip_serializing_if = "Vec::is_empty", default)]
    pub details: Vec<FaultDetail>,
    #[serde(skip_serializing_if = "Vec::is_empty", default)]
    pub environmental_conditions: Vec<i64>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct FaultDetail {
    pub id: i64,
    pub name: String,
    pub local_id: String,
    pub service: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub formula: Option<String>,
    #[serde(rename = "type")]
    pub data_type: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub unit: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub decimals: Option<i64>,
    #[serde(skip_serializing_if = "Vec::is_empty", default)]
    pub lookup_entries: Vec<LookupEntry>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct EnvironmentalCondition {
    pub id: i64,
    pub name: String,
    pub local_id: String,
    pub service: String,
    #[serde(rename = "type")]
    pub data_type: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub formula: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub unit: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub decimals: Option<i64>,
    #[serde(skip_serializing_if = "Vec::is_empty", default)]
    pub lookup_entries: Vec<LookupEntry>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct Procedure {
    pub id: i64,
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub local_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub init_bytes: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reboot_after: Option<bool>,
    #[serde(skip_serializing_if = "Vec::is_empty", default)]
    pub steps: Vec<ProcedureStep>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct ProcedureStep {
    pub seq: i64,
    pub title: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub instruction: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reference: Option<String>,
    pub request_type: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub local_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub wait_time_ms: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub min_value: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_value: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ends_cycle: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub phase: Option<i64>,
    #[serde(skip_serializing_if = "Vec::is_empty", default)]
    pub branches: Vec<StepBranch>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct StepBranch {
    pub index: i64,
    pub condition: String,
    pub target_seq: i64,
    pub status: i64,
}

// ── Vehicle YAML model ───────────────────────────────────────────────────────

#[derive(Debug, Serialize, Deserialize)]
pub struct VehicleFile {
    pub id: i64,
    pub name: String,
    pub code: String,
    pub make: String,
    pub cable: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub key_ecu_id: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dashboard_ecu_id: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub vin: Option<VinRef>,
    pub ecus: Vec<VehicleEcu>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct VinRef {
    pub ecu_id: i64,
    pub rli_id: i64,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct VehicleEcu {
    pub ecu_id: i64,
    pub eol_order: i64,
}

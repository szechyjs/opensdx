export interface Vehicle {
  id: number;
  name: string;
  code: string;
  make: "ferrari" | "maserati";
  cable: string;
}

export interface EcuSummary {
  id: number;
  name: string;
  supplier?: string;
  protocol: string;
  bus: string;
  tester_present: boolean;
  eol_order: number;
}

export interface EcuDetail {
  id: number;
  name: string;
  supplier?: string;
  protocol: string;
  bus: string;
  baud?: number;
  tester_present: boolean;
  module_function: number;
  kline_ecu_address?: number;
  tester_address?: number;
  kline_session_byte?: number;
  can_ecu_address?: number;
  can_tx_id?: number;
  can_rx_id?: number;
  can_extended_addr: boolean;
  has_security_access: boolean;
  sa_seed_bytes?: number;
}

export interface InfoRow {
  id: number;
  name: string;
  local_id: string;
  service: string;
  formula?: string;
  data_type: string;
  unit?: string;
  decimals?: number;
}

export interface LookupEntry {
  idx: number;
  condition: string;
  label: string;
}

export interface FaultDetailRow {
  id: number;
  name: string;
  local_id: string;
  service: string;
  data_type: string;
  formula?: string;
  unit?: string;
  decimals?: number;
  lookup_entries: LookupEntry[];
}

export interface FaultRow {
  id: number;
  name: string;
  local_id: string;
  details: FaultDetailRow[];
}

export interface ParameterRow {
  id: number;
  name: string;
  local_id: string;
  service: string;
  data_type: string;
  formula?: string;
  unit?: string;
  decimals: number;
  writable: boolean;
  lookup_entries: LookupEntry[];
}

export interface GroupRow {
  id: number;
  name: string;
  parameters: ParameterRow[];
}

export interface StepBranchRow {
  idx: number;
  condition: string;
  target_seq: number;
  status: number;
}

export interface ProcedureStepRow {
  seq: number;
  title: string;
  instruction?: string;
  reference?: string;
  request_type: number;
  local_id?: string;
  wait_time_ms?: number;
  ends_cycle: boolean;
  branches: StepBranchRow[];
}

export interface ProcedureRow {
  id: number;
  name: string;
  local_id?: string;
  reboot_after: boolean;
  steps: ProcedureStepRow[];
  is_runnable: boolean;
}

export interface ConnectResult {
  ecu_id: number;
  transport: "kline" | "can";
  init_method?: "fast" | "slow";
}

export interface ConnectionStatus {
  connected: boolean;
  transport?: "kline" | "can";
  init_method?: "fast" | "slow";
}

import { invoke } from "@tauri-apps/api/core";
import type {
  Vehicle,
  EcuSummary,
  EcuDetail,
  InfoRow,
  FaultRow,
  GroupRow,
  ProcedureRow,
  ConnectResult,
  ConnectionStatus,
} from "../types";

export const api = {
  getVehicles: (): Promise<Vehicle[]> => invoke("get_vehicles"),

  getEcusForVehicle: (vehicleId: number): Promise<EcuSummary[]> =>
    invoke("get_ecus_for_vehicle", { vehicleId }),

  getEcu: (ecuId: number): Promise<EcuDetail> =>
    invoke("get_ecu", { ecuId }),

  getInfos: (ecuId: number): Promise<InfoRow[]> =>
    invoke("get_infos", { ecuId }),

  getFaults: (ecuId: number): Promise<FaultRow[]> =>
    invoke("get_faults", { ecuId }),

  getParameters: (ecuId: number): Promise<GroupRow[]> =>
    invoke("get_parameters", { ecuId }),

  getProcedures: (ecuId: number): Promise<ProcedureRow[]> =>
    invoke("get_procedures", { ecuId }),

  listPorts: (bus?: string): Promise<string[]> => invoke("list_ports", { bus }),

  connectEcu: (ecuId: number, port: string): Promise<ConnectResult> =>
    invoke("connect_ecu", { ecuId, port }),

  disconnectEcu: (ecuId: number): Promise<void> =>
    invoke("disconnect_ecu", { ecuId }),

  getConnectionStatus: (ecuId: number): Promise<ConnectionStatus> =>
    invoke("connection_status", { ecuId }),

  readParameter: (ecuId: number, parameterId: number): Promise<string> =>
    invoke("read_parameter", { ecuId, parameterId }),

  readInfo: (ecuId: number, infoId: number): Promise<string> =>
    invoke("read_info", { ecuId, infoId }),

  runProcedure: (ecuId: number, procedureId: number): Promise<number[]> =>
    invoke("run_procedure", { ecuId, procedureId }),
};

import { useState, useEffect, useMemo } from "react";
import { useNavigate, useParams, Link } from "react-router-dom";
import { api } from "../api";
import type { EcuSummary } from "../types";

const BUS_LABELS: Record<string, string> = {
  k_line_iso1: "K-Line ISO1",
  k_line_iso2: "K-Line ISO2",
  can_b: "CAN-B",
  can_c: "CAN-C",
};

const PROTOCOL_LABELS: Record<string, string> = {
  kwp2000: "KWP2000",
  uds: "UDS",
  uds_np: "UDS NP",
  uds_line2: "UDS L2",
  bridge_sd3: "Bridge",
  vodafone_lin: "LIN",
};

export default function EcuList() {
  const { vehicleId } = useParams<{ vehicleId: string }>();
  const navigate = useNavigate();
  const [ecus, setEcus] = useState<EcuSummary[]>([]);
  const [query, setQuery] = useState("");
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    if (!vehicleId) return;
    api
      .getEcusForVehicle(Number(vehicleId))
      .then(setEcus)
      .catch((e) => setError(String(e)))
      .finally(() => setLoading(false));
  }, [vehicleId]);

  const filtered = useMemo(() => {
    const q = query.toLowerCase();
    return q
      ? ecus.filter(
          (e) =>
            e.name.toLowerCase().includes(q) ||
            (e.supplier ?? "").toLowerCase().includes(q)
        )
      : ecus;
  }, [ecus, query]);

  if (loading) return <div className="loading">Loading ECUs…</div>;
  if (error) return <div className="error">Error: {error}</div>;

  return (
    <div className="page ecu-list">
      <header className="page-header">
        <Link to="/" className="back-link">← Vehicles</Link>
        <input
          className="search"
          type="search"
          placeholder="Search ECUs…"
          value={query}
          onChange={(e) => setQuery(e.target.value)}
        />
      </header>

      <ul className="ecu-rows">
        {filtered.map((ecu) => (
          <li
            key={ecu.id}
            className="ecu-row"
            onClick={() => navigate(`/vehicles/${vehicleId}/ecus/${ecu.id}`)}
            role="button"
            tabIndex={0}
            onKeyDown={(e) => e.key === "Enter" && navigate(`/vehicles/${vehicleId}/ecus/${ecu.id}`)}
          >
            <div className="ecu-row-name">{ecu.name}</div>
            <div className="ecu-row-meta">
              {ecu.supplier && <span className="ecu-supplier">{ecu.supplier}</span>}
              <span className={`badge badge-protocol`}>
                {PROTOCOL_LABELS[ecu.protocol] ?? ecu.protocol}
              </span>
              <span className={`badge badge-bus badge-bus-${ecu.bus}`}>
                {BUS_LABELS[ecu.bus] ?? ecu.bus}
              </span>
              {ecu.tester_present && <span className="badge badge-tp">TP</span>}
            </div>
          </li>
        ))}
        {filtered.length === 0 && (
          <li className="empty">No ECUs match "{query}"</li>
        )}
      </ul>
    </div>
  );
}

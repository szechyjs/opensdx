import { useState, useEffect, useMemo, useRef } from "react";
import { useParams, Link } from "react-router-dom";
import { api } from "../api";
import { getFavorites, toggleFavorite } from "../lib/favorites";
import type {
  EcuDetail,
  InfoRow,
  FaultRow,
  GroupRow,
  ProcedureRow,
  ConnectionStatus,
} from "../types";

type Tab = "info" | "faults" | "parameters" | "diagnostics";

export default function EcuDetailPage() {
  const { vehicleId, ecuId } = useParams<{ vehicleId: string; ecuId: string }>();
  const id = Number(ecuId);
  const [ecu, setEcu] = useState<EcuDetail | null>(null);
  const [tab, setTab] = useState<Tab>("info");
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);

  const [ports, setPorts] = useState<string[]>([]);
  const [selectedPort, setSelectedPort] = useState<string>("");
  const [connection, setConnection] = useState<ConnectionStatus>({ connected: false });
  const [connecting, setConnecting] = useState(false);
  const [connectError, setConnectError] = useState<string | null>(null);
  const idRef = useRef(id);
  idRef.current = id;

  useEffect(() => {
    api
      .getEcu(id)
      .then(setEcu)
      .catch((e) => setError(String(e)))
      .finally(() => setLoading(false));
  }, [id]);

  useEffect(() => {
    api.listPorts(ecu?.bus).then((p) => {
      setPorts(p);
      if (p.length === 1) setSelectedPort(p[0]);
    }).catch(() => setPorts([]));
  }, [ecu?.bus]);

  // Mirror real SDX's per-ECU connection lifecycle: disconnect whenever the
  // selected ECU changes or this page is navigated away from.
  useEffect(() => {
    setConnection({ connected: false });
    setConnectError(null);
    return () => {
      api.disconnectEcu(idRef.current).catch(() => {});
    };
  }, [id]);

  const handleConnect = async () => {
    if (!selectedPort) return;
    setConnecting(true);
    setConnectError(null);
    try {
      const result = await api.connectEcu(id, selectedPort);
      setConnection({ connected: true, transport: result.transport, init_method: result.init_method });
    } catch (e) {
      setConnectError(String(e));
      setConnection({ connected: false });
    } finally {
      setConnecting(false);
    }
  };

  const handleDisconnect = async () => {
    await api.disconnectEcu(id).catch(() => {});
    setConnection({ connected: false });
  };

  if (loading) return <div className="loading">Loading ECU…</div>;
  if (error) return <div className="error">Error: {error}</div>;
  if (!ecu) return null;

  return (
    <div className="page ecu-detail">
      <header className="page-header">
        <Link to={`/vehicles/${vehicleId}`} className="back-link">← {ecu.name}</Link>
      </header>

      <div className="ecu-detail-header">
        <div className="ecu-detail-title">
          <h2>{ecu.name}</h2>
          {ecu.supplier && <span className="ecu-detail-supplier">{ecu.supplier}</span>}
        </div>
        <div className="ecu-detail-badges">
          <ConnectionBadge ecu={ecu} />
        </div>
      </div>

      <div className="connection-panel">
        {connection.connected ? (
          <>
            <span className="badge badge-connected">
              Connected{connection.transport === "can" ? " (CAN)" : connection.init_method ? ` (${connection.init_method} init)` : ""}
            </span>
            <button className="btn" onClick={handleDisconnect}>Disconnect</button>
          </>
        ) : (
          <>
            <select
              className="port-select"
              value={selectedPort}
              onChange={(e) => setSelectedPort(e.target.value)}
            >
              {ports.length === 0 && <option value="">No ports found</option>}
              {ports.length > 0 && !selectedPort && (
                <option value="">Select port…</option>
              )}
              {ports.map((p) => (
                <option key={p} value={p}>{p}</option>
              ))}
            </select>
            <button
              className="btn btn-primary"
              disabled={!selectedPort || connecting}
              onClick={handleConnect}
            >
              {connecting ? "Connecting…" : "Connect"}
            </button>
            {connectError && <span className="error-text">{connectError}</span>}
          </>
        )}
      </div>

      <nav className="tab-bar">
        {(["info", "faults", "parameters", "diagnostics"] as Tab[]).map((t) => (
          <button
            key={t}
            className={`tab-btn${tab === t ? " active" : ""}`}
            onClick={() => setTab(t)}
          >
            {t.charAt(0).toUpperCase() + t.slice(1)}
          </button>
        ))}
      </nav>

      <div className="tab-content">
        {tab === "info" && <InfoTab ecuId={id} connected={connection.connected} />}
        {tab === "faults" && <FaultsTab ecuId={id} />}
        {tab === "parameters" && <ParametersTab ecuId={id} connected={connection.connected} />}
        {tab === "diagnostics" && <DiagnosticsTab ecuId={id} connected={connection.connected} />}
      </div>
    </div>
  );
}

function ConnectionBadge({ ecu }: { ecu: EcuDetail }) {
  const proto = ecu.protocol.toUpperCase().replace("_", " ");
  const bus: Record<string, string> = {
    k_line_iso1: "K-Line ISO1",
    k_line_iso2: "K-Line ISO2",
    can_b: "CAN-B",
    can_c: "CAN-C",
  };
  return (
    <>
      <span className="badge badge-protocol">{proto}</span>
      <span className={`badge badge-bus badge-bus-${ecu.bus}`}>{bus[ecu.bus] ?? ecu.bus}</span>
      {ecu.baud && <span className="badge badge-baud">{(ecu.baud / 1000).toFixed(0)}k</span>}
      {ecu.tester_present && <span className="badge badge-tp">TP</span>}
      {ecu.has_security_access && <span className="badge badge-sa">SEC</span>}
    </>
  );
}

// ── Info Tab ──────────────────────────────────────────────────────────────────

function InfoTab({ ecuId, connected }: { ecuId: number; connected: boolean }) {
  const [rows, setRows] = useState<InfoRow[]>([]);
  const [query, setQuery] = useState("");
  const [loading, setLoading] = useState(true);
  const [values, setValues] = useState<Record<number, string>>({});
  const [refreshing, setRefreshing] = useState(false);

  useEffect(() => {
    api.getInfos(ecuId).then(setRows).finally(() => setLoading(false));
  }, [ecuId]);

  const refresh = async () => {
    setRefreshing(true);
    try {
      for (const r of rows) {
        try {
          const value = await api.readInfo(ecuId, r.id);
          setValues((v) => ({ ...v, [r.id]: value }));
        } catch (e) {
          setValues((v) => ({ ...v, [r.id]: `Error: ${e}` }));
        }
      }
    } finally {
      setRefreshing(false);
    }
  };

  // SDX reads INFO once per session (not continuously polled), so mirror
  // that: auto-refresh once when connection is established (or rows finish
  // loading while already connected), plus a manual Refresh button.
  useEffect(() => {
    if (connected && rows.length > 0) {
      refresh();
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [connected, rows]);

  const filtered = useMemo(() => {
    const q = query.toLowerCase();
    return q ? rows.filter((r) => r.name.toLowerCase().includes(q)) : rows;
  }, [rows, query]);

  if (loading) return <div className="loading">Loading…</div>;

  return (
    <div className="tab-pane">
      <div className="tab-pane-toolbar">
        <TabSearch value={query} onChange={setQuery} placeholder="Search info items…" count={filtered.length} total={rows.length} />
        {connected && (
          <button className="btn" disabled={refreshing} onClick={refresh}>
            {refreshing ? "Refreshing…" : "Refresh"}
          </button>
        )}
      </div>
      {filtered.length === 0 ? (
        <p className="empty">{rows.length === 0 ? "No info items." : `No items match "${query}"`}</p>
      ) : connected ? (
        <table className="data-table">
          <thead>
            <tr><th>Name</th><th>Value</th><th>Unit</th></tr>
          </thead>
          <tbody>
            {filtered.map((r) => (
              <tr key={r.id}>
                <td>{r.name}</td>
                <td className="read-value">{values[r.id] ?? "—"}</td>
                <td>{r.unit ?? "—"}</td>
              </tr>
            ))}
          </tbody>
        </table>
      ) : (
        <table className="data-table">
          <thead>
            <tr><th>Name</th><th>Service ID</th><th>Type</th><th>Formula</th><th>Unit</th></tr>
          </thead>
          <tbody>
            {filtered.map((r) => (
              <tr key={r.id}>
                <td>{r.name}</td>
                <td><code>{r.local_id}</code></td>
                <td><span className="type-badge">{r.data_type}</span></td>
                <td><code className="formula">{r.formula ?? "—"}</code></td>
                <td>{r.unit ?? "—"}</td>
              </tr>
            ))}
          </tbody>
        </table>
      )}
    </div>
  );
}

// ── Faults Tab ────────────────────────────────────────────────────────────────

function FaultsTab({ ecuId }: { ecuId: number }) {
  const [rows, setRows] = useState<FaultRow[]>([]);
  const [query, setQuery] = useState("");
  const [loading, setLoading] = useState(true);
  const [expanded, setExpanded] = useState<Set<number>>(new Set());

  useEffect(() => {
    api.getFaults(ecuId).then(setRows).finally(() => setLoading(false));
  }, [ecuId]);

  const filtered = useMemo(() => {
    const q = query.toLowerCase();
    return q ? rows.filter((r) => r.name.toLowerCase().includes(q) || r.local_id.toLowerCase().includes(q)) : rows;
  }, [rows, query]);

  const toggle = (id: number) =>
    setExpanded((s) => { const n = new Set(s); n.has(id) ? n.delete(id) : n.add(id); return n; });

  if (loading) return <div className="loading">Loading…</div>;

  return (
    <div className="tab-pane">
      <TabSearch value={query} onChange={setQuery} placeholder="Search fault codes…" count={filtered.length} total={rows.length} />
      {filtered.length === 0 ? (
        <p className="empty">{rows.length === 0 ? "No fault codes." : `No faults match "${query}"`}</p>
      ) : (
        <ul className="fault-list">
          {filtered.map((f) => (
            <li key={f.id} className="fault-item">
              <div
                className={`fault-header${f.details.length > 0 ? " expandable" : ""}`}
                onClick={() => f.details.length > 0 && toggle(f.id)}
              >
                <code className="fault-id">{f.local_id}</code>
                <span className="fault-name">{f.name}</span>
                {f.details.length > 0 && (
                  <span className="expand-icon">{expanded.has(f.id) ? "▾" : "▸"}</span>
                )}
              </div>
              {expanded.has(f.id) && f.details.length > 0 && (
                <div className="fault-details">
                  <table className="data-table">
                    <thead><tr><th>Detail</th><th>Type</th><th>Formula</th><th>Unit</th></tr></thead>
                    <tbody>
                      {f.details.map((d) => (
                        <tr key={d.id}>
                          <td>{d.name}</td>
                          <td><span className="type-badge">{d.data_type}</span></td>
                          <td><code className="formula">{d.formula ?? "—"}</code></td>
                          <td>{d.unit ?? "—"}</td>
                        </tr>
                      ))}
                    </tbody>
                  </table>
                </div>
              )}
            </li>
          ))}
        </ul>
      )}
    </div>
  );
}

// ── Parameters Tab ────────────────────────────────────────────────────────────

function ParametersTab({ ecuId, connected }: { ecuId: number; connected: boolean }) {
  const [groups, setGroups] = useState<GroupRow[]>([]);
  const [query, setQuery] = useState("");
  const [loading, setLoading] = useState(true);
  const [collapsed, setCollapsed] = useState<Set<number>>(new Set());
  const [values, setValues] = useState<Record<number, string>>({});
  const [favorites, setFavorites] = useState<number[]>([]);

  const isPersonalGroup = (g: GroupRow) => g.name.trim().toLowerCase() === "personal";

  useEffect(() => {
    setFavorites(getFavorites(ecuId));
  }, [ecuId]);

  const toggleFav = (parameterId: number) => {
    setFavorites(toggleFavorite(ecuId, parameterId));
  };

  useEffect(() => {
    api.getParameters(ecuId).then((g) => {
      setGroups(g);
      // All groups (including "Personal") start collapsed.
      setCollapsed(new Set(g.map((group) => group.id)));
    }).finally(() => setLoading(false));
  }, [ecuId]);

  const totalParams = groups.reduce((n, g) => n + g.parameters.length, 0);

  // opensdx's bundled DB already ships a real "Personal" group per ECU
  // (analogous to real SDX's always-present ID_GROUP=0 "PERSONALI" group).
  // Since that DB is read-only, we can't persist membership into it, so we
  // override its displayed contents with our client-side (localStorage)
  // favorites list instead of injecting a separate synthetic group.
  const groupsWithFavorites = useMemo(() => {
    const allParams = groups.flatMap((g) => g.parameters);
    return groups.map((g) =>
      isPersonalGroup(g)
        ? { ...g, parameters: allParams.filter((p) => favorites.includes(p.id)) }
        : g
    );
  }, [groups, favorites]);

  const filtered = useMemo(() => {
    const q = query.toLowerCase();
    if (!q) return groupsWithFavorites;
    return groupsWithFavorites
      .map((g) => ({
        ...g,
        parameters: g.parameters.filter(
          (p) => p.name.toLowerCase().includes(q) || p.local_id.toLowerCase().includes(q)
        ),
      }))
      .filter((g) => g.parameters.length > 0 || isPersonalGroup(g));
  }, [groupsWithFavorites, query]);

  const filteredCount = filtered.reduce((n, g) => n + g.parameters.length, 0);

  const toggleGroup = (id: number) =>
    setCollapsed((s) => { const n = new Set(s); n.has(id) ? n.delete(id) : n.add(id); return n; });

  // IDs of parameters currently visible (i.e. in a non-collapsed, filtered
  // group). Only these are polled, mirroring SDX's "only the selected group
  // tab is read" behavior.
  const visibleParamIds = useMemo(() => {
    const ids: number[] = [];
    for (const g of filtered) {
      if (collapsed.has(g.id)) continue;
      for (const p of g.parameters) ids.push(p.id);
    }
    return ids;
  }, [filtered, collapsed]);
  const visibleParamKey = visibleParamIds.join(",");

  // Continuous round-robin polling loop while connected, matching SDX's
  // CicloAssegnaParametri behavior: read each visible parameter one at a
  // time (K-Line is a single half-duplex connection), then loop back to the
  // start after a short pause. Stops when disconnected, the visible set
  // changes, or this component unmounts.
  useEffect(() => {
    if (!connected || visibleParamIds.length === 0) return;
    let cancelled = false;
    const sleep = (ms: number) => new Promise((r) => setTimeout(r, ms));
    (async () => {
      while (!cancelled) {
        for (const id of visibleParamIds) {
          if (cancelled) break;
          try {
            const value = await api.readParameter(ecuId, id);
            if (!cancelled) setValues((v) => ({ ...v, [id]: value }));
          } catch (e) {
            if (!cancelled) setValues((v) => ({ ...v, [id]: `Error: ${e}` }));
          }
        }
        if (!cancelled) await sleep(300);
      }
    })();
    return () => {
      cancelled = true;
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [ecuId, connected, visibleParamKey]);

  if (loading) return <div className="loading">Loading…</div>;

  return (
    <div className="tab-pane">
      <TabSearch value={query} onChange={setQuery} placeholder="Search parameters…" count={filteredCount} total={totalParams} />
      {filtered.length === 0 ? (
        <p className="empty">{totalParams === 0 ? "No parameters." : `No parameters match "${query}"`}</p>
      ) : (
        <div className="param-groups">
          {filtered.map((g) => (
            <div key={g.id} className="param-group">
              <div className="param-group-header" onClick={() => toggleGroup(g.id)}>
                <span className="expand-icon">{collapsed.has(g.id) ? "▸" : "▾"}</span>
                <span className="param-group-name">{g.name}</span>
                <span className="param-group-count">{g.parameters.length}</span>
              </div>
              {!collapsed.has(g.id) && (
                isPersonalGroup(g) && g.parameters.length === 0 ? (
                  <p className="empty">No favorites yet — star parameters below to add them here.</p>
                ) : connected ? (
                  <table className="data-table">
                    <thead>
                      <tr><th></th><th>Name</th><th>Value</th><th>Unit</th></tr>
                    </thead>
                    <tbody>
                      {g.parameters.map((p) => (
                        <tr key={p.id}>
                          <td>
                            <button
                              className="favorite-toggle"
                              onClick={() => toggleFav(p.id)}
                              title={favorites.includes(p.id) ? "Remove from Personal" : "Add to Personal"}
                            >
                              {favorites.includes(p.id) ? "★" : "☆"}
                            </button>
                          </td>
                          <td>{p.name}</td>
                          <td className="read-value">{values[p.id] ?? "—"}</td>
                          <td>{p.unit ?? "—"}</td>
                        </tr>
                      ))}
                    </tbody>
                  </table>
                ) : (
                  <table className="data-table">
                    <thead>
                      <tr><th></th><th>Name</th><th>Service ID</th><th>Type</th><th>Formula</th><th>Unit</th><th>R/W</th></tr>
                    </thead>
                    <tbody>
                      {g.parameters.map((p) => (
                        <tr key={p.id}>
                          <td>
                            <button
                              className="favorite-toggle"
                              onClick={() => toggleFav(p.id)}
                              title={favorites.includes(p.id) ? "Remove from Personal" : "Add to Personal"}
                            >
                              {favorites.includes(p.id) ? "★" : "☆"}
                            </button>
                          </td>
                          <td>{p.name}</td>
                          <td><code>{p.local_id}</code></td>
                          <td><span className="type-badge">{p.data_type}</span></td>
                          <td><code className="formula">{p.formula ?? "—"}</code></td>
                          <td>{p.unit ?? "—"}</td>
                          <td>{p.writable ? <span className="badge badge-rw">R/W</span> : "R"}</td>
                        </tr>
                      ))}
                    </tbody>
                  </table>
                )
              )}
            </div>
          ))}
        </div>
      )}
    </div>
  );
}

// ── Diagnostics Tab ───────────────────────────────────────────────────────────

const REQUEST_TYPE_NAMES: Record<number, string> = {
  0: "Comment",
  1: "Command",
  2: "Message",
  3: "Read",
  4: "Write",
  5: "Read+Verify",
  8: "Cmd+Verify",
  15: "Stop",
  16: "Restart",
};

function DiagnosticsTab({ ecuId, connected }: { ecuId: number; connected: boolean }) {
  const [procedures, setProcedures] = useState<ProcedureRow[]>([]);
  const [query, setQuery] = useState("");
  const [loading, setLoading] = useState(true);
  const [expanded, setExpanded] = useState<Set<number>>(new Set());
  const [running, setRunning] = useState<Set<number>>(new Set());
  const [results, setResults] = useState<Record<number, string>>({});

  useEffect(() => {
    api.getProcedures(ecuId).then(setProcedures).finally(() => setLoading(false));
  }, [ecuId]);

  const handleRun = async (proc: ProcedureRow) => {
    const ok = window.confirm(
      `Run "${proc.name}"?\n\n` +
      "Ensure ENGINE STATUS: OFF before proceeding. This sends a live " +
      "diagnostic routine command to the ECU."
    );
    if (!ok) return;
    setRunning((s) => new Set(s).add(proc.id));
    try {
      const bytes = await api.runProcedure(ecuId, proc.id);
      const hex = bytes.map((b) => b.toString(16).padStart(2, "0")).join(" ");
      setResults((r) => ({ ...r, [proc.id]: `OK: ${hex || "(no data)"}` }));
    } catch (e) {
      setResults((r) => ({ ...r, [proc.id]: `Error: ${e}` }));
    } finally {
      setRunning((s) => { const n = new Set(s); n.delete(proc.id); return n; });
    }
  };

  const filtered = useMemo(() => {
    const q = query.toLowerCase();
    return q ? procedures.filter((p) => p.name.toLowerCase().includes(q)) : procedures;
  }, [procedures, query]);

  const toggle = (id: number) =>
    setExpanded((s) => { const n = new Set(s); n.has(id) ? n.delete(id) : n.add(id); return n; });

  if (loading) return <div className="loading">Loading…</div>;

  return (
    <div className="tab-pane">
      <TabSearch value={query} onChange={setQuery} placeholder="Search procedures…" count={filtered.length} total={procedures.length} />
      {filtered.length === 0 ? (
        <p className="empty">{procedures.length === 0 ? "No diagnostic procedures." : `No procedures match "${query}"`}</p>
      ) : (
        <ul className="procedure-list">
          {filtered.map((proc) => (
            <li key={proc.id} className="procedure-item">
              <div className="procedure-header" onClick={() => toggle(proc.id)}>
                <span className="expand-icon">{expanded.has(proc.id) ? "▾" : "▸"}</span>
                <span className="procedure-name">{proc.name}</span>
                <div className="procedure-meta">
                  {proc.local_id && <code className="procedure-id">{proc.local_id}</code>}
                  {proc.reboot_after && <span className="badge badge-reboot">Reboot</span>}
                  <span className="procedure-step-count">{proc.steps.length} steps</span>
                  {proc.is_runnable && (
                    <button
                      className="btn btn-primary"
                      disabled={!connected || running.has(proc.id)}
                      onClick={(e) => { e.stopPropagation(); handleRun(proc); }}
                    >
                      {running.has(proc.id) ? "Running…" : "Run"}
                    </button>
                  )}
                </div>
              </div>
              {results[proc.id] !== undefined && (
                <p className="procedure-result read-value">{results[proc.id]}</p>
              )}
              {expanded.has(proc.id) && proc.steps.length > 0 && (
                <ol className="step-list">
                  {proc.steps.map((step) => (
                    <li key={step.seq} className={`step-item step-type-${step.request_type}`}>
                      <div className="step-header">
                        <span className="step-seq">{step.seq}</span>
                        <span className="step-type-badge">
                          {REQUEST_TYPE_NAMES[step.request_type] ?? `Type ${step.request_type}`}
                        </span>
                        <span className="step-title">{step.title}</span>
                        {step.local_id && <code className="step-id">{step.local_id}</code>}
                        {step.wait_time_ms != null && (
                          <span className="step-wait">{step.wait_time_ms}ms</span>
                        )}
                        {step.ends_cycle && <span className="badge badge-end">End</span>}
                      </div>
                      {step.instruction && (
                        <p className="step-instruction">{step.instruction}</p>
                      )}
                    </li>
                  ))}
                </ol>
              )}
            </li>
          ))}
        </ul>
      )}
    </div>
  );
}

// ── Shared helpers ────────────────────────────────────────────────────────────

function TabSearch({
  value,
  onChange,
  placeholder,
  count,
  total,
}: {
  value: string;
  onChange: (v: string) => void;
  placeholder: string;
  count: number;
  total: number;
}) {
  return (
    <div className="tab-search">
      <input
        className="search"
        type="search"
        placeholder={placeholder}
        value={value}
        onChange={(e) => onChange(e.target.value)}
      />
      {value && (
        <span className="search-count">
          {count} / {total}
        </span>
      )}
    </div>
  );
}

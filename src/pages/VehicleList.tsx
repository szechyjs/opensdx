import { useState, useEffect, useMemo } from "react";
import { useNavigate } from "react-router-dom";
import { api } from "../api";
import type { Vehicle } from "../types";

export default function VehicleList() {
  const navigate = useNavigate();
  const [vehicles, setVehicles] = useState<Vehicle[]>([]);
  const [query, setQuery] = useState("");
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    api
      .getVehicles()
      .then(setVehicles)
      .catch((e) => setError(String(e)))
      .finally(() => setLoading(false));
  }, []);

  const filtered = useMemo(() => {
    const q = query.toLowerCase();
    return q
      ? vehicles.filter((v) => v.name.toLowerCase().includes(q))
      : vehicles;
  }, [vehicles, query]);

  const ferraris = filtered.filter((v) => v.make === "ferrari");
  const maseratis = filtered.filter((v) => v.make === "maserati");

  if (loading) return <div className="loading">Loading vehicles…</div>;
  if (error) return <div className="error">Error: {error}</div>;

  return (
    <div className="page vehicle-list">
      <header className="page-header">
        <h1>OpenSDX</h1>
        <input
          className="search"
          type="search"
          placeholder="Search vehicles…"
          value={query}
          onChange={(e) => setQuery(e.target.value)}
          autoFocus
        />
      </header>

      <div className="makes">
        {ferraris.length > 0 && (
          <section className="make-section">
            <h2 className="make-heading ferrari">Ferrari</h2>
            <ul className="vehicle-grid">
              {ferraris.map((v) => (
                <VehicleCard key={v.id} vehicle={v} onClick={() => navigate(`/vehicles/${v.id}`)} />
              ))}
            </ul>
          </section>
        )}

        {maseratis.length > 0 && (
          <section className="make-section">
            <h2 className="make-heading maserati">Maserati</h2>
            <ul className="vehicle-grid">
              {maseratis.map((v) => (
                <VehicleCard key={v.id} vehicle={v} onClick={() => navigate(`/vehicles/${v.id}`)} />
              ))}
            </ul>
          </section>
        )}

        {filtered.length === 0 && (
          <p className="empty">No vehicles match "{query}"</p>
        )}
      </div>
    </div>
  );
}

function VehicleCard({ vehicle, onClick }: { vehicle: Vehicle; onClick: () => void }) {
  return (
    <li className="vehicle-card" onClick={onClick} role="button" tabIndex={0}
      onKeyDown={(e) => e.key === "Enter" && onClick()}>
      <div className="vehicle-name">{vehicle.name}</div>
      <div className="vehicle-meta">
        <span className="vehicle-code">{vehicle.code}</span>
        <span className="vehicle-cable">{vehicle.cable}</span>
      </div>
    </li>
  );
}

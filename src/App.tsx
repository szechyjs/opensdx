import { BrowserRouter, Routes, Route } from "react-router-dom";
import VehicleList from "./pages/VehicleList";
import EcuList from "./pages/EcuList";
import EcuDetail from "./pages/EcuDetail";
import "./App.css";

export default function App() {
  return (
    <BrowserRouter>
      <Routes>
        <Route path="/" element={<VehicleList />} />
        <Route path="/vehicles/:vehicleId" element={<EcuList />} />
        <Route path="/vehicles/:vehicleId/ecus/:ecuId" element={<EcuDetail />} />
      </Routes>
    </BrowserRouter>
  );
}

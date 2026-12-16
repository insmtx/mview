import { Navigate, Route, Routes } from "react-router-dom";

import { AppLayout } from "@/app/layout";
import SessionsPage from "@/pages/sessions";

export function App() {
  return (
    <Routes>
      <Route element={<AppLayout />}>
        <Route index element={<Navigate to="/sessions" replace />} />
        <Route path="/sessions" element={<SessionsPage />} />
        <Route path="*" element={<Navigate to="/sessions" replace />} />
      </Route>
    </Routes>
  );
}

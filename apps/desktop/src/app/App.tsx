import { Navigate, Route, Routes } from "react-router-dom";

import { AppLayout } from "@/app/layout";
import ExtensionsPage from "@/pages/extensions";
import LogsPage from "@/pages/logs";
import ProxiesPage from "@/pages/proxies";
import RemotePage from "@/pages/remote";
import SessionsPage from "@/pages/sessions";
import SettingsPage from "@/pages/settings";
import SnapshotsPage from "@/pages/snapshots";
import TemplatesPage from "@/pages/templates";

export function App() {
  return (
    <Routes>
      <Route element={<AppLayout />}>
        <Route index element={<Navigate to="/sessions" replace />} />
        <Route path="/sessions" element={<SessionsPage />} />
        <Route path="/templates" element={<TemplatesPage />} />
        <Route path="/proxies" element={<ProxiesPage />} />
        <Route path="/extensions" element={<ExtensionsPage />} />
        <Route path="/snapshots" element={<SnapshotsPage />} />
        <Route path="/remote" element={<RemotePage />} />
        <Route path="/logs" element={<LogsPage />} />
        <Route path="/settings" element={<SettingsPage />} />
        <Route path="*" element={<Navigate to="/sessions" replace />} />
      </Route>
    </Routes>
  );
}

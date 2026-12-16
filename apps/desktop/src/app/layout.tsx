import { NavLink, Outlet } from "react-router-dom";

import { cn } from "@/lib/utils";

const NAV_ITEMS = [
  { to: "/sessions", label: "会话" },
  { to: "/templates", label: "模板" },
  { to: "/logs", label: "日志" },
  { to: "/settings", label: "设置" },
  { to: "/proxies", label: "代理" },
  { to: "/extensions", label: "扩展" },
  { to: "/snapshots", label: "快照" },
  { to: "/remote", label: "远程" },
];

export function AppLayout() {
  return (
    <div className="flex h-screen w-screen overflow-hidden">
      <aside className="flex w-40 shrink-0 flex-col border-r bg-card p-3">
        <div className="mb-4 px-2 text-sm font-bold tracking-wide">
          mview
        </div>
        <nav className="flex flex-col gap-1">
          {NAV_ITEMS.map((item) => (
            <NavLink
              key={item.to}
              to={item.to}
              className={({ isActive }) =>
                cn(
                  "rounded-md px-3 py-2 text-sm text-muted-foreground transition-colors hover:bg-muted hover:text-foreground",
                  isActive && "bg-muted font-medium text-foreground",
                )
              }
            >
              {item.label}
            </NavLink>
          ))}
        </nav>
      </aside>
      <main className="flex-1 overflow-auto bg-background p-6">
        <Outlet />
      </main>
    </div>
  );
}

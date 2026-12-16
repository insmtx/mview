import {
  Boxes,
  Clock3,
  FileCog,
  FolderLock,
  Globe2,
  LayoutList,
  Puzzle,
  Radio,
  Settings,
  type LucideIcon,
} from "lucide-react";
import { NavLink, Outlet } from "react-router-dom";

import { cn } from "@/lib/utils";
import { useAppInfo } from "@/hooks/useAppInfo";

interface NavItem {
  to: string;
  label: string;
  icon: LucideIcon;
}

const NAV_ITEMS: NavItem[] = [
  { to: "/sessions", label: "会话管理", icon: LayoutList },
  { to: "/templates", label: "模板管理", icon: Boxes },
  { to: "/proxies", label: "代理管理", icon: Globe2 },
  { to: "/extensions", label: "扩展管理", icon: Puzzle },
  { to: "/snapshots", label: "快照管理", icon: FolderLock },
  { to: "/remote", label: "远程管理", icon: Radio },
  { to: "/logs", label: "操作日志", icon: Clock3 },
  { to: "/settings", label: "系统设置", icon: Settings },
];

export function AppLayout() {
  const appInfo = useAppInfo();

  return (
    <div className="flex h-screen w-screen overflow-hidden">
      <aside className="flex w-56 shrink-0 flex-col border-r bg-muted/30">
        <div className="flex items-center gap-2 px-4 py-4">
          <FileCog className="h-5 w-5 text-primary" />
          <div className="leading-tight">
            <div className="text-sm font-semibold">mview</div>
            <div className="text-[11px] text-muted-foreground">多会话管理器</div>
          </div>
        </div>
        <nav className="flex-1 space-y-1 px-2 py-2">
          {NAV_ITEMS.map((item) => {
            const Icon = item.icon;
            return (
              <NavLink
                key={item.to}
                to={item.to}
                className={({ isActive }) =>
                  cn(
                    "flex items-center gap-2 rounded-md px-3 py-2 text-sm transition-colors",
                    isActive
                      ? "bg-primary/10 font-medium text-primary"
                      : "text-muted-foreground hover:bg-muted hover:text-foreground",
                  )
                }
              >
                <Icon className="h-4 w-4" />
                {item.label}
              </NavLink>
            );
          })}
        </nav>
        <div className="border-t px-4 py-3 text-[11px] text-muted-foreground">
          版本 {appInfo.data?.appVersion ?? "0.1.0"}
          {appInfo.data && ` · 协议 v${appInfo.data.protocolVersion}`}
        </div>
      </aside>
      <main className="flex-1 overflow-auto bg-background p-6">
        <Outlet />
      </main>
    </div>
  );
}

import { useQuery } from "@tanstack/react-query";

import { getAppInfo } from "@/services/ipc/sessions";

export function useAppInfo() {
  return useQuery({
    queryKey: ["app", "info"],
    queryFn: getAppInfo,
    staleTime: Infinity,
    // 浏览器预览模式下无 Tauri IPC，静默降级。
    retry: false,
  });
}

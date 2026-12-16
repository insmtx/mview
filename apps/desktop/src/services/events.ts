import { listen, type UnlistenFn } from "@tauri-apps/api/event";

import type { RuntimeEvent } from "@/services/ipc/types";

/** 统一事件入口：事件只是状态变化通知，收到后应刷新/重新查询缓存。 */
export function listenRuntimeEvents(
  handler: (event: RuntimeEvent) => void,
): Promise<UnlistenFn> {
  return listen<RuntimeEvent>("runtime-event", (event) => handler(event.payload));
}

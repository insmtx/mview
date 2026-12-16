import { invoke } from "@tauri-apps/api/core";

/**
 * 统一 API Client：前端禁止散落字符串命令名，所有 Tauri Commands 在此集中登记。
 * Rust 侧参数校验为最终权威；后续可由 Rust DTO 生成对应 TS 类型替换 types.ts。
 */
export const COMMANDS = {
  getAppInfo: "get_app_info",
  getSettings: "get_settings",
  updateSettings: "update_settings",
  getEnvironment: "get_environment",
  exportDiagnostics: "export_diagnostics",
  listSessions: "list_sessions",
  getSession: "get_session",
  createSession: "create_session",
  updateSession: "update_session",
  cloneSession: "clone_session",
  deleteSession: "delete_session",
  listGroups: "list_groups",
  createGroup: "create_group",
  deleteGroup: "delete_group",
  listTemplates: "list_templates",
  saveTemplate: "save_template",
  deleteTemplate: "delete_template",
  instantiateTemplate: "instantiate_template",
  exportTemplate: "export_template",
  importTemplate: "import_template",
  listOperationLogs: "list_operation_logs",
  startSession: "start_session",
  stopSession: "stop_session",
  restartSession: "restart_session",
  getSessionRuntime: "get_session_runtime",
} as const;

export type CommandName = (typeof COMMANDS)[keyof typeof COMMANDS];

export async function invokeCommand<TResponse>(
  command: CommandName,
  args?: Record<string, unknown>,
): Promise<TResponse> {
  return invoke<TResponse>(command, args);
}

export interface IpcError {
  code: string;
  message: string;
  retryable: boolean;
  details?: unknown;
}

export function isIpcError(error: unknown): error is IpcError {
  return (
    typeof error === "object" &&
    error !== null &&
    "code" in error &&
    "message" in error
  );
}

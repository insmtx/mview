import { isIpcError } from "@/services/ipc/client";
import type { BrowserState } from "@/services/ipc/types";

const ERROR_CODE_TEXT: Record<string, string> = {
  VALIDATION_INVALID: "参数校验失败",
  VALIDATION_NOT_FOUND: "目标不存在",
  VALIDATION_CONFLICT: "数据冲突",
  SESSION_NOT_FOUND: "会话不存在",
  SESSION_ALREADY_RUNNING: "会话已在运行",
  SESSION_PROFILE_BUSY: "会话 Profile 正被占用",
  SESSION_CRASHED: "会话进程已崩溃",
  PROFILE_NOT_FOUND: "Profile 不存在",
  PROFILE_BUSY: "Profile 正被其他会话占用",
  PROFILE_PATH_INVALID: "Profile 路径无效",
  PROFILE_DELETE_FAILED: "Profile 删除失败",
  PROFILE_IO_ERROR: "Profile 文件读写失败",
  TEMPLATE_NOT_FOUND: "模板不存在",
  TEMPLATE_SCHEMA_TOO_NEW: "模板版本高于当前程序支持版本",
  CHROME_NOT_FOUND: "未找到 Chrome，可在系统设置中配置路径",
  CHROME_LAUNCH_FAILED: "Chrome 启动失败",
  CHROME_START_TIMEOUT: "Chrome 启动超时",
  CHROME_TERMINATION_FAILED: "Chrome 关闭失败",
  CHROME_POLICY_BLOCKED: "启动参数被安全策略阻止",
  RUNTIME_STATE_INVALID: "运行状态非法",
  RUNTIME_PROCESS_EXITED: "浏览器进程异常退出",
  PORT_EXHAUSTED: "可用端口已耗尽",
  PORT_UNAVAILABLE: "端口不可用",
  QUEUE_FULL: "任务队列已满，请稍后重试",
  BUSY: "系统繁忙，请稍后重试",
  SYSTEM_DATABASE_ERROR: "数据库操作失败",
  SYSTEM_DATABASE_VERSION_UNSUPPORTED: "数据库版本高于当前程序支持版本",
  INTERNAL: "内部错误",
  CDP_TIMEOUT: "CDP 命令超时",
  CDP_DISCONNECTED: "CDP 连接已断开",
  CDP_COMMAND_FAILED: "CDP 命令执行失败",
  SNAPSHOT_NOT_FOUND: "快照不存在",
  SNAPSHOT_GONE: "快照已失效",
  SNAPSHOT_EXPIRED: "快照已过期",
  AUTH_UNAUTHORIZED: "未授权",
  AUTH_FORBIDDEN: "无权限",
  AUTH_REPLAY_DETECTED: "检测到重放请求",
  METHOD_NOT_SUPPORTED: "不支持的方法",
  UNSUPPORTED: "当前平台不支持该能力",
  RATE_LIMITED: "请求过于频繁，请稍后重试",
};

/** 将 Rust 返回的错误码映射为中文文案，附带原始错误码便于排查。 */
export function errorMessage(error: unknown): string {
  if (isIpcError(error)) {
    const label = ERROR_CODE_TEXT[error.code];
    return label
      ? `${label}（${error.code}）：${error.message}`
      : `[${error.code}] ${error.message}`;
  }
  return error instanceof Error ? error.message : String(error);
}

export const STATE_LABEL: Record<BrowserState, string> = {
  stopped: "已停止",
  starting: "启动中",
  running: "运行中",
  stopping: "停止中",
  crashed: "已崩溃",
  recovering: "恢复中",
  error: "错误",
};

export const STATE_BADGE_CLASS: Record<BrowserState, string> = {
  stopped: "bg-muted text-muted-foreground",
  starting: "bg-amber-100 text-amber-800",
  running: "bg-emerald-100 text-emerald-800",
  stopping: "bg-amber-100 text-amber-800",
  crashed: "bg-red-100 text-red-800",
  recovering: "bg-blue-100 text-blue-800",
  error: "bg-red-100 text-red-800",
};

export function formatUnixSecs(secs: number): string {
  return new Date(secs * 1000).toLocaleString();
}

export function formatBytes(bytes?: number | null): string {
  if (bytes === undefined || bytes === null) return "—";
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  if (bytes < 1024 * 1024 * 1024) {
    return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
  }
  return `${(bytes / (1024 * 1024 * 1024)).toFixed(2)} GB`;
}

export function parseTags(raw: string): string[] {
  return raw
    .split(/[,，]/)
    .map((tag) => tag.trim())
    .filter((tag) => tag.length > 0);
}

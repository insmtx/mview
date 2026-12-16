/**
 * 本地 IPC DTO 类型（与 crates/contracts 对齐；后续由 Rust 生成/校验）。
 */

export interface AppInfo {
  appVersion: string;
  protocolVersion: number;
  dbSchemaVersion: number;
  snapshotFormatVersion: number;
}

export interface SessionDto {
  id: string;
  name: string;
  note: string;
  groupId: string | null;
  tags: string[];
  profileId: string;
  proxyId: string | null;
  templateId: string | null;
  createdAt: number;
  updatedAt: number;
}

export interface CreateSessionInput {
  name: string;
  note?: string;
  groupId?: string | null;
  tags?: string[];
  templateId?: string | null;
  proxyId?: string | null;
  extensionIds?: string[];
}

export interface SessionIdInput {
  id: string;
}

export interface DeleteSessionInput {
  id: string;
  deleteProfile?: boolean;
}

export type BrowserState =
  | "stopped"
  | "starting"
  | "running"
  | "stopping"
  | "crashed"
  | "recovering"
  | "error";

export type RuntimeEvent =
  | { type: "session:starting"; sessionId: string }
  | { type: "session:running"; sessionId: string }
  | { type: "session:stopping"; sessionId: string }
  | { type: "session:stopped"; sessionId: string }
  | { type: "session:crashed"; sessionId: string; reason: string }
  | { type: "session:target-changed"; sessionId: string }
  | {
      type: "task:progress";
      taskId: string;
      status: string;
      summary: { total: number; succeeded: number; failed: number; skipped: number };
    }
  | { type: "snapshot:changed"; snapshotId: string; status: string }
  | { type: "remote:connection"; status: string; detail?: string };

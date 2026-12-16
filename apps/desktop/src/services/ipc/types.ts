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
  startUrl: string;
  groupId: string | null;
  tags: string[];
  profileId: string;
  proxyId: string | null;
  templateId: string | null;
  extensionIds: string[];
  uaOverride: string | null;
  createdAt: number;
  updatedAt: number;
}

export interface CreateSessionInput {
  name: string;
  note?: string;
  startUrl?: string;
  groupId?: string | null;
  tags?: string[];
  templateId?: string | null;
  proxyId?: string | null;
  extensionIds?: string[];
  uaOverride?: string | null;
}

export interface UpdateSessionInput {
  name?: string;
  note?: string;
  startUrl?: string;
  groupId?: string | null;
  tags?: string[];
  proxyId?: string | null;
  extensionIds?: string[];
}

export interface SessionQueryInput {
  keyword?: string;
  groupId?: string;
  tag?: string;
  state?: string;
}

export interface SessionIdInput {
  id: string;
}

export interface DeleteSessionInput {
  id: string;
  deleteProfile?: boolean;
  /** 删除二次确认标记；缺失时 Rust 侧拒绝删除。 */
  confirmed?: boolean;
}

export interface CloneSessionInput {
  id: string;
  newName?: string;
}

export interface SessionGroupDto {
  id: string;
  name: string;
  sortOrder: number;
}

export interface CreateGroupInput {
  name: string;
  sortOrder?: number;
}

export interface RuntimeSnapshotDto {
  sessionId: string;
  state: BrowserState;
  error?: string;
  pid?: number;
  chromeVersion?: string;
  exePath?: string;
}

export interface ChromeProbeInput {
  path?: string | null;
}

export interface ChromeProbeDto {
  path: string;
  version: string | null;
}

export interface ProfileConsistencyIssueDto {
  kind: string;
  profileId?: string | null;
  directory: string;
  message: string;
}

export interface ProfileConsistencyReportDto {
  profileCount: number;
  directoryCount: number;
  issues: ProfileConsistencyIssueDto[];
}

export interface ExportSessionDto {
  json: string;
}

export interface ImportSessionInput {
  json: string;
}

export interface BatchSessionsInput {
  sessionIds: string[];
}

export interface TaskIdInput {
  taskId: string;
}

export interface TaskErrorPayload {
  code: string;
  message: string;
  retryable: boolean;
}

export interface TaskItemSummary {
  sessionId: string;
  taskId: string;
  status: "pending" | "running" | "success" | "failed" | "cancelled";
  error?: TaskErrorPayload | null;
}

export interface TaskSummary {
  total: number;
  succeeded: number;
  failed: number;
  skipped: number;
  cancelled: number;
  items: TaskItemSummary[];
}

export interface TaskDetailDto {
  taskId: string;
  operation: string;
  status: string;
  summary: TaskSummary;
}

export interface ResourceUsageDto {
  sessionId: string;
  pid?: number;
  cpuPercent?: number;
  memoryBytes?: number;
  handleCount?: number;
  processCount: number;
  sampledAtMs: number;
}

export interface SessionTemplateDto {
  id: string;
  name: string;
  description: string | null;
  proxyId: string | null;
  extensionIds: string[];
  launchConfig: {
    windowWidth: number | null;
    windowHeight: number | null;
    startUrl: string | null;
    extraArgs: string[];
  };
  tags: string[];
  schemaVersion: number;
}

export interface SaveTemplateInput {
  id?: string | null;
  name: string;
  description?: string | null;
  proxyId?: string | null;
  extensionIds?: string[];
  launchConfig?: {
    windowWidth?: number | null;
    windowHeight?: number | null;
    startUrl?: string | null;
    extraArgs?: string[];
  };
  tags?: string[];
}

export interface OperationLogDto {
  id: string;
  sessionId: string | null;
  actor: string;
  operation: string;
  status: string;
  message: string;
  traceId: string;
  createdAt: number;
}

export interface PortPolicy {
  mode: "dynamic" | "fixed_range";
  start?: number;
  end?: number;
}

export interface SettingsDto {
  chromePath: string | null;
  portPolicy: PortPolicy;
  storageRoot: string | null;
  maxBatchConcurrency: number;
  maxRunningSessions: number;
  startTimeoutMs: number;
  gracefulShutdownMs: number;
  cdpTimeouts: { commandMs: number; connectMs: number };
  logLevel: string;
  remoteEnabled: boolean;
  snapshotTtlSecs: number;
}

export interface EnvironmentDto {
  os: string;
  arch: string;
  appVersion: string;
  protocolVersion: number;
  dbSchemaVersion: number;
  storageRoot: string;
  dbPath: string;
  chromePath: string | null;
  chromeVersion: string | null;
  remoteDefaultEnabled: boolean;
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
      summary: TaskSummary;
    }
  | { type: "snapshot:changed"; snapshotId: string; status: string }
  | { type: "remote:connection"; status: string; detail?: string };

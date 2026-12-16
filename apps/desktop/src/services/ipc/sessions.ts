import { COMMANDS, invokeCommand } from "@/services/ipc/client";
import type {
  AppInfo,
  CloneSessionInput,
  CreateGroupInput,
  CreateSessionInput,
  DeleteSessionInput,
  EnvironmentDto,
  OperationLogDto,
  RuntimeSnapshotDto,
  SessionDto,
  SessionGroupDto,
  SessionIdInput,
  SessionQueryInput,
  SessionTemplateDto,
  SettingsDto,
  UpdateSessionInput,
} from "@/services/ipc/types";

export function getAppInfo(): Promise<AppInfo> {
  return invokeCommand<AppInfo>(COMMANDS.getAppInfo);
}

export function getSettings(): Promise<SettingsDto> {
  return invokeCommand<SettingsDto>(COMMANDS.getSettings);
}

export function updateSettings(input: SettingsDto): Promise<SettingsDto> {
  return invokeCommand<SettingsDto>(COMMANDS.updateSettings, { input });
}

export function getEnvironment(): Promise<EnvironmentDto> {
  return invokeCommand<EnvironmentDto>(COMMANDS.getEnvironment);
}

export function exportDiagnostics(): Promise<{ path: string }> {
  return invokeCommand<{ path: string }>(COMMANDS.exportDiagnostics);
}

export function listSessions(
  input: SessionQueryInput = {},
): Promise<SessionDto[]> {
  return invokeCommand<SessionDto[]>(COMMANDS.listSessions, { input });
}

export function getSession(input: SessionIdInput): Promise<SessionDto | null> {
  return invokeCommand<SessionDto | null>(COMMANDS.getSession, { input });
}

export function createSession(input: CreateSessionInput): Promise<SessionDto> {
  return invokeCommand<SessionDto>(COMMANDS.createSession, { input });
}

export function updateSession(
  id: string,
  input: UpdateSessionInput,
): Promise<SessionDto> {
  return invokeCommand<SessionDto>(COMMANDS.updateSession, { id, input });
}

export function cloneSession(input: CloneSessionInput): Promise<SessionDto> {
  return invokeCommand<SessionDto>(COMMANDS.cloneSession, { input });
}

export function deleteSession(input: DeleteSessionInput): Promise<void> {
  return invokeCommand<void>(COMMANDS.deleteSession, { input });
}

export function listGroups(): Promise<SessionGroupDto[]> {
  return invokeCommand<SessionGroupDto[]>(COMMANDS.listGroups);
}

export function createGroup(input: CreateGroupInput): Promise<SessionGroupDto> {
  return invokeCommand<SessionGroupDto>(COMMANDS.createGroup, { input });
}

export function deleteGroup(input: SessionIdInput): Promise<void> {
  return invokeCommand<void>(COMMANDS.deleteGroup, { input });
}

export function listTemplates(): Promise<SessionTemplateDto[]> {
  return invokeCommand<SessionTemplateDto[]>(COMMANDS.listTemplates);
}

export function deleteTemplate(input: SessionIdInput): Promise<void> {
  return invokeCommand<void>(COMMANDS.deleteTemplate, { input });
}

export function instantiateTemplate(input: {
  templateId: string;
  name: string;
}): Promise<SessionDto> {
  return invokeCommand<SessionDto>(COMMANDS.instantiateTemplate, { input });
}

export function listOperationLogs(input: {
  sessionId?: string | null;
  limit?: number;
} = {}): Promise<OperationLogDto[]> {
  return invokeCommand<OperationLogDto[]>(COMMANDS.listOperationLogs, {
    input,
  });
}

export function startSession(input: SessionIdInput): Promise<RuntimeSnapshotDto> {
  return invokeCommand<RuntimeSnapshotDto>(COMMANDS.startSession, { input });
}

export function stopSession(input: SessionIdInput): Promise<RuntimeSnapshotDto> {
  return invokeCommand<RuntimeSnapshotDto>(COMMANDS.stopSession, { input });
}

export function restartSession(
  input: SessionIdInput,
): Promise<RuntimeSnapshotDto> {
  return invokeCommand<RuntimeSnapshotDto>(COMMANDS.restartSession, { input });
}

export function getSessionRuntime(
  input: SessionIdInput,
): Promise<RuntimeSnapshotDto | null> {
  return invokeCommand<RuntimeSnapshotDto | null>(COMMANDS.getSessionRuntime, {
    input,
  });
}

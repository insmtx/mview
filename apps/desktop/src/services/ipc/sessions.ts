import { COMMANDS, invokeCommand } from "@/services/ipc/client";
import type {
  AppInfo,
  CreateSessionInput,
  DeleteSessionInput,
  SessionDto,
  SessionIdInput,
} from "@/services/ipc/types";

export function getAppInfo(): Promise<AppInfo> {
  return invokeCommand<AppInfo>(COMMANDS.getAppInfo);
}

export function listSessions(): Promise<SessionDto[]> {
  return invokeCommand<SessionDto[]>(COMMANDS.listSessions);
}

export function createSession(input: CreateSessionInput): Promise<SessionDto> {
  return invokeCommand<SessionDto>(COMMANDS.createSession, { input });
}

export function deleteSession(input: DeleteSessionInput): Promise<void> {
  return invokeCommand<void>(COMMANDS.deleteSession, { input });
}

export function startSession(input: SessionIdInput): Promise<void> {
  return invokeCommand<void>(COMMANDS.startSession, { input });
}

export function stopSession(input: SessionIdInput): Promise<void> {
  return invokeCommand<void>(COMMANDS.stopSession, { input });
}

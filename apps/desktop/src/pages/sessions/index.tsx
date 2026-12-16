import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { useEffect, useMemo, useState } from "react";

import { Button } from "@/components/ui/button";
import { errorMessage } from "@/lib/errors";
import { listenRuntimeEvents } from "@/services/events";
import {
  createSession,
  deleteSession,
  listSessionRuntimes,
  listSessions,
  startSession,
  stopSession,
} from "@/services/ipc/sessions";
import type { RuntimeSnapshotDto, SessionDto } from "@/services/ipc/types";

const LAST_INPUT_KEY = "mview.sessionForm.lastInput";

interface LastInput {
  name: string;
  startUrl: string;
}

function loadLastInput(): LastInput | null {
  try {
    const raw = window.localStorage.getItem(LAST_INPUT_KEY);
    if (!raw) return null;
    const parsed = JSON.parse(raw) as Partial<LastInput>;
    return {
      name: typeof parsed.name === "string" ? parsed.name : "",
      startUrl: typeof parsed.startUrl === "string" ? parsed.startUrl : "",
    };
  } catch {
    return null;
  }
}

function saveLastInput(input: LastInput) {
  try {
    window.localStorage.setItem(LAST_INPUT_KEY, JSON.stringify(input));
  } catch {
    // 忽略存储不可用（隐私模式等）。
  }
}

function defaultSessionName(sessions: SessionDto[] | undefined): string {
  const existing = new Set((sessions ?? []).map((session) => session.name));
  let index = 1;
  while (existing.has(`会话 ${index}`)) {
    index += 1;
  }
  return `会话 ${index}`;
}

function SessionRow({
  session,
  runtime,
  onChanged,
}: {
  session: SessionDto;
  runtime?: RuntimeSnapshotDto;
  onChanged: () => void;
}) {
  const queryClient = useQueryClient();
  const state = runtime?.state ?? "stopped";
  const active = state === "running" || state === "starting";
  const busyState = state === "starting" || state === "stopping";

  const invalidate = () => {
    onChanged();
    void queryClient.invalidateQueries({ queryKey: ["session-runtimes"] });
  };

  const start = useMutation({
    mutationFn: () => startSession({ id: session.id }),
    onSettled: invalidate,
  });
  const stop = useMutation({
    mutationFn: () => stopSession({ id: session.id }),
    onSettled: invalidate,
  });
  const remove = useMutation({
    mutationFn: () =>
      deleteSession({ id: session.id, confirmed: true, deleteProfile: true }),
    onSettled: invalidate,
  });

  const busy = start.isPending || stop.isPending || remove.isPending;
  const error = start.error ?? stop.error ?? remove.error ?? null;

  const handleDelete = () => {
    remove.mutate();
  };

  return (
    <div className="rounded-lg border bg-card p-4">
      <div className="flex items-start justify-between gap-4">
        <div className="min-w-0">
          <div className="flex items-center gap-2">
            <span className="truncate text-sm font-semibold">
              {session.name}
            </span>
            <span className="rounded bg-muted px-2 py-0.5 text-[11px] text-muted-foreground">
              {state}
            </span>
          </div>
          {session.startUrl && (
            <div className="mt-1 truncate text-xs text-muted-foreground">
              {session.startUrl}
            </div>
          )}
          {runtime?.error && (
            <div className="mt-1 text-xs text-destructive">
              {runtime.error}
            </div>
          )}
        </div>
        <div className="flex shrink-0 gap-2">
          {active ? (
            <Button
              size="sm"
              variant="outline"
              disabled={busy || busyState}
              onClick={() => stop.mutate()}
            >
              停止
            </Button>
          ) : (
            <Button
              size="sm"
              disabled={busy || busyState}
              onClick={() => start.mutate()}
            >
              启动
            </Button>
          )}
          <Button
            size="sm"
            variant="destructive"
            disabled={busy || active}
            onClick={handleDelete}
          >
            删除
          </Button>
        </div>
      </div>
      {error && (
        <div className="mt-2 text-xs text-destructive">
          {errorMessage(error)}
        </div>
      )}
    </div>
  );
}

export default function SessionsPage() {
  const queryClient = useQueryClient();
  const sessions = useQuery({
    queryKey: ["sessions"],
    queryFn: () => listSessions({}),
  });
  const runtimes = useQuery({
    queryKey: ["session-runtimes"],
    queryFn: listSessionRuntimes,
    refetchInterval: 5_000,
    retry: false,
  });

  const defaultName = defaultSessionName(sessions.data);
  const [lastInput] = useState(loadLastInput);
  const [name, setName] = useState(lastInput?.name || "会话 1");
  const [startUrl, setStartUrl] = useState(lastInput?.startUrl ?? "");
  const [formError, setFormError] = useState<string | null>(null);

  const runtimeMap = useMemo(() => {
    const map = new Map<string, RuntimeSnapshotDto>();
    for (const runtime of runtimes.data ?? []) {
      map.set(runtime.sessionId, runtime);
    }
    return map;
  }, [runtimes.data]);

  const invalidateSessions = () => {
    void queryClient.invalidateQueries({ queryKey: ["sessions"] });
  };

  useEffect(() => {
    let unlisten: (() => void) | undefined;
    void listenRuntimeEvents(() => {
      invalidateSessions();
      void queryClient.invalidateQueries({ queryKey: ["session-runtimes"] });
    }).then((fn) => {
      unlisten = fn;
    });
    return () => unlisten?.();
  }, [queryClient]);

  const create = useMutation({
    mutationFn: async () => {
      const session = await createSession({
        name: name.trim() || defaultName,
        startUrl: startUrl.trim(),
      });
      await startSession({ id: session.id });
      return session;
    },
    onSuccess: () => {
      const remembered = { name: name.trim(), startUrl: startUrl.trim() };
      saveLastInput(remembered);
      setName(remembered.name || defaultName);
      setStartUrl(remembered.startUrl);
      setFormError(null);
    },
    onError: (error) => setFormError(errorMessage(error)),
    onSettled: () => {
      invalidateSessions();
      void queryClient.invalidateQueries({ queryKey: ["session-runtimes"] });
    },
  });

  const visible = sessions.data ?? [];

  return (
    <div className="space-y-5">
      <form
        className="flex flex-wrap items-end gap-3 rounded-lg border bg-card p-4"
        onSubmit={(event) => {
          event.preventDefault();
          create.mutate();
        }}
      >
        <label className="flex flex-col gap-1 text-xs text-muted-foreground">
          名称
          <input
            className="h-9 w-56 rounded-md border bg-background px-3 text-sm text-foreground"
            value={name}
            onChange={(event) => setName(event.target.value)}
            placeholder={defaultName}
          />
        </label>
        <label className="flex flex-1 flex-col gap-1 text-xs text-muted-foreground">
          初始页面 URL
          <input
            className="h-9 w-full rounded-md border bg-background px-3 text-sm text-foreground"
            value={startUrl}
            onChange={(event) => setStartUrl(event.target.value)}
            placeholder="例如：https://example.com"
          />
        </label>
        <Button type="submit" disabled={create.isPending}>
          {create.isPending ? "创建中…" : "新建会话"}
        </Button>
        {formError && (
          <div className="w-full text-xs text-destructive">{formError}</div>
        )}
      </form>

      {sessions.isLoading && (
        <div className="text-sm text-muted-foreground">加载中…</div>
      )}
      {sessions.error && (
        <div className="text-sm text-destructive">
          {errorMessage(sessions.error)}
        </div>
      )}
      {sessions.data && sessions.data.length === 0 && (
        <div className="rounded-lg border border-dashed p-8 text-center text-sm text-muted-foreground">
          还没有会话，先创建一个。
        </div>
      )}
      <div className="space-y-3">
        {visible.map((session) => (
          <SessionRow
            key={session.id}
            session={session}
            runtime={runtimeMap.get(session.id)}
            onChanged={invalidateSessions}
          />
        ))}
      </div>
    </div>
  );
}

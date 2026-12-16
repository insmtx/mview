import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { useEffect, useState } from "react";

import { Button } from "@/components/ui/button";
import { isIpcError } from "@/services/ipc/client";
import { listenRuntimeEvents } from "@/services/events";
import {
  createSession,
  deleteSession,
  getSessionRuntime,
  listSessions,
  startSession,
  stopSession,
} from "@/services/ipc/sessions";
import type { SessionDto } from "@/services/ipc/types";

function errorMessage(error: unknown): string {
  if (isIpcError(error)) {
    return `[${error.code}] ${error.message}`;
  }
  return error instanceof Error ? error.message : String(error);
}

function SessionRow({ session }: { session: SessionDto }) {
  const queryClient = useQueryClient();
  const runtime = useQuery({
    queryKey: ["session-runtime", session.id],
    queryFn: () => getSessionRuntime({ id: session.id }),
    retry: false,
  });

  const invalidate = () => {
    void queryClient.invalidateQueries({ queryKey: ["sessions"] });
    void queryClient.invalidateQueries({
      queryKey: ["session-runtime", session.id],
    });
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
    mutationFn: (deleteProfile: boolean) =>
      deleteSession({ id: session.id, confirmed: true, deleteProfile }),
    onSettled: () => {
      void queryClient.invalidateQueries({ queryKey: ["sessions"] });
    },
  });

  const state = runtime.data?.state ?? "stopped";
  const busy = start.isPending || stop.isPending || remove.isPending;
  const error = start.error ?? stop.error ?? remove.error ?? runtime.error;

  const handleDelete = () => {
    if (!window.confirm(`确定删除会话「${session.name}」？`)) return;
    const removeProfile = window.confirm(
      "是否同时删除该会话的 Profile 数据目录？此操作不可恢复。",
    );
    remove.mutate(removeProfile);
  };

  return (
    <div className="rounded-lg border bg-card p-4">
      <div className="flex items-start justify-between gap-4">
        <div className="min-w-0">
          <div className="flex items-center gap-2">
            <span className="truncate text-sm font-semibold">{session.name}</span>
            <span className="rounded bg-muted px-2 py-0.5 text-[11px] text-muted-foreground">
              {state}
            </span>
          </div>
          {session.note && (
            <div className="mt-1 truncate text-xs text-muted-foreground">
              {session.note}
            </div>
          )}
          {session.tags.length > 0 && (
            <div className="mt-2 flex flex-wrap gap-1">
              {session.tags.map((tag) => (
                <span
                  key={tag}
                  className="rounded border px-1.5 py-0.5 text-[11px] text-muted-foreground"
                >
                  {tag}
                </span>
              ))}
            </div>
          )}
          {runtime.data?.error && (
            <div className="mt-1 text-xs text-destructive">
              {runtime.data.error}
            </div>
          )}
        </div>
        <div className="flex shrink-0 gap-2">
          {state === "running" || state === "starting" ? (
            <Button
              size="sm"
              variant="outline"
              disabled={busy}
              onClick={() => stop.mutate()}
            >
              停止
            </Button>
          ) : (
            <Button
              size="sm"
              disabled={busy}
              onClick={() => start.mutate()}
            >
              启动
            </Button>
          )}
          <Button
            size="sm"
            variant="destructive"
            disabled={busy}
            onClick={handleDelete}
          >
            删除
          </Button>
        </div>
      </div>
      {error && (
        <div className="mt-2 text-xs text-destructive">{errorMessage(error)}</div>
      )}
    </div>
  );
}

export default function SessionsPage() {
  const queryClient = useQueryClient();
  const [name, setName] = useState("");
  const [note, setNote] = useState("");
  const [formError, setFormError] = useState<string | null>(null);

  const sessions = useQuery({
    queryKey: ["sessions"],
    queryFn: () => listSessions({}),
  });

  useEffect(() => {
    let unlisten: (() => void) | undefined;
    void listenRuntimeEvents(() => {
      void queryClient.invalidateQueries({ queryKey: ["sessions"] });
      void queryClient.invalidateQueries({ queryKey: ["session-runtime"] });
    }).then((fn) => {
      unlisten = fn;
    });
    return () => unlisten?.();
  }, [queryClient]);

  const create = useMutation({
    mutationFn: () => createSession({ name: name.trim(), note: note.trim() }),
    onSuccess: () => {
      setName("");
      setNote("");
      setFormError(null);
      void queryClient.invalidateQueries({ queryKey: ["sessions"] });
    },
    onError: (error) => setFormError(errorMessage(error)),
  });

  return (
    <div className="space-y-5">
      <div>
        <h1 className="text-lg font-semibold">会话管理</h1>
        <p className="mt-1 text-sm text-muted-foreground">
          每个会话拥有独立 Profile 与 Chrome 进程；运行状态由 Rust Runtime 权威维护。
        </p>
      </div>

      <form
        className="flex flex-wrap items-end gap-3 rounded-lg border bg-card p-4"
        onSubmit={(event) => {
          event.preventDefault();
          if (!name.trim()) {
            setFormError("会话名称不能为空");
            return;
          }
          create.mutate();
        }}
      >
        <label className="flex flex-col gap-1 text-xs text-muted-foreground">
          名称
          <input
            className="h-9 w-56 rounded-md border bg-background px-3 text-sm text-foreground"
            value={name}
            onChange={(event) => setName(event.target.value)}
            placeholder="例如：店铺 A"
          />
        </label>
        <label className="flex flex-1 flex-col gap-1 text-xs text-muted-foreground">
          备注
          <input
            className="h-9 w-full rounded-md border bg-background px-3 text-sm text-foreground"
            value={note}
            onChange={(event) => setNote(event.target.value)}
            placeholder="可选"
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
        {sessions.data?.map((session) => (
          <SessionRow key={session.id} session={session} />
        ))}
      </div>
    </div>
  );
}

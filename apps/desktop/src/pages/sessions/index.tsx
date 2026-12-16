import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { useEffect, useMemo, useState } from "react";

import { Button } from "@/components/ui/button";
import { listenRuntimeEvents } from "@/services/events";
import {
  STATE_BADGE_CLASS,
  STATE_LABEL,
  errorMessage,
  formatBytes,
  parseTags,
} from "@/lib/errors";
import {
  batchRestartSessions,
  batchStartSessions,
  batchStopSessions,
  cancelTask,
  cloneSession,
  createGroup,
  createSession,
  deleteGroup,
  deleteSession,
  exportSession,
  importSession,
  listGroups,
  listSessionResourceUsage,
  listSessionRuntimes,
  listSessions,
  listTemplates,
  restartSession,
  startSession,
  stopSession,
  updateSession,
} from "@/services/ipc/sessions";
import type {
  ResourceUsageDto,
  RuntimeSnapshotDto,
  SessionDto,
  TaskDetailDto,
} from "@/services/ipc/types";

interface SessionForm {
  name: string;
  note: string;
  startUrl: string;
  groupId: string;
  templateId: string;
  tags: string;
}

const EMPTY_FORM: SessionForm = {
  name: "",
  note: "",
  startUrl: "",
  groupId: "",
  templateId: "",
  tags: "",
};

function toForm(session: SessionDto): SessionForm {
  return {
    name: session.name,
    note: session.note,
    startUrl: session.startUrl,
    groupId: session.groupId ?? "",
    templateId: session.templateId ?? "",
    tags: session.tags.join(", "),
  };
}

function TaskPanel({
  task,
  onCancel,
  cancelling,
}: {
  task: TaskDetailDto;
  onCancel: () => void;
  cancelling: boolean;
}) {
  const { summary } = task;
  const done =
    summary.succeeded +
    summary.failed +
    summary.skipped +
    summary.cancelled;
  const percent = summary.total > 0 ? Math.round((done / summary.total) * 100) : 0;
  const active = task.status === "pending" || task.status === "running";
  const opLabel =
    task.operation === "start"
      ? "批量启动"
      : task.operation === "stop"
        ? "批量停止"
        : "批量重启";
  return (
    <div className="space-y-2 rounded-lg border bg-card p-4">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <div className="text-sm font-medium">
          {opLabel}任务
          <span className="ml-2 rounded bg-muted px-2 py-0.5 text-xs text-muted-foreground">
            {task.status === "completed"
              ? "已完成"
              : task.status === "cancelled"
                ? "已取消"
                : task.status === "running"
                  ? "执行中"
                  : "排队中"}
          </span>
        </div>
        <div className="flex items-center gap-2">
          <span className="text-xs text-muted-foreground">
            成功 {summary.succeeded} / 跳过 {summary.skipped} / 失败{" "}
            {summary.failed} / 取消 {summary.cancelled} / 共 {summary.total}
          </span>
          <Button
            size="sm"
            variant="outline"
            disabled={!active || cancelling}
            onClick={onCancel}
          >
            {cancelling ? "取消中…" : "取消未开始任务"}
          </Button>
        </div>
      </div>
      <div className="h-2 w-full overflow-hidden rounded bg-muted">
        <div
          className="h-full bg-primary transition-all"
          style={{ width: `${percent}%` }}
        />
      </div>
      {summary.failed > 0 && (
        <div className="space-y-1 text-xs text-destructive">
          {summary.items
            .filter((item) => item.status === "failed")
            .slice(0, 5)
            .map((item) => (
              <div key={item.taskId}>
                会话 {item.sessionId.slice(0, 8)} 失败：
                {item.error
                  ? errorMessage({
                      code: item.error.code,
                      message: item.error.message,
                      retryable: item.error.retryable,
                    })
                  : "未知错误"}
              </div>
            ))}
        </div>
      )}
    </div>
  );
}

function SessionRow({
  session,
  runtime,
  usage,
  groupName,
  selected,
  onToggleSelect,
  onChanged,
  onNotice,
}: {
  session: SessionDto;
  runtime?: RuntimeSnapshotDto;
  usage?: ResourceUsageDto;
  groupName: string;
  selected: boolean;
  onToggleSelect: () => void;
  onChanged: () => void;
  onNotice: (message: string) => void;
}) {
  const queryClient = useQueryClient();
  const [editing, setEditing] = useState(false);
  const [form, setForm] = useState<SessionForm>(() => toForm(session));
  const [editError, setEditError] = useState<string | null>(null);

  const state = runtime?.state ?? "stopped";
  const active = state === "running" || state === "starting";
  const busyState = state === "starting" || state === "stopping";

  const invalidate = () => {
    onChanged();
    void queryClient.invalidateQueries({ queryKey: ["session-runtimes"] });
    void queryClient.invalidateQueries({ queryKey: ["session-resource-usage"] });
  };

  const start = useMutation({
    mutationFn: () => startSession({ id: session.id }),
    onSettled: invalidate,
  });
  const stop = useMutation({
    mutationFn: () => stopSession({ id: session.id }),
    onSettled: invalidate,
  });
  const restart = useMutation({
    mutationFn: () => restartSession({ id: session.id }),
    onSettled: invalidate,
  });
  const clone = useMutation({
    mutationFn: () => cloneSession({ id: session.id }),
    onSuccess: () => {
      onNotice(`已克隆会话「${session.name}」`);
      onChanged();
    },
    onError: (error) => onNotice(errorMessage(error)),
  });
  const remove = useMutation({
    mutationFn: (deleteProfile: boolean) =>
      deleteSession({ id: session.id, confirmed: true, deleteProfile }),
    onSuccess: () => {
      onNotice(`已删除会话「${session.name}」`);
      onChanged();
    },
    onError: (error) => onNotice(errorMessage(error)),
  });
  const save = useMutation({
    mutationFn: () =>
      updateSession(session.id, {
        name: form.name,
        note: form.note,
        startUrl: form.startUrl,
        groupId: form.groupId || null,
        tags: parseTags(form.tags),
      }),
    onSuccess: () => {
      setEditing(false);
      setEditError(null);
      onChanged();
    },
    onError: (error) => setEditError(errorMessage(error)),
  });
  const exportOne = useMutation({
    mutationFn: () => exportSession({ id: session.id }),
    onSuccess: async (result) => {
      try {
        await navigator.clipboard.writeText(result.json);
        onNotice("会话配置 JSON 已复制到剪贴板");
      } catch {
        window.prompt("复制会话配置 JSON", result.json);
      }
    },
    onError: (error) => onNotice(errorMessage(error)),
  });

  const busy =
    start.isPending ||
    stop.isPending ||
    restart.isPending ||
    remove.isPending ||
    clone.isPending;
  const error =
    start.error ?? stop.error ?? restart.error ?? remove.error ?? null;

  const handleDelete = () => {
    if (!window.confirm(`确定删除会话「${session.name}」？`)) return;
    const removeProfile = window.confirm(
      "是否同时删除该会话的 Profile 数据目录？此操作不可恢复。\n点击“确定”同时删除，点击“取消”仅删除会话记录。",
    );
    remove.mutate(removeProfile);
  };

  return (
    <div className="rounded-lg border bg-card p-4">
      <div className="flex items-start gap-3">
        <input
          type="checkbox"
          className="mt-1"
          checked={selected}
          onChange={onToggleSelect}
          aria-label={`选择会话 ${session.name}`}
        />
        <div className="min-w-0 flex-1">
          <div className="flex flex-wrap items-center gap-2">
            <span className="truncate text-sm font-semibold">
              {session.name}
            </span>
            <span
              className={`rounded px-2 py-0.5 text-[11px] ${STATE_BADGE_CLASS[state]}`}
            >
              {STATE_LABEL[state]}
            </span>
            {groupName && (
              <span className="rounded border px-1.5 py-0.5 text-[11px] text-muted-foreground">
                {groupName}
              </span>
            )}
            {runtime?.chromeVersion && (
              <span className="text-[11px] text-muted-foreground">
                {runtime.chromeVersion}
              </span>
            )}
          </div>
          {session.note && (
            <div className="mt-1 text-xs text-muted-foreground">
              {session.note}
            </div>
          )}
          {session.startUrl && (
            <div className="mt-1 truncate text-xs text-muted-foreground">
              {session.startUrl}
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
          <div className="mt-2 flex flex-wrap gap-3 text-[11px] text-muted-foreground">
            {runtime?.pid && <span>PID {runtime.pid}</span>}
            {usage && (
              <>
                <span>进程数 {usage.processCount}</span>
                {usage.memoryBytes !== undefined && (
                  <span>内存 {formatBytes(usage.memoryBytes)}</span>
                )}
                {usage.cpuPercent !== undefined && (
                  <span>CPU {usage.cpuPercent.toFixed(1)}%</span>
                )}
              </>
            )}
          </div>
          {runtime?.error && (
            <div className="mt-1 text-xs text-destructive">
              {errorMessage({
                code: runtime.error,
                message: runtime.error,
                retryable: false,
              })}
            </div>
          )}
        </div>
        <div className="flex shrink-0 flex-wrap justify-end gap-2">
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
            variant="outline"
            disabled={busy || busyState}
            onClick={() => restart.mutate()}
          >
            重启
          </Button>
          <Button
            size="sm"
            variant="outline"
            disabled={busy}
            onClick={() => clone.mutate()}
          >
            克隆
          </Button>
          <Button
            size="sm"
            variant="outline"
            disabled={busy || active}
            onClick={() => {
              setForm(toForm(session));
              setEditError(null);
              setEditing((value) => !value);
            }}
          >
            {editing ? "收起" : "编辑"}
          </Button>
          <Button
            size="sm"
            variant="ghost"
            disabled={busy}
            onClick={() => exportOne.mutate()}
          >
            导出
          </Button>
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

      {editing && (
        <form
          className="mt-3 grid grid-cols-1 gap-3 rounded-md border bg-background p-3 md:grid-cols-2"
          onSubmit={(event) => {
            event.preventDefault();
            save.mutate();
          }}
        >
          <label className="flex flex-col gap-1 text-xs text-muted-foreground">
            名称
            <input
              className="h-9 rounded-md border bg-background px-3 text-sm text-foreground"
              value={form.name}
              onChange={(event) =>
                setForm({ ...form, name: event.target.value })
              }
            />
          </label>
          <label className="flex flex-col gap-1 text-xs text-muted-foreground">
            初始页面 URL
            <input
              className="h-9 rounded-md border bg-background px-3 text-sm text-foreground"
              value={form.startUrl}
              onChange={(event) =>
                setForm({ ...form, startUrl: event.target.value })
              }
            />
          </label>
          <label className="flex flex-col gap-1 text-xs text-muted-foreground">
            备注
            <input
              className="h-9 rounded-md border bg-background px-3 text-sm text-foreground"
              value={form.note}
              onChange={(event) =>
                setForm({ ...form, note: event.target.value })
              }
            />
          </label>
          <label className="flex flex-col gap-1 text-xs text-muted-foreground">
            标签（逗号分隔）
            <input
              className="h-9 rounded-md border bg-background px-3 text-sm text-foreground"
              value={form.tags}
              onChange={(event) =>
                setForm({ ...form, tags: event.target.value })
              }
            />
          </label>
          <div className="flex items-end gap-2 md:col-span-2">
            <Button type="submit" size="sm" disabled={save.isPending}>
              {save.isPending ? "保存中…" : "保存修改"}
            </Button>
            <Button
              type="button"
              size="sm"
              variant="ghost"
              onClick={() => setEditing(false)}
            >
              取消
            </Button>
            {editError && (
              <span className="text-xs text-destructive">{editError}</span>
            )}
          </div>
        </form>
      )}

      {error && (
        <div className="mt-2 text-xs text-destructive">{errorMessage(error)}</div>
      )}
    </div>
  );
}

export default function SessionsPage() {
  const queryClient = useQueryClient();
  const [keyword, setKeyword] = useState("");
  const [stateFilter, setStateFilter] = useState("");
  const [groupIdFilter, setGroupIdFilter] = useState("");
  const [tagFilter, setTagFilter] = useState("");
  const [selectedIds, setSelectedIds] = useState<Set<string>>(new Set());
  const [activeTask, setActiveTask] = useState<TaskDetailDto | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const [form, setForm] = useState<SessionForm>(EMPTY_FORM);
  const [formError, setFormError] = useState<string | null>(null);
  const [newGroupName, setNewGroupName] = useState("");
  const [importText, setImportText] = useState("");
  const [importError, setImportError] = useState<string | null>(null);

  const sessions = useQuery({
    queryKey: ["sessions", keyword, stateFilter, groupIdFilter, tagFilter],
    queryFn: () =>
      listSessions({
        keyword: keyword.trim() || undefined,
        state: stateFilter || undefined,
        groupId: groupIdFilter || undefined,
        tag: tagFilter.trim() || undefined,
      }),
  });
  const groups = useQuery({ queryKey: ["session-groups"], queryFn: listGroups });
  const templates = useQuery({
    queryKey: ["templates"],
    queryFn: listTemplates,
  });
  const runtimes = useQuery({
    queryKey: ["session-runtimes"],
    queryFn: listSessionRuntimes,
    refetchInterval: 5_000,
    retry: false,
  });
  const usages = useQuery({
    queryKey: ["session-resource-usage"],
    queryFn: listSessionResourceUsage,
    refetchInterval: 4_000,
    retry: false,
  });

  const runtimeMap = useMemo(() => {
    const map = new Map<string, RuntimeSnapshotDto>();
    for (const runtime of runtimes.data ?? []) {
      map.set(runtime.sessionId, runtime);
    }
    return map;
  }, [runtimes.data]);

  const usageMap = useMemo(() => {
    const map = new Map<string, ResourceUsageDto>();
    for (const usage of usages.data ?? []) {
      map.set(usage.sessionId, usage);
    }
    return map;
  }, [usages.data]);

  const groupMap = useMemo(() => {
    const map = new Map<string, string>();
    for (const group of groups.data ?? []) {
      map.set(group.id, group.name);
    }
    return map;
  }, [groups.data]);

  const allTags = useMemo(() => {
    const tags = new Set<string>();
    for (const session of sessions.data ?? []) {
      for (const tag of session.tags) tags.add(tag);
    }
    return Array.from(tags).sort();
  }, [sessions.data]);

  const invalidateSessions = () => {
    void queryClient.invalidateQueries({ queryKey: ["sessions"] });
  };

  useEffect(() => {
    let unlisten: (() => void) | undefined;
    void listenRuntimeEvents((event) => {
      if (event.type === "task:progress") {
        setActiveTask((previous) =>
          previous && previous.taskId === event.taskId
            ? {
                ...previous,
                status: event.status,
                summary: event.summary,
              }
            : previous,
        );
      }
      invalidateSessions();
      void queryClient.invalidateQueries({ queryKey: ["session-runtimes"] });
      void queryClient.invalidateQueries({
        queryKey: ["session-resource-usage"],
      });
    }).then((fn) => {
      unlisten = fn;
    });
    return () => unlisten?.();
  }, [queryClient]);

  const create = useMutation({
    mutationFn: () =>
      createSession({
        name: form.name,
        note: form.note,
        startUrl: form.startUrl,
        groupId: form.groupId || null,
        tags: parseTags(form.tags),
        templateId: form.templateId || null,
      }),
    onSuccess: (session) => {
      setForm(EMPTY_FORM);
      setFormError(null);
      setNotice(`已创建会话「${session.name}」`);
      invalidateSessions();
    },
    onError: (error) => setFormError(errorMessage(error)),
  });

  const importOne = useMutation({
    mutationFn: () => importSession({ json: importText }),
    onSuccess: (session) => {
      setImportText("");
      setImportError(null);
      setNotice(`已导入会话「${session.name}」`);
      invalidateSessions();
    },
    onError: (error) => setImportError(errorMessage(error)),
  });

  const createGroupMutation = useMutation({
    mutationFn: () => createGroup({ name: newGroupName }),
    onSuccess: () => {
      setNewGroupName("");
      void queryClient.invalidateQueries({ queryKey: ["session-groups"] });
    },
    onError: (error) => setNotice(errorMessage(error)),
  });

  const deleteGroupMutation = useMutation({
    mutationFn: (id: string) => deleteGroup({ id }),
    onSuccess: () => {
      setGroupIdFilter("");
      void queryClient.invalidateQueries({ queryKey: ["session-groups"] });
      invalidateSessions();
    },
    onError: (error) => setNotice(errorMessage(error)),
  });

  const batchMutation = useMutation({
    mutationFn: async (operation: "start" | "stop" | "restart") => {
      const ids = Array.from(selectedIds);
      if (operation === "start") return batchStartSessions(ids);
      if (operation === "stop") return batchStopSessions(ids);
      return batchRestartSessions(ids);
    },
    onSuccess: (task) => {
      setActiveTask(task);
      setNotice(null);
      void queryClient.invalidateQueries({ queryKey: ["session-runtimes"] });
    },
    onError: (error) => setNotice(errorMessage(error)),
  });

  const cancelMutation = useMutation({
    mutationFn: (taskId: string) => cancelTask(taskId),
    onSuccess: (task) => setActiveTask(task),
    onError: (error) => setNotice(errorMessage(error)),
  });

  const toggleSelect = (id: string) => {
    setSelectedIds((previous) => {
      const next = new Set(previous);
      if (next.has(id)) next.delete(id);
      else next.add(id);
      return next;
    });
  };

  const visible = sessions.data ?? [];

  return (
    <div className="space-y-5">
      <div className="flex flex-wrap items-start justify-between gap-3">
        <div>
          <h1 className="text-lg font-semibold">会话管理</h1>
          <p className="mt-1 text-sm text-muted-foreground">
            每个会话拥有独立 Profile 与 Chrome 进程；运行状态由 Rust Runtime 权威维护。
          </p>
        </div>
        {notice && (
          <div className="flex items-center gap-2 rounded-md border bg-muted px-3 py-2 text-xs">
            {notice}
            <button
              type="button"
              className="text-muted-foreground underline"
              onClick={() => setNotice(null)}
            >
              关闭
            </button>
          </div>
        )}
      </div>

      <form
        className="grid grid-cols-1 gap-3 rounded-lg border bg-card p-4 md:grid-cols-3"
        onSubmit={(event) => {
          event.preventDefault();
          create.mutate();
        }}
      >
        <label className="flex flex-col gap-1 text-xs text-muted-foreground">
          名称
          <input
            className="h-9 rounded-md border bg-background px-3 text-sm text-foreground"
            value={form.name}
            onChange={(event) => setForm({ ...form, name: event.target.value })}
            placeholder="未命名会话"
          />
        </label>
        <label className="flex flex-col gap-1 text-xs text-muted-foreground">
          初始页面 URL
          <input
            className="h-9 rounded-md border bg-background px-3 text-sm text-foreground"
            value={form.startUrl}
            onChange={(event) =>
              setForm({ ...form, startUrl: event.target.value })
            }
            placeholder="https://example.com"
          />
        </label>
        <label className="flex flex-col gap-1 text-xs text-muted-foreground">
          模板
          <select
            className="h-9 rounded-md border bg-background px-3 text-sm text-foreground"
            value={form.templateId}
            onChange={(event) =>
              setForm({ ...form, templateId: event.target.value })
            }
          >
            <option value="">无模板</option>
            {templates.data?.map((template) => (
              <option key={template.id} value={template.id}>
                {template.name}
              </option>
            ))}
          </select>
        </label>
        <label className="flex flex-col gap-1 text-xs text-muted-foreground">
          分组
          <select
            className="h-9 rounded-md border bg-background px-3 text-sm text-foreground"
            value={form.groupId}
            onChange={(event) => setForm({ ...form, groupId: event.target.value })}
          >
            <option value="">未分组</option>
            {groups.data?.map((group) => (
              <option key={group.id} value={group.id}>
                {group.name}
              </option>
            ))}
          </select>
        </label>
        <label className="flex flex-col gap-1 text-xs text-muted-foreground">
          标签（逗号分隔）
          <input
            className="h-9 rounded-md border bg-background px-3 text-sm text-foreground"
            value={form.tags}
            onChange={(event) => setForm({ ...form, tags: event.target.value })}
            placeholder="运营, 测试"
          />
        </label>
        <label className="flex flex-col gap-1 text-xs text-muted-foreground">
          备注
          <input
            className="h-9 rounded-md border bg-background px-3 text-sm text-foreground"
            value={form.note}
            onChange={(event) => setForm({ ...form, note: event.target.value })}
          />
        </label>
        <div className="flex items-center gap-2 md:col-span-3">
          <Button type="submit" disabled={create.isPending}>
            {create.isPending ? "创建中…" : "新建会话"}
          </Button>
          {formError && (
            <span className="text-xs text-destructive">{formError}</span>
          )}
        </div>
      </form>

      <div className="flex flex-wrap items-end gap-3 rounded-lg border bg-card p-4">
        <label className="flex flex-col gap-1 text-xs text-muted-foreground">
          搜索
          <input
            className="h-9 w-48 rounded-md border bg-background px-3 text-sm text-foreground"
            value={keyword}
            onChange={(event) => setKeyword(event.target.value)}
            placeholder="名称 / 备注 / URL"
          />
        </label>
        <label className="flex flex-col gap-1 text-xs text-muted-foreground">
          状态
          <select
            className="h-9 w-32 rounded-md border bg-background px-3 text-sm text-foreground"
            value={stateFilter}
            onChange={(event) => setStateFilter(event.target.value)}
          >
            <option value="">全部</option>
            {(
              [
                "stopped",
                "starting",
                "running",
                "stopping",
                "crashed",
                "recovering",
                "error",
              ] as const
            ).map((state) => (
              <option key={state} value={state}>
                {STATE_LABEL[state]}
              </option>
            ))}
          </select>
        </label>
        <label className="flex flex-col gap-1 text-xs text-muted-foreground">
          分组
          <select
            className="h-9 w-40 rounded-md border bg-background px-3 text-sm text-foreground"
            value={groupIdFilter}
            onChange={(event) => setGroupIdFilter(event.target.value)}
          >
            <option value="">全部分组</option>
            {groups.data?.map((group) => (
              <option key={group.id} value={group.id}>
                {group.name}
              </option>
            ))}
          </select>
        </label>
        <label className="flex flex-col gap-1 text-xs text-muted-foreground">
          标签
          <input
            className="h-9 w-36 rounded-md border bg-background px-3 text-sm text-foreground"
            list="session-tag-list"
            value={tagFilter}
            onChange={(event) => setTagFilter(event.target.value)}
            placeholder="全部标签"
          />
          <datalist id="session-tag-list">
            {allTags.map((tag) => (
              <option key={tag} value={tag} />
            ))}
          </datalist>
        </label>
        <Button
          size="sm"
          variant="ghost"
          onClick={() => {
            setKeyword("");
            setStateFilter("");
            setGroupIdFilter("");
            setTagFilter("");
          }}
        >
          重置筛选
        </Button>
      </div>

      <div className="flex flex-wrap items-center gap-2 rounded-lg border bg-card p-4">
        <span className="text-xs text-muted-foreground">
          已选择 {selectedIds.size} 个 / 共 {visible.length} 个
        </span>
        <Button
          size="sm"
          variant="outline"
          onClick={() => {
            const selectable = visible.filter((session) => {
              const runtime = runtimeMap.get(session.id);
              return !runtime || runtime.state === "stopped";
            });
            setSelectedIds(new Set(selectable.map((session) => session.id)));
          }}
        >
          全选可见
        </Button>
        <Button
          size="sm"
          variant="ghost"
          onClick={() => setSelectedIds(new Set())}
        >
          清空选择
        </Button>
        <div className="mx-1 h-5 w-px bg-border" />
        <Button
          size="sm"
          disabled={selectedIds.size === 0 || batchMutation.isPending}
          onClick={() => batchMutation.mutate("start")}
        >
          批量启动
        </Button>
        <Button
          size="sm"
          variant="outline"
          disabled={selectedIds.size === 0 || batchMutation.isPending}
          onClick={() => batchMutation.mutate("stop")}
        >
          批量停止
        </Button>
        <Button
          size="sm"
          variant="outline"
          disabled={selectedIds.size === 0 || batchMutation.isPending}
          onClick={() => batchMutation.mutate("restart")}
        >
          批量重启
        </Button>
      </div>

      {activeTask && (
        <TaskPanel
          task={activeTask}
          cancelling={cancelMutation.isPending}
          onCancel={() => cancelMutation.mutate(activeTask.taskId)}
        />
      )}

      <details className="rounded-lg border bg-card p-4">
        <summary className="cursor-pointer text-sm font-medium">
          分组管理与导入导出
        </summary>
        <div className="mt-3 grid grid-cols-1 gap-4 md:grid-cols-2">
          <div className="space-y-2">
            <div className="text-xs text-muted-foreground">分组</div>
            <div className="flex gap-2">
              <input
                className="h-9 flex-1 rounded-md border bg-background px-3 text-sm"
                value={newGroupName}
                onChange={(event) => setNewGroupName(event.target.value)}
                placeholder="新分组名称"
              />
              <Button
                size="sm"
                disabled={!newGroupName.trim() || createGroupMutation.isPending}
                onClick={() => createGroupMutation.mutate()}
              >
                新建分组
              </Button>
            </div>
            <div className="space-y-1">
              {groups.data?.map((group) => (
                <div
                  key={group.id}
                  className="flex items-center justify-between rounded border px-2 py-1 text-sm"
                >
                  <span>{group.name}</span>
                  <Button
                    size="sm"
                    variant="ghost"
                    onClick={() => deleteGroupMutation.mutate(group.id)}
                  >
                    删除
                  </Button>
                </div>
              ))}
              {groups.data && groups.data.length === 0 && (
                <div className="text-xs text-muted-foreground">暂无分组</div>
              )}
            </div>
          </div>
          <div className="space-y-2">
            <div className="text-xs text-muted-foreground">
              导入会话配置（仅配置，不含 Cookie）
            </div>
            <textarea
              className="h-28 w-full rounded-md border bg-background p-2 font-mono text-xs"
              value={importText}
              onChange={(event) => setImportText(event.target.value)}
              placeholder='{"schemaVersion":1,"name":"导入会话","startUrl":"https://example.com"}'
            />
            <div className="flex items-center gap-2">
              <Button
                size="sm"
                disabled={!importText.trim() || importOne.isPending}
                onClick={() => importOne.mutate()}
              >
                导入
              </Button>
              {importError && (
                <span className="text-xs text-destructive">{importError}</span>
              )}
            </div>
          </div>
        </div>
      </details>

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
          没有匹配的会话。
        </div>
      )}
      <div className="space-y-3">
        {visible.map((session) => (
          <SessionRow
            key={session.id}
            session={session}
            runtime={runtimeMap.get(session.id)}
            usage={usageMap.get(session.id)}
            groupName={
              session.groupId ? groupMap.get(session.groupId) ?? "" : ""
            }
            selected={selectedIds.has(session.id)}
            onToggleSelect={() => toggleSelect(session.id)}
            onChanged={invalidateSessions}
            onNotice={setNotice}
          />
        ))}
      </div>
    </div>
  );
}

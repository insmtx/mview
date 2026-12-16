import { useQuery } from "@tanstack/react-query";
import { useState } from "react";

import { Button } from "@/components/ui/button";
import { errorMessage, formatUnixSecs } from "@/lib/errors";
import { listOperationLogs, listSessions } from "@/services/ipc/sessions";

export default function LogsPage() {
  const [sessionId, setSessionId] = useState("");
  const [limit, setLimit] = useState("200");
  const [applied, setApplied] = useState({ sessionId: "", limit: 200 });

  const sessions = useQuery({ queryKey: ["sessions-all"], queryFn: () => listSessions({}) });
  const logs = useQuery({
    queryKey: ["operation-logs", applied.sessionId, applied.limit],
    queryFn: () =>
      listOperationLogs({
        sessionId: applied.sessionId || null,
        limit: applied.limit,
      }),
    refetchInterval: 5_000,
  });

  const sessionName = (id: string | null) => {
    if (!id) return "系统";
    const found = sessions.data?.find((session) => session.id === id);
    return found ? found.name : id.slice(0, 8);
  };

  return (
    <div className="space-y-5">
      <div>
        <h1 className="text-lg font-semibold">操作日志</h1>
        <p className="mt-1 text-sm text-muted-foreground">
          会话启停、指令执行与异常记录（脱敏展示）。
        </p>
      </div>

      <form
        className="flex flex-wrap items-end gap-3 rounded-lg border bg-card p-4"
        onSubmit={(event) => {
          event.preventDefault();
          const parsedLimit = Number(limit);
          setApplied({
            sessionId,
            limit:
              Number.isFinite(parsedLimit) && parsedLimit > 0
                ? Math.min(Math.floor(parsedLimit), 1000)
                : 200,
          });
        }}
      >
        <label className="flex flex-col gap-1 text-xs text-muted-foreground">
          会话
          <select
            className="h-9 w-56 rounded-md border bg-background px-3 text-sm text-foreground"
            value={sessionId}
            onChange={(event) => setSessionId(event.target.value)}
          >
            <option value="">全部会话</option>
            {sessions.data?.map((session) => (
              <option key={session.id} value={session.id}>
                {session.name}
              </option>
            ))}
          </select>
        </label>
        <label className="flex flex-col gap-1 text-xs text-muted-foreground">
          最多条数
          <input
            type="number"
            min={1}
            max={1000}
            className="h-9 w-28 rounded-md border bg-background px-3 text-sm text-foreground"
            value={limit}
            onChange={(event) => setLimit(event.target.value)}
          />
        </label>
        <Button type="submit" size="sm">
          查询
        </Button>
        <Button
          type="button"
          size="sm"
          variant="outline"
          disabled={logs.isFetching}
          onClick={() => void logs.refetch()}
        >
          {logs.isFetching ? "刷新中…" : "刷新"}
        </Button>
      </form>

      {logs.isLoading && (
        <div className="text-sm text-muted-foreground">加载中…</div>
      )}
      {logs.error && (
        <div className="text-sm text-destructive">
          {errorMessage(logs.error)}
        </div>
      )}
      {logs.data && logs.data.length === 0 && (
        <div className="rounded-lg border border-dashed p-8 text-center text-sm text-muted-foreground">
          暂无操作日志。
        </div>
      )}
      {logs.data && logs.data.length > 0 && (
        <div className="overflow-hidden rounded-lg border bg-card">
          <table className="w-full text-left text-xs">
            <thead className="bg-muted text-muted-foreground">
              <tr>
                <th className="px-3 py-2 font-medium">时间</th>
                <th className="px-3 py-2 font-medium">会话</th>
                <th className="px-3 py-2 font-medium">操作</th>
                <th className="px-3 py-2 font-medium">状态</th>
                <th className="px-3 py-2 font-medium">消息</th>
              </tr>
            </thead>
            <tbody>
              {logs.data.map((log) => (
                <tr key={log.id} className="border-t">
                  <td className="whitespace-nowrap px-3 py-2 text-muted-foreground">
                    {formatUnixSecs(log.createdAt)}
                  </td>
                  <td className="max-w-40 truncate px-3 py-2">
                    {sessionName(log.sessionId)}
                  </td>
                  <td className="whitespace-nowrap px-3 py-2 font-mono">
                    {log.operation}
                  </td>
                  <td className="whitespace-nowrap px-3 py-2">
                    <span
                      className={
                        log.status === "failed"
                          ? "text-destructive"
                          : log.status === "success"
                            ? "text-emerald-700"
                            : "text-muted-foreground"
                      }
                    >
                      {log.status}
                    </span>
                  </td>
                  <td className="px-3 py-2">
                    {log.message}
                    <span className="ml-2 text-[10px] text-muted-foreground">
                      {log.actor}
                    </span>
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      )}
    </div>
  );
}

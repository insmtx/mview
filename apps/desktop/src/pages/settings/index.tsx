import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { useEffect, useState, type ReactNode } from "react";

import { Button } from "@/components/ui/button";
import { errorMessage } from "@/lib/errors";
import {
  checkProfileConsistency,
  exportDiagnostics,
  getEnvironment,
  getSettings,
  probeChrome,
  updateSettings,
} from "@/services/ipc/sessions";
import type { ChromeProbeDto, SettingsDto } from "@/services/ipc/types";

interface SettingsForm {
  chromePath: string;
  portMode: "dynamic" | "fixed_range";
  portStart: string;
  portEnd: string;
  storageRoot: string;
  maxBatchConcurrency: string;
  maxRunningSessions: string;
  startTimeoutMs: string;
  gracefulShutdownMs: string;
  cdpCommandMs: string;
  cdpConnectMs: string;
  logLevel: string;
  remoteEnabled: boolean;
  snapshotTtlSecs: string;
}

function fromSettings(settings: SettingsDto): SettingsForm {
  return {
    chromePath: settings.chromePath ?? "",
    portMode: settings.portPolicy.mode,
    portStart:
      settings.portPolicy.start !== undefined
        ? String(settings.portPolicy.start)
        : "",
    portEnd:
      settings.portPolicy.end !== undefined ? String(settings.portPolicy.end) : "",
    storageRoot: settings.storageRoot ?? "",
    maxBatchConcurrency: String(settings.maxBatchConcurrency),
    maxRunningSessions: String(settings.maxRunningSessions),
    startTimeoutMs: String(settings.startTimeoutMs),
    gracefulShutdownMs: String(settings.gracefulShutdownMs),
    cdpCommandMs: String(settings.cdpTimeouts.commandMs),
    cdpConnectMs: String(settings.cdpTimeouts.connectMs),
    logLevel: settings.logLevel,
    remoteEnabled: settings.remoteEnabled,
    snapshotTtlSecs: String(settings.snapshotTtlSecs),
  };
}

function toSettingsDto(form: SettingsForm): SettingsDto {
  const portStart = Number(form.portStart);
  const portEnd = Number(form.portEnd);
  return {
    chromePath: form.chromePath.trim() || null,
    portPolicy:
      form.portMode === "dynamic"
        ? { mode: "dynamic" }
        : {
            mode: "fixed_range",
            start: Number.isFinite(portStart) ? portStart : 0,
            end: Number.isFinite(portEnd) ? portEnd : 0,
          },
    storageRoot: form.storageRoot.trim() || null,
    maxBatchConcurrency: Number(form.maxBatchConcurrency),
    maxRunningSessions: Number(form.maxRunningSessions),
    startTimeoutMs: Number(form.startTimeoutMs),
    gracefulShutdownMs: Number(form.gracefulShutdownMs),
    cdpTimeouts: {
      commandMs: Number(form.cdpCommandMs),
      connectMs: Number(form.cdpConnectMs),
    },
    logLevel: form.logLevel,
    remoteEnabled: form.remoteEnabled,
    snapshotTtlSecs: Number(form.snapshotTtlSecs),
  };
}

function Field({
  label,
  hint,
  children,
}: {
  label: string;
  hint?: string;
  children: ReactNode;
}) {
  return (
    <label className="flex flex-col gap-1 text-xs text-muted-foreground">
      {label}
      {children}
      {hint && <span className="text-[11px]">{hint}</span>}
    </label>
  );
}

const INPUT_CLASS =
  "h-9 rounded-md border bg-background px-3 text-sm text-foreground";

export default function SettingsPage() {
  const queryClient = useQueryClient();
  const [form, setForm] = useState<SettingsForm | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const [formError, setFormError] = useState<string | null>(null);
  const [probeResult, setProbeResult] = useState<ChromeProbeDto | null>(null);
  const [probeError, setProbeError] = useState<string | null>(null);

  const settings = useQuery({ queryKey: ["settings"], queryFn: getSettings });
  const environment = useQuery({
    queryKey: ["environment"],
    queryFn: getEnvironment,
  });

  useEffect(() => {
    if (settings.data && form === null) {
      setForm(fromSettings(settings.data));
    }
  }, [settings.data, form]);

  const save = useMutation({
    mutationFn: () => {
      if (!form) throw new Error("设置尚未加载");
      return updateSettings(toSettingsDto(form));
    },
    onSuccess: (saved) => {
      setForm(fromSettings(saved));
      setFormError(null);
      setNotice("设置已保存");
      void queryClient.invalidateQueries({ queryKey: ["settings"] });
      void queryClient.invalidateQueries({ queryKey: ["environment"] });
    },
    onError: (error) => setFormError(errorMessage(error)),
  });

  const probe = useMutation({
    mutationFn: (path: string | null) => probeChrome({ path }),
    onSuccess: (result) => {
      setProbeResult(result);
      setProbeError(null);
    },
    onError: (error) => {
      setProbeResult(null);
      setProbeError(errorMessage(error));
    },
  });

  const diagnostics = useMutation({
    mutationFn: exportDiagnostics,
    onSuccess: (result) => setNotice(`诊断包已导出：${result.path}`),
    onError: (error) => setNotice(errorMessage(error)),
  });

  const consistency = useMutation({
    mutationFn: checkProfileConsistency,
    onError: (error) => setNotice(errorMessage(error)),
  });

  if (settings.isLoading || !form) {
    return (
      <div className="text-sm text-muted-foreground">
        {settings.error ? errorMessage(settings.error) : "加载设置中…"}
      </div>
    );
  }

  const env = environment.data;

  return (
    <div className="space-y-5">
      <div className="flex flex-wrap items-start justify-between gap-3">
        <div>
          <h1 className="text-lg font-semibold">系统设置</h1>
          <p className="mt-1 text-sm text-muted-foreground">
            Chrome 路径、端口策略与区间、并发/超时、日志级别与诊断工具。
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

      <section className="space-y-3 rounded-lg border bg-card p-4">
        <h2 className="text-sm font-semibold">Chrome 配置</h2>
        <div className="flex flex-wrap items-end gap-2">
          <Field label="Chrome 可执行文件路径（留空自动探测）">
            <input
              className={`${INPUT_CLASS} w-96`}
              value={form.chromePath}
              onChange={(event) =>
                setForm({ ...form, chromePath: event.target.value })
              }
              placeholder="/Applications/Google Chrome.app/Contents/MacOS/Google Chrome"
            />
          </Field>
          <Button
            variant="outline"
            disabled={probe.isPending}
            onClick={() => probe.mutate(form.chromePath.trim() || null)}
          >
            探测指定路径
          </Button>
          <Button
            variant="outline"
            disabled={probe.isPending}
            onClick={() => probe.mutate(null)}
          >
            自动探测
          </Button>
        </div>
        {probeResult && (
          <div className="text-xs text-emerald-700">
            探测成功：{probeResult.path}
            {probeResult.version ? `（${probeResult.version}）` : ""}
          </div>
        )}
        {probeError && (
          <div className="text-xs text-destructive">{probeError}</div>
        )}
      </section>

      <section className="grid grid-cols-1 gap-3 rounded-lg border bg-card p-4 md:grid-cols-3">
        <h2 className="text-sm font-semibold md:col-span-3">
          端口、并发与超时
        </h2>
        <Field label="端口策略">
          <select
            className={INPUT_CLASS}
            value={form.portMode}
            onChange={(event) =>
              setForm({
                ...form,
                portMode: event.target.value as "dynamic" | "fixed_range",
              })
            }
          >
            <option value="dynamic">动态端口（推荐）</option>
            <option value="fixed_range">固定端口区间</option>
          </select>
        </Field>
        {form.portMode === "fixed_range" && (
          <>
            <Field label="区间起始端口">
              <input
                type="number"
                className={INPUT_CLASS}
                value={form.portStart}
                onChange={(event) =>
                  setForm({ ...form, portStart: event.target.value })
                }
                placeholder="30000"
              />
            </Field>
            <Field label="区间结束端口">
              <input
                type="number"
                className={INPUT_CLASS}
                value={form.portEnd}
                onChange={(event) =>
                  setForm({ ...form, portEnd: event.target.value })
                }
                placeholder="30100"
              />
            </Field>
          </>
        )}
        <Field label="批量并发上限">
          <input
            type="number"
            min={1}
            className={INPUT_CLASS}
            value={form.maxBatchConcurrency}
            onChange={(event) =>
              setForm({ ...form, maxBatchConcurrency: event.target.value })
            }
          />
        </Field>
        <Field label="最大同时运行会话数（0 不限制）">
          <input
            type="number"
            min={0}
            className={INPUT_CLASS}
            value={form.maxRunningSessions}
            onChange={(event) =>
              setForm({ ...form, maxRunningSessions: event.target.value })
            }
          />
        </Field>
        <Field label="Chrome 启动超时（毫秒）">
          <input
            type="number"
            className={INPUT_CLASS}
            value={form.startTimeoutMs}
            onChange={(event) =>
              setForm({ ...form, startTimeoutMs: event.target.value })
            }
          />
        </Field>
        <Field label="优雅关闭等待（毫秒）">
          <input
            type="number"
            className={INPUT_CLASS}
            value={form.gracefulShutdownMs}
            onChange={(event) =>
              setForm({ ...form, gracefulShutdownMs: event.target.value })
            }
          />
        </Field>
        <Field label="CDP 命令超时（毫秒）">
          <input
            type="number"
            className={INPUT_CLASS}
            value={form.cdpCommandMs}
            onChange={(event) =>
              setForm({ ...form, cdpCommandMs: event.target.value })
            }
          />
        </Field>
        <Field label="CDP 连接超时（毫秒）">
          <input
            type="number"
            className={INPUT_CLASS}
            value={form.cdpConnectMs}
            onChange={(event) =>
              setForm({ ...form, cdpConnectMs: event.target.value })
            }
          />
        </Field>
        <Field label="快照 TTL（秒，最多 1800）">
          <input
            type="number"
            className={INPUT_CLASS}
            value={form.snapshotTtlSecs}
            onChange={(event) =>
              setForm({ ...form, snapshotTtlSecs: event.target.value })
            }
          />
        </Field>
      </section>

      <section className="grid grid-cols-1 gap-3 rounded-lg border bg-card p-4 md:grid-cols-3">
        <h2 className="text-sm font-semibold md:col-span-3">日志与远程</h2>
        <Field label="日志级别">
          <select
            className={INPUT_CLASS}
            value={form.logLevel}
            onChange={(event) =>
              setForm({ ...form, logLevel: event.target.value })
            }
          >
            {["trace", "debug", "info", "warn", "error"].map((level) => (
              <option key={level} value={level}>
                {level}
              </option>
            ))}
          </select>
        </Field>
        <Field label="存储根目录覆盖（留空使用默认）">
          <input
            className={INPUT_CLASS}
            value={form.storageRoot}
            onChange={(event) =>
              setForm({ ...form, storageRoot: event.target.value })
            }
          />
        </Field>
        <div className="flex items-end">
          <label className="flex items-center gap-2 text-sm">
            <input
              type="checkbox"
              checked={form.remoteEnabled}
              onChange={(event) =>
                setForm({ ...form, remoteEnabled: event.target.checked })
              }
            />
            启用远程控制（默认关闭）
          </label>
        </div>
      </section>

      <div className="flex items-center gap-3">
        <Button disabled={save.isPending} onClick={() => save.mutate()}>
          {save.isPending ? "保存中…" : "保存设置"}
        </Button>
        {formError && (
          <span className="text-xs text-destructive">{formError}</span>
        )}
      </div>

      <section className="grid grid-cols-1 gap-3 rounded-lg border bg-card p-4 md:grid-cols-2">
        <h2 className="text-sm font-semibold md:col-span-2">环境与诊断</h2>
        <div className="space-y-1 text-xs text-muted-foreground">
          {environment.isLoading && <div>加载环境信息…</div>}
          {environment.error && (
            <div className="text-destructive">
              {errorMessage(environment.error)}
            </div>
          )}
          {env && (
            <>
              <div>
                系统：{env.os} / {env.arch}
              </div>
              <div>
                版本：app {env.appVersion}，protocol {env.protocolVersion}，db
                schema {env.dbSchemaVersion}
              </div>
              <div>存储目录：{env.storageRoot}</div>
              <div>数据库：{env.dbPath}</div>
              <div>
                Chrome：{env.chromePath ?? "未探测"}
                {env.chromeVersion ? `（${env.chromeVersion}）` : ""}
              </div>
              <div>远程默认开关：{env.remoteDefaultEnabled ? "开" : "关"}</div>
            </>
          )}
        </div>
        <div className="space-y-2">
          <Button
            size="sm"
            variant="outline"
            disabled={diagnostics.isPending}
            onClick={() => diagnostics.mutate()}
          >
            {diagnostics.isPending ? "导出中…" : "导出诊断包"}
          </Button>
          <div>
            <Button
              size="sm"
              variant="outline"
              disabled={consistency.isPending}
              onClick={() => consistency.mutate()}
            >
              {consistency.isPending ? "检查中…" : "检查 Profile 一致性"}
            </Button>
          </div>
          {consistency.data && (
            <div className="space-y-1 rounded border bg-background p-3 text-xs">
              <div>
                数据库记录 {consistency.data.profileCount} 个 Profile，磁盘目录{" "}
                {consistency.data.directoryCount} 个
              </div>
              {consistency.data.issues.length === 0 ? (
                <div className="text-emerald-700">一致性检查通过，未发现问题。</div>
              ) : (
                <ul className="space-y-1 text-destructive">
                  {consistency.data.issues.map((issue, index) => (
                    <li key={`${issue.kind}-${issue.directory}-${index}`}>
                      [{issue.kind}] {issue.directory}：{issue.message}
                    </li>
                  ))}
                </ul>
              )}
            </div>
          )}
        </div>
      </section>
    </div>
  );
}

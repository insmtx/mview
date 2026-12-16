import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { useState } from "react";

import { Button } from "@/components/ui/button";
import { errorMessage, parseTags } from "@/lib/errors";
import {
  deleteTemplate,
  exportTemplate,
  importTemplate,
  instantiateTemplate,
  listTemplates,
  saveTemplate,
} from "@/services/ipc/sessions";
import type { SessionTemplateDto } from "@/services/ipc/types";

interface TemplateForm {
  id: string | null;
  name: string;
  description: string;
  windowWidth: string;
  windowHeight: string;
  startUrl: string;
  extraArgs: string;
  tags: string;
}

const EMPTY_FORM: TemplateForm = {
  id: null,
  name: "",
  description: "",
  windowWidth: "",
  windowHeight: "",
  startUrl: "",
  extraArgs: "",
  tags: "",
};

function templateToForm(template: SessionTemplateDto): TemplateForm {
  return {
    id: template.id,
    name: template.name,
    description: template.description ?? "",
    windowWidth:
      template.launchConfig.windowWidth !== null &&
      template.launchConfig.windowWidth !== undefined
        ? String(template.launchConfig.windowWidth)
        : "",
    windowHeight:
      template.launchConfig.windowHeight !== null &&
      template.launchConfig.windowHeight !== undefined
        ? String(template.launchConfig.windowHeight)
        : "",
    startUrl: template.launchConfig.startUrl ?? "",
    extraArgs: template.launchConfig.extraArgs.join("\n"),
    tags: template.tags.join(", "),
  };
}

function optionalNumber(raw: string): number | null {
  const trimmed = raw.trim();
  if (!trimmed) return null;
  const value = Number(trimmed);
  return Number.isFinite(value) ? value : null;
}

export default function TemplatesPage() {
  const queryClient = useQueryClient();
  const [form, setForm] = useState<TemplateForm>(EMPTY_FORM);
  const [formError, setFormError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const [importText, setImportText] = useState("");
  const [sessionName, setSessionName] = useState("");

  const templates = useQuery({ queryKey: ["templates"], queryFn: listTemplates });

  const save = useMutation({
    mutationFn: () =>
      saveTemplate({
        id: form.id,
        name: form.name,
        description: form.description.trim() || null,
        launchConfig: {
          windowWidth: optionalNumber(form.windowWidth),
          windowHeight: optionalNumber(form.windowHeight),
          startUrl: form.startUrl.trim() || null,
          extraArgs: form.extraArgs
            .split("\n")
            .map((arg) => arg.trim())
            .filter((arg) => arg.length > 0),
        },
        tags: parseTags(form.tags),
      }),
    onSuccess: (template) => {
      setForm(EMPTY_FORM);
      setFormError(null);
      setNotice(`已保存模板「${template.name}」`);
      void queryClient.invalidateQueries({ queryKey: ["templates"] });
    },
    onError: (error) => setFormError(errorMessage(error)),
  });

  const remove = useMutation({
    mutationFn: (id: string) => deleteTemplate({ id }),
    onSuccess: () => {
      setNotice("模板已删除");
      void queryClient.invalidateQueries({ queryKey: ["templates"] });
    },
    onError: (error) => setNotice(errorMessage(error)),
  });

  const instantiate = useMutation({
    mutationFn: (templateId: string) =>
      instantiateTemplate({
        templateId,
        name: sessionName.trim() || "",
      }),
    onSuccess: (session) => {
      setSessionName("");
      setNotice(`已从模板创建会话「${session.name}」`);
      void queryClient.invalidateQueries({ queryKey: ["sessions"] });
    },
    onError: (error) => setNotice(errorMessage(error)),
  });

  const exportOne = useMutation({
    mutationFn: (id: string) => exportTemplate({ id }),
    onSuccess: async (result) => {
      try {
        await navigator.clipboard.writeText(result.json);
        setNotice("模板 JSON 已复制到剪贴板");
      } catch {
        window.prompt("复制模板 JSON", result.json);
      }
    },
    onError: (error) => setNotice(errorMessage(error)),
  });

  const importOne = useMutation({
    mutationFn: () => importTemplate({ json: importText }),
    onSuccess: (template) => {
      setImportText("");
      setNotice(`已导入模板「${template.name}」`);
      void queryClient.invalidateQueries({ queryKey: ["templates"] });
    },
    onError: (error) => setNotice(errorMessage(error)),
  });

  return (
    <div className="space-y-5">
      <div className="flex flex-wrap items-start justify-between gap-3">
        <div>
          <h1 className="text-lg font-semibold">模板管理</h1>
          <p className="mt-1 text-sm text-muted-foreground">
            模板定义窗口尺寸、启动 URL 与扩展启动参数；导出不含 Cookie。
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
          save.mutate();
        }}
      >
        <div className="text-sm font-medium md:col-span-3">
          {form.id ? "编辑模板" : "新建模板"}
        </div>
        <label className="flex flex-col gap-1 text-xs text-muted-foreground">
          名称
          <input
            className="h-9 rounded-md border bg-background px-3 text-sm text-foreground"
            value={form.name}
            onChange={(event) => setForm({ ...form, name: event.target.value })}
          />
        </label>
        <label className="flex flex-col gap-1 text-xs text-muted-foreground">
          描述
          <input
            className="h-9 rounded-md border bg-background px-3 text-sm text-foreground"
            value={form.description}
            onChange={(event) =>
              setForm({ ...form, description: event.target.value })
            }
          />
        </label>
        <label className="flex flex-col gap-1 text-xs text-muted-foreground">
          标签（逗号分隔）
          <input
            className="h-9 rounded-md border bg-background px-3 text-sm text-foreground"
            value={form.tags}
            onChange={(event) => setForm({ ...form, tags: event.target.value })}
          />
        </label>
        <label className="flex flex-col gap-1 text-xs text-muted-foreground">
          窗口宽
          <input
            type="number"
            className="h-9 rounded-md border bg-background px-3 text-sm text-foreground"
            value={form.windowWidth}
            onChange={(event) =>
              setForm({ ...form, windowWidth: event.target.value })
            }
            placeholder="1280"
          />
        </label>
        <label className="flex flex-col gap-1 text-xs text-muted-foreground">
          窗口高
          <input
            type="number"
            className="h-9 rounded-md border bg-background px-3 text-sm text-foreground"
            value={form.windowHeight}
            onChange={(event) =>
              setForm({ ...form, windowHeight: event.target.value })
            }
            placeholder="800"
          />
        </label>
        <label className="flex flex-col gap-1 text-xs text-muted-foreground">
          启动 URL
          <input
            className="h-9 rounded-md border bg-background px-3 text-sm text-foreground"
            value={form.startUrl}
            onChange={(event) =>
              setForm({ ...form, startUrl: event.target.value })
            }
            placeholder="https://example.com"
          />
        </label>
        <label className="flex flex-col gap-1 text-xs text-muted-foreground md:col-span-3">
          额外启动参数（每行一个，禁止覆盖受控参数）
          <textarea
            className="h-20 rounded-md border bg-background p-2 font-mono text-xs"
            value={form.extraArgs}
            onChange={(event) =>
              setForm({ ...form, extraArgs: event.target.value })
            }
            placeholder="--lang=zh-CN"
          />
        </label>
        <div className="flex items-center gap-2 md:col-span-3">
          <Button type="submit" disabled={save.isPending}>
            {form.id ? "保存修改" : "新建模板"}
          </Button>
          {form.id && (
            <Button
              type="button"
              variant="ghost"
              onClick={() => {
                setForm(EMPTY_FORM);
                setFormError(null);
              }}
            >
              取消编辑
            </Button>
          )}
          {formError && (
            <span className="text-xs text-destructive">{formError}</span>
          )}
        </div>
      </form>

      <div className="grid grid-cols-1 gap-3 rounded-lg border bg-card p-4 md:grid-cols-2">
        <div className="space-y-2 md:col-span-2">
          <div className="text-xs text-muted-foreground">
            模板实例化默认会话名称（留空则使用模板名称）
          </div>
          <input
            className="h-9 w-full max-w-sm rounded-md border bg-background px-3 text-sm"
            value={sessionName}
            onChange={(event) => setSessionName(event.target.value)}
            placeholder="例如：新会话"
          />
        </div>
        <div className="space-y-2 md:col-span-2">
          <div className="text-xs text-muted-foreground">
            导入模板 JSON（未知字段忽略；版本过新会拒绝）
          </div>
          <textarea
            className="h-24 w-full rounded-md border bg-background p-2 font-mono text-xs"
            value={importText}
            onChange={(event) => setImportText(event.target.value)}
            placeholder='{"schemaVersion":1,"name":"导入模板",...}'
          />
          <Button
            size="sm"
            disabled={!importText.trim() || importOne.isPending}
            onClick={() => importOne.mutate()}
          >
            导入模板
          </Button>
        </div>
      </div>

      {templates.isLoading && (
        <div className="text-sm text-muted-foreground">加载中…</div>
      )}
      {templates.error && (
        <div className="text-sm text-destructive">
          {errorMessage(templates.error)}
        </div>
      )}
      {templates.data && templates.data.length === 0 && (
        <div className="rounded-lg border border-dashed p-8 text-center text-sm text-muted-foreground">
          还没有模板。
        </div>
      )}
      <div className="space-y-3">
        {templates.data?.map((template) => (
          <div key={template.id} className="rounded-lg border bg-card p-4">
            <div className="flex items-start justify-between gap-4">
              <div className="min-w-0">
                <div className="text-sm font-semibold">{template.name}</div>
                {template.description && (
                  <div className="mt-1 text-xs text-muted-foreground">
                    {template.description}
                  </div>
                )}
                <div className="mt-2 flex flex-wrap gap-2 text-[11px] text-muted-foreground">
                  {template.launchConfig.windowWidth !== null &&
                    template.launchConfig.windowHeight !== null && (
                      <span>
                        {template.launchConfig.windowWidth}×
                        {template.launchConfig.windowHeight}
                      </span>
                    )}
                  {template.launchConfig.startUrl && (
                    <span className="truncate">
                      {template.launchConfig.startUrl}
                    </span>
                  )}
                  {template.launchConfig.extraArgs.length > 0 && (
                    <span className="font-mono">
                      {template.launchConfig.extraArgs.join(" ")}
                    </span>
                  )}
                  <span>schema v{template.schemaVersion}</span>
                </div>
                {template.tags.length > 0 && (
                  <div className="mt-2 flex flex-wrap gap-1">
                    {template.tags.map((tag) => (
                      <span
                        key={tag}
                        className="rounded border px-1.5 py-0.5 text-[11px] text-muted-foreground"
                      >
                        {tag}
                      </span>
                    ))}
                  </div>
                )}
              </div>
              <div className="flex shrink-0 flex-wrap justify-end gap-2">
                <Button
                  size="sm"
                  disabled={instantiate.isPending}
                  onClick={() => instantiate.mutate(template.id)}
                >
                  实例化会话
                </Button>
                <Button
                  size="sm"
                  variant="outline"
                  onClick={() => {
                    setForm(templateToForm(template));
                    setFormError(null);
                  }}
                >
                  编辑
                </Button>
                <Button
                  size="sm"
                  variant="ghost"
                  onClick={() => exportOne.mutate(template.id)}
                >
                  导出
                </Button>
                <Button
                  size="sm"
                  variant="destructive"
                  onClick={() => {
                    if (window.confirm(`确定删除模板「${template.name}」？`)) {
                      remove.mutate(template.id);
                    }
                  }}
                >
                  删除
                </Button>
              </div>
            </div>
          </div>
        ))}
      </div>
    </div>
  );
}

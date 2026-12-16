interface PagePlaceholderProps {
  title: string;
  description: string;
}

export function PagePlaceholder({ title, description }: PagePlaceholderProps) {
  return (
    <section className="space-y-4">
      <header className="space-y-1">
        <h1 className="text-xl font-semibold tracking-tight">{title}</h1>
        <p className="text-sm text-muted-foreground">{description}</p>
      </header>
      <div className="rounded-lg border border-dashed p-8 text-center text-sm text-muted-foreground">
        M0 工程骨架已就绪，功能将在后续里程碑接入应用服务。
      </div>
    </section>
  );
}

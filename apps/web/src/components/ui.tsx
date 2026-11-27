import type { ReactNode } from "react";

export function Card({
  title,
  icon,
  action,
  className = "",
  style,
  children,
}: {
  title?: ReactNode;
  icon?: ReactNode;
  action?: ReactNode;
  className?: string;
  style?: React.CSSProperties;
  children: ReactNode;
}) {
  return (
    <section
      className={`relative rounded-[28px] border border-line bg-card p-5 shadow-card sm:p-6 ${className}`}
      style={style}
    >
      {(title || action) && (
        <header className="mb-4 flex items-center justify-between gap-3">
          <h2 className="flex items-center gap-2 text-[13px] font-medium tracking-wide text-ink-2">
            {icon && <span className="text-ink-3 [&>svg]:size-4">{icon}</span>}
            {title}
          </h2>
          {action}
        </header>
      )}
      {children}
    </section>
  );
}

export function Dot({ color, pulse = false, className = "" }: { color: string; pulse?: boolean; className?: string }) {
  return (
    <span
      className={`relative inline-block size-2.5 shrink-0 rounded-full ${pulse ? "breathe" : ""} ${className}`}
      style={{ background: color, color }}
      aria-hidden
    />
  );
}

export function Chip({ children, className = "", title }: { children: ReactNode; className?: string; title?: string }) {
  return (
    <span
      title={title}
      className={`inline-flex items-center gap-1.5 rounded-full border border-line bg-muted px-2.5 py-1 text-xs text-ink-2 tabular-nums ${className}`}
    >
      {children}
    </span>
  );
}

export function Empty({ icon, children }: { icon?: ReactNode; children: ReactNode }) {
  return (
    <div className="flex h-full min-h-24 flex-col items-center justify-center gap-2 text-center text-sm text-ink-3">
      {icon && <span className="[&>svg]:size-5">{icon}</span>}
      {children}
    </div>
  );
}

export function Skeleton({ className = "" }: { className?: string }) {
  return <div className={`animate-pulse rounded-[28px] border border-line bg-card ${className}`} />;
}

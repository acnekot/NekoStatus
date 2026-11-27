import { ChevronLeft, ChevronRight, History } from "lucide-react";
import { useRef, useState } from "react";

import { compactDuration, hhmm } from "../lib/format";
import { KIND_COLOR, KIND_SHORT } from "../lib/kinds";
import type { HistoryResponse, HistorySlice } from "../lib/types";
import { Card, Empty } from "./ui";

const TICKS = [0, 3, 6, 9, 12, 15, 18, 21, 24];

interface Props {
  history: HistoryResponse | null;
  loading: boolean;
  date: string;
  today: string;
  offset: number;
  now: number;
  onDate: (delta: number | "today") => void;
}

export function Timeline({ history, loading, date, today, offset, now, onDate }: Props) {
  const isToday = date === today;
  const span = history ? history.day_end - history.day_start : 86_400_000;
  const pct = (t: number) => (history ? ((t - history.day_start) / span) * 100 : 0);
  const [hover, setHover] = useState<{ s: HistorySlice; x: number } | null>(null);
  const band = useRef<HTMLDivElement>(null);

  const legend = (history?.totals ?? []).filter((t) => t.kind !== "offline").slice(0, 8);

  return (
    <Card
      title={isToday ? "今日时间线" : date}
      icon={<History />}
      className="md:col-span-2 lg:col-span-4"
      action={
        <div className="flex items-center gap-1">
          {!isToday && (
            <button onClick={() => onDate("today")} className="rounded-lg px-2 py-1 text-xs text-ink-2 hover:bg-muted">
              今天
            </button>
          )}
          <NavButton label="前一天" onClick={() => onDate(-1)}>
            <ChevronLeft className="size-4" />
          </NavButton>
          <NavButton label="后一天" onClick={() => onDate(1)} disabled={isToday}>
            <ChevronRight className="size-4" />
          </NavButton>
        </div>
      }
    >
      {!history && loading ? (
        <div className="h-[92px] animate-pulse rounded-2xl bg-muted" />
      ) : !history || history.slices.length === 0 ? (
        <Empty icon={<History />}>这一天没有记录</Empty>
      ) : (
        <>
          <div className="relative">
            <div
              ref={band}
              className="relative h-11 overflow-hidden rounded-2xl bg-muted"
              onMouseLeave={() => setHover(null)}
            >
              {/* Hour gridlines */}
              {TICKS.slice(1, -1).map((h) => (
                <span key={h} className="absolute inset-y-0 w-px bg-line" style={{ left: `${(h / 24) * 100}%` }} />
              ))}
              {history.slices.map((s) =>
                s.kind === "offline" ? null : (
                  <span
                    key={s.start}
                    className="absolute inset-y-0 transition-opacity hover:opacity-80"
                    style={{
                      left: `${pct(s.start)}%`,
                      width: `max(2px, ${pct(s.end) - pct(s.start)}%)`,
                      background: KIND_COLOR[s.kind],
                    }}
                    onMouseEnter={(e) => {
                      const r = band.current?.getBoundingClientRect();
                      setHover({ s, x: r ? e.clientX - r.left : 0 });
                    }}
                    onMouseMove={(e) => {
                      const r = band.current?.getBoundingClientRect();
                      if (r) setHover({ s, x: e.clientX - r.left });
                    }}
                  >
                    <span className="sr-only">
                      {hhmm(s.start, offset)}–{hhmm(s.end, offset)} {s.label}
                    </span>
                  </span>
                ),
              )}
              {isToday && (
                <span
                  className="absolute inset-y-0 w-0.5 bg-ink"
                  style={{ left: `${Math.min(100, pct(now))}%` }}
                  title="现在"
                />
              )}
            </div>
            {hover && <Tooltip slice={hover.s} x={hover.x} width={band.current?.clientWidth ?? 0} offset={offset} />}
          </div>

          <div className="relative mt-2 h-4 font-mono text-[10px] text-ink-3 tabular-nums">
            {TICKS.map((h) => (
              <span
                key={h}
                className="absolute -translate-x-1/2 first:translate-x-0 last:-translate-x-full"
                style={{ left: `${(h / 24) * 100}%` }}
              >
                {String(h).padStart(2, "0")}
              </span>
            ))}
          </div>

          <ul className="mt-4 flex flex-wrap gap-x-4 gap-y-2">
            {legend.map((t) => (
              <li key={t.kind} className="flex items-center gap-1.5 text-xs text-ink-2">
                <span className="size-2.5 rounded-[4px]" style={{ background: KIND_COLOR[t.kind] }} />
                {KIND_SHORT[t.kind]}
                <span className="font-mono text-ink-3 tabular-nums">{compactDuration(t.ms)}</span>
              </li>
            ))}
          </ul>
        </>
      )}
    </Card>
  );
}

function NavButton({
  label,
  onClick,
  disabled,
  children,
}: {
  label: string;
  onClick: () => void;
  disabled?: boolean;
  children: React.ReactNode;
}) {
  return (
    <button
      aria-label={label}
      title={label}
      onClick={onClick}
      disabled={disabled}
      className="grid size-7 place-items-center rounded-lg text-ink-2 hover:bg-muted disabled:pointer-events-none disabled:opacity-30"
    >
      {children}
    </button>
  );
}

function Tooltip({ slice, x, width, offset }: { slice: HistorySlice; x: number; width: number; offset: number }) {
  const w = 200;
  const left = Math.max(0, Math.min(width - w, x - w / 2));
  return (
    <div
      className="pointer-events-none absolute bottom-full z-10 mb-2 rounded-xl border border-line bg-card px-3 py-2 text-xs shadow-lg"
      style={{ left, width: w }}
    >
      <p className="flex items-center gap-1.5 font-medium">
        <span>{slice.emoji}</span>
        <span className="truncate">{slice.detail ? `${KIND_SHORT[slice.kind]} · ${slice.detail}` : slice.label}</span>
      </p>
      <p className="mt-0.5 font-mono text-ink-3 tabular-nums">
        {hhmm(slice.start, offset)}–{hhmm(slice.end, offset)} · {compactDuration(slice.end - slice.start)}
      </p>
    </div>
  );
}

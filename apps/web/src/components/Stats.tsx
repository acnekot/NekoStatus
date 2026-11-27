import { AppWindow, Gauge } from "lucide-react";

import { compactDuration } from "../lib/format";
import { CATEGORY_COLOR, KIND_COLOR } from "../lib/kinds";
import type { ActivityKind, HistoryResponse } from "../lib/types";
import { Card, Empty } from "./ui";

export function TopApps({ history, label }: { history: HistoryResponse | null; label: string }) {
  const apps = history?.top_apps ?? [];
  const max = Math.max(1, ...apps.map((a) => a.seconds));
  return (
    <Card title={`${label}常用软件`} icon={<AppWindow />} className="md:col-span-2 lg:col-span-2">
      {apps.length === 0 ? (
        <Empty icon={<AppWindow />}>还没有统计数据</Empty>
      ) : (
        <ol className="flex flex-col gap-2.5">
          {apps.map((a, i) => (
            <li key={a.app} className="grid grid-cols-[1.25rem_minmax(0,7.5rem)_1fr_auto] items-center gap-3 text-sm">
              <span className="font-mono text-xs text-ink-3 tabular-nums">{i + 1}</span>
              <span className="truncate font-medium">{a.app}</span>
              <span className="h-2 overflow-hidden rounded-full bg-muted">
                <span
                  className="block h-full rounded-full"
                  style={{ width: `${(a.seconds / max) * 100}%`, background: CATEGORY_COLOR[a.category] }}
                />
              </span>
              <span className="w-14 text-right font-mono text-xs text-ink-2 tabular-nums">
                {compactDuration(a.seconds * 1000)}
              </span>
            </li>
          ))}
        </ol>
      )}
    </Card>
  );
}

const GROUPS: { label: string; kinds: ActivityKind[]; color: string }[] = [
  { label: "写代码", kinds: ["coding", "deep_flow"], color: KIND_COLOR.coding },
  { label: "刷手机", kinds: ["scrolling", "late_night_scrolling"], color: KIND_COLOR.scrolling },
  { label: "娱乐", kinds: ["gaming", "watching_video", "discord_voice", "listening_music"], color: KIND_COLOR.gaming },
  { label: "睡觉", kinds: ["sleeping"], color: KIND_COLOR.sleeping },
];

export function Summary({ history, wide, label }: { history: HistoryResponse | null; wide: boolean; label: string }) {
  const total = (kinds: ActivityKind[]) =>
    (history?.totals ?? []).filter((t) => kinds.includes(t.kind)).reduce((s, t) => s + t.ms, 0);
  const deepFlow = total(["deep_flow"]);
  return (
    <Card title={`${label}概览`} icon={<Gauge />} className={wide ? "md:col-span-2 lg:col-span-2" : "md:col-span-1"}>
      <dl className="grid grid-cols-2 gap-x-4 gap-y-5">
        {GROUPS.map((g) => (
          <div key={g.label}>
            <dt className="flex items-center gap-1.5 text-xs text-ink-3">
              <span className="size-2 rounded-full" style={{ background: g.color }} />
              {g.label}
            </dt>
            <dd className="mt-1 font-mono text-xl font-semibold tabular-nums">{compactDuration(total(g.kinds))}</dd>
          </div>
        ))}
      </dl>
      {deepFlow > 0 && (
        <p className="mt-5 rounded-xl bg-muted px-3 py-2 text-xs text-ink-2">
          🔥 其中深度心流 <span className="font-mono tabular-nums">{compactDuration(deepFlow)}</span>
        </p>
      )}
    </Card>
  );
}

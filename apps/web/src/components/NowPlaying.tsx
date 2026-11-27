import { Headphones, Music2, Speaker } from "lucide-react";

import { clock } from "../lib/format";
import type { InferredView } from "../lib/types";
import { Card, Empty } from "./ui";

function hue(s: string): number {
  let h = 0;
  for (const c of s) h = (h * 31 + c.charCodeAt(0)) % 360;
  return h;
}

export function NowPlaying({ view, now }: { view: InferredView; now: number }) {
  const np = view.now_playing;
  const device = np ? view.devices.find((d) => d.id === np.device_id) : undefined;
  const personal = device?.audio && (device.audio.output === "headphones" || device.audio.output === "bluetooth");

  return (
    <Card title="正在听" icon={<Music2 />} className="md:col-span-1 lg:col-span-2" action={np && <Equalizer playing={np.media.playing} />}>
      {!np ? (
        <Empty icon={<Music2 />}>现在很安静</Empty>
      ) : (
        <Track np={np} now={now} deviceName={device?.name} personal={!!personal} />
      )}
    </Card>
  );
}

function Track({
  np,
  now,
  deviceName,
  personal,
}: {
  np: NonNullable<InferredView["now_playing"]>;
  now: number;
  deviceName?: string;
  personal: boolean;
}) {
  const m = np.media;
  const h = hue(m.title + (m.artist ?? ""));
  const dur = m.duration_ms ?? 0;
  const elapsed = m.playing ? now - np.reported_at : 0;
  const pos = Math.min(dur || Infinity, Math.max(0, (m.position_ms ?? 0) + elapsed));
  const pct = dur ? (pos / dur) * 100 : 0;

  return (
    <div className="flex items-center gap-4">
      <div
        className="grid size-[72px] shrink-0 place-items-center rounded-2xl text-white/90 shadow-inner"
        style={{ background: `linear-gradient(135deg, hsl(${h} 70% 62%), hsl(${(h + 50) % 360} 65% 45%))` }}
        aria-hidden
      >
        <Music2 className="size-7" />
      </div>
      <div className="min-w-0 flex-1">
        <p className="truncate text-[17px] font-semibold leading-snug">{m.title}</p>
        <p className="truncate text-sm text-ink-2">
          {[m.artist, m.album].filter(Boolean).join(" · ") || "未知艺术家"}
        </p>
        <p className="mt-0.5 flex items-center gap-1.5 truncate text-xs text-ink-3">
          {personal ? <Headphones className="size-3.5" /> : <Speaker className="size-3.5" />}
          {[m.source, deviceName].filter(Boolean).join(" · ")}
        </p>
        {dur > 0 && (
          <div className="mt-3 flex items-center gap-2.5 font-mono text-[11px] text-ink-3 tabular-nums">
            <span className="w-9 text-right">{clock(pos)}</span>
            <div className="h-1 flex-1 overflow-hidden rounded-full bg-muted">
              <div className="h-full rounded-full bg-ink-2 transition-[width] duration-1000 ease-linear" style={{ width: `${pct}%` }} />
            </div>
            <span className="w-9">{clock(dur)}</span>
          </div>
        )}
      </div>
    </div>
  );
}

function Equalizer({ playing }: { playing: boolean }) {
  return (
    <span className={`eq flex h-4 items-end gap-[3px] ${playing ? "" : "paused"}`} aria-label={playing ? "播放中" : "已暂停"}>
      {[0, 1, 2, 3, 4].map((i) => (
        <span key={i} className="block h-full w-[3px] rounded-full bg-accent" />
      ))}
    </span>
  );
}

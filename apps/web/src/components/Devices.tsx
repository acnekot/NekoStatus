import {
  BatteryCharging,
  BatteryFull,
  BatteryLow,
  BatteryMedium,
  Laptop,
  Monitor,
  Radar,
  Smartphone,
} from "lucide-react";

import { ago } from "../lib/format";
import type { DeviceSnapshot, InferredView } from "../lib/types";
import { Card, Empty } from "./ui";

const REASON: Record<InferredView["primary_reason"], string> = {
  active_desktop: "电脑前",
  active_mobile: "在用手机",
  passive_desktop: "电脑在播放",
  media_playback: "后台播放",
  most_recent: "最近活跃",
  none: "",
};

export function Devices({ view, now }: { view: InferredView; now: number }) {
  const devices = [...view.devices].sort((a, b) => Number(b.primary) - Number(a.primary) || Number(b.online) - Number(a.online));
  const online = devices.filter((d) => d.online).length;
  return (
    <Card
      title="设备雷达"
      icon={<Radar />}
      className="md:col-span-1 lg:col-span-2"
      action={
        <span className="text-xs text-ink-3 tabular-nums">
          {online}/{devices.length} 在线{REASON[view.primary_reason] && ` · ${REASON[view.primary_reason]}`}
        </span>
      }
    >
      {devices.length === 0 ? (
        <Empty icon={<Radar />}>还没有设备上报</Empty>
      ) : (
        <ul className="-mx-2 flex flex-col gap-1">
          {devices.map((d) => (
            <DeviceRow key={d.id} d={d} now={now} />
          ))}
        </ul>
      )}
    </Card>
  );
}

function PlatformIcon({ d }: { d: DeviceSnapshot }) {
  if (d.platform === "android" || d.platform === "ios") return <Smartphone className="size-[18px]" />;
  if (d.platform === "macos" || d.platform === "windows") return <Laptop className="size-[18px]" />;
  return <Monitor className="size-[18px]" />;
}

function statusLine(d: DeviceSnapshot, now: number): string {
  if (!d.online) return d.last_seen > 0 ? `离线 · ${ago(d.last_seen, now)}` : "尚未连接";
  const playing = d.media?.playing ? " · 在放歌" : "";
  if (d.audio?.in_call) return "通话中";
  if (d.screen === "off") return `息屏${playing}`;
  if (d.screen === "locked") return `已锁屏${playing}`;
  const app = d.foreground
    ? d.foreground.title
      ? `${d.foreground.app_name} — ${d.foreground.title}`
      : d.foreground.app_name
    : "使用中";
  const idle = d.idle_secs >= 120 ? ` · 闲置 ${Math.floor(d.idle_secs / 60)} 分钟` : "";
  return app + idle;
}

function DeviceRow({ d, now }: { d: DeviceSnapshot; now: number }) {
  return (
    <li
      className={`flex items-center gap-3 rounded-2xl px-2 py-2 transition-colors ${
        d.primary ? "bg-muted" : ""
      } ${d.online ? "" : "opacity-55"}`}
    >
      <div
        className={`relative grid size-10 shrink-0 place-items-center rounded-xl ${
          d.primary ? "bg-accent text-white dark:text-[#1c1917]" : "bg-muted text-ink-2"
        }`}
      >
        <PlatformIcon d={d} />
        <span
          className="absolute -right-0.5 -bottom-0.5 size-3 rounded-full ring-[2.5px] ring-card"
          style={{ background: d.online ? "#22c55e" : "#a1a1aa" }}
        />
      </div>
      <div className="min-w-0 flex-1">
        <div className="flex items-center gap-2">
          <span className="truncate text-sm font-medium">{d.name}</span>
          {d.primary && (
            <span className="shrink-0 rounded-full bg-accent/12 px-1.5 py-px text-[10px] font-medium text-accent">主设备</span>
          )}
        </div>
        <p className="truncate text-xs text-ink-3">{statusLine(d, now)}</p>
      </div>
      {d.battery && <BatteryChip b={d.battery} />}
    </li>
  );
}

function BatteryChip({ b }: { b: NonNullable<DeviceSnapshot["battery"]> }) {
  const low = b.percent <= 20 && !b.charging;
  const Icon = b.charging ? BatteryCharging : b.percent > 70 ? BatteryFull : b.percent > 30 ? BatteryMedium : BatteryLow;
  const extra = [b.watts ? `${b.watts.toFixed(0)}W` : null, b.temperature_c ? `${b.temperature_c.toFixed(0)}°C` : null]
    .filter(Boolean)
    .join(" · ");
  return (
    <span
      className={`flex shrink-0 items-center gap-1 font-mono text-xs tabular-nums ${low ? "text-[#ef4444]" : b.charging ? "text-[#16a34a] dark:text-[#4ade80]" : "text-ink-2"}`}
      title={extra || undefined}
    >
      <Icon className="size-4" />
      {b.percent}%
    </span>
  );
}

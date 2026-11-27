import {
  BatteryCharging,
  BatteryFull,
  BatteryLow,
  BatteryMedium,
  ChevronDown,
  Gamepad2,
  Laptop,
  Lock,
  Monitor,
  Radar,
  Smartphone,
} from "lucide-react";
import { useState } from "react";

import { ago } from "../lib/format";
import { CATEGORY_COLOR } from "../lib/kinds";
import type { DeviceSnapshot, InferredView, OpenApp } from "../lib/types";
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

const isMobile = (d: DeviceSnapshot) => d.platform === "android" || d.platform === "ios";

function DeviceRow({ d, now }: { d: DeviceSnapshot; now: number }) {
  const [open, setOpen] = useState(false);
  const fgIsGame = d.online && d.screen === "on" && d.foreground?.category === "game";
  return (
    <li className={`rounded-2xl transition-colors ${d.primary || open ? "bg-muted" : ""} ${d.online ? "" : "opacity-55"}`}>
      <button
        type="button"
        onClick={() => setOpen((o) => !o)}
        aria-expanded={open}
        className="flex w-full items-center gap-3 rounded-2xl px-2 py-2 text-left hover:bg-muted/70"
      >
        <div
          className={`relative grid size-10 shrink-0 place-items-center rounded-xl ${
            d.primary ? "bg-accent text-white dark:text-[#1c1917]" : "bg-card text-ink-2"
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
            {fgIsGame && (
              <span className="flex shrink-0 items-center gap-0.5 rounded-full bg-[#f97316]/12 px-1.5 py-px text-[10px] font-medium text-[#ea580c]">
                <Gamepad2 className="size-3" /> 游戏中
              </span>
            )}
          </div>
          <p className="truncate text-xs text-ink-3">{statusLine(d, now)}</p>
        </div>
        {d.battery && <BatteryChip b={d.battery} />}
        <ChevronDown className={`size-4 shrink-0 text-ink-3 transition-transform ${open ? "rotate-180" : ""}`} />
      </button>
      {open && <DeviceDetail d={d} now={now} />}
    </li>
  );
}

const ZONE: Record<string, string> = { home: "在家", work: "在公司", away: "在外面" };
const OUTPUT: Record<string, string> = { speaker: "外放", headphones: "耳机", bluetooth: "蓝牙耳机" };

function DeviceDetail({ d, now }: { d: DeviceSnapshot; now: number }) {
  const apps = d.online ? (d.apps ?? []) : [];
  const facts = [
    d.online && d.screen === "on" && d.idle_secs > 0 ? `闲置 ${d.idle_secs < 60 ? d.idle_secs + " 秒" : Math.floor(d.idle_secs / 60) + " 分钟"}` : null,
    d.audio && d.audio.output !== "unknown" ? OUTPUT[d.audio.output] : null,
    d.battery?.watts ? `充电 ${d.battery.watts.toFixed(1)}W` : null,
    d.battery?.temperature_c ? `电池 ${d.battery.temperature_c.toFixed(0)}°C` : null,
    d.network ? ZONE[d.network] : null,
    d.load_avg != null ? `负载 ${d.load_avg.toFixed(2)}` : null,
    d.last_seen > 0 ? `上报于 ${ago(d.last_seen, now)}` : null,
  ].filter(Boolean);
  return (
    <div className="fade-up px-3 pt-1 pb-3">
      <p className="mb-1.5 text-[11px] font-medium tracking-wide text-ink-3">
        {isMobile(d) ? "最近使用" : "打开的窗口"}
        {apps.length > 0 && <span className="ml-1 tabular-nums">· {apps.length}</span>}
      </p>
      {apps.length === 0 ? (
        <p className="text-xs text-ink-3">{d.online ? "这台设备没有上报应用列表" : "设备离线"}</p>
      ) : (
        <ul className="flex flex-col">
          {apps.map((a, i) => (
            <AppItem key={`${a.app_id}-${i}`} a={a} />
          ))}
        </ul>
      )}
      {facts.length > 0 && <p className="mt-2.5 text-[11px] text-ink-3 tabular-nums">{facts.join(" · ")}</p>}
    </div>
  );
}

function AppItem({ a }: { a: OpenApp }) {
  const color = CATEGORY_COLOR[a.category ?? "other"] ?? CATEGORY_COLOR.other;
  return (
    <li className="flex items-center gap-2.5 rounded-lg py-1 text-[13px]">
      <span className="grid size-5 shrink-0 place-items-center">
        {a.private ? (
          <Lock className="size-3.5 text-ink-3" />
        ) : a.category === "game" ? (
          <Gamepad2 className="size-4" style={{ color }} />
        ) : (
          <span className="size-2 rounded-full" style={{ background: color }} />
        )}
      </span>
      <span className={`shrink-0 ${a.focused ? "font-semibold" : ""}`}>{a.private ? "处理私事中" : a.app_name}</span>
      {a.title && <span className="min-w-0 truncate text-xs text-ink-3">{a.title}</span>}
      {a.focused && (
        <span className="ml-auto shrink-0 rounded-full bg-[#22c55e]/12 px-1.5 py-px text-[10px] font-medium text-[#16a34a] dark:text-[#4ade80]">
          前台
        </span>
      )}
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

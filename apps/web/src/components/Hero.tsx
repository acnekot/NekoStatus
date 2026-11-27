import { Eye, Hand, KeyRound, Radio, WifiOff } from "lucide-react";
import { useEffect, useRef, useState } from "react";

import { ApiError } from "../lib/api";
import { clock, hhmm, offsetLabel } from "../lib/format";
import type { Connection } from "../lib/hooks";
import { KIND_COLOR, PRESENCE } from "../lib/kinds";
import type { InferredView, PokeEvent, Profile } from "../lib/types";
import { Card, Chip, Dot } from "./ui";

interface Props {
  view: InferredView;
  profile: Profile | null;
  viewers: number;
  connection: Connection;
  now: number;
  lastPoke: PokeEvent | null;
  onPoke: () => Promise<void>;
}

export function Hero({ view, profile, viewers, connection, now, lastPoke, onPoke }: Props) {
  const presence = PRESENCE[view.presence];
  const { activity } = view;
  const accent = KIND_COLOR[activity.kind] === "transparent" ? "#a1a1aa" : KIND_COLOR[activity.kind];
  const primary = view.devices.find((d) => d.primary);
  const offset = profile?.utc_offset_secs ?? 0;
  const friend = view.audience === "friend";
  // "深度心流中 · 已专注 52 分钟" → big title + smaller live subtitle.
  const [title, ...rest] = activity.label.split(" · ");
  const subtitle = rest.join(" · ");

  // Wiggle the emoji whenever someone pokes.
  const [wiggle, setWiggle] = useState(false);
  useEffect(() => {
    if (!lastPoke) return;
    setWiggle(true);
    const t = setTimeout(() => setWiggle(false), 650);
    return () => clearTimeout(t);
  }, [lastPoke]);

  return (
    <Card
      className="flex flex-col overflow-hidden md:col-span-2 lg:row-span-2"
      style={{
        backgroundImage: `radial-gradient(120% 70% at 100% 0%, color-mix(in srgb, ${accent} 13%, transparent), transparent 62%)`,
      }}
    >
      {/* Identity */}
      <div className="flex items-start justify-between gap-3">
        <div className="flex min-w-0 items-center gap-3">
          <Avatar profile={profile} />
          <div className="min-w-0">
            <p className="truncate text-base font-semibold">{profile?.name ?? "…"}</p>
            {profile?.bio && <p className="truncate text-sm text-ink-3">{profile.bio}</p>}
          </div>
        </div>
        <div className="flex shrink-0 flex-col items-end gap-1.5">
          <ConnectionChip connection={connection} />
          <Chip title="此刻正在看这个页面的人数">
            <Eye className="size-3.5" /> {viewers} 人围观
          </Chip>
        </div>
      </div>

      {/* Status */}
      <div className="my-auto py-10 sm:py-12" aria-live="polite">
        <div className="flex items-center gap-2.5 text-sm font-medium">
          <Dot color={presence.color} pulse={view.presence !== "offline"} />
          <span style={{ color: presence.color }}>{presence.label}</span>
          {friend && (
            <Chip className="ml-1 !py-0.5">
              <KeyRound className="size-3" /> 密友视角
            </Chip>
          )}
        </div>

        <div key={activity.kind + activity.label} className="fade-up mt-5 flex items-start gap-4">
          <span className={`select-none text-5xl leading-none sm:text-6xl ${wiggle ? "wiggle" : ""}`}>
            {activity.emoji}
          </span>
          <div className="min-w-0">
            <h1 className="text-[1.9rem] font-semibold leading-tight tracking-tight text-balance sm:text-[2.4rem]">
              {title}
            </h1>
            {subtitle && <p className="mt-1 text-lg font-medium text-ink-2 tabular-nums">{subtitle}</p>}
            {(activity.detail || activity.context) && (
              <p className="mt-2 flex flex-wrap items-center gap-x-2 text-[15px] text-ink-2">
                {activity.detail && <span className="font-medium">{activity.detail}</span>}
                {activity.detail && activity.context && <span className="text-ink-3">·</span>}
                {activity.context && <span className="min-w-0 truncate text-ink-3">{activity.context}</span>}
              </p>
            )}
            {view.underlying && (
              <p className="mt-3 inline-flex items-center gap-1.5 rounded-full bg-muted px-2.5 py-1 text-xs text-ink-2">
                实际：{view.underlying.emoji} {view.underlying.label}
                {view.underlying.detail ? ` · ${view.underlying.detail}` : ""}
              </p>
            )}
          </div>
        </div>
      </div>

      {/* Meta + poke */}
      <div className="flex flex-col gap-4 border-t border-line pt-4 sm:flex-row sm:items-end sm:justify-between">
        <dl className="grid grid-cols-3 gap-4 sm:gap-6">
          <Stat label="已持续" value={view.presence === "offline" && !view.since ? "—" : clock(now - view.since)} mono />
          <Stat label="主设备" value={primary?.name ?? "—"} />
          <Stat label="Ta 的时间" value={hhmm(now, offset)} suffix={offsetLabel(offset)} mono />
        </dl>
        <PokeButton pokeable={view.pokeable} presence={view.presence} onPoke={onPoke} />
      </div>
    </Card>
  );
}

function Stat({ label, value, suffix, mono = false }: { label: string; value: string; suffix?: string; mono?: boolean }) {
  return (
    <div className="min-w-0">
      <dt className="truncate text-[11px] text-ink-3">{label}</dt>
      <dd className={`mt-0.5 truncate text-[15px] font-medium tabular-nums ${mono ? "font-mono" : ""}`}>
        {value}
        {suffix && <span className="ml-1.5 font-sans text-[11px] font-normal text-ink-3">{suffix}</span>}
      </dd>
    </div>
  );
}

function Avatar({ profile }: { profile: Profile | null }) {
  if (profile?.avatar_url) {
    return <img src={profile.avatar_url} alt="" className="size-11 shrink-0 rounded-2xl object-cover" />;
  }
  return (
    <div className="grid size-11 shrink-0 place-items-center rounded-2xl bg-accent text-lg font-semibold text-white dark:text-[#1c1917]">
      {(profile?.name ?? "N").slice(0, 1).toUpperCase()}
    </div>
  );
}

function ConnectionChip({ connection }: { connection: Connection }) {
  if (connection === "demo") return <Chip className="!text-accent">演示模式</Chip>;
  if (connection === "live")
    return (
      <Chip>
        <Radio className="size-3.5 text-[#22c55e]" /> 实时
      </Chip>
    );
  return (
    <Chip className="!text-[#d97706]">
      <WifiOff className="size-3.5" /> {connection === "connecting" ? "连接中" : "重连中"}
    </Chip>
  );
}

type PokeState = { s: "idle" } | { s: "sending" } | { s: "done" } | { s: "wait"; secs: number } | { s: "error" };

function PokeButton({
  pokeable,
  presence,
  onPoke,
}: {
  pokeable: boolean;
  presence: InferredView["presence"];
  onPoke: () => Promise<void>;
}) {
  const [st, setSt] = useState<PokeState>({ s: "idle" });
  const timer = useRef<ReturnType<typeof setTimeout>>(undefined);
  useEffect(() => () => clearTimeout(timer.current), []);

  const reset = (ms: number) => {
    clearTimeout(timer.current);
    timer.current = setTimeout(() => setSt({ s: "idle" }), ms);
  };

  const click = async () => {
    setSt({ s: "sending" });
    try {
      await onPoke();
      setSt({ s: "done" });
      reset(2200);
    } catch (e) {
      if (e instanceof ApiError && e.status === 429) {
        const secs = Number(e.retryAfter ?? 10) || 10;
        setSt({ s: "wait", secs });
        reset(secs * 1000);
      } else {
        setSt({ s: "error" });
        reset(2500);
      }
    }
  };

  const disabled = !pokeable || st.s !== "idle";
  const reason = !pokeable ? (presence === "dnd" ? "勿扰中，晚点再戳" : "Ta 现在不在线") : undefined;
  const text =
    st.s === "sending" ? "戳…" :
    st.s === "done" ? "戳到了！" :
    st.s === "wait" ? `太快啦 · ${st.secs}s` :
    st.s === "error" ? "没戳到" :
    !pokeable ? (presence === "dnd" ? "勿扰中" : "不在线") : "戳一下";

  return (
    <button
      type="button"
      onClick={click}
      disabled={disabled}
      title={reason}
      className={`group inline-flex h-11 shrink-0 items-center justify-center gap-2 rounded-2xl px-5 text-sm font-medium transition
        ${pokeable && st.s === "idle"
          ? "bg-ink text-bg hover:-translate-y-px hover:shadow-lg active:translate-y-0 active:scale-[0.98]"
          : st.s === "done"
            ? "bg-[#22c55e] text-white"
            : "cursor-not-allowed bg-muted text-ink-3"}`}
    >
      <Hand className={`size-4 ${st.s === "done" ? "wiggle" : "transition group-hover:-rotate-12"}`} />
      {text}
    </button>
  );
}

import { HeadphoneOff, MessageCircle, MicOff, Volume2 } from "lucide-react";

import { humanDuration } from "../lib/format";
import type { DiscordPresence } from "../lib/types";
import { Card, Dot } from "./ui";

const STATUS = {
  online: { label: "在线", color: "#23a55a" },
  idle: { label: "闲置", color: "#f0b232" },
  dnd: { label: "请勿打扰", color: "#f23f43" },
  offline: { label: "离线", color: "#80848e" },
} as const;

const VERB = {
  playing: "正在玩",
  streaming: "直播",
  listening: "正在听",
  watching: "正在看",
  custom: "",
  competing: "比赛中",
} as const;

export function DiscordCard({ discord, now }: { discord: DiscordPresence; now: number }) {
  const s = STATUS[discord.status];
  const v = discord.voice;
  return (
    <Card
      title="Discord"
      icon={<MessageCircle />}
      className="md:col-span-1"
      action={
        <span className="flex items-center gap-1.5 text-xs text-ink-2">
          <Dot color={s.color} className="!size-2" /> {s.label}
        </span>
      }
    >
      <div className="flex flex-col gap-3">
        {v && (
          <div className="rounded-2xl bg-[#5865f2]/10 p-3 text-sm">
            <p className="flex items-center gap-2 font-medium text-[#5865f2] dark:text-[#949cf7]">
              <Volume2 className="size-4" /> 语音中
              {v.streaming && (
                <span className="rounded-md bg-[#f23f43] px-1.5 py-px text-[10px] font-semibold text-white">LIVE</span>
              )}
              <span className="ml-auto flex gap-1 text-ink-3">
                {v.self_mute && <MicOff className="size-3.5" aria-label="已静音" />}
                {v.self_deaf && <HeadphoneOff className="size-3.5" aria-label="已闭麦" />}
              </span>
            </p>
            <p className="mt-1 truncate text-xs text-ink-2">
              {v.channel ? `${v.guild ? v.guild + " · " : ""}#${v.channel}` : "某个语音频道"}
            </p>
          </div>
        )}
        {discord.activities.length === 0 && !v && <p className="text-sm text-ink-3">没有在做什么特别的事</p>}
        {discord.activities.slice(0, 3).map((a, i) => (
          <div key={i} className="min-w-0 text-sm">
            <p className="truncate">
              {VERB[a.kind] && <span className="text-ink-3">{VERB[a.kind]} </span>}
              <span className="font-medium">{a.kind === "custom" ? a.state ?? a.name : a.name}</span>
            </p>
            {(a.details || (a.kind !== "custom" && a.state)) && (
              <p className="truncate text-xs text-ink-3">{[a.details, a.kind !== "custom" ? a.state : null].filter(Boolean).join(" · ")}</p>
            )}
            {a.started_at && <p className="text-xs text-ink-3 tabular-nums">已 {humanDuration(now - a.started_at)}</p>}
          </div>
        ))}
      </div>
    </Card>
  );
}

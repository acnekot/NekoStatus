import type { ActivityKind, AppCategory, Presence } from "./types";

/** Timeline / accent color per activity kind. */
export const KIND_COLOR: Record<ActivityKind, string> = {
  coding: "#8b5cf6",
  deep_flow: "#6d28d9",
  researching: "#0ea5e9",
  watching_video: "#f43f5e",
  gaming: "#f97316",
  discord_voice: "#5865f2",
  in_call: "#10b981",
  scrolling: "#14b8a6",
  late_night_scrolling: "#0f766e",
  listening_music: "#ec4899",
  using_app: "#64748b",
  private: "#a1a1aa",
  idle: "#d6d3d1",
  away: "#fbbf24",
  sleeping: "#6366f1",
  offline: "transparent",
  stealth: "#71717a",
  focus: "#ef4444",
  custom: "#c026d3",
};

/** Short labels for legends (the server label may carry details). */
export const KIND_SHORT: Record<ActivityKind, string> = {
  coding: "写代码",
  deep_flow: "深度心流",
  researching: "查资料",
  watching_video: "看视频",
  gaming: "打游戏",
  discord_voice: "语音开黑",
  in_call: "通话",
  scrolling: "刷手机",
  late_night_scrolling: "熬夜刷手机",
  listening_music: "听歌",
  using_app: "用电脑",
  private: "私事",
  idle: "暂离",
  away: "外出",
  sleeping: "睡觉",
  offline: "离线",
  stealth: "隐身",
  focus: "专注",
  custom: "自定义",
};

export const PRESENCE: Record<Presence, { label: string; color: string }> = {
  online: { label: "在线", color: "#22c55e" },
  idle: { label: "闲置", color: "#f59e0b" },
  dnd: { label: "勿扰", color: "#ef4444" },
  offline: { label: "离线", color: "#a1a1aa" },
};

export const CATEGORY_COLOR: Record<AppCategory, string> = {
  coding: KIND_COLOR.coding,
  terminal: "#7c3aed",
  browser: KIND_COLOR.researching,
  video: KIND_COLOR.watching_video,
  music: KIND_COLOR.listening_music,
  game: KIND_COLOR.gaming,
  chat: "#5865f2",
  social: KIND_COLOR.scrolling,
  office: "#eab308",
  design: "#d946ef",
  reading: "#84cc16",
  system: "#94a3b8",
  private: KIND_COLOR.private,
  other: "#94a3b8",
};

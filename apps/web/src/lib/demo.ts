// `?demo=1`: a self-contained fake data source. No network.

import { localDate } from "./format";
import { KIND_SHORT } from "./kinds";
import type {
  Activity,
  ActivityKind,
  AppCategory,
  DeviceSnapshot,
  DiscordPresence,
  HistoryResponse,
  HistorySlice,
  InferredView,
  MediaInfo,
  PokeEvent,
  Profile,
} from "./types";

const OFFSET = 8 * 3600;
const MIN = 60_000;

const EMOJI: Record<ActivityKind, string> = {
  discord_voice: "🎧", in_call: "📞", gaming: "🎮", coding: "💻", deep_flow: "🔥",
  researching: "🔎", watching_video: "📺", scrolling: "📱", late_night_scrolling: "🦉",
  listening_music: "🎵", using_app: "🖥️", private: "🔒", idle: "☕", away: "🚶",
  sleeping: "💤", offline: "🌙", stealth: "🫥", focus: "🎯", custom: "💬",
};

const act = (kind: ActivityKind, label: string, detail?: string, context?: string): Activity => ({
  kind, label, emoji: EMOJI[kind], detail, context,
});

const SONGS: MediaInfo[] = [
  { title: "夜に駆ける", artist: "YOASOBI", album: "THE BOOK", source: "Spotify", playing: true, duration_ms: 261_000 },
  { title: "晴天", artist: "周杰伦", album: "叶惠美", source: "Apple Music", playing: true, duration_ms: 269_000 },
  { title: "Lemon", artist: "米津玄師", album: "STRAY SHEEP", source: "网易云音乐", playing: true, duration_ms: 255_000 },
];

function mac(now: number, patch: Partial<DeviceSnapshot> = {}): DeviceSnapshot {
  return {
    id: "mac", name: "MacBook Pro", platform: "macos", last_seen: now - 4_000, online: true, primary: false,
    screen: "on", idle_secs: 2, battery: { percent: 82, charging: true, watts: 35.2 }, ...patch,
  };
}
function linux(now: number, patch: Partial<DeviceSnapshot> = {}): DeviceSnapshot {
  return {
    id: "linux", name: "Arch Desktop", platform: "linux", last_seen: now - 9_000, online: true, primary: false,
    screen: "off", idle_secs: 1800, load_avg: 0.4, ...patch,
  };
}
function phone(now: number, patch: Partial<DeviceSnapshot> = {}): DeviceSnapshot {
  return {
    id: "phone", name: "Pixel 9", platform: "android", last_seen: now - 12_000, online: true, primary: false,
    screen: "off", idle_secs: 600, battery: { percent: 64, charging: false, temperature_c: 31.5 }, network: "home", ...patch,
  };
}

function media(i: number, startedAt: number, now: number): MediaInfo {
  const s = SONGS[i % SONGS.length];
  return { ...s, position_ms: (now - startedAt) % (s.duration_ms ?? 200_000) };
}

interface Scene {
  presence: InferredView["presence"];
  activity: Activity;
  sinceMin: number;
  devices: DeviceSnapshot[];
  primary: string | null;
  reason: InferredView["primary_reason"];
  playing?: { device: string; song: number };
  discord?: DiscordPresence | null;
  manual?: InferredView["manual"];
  underlying?: Activity;
  pokeable?: boolean;
}

function scenes(now: number, t0: number): Scene[] {
  const discordIdle: DiscordPresence = {
    status: "online", updated_at: now,
    activities: [{ kind: "listening", name: "Spotify", details: "夜に駆ける", state: "YOASOBI" }],
  };
  return [
    {
      presence: "online",
      activity: act("deep_flow", "深度心流中 · 已专注 52 分钟", "VS Code", "engine.rs — nekostatus"),
      sinceMin: 52,
      devices: [
        mac(now, {
          foreground: { app_id: "com.microsoft.VSCode", app_name: "VS Code", title: "engine.rs — nekostatus", category: "coding" },
          audio: { output: "headphones", in_call: false },
          apps: [
            { app_id: "com.microsoft.VSCode", app_name: "VS Code", title: "engine.rs — nekostatus", category: "coding", focused: true },
            { app_id: "com.mitchellh.ghostty", app_name: "Ghostty", category: "terminal" },
            { app_id: "com.google.Chrome", app_name: "Chrome", category: "browser" },
            { app_id: "com.spotify.client", app_name: "Spotify", category: "music" },
            { app_id: "private", app_name: "私事", category: "private", private: true },
          ],
        }),
        linux(now),
        phone(now, {
          apps: [
            { app_id: "com.xingin.xhs", app_name: "小红书", category: "social" },
            { app_id: "com.miHoYo.Yuanshen", app_name: "原神", category: "game" },
            { app_id: "tv.danmaku.bili", app_name: "哔哩哔哩", category: "video" },
          ],
        }),
      ],
      primary: "mac", reason: "active_desktop", playing: { device: "mac", song: 0 }, discord: discordIdle,
    },
    {
      presence: "online",
      activity: act("discord_voice", "边玩 ELDEN RING 边语音开黑", "ELDEN RING", "猫猫开黑群 · #语音大厅"),
      sinceMin: 38,
      devices: [
        mac(now, { screen: "locked", idle_secs: 2400 }),
        linux(now, {
          screen: "on", idle_secs: 0, load_avg: 5.8,
          foreground: { app_id: "steam_app_1245620", app_name: "ELDEN RING", category: "game" },
          apps: [
            { app_id: "steam_app_1245620", app_name: "ELDEN RING", category: "game", focused: true },
            { app_id: "discord", app_name: "Discord", category: "chat" },
            { app_id: "steam", app_name: "Steam", category: "other" },
          ],
        }),
        phone(now),
      ],
      primary: "linux", reason: "active_desktop",
      discord: {
        status: "online", updated_at: now,
        activities: [{ kind: "playing", name: "ELDEN RING", started_at: now - 38 * MIN }],
        voice: { channel: "语音大厅", guild: "猫猫开黑群", self_mute: false, self_deaf: false, streaming: true },
      },
    },
    {
      presence: "online",
      activity: act("late_night_scrolling", "熬夜刷手机中", "小红书"),
      sinceMin: 23,
      devices: [
        mac(now, { screen: "locked", idle_secs: 5400, battery: { percent: 100, charging: true } }),
        linux(now, { online: false, last_seen: now - 3 * 3600_000 }),
        phone(now, { screen: "on", idle_secs: 1, last_seen: now - 2_000, foreground: { app_id: "com.xingin.xhs", app_name: "小红书", category: "social" }, battery: { percent: 23, charging: false, temperature_c: 36.1 } }),
      ],
      primary: "phone", reason: "active_mobile", discord: { status: "idle", activities: [], updated_at: now },
    },
    {
      presence: "online",
      activity: act("listening_music", "戴着耳机听歌", "网易云音乐"),
      sinceMin: 17,
      devices: [
        mac(now, { screen: "locked", idle_secs: 1200 }),
        linux(now),
        phone(now, { network: "away", audio: { output: "bluetooth", in_call: false }, last_seen: now - 6_000 }),
      ],
      primary: "phone", reason: "media_playback", playing: { device: "phone", song: 2 }, discord: null,
    },
    {
      presence: "online",
      activity: act("watching_video", "在看视频", "Firefox", "【4K】猫猫合集 第 37 期_哔哩哔哩_bilibili"),
      sinceMin: 11,
      devices: [
        mac(now, { screen: "off", idle_secs: 3000 }),
        linux(now, { screen: "on", idle_secs: 640, foreground: { app_id: "firefox", app_name: "Firefox", title: "【4K】猫猫合集 第 37 期_哔哩哔哩_bilibili", category: "browser" } }),
        phone(now),
      ],
      primary: "linux", reason: "passive_desktop", discord: discordIdle,
    },
    {
      presence: "dnd",
      activity: act("focus", "赶 deadline 中，晚点回"),
      sinceMin: 30,
      underlying: act("coding", "正在写代码", "Zed", "server.rs — nekostatus"),
      manual: { mode: "focus", text: "赶 deadline 中，晚点回", set_at: t0 - 30 * MIN },
      devices: [
        mac(now, { foreground: { app_id: "dev.zed.Zed", app_name: "Zed", title: "server.rs — nekostatus", category: "coding" } }),
        linux(now),
        phone(now, { screen: "off" }),
      ],
      primary: "mac", reason: "active_desktop", pokeable: false, discord: { status: "dnd", activities: [], updated_at: now },
    },
  ];
}

// ---------------------------------------------------------------------------

/** A plausible day template: [start minute, kind, detail?]. */
const DAY: [number, ActivityKind, string?][] = [
  [0, "late_night_scrolling", "小红书"], [62, "sleeping"], [8 * 60 + 5, "scrolling", "微博"],
  [8 * 60 + 25, "away"], [9 * 60 + 10, "coding", "VS Code"], [10 * 60, "deep_flow", "VS Code"],
  [11 * 60 + 35, "researching", "Chrome"], [12 * 60, "away"], [13 * 60 + 5, "scrolling", "小红书"],
  [13 * 60 + 30, "coding", "Zed"], [14 * 60 + 10, "in_call"], [14 * 60 + 40, "deep_flow", "Zed"],
  [16 * 60 + 20, "private"], [16 * 60 + 30, "researching", "Firefox"], [17 * 60 + 15, "listening_music", "Spotify"],
  [18 * 60, "away"], [19 * 60 + 10, "watching_video", "哔哩哔哩"], [20 * 60, "discord_voice", "ELDEN RING"],
  [22 * 60 + 15, "using_app", "Figma"], [23 * 60, "late_night_scrolling", "小红书"],
];

function history(date: string | undefined, now: number): HistoryResponse {
  const today = localDate(now, OFFSET);
  const d = date ?? today;
  const [y, m, dd] = d.split("-").map(Number);
  const dayStart = Date.UTC(y, m - 1, dd) - OFFSET * 1000;
  const dayEnd = dayStart + 86_400_000;
  const limit = Math.min(dayEnd, now);
  // Small per-day jitter so other days look different.
  const seed = (y * 372 + m * 31 + dd) % 17;
  const slices: HistorySlice[] = [];
  DAY.forEach(([min, kind, detail], i) => {
    const start = dayStart + (min + (i ? (seed * (i % 3)) % 20 : 0)) * MIN;
    const nextMin = DAY[i + 1]?.[0];
    const end = nextMin === undefined ? dayEnd : dayStart + (nextMin + (seed * ((i + 1) % 3)) % 20) * MIN;
    const s = Math.max(start, dayStart);
    const e = Math.min(end, limit);
    if (e > s) slices.push({ start: s, end: e, kind, label: KIND_SHORT[kind], emoji: EMOJI[kind], detail });
  });
  const totals = new Map<ActivityKind, number>();
  for (const s of slices) totals.set(s.kind, (totals.get(s.kind) ?? 0) + s.end - s.start);
  const frac = Math.min(1, (limit - dayStart) / 86_400_000);
  const apps: [string, AppCategory, number][] = [
    ["VS Code", "coding", 11_400], ["Zed", "coding", 7_900], ["Chrome", "browser", 5_200],
    ["小红书", "social", 4_300], ["ELDEN RING", "game", 3_800], ["哔哩哔哩", "video", 2_900],
    ["Figma", "design", 1_600], ["Ghostty", "terminal", 1_300],
  ];
  return {
    date: d, day_start: dayStart, day_end: dayEnd, slices,
    totals: [...totals].map(([kind, ms]) => ({ kind, ms })).sort((a, b) => b.ms - a.ms),
    top_apps: apps.map(([app, category, s]) => ({ app, category, seconds: Math.round(s * frac) })),
  };
}

export interface DemoHandlers {
  onState: (v: InferredView) => void;
  onViewers: (n: number) => void;
  onPoke: (p: PokeEvent) => void;
}

export function createDemo(h: DemoHandlers) {
  const profile: Profile = {
    name: "Neko",
    bio: "写代码的猫 · 这是演示数据",
    links: [{ label: "GitHub", url: "https://github.com/" }],
    utc_offset_secs: OFFSET,
    friend: true,
  };
  const t0 = Date.now();
  let index = 0;
  let viewers = 3;

  const emit = () => {
    const now = Date.now();
    const list = scenes(now, t0);
    const s = list[index % list.length];
    const devices = s.devices.map((d) => ({ ...d, primary: d.id === s.primary }));
    const songStart = t0 - 40_000;
    const view: InferredView = {
      audience: "friend",
      presence: s.presence,
      activity: s.activity,
      since: now - s.sinceMin * MIN,
      underlying: s.underlying,
      primary_device: s.primary,
      primary_reason: s.reason,
      devices: devices.map((d) =>
        s.playing && d.id === s.playing.device ? { ...d, media: media(s.playing.song, songStart, now) } : d,
      ),
      now_playing: s.playing
        ? { device_id: s.playing.device, media: media(s.playing.song, songStart, now), reported_at: now }
        : null,
      discord: s.discord ?? null,
      manual: s.manual ?? null,
      pokeable: s.pokeable ?? true,
      updated_at: now,
    };
    h.onState(view);
  };

  emit();
  h.onViewers(viewers);
  const sceneTimer = setInterval(() => {
    index += 1;
    emit();
  }, 8000);
  const viewerTimer = setInterval(() => {
    viewers = Math.max(1, Math.min(12, viewers + Math.round(Math.random() * 2 - 1)));
    h.onViewers(viewers);
  }, 5000);
  const pokeTimer = setInterval(() => h.onPoke({ at: Date.now(), from: "路过的猫" }), 27_000);

  return {
    profile,
    stop: () => {
      clearInterval(sceneTimer);
      clearInterval(viewerTimer);
      clearInterval(pokeTimer);
    },
    poke: async (from?: string) => {
      h.onPoke({ at: Date.now(), from: from ?? "你" });
    },
    history: (date?: string) => history(date, Date.now()),
  };
}

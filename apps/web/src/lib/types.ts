// Mirrors crates/protocol. Keep in sync with the Rust DTOs.

export type UnixMillis = number;

export type Platform = "macos" | "linux" | "windows" | "android" | "ios" | "other";
export type ScreenState = "on" | "locked" | "off";
export type AudioOutput = "speaker" | "headphones" | "bluetooth" | "unknown";
export type NetworkZone = "home" | "work" | "away" | "unknown";
export type Presence = "online" | "idle" | "dnd" | "offline";
export type Audience = "public" | "friend";

export type AppCategory =
  | "coding" | "terminal" | "browser" | "video" | "music" | "game" | "chat"
  | "social" | "office" | "design" | "reading" | "system" | "private" | "other";

export type ActivityKind =
  | "discord_voice" | "in_call" | "gaming" | "coding" | "deep_flow" | "researching"
  | "watching_video" | "scrolling" | "late_night_scrolling" | "listening_music"
  | "using_app" | "private" | "idle" | "away" | "sleeping" | "offline"
  | "stealth" | "focus" | "custom";

export type PrimaryReason =
  | "active_desktop" | "active_mobile" | "passive_desktop" | "media_playback" | "most_recent" | "none";

export interface ForegroundApp {
  app_id: string;
  app_name: string;
  title?: string;
  category?: AppCategory;
  private?: boolean;
}

export interface Battery {
  percent: number;
  charging: boolean;
  watts?: number;
  temperature_c?: number;
}

export interface MediaInfo {
  title: string;
  artist?: string;
  album?: string;
  source?: string;
  playing: boolean;
  position_ms?: number;
  duration_ms?: number;
}

export interface DeviceSnapshot {
  id: string;
  name: string;
  platform: Platform;
  last_seen: UnixMillis;
  online: boolean;
  primary: boolean;
  foreground?: ForegroundApp;
  screen: ScreenState;
  idle_secs: number;
  battery?: Battery;
  media?: MediaInfo;
  audio?: { output: AudioOutput; in_call: boolean };
  network?: NetworkZone;
  load_avg?: number;
  /** Open taskbar windows (desktop) / recent tasks (phone). */
  apps?: OpenApp[];
}

export interface OpenApp extends ForegroundApp {
  focused?: boolean;
}

export interface Activity {
  kind: ActivityKind;
  label: string;
  emoji: string;
  detail?: string;
  context?: string;
}

export type DiscordStatus = "online" | "idle" | "dnd" | "offline";

export interface DiscordPresence {
  status: DiscordStatus;
  activities: {
    kind: "playing" | "streaming" | "listening" | "watching" | "custom" | "competing";
    name: string;
    details?: string;
    state?: string;
    started_at?: UnixMillis;
  }[];
  voice?: { channel?: string; guild?: string; self_mute: boolean; self_deaf: boolean; streaming: boolean };
  updated_at: UnixMillis;
}

export interface ManualOverride {
  mode: "auto" | "stealth" | "focus" | "custom";
  text?: string;
  emoji?: string;
  expires_at?: UnixMillis;
  set_at: UnixMillis;
}

export interface InferredView {
  audience: Audience;
  presence: Presence;
  activity: Activity;
  since: UnixMillis;
  underlying?: Activity;
  primary_device: string | null;
  primary_reason: PrimaryReason;
  devices: DeviceSnapshot[];
  now_playing: { device_id: string; media: MediaInfo; reported_at: UnixMillis } | null;
  discord: DiscordPresence | null;
  manual: ManualOverride | null;
  pokeable: boolean;
  updated_at: UnixMillis;
}

export interface HistorySlice {
  start: UnixMillis;
  end: UnixMillis;
  kind: ActivityKind;
  label: string;
  emoji: string;
  detail?: string;
}

export interface HistoryResponse {
  date: string;
  day_start: UnixMillis;
  day_end: UnixMillis;
  slices: HistorySlice[];
  totals: { kind: ActivityKind; ms: number }[];
  top_apps: { app: string; category: AppCategory; seconds: number }[];
}

export interface Profile {
  name: string;
  bio: string;
  avatar_url?: string;
  links: { label: string; url: string }[];
  utc_offset_secs: number;
  friend: boolean;
}

export interface PokeEvent {
  at: UnixMillis;
  from?: string;
}

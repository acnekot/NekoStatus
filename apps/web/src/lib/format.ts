const pad = (n: number) => String(n).padStart(2, "0");

/** 3725000 → "1:02:05", 65000 → "1:05" */
export function clock(ms: number): string {
  const s = Math.max(0, Math.floor(ms / 1000));
  const h = Math.floor(s / 3600);
  const m = Math.floor((s % 3600) / 60);
  const sec = s % 60;
  return h > 0 ? `${h}:${pad(m)}:${pad(sec)}` : `${m}:${pad(sec)}`;
}

/** 7_380_000 → "2 小时 3 分", 45_000 → "不到 1 分钟" */
export function humanDuration(ms: number): string {
  const min = Math.floor(ms / 60_000);
  if (min < 1) return "不到 1 分钟";
  const h = Math.floor(min / 60);
  const m = min % 60;
  if (h === 0) return `${m} 分钟`;
  return m === 0 ? `${h} 小时` : `${h} 小时 ${m} 分`;
}

/** Compact: "2h 03m", "47m", "<1m" */
export function compactDuration(ms: number): string {
  if (ms <= 0) return "0m";
  const min = Math.floor(ms / 60_000);
  if (min < 1) return "<1m";
  const h = Math.floor(min / 60);
  return h > 0 ? `${h}h ${pad(min % 60)}m` : `${min}m`;
}

export function ago(ts: number, now: number): string {
  const s = Math.max(0, Math.floor((now - ts) / 1000));
  if (s < 60) return "刚刚";
  const m = Math.floor(s / 60);
  if (m < 60) return `${m} 分钟前`;
  const h = Math.floor(m / 60);
  if (h < 24) return `${h} 小时前`;
  return `${Math.floor(h / 24)} 天前`;
}

/** Wall-clock HH:MM for an instant at a fixed UTC offset. */
export function hhmm(ts: number, offsetSecs: number): string {
  const d = new Date(ts + offsetSecs * 1000);
  return `${pad(d.getUTCHours())}:${pad(d.getUTCMinutes())}`;
}

/** YYYY-MM-DD of an instant at a fixed UTC offset. */
export function localDate(ts: number, offsetSecs: number): string {
  const d = new Date(ts + offsetSecs * 1000);
  return `${d.getUTCFullYear()}-${pad(d.getUTCMonth() + 1)}-${pad(d.getUTCDate())}`;
}

export function shiftDate(date: string, days: number): string {
  const [y, m, d] = date.split("-").map(Number);
  const t = Date.UTC(y, m - 1, d) + days * 86_400_000;
  return localDate(t, 0);
}

export function offsetLabel(offsetSecs: number): string {
  const sign = offsetSecs >= 0 ? "+" : "−";
  const a = Math.abs(offsetSecs);
  const h = Math.floor(a / 3600);
  const m = Math.floor((a % 3600) / 60);
  return `UTC${sign}${h}${m ? ":" + pad(m) : ""}`;
}

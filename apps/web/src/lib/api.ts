import type { HistoryResponse, InferredView, Profile } from "./types";

const params = new URLSearchParams(window.location.search);
export const friendKey = params.get("key") ?? undefined;
export const isDemo = params.get("demo") === "1";

export function withKey(path: string, extra: Record<string, string> = {}): string {
  const q = new URLSearchParams(extra);
  if (friendKey) q.set("key", friendKey);
  const s = q.toString();
  return s ? `${path}?${s}` : path;
}

async function json<T>(res: Response): Promise<T> {
  if (!res.ok) {
    let msg = res.statusText;
    try {
      msg = (await res.json()).error ?? msg;
    } catch {
      /* not json */
    }
    throw new ApiError(res.status, msg, res.headers.get("retry-after"));
  }
  return res.json() as Promise<T>;
}

export class ApiError extends Error {
  constructor(
    public status: number,
    message: string,
    public retryAfter: string | null,
  ) {
    super(message);
  }
}

export const api = {
  profile: () => fetch(withKey("/api/v1/profile")).then(json<Profile>),
  state: () => fetch(withKey("/api/v1/state")).then(json<InferredView>),
  history: (date?: string) =>
    fetch(withKey("/api/v1/history", date ? { date } : {})).then(json<HistoryResponse>),
  poke: (from?: string) =>
    fetch("/api/v1/poke", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify(from ? { from } : {}),
    }).then(json<{ ok: boolean }>),
  streamUrl: () => withKey("/api/v1/stream"),
};

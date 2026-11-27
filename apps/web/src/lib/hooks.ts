import { useCallback, useEffect, useRef, useState } from "react";

import { api } from "./api";
import { createDemo } from "./demo";
import type { HistoryResponse, InferredView, PokeEvent, Profile } from "./types";

/** Re-render every `ms` milliseconds; returns the current time. */
export function useNow(ms = 1000): number {
  const [now, setNow] = useState(() => Date.now());
  useEffect(() => {
    const id = setInterval(() => setNow(Date.now()), ms);
    return () => clearInterval(id);
  }, [ms]);
  return now;
}

export type Connection = "connecting" | "live" | "reconnecting" | "demo";

export interface LiveData {
  profile: Profile | null;
  view: InferredView | null;
  viewers: number;
  connection: Connection;
  lastPoke: PokeEvent | null;
  /** Server-vs-browser clock skew (server - local), for live timers. */
  skew: number;
  poke: (from?: string) => Promise<void>;
  loadHistory: (date?: string) => Promise<HistoryResponse>;
}

/** Live state via SSE (or the local demo generator). */
export function useLive(demo: boolean): LiveData {
  const [profile, setProfile] = useState<Profile | null>(null);
  const [view, setView] = useState<InferredView | null>(null);
  const [viewers, setViewers] = useState(0);
  const [connection, setConnection] = useState<Connection>(demo ? "demo" : "connecting");
  const [lastPoke, setLastPoke] = useState<PokeEvent | null>(null);
  const [skew, setSkew] = useState(0);
  const demoRef = useRef<ReturnType<typeof createDemo> | null>(null);

  useEffect(() => {
    if (demo) {
      const d = createDemo({
        onState: setView,
        onViewers: setViewers,
        onPoke: setLastPoke,
      });
      demoRef.current = d;
      setProfile(d.profile);
      return d.stop;
    }

    let cancelled = false;
    api.profile().then((p) => !cancelled && setProfile(p)).catch(() => {});
    const es = new EventSource(api.streamUrl());
    es.addEventListener("open", () => setConnection("live"));
    es.addEventListener("error", () => setConnection("reconnecting"));
    es.addEventListener("state", (e) => {
      const v = JSON.parse((e as MessageEvent).data).data as InferredView;
      setSkew(v.updated_at - Date.now());
      setView(v);
      setConnection("live");
    });
    es.addEventListener("viewers", (e) => {
      setViewers(JSON.parse((e as MessageEvent).data).data.count);
    });
    es.addEventListener("poke", (e) => {
      setLastPoke(JSON.parse((e as MessageEvent).data).data as PokeEvent);
    });
    return () => {
      cancelled = true;
      es.close();
    };
  }, [demo]);

  const poke = useCallback(
    async (from?: string) => {
      if (demoRef.current) return demoRef.current.poke(from);
      await api.poke(from);
    },
    [],
  );

  const loadHistory = useCallback(
    (date?: string) => (demoRef.current ? Promise.resolve(demoRef.current.history(date)) : api.history(date)),
    [],
  );

  return { profile, view, viewers, connection, lastPoke, skew, poke, loadHistory };
}

/** Respect the user's reduced-motion setting. */
export function usePrefersReducedMotion(): boolean {
  const [reduced, setReduced] = useState(
    () => window.matchMedia?.("(prefers-reduced-motion: reduce)").matches ?? false,
  );
  useEffect(() => {
    const mq = window.matchMedia?.("(prefers-reduced-motion: reduce)");
    if (!mq) return;
    const fn = () => setReduced(mq.matches);
    mq.addEventListener("change", fn);
    return () => mq.removeEventListener("change", fn);
  }, []);
  return reduced;
}

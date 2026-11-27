import { useCallback, useEffect, useState } from "react";

import { Footer, Header, PokeToast } from "./components/Chrome";
import { Devices } from "./components/Devices";
import { DiscordCard } from "./components/Discord";
import { Hero } from "./components/Hero";
import { NowPlaying } from "./components/NowPlaying";
import { Summary, TopApps } from "./components/Stats";
import { Timeline } from "./components/Timeline";
import { Skeleton } from "./components/ui";
import { isDemo } from "./lib/api";
import { localDate, shiftDate } from "./lib/format";
import { useLive, useNow } from "./lib/hooks";
import type { HistoryResponse } from "./lib/types";

export default function App() {
  const live = useLive(isDemo);
  const { view, profile } = live;
  const now = useNow(1000) + live.skew;
  const offset = profile?.utc_offset_secs ?? 0;
  const today = localDate(now, offset);

  // History for the selected day; refreshed when the activity changes and
  // every 2 minutes while looking at today.
  const [date, setDate] = useState<string | null>(null);
  const shownDate = date ?? today;
  const [history, setHistory] = useState<HistoryResponse | null>(null);
  const [loading, setLoading] = useState(false);
  const activityKey = view ? `${view.activity.kind}|${view.activity.detail ?? ""}` : "";
  const [tick, setTick] = useState(0);

  useEffect(() => {
    if (date !== null) return;
    const id = setInterval(() => setTick((t) => t + 1), 120_000);
    return () => clearInterval(id);
  }, [date]);

  useEffect(() => {
    if (!profile) return;
    let cancelled = false;
    setLoading(true);
    live
      .loadHistory(date ?? undefined)
      .then((h) => !cancelled && setHistory(h))
      .catch(() => !cancelled && setHistory(null))
      .finally(() => !cancelled && setLoading(false));
    return () => {
      cancelled = true;
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [profile, date, activityKey, tick, live.loadHistory]);

  const onDate = useCallback(
    (delta: number | "today") => {
      if (delta === "today") return setDate(null);
      const next = shiftDate(shownDate, delta);
      setDate(next >= today ? null : next);
    },
    [shownDate, today],
  );

  useEffect(() => {
    if (!view || !profile) return;
    document.title = `${view.activity.emoji} ${profile.name} · ${view.activity.label}`;
  }, [view, profile]);

  const dayLabel = date === null ? "今日" : "当日";

  return (
    <div className="mx-auto max-w-[1120px] px-4 pb-4 sm:px-6">
      <Header profile={profile} />
      <PokeToast poke={live.lastPoke} name={profile?.name ?? "Ta"} />

      {!view ? (
        <div className="grid grid-cols-1 gap-3 sm:gap-4 md:grid-cols-2 lg:grid-cols-4">
          <Skeleton className="h-[420px] md:col-span-2 lg:row-span-2" />
          <Skeleton className="h-[200px] lg:col-span-2" />
          <Skeleton className="h-[200px] lg:col-span-2" />
          <Skeleton className="h-[180px] md:col-span-2 lg:col-span-4" />
        </div>
      ) : (
        <main className="grid grid-cols-1 gap-3 sm:gap-4 md:grid-cols-2 lg:grid-cols-4">
          <Hero
            view={view}
            profile={profile}
            viewers={live.viewers}
            connection={live.connection}
            now={now}
            lastPoke={live.lastPoke}
            onPoke={() => live.poke()}
          />
          <NowPlaying view={view} now={now} />
          <Devices view={view} now={now} />
          <Timeline
            history={history}
            loading={loading}
            date={shownDate}
            today={today}
            offset={offset}
            now={now}
            onDate={onDate}
          />
          <TopApps history={history} label={dayLabel} />
          <Summary history={history} wide={!view.discord} label={dayLabel} />
          {view.discord && <DiscordCard discord={view.discord} now={now} />}
        </main>
      )}

      <Footer demo={isDemo} />
    </div>
  );
}

import { Check, Copy } from "lucide-react";
import { useEffect, useState } from "react";

import type { PokeEvent, Profile } from "../lib/types";

export function Header({ profile }: { profile: Profile | null }) {
  return (
    <header className="flex items-center justify-between gap-4 py-5">
      <a href="/" className="flex items-center gap-2 text-sm font-semibold tracking-[0.18em] text-ink-2">
        <img src="/favicon.svg" alt="" className="size-5 rounded-md" />
        NEKOSTATUS
      </a>
      <nav className="flex items-center gap-4 text-sm text-ink-3">
        {profile?.links.map((l) => (
          <a key={l.url} href={l.url} target="_blank" rel="noreferrer" className="hover:text-ink">
            {l.label}
          </a>
        ))}
      </nav>
    </header>
  );
}

export function Footer({ demo }: { demo: boolean }) {
  const [copied, setCopied] = useState(false);
  const badge = `${window.location.origin}/api/badge.svg`;
  const copy = async () => {
    try {
      await navigator.clipboard.writeText(`![status](${badge})`);
      setCopied(true);
      setTimeout(() => setCopied(false), 1600);
    } catch {
      /* clipboard unavailable */
    }
  };
  return (
    <footer className="flex flex-col items-center justify-between gap-3 py-8 text-xs text-ink-3 sm:flex-row">
      <p>自托管的实时在线状态 · 端侧脱敏，标题默认不上报</p>
      {!demo && (
        <button onClick={copy} className="flex items-center gap-2 rounded-lg px-2 py-1 hover:bg-muted" title="复制 Markdown 徽章">
          <img src="/api/badge.svg" alt="status badge" className="h-5" />
          {copied ? <Check className="size-3.5" /> : <Copy className="size-3.5" />}
        </button>
      )}
    </footer>
  );
}

/** Floating notice when anyone pokes. */
export function PokeToast({ poke, name }: { poke: PokeEvent | null; name: string }) {
  const [shown, setShown] = useState<PokeEvent | null>(null);
  useEffect(() => {
    if (!poke) return;
    setShown(poke);
    const t = setTimeout(() => setShown(null), 3200);
    return () => clearTimeout(t);
  }, [poke]);
  if (!shown) return null;
  return (
    <div
      key={shown.at}
      role="status"
      className="toast-in fixed top-4 left-1/2 z-50 flex items-center gap-2 rounded-full border border-line bg-card px-4 py-2 text-sm shadow-lg"
    >
      <span className="text-base">👉</span>
      <span>
        <span className="font-medium">{shown.from ?? "有人"}</span> 戳了 {name} 一下
      </span>
    </div>
  );
}

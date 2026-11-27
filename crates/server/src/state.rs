//! Shared application state and the broadcast hub.

use std::collections::{HashMap, VecDeque};
use std::net::IpAddr;
use std::ops::Deref;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use nekostatus_protocol::{
    Activity, Audience, InferredView, ManualOverride, Poke, SseEvent, UnixMillis,
};
use serde::{Deserialize, Serialize};
use tokio::sync::broadcast;

use crate::config::Config;
use crate::core::{Core, Evaluated, log_entries};
use crate::db::{self, Db, LogEntry, LogRow};

pub fn now_ms() -> UnixMillis {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as i64)
}

/// A pre-serialized SSE message in both audience flavours.
#[derive(Debug, Clone)]
pub struct Outbound {
    pub name: &'static str,
    pub public: Arc<str>,
    pub friend: Arc<str>,
}

impl Outbound {
    fn new(ev: &SseEvent) -> Self {
        let public: Arc<str> = serde_json::to_string(&ev.for_audience(Audience::Public))
            .unwrap_or_default()
            .into();
        let friend = match ev {
            SseEvent::State(_) => serde_json::to_string(&ev.for_audience(Audience::Friend))
                .unwrap_or_default()
                .into(),
            _ => public.clone(),
        };
        Self {
            name: ev.name(),
            public,
            friend,
        }
    }

    pub fn for_audience(&self, audience: Audience) -> &Arc<str> {
        match audience {
            Audience::Public => &self.public,
            Audience::Friend => &self.friend,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EngineSnapshot {
    pub activity: Activity,
    pub since: UnixMillis,
}

pub const KV_MANUAL: &str = "manual_override";
pub const KV_ENGINE: &str = "engine_committed";
pub const KV_ALIVE: &str = "alive_at";

/// Sliding-window poke limiter: per-IP cooldown + global per-minute cap.
pub struct PokeLimiter {
    per_ip: HashMap<IpAddr, Instant>,
    global: VecDeque<Instant>,
    cooldown: Duration,
    per_minute: usize,
}

impl PokeLimiter {
    pub fn new(cooldown_secs: u64, per_minute: u32) -> Self {
        Self {
            per_ip: HashMap::new(),
            global: VecDeque::new(),
            cooldown: Duration::from_secs(cooldown_secs),
            per_minute: per_minute as usize,
        }
    }

    /// `Ok(())` if allowed, else seconds to wait.
    pub fn check(&mut self, ip: IpAddr, now: Instant) -> Result<(), u64> {
        let minute = Duration::from_secs(60);
        while self
            .global
            .front()
            .is_some_and(|t| now.duration_since(*t) >= minute)
        {
            self.global.pop_front();
        }
        if let Some(last) = self.per_ip.get(&ip) {
            let elapsed = now.duration_since(*last);
            if elapsed < self.cooldown {
                return Err((self.cooldown - elapsed).as_secs().max(1));
            }
        }
        if self.global.len() >= self.per_minute {
            let oldest = *self.global.front().expect("non-empty");
            return Err((minute - now.duration_since(oldest)).as_secs().max(1));
        }
        self.global.push_back(now);
        self.per_ip.insert(ip, now);
        if self.per_ip.len() > 10_000 {
            let cooldown = self.cooldown;
            self.per_ip.retain(|_, t| now.duration_since(*t) < cooldown);
        }
        Ok(())
    }
}

pub struct Inner {
    pub config: Config,
    pub db: Db,
    pub admin_hash: Option<String>,
    pub friend_hashes: Vec<String>,
    tokens: RwLock<HashMap<String, String>>,
    pub core: Mutex<Core>,
    pub tx: broadcast::Sender<Outbound>,
    pub viewers: AtomicU32,
    pub pokes: Mutex<PokeLimiter>,
    last_logged: Mutex<Option<(LogEntry, LogEntry)>>,
}

#[derive(Clone)]
pub struct AppState(Arc<Inner>);

impl Deref for AppState {
    type Target = Inner;
    fn deref(&self) -> &Inner {
        &self.0
    }
}

impl AppState {
    /// Load everything from the database and run a first evaluation.
    pub async fn init(config: Config, db: Db) -> anyhow::Result<Self> {
        let now = now_ms();
        let mut core = Core::new(config.inference.clone());
        let mut tokens = HashMap::new();
        for row in db::list_devices(&db).await? {
            tokens.insert(row.token_hash.clone(), row.id.clone());
            core.upsert_device(row.snapshot());
        }
        core.set_manual(db::kv_get::<ManualOverride>(&db, KV_MANUAL).await?);
        if let Some(s) = db::kv_get::<EngineSnapshot>(&db, KV_ENGINE).await? {
            core.engine_mut().restore(s.activity, s.since);
        }

        // Close the gap left by downtime: we were not observing, so offline.
        let last = db::last_log(&db).await?;
        let alive: Option<UnixMillis> = db::kv_get(&db, KV_ALIVE).await?;
        let mut last_logged = last.as_ref().map(|r| (r.public.clone(), r.real.clone()));
        if let (Some(last), Some(alive)) = (&last, alive)
            && last.real.kind != nekostatus_protocol::ActivityKind::Offline
            && alive > last.at
        {
            let off = Activity::of(nekostatus_protocol::ActivityKind::Offline);
            let entry = LogEntry {
                kind: off.kind,
                label: off.label,
                emoji: off.emoji,
                detail: None,
            };
            let row = LogRow {
                at: alive,
                public: entry.clone(),
                real: entry,
            };
            db::insert_log(&db, &row).await?;
            last_logged = Some((row.public, row.real));
        }

        let (tx, _) = broadcast::channel(256);
        let state = AppState(Arc::new(Inner {
            admin_hash: config.admin_hash(),
            friend_hashes: config.friend_hashes(),
            pokes: Mutex::new(PokeLimiter::new(
                config.poke.per_ip_cooldown_secs,
                config.poke.global_per_minute,
            )),
            config,
            db,
            tokens: RwLock::new(tokens),
            core: Mutex::new(core),
            tx,
            viewers: AtomicU32::new(0),
            last_logged: Mutex::new(last_logged),
        }));
        state.refresh(now).await;
        Ok(state)
    }

    pub fn device_for_hash(&self, hash: &str) -> Option<String> {
        self.tokens.read().expect("lock").get(hash).cloned()
    }

    /// Cache miss path: a device may have been added via the CLI while the
    /// server was running.
    pub async fn lookup_device_by_hash(&self, hash: &str) -> Option<String> {
        if let Some(id) = self.device_for_hash(hash) {
            return Some(id);
        }
        let rows = db::list_devices(&self.db).await.ok()?;
        let row = rows.into_iter().find(|r| r.token_hash == hash)?;
        self.tokens
            .write()
            .expect("lock")
            .insert(row.token_hash.clone(), row.id.clone());
        let mut core = self.core.lock().expect("lock");
        if !core.has_device(&row.id) {
            core.upsert_device(row.snapshot());
        }
        Some(row.id)
    }

    /// Current view for an audience (evaluating once if never evaluated).
    pub fn view(&self, audience: Audience) -> InferredView {
        let core = self.core.lock().expect("lock");
        let v = core.friend_view().cloned().expect("evaluated during init");
        v.for_audience(audience)
    }

    pub fn send(&self, ev: &SseEvent) {
        // No receivers is fine.
        let _ = self.tx.send(Outbound::new(ev));
    }

    pub fn send_viewers(&self) {
        let count = self.viewers.load(Ordering::Relaxed);
        self.send(&SseEvent::Viewers { count });
    }

    pub fn send_poke(&self, poke: Poke) {
        self.send(&SseEvent::Poke(poke));
    }

    /// Re-run inference; broadcast + persist on change.
    pub async fn refresh(&self, now: UnixMillis) {
        let ev = self.core.lock().expect("lock").evaluate(now);
        if let Some(ev) = ev {
            self.send(&SseEvent::State(Box::new(ev.friend.clone())));
            self.record(&ev, now).await;
        }
    }

    async fn record(&self, ev: &Evaluated, now: UnixMillis) {
        let (public, real) = log_entries(ev);
        let key = (public.clone(), real.clone());
        let changed = {
            let mut last = self.last_logged.lock().expect("lock");
            let same = last.as_ref().is_some_and(|(p, r)| {
                p.kind == public.kind
                    && p.detail == public.detail
                    && r.kind == real.kind
                    && r.detail == real.detail
            });
            if !same {
                *last = Some(key);
            }
            !same
        };
        if !changed {
            return;
        }
        let row = LogRow {
            at: now,
            public,
            real,
        };
        if let Err(e) = db::insert_log(&self.db, &row).await {
            tracing::warn!("status_log insert failed: {e}");
        }
        if ev.friend.manual.is_none() {
            let snap = EngineSnapshot {
                activity: ev.friend.activity.clone(),
                since: ev.friend.since,
            };
            if let Err(e) = db::kv_set(&self.db, KV_ENGINE, &snap).await {
                tracing::warn!("engine snapshot failed: {e}");
            }
        }
    }

    /// Persist accumulated app usage and the liveness marker.
    pub async fn flush(&self, now: UnixMillis) {
        let usage = self.core.lock().expect("lock").drain_usage();
        for (day, app, cat, secs) in usage {
            if let Err(e) = db::add_usage(&self.db, &day, &app, cat, secs).await {
                tracing::warn!("app_usage flush failed: {e}");
            }
        }
        if let Err(e) = db::kv_set(&self.db, KV_ALIVE, &now).await {
            tracing::warn!("alive marker failed: {e}");
        }
    }

    pub fn utc_offset_secs(&self) -> i32 {
        self.config.inference.utc_offset_secs
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn poke_limiter_per_ip_and_global() {
        let mut l = PokeLimiter::new(10, 3);
        let t0 = Instant::now();
        let a: IpAddr = "10.0.0.1".parse().unwrap();
        let b: IpAddr = "10.0.0.2".parse().unwrap();
        let c: IpAddr = "10.0.0.3".parse().unwrap();
        let d: IpAddr = "10.0.0.4".parse().unwrap();
        assert!(l.check(a, t0).is_ok());
        assert_eq!(l.check(a, t0 + Duration::from_secs(3)), Err(7));
        assert!(l.check(b, t0).is_ok());
        assert!(l.check(c, t0).is_ok());
        assert!(l.check(d, t0).is_err(), "global cap reached");
        assert!(
            l.check(a, t0 + Duration::from_secs(61)).is_ok(),
            "window slid"
        );
    }
}

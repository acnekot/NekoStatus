//! In-memory world model guarded by a single mutex: device snapshots, the
//! inference engine, manual override, Discord presence, and app-usage
//! accumulation. No IO here.

use std::collections::{BTreeMap, HashMap};

use nekostatus_inference::{Engine, EngineInput, InferenceConfig, classify};
use nekostatus_protocol::{
    ActivityKind, AppCategory, DeviceSnapshot, DiscordPresence, Heartbeat, InferredView,
    ManualOverride, PrimaryReason, UnixMillis,
};

use crate::db::LogEntry;
use crate::history::{format_date, local_day};

/// Max time credited to an app between two evaluations (covers server
/// stalls without inflating usage).
const MAX_USAGE_STEP_MS: i64 = 60_000;

pub struct Core {
    engine: Engine,
    devices: BTreeMap<String, DeviceSnapshot>,
    manual: Option<ManualOverride>,
    discord: Option<DiscordPresence>,
    friend_view: Option<InferredView>,
    usage: HashMap<(String, String), (AppCategory, i64)>,
    last_usage_at: Option<UnixMillis>,
}

pub struct Evaluated {
    pub friend: InferredView,
    pub public: InferredView,
}

impl Core {
    pub fn new(cfg: InferenceConfig) -> Self {
        Self {
            engine: Engine::new(cfg),
            devices: BTreeMap::new(),
            manual: None,
            discord: None,
            friend_view: None,
            usage: HashMap::new(),
            last_usage_at: None,
        }
    }

    pub fn engine_mut(&mut self) -> &mut Engine {
        &mut self.engine
    }

    pub fn utc_offset_secs(&self) -> i32 {
        self.engine.config().utc_offset_secs
    }

    pub fn upsert_device(&mut self, d: DeviceSnapshot) {
        self.devices.insert(d.id.clone(), d);
    }

    pub fn remove_device(&mut self, id: &str) {
        self.devices.remove(id);
    }

    pub fn has_device(&self, id: &str) -> bool {
        self.devices.contains_key(id)
    }

    /// Apply a heartbeat; returns the updated snapshot for persistence.
    pub fn apply_heartbeat(
        &mut self,
        id: &str,
        hb: Heartbeat,
        now: UnixMillis,
    ) -> Option<DeviceSnapshot> {
        let d = self.devices.get_mut(id)?;
        d.platform = hb.platform;
        if let Some(name) = hb.device_name.filter(|n| !n.trim().is_empty()) {
            d.name = name;
        }
        d.last_seen = now;
        d.state = hb.state;
        // Give every app a category so clients can colour / badge them.
        if let Some(fg) = d.state.foreground.as_mut()
            && fg.category.is_none()
        {
            fg.category = Some(classify(fg));
        }
        for a in &mut d.state.apps {
            if a.app.category.is_none() {
                a.app.category = Some(classify(&a.app));
            }
        }
        Some(d.clone())
    }

    pub fn manual(&self) -> Option<&ManualOverride> {
        self.manual.as_ref()
    }

    pub fn set_manual(&mut self, m: Option<ManualOverride>) {
        self.manual = m;
    }

    pub fn set_discord(&mut self, d: Option<DiscordPresence>) {
        self.discord = d;
    }

    pub fn friend_view(&self) -> Option<&InferredView> {
        self.friend_view.as_ref()
    }

    /// Run inference. Returns `Some` only when the output changed.
    pub fn evaluate(&mut self, now: UnixMillis) -> Option<Evaluated> {
        let devices: Vec<DeviceSnapshot> = self.devices.values().cloned().collect();
        // Drop expired overrides so they don't linger in state.
        if self.manual.as_ref().is_some_and(|m| !m.is_active(now)) {
            self.manual = None;
        }
        let view = self.engine.evaluate(&EngineInput {
            now,
            devices: &devices,
            discord: self.discord.as_ref(),
            manual: self.manual.as_ref(),
        });
        self.track_usage(&view, now);

        let changed = self.friend_view.as_ref().is_none_or(|old| {
            let mut a = old.clone();
            a.updated_at = view.updated_at;
            a != view
        });
        self.friend_view = Some(view.clone());
        changed.then(|| Evaluated {
            public: view.redact_for_public(),
            friend: view,
        })
    }

    fn track_usage(&mut self, view: &InferredView, now: UnixMillis) {
        let prev = self.last_usage_at.replace(now);
        let Some(prev) = prev else { return };
        let dt = (now - prev).clamp(0, MAX_USAGE_STEP_MS);
        let present = matches!(
            view.primary_reason,
            PrimaryReason::ActiveDesktop
                | PrimaryReason::ActiveMobile
                | PrimaryReason::PassiveDesktop
        );
        // Never accrue during stealth: public "top apps" must not betray it.
        if dt == 0 || !present || view.is_stealth() {
            return;
        }
        let Some(fg) = view
            .devices
            .iter()
            .find(|d| d.primary)
            .and_then(|d| d.state.foreground.as_ref())
        else {
            return;
        };
        let category = classify(fg);
        let app = if fg.private {
            "私事".to_owned()
        } else {
            fg.app_name.clone()
        };
        let day = format_date(local_day(now, self.utc_offset_secs()));
        let e = self.usage.entry((day, app)).or_insert((category, 0));
        e.0 = category;
        e.1 += dt;
    }

    /// Take accumulated usage as `(day, app, category, whole seconds)`;
    /// sub-second remainders stay for the next flush.
    pub fn drain_usage(&mut self) -> Vec<(String, String, AppCategory, i64)> {
        let mut out = Vec::new();
        for ((day, app), (cat, ms)) in &mut self.usage {
            let secs = *ms / 1000;
            if secs > 0 {
                *ms -= secs * 1000;
                out.push((day.clone(), app.clone(), *cat, secs));
            }
        }
        self.usage.retain(|_, (_, ms)| *ms > 0);
        out
    }
}

/// What gets written to the status log for an evaluation.
pub fn log_entries(ev: &Evaluated) -> (LogEntry, LogEntry) {
    let to_entry = |a: &nekostatus_protocol::Activity| LogEntry {
        kind: a.kind,
        // Labels with live counters ("已专注 47 分钟") are normalised.
        label: if a.kind == ActivityKind::DeepFlow {
            ActivityKind::DeepFlow.default_label().to_owned()
        } else {
            a.label.clone()
        },
        emoji: a.emoji.clone(),
        detail: a.detail.clone(),
    };
    let real = ev.friend.underlying.as_ref().unwrap_or(&ev.friend.activity);
    (to_entry(&ev.public.activity), to_entry(real))
}

//! The stateful-but-deterministic engine: arbitration → rules → deep-flow
//! tracking → hysteresis → manual override → [`InferredView`].
//!
//! No IO and no clock reads: `now` is always passed in, so every transition
//! is reproducible in tests. The server calls [`Engine::evaluate`] on every
//! heartbeat **and** on a periodic tick (so offline detection and hysteresis
//! commits happen without new input).

use nekostatus_protocol::{
    Activity, ActivityKind, Audience, DeviceSnapshot, DiscordPresence, InferredView,
    ManualOverride, NowPlaying, OverrideMode, Presence, UnixMillis,
};

use crate::arbitrate::{Arbitration, arbitrate};
use crate::config::InferenceConfig;
use crate::rules::{RuleInput, infer_activity};

#[derive(Debug, Clone, Copy)]
pub struct EngineInput<'a> {
    pub now: UnixMillis,
    pub devices: &'a [DeviceSnapshot],
    pub discord: Option<&'a DiscordPresence>,
    pub manual: Option<&'a ManualOverride>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Committed {
    activity: Activity,
    since: UnixMillis,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Pending {
    kind: ActivityKind,
    first_seen: UnixMillis,
}

#[derive(Debug, Clone)]
pub struct Engine {
    cfg: InferenceConfig,
    committed: Option<Committed>,
    pending: Option<Pending>,
    coding_since: Option<UnixMillis>,
    last_coding_at: Option<UnixMillis>,
}

/// Activities that bypass hysteresis.
fn is_immediate(kind: ActivityKind) -> bool {
    matches!(kind, ActivityKind::Offline | ActivityKind::Private)
}

/// Kinds that are just refinements of each other (no hysteresis, keep `since`).
fn same_family(a: ActivityKind, b: ActivityKind) -> bool {
    use ActivityKind::{Coding, DeepFlow};
    a == b || matches!((a, b), (Coding, DeepFlow) | (DeepFlow, Coding))
}

fn presence_of(kind: ActivityKind) -> Presence {
    match kind {
        ActivityKind::Offline => Presence::Offline,
        ActivityKind::Idle | ActivityKind::Away | ActivityKind::Sleeping => Presence::Idle,
        _ => Presence::Online,
    }
}

impl Engine {
    pub fn new(cfg: InferenceConfig) -> Self {
        Self {
            cfg,
            committed: None,
            pending: None,
            coding_since: None,
            last_coding_at: None,
        }
    }

    pub fn config(&self) -> &InferenceConfig {
        &self.cfg
    }

    pub fn set_config(&mut self, cfg: InferenceConfig) {
        self.cfg = cfg;
    }

    /// Forget all temporal state (hysteresis, coding streak).
    pub fn reset(&mut self) {
        *self = Self::new(self.cfg.clone());
    }

    /// Restore the committed activity after a server restart.
    pub fn restore(&mut self, activity: Activity, since: UnixMillis) {
        self.committed = Some(Committed { activity, since });
    }

    /// Run one inference step. Returns the **friend** view; use
    /// [`InferredView::redact_for_public`] for anonymous visitors.
    pub fn evaluate(&mut self, input: &EngineInput<'_>) -> InferredView {
        let now = input.now;
        let arb = arbitrate(&self.cfg, now, input.devices);
        let raw = infer_activity(&RuleInput {
            cfg: &self.cfg,
            now,
            devices: input.devices,
            arbitration: &arb,
            discord: input.discord,
        });
        let raw = self.track_deep_flow(raw, now);
        let (real, real_since) = self.apply_hysteresis(raw, now);
        self.build_view(input, &arb, real, real_since)
    }

    fn track_deep_flow(&mut self, raw: Activity, now: UnixMillis) -> Activity {
        if raw.kind == ActivityKind::Coding {
            let start = *self.coding_since.get_or_insert(now);
            self.last_coding_at = Some(now);
            if now - start >= self.cfg.deep_flow_ms {
                let mins = (now - start) / 60_000;
                return Activity {
                    kind: ActivityKind::DeepFlow,
                    label: format!(
                        "{} · 已专注 {mins} 分钟",
                        ActivityKind::DeepFlow.default_label()
                    ),
                    emoji: ActivityKind::DeepFlow.default_emoji().to_owned(),
                    ..raw
                };
            }
        } else if self
            .last_coding_at
            .is_some_and(|t| now - t > self.cfg.coding_grace_ms)
        {
            self.coding_since = None;
            self.last_coding_at = None;
        }
        raw
    }

    fn apply_hysteresis(&mut self, raw: Activity, now: UnixMillis) -> (Activity, UnixMillis) {
        let commit = |this: &mut Self, activity: Activity, since: UnixMillis| {
            this.pending = None;
            this.committed = Some(Committed { activity, since });
        };

        match self.committed.as_mut() {
            None => commit(self, raw, now),
            Some(c) if same_family(c.activity.kind, raw.kind) => {
                // Refresh label/detail, keep the start time, cancel flicker.
                c.activity = raw;
                self.pending = None;
            }
            Some(c) if is_immediate(raw.kind) || c.activity.kind == ActivityKind::Offline => {
                commit(self, raw, now);
            }
            Some(_) => match self.pending {
                Some(p) if p.kind == raw.kind => {
                    if now - p.first_seen >= self.cfg.hysteresis_ms {
                        commit(self, raw, p.first_seen);
                    }
                }
                _ => {
                    self.pending = Some(Pending {
                        kind: raw.kind,
                        first_seen: now,
                    });
                }
            },
        }
        let c = self.committed.as_ref().expect("committed above");
        (c.activity.clone(), c.since)
    }

    fn build_view(
        &self,
        input: &EngineInput<'_>,
        arb: &Arbitration,
        real: Activity,
        real_since: UnixMillis,
    ) -> InferredView {
        let now = input.now;
        let devices: Vec<DeviceSnapshot> = input
            .devices
            .iter()
            .enumerate()
            .map(|(i, d)| DeviceSnapshot {
                online: arb.online[i],
                primary: arb.primary == Some(i),
                ..d.clone()
            })
            .collect();

        let now_playing = arb
            .primary
            .map(|i| &input.devices[i])
            .filter(|d| d.state.media_playing())
            .or_else(|| {
                input
                    .devices
                    .iter()
                    .enumerate()
                    .filter(|(i, d)| arb.online[*i] && d.state.media_playing())
                    .max_by_key(|(_, d)| d.last_seen)
                    .map(|(_, d)| d)
            })
            .and_then(|d| {
                Some(NowPlaying {
                    device_id: d.id.clone(),
                    media: d.state.media.clone()?,
                    reported_at: d.last_seen,
                })
            });

        let manual = input.manual.filter(|m| m.is_active(now)).cloned();
        let mut presence = presence_of(real.kind);
        let (activity, since, underlying) = match &manual {
            None => (real, real_since, None),
            Some(m) => {
                let shown = override_activity(m, &real);
                if m.mode == OverrideMode::Focus {
                    presence = Presence::Dnd;
                }
                (shown, m.set_at, Some(real))
            }
        };
        let stealth = activity.kind == ActivityKind::Stealth;
        let pokeable = !stealth && !matches!(presence, Presence::Offline | Presence::Dnd);

        InferredView {
            audience: Audience::Friend,
            presence,
            activity,
            since,
            underlying,
            primary_device: arb.primary.map(|i| input.devices[i].id.clone()),
            primary_reason: arb.reason,
            devices,
            now_playing,
            discord: input.discord.cloned(),
            manual,
            pokeable,
            updated_at: now,
        }
    }
}

fn override_activity(m: &ManualOverride, real: &Activity) -> Activity {
    let (kind, fallback_label, fallback_emoji) = match m.mode {
        OverrideMode::Stealth => (ActivityKind::Stealth, None, None),
        OverrideMode::Focus => (ActivityKind::Focus, None, None),
        OverrideMode::Custom | OverrideMode::Auto => (
            ActivityKind::Custom,
            Some(real.label.clone()),
            Some(real.emoji.clone()),
        ),
    };
    let mut a = Activity::of(kind);
    if let Some(t) = m
        .text
        .clone()
        .filter(|t| !t.trim().is_empty())
        .or(fallback_label)
    {
        a.label = t;
    }
    if let Some(e) = m.emoji.clone().filter(|e| !e.is_empty()).or(fallback_emoji) {
        a.emoji = e;
    }
    a
}

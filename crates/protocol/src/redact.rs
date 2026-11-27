//! Audience-based redaction.
//!
//! Devices already strip anything sensitive before it leaves them
//! (`crates/privacy`). This second layer decides what *anonymous visitors*
//! may see compared to friends holding a `?key=`.

use crate::{
    Activity, ActivityKind, Audience, DeviceSnapshot, DeviceState, InferredView, Presence,
    PrimaryReason, SseEvent,
};

impl DeviceSnapshot {
    /// Drop window titles, location zone and fine-grained telemetry.
    pub fn redact_for_public(&self) -> DeviceSnapshot {
        let mut d = self.clone();
        if let Some(fg) = d.state.foreground.as_mut() {
            fg.title = None;
        }
        for a in &mut d.state.apps {
            a.app.title = None;
        }
        if let Some(b) = d.state.battery.as_mut() {
            b.watts = None;
            b.temperature_c = None;
        }
        d.state.network = None;
        d.state.load_avg = None;
        d
    }
}

impl InferredView {
    pub fn is_stealth(&self) -> bool {
        self.activity.kind == ActivityKind::Stealth
    }

    /// Produce the anonymous-visitor view.
    ///
    /// * window titles, network zones, voice channel names, friend-only
    ///   `context` and the `underlying` real activity are removed;
    /// * in stealth mode the result is indistinguishable from a genuine
    ///   "all devices offline" state — the override itself is not revealed.
    pub fn redact_for_public(&self) -> InferredView {
        if self.is_stealth() {
            return self.stealth_mask();
        }
        let mut v = self.clone();
        v.audience = Audience::Public;
        v.underlying = None;
        v.activity.context = None;
        v.devices = self
            .devices
            .iter()
            .map(DeviceSnapshot::redact_for_public)
            .collect();
        v.discord = self.discord.as_ref().map(|d| d.redact_for_public());
        v
    }

    pub fn for_audience(&self, audience: Audience) -> InferredView {
        match audience {
            Audience::Friend => {
                let mut v = self.clone();
                v.audience = Audience::Friend;
                v
            }
            Audience::Public => self.redact_for_public(),
        }
    }

    fn stealth_mask(&self) -> InferredView {
        let went_dark = self.manual.as_ref().map_or(self.updated_at, |m| m.set_at);
        let devices = self
            .devices
            .iter()
            .map(|d| DeviceSnapshot {
                id: d.id.clone(),
                name: d.name.clone(),
                platform: d.platform,
                last_seen: d.last_seen.min(went_dark),
                online: false,
                primary: false,
                state: DeviceState::default(),
            })
            .collect();
        InferredView {
            audience: Audience::Public,
            presence: Presence::Offline,
            activity: Activity::of(ActivityKind::Offline),
            since: went_dark,
            underlying: None,
            primary_device: None,
            primary_reason: PrimaryReason::None,
            devices,
            now_playing: None,
            discord: None,
            manual: None,
            pokeable: false,
            updated_at: self.updated_at,
        }
    }
}

impl SseEvent {
    /// Redact any state payload for the given audience.
    pub fn for_audience(&self, audience: Audience) -> SseEvent {
        match self {
            SseEvent::State(v) => SseEvent::State(Box::new(v.for_audience(audience))),
            other => other.clone(),
        }
    }
}

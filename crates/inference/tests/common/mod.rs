#![allow(dead_code)]

use nekostatus_inference::{Engine, EngineInput, InferenceConfig};
use nekostatus_protocol::*;

pub const OFFSET: i32 = 8 * 3600; // UTC+8
const DAY: i64 = 20_400; // arbitrary day since epoch

/// Epoch ms for local wall-clock `h:m:s` (UTC+8).
pub fn at(h: i64, m: i64, s: i64) -> i64 {
    (DAY * 86_400 - i64::from(OFFSET) + h * 3600 + m * 60 + s) * 1000
}

/// 14:00 local — a neutral daytime moment.
pub fn noon() -> i64 {
    at(14, 0, 0)
}

pub fn cfg() -> InferenceConfig {
    InferenceConfig {
        utc_offset_secs: OFFSET,
        // The temporal tests are written against a 10 s window.
        hysteresis_ms: 10_000,
        ..Default::default()
    }
}

pub fn engine() -> Engine {
    Engine::new(cfg())
}

fn snapshot(id: &str, platform: Platform, last_seen: i64) -> DeviceSnapshot {
    DeviceSnapshot {
        id: id.into(),
        name: id.into(),
        platform,
        last_seen,
        online: false,
        primary: false,
        state: DeviceState::default(),
    }
}

pub fn mac(last_seen: i64) -> DeviceSnapshot {
    snapshot("mac", Platform::Macos, last_seen)
}

pub fn linux(last_seen: i64) -> DeviceSnapshot {
    snapshot("linux", Platform::Linux, last_seen)
}

pub fn phone(last_seen: i64) -> DeviceSnapshot {
    snapshot("phone", Platform::Android, last_seen)
}

pub trait DeviceExt: Sized {
    fn get(&mut self) -> &mut DeviceSnapshot;

    fn fg(mut self, id: &str, name: &str) -> Self {
        self.get().state.foreground = Some(ForegroundApp::new(id, name));
        self
    }
    fn title(mut self, t: &str) -> Self {
        self.get()
            .state
            .foreground
            .as_mut()
            .expect("fg first")
            .title = Some(t.into());
        self
    }
    fn private_fg(mut self) -> Self {
        self.get().state.foreground = Some(ForegroundApp::private_placeholder());
        self
    }
    fn idle(mut self, secs: u64) -> Self {
        self.get().state.idle_secs = secs;
        self
    }
    fn screen(mut self, s: ScreenState) -> Self {
        self.get().state.screen = s;
        self
    }
    fn locked(self) -> Self {
        self.screen(ScreenState::Locked)
    }
    fn off(self) -> Self {
        self.screen(ScreenState::Off)
    }
    fn playing(mut self, title: &str) -> Self {
        self.get().state.media = Some(MediaInfo {
            title: title.into(),
            artist: Some("Artist".into()),
            album: None,
            source: Some("Spotify".into()),
            playing: true,
            position_ms: Some(0),
            duration_ms: Some(180_000),
        });
        self
    }
    fn headphones(mut self) -> Self {
        let a = self.get().state.audio.get_or_insert_with(Default::default);
        a.output = AudioOutput::Headphones;
        self
    }
    fn in_call(mut self) -> Self {
        let a = self.get().state.audio.get_or_insert_with(Default::default);
        a.in_call = true;
        self
    }
    fn battery(mut self, percent: u8, charging: bool) -> Self {
        self.get().state.battery = Some(Battery {
            percent,
            charging,
            watts: None,
            temperature_c: None,
        });
        self
    }
    fn zone(mut self, z: NetworkZone) -> Self {
        self.get().state.network = Some(z);
        self
    }
}

impl DeviceExt for DeviceSnapshot {
    fn get(&mut self) -> &mut DeviceSnapshot {
        self
    }
}

pub fn coding_mac(now: i64) -> DeviceSnapshot {
    mac(now)
        .fg("com.microsoft.VSCode", "VS Code")
        .title("main.rs — nekostatus")
        .idle(2)
}

pub fn browsing_mac(now: i64) -> DeviceSnapshot {
    mac(now).fg("com.google.Chrome", "Chrome").idle(1)
}

pub fn discord_voice(channel: &str, guild: &str) -> DiscordPresence {
    DiscordPresence {
        status: DiscordStatus::Online,
        activities: vec![],
        voice: Some(DiscordVoice {
            channel: Some(channel.into()),
            guild: Some(guild.into()),
            ..Default::default()
        }),
        updated_at: 0,
    }
}

pub fn discord_playing(game: &str) -> DiscordPresence {
    DiscordPresence {
        status: DiscordStatus::Online,
        activities: vec![DiscordActivity {
            kind: DiscordActivityKind::Playing,
            name: game.into(),
            details: None,
            state: None,
            started_at: None,
        }],
        voice: None,
        updated_at: 0,
    }
}

pub fn step(
    e: &mut Engine,
    now: i64,
    devices: &[DeviceSnapshot],
    discord: Option<&DiscordPresence>,
    manual: Option<&ManualOverride>,
) -> InferredView {
    e.evaluate(&EngineInput {
        now,
        devices,
        discord,
        manual,
    })
}

/// One-shot evaluation with a fresh engine (no hysteresis history).
pub fn once(now: i64, devices: &[DeviceSnapshot]) -> InferredView {
    step(&mut engine(), now, devices, None, None)
}

pub fn once_with(
    now: i64,
    devices: &[DeviceSnapshot],
    discord: Option<&DiscordPresence>,
    manual: Option<&ManualOverride>,
) -> InferredView {
    step(&mut engine(), now, devices, discord, manual)
}

//! Context rules: turn arbitration + raw device state into one [`Activity`].
//!
//! Evaluated top to bottom; first hit wins.
//!
//! | # | Rule | Result |
//! |---|------|--------|
//! | 1 | no device online (Discord voice still counts) | `Offline` / `DiscordVoice` |
//! | 2 | Discord voice channel | `DiscordVoice` |
//! | 3 | any online device in a call | `InCall` |
//! | 4 | primary foreground is a game, or Discord reports a game while a desktop is in use | `Gaming` |
//! | 5 | primary = desktop (active/passive) | coding / researching / video / music / private / app |
//! | 6 | primary = phone | video / game / private / `Scrolling` / `LateNightScrolling` |
//! | 7 | only audio playing | `ListeningMusic` |
//! | 8 | nothing active, desktop screen on | `Idle` |
//! | 9 | nothing active, night (or charging phone in the wider window) | `Sleeping` |
//! | 10 | nothing active, phone on home/work Wi-Fi | `Idle` |
//! | 11 | nothing active, daytime | `Away` ("白天失联外出") |

use nekostatus_protocol::{
    Activity, ActivityKind, AppCategory, DeviceClass, DeviceSnapshot, DiscordPresence,
    ForegroundApp, NetworkZone, PrimaryReason, ScreenState, UnixMillis,
};

use crate::arbitrate::Arbitration;
use crate::classify::{classify, looks_like_video};
use crate::config::InferenceConfig;

pub struct RuleInput<'a> {
    pub cfg: &'a InferenceConfig,
    pub now: UnixMillis,
    pub devices: &'a [DeviceSnapshot],
    pub arbitration: &'a Arbitration,
    pub discord: Option<&'a DiscordPresence>,
}

impl RuleInput<'_> {
    fn online(&self) -> impl Iterator<Item = &DeviceSnapshot> {
        self.devices
            .iter()
            .zip(&self.arbitration.online)
            .filter_map(|(d, on)| on.then_some(d))
    }

    fn primary(&self) -> Option<&DeviceSnapshot> {
        self.arbitration.primary.map(|i| &self.devices[i])
    }

    fn local_minute(&self) -> u32 {
        self.cfg.local_minute(self.now)
    }
}

pub fn infer_activity(input: &RuleInput<'_>) -> Activity {
    let voice = input.discord.filter(|d| d.in_voice()).map(discord_voice);

    // 1. nothing online
    if !input.arbitration.any_online() {
        return voice.unwrap_or_else(|| Activity::of(ActivityKind::Offline));
    }
    // 2. Discord voice
    if let Some(v) = voice {
        return v;
    }
    // 3. calls
    if input.online().any(|d| d.state.in_call()) {
        return Activity::of(ActivityKind::InCall);
    }

    let primary = input.primary();
    let reason = input.arbitration.reason;
    let present = input.arbitration.user_present();

    // 4. gaming
    if present
        && let Some(fg) = primary.and_then(|d| d.state.foreground.as_ref())
        && classify(fg) == AppCategory::Game
    {
        return gaming(&fg.app_name);
    }
    let desktop_in_use = input
        .online()
        .any(|d| d.class() == DeviceClass::Desktop && d.state.screen == ScreenState::On);
    if desktop_in_use && let Some(game) = input.discord.and_then(|d| d.game()) {
        return gaming(&game.name);
    }

    match (reason, primary) {
        // 5. desktop
        (PrimaryReason::ActiveDesktop, Some(d)) => desktop_activity(d),
        (PrimaryReason::PassiveDesktop, Some(d)) => passive_desktop_activity(d),
        // 6. phone
        (PrimaryReason::ActiveMobile, Some(d)) => mobile_activity(input, d),
        // 7. audio only
        (PrimaryReason::MediaPlayback, Some(d)) => music(d),
        // 8–11. nobody there
        _ => absent_activity(input),
    }
}

fn discord_voice(d: &DiscordPresence) -> Activity {
    let v = d.voice.as_ref().expect("in_voice checked");
    let context = match (&v.channel, &v.guild) {
        (Some(c), Some(g)) => Some(format!("{g} · #{c}")),
        (Some(c), None) => Some(format!("#{c}")),
        (None, Some(g)) => Some(g.clone()),
        (None, None) => None,
    };
    let mut a = Activity::of(ActivityKind::DiscordVoice).maybe_context(context);
    if let Some(game) = d.game() {
        a = a
            .label(format!("边玩 {} 边语音开黑", game.name))
            .detail(game.name.clone());
    }
    a
}

fn gaming(name: &str) -> Activity {
    Activity::of(ActivityKind::Gaming)
        .label(format!("正在玩 {name}"))
        .detail(name)
}

fn with_app(kind: ActivityKind, fg: &ForegroundApp) -> Activity {
    Activity::of(kind)
        .detail(fg.app_name.clone())
        .maybe_context(fg.title.clone())
}

fn desktop_activity(d: &DeviceSnapshot) -> Activity {
    let Some(fg) = d.state.foreground.as_ref() else {
        return Activity::of(ActivityKind::UsingApp);
    };
    match classify(fg) {
        AppCategory::Private => Activity::of(ActivityKind::Private),
        AppCategory::Coding | AppCategory::Terminal => with_app(ActivityKind::Coding, fg),
        AppCategory::Browser if looks_like_video(fg) => with_app(ActivityKind::WatchingVideo, fg),
        AppCategory::Browser => with_app(ActivityKind::Researching, fg),
        AppCategory::Video => with_app(ActivityKind::WatchingVideo, fg),
        AppCategory::Game => gaming(&fg.app_name),
        AppCategory::Music if d.state.media_playing() => music(d),
        _ => with_app(ActivityKind::UsingApp, fg).label(format!("正在使用 {}", fg.app_name)),
    }
}

fn passive_desktop_activity(d: &DeviceSnapshot) -> Activity {
    match d.state.foreground.as_ref() {
        Some(fg) if looks_like_video(fg) => with_app(ActivityKind::WatchingVideo, fg),
        _ => music(d),
    }
}

fn mobile_activity(input: &RuleInput<'_>, d: &DeviceSnapshot) -> Activity {
    if let Some(fg) = d.state.foreground.as_ref() {
        match classify(fg) {
            AppCategory::Private => return Activity::of(ActivityKind::Private),
            AppCategory::Game => return gaming(&fg.app_name),
            AppCategory::Coding | AppCategory::Terminal => {
                return with_app(ActivityKind::Coding, fg);
            }
            _ if looks_like_video(fg) => return with_app(ActivityKind::WatchingVideo, fg),
            _ => {}
        }
    }
    let kind = if input.cfg.late_night.contains(input.local_minute()) {
        ActivityKind::LateNightScrolling
    } else {
        ActivityKind::Scrolling
    };
    let app = d
        .state
        .foreground
        .as_ref()
        .filter(|fg| classify(fg) != AppCategory::System)
        .map(|fg| fg.app_name.clone());
    Activity::of(kind).maybe_detail(app)
}

fn music(d: &DeviceSnapshot) -> Activity {
    let headphones = d.state.audio.is_some_and(|a| a.output.is_personal());
    let mut a = Activity::of(ActivityKind::ListeningMusic);
    if headphones {
        a = a.label("戴着耳机听歌");
    }
    a.maybe_detail(d.state.media.as_ref().and_then(|m| m.source.clone()))
}

fn absent_activity(input: &RuleInput<'_>) -> Activity {
    // 8. desktop awake but untouched → AFK at the computer
    if input
        .online()
        .any(|d| d.class() == DeviceClass::Desktop && d.state.screen == ScreenState::On)
    {
        return Activity::of(ActivityKind::Idle);
    }
    let minute = input.local_minute();
    let charging_phone_dark = input.online().any(|d| {
        d.class() == DeviceClass::Mobile && d.state.screen != ScreenState::On && d.state.charging()
    });
    // 9. sleep
    if input.cfg.sleep_window.contains(minute)
        || (charging_phone_dark && input.cfg.charging_sleep_window.contains(minute))
    {
        return Activity::of(ActivityKind::Sleeping);
    }
    // 10. phone parked at home / work
    let parked = input.online().any(|d| {
        d.class() == DeviceClass::Mobile
            && matches!(d.state.network, Some(NetworkZone::Home | NetworkZone::Work))
    });
    if parked {
        return Activity::of(ActivityKind::Idle);
    }
    // 11. daytime, unreachable
    Activity::of(ActivityKind::Away)
}

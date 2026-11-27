use nekostatus_protocol::*;
use serde_json::json;

fn device(id: &str, platform: Platform) -> DeviceSnapshot {
    DeviceSnapshot {
        id: id.into(),
        name: format!("{id}-name"),
        platform,
        last_seen: 1_000,
        online: true,
        primary: false,
        state: DeviceState::default(),
    }
}

fn sample_view() -> InferredView {
    let mut mac = device("mac", Platform::Macos);
    mac.primary = true;
    mac.state.foreground = Some(
        ForegroundApp::new("com.microsoft.VSCode", "VS Code")
            .with_title("main.rs — nekostatus")
            .with_category(AppCategory::Coding),
    );
    mac.state.network = Some(NetworkZone::Home);
    mac.state.apps = vec![
        OpenApp {
            app: ForegroundApp::new("code", "VS Code").with_title("main.rs — nekostatus"),
            focused: true,
        },
        OpenApp {
            app: ForegroundApp::new("chrome", "Chrome").with_title("Inbox"),
            focused: false,
        },
    ];
    mac.state.load_avg = Some(1.5);
    mac.state.battery = Some(Battery {
        percent: 80,
        charging: true,
        watts: Some(60.0),
        temperature_c: Some(31.0),
    });
    let mut phone = device("phone", Platform::Android);
    phone.state.media = Some(MediaInfo {
        title: "Song".into(),
        artist: Some("Artist".into()),
        album: None,
        source: Some("Spotify".into()),
        playing: true,
        position_ms: Some(1000),
        duration_ms: Some(200_000),
    });
    InferredView {
        audience: Audience::Friend,
        presence: Presence::Online,
        activity: Activity::of(ActivityKind::Coding)
            .detail("VS Code")
            .maybe_context(Some("main.rs — nekostatus")),
        since: 500,
        underlying: None,
        primary_device: Some("mac".into()),
        primary_reason: PrimaryReason::ActiveDesktop,
        devices: vec![mac, phone],
        now_playing: None,
        discord: Some(DiscordPresence {
            status: DiscordStatus::Online,
            activities: vec![],
            voice: Some(DiscordVoice {
                channel: Some("General".into()),
                guild: Some("Cat Club".into()),
                ..Default::default()
            }),
            updated_at: 900,
        }),
        manual: None,
        pokeable: true,
        updated_at: 1_000,
    }
}

#[test]
fn heartbeat_parses_flat_curl_payload() {
    let hb: Heartbeat = serde_json::from_value(json!({
        "platform": "macos",
        "sent_at": 1_700_000_000_000i64,
        "foreground": { "app_id": "com.apple.Safari", "app_name": "Safari" },
        "screen": "on",
        "idle_secs": 3,
        "battery": { "percent": 77, "charging": false },
        "audio": { "output": "headphones" }
    }))
    .unwrap();
    assert_eq!(hb.platform, Platform::Macos);
    assert_eq!(hb.state.idle_secs, 3);
    assert_eq!(hb.state.audio.unwrap().output, AudioOutput::Headphones);
    assert!(!hb.state.foreground.as_ref().unwrap().private);
    assert_eq!(hb.seq, 0);
}

#[test]
fn heartbeat_minimal_payload_uses_defaults() {
    let hb: Heartbeat =
        serde_json::from_value(json!({ "platform": "android", "sent_at": 1 })).unwrap();
    assert_eq!(hb.state.screen, ScreenState::On);
    assert!(hb.state.foreground.is_none());
    assert_eq!(hb.platform.class(), DeviceClass::Mobile);
}

#[test]
fn heartbeat_roundtrip() {
    let mut hb = Heartbeat {
        platform: Platform::Linux,
        sent_at: 42,
        seq: 7,
        device_name: Some("arch".into()),
        agent_version: Some("0.1.0".into()),
        state: DeviceState::default(),
    };
    hb.state.foreground = Some(ForegroundApp::private_placeholder());
    let s = serde_json::to_string(&hb).unwrap();
    let back: Heartbeat = serde_json::from_str(&s).unwrap();
    assert_eq!(hb, back);
}

#[test]
fn clamp_lengths_truncates_every_text_field() {
    let long = "猫".repeat(1000);
    let mut hb = Heartbeat {
        platform: Platform::Macos,
        sent_at: 0,
        seq: 0,
        device_name: Some(long.clone()),
        agent_version: None,
        state: DeviceState {
            foreground: Some(
                ForegroundApp::new(long.clone(), long.clone()).with_title(long.clone()),
            ),
            media: Some(MediaInfo {
                title: long.clone(),
                artist: Some(long.clone()),
                album: None,
                source: None,
                playing: true,
                position_ms: None,
                duration_ms: None,
            }),
            battery: Some(Battery {
                percent: 250,
                charging: false,
                watts: None,
                temperature_c: None,
            }),
            ..Default::default()
        },
    };
    hb.clamp_lengths();
    assert_eq!(hb.device_name.unwrap().chars().count(), MAX_NAME_LEN);
    let fg = hb.state.foreground.unwrap();
    assert_eq!(fg.title.unwrap().chars().count(), MAX_TEXT_LEN);
    assert_eq!(fg.app_id.chars().count(), MAX_NAME_LEN);
    let m = hb.state.media.unwrap();
    assert_eq!(m.title.chars().count(), MAX_TEXT_LEN);
    assert_eq!(m.artist.unwrap().chars().count(), MAX_TEXT_LEN);
    assert_eq!(hb.state.battery.unwrap().percent, 100);
}

#[test]
fn override_activity_and_expiry() {
    let o = ManualOverride::new(OverrideMode::Focus, 100).expiring_at(200);
    assert!(o.is_active(150));
    assert!(!o.is_active(200));
    assert!(ManualOverride::new(OverrideMode::Stealth, 0).is_active(i64::MAX));
    assert!(!ManualOverride::new(OverrideMode::Auto, 0).is_active(1));
}

#[test]
fn public_redaction_strips_friend_only_fields() {
    let mut v = sample_view();
    v.underlying = Some(Activity::of(ActivityKind::Gaming));
    let p = v.redact_for_public();
    assert_eq!(p.audience, Audience::Public);
    assert!(p.underlying.is_none());
    assert!(p.activity.context.is_none());
    assert_eq!(
        p.activity.detail.as_deref(),
        Some("VS Code"),
        "public detail stays"
    );
    let mac = &p.devices[0];
    let fg = mac.state.foreground.as_ref().unwrap();
    assert!(fg.title.is_none());
    assert_eq!(fg.app_name, "VS Code");
    assert!(mac.state.network.is_none());
    assert_eq!(mac.state.apps.len(), 2, "app names stay public");
    assert!(
        mac.state.apps.iter().all(|a| a.app.title.is_none()),
        "titles are friend-only"
    );
    assert!(mac.state.load_avg.is_none());
    let b = mac.state.battery.as_ref().unwrap();
    assert_eq!(b.percent, 80);
    assert!(b.watts.is_none() && b.temperature_c.is_none());
    let voice = p.discord.as_ref().unwrap().voice.as_ref().unwrap();
    assert!(voice.channel.is_none() && voice.guild.is_none());
    // Music is public.
    assert!(p.devices[1].state.media.is_some());
}

#[test]
fn friend_view_keeps_everything() {
    let v = sample_view();
    let f = v.for_audience(Audience::Friend);
    assert_eq!(f.audience, Audience::Friend);
    assert_eq!(f.activity.context, v.activity.context);
    assert!(
        f.devices[0]
            .state
            .foreground
            .as_ref()
            .unwrap()
            .title
            .is_some()
    );
}

#[test]
fn stealth_public_view_is_indistinguishable_from_offline() {
    let mut v = sample_view();
    v.underlying = Some(v.activity.clone());
    v.activity = Activity::of(ActivityKind::Stealth);
    v.manual = Some(ManualOverride::new(OverrideMode::Stealth, 700));
    v.now_playing = Some(NowPlaying {
        device_id: "phone".into(),
        media: v.devices[1].state.media.clone().unwrap(),
        reported_at: 1_000,
    });
    let p = v.redact_for_public();
    assert_eq!(p.presence, Presence::Offline);
    assert_eq!(p.activity, Activity::of(ActivityKind::Offline));
    assert_eq!(p.since, 700);
    assert!(p.manual.is_none(), "must not reveal that stealth is on");
    assert!(p.underlying.is_none() && p.now_playing.is_none() && p.discord.is_none());
    assert!(p.primary_device.is_none());
    assert!(!p.pokeable);
    assert_eq!(p.devices.len(), 2);
    for d in &p.devices {
        assert!(!d.online && !d.primary);
        assert_eq!(d.state, DeviceState::default());
        assert!(d.last_seen <= 700);
    }
    let json = serde_json::to_string(&p).unwrap();
    for leak in ["VS Code", "main.rs", "Song", "General", "stealth", "隐身"] {
        assert!(
            !json.contains(leak),
            "public stealth JSON leaked {leak:?}: {json}"
        );
    }
}

#[test]
fn sse_event_wire_format_and_redaction() {
    let ev = SseEvent::Viewers { count: 3 };
    assert_eq!(ev.name(), "viewers");
    assert_eq!(
        serde_json::to_value(&ev).unwrap(),
        json!({ "type": "viewers", "data": { "count": 3 } })
    );
    let state = SseEvent::State(Box::new(sample_view()));
    assert_eq!(state.name(), "state");
    let SseEvent::State(p) = state.for_audience(Audience::Public) else {
        panic!()
    };
    assert!(p.activity.context.is_none());
    let back: SseEvent = serde_json::from_str(&serde_json::to_string(&state).unwrap()).unwrap();
    assert_eq!(back, state);
    let poke = SseEvent::Poke(Poke { at: 5, from: None });
    assert_eq!(
        serde_json::to_value(&poke).unwrap(),
        json!({ "type": "poke", "data": { "at": 5 } })
    );
}

#[test]
fn enums_serialize_snake_case() {
    assert_eq!(
        serde_json::to_value(ActivityKind::LateNightScrolling).unwrap(),
        json!("late_night_scrolling")
    );
    assert_eq!(
        serde_json::to_value(PrimaryReason::ActiveMobile).unwrap(),
        json!("active_mobile")
    );
    assert_eq!(
        serde_json::to_value(DiscordStatus::Dnd).unwrap(),
        json!("dnd")
    );
}

#[test]
fn discord_helpers() {
    let mut d = DiscordPresence {
        status: DiscordStatus::Online,
        activities: vec![
            DiscordActivity {
                kind: DiscordActivityKind::Listening,
                name: "Spotify".into(),
                details: None,
                state: None,
                started_at: None,
            },
            DiscordActivity {
                kind: DiscordActivityKind::Playing,
                name: "Elden Ring".into(),
                details: None,
                state: None,
                started_at: None,
            },
        ],
        voice: Some(DiscordVoice::default()),
        updated_at: 0,
    };
    assert_eq!(d.game().unwrap().name, "Elden Ring");
    assert!(d.in_voice());
    d.status = DiscordStatus::Offline;
    assert!(d.game().is_none());
    assert!(!d.in_voice());
}

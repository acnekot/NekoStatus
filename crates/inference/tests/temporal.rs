//! Hysteresis, deep flow and manual overrides — anything time/state dependent.

mod common;

use common::*;
use nekostatus_protocol::*;

const S: i64 = 1000;
const MIN: i64 = 60 * S;

// ---------- hysteresis --------------------------------------------------------

#[test]
fn brief_switch_does_not_flicker() {
    let mut e = engine();
    let t0 = noon();
    let v = step(&mut e, t0, &[coding_mac(t0)], None, None);
    assert_eq!(v.activity.kind, ActivityKind::Coding);
    let v = step(&mut e, t0 + 3 * S, &[browsing_mac(t0 + 3 * S)], None, None);
    assert_eq!(
        v.activity.kind,
        ActivityKind::Coding,
        "pending, still coding"
    );
    let v = step(&mut e, t0 + 8 * S, &[browsing_mac(t0 + 8 * S)], None, None);
    assert_eq!(v.activity.kind, ActivityKind::Coding, "5s < 10s");
    let v = step(&mut e, t0 + 9 * S, &[coding_mac(t0 + 9 * S)], None, None);
    assert_eq!(v.activity.kind, ActivityKind::Coding);
    assert_eq!(v.since, t0, "since untouched by the blip");
    // A fresh blip restarts the pending timer.
    let v = step(
        &mut e,
        t0 + 15 * S,
        &[browsing_mac(t0 + 15 * S)],
        None,
        None,
    );
    assert_eq!(v.activity.kind, ActivityKind::Coding);
    let v = step(
        &mut e,
        t0 + 24 * S,
        &[browsing_mac(t0 + 24 * S)],
        None,
        None,
    );
    assert_eq!(v.activity.kind, ActivityKind::Coding, "9s after restart");
}

#[test]
fn sustained_switch_commits_after_10s_with_true_start_time() {
    let mut e = engine();
    let t0 = noon();
    step(&mut e, t0, &[coding_mac(t0)], None, None);
    let t1 = t0 + 60 * S;
    step(&mut e, t1, &[browsing_mac(t1)], None, None);
    let v = step(&mut e, t1 + 9_999, &[browsing_mac(t1 + 9_999)], None, None);
    assert_eq!(v.activity.kind, ActivityKind::Coding);
    let v = step(
        &mut e,
        t1 + 10 * S,
        &[browsing_mac(t1 + 10 * S)],
        None,
        None,
    );
    assert_eq!(v.activity.kind, ActivityKind::Researching);
    assert_eq!(v.since, t1, "since = when the switch actually began");
}

#[test]
fn same_kind_app_change_is_immediate_and_keeps_since() {
    let mut e = engine();
    let t0 = noon();
    step(&mut e, t0, &[coding_mac(t0)], None, None);
    let t1 = t0 + 2 * S;
    let v = step(
        &mut e,
        t1,
        &[mac(t1).fg("com.mitchellh.ghostty", "Ghostty")],
        None,
        None,
    );
    assert_eq!(v.activity.kind, ActivityKind::Coding);
    assert_eq!(v.activity.detail.as_deref(), Some("Ghostty"));
    assert_eq!(v.since, t0);
}

#[test]
fn switching_to_private_is_immediate() {
    let mut e = engine();
    let t0 = noon();
    step(&mut e, t0, &[coding_mac(t0)], None, None);
    let v = step(&mut e, t0 + S, &[mac(t0 + S).private_fg()], None, None);
    assert_eq!(v.activity.kind, ActivityKind::Private);
    assert_eq!(v.since, t0 + S);
}

#[test]
fn going_offline_and_coming_back_are_immediate() {
    let mut e = engine();
    let t0 = noon();
    let dev = coding_mac(t0);
    step(&mut e, t0, std::slice::from_ref(&dev), None, None);
    // server tick, no new heartbeat
    let t1 = t0 + 91 * S;
    let v = step(&mut e, t1, std::slice::from_ref(&dev), None, None);
    assert_eq!(v.activity.kind, ActivityKind::Offline);
    assert_eq!(v.since, t1);
    let t2 = t1 + 60 * S;
    let v = step(&mut e, t2, &[browsing_mac(t2)], None, None);
    assert_eq!(v.activity.kind, ActivityKind::Researching);
    assert_eq!(v.since, t2);
}

#[test]
fn restore_seeds_committed_state() {
    let mut e = engine();
    let t0 = noon();
    e.restore(Activity::of(ActivityKind::Researching), t0 - 600 * S);
    let v = step(&mut e, t0, &[browsing_mac(t0)], None, None);
    assert_eq!(v.since, t0 - 600 * S);
    e.reset();
    let v = step(&mut e, t0, &[browsing_mac(t0)], None, None);
    assert_eq!(v.since, t0);
}

// ---------- deep flow -----------------------------------------------------------

fn code_for(e: &mut nekostatus_inference::Engine, from: i64, minutes: i64) -> InferredView {
    let mut v = None;
    for m in 0..=minutes {
        let t = from + m * MIN;
        v = Some(step(e, t, &[coding_mac(t)], None, None));
    }
    v.unwrap()
}

fn browse_for(e: &mut nekostatus_inference::Engine, from: i64, minutes: i64) {
    for m in 0..=minutes {
        let t = from + m * MIN;
        step(e, t, &[browsing_mac(t)], None, None);
    }
}

#[test]
fn coding_44_minutes_is_not_yet_deep_flow() {
    let mut e = engine();
    let v = code_for(&mut e, noon(), 44);
    assert_eq!(v.activity.kind, ActivityKind::Coding);
}

#[test]
fn coding_45_minutes_becomes_deep_flow() {
    let mut e = engine();
    let t0 = noon();
    let v = code_for(&mut e, t0, 45);
    assert_eq!(v.activity.kind, ActivityKind::DeepFlow);
    assert_eq!(v.activity.label, "深度心流中 · 已专注 45 分钟");
    assert_eq!(v.activity.detail.as_deref(), Some("VS Code"));
    assert_eq!(v.since, t0, "upgrade keeps the coding start time");
}

#[test]
fn short_research_break_keeps_streak() {
    let mut e = engine();
    let t0 = noon();
    code_for(&mut e, t0, 30);
    browse_for(&mut e, t0 + 31 * MIN, 3); // 31..34, within 5 min grace
    let v = code_for(&mut e, t0 + 35 * MIN, 11); // until 46
    assert_eq!(v.activity.kind, ActivityKind::DeepFlow);
    assert!(v.activity.label.contains("46"));
}

#[test]
fn long_break_resets_streak() {
    let mut e = engine();
    let t0 = noon();
    code_for(&mut e, t0, 30);
    browse_for(&mut e, t0 + 31 * MIN, 9); // 31..40, > grace
    let v = code_for(&mut e, t0 + 41 * MIN, 30); // until 71, but streak restarted at 41
    assert_eq!(v.activity.kind, ActivityKind::Coding);
}

// ---------- manual overrides ---------------------------------------------------

#[test]
fn stealth_friend_sees_truth_public_sees_offline() {
    let now = noon();
    let m = ManualOverride::new(OverrideMode::Stealth, now - 5 * MIN);
    let v = once_with(now, &[coding_mac(now)], None, Some(&m));
    assert_eq!(v.activity.kind, ActivityKind::Stealth);
    assert_eq!(v.underlying.as_ref().unwrap().kind, ActivityKind::Coding);
    assert_eq!(v.since, now - 5 * MIN);
    assert!(!v.pokeable);

    let p = v.redact_for_public();
    assert_eq!(p.presence, Presence::Offline);
    assert_eq!(p.activity.kind, ActivityKind::Offline);
    assert!(p.manual.is_none() && p.underlying.is_none() && p.now_playing.is_none());
    assert!(
        p.devices
            .iter()
            .all(|d| !d.online && d.state.foreground.is_none())
    );
}

#[test]
fn override_beats_discord_voice() {
    let now = noon();
    let d = discord_voice("General", "Cat Club");
    let m = ManualOverride::new(OverrideMode::Stealth, now);
    let v = once_with(now, &[coding_mac(now)], Some(&d), Some(&m));
    assert_eq!(v.activity.kind, ActivityKind::Stealth);
    assert_eq!(v.underlying.unwrap().kind, ActivityKind::DiscordVoice);
    let m = ManualOverride::new(OverrideMode::Focus, now);
    let v = once_with(now, &[coding_mac(now)], Some(&d), Some(&m));
    assert_eq!(v.activity.kind, ActivityKind::Focus);
}

#[test]
fn focus_is_dnd_and_not_pokeable() {
    let now = noon();
    let m = ManualOverride::new(OverrideMode::Focus, now);
    let v = once_with(now, &[coding_mac(now)], None, Some(&m));
    assert_eq!(v.presence, Presence::Dnd);
    assert_eq!(v.activity.label, "专注中，请勿打扰");
    assert_eq!(v.activity.emoji, "🎯");
    assert!(!v.pokeable);
    // Public sees focus too (it is not secret), but not the underlying work.
    let p = v.redact_for_public();
    assert_eq!(p.activity.kind, ActivityKind::Focus);
    assert!(p.underlying.is_none());
    let m = ManualOverride::new(OverrideMode::Focus, now).with_text("考试周，勿扰");
    let v = once_with(now, &[coding_mac(now)], None, Some(&m));
    assert_eq!(v.activity.label, "考试周，勿扰");
}

#[test]
fn custom_text_and_emoji() {
    let now = noon();
    let mut m = ManualOverride::new(OverrideMode::Custom, now).with_text("在猫咖撸猫");
    m.emoji = Some("🐈".into());
    let v = once_with(now, &[coding_mac(now)], None, Some(&m));
    assert_eq!(v.activity.kind, ActivityKind::Custom);
    assert_eq!(v.activity.label, "在猫咖撸猫");
    assert_eq!(v.activity.emoji, "🐈");
    assert_eq!(v.presence, Presence::Online, "custom keeps real presence");
    assert!(v.pokeable);
}

#[test]
fn custom_without_text_falls_back_to_real_label() {
    let now = noon();
    let m = ManualOverride::new(OverrideMode::Custom, now).with_text("   ");
    let v = once_with(now, &[coding_mac(now)], None, Some(&m));
    assert_eq!(v.activity.label, "正在写代码");
    assert_eq!(v.activity.emoji, "💻");
}

#[test]
fn expired_and_auto_overrides_are_ignored() {
    let now = noon();
    let m = ManualOverride::new(OverrideMode::Stealth, now - 10 * MIN).expiring_at(now);
    let v = once_with(now, &[coding_mac(now)], None, Some(&m));
    assert_eq!(v.activity.kind, ActivityKind::Coding);
    assert!(v.manual.is_none() && v.underlying.is_none());
    let m = ManualOverride::new(OverrideMode::Auto, now);
    let v = once_with(now, &[coding_mac(now)], None, Some(&m));
    assert_eq!(v.activity.kind, ActivityKind::Coding);
}

#[test]
fn toggling_override_does_not_disturb_underlying_timeline() {
    let mut e = engine();
    let t0 = noon();
    step(&mut e, t0, &[coding_mac(t0)], None, None);
    let t1 = t0 + 5 * MIN;
    let m = ManualOverride::new(OverrideMode::Stealth, t1);
    let v = step(&mut e, t1, &[coding_mac(t1)], None, Some(&m));
    assert_eq!(v.since, t1);
    let t2 = t1 + 5 * MIN;
    let v = step(&mut e, t2, &[coding_mac(t2)], None, None);
    assert_eq!(v.activity.kind, ActivityKind::Coding);
    assert_eq!(v.since, t0, "real activity started at t0 all along");
}

#[test]
fn stealth_while_offline_still_masks() {
    let now = noon();
    let m = ManualOverride::new(OverrideMode::Stealth, now);
    let v = once_with(now, &[coding_mac(now - 600_000)], None, Some(&m));
    assert_eq!(v.underlying.unwrap().kind, ActivityKind::Offline);
}

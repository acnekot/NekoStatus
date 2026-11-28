use nekostatus_privacy::*;
use nekostatus_protocol::{AppCategory, NetworkZone};

const EXAMPLE: &str = include_str!("../../../config/privacy.example.toml");

fn engine() -> PrivacyEngine {
    PrivacyEngine::from_toml(EXAMPLE).expect("example config parses")
}

fn raw(id: &str, name: &str, title: &str) -> RawForeground {
    RawForeground::new(id, name).title(title)
}

#[test]
fn unknown_app_never_reports_title() {
    let s = engine().sanitize_foreground(&raw("com.random.App", "Random", "secret plans.docx"));
    assert_eq!(s.decision, Decision::AppOnly);
    assert_eq!(s.app.title, None);
    assert_eq!(s.app.app_name, "Random");
    assert!(!s.app.private);
}

#[test]
fn default_engine_has_empty_allow_list() {
    let s = PrivacyEngine::default().sanitize_foreground(&raw(
        "com.microsoft.VSCode",
        "Code",
        "main.rs",
    ));
    assert_eq!(s.decision, Decision::AppOnly);
    assert!(s.app.title.is_none());
}

#[test]
fn allow_listed_app_reports_title_and_category() {
    let s =
        engine().sanitize_foreground(&raw("com.microsoft.VSCode", "Code", "main.rs — nekostatus"));
    assert_eq!(s.decision, Decision::TitleAllowed);
    assert_eq!(s.app.title.as_deref(), Some("main.rs — nekostatus"));
    assert_eq!(s.app.category, Some(AppCategory::Coding));
}

#[test]
fn allow_wildcard_and_title_false() {
    let e = engine();
    let s = e.sanitize_foreground(&raw("com.jetbrains.rustrover", "RustRover", "lib.rs"));
    assert_eq!(s.decision, Decision::TitleAllowed);
    let s = e.sanitize_foreground(&raw("com.spotify.client", "Spotify", "Artist - Song"));
    assert_eq!(s.decision, Decision::AppOnly);
    assert_eq!(s.app.category, Some(AppCategory::Music));
}

#[test]
fn strict_mode_suppresses_all_titles() {
    let mut e = engine();
    e.set_strict(true);
    assert!(e.is_strict());
    let s = e.sanitize_foreground(&raw("com.microsoft.VSCode", "Code", "main.rs"));
    assert_eq!(s.decision, Decision::AppOnly);
    assert!(s.app.title.is_none());
    // Category hints still work in strict mode.
    assert_eq!(s.app.category, Some(AppCategory::Coding));
}

#[test]
fn password_managers_show_name_without_title() {
    let e = engine();
    for (id, name) in [
        ("com.1password.1password", "1Password"),
        ("com.bitwarden.desktop", "Bitwarden"),
        ("org.keepassxc.keepassxc", "KeePassXC"),
        ("com.apple.keychainaccess", "Keychain Access"),
        ("com.x8bit.bitwarden", "Bitwarden"),
    ] {
        let s = e.sanitize_foreground(&raw(id, name, "Vault — all items"));
        assert_eq!(
            s.decision,
            Decision::Sensitive(PrivateReason::PasswordManager),
            "{id}"
        );
        assert_eq!(s.app.app_name, name);
        assert!(s.app.title.is_none());
        assert!(!s.app.private);
    }
}

#[test]
fn banking_and_chat_show_name_without_title() {
    let e = engine();
    let s = e.sanitize_foreground(&raw("com.cmbchina.Bank", "招商银行", "转账"));
    assert_eq!(s.decision, Decision::Sensitive(PrivateReason::Finance));
    let s = e.sanitize_foreground(&raw("com.eg.android.AlipayGphone", "支付宝", ""));
    assert_eq!(s.decision, Decision::Sensitive(PrivateReason::Finance));
    let s = e.sanitize_foreground(&raw("com.tencent.xinWeChat", "微信", "小明"));
    assert_eq!(s.decision, Decision::Sensitive(PrivateReason::Chat));
    assert!(s.app.title.is_none());
    assert_eq!(s.app.app_name, "微信");
    let s = e.sanitize_foreground(&raw("org.telegram.messenger", "Telegram", "Alice"));
    assert_eq!(s.decision, Decision::Sensitive(PrivateReason::Chat));
}

#[test]
fn sensitive_titles_stay_hidden_even_when_allow_listed() {
    let e = PrivacyEngine::from_toml(
        r#"
[[allow]]
app = "com.tencent.xinWeChat"
"#,
    )
    .unwrap();
    let s = e.sanitize_foreground(&raw("com.tencent.xinWeChat", "微信", "小明"));
    assert!(s.app.title.is_none());
    assert_eq!(s.decision, Decision::Sensitive(PrivateReason::Chat));
}

#[test]
fn incognito_windows_hide_the_title() {
    let e = engine();
    for title in [
        "New Tab - Google Chrome (Incognito)",
        "Mozilla Firefox Private Browsing",
        "InPrivate - Microsoft Edge",
        "新标签页 - 无痕模式",
        "隐身窗口",
    ] {
        let s = e.sanitize_foreground(&raw("com.google.Chrome", "Chrome", title));
        assert_eq!(
            s.decision,
            Decision::Sensitive(PrivateReason::Incognito),
            "{title}"
        );
        assert_eq!(s.app.app_name, "Chrome");
        assert!(s.app.title.is_none());
    }
    let mut r = RawForeground::new("org.mozilla.firefox", "Firefox");
    r.incognito = true;
    assert_eq!(
        e.sanitize_foreground(&r).decision,
        Decision::Sensitive(PrivateReason::Incognito)
    );
}

#[test]
fn custom_rules_from_toml() {
    let e = engine();
    // app-only rule
    let s = e.sanitize_foreground(&raw("com.example.diary", "Diary", "Day 1"));
    assert_eq!(s.decision, Decision::Private(PrivateReason::Custom));
    // title-only regex, applies to any app
    let s = e.sanitize_foreground(&raw("com.microsoft.VSCode", "Code", "2026 工资.xlsx"));
    assert_eq!(s.decision, Decision::Private(PrivateReason::Custom));
    // app + title must both match
    let s = e.sanitize_foreground(&raw("com.google.Chrome", "Chrome", "Inbox - Gmail"));
    assert_eq!(s.decision, Decision::Private(PrivateReason::Chat));
    let s = e.sanitize_foreground(&raw("org.mozilla.firefox", "Firefox", "Inbox - Gmail"));
    assert_eq!(s.decision, Decision::AppOnly);
}

#[test]
fn builtin_rules_can_be_disabled() {
    let e = PrivacyEngine::from_toml("use_builtin_rules = false").unwrap();
    let s = e.sanitize_foreground(&raw("com.1password.1password", "1Password", "x"));
    assert_eq!(s.decision, Decision::AppOnly);
}

#[test]
fn titles_are_cleaned() {
    let e = PrivacyEngine::from_toml(
        r#"
        max_title_len = 10
        [[allow]]
        app = "mail*"
        "#,
    )
    .unwrap();
    let s = e.sanitize_foreground(&raw("mailapp", "Mail", "  hi   cat@example.com  "));
    assert_eq!(s.app.title.as_deref(), Some("hi [email]"));
    let s = e.sanitize_foreground(&raw("mailapp", "Mail", "abcdefghijklmnop"));
    assert_eq!(s.app.title.as_deref(), Some("abcdefghi…"));
    assert_eq!(s.app.title.as_ref().unwrap().chars().count(), 10);
    let s = e.sanitize_foreground(&raw("mailapp", "Mail", "   "));
    assert_eq!(s.decision, Decision::AppOnly);
}

#[test]
fn empty_app_name_falls_back_to_id() {
    let s = engine().sanitize_foreground(&RawForeground::new("kitty", ""));
    assert_eq!(s.app.app_name, "kitty");
}

#[test]
fn ssid_never_leaks_only_zone() {
    let e = engine();
    assert_eq!(e.map_network(Some("Neko-Home-5G")), NetworkZone::Home);
    assert_eq!(e.map_network(Some("corp-wifi")), NetworkZone::Work);
    assert_eq!(e.map_network(Some("Starbucks")), NetworkZone::Away);
    assert_eq!(e.map_network(Some("  ")), NetworkZone::Away);
    assert_eq!(e.map_network(None), NetworkZone::Away);
}

#[test]
fn invalid_configs_are_rejected() {
    assert!(matches!(
        PrivacyEngine::from_toml("[[deny]]\ntitle = \"(unclosed\""),
        Err(PrivacyError::Regex { .. })
    ));
    assert!(matches!(
        PrivacyEngine::from_toml("[[deny]]\nreason = \"custom\""),
        Err(PrivacyError::EmptyDenyRule(0))
    ));
    assert!(matches!(
        PrivacyEngine::from_toml("unknown_key = 1"),
        Err(PrivacyError::Toml(_))
    ));
}

#[test]
fn decision_serializes_for_ui() {
    assert_eq!(
        serde_json::to_string(&Decision::Private(PrivateReason::Incognito)).unwrap(),
        r#"{"decision":"private","reason":"incognito"}"#
    );
    assert_eq!(
        serde_json::to_string(&Decision::AppOnly).unwrap(),
        r#"{"decision":"app_only"}"#
    );
}

#[test]
fn category_hint_is_kept_unless_rule_overrides() {
    let mut r = RawForeground::new("eldenring", "ELDEN RING");
    r.category_hint = Some(AppCategory::Game);
    assert_eq!(
        engine().sanitize_foreground(&r).app.category,
        Some(AppCategory::Game)
    );
    let mut r = RawForeground::new("com.spotify.client", "Spotify");
    r.category_hint = Some(AppCategory::Game);
    assert_eq!(
        engine().sanitize_foreground(&r).app.category,
        Some(AppCategory::Music)
    );
}

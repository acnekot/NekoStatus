//! End-to-end API tests against an in-memory database.

use axum::Router;
use axum::body::Body;
use axum::http::{Request, StatusCode, header};
use http_body_util::BodyExt;
use nekostatus_protocol::*;
use nekostatus_server::{AppState, Config, auth, db};
use serde_json::{Value, json};
use tower::ServiceExt;

const ADMIN: &str = "admin-secret";
const FRIEND: &str = "friend-key";
const MAC: &str = "tok-mac";
const PHONE: &str = "tok-phone";

async fn setup() -> (Router, AppState) {
    let mut cfg = Config {
        database: ":memory:".into(),
        admin_token: Some(ADMIN.into()),
        friend_keys: vec![FRIEND.into()],
        ..Default::default()
    };
    cfg.inference.utc_offset_secs = 8 * 3600;
    let (app, st) = nekostatus_server::build(cfg).await.unwrap();
    for (id, platform, tok) in [
        ("mac", Platform::Macos, MAC),
        ("phone", Platform::Android, PHONE),
    ] {
        db::insert_device(&st.db, id, id, platform, &auth::sha256_hex(tok), 0)
            .await
            .unwrap();
    }
    (app, st)
}

async fn call(app: &Router, req: Request<Body>) -> (StatusCode, Value) {
    let res = app.clone().oneshot(req).await.unwrap();
    let status = res.status();
    let bytes = res.into_body().collect().await.unwrap().to_bytes();
    let v = serde_json::from_slice(&bytes)
        .unwrap_or(Value::String(String::from_utf8_lossy(&bytes).into()));
    (status, v)
}

fn post(uri: &str, token: Option<&str>, body: Value) -> Request<Body> {
    let mut b = Request::post(uri).header(header::CONTENT_TYPE, "application/json");
    if let Some(t) = token {
        b = b.header(header::AUTHORIZATION, format!("Bearer {t}"));
    }
    b.body(Body::from(body.to_string())).unwrap()
}

fn get(uri: &str) -> Request<Body> {
    Request::get(uri).body(Body::empty()).unwrap()
}

fn coding_hb() -> Value {
    json!({
        "platform": "macos", "sent_at": 0, "device_name": "MacBook Pro",
        "foreground": {"app_id": "com.microsoft.VSCode", "app_name": "VS Code", "title": "main.rs — nekostatus"},
        "apps": [
            {"app_id": "com.microsoft.VSCode", "app_name": "VS Code", "title": "main.rs — nekostatus", "focused": true},
            {"app_id": "steam_app_1245620", "app_name": "ELDEN RING"}
        ],
        "idle_secs": 1,
        "network": "home",
        "battery": {"percent": 80, "charging": true, "watts": 30.5}
    })
}

#[tokio::test]
async fn heartbeat_requires_valid_device_token() {
    let (app, _) = setup().await;
    let (s, _) = call(&app, post("/api/v1/heartbeat", None, coding_hb())).await;
    assert_eq!(s, StatusCode::UNAUTHORIZED);
    let (s, _) = call(&app, post("/api/v1/heartbeat", Some("nope"), coding_hb())).await;
    assert_eq!(s, StatusCode::UNAUTHORIZED);
    let (s, _) = call(&app, post("/api/v1/heartbeat", Some(ADMIN), coding_hb())).await;
    assert_eq!(s, StatusCode::UNAUTHORIZED, "admin token is not a device");
    let (s, v) = call(&app, post("/api/v1/heartbeat", Some(MAC), coding_hb())).await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(v["device_id"], "mac");
    assert_eq!(v["primary_device"], "mac");
    let (s, _) = call(
        &app,
        post("/api/v1/heartbeat", Some(MAC), json!({"bogus": 1})),
    )
    .await;
    assert_eq!(s, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn token_hashes_only_are_stored() {
    let (_, st) = setup().await;
    let rows = db::list_devices(&st.db).await.unwrap();
    assert!(
        rows.iter()
            .all(|r| r.token_hash.len() == 64 && r.token_hash != MAC && r.token_hash != PHONE)
    );
}

#[tokio::test]
async fn state_is_redacted_for_public_and_full_for_friends() {
    let (app, _) = setup().await;
    call(&app, post("/api/v1/heartbeat", Some(MAC), coding_hb())).await;

    let (_, public) = call(&app, get("/api/v1/state")).await;
    assert_eq!(public["audience"], "public");
    assert_eq!(public["activity"]["kind"], "coding");
    assert_eq!(public["activity"]["detail"], "VS Code");
    let mac = &public["devices"][0];
    assert_eq!(mac["name"], "MacBook Pro");
    assert!(mac["foreground"].get("title").is_none());
    assert!(mac.get("network").is_none());
    assert!(mac["battery"].get("watts").is_none());
    assert!(public["activity"].get("context").is_none());

    let (_, friend) = call(&app, get(&format!("/api/v1/state?key={FRIEND}"))).await;
    assert_eq!(friend["audience"], "friend");
    assert_eq!(
        friend["devices"][0]["foreground"]["title"],
        "main.rs — nekostatus"
    );
    assert_eq!(friend["activity"]["context"], "main.rs — nekostatus");

    // App list: categories filled in server-side, titles friend-only.
    let apps = &friend["devices"][0]["apps"];
    assert_eq!(apps[0]["focused"], true);
    assert_eq!(apps[0]["category"], "coding");
    assert_eq!(apps[1]["category"], "game");
    assert_eq!(apps[0]["title"], "main.rs — nekostatus");
    assert!(public["devices"][0]["apps"][0].get("title").is_none());
    assert_eq!(public["devices"][0]["apps"][1]["app_name"], "ELDEN RING");

    let (_, wrong) = call(&app, get("/api/v1/state?key=guess")).await;
    assert_eq!(wrong["audience"], "public");
}

#[tokio::test]
async fn override_auth_and_stealth() {
    let (app, _) = setup().await;
    call(&app, post("/api/v1/heartbeat", Some(MAC), coding_hb())).await;

    let (s, _) = call(
        &app,
        post("/api/v1/override", None, json!({"mode": "stealth"})),
    )
    .await;
    assert_eq!(s, StatusCode::UNAUTHORIZED);
    let (s, _) = call(
        &app,
        post("/api/v1/override", Some("bad"), json!({"mode": "stealth"})),
    )
    .await;
    assert_eq!(s, StatusCode::FORBIDDEN);

    let (s, v) = call(
        &app,
        post("/api/v1/override", Some(ADMIN), json!({"mode": "stealth"})),
    )
    .await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(v["activity"]["kind"], "stealth");
    assert_eq!(v["underlying"]["kind"], "coding");

    let (_, public) = call(&app, get("/api/v1/state")).await;
    assert_eq!(public["presence"], "offline");
    assert_eq!(public["activity"]["kind"], "offline");
    assert!(public["manual"].is_null());
    assert!(!public.to_string().contains("VS Code"));

    // Heartbeat ack tells agents stealth is on (e.g. to clear Discord RPC).
    let (_, ack) = call(&app, post("/api/v1/heartbeat", Some(MAC), coding_hb())).await;
    assert_eq!(ack["manual"]["mode"], "stealth");

    // A device token may clear it.
    let (s, v) = call(
        &app,
        post("/api/v1/override", Some(MAC), json!({"mode": "auto"})),
    )
    .await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(v["activity"]["kind"], "coding");
    assert!(v["manual"].is_null());
}

#[tokio::test]
async fn custom_override_is_sanitized_and_expires() {
    let (app, _) = setup().await;
    call(&app, post("/api/v1/heartbeat", Some(MAC), coding_hb())).await;
    let long = "喵".repeat(200);
    let (_, v) = call(
        &app,
        post(
            "/api/v1/override",
            Some(ADMIN),
            json!({"mode": "custom", "text": long, "emoji": "🐈", "duration_secs": 60}),
        ),
    )
    .await;
    assert_eq!(v["activity"]["kind"], "custom");
    assert_eq!(v["activity"]["label"].as_str().unwrap().chars().count(), 64);
    assert_eq!(v["activity"]["emoji"], "🐈");
    let exp = v["manual"]["expires_at"].as_i64().unwrap();
    let set = v["manual"]["set_at"].as_i64().unwrap();
    assert_eq!(exp - set, 60_000);
}

#[tokio::test]
async fn poke_is_rate_limited_and_blocked_in_focus() {
    let (app, _) = setup().await;
    call(&app, post("/api/v1/heartbeat", Some(MAC), coding_hb())).await;
    let (s, v) = call(
        &app,
        post("/api/v1/poke", None, json!({"from": "  小猫\u{7}  "})),
    )
    .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    let res = app
        .clone()
        .oneshot(post("/api/v1/poke", None, json!({})))
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::TOO_MANY_REQUESTS);
    assert!(res.headers().contains_key(header::RETRY_AFTER));

    call(
        &app,
        post("/api/v1/override", Some(ADMIN), json!({"mode": "focus"})),
    )
    .await;
    let (s, _) = call(&app, post("/api/v1/poke", None, json!({}))).await;
    assert_eq!(s, StatusCode::CONFLICT);
}

#[tokio::test]
async fn poke_when_offline_is_rejected() {
    let (app, _) = setup().await;
    let (s, _) = call(&app, post("/api/v1/poke", None, json!({}))).await;
    assert_eq!(s, StatusCode::CONFLICT);
}

#[tokio::test]
async fn history_records_and_merges() {
    let (app, st) = setup().await;
    call(&app, post("/api/v1/heartbeat", Some(MAC), coding_hb())).await;
    call(
        &app,
        post("/api/v1/override", Some(ADMIN), json!({"mode": "stealth"})),
    )
    .await;
    call(
        &app,
        post("/api/v1/override", Some(ADMIN), json!({"mode": "auto"})),
    )
    .await;

    let rows = db::log_range(&st.db, 0, i64::MAX).await.unwrap();
    let kinds: Vec<_> = rows.iter().map(|r| (r.public.kind, r.real.kind)).collect();
    assert_eq!(
        kinds,
        vec![
            (ActivityKind::Offline, ActivityKind::Offline),
            (ActivityKind::Coding, ActivityKind::Coding),
            (ActivityKind::Offline, ActivityKind::Coding),
            (ActivityKind::Coding, ActivityKind::Coding),
        ]
    );

    let (s, v) = call(&app, get("/api/v1/history")).await;
    assert_eq!(s, StatusCode::OK, "{v}");
    let h: HistoryResponse = serde_json::from_value(v).unwrap();
    assert_eq!(h.day_end - h.day_start, 86_400_000);
    for w in h.slices.windows(2) {
        assert!(w[0].end <= w[1].start);
        assert!(
            w[0].kind != w[1].kind || w[0].detail != w[1].detail,
            "adjacent merged"
        );
    }
    let (_, v) = call(&app, get(&format!("/api/v1/history?key={FRIEND}"))).await;
    let friend: HistoryResponse = serde_json::from_value(v).unwrap();
    assert!(
        friend
            .slices
            .iter()
            .all(|s| s.kind != ActivityKind::Stealth)
    );

    let (s, _) = call(&app, get("/api/v1/history?date=2026-02-30")).await;
    assert_eq!(s, StatusCode::BAD_REQUEST);
    let (s, v) = call(&app, get("/api/v1/history?date=2001-01-01")).await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(v["slices"], json!([]));
}

#[tokio::test]
async fn usage_is_accumulated() {
    let (_, st) = setup().await;
    let snap = DeviceSnapshot {
        id: "mac".into(),
        name: "mac".into(),
        platform: Platform::Macos,
        last_seen: 0,
        online: false,
        primary: false,
        state: DeviceState {
            foreground: Some(ForegroundApp::new("com.microsoft.VSCode", "VS Code")),
            ..Default::default()
        },
    };
    let t0 = nekostatus_server::state::now_ms();
    {
        let mut core = st.core.lock().unwrap();
        core.upsert_device(DeviceSnapshot {
            last_seen: t0,
            ..snap.clone()
        });
        core.evaluate(t0);
        core.upsert_device(DeviceSnapshot {
            last_seen: t0 + 30_000,
            ..snap.clone()
        });
        core.evaluate(t0 + 30_000);
    }
    st.flush(t0 + 30_000).await;
    let day = nekostatus_server::history::format_date(nekostatus_server::history::local_day(
        t0 + 30_000,
        8 * 3600,
    ));
    let top = db::top_apps(&st.db, &day, 5).await.unwrap();
    assert_eq!(top[0].app, "VS Code");
    assert_eq!(top[0].seconds, 30);
    assert_eq!(top[0].category, AppCategory::Coding);
}

#[tokio::test]
async fn badge_and_profile_and_static() {
    let (app, _) = setup().await;
    call(&app, post("/api/v1/heartbeat", Some(MAC), coding_hb())).await;
    let res = app.clone().oneshot(get("/api/badge.svg")).await.unwrap();
    assert_eq!(
        res.headers()[header::CONTENT_TYPE],
        "image/svg+xml; charset=utf-8"
    );
    let svg =
        String::from_utf8(res.into_body().collect().await.unwrap().to_bytes().to_vec()).unwrap();
    assert!(svg.starts_with("<svg") && svg.contains("正在写代码") && svg.contains("#22c55e"));

    let (_, p) = call(&app, get("/api/v1/profile")).await;
    assert_eq!(p["name"], "Neko");
    assert_eq!(p["friend"], false);
    assert_eq!(p["utc_offset_secs"], 28800);
    let (_, p) = call(&app, get(&format!("/api/v1/profile?key={FRIEND}"))).await;
    assert_eq!(p["friend"], true);

    let res = app.clone().oneshot(get("/some/spa/route")).await.unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    assert!(
        res.headers()[header::CONTENT_TYPE]
            .to_str()
            .unwrap()
            .starts_with("text/html")
    );
    let res = app.clone().oneshot(get("/api/unknown")).await.unwrap();
    assert_eq!(res.status(), StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn sse_sends_initial_state_and_viewers_then_live_updates() {
    let (app, st) = setup().await;
    let res = app.clone().oneshot(get("/api/v1/stream")).await.unwrap();
    assert_eq!(res.headers()[header::CONTENT_TYPE], "text/event-stream");
    let mut body = res.into_body();
    let mut text = String::new();
    while !text.contains("event: viewers") {
        let frame = body.frame().await.unwrap().unwrap();
        text.push_str(&String::from_utf8_lossy(frame.data_ref().unwrap()));
    }
    assert!(text.contains("event: state"));
    assert!(text.contains(r#""audience":"public""#));
    assert_eq!(st.viewers.load(std::sync::atomic::Ordering::Relaxed), 1);

    // A heartbeat produces a live state event.
    call(&app, post("/api/v1/heartbeat", Some(MAC), coding_hb())).await;
    let mut live = String::new();
    while !live.contains("coding") {
        let frame = body.frame().await.unwrap().unwrap();
        if let Some(d) = frame.data_ref() {
            live.push_str(&String::from_utf8_lossy(d));
        }
    }
    assert!(
        !live.contains("main.rs"),
        "public stream must not carry titles"
    );
    drop(body);
    assert_eq!(st.viewers.load(std::sync::atomic::Ordering::Relaxed), 0);
}

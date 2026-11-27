//! Agent runtime ⇄ real server, in-process. A fake collector stands in for
//! the platform-specific ones.

#![cfg(unix)]

use std::time::Duration;

use nekostatus_agent_core::control::{self, ControlRequest};
use nekostatus_agent_core::{AgentConfig, Collector, RawForeground, RawSnapshot, SignalSender};
use nekostatus_protocol::{ActivityKind, Audience, OverrideMode, Platform, Presence};

struct Fake;

impl Collector for Fake {
    fn platform(&self) -> Platform {
        Platform::Windows
    }
    fn device_name(&self) -> String {
        "Test PC".into()
    }
    fn start(&mut self, _: SignalSender) -> anyhow::Result<()> {
        Ok(())
    }
    fn sample(&mut self) -> RawSnapshot {
        RawSnapshot {
            foreground: Some(
                RawForeground::new("code", "Visual Studio Code").title("secret-project.rs"),
            ),
            idle_secs: 1,
            wifi: Some(Some("Neko-Home".into())),
            ..Default::default()
        }
    }
}

async fn wait_for<F: Fn() -> bool>(f: F) {
    for _ in 0..100 {
        if f() {
            return;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    panic!("condition not reached");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn agent_reports_and_obeys_control_commands() {
    // --- server ---
    let cfg = nekostatus_server::Config {
        database: ":memory:".into(),
        ..Default::default()
    };
    let (app, st) = nekostatus_server::build(cfg).await.unwrap();
    let token = "nekodev_e2e";
    nekostatus_server::db::insert_device(
        &st.db,
        "pc",
        "pc",
        Platform::Windows,
        &nekostatus_server::auth::sha256_hex(token),
        0,
    )
    .await
    .unwrap();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });

    // --- agent ---
    let dir = std::env::temp_dir().join(format!("neko-e2e-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let sock = dir.join("agent.sock").to_string_lossy().into_owned();
    let agent_cfg = AgentConfig::parse(&format!(
        r#"
        server = "http://{addr}"
        token = "{token}"
        control_socket = "{sock}"
        [privacy.network]
        home = ["Neko-*"]
        "#
    ))
    .unwrap();
    let agent = tokio::spawn(nekostatus_agent_core::run(agent_cfg, Fake));

    // Heartbeat arrives; the server infers coding.
    wait_for(|| st.view(Audience::Friend).devices.iter().any(|d| d.online)).await;
    let friend = st.view(Audience::Friend);
    assert_eq!(friend.activity.kind, ActivityKind::Coding);
    let pc = &friend.devices[0];
    assert_eq!(pc.name, "Test PC");
    // Default-deny: code is not allow-listed here, so no title even for friends.
    assert!(pc.state.foreground.as_ref().unwrap().title.is_none());
    assert_eq!(
        pc.state.network,
        Some(nekostatus_protocol::NetworkZone::Home)
    );
    let json = serde_json::to_string(&friend).unwrap();
    assert!(!json.contains("secret-project") && !json.contains("Neko-Home"));

    // Control socket: status.
    wait_for(|| std::path::Path::new(&sock).exists()).await;
    let resp = control::request(&sock, &ControlRequest::Status)
        .await
        .unwrap();
    let status = resp.status.unwrap();
    assert_eq!(status.device_id.as_deref(), Some("pc"));
    assert!(status.sent >= 1);

    // Control socket: stealth → public view goes dark.
    let req = ControlRequest::Override {
        mode: OverrideMode::Stealth,
        text: None,
        duration_secs: None,
    };
    let resp = control::request(&sock, &req).await.unwrap();
    assert!(resp.ok, "{:?}", resp.message);
    assert_eq!(st.view(Audience::Public).presence, Presence::Offline);
    assert_eq!(
        st.view(Audience::Friend).activity.kind,
        ActivityKind::Stealth
    );

    // Pause → status reflects it.
    control::request(&sock, &ControlRequest::Pause)
        .await
        .unwrap();
    let s = control::request(&sock, &ControlRequest::Status)
        .await
        .unwrap()
        .status
        .unwrap();
    assert!(s.paused);

    agent.abort();
    let _ = std::fs::remove_dir_all(dir);
}

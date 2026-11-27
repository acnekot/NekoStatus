//! Local control channel: a Unix socket (Linux/macOS/Android) or a named
//! pipe (Windows). One JSON request per line, one JSON response per line.
//! Used by `nekostatus-agent status | pause | stealth …` and the KernelSU
//! WebUI.

use nekostatus_protocol::{Heartbeat, ManualOverride, OverrideMode, UnixMillis};
use serde::{Deserialize, Serialize};
use tokio::io::{AsyncBufReadExt, AsyncRead, AsyncWrite, AsyncWriteExt, BufReader};
use tokio::sync::{mpsc, oneshot};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "cmd", rename_all = "snake_case")]
pub enum ControlRequest {
    Status,
    Pause,
    Resume,
    /// Send a heartbeat right now.
    Flush,
    Override {
        mode: OverrideMode,
        #[serde(default)]
        text: Option<String>,
        #[serde(default)]
        duration_secs: Option<u64>,
    },
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct AgentStatus {
    pub version: String,
    pub server: String,
    pub device_id: Option<String>,
    pub paused: bool,
    pub started_at: UnixMillis,
    pub last_ok_at: Option<UnixMillis>,
    pub last_error: Option<String>,
    pub sent: u64,
    pub primary_device: Option<String>,
    pub manual: Option<ManualOverride>,
    /// The sanitized heartbeat last sent — exactly what left this device.
    pub last_heartbeat: Option<Heartbeat>,
    pub discord: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ControlResponse {
    pub ok: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<AgentStatus>,
}

impl ControlResponse {
    pub fn ok(message: impl Into<String>) -> Self {
        Self {
            ok: true,
            message: Some(message.into()),
            status: None,
        }
    }
    pub fn err(message: impl Into<String>) -> Self {
        Self {
            ok: false,
            message: Some(message.into()),
            status: None,
        }
    }
}

pub type ControlMsg = (ControlRequest, oneshot::Sender<ControlResponse>);

async fn serve_conn<S: AsyncRead + AsyncWrite + Unpin>(stream: S, tx: mpsc::Sender<ControlMsg>) {
    let (r, mut w) = tokio::io::split(stream);
    let mut lines = BufReader::new(r).lines();
    while let Ok(Some(line)) = lines.next_line().await {
        let resp = match serde_json::from_str::<ControlRequest>(&line) {
            Ok(req) => {
                let (otx, orx) = oneshot::channel();
                if tx.send((req, otx)).await.is_err() {
                    ControlResponse::err("agent is shutting down")
                } else {
                    orx.await
                        .unwrap_or_else(|_| ControlResponse::err("no response"))
                }
            }
            Err(e) => ControlResponse::err(format!("bad request: {e}")),
        };
        let mut out = serde_json::to_string(&resp).unwrap_or_default();
        out.push('\n');
        if w.write_all(out.as_bytes()).await.is_err() {
            break;
        }
    }
}

/// Accept control connections forever.
#[cfg(unix)]
pub async fn serve(endpoint: String, tx: mpsc::Sender<ControlMsg>) -> anyhow::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    let path = std::path::Path::new(&endpoint);
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let _ = std::fs::remove_file(path);
    let listener = tokio::net::UnixListener::bind(path)?;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600))?;
    tracing::info!("control socket at {endpoint}");
    loop {
        let (stream, _) = listener.accept().await?;
        tokio::spawn(serve_conn(stream, tx.clone()));
    }
}

#[cfg(windows)]
pub async fn serve(endpoint: String, tx: mpsc::Sender<ControlMsg>) -> anyhow::Result<()> {
    use tokio::net::windows::named_pipe::ServerOptions;
    let mut server = ServerOptions::new()
        .first_pipe_instance(true)
        .create(&endpoint)?;
    tracing::info!("control pipe at {endpoint}");
    loop {
        server.connect().await?;
        let connected = server;
        server = ServerOptions::new().create(&endpoint)?;
        tokio::spawn(serve_conn(connected, tx.clone()));
    }
}

/// Send one request to a running agent.
pub async fn request(endpoint: &str, req: &ControlRequest) -> anyhow::Result<ControlResponse> {
    #[cfg(unix)]
    let stream = tokio::net::UnixStream::connect(endpoint)
        .await
        .map_err(|e| anyhow::anyhow!("agent not running? ({endpoint}: {e})"))?;
    #[cfg(windows)]
    let stream = {
        use tokio::net::windows::named_pipe::ClientOptions;
        let mut tries = 0;
        loop {
            match ClientOptions::new().open(endpoint) {
                Ok(c) => break c,
                Err(e) if e.raw_os_error() == Some(231) && tries < 20 => {
                    // ERROR_PIPE_BUSY
                    tries += 1;
                    tokio::time::sleep(std::time::Duration::from_millis(50)).await;
                }
                Err(e) => anyhow::bail!("agent not running? ({endpoint}: {e})"),
            }
        }
    };
    let (r, mut w) = tokio::io::split(stream);
    let mut line = serde_json::to_string(req)?;
    line.push('\n');
    w.write_all(line.as_bytes()).await?;
    let mut lines = BufReader::new(r).lines();
    let resp = lines
        .next_line()
        .await?
        .ok_or_else(|| anyhow::anyhow!("agent closed the connection"))?;
    Ok(serde_json::from_str(&resp)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn request_wire_format() {
        assert_eq!(
            serde_json::to_string(&ControlRequest::Status).unwrap(),
            r#"{"cmd":"status"}"#
        );
        let r: ControlRequest =
            serde_json::from_str(r#"{"cmd":"override","mode":"stealth"}"#).unwrap();
        assert_eq!(
            r,
            ControlRequest::Override {
                mode: OverrideMode::Stealth,
                text: None,
                duration_secs: None
            }
        );
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn unix_socket_roundtrip() {
        let dir = std::env::temp_dir().join(format!("neko-ctl-{}", std::process::id()));
        let ep = dir.join("a.sock").to_string_lossy().into_owned();
        let (tx, mut rx) = mpsc::channel::<ControlMsg>(4);
        tokio::spawn(serve(ep.clone(), tx));
        tokio::spawn(async move {
            while let Some((req, reply)) = rx.recv().await {
                let _ = reply.send(ControlResponse::ok(format!("{req:?}")));
            }
        });
        for _ in 0..50 {
            if std::path::Path::new(&ep).exists() {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
        let resp = request(&ep, &ControlRequest::Pause).await.unwrap();
        assert!(resp.ok);
        assert_eq!(resp.message.as_deref(), Some("Pause"));
        let _ = std::fs::remove_dir_all(dir);
    }
}

//! HTTP client for the server API (rustls + webpki roots, no system CAs).

use std::time::Duration;

use anyhow::{Context, bail};
use futures_util::StreamExt;
use nekostatus_protocol::{Heartbeat, HeartbeatAck, InferredView, OverrideRequest, SseEvent};
use tokio::sync::mpsc;

#[derive(Clone)]
pub struct ApiClient {
    http: reqwest::Client,
    base: String,
    token: String,
}

impl ApiClient {
    pub fn new(base: &str, token: &str) -> anyhow::Result<Self> {
        let http = reqwest::Client::builder()
            .user_agent(concat!("nekostatus-agent/", env!("CARGO_PKG_VERSION")))
            .connect_timeout(Duration::from_secs(10))
            .build()?;
        Ok(Self {
            http,
            base: base.trim_end_matches('/').to_owned(),
            token: token.to_owned(),
        })
    }

    pub async fn heartbeat(&self, hb: &Heartbeat) -> anyhow::Result<HeartbeatAck> {
        let res = self
            .http
            .post(format!("{}/api/v1/heartbeat", self.base))
            .bearer_auth(&self.token)
            .timeout(Duration::from_secs(15))
            .json(hb)
            .send()
            .await
            .context("sending heartbeat")?;
        let status = res.status();
        if !status.is_success() {
            let body = res.text().await.unwrap_or_default();
            bail!(
                "server answered {status}: {}",
                body.chars().take(200).collect::<String>()
            );
        }
        Ok(res.json().await?)
    }

    pub async fn set_override(&self, req: &OverrideRequest) -> anyhow::Result<InferredView> {
        let res = self
            .http
            .post(format!("{}/api/v1/override", self.base))
            .bearer_auth(&self.token)
            .timeout(Duration::from_secs(15))
            .json(req)
            .send()
            .await?;
        let status = res.status();
        if !status.is_success() {
            bail!("server answered {status}");
        }
        Ok(res.json().await?)
    }

    /// Follow the SSE stream (as a friend, via the device token) and forward
    /// every `state` payload. Reconnects with backoff until `tx` closes.
    pub async fn follow_state(&self, tx: mpsc::Sender<InferredView>) {
        let mut backoff = Duration::from_secs(2);
        while !tx.is_closed() {
            match self.stream_once(&tx).await {
                Ok(()) => backoff = Duration::from_secs(2),
                Err(e) => tracing::debug!("state stream: {e:#}"),
            }
            tokio::time::sleep(backoff).await;
            backoff = (backoff * 2).min(Duration::from_secs(60));
        }
    }

    async fn stream_once(&self, tx: &mpsc::Sender<InferredView>) -> anyhow::Result<()> {
        let res = self
            .http
            .get(format!("{}/api/v1/stream", self.base))
            .bearer_auth(&self.token)
            .send()
            .await?
            .error_for_status()?;
        let mut body = res.bytes_stream();
        let mut parser = SseParser::default();
        while let Some(chunk) = body.next().await {
            for (event, data) in parser.feed(&chunk?) {
                if event == "state"
                    && let Ok(SseEvent::State(v)) = serde_json::from_str::<SseEvent>(&data)
                    && tx.send(*v).await.is_err()
                {
                    return Ok(());
                }
            }
        }
        Ok(())
    }
}

/// Minimal incremental `text/event-stream` parser.
#[derive(Default)]
pub struct SseParser {
    buf: String,
    event: String,
    data: String,
}

impl SseParser {
    /// Feed bytes; returns completed `(event, data)` pairs.
    pub fn feed(&mut self, bytes: &[u8]) -> Vec<(String, String)> {
        self.buf.push_str(&String::from_utf8_lossy(bytes));
        let mut out = Vec::new();
        while let Some(pos) = self.buf.find('\n') {
            let line: String = self.buf.drain(..=pos).collect();
            let line = line.trim_end_matches(['\n', '\r']);
            if line.is_empty() {
                if !self.data.is_empty() {
                    let ev = if self.event.is_empty() {
                        "message".to_owned()
                    } else {
                        std::mem::take(&mut self.event)
                    };
                    out.push((ev, std::mem::take(&mut self.data)));
                }
                self.event.clear();
            } else if let Some(v) = line.strip_prefix("event:") {
                self.event = v.trim().to_owned();
            } else if let Some(v) = line.strip_prefix("data:") {
                if !self.data.is_empty() {
                    self.data.push('\n');
                }
                self.data.push_str(v.strip_prefix(' ').unwrap_or(v));
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sse_parser_handles_split_chunks_and_comments() {
        let mut p = SseParser::default();
        assert!(p.feed(b"event: state\ndata: {\"a\"").is_empty());
        let out = p.feed(b":1}\n\n: ping\n\nevent: viewers\r\ndata: 3\r\n\r\n");
        assert_eq!(
            out,
            vec![
                ("state".into(), "{\"a\":1}".into()),
                ("viewers".into(), "3".into())
            ]
        );
    }
}

//! Token hashing, generation and request authentication.

use std::net::{IpAddr, Ipv4Addr, SocketAddr};

use axum::extract::{ConnectInfo, FromRequestParts};
use axum::http::HeaderMap;
use axum::http::request::Parts;
use sha2::{Digest, Sha256};

use crate::state::AppState;

pub fn sha256_hex(s: &str) -> String {
    hex::encode(Sha256::digest(s.as_bytes()))
}

/// 32 random bytes, hex encoded, with a recognisable prefix.
pub fn generate_token(prefix: &str) -> String {
    let mut buf = [0u8; 32];
    getrandom::fill(&mut buf).expect("OS randomness");
    format!("{prefix}_{}", hex::encode(buf))
}

pub fn bearer(headers: &HeaderMap) -> Option<&str> {
    headers
        .get(axum::http::header::AUTHORIZATION)?
        .to_str()
        .ok()?
        .strip_prefix("Bearer ")
        .map(str::trim)
        .filter(|t| !t.is_empty())
}

/// Who is calling.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Caller {
    Anonymous,
    Friend,
    Device(String),
    Admin,
}

impl Caller {
    pub fn is_friend(&self) -> bool {
        !matches!(self, Caller::Anonymous)
    }

    pub fn can_override(&self) -> bool {
        matches!(self, Caller::Admin | Caller::Device(_))
    }
}

impl AppState {
    /// Resolve a caller from a Bearer token and/or `?key=`.
    pub fn identify(&self, headers: &HeaderMap, key: Option<&str>) -> Caller {
        if let Some(token) = bearer(headers) {
            let h = sha256_hex(token);
            if self.admin_hash.as_deref() == Some(h.as_str()) {
                return Caller::Admin;
            }
            if let Some(id) = self.device_for_hash(&h) {
                return Caller::Device(id);
            }
        }
        if let Some(k) = key.filter(|k| !k.is_empty())
            && self.friend_hashes.contains(&sha256_hex(k))
        {
            return Caller::Friend;
        }
        Caller::Anonymous
    }
}

/// Client IP: socket peer, or proxy headers when `trust_proxy` is on.
#[derive(Debug, Clone, Copy)]
pub struct ClientIp(pub IpAddr);

impl FromRequestParts<AppState> for ClientIp {
    type Rejection = std::convert::Infallible;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        if state.config.trust_proxy {
            let from_header = parts
                .headers
                .get("x-forwarded-for")
                .and_then(|v| v.to_str().ok())
                .and_then(|v| v.split(',').next())
                .or_else(|| parts.headers.get("x-real-ip").and_then(|v| v.to_str().ok()))
                .and_then(|v| v.trim().parse::<IpAddr>().ok());
            if let Some(ip) = from_header {
                return Ok(ClientIp(ip));
            }
        }
        let ip = parts
            .extensions
            .get::<ConnectInfo<SocketAddr>>()
            .map_or(IpAddr::V4(Ipv4Addr::LOCALHOST), |c| c.0.ip());
        Ok(ClientIp(ip))
    }
}

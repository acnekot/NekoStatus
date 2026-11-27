//! `GET /api/badge.svg` — a shields.io-style badge of the public state.

use axum::extract::State;
use axum::http::header;
use axum::response::IntoResponse;
use nekostatus_protocol::{Audience, Presence};

use crate::state::AppState;

fn text_width(s: &str) -> f64 {
    s.chars()
        .map(|c| if c.is_ascii() { 6.6 } else { 11.5 })
        .sum::<f64>()
}

fn escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

pub fn render_badge(name: &str, message: &str, presence: Presence) -> String {
    let color = match presence {
        Presence::Online => "#22c55e",
        Presence::Idle => "#f59e0b",
        Presence::Dnd => "#ef4444",
        Presence::Offline => "#9ca3af",
    };
    let lw = (text_width(name) + 16.0).round();
    let rw = (text_width(message) + 26.0).round();
    let w = lw + rw;
    let (name, message) = (escape(name), escape(message));
    let dot_x = lw + 10.0;
    let msg_x = lw + 18.0;
    format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="{w}" height="20" role="img" aria-label="{name}: {message}"><title>{name}: {message}</title><linearGradient id="g" x2="0" y2="100%"><stop offset="0" stop-color="#fff" stop-opacity=".08"/><stop offset="1" stop-opacity=".08"/></linearGradient><clipPath id="r"><rect width="{w}" height="20" rx="4" fill="#fff"/></clipPath><g clip-path="url(#r)"><rect width="{lw}" height="20" fill="#3f3f46"/><rect x="{lw}" width="{rw}" height="20" fill="#18181b"/><rect width="{w}" height="20" fill="url(#g)"/></g><circle cx="{dot_x}" cy="10" r="3.5" fill="{color}"/><g fill="#fff" font-family="-apple-system,BlinkMacSystemFont,'Segoe UI','PingFang SC','Noto Sans CJK SC',sans-serif" font-size="11"><text x="8" y="14">{name}</text><text x="{msg_x}" y="14">{message}</text></g></svg>"##
    )
}

pub async fn badge(State(st): State<AppState>) -> impl IntoResponse {
    let v = st.view(Audience::Public);
    let svg = render_badge(&st.config.profile.name, &v.activity.label, v.presence);
    (
        [
            (header::CONTENT_TYPE, "image/svg+xml; charset=utf-8"),
            (header::CACHE_CONTROL, "no-cache, max-age=30"),
        ],
        svg,
    )
}

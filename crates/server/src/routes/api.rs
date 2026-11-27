use std::time::Instant;

use axum::Json;
use axum::extract::{Query, State};
use axum::http::HeaderMap;
use nekostatus_protocol::{
    Audience, HeartbeatAck, HistoryResponse, InferredView, ManualOverride, OverrideMode,
    OverrideRequest, Poke, PokeRequest, Profile,
};
use serde::Deserialize;
use serde_json::{Value, json};

use super::ApiError;
use crate::auth::{Caller, ClientIp, bearer, sha256_hex};
use crate::db;
use crate::history::{build_slices, day_bounds, format_date, local_day, parse_date, totals};
use crate::state::{AppState, KV_MANUAL, now_ms};

#[derive(Debug, Default, Deserialize)]
pub struct KeyQuery {
    pub key: Option<String>,
}

fn audience_of(caller: &Caller) -> Audience {
    if caller.is_friend() {
        Audience::Friend
    } else {
        Audience::Public
    }
}

// POST /api/v1/heartbeat --------------------------------------------------------

pub async fn heartbeat(
    State(st): State<AppState>,
    headers: HeaderMap,
    body: Result<Json<nekostatus_protocol::Heartbeat>, axum::extract::rejection::JsonRejection>,
) -> Result<Json<HeartbeatAck>, ApiError> {
    // Authenticate before looking at the body.
    let token = bearer(&headers).ok_or(ApiError::Unauthorized)?;
    let id = st
        .lookup_device_by_hash(&sha256_hex(token))
        .await
        .ok_or(ApiError::Unauthorized)?;
    let Json(mut hb) = body.map_err(|e| ApiError::BadRequest(e.body_text()))?;
    hb.clamp_lengths();

    let now = now_ms();
    let snapshot = st
        .core
        .lock()
        .expect("lock")
        .apply_heartbeat(&id, hb, now)
        .ok_or(ApiError::Unauthorized)?;
    db::save_device_state(&st.db, &snapshot).await?;
    st.refresh(now).await;

    let view = st.view(Audience::Friend);
    Ok(Json(HeartbeatAck {
        device_id: id,
        server_time: now,
        primary_device: view.primary_device,
        manual: view.manual,
    }))
}

// POST /api/v1/override ----------------------------------------------------------

pub async fn set_override(
    State(st): State<AppState>,
    headers: HeaderMap,
    body: Result<Json<OverrideRequest>, axum::extract::rejection::JsonRejection>,
) -> Result<Json<InferredView>, ApiError> {
    let mut caller = st.identify(&headers, None);
    if caller == Caller::Anonymous
        && let Some(t) = bearer(&headers)
        && let Some(id) = st.lookup_device_by_hash(&sha256_hex(t)).await
    {
        caller = Caller::Device(id);
    }
    if !caller.can_override() {
        return Err(if bearer(&headers).is_some() {
            ApiError::Forbidden
        } else {
            ApiError::Unauthorized
        });
    }
    let Json(req) = body.map_err(|e| ApiError::BadRequest(e.body_text()))?;
    let clean = |s: Option<String>, max: usize| {
        s.map(|s| {
            s.trim()
                .chars()
                .filter(|c| !c.is_control())
                .take(max)
                .collect::<String>()
        })
        .filter(|s| !s.is_empty())
    };
    let now = now_ms();
    let manual = match req.mode {
        OverrideMode::Auto => None,
        mode => Some(ManualOverride {
            mode,
            text: clean(req.text, 64),
            emoji: clean(req.emoji, 8),
            expires_at: req
                .duration_secs
                .filter(|d| *d > 0)
                .map(|d| now + (d.min(30 * 86_400) as i64) * 1000),
            set_at: now,
        }),
    };
    match &manual {
        Some(m) => db::kv_set(&st.db, KV_MANUAL, m).await?,
        None => db::kv_delete(&st.db, KV_MANUAL).await?,
    }
    st.core.lock().expect("lock").set_manual(manual);
    st.refresh(now).await;
    tracing::info!(?caller, mode = ?req.mode, "override changed");
    Ok(Json(st.view(Audience::Friend)))
}

// GET /api/v1/state ----------------------------------------------------------------

pub async fn get_state(
    State(st): State<AppState>,
    headers: HeaderMap,
    Query(q): Query<KeyQuery>,
) -> Json<InferredView> {
    let caller = st.identify(&headers, q.key.as_deref());
    Json(st.view(audience_of(&caller)))
}

// POST /api/v1/poke -----------------------------------------------------------------

pub async fn poke(
    State(st): State<AppState>,
    ClientIp(ip): ClientIp,
    body: Option<Json<PokeRequest>>,
) -> Result<Json<Value>, ApiError> {
    if !st.view(Audience::Public).pokeable {
        return Err(ApiError::Conflict("not pokeable right now"));
    }
    st.pokes
        .lock()
        .expect("lock")
        .check(ip, Instant::now())
        .map_err(ApiError::TooManyRequests)?;
    let from = body
        .and_then(|Json(b)| b.from)
        .map(|s| {
            s.trim()
                .chars()
                .filter(|c| !c.is_control())
                .take(24)
                .collect::<String>()
        })
        .filter(|s| !s.is_empty());
    st.send_poke(Poke { at: now_ms(), from });
    Ok(Json(json!({ "ok": true })))
}

// GET /api/v1/history ---------------------------------------------------------------

#[derive(Debug, Deserialize)]
pub struct HistoryQuery {
    pub date: Option<String>,
    pub key: Option<String>,
}

pub async fn history(
    State(st): State<AppState>,
    headers: HeaderMap,
    Query(q): Query<HistoryQuery>,
) -> Result<Json<HistoryResponse>, ApiError> {
    let caller = st.identify(&headers, q.key.as_deref());
    let offset = st.utc_offset_secs();
    let now = now_ms();
    let day = match q.date.as_deref() {
        None | Some("") | Some("today") => local_day(now, offset),
        Some(s) => {
            parse_date(s).ok_or_else(|| ApiError::BadRequest("date must be YYYY-MM-DD".into()))?
        }
    };
    let (start, end) = day_bounds(day, offset);
    let date = format_date(day);
    // Make today's usage current before reading it.
    st.flush(now).await;
    let rows = db::log_range(&st.db, start, end).await?;
    let slices = build_slices(&rows, audience_of(&caller), start, end, now);
    Ok(Json(HistoryResponse {
        totals: totals(&slices),
        top_apps: db::top_apps(&st.db, &date, 8).await?,
        date,
        day_start: start,
        day_end: end,
        slices,
    }))
}

// GET /api/v1/profile ---------------------------------------------------------------

pub async fn profile(
    State(st): State<AppState>,
    headers: HeaderMap,
    Query(q): Query<KeyQuery>,
) -> Json<Profile> {
    let caller = st.identify(&headers, q.key.as_deref());
    let p = &st.config.profile;
    Json(Profile {
        name: p.name.clone(),
        bio: p.bio.clone(),
        avatar_url: p.avatar_url.clone(),
        links: p.links.clone(),
        utc_offset_secs: st.utc_offset_secs(),
        friend: caller.is_friend(),
    })
}

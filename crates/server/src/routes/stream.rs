//! `GET /api/v1/stream` — Server-Sent Events.
//!
//! Every subscriber gets the current state + viewer count immediately, then
//! live `state` / `viewers` / `poke` events. Browser visitors are counted as
//! viewers; agents (Bearer device token) are not.

use std::convert::Infallible;
use std::sync::atomic::Ordering;
use std::time::Duration;

use axum::extract::{Query, State};
use axum::http::HeaderMap;
use axum::response::sse::{Event, KeepAlive, Sse};
use futures_util::stream::{self, Stream, StreamExt};
use nekostatus_protocol::{Audience, SseEvent};
use tokio_stream::wrappers::BroadcastStream;

use super::api::KeyQuery;
use crate::auth::Caller;
use crate::state::AppState;

/// Decrements the viewer count when the SSE stream is dropped.
struct ViewerGuard(Option<AppState>);

impl Drop for ViewerGuard {
    fn drop(&mut self) {
        if let Some(st) = self.0.take() {
            st.viewers.fetch_sub(1, Ordering::Relaxed);
            st.send_viewers();
        }
    }
}

pub async fn stream(
    State(st): State<AppState>,
    headers: HeaderMap,
    Query(q): Query<KeyQuery>,
) -> Sse<impl Stream<Item = Result<Event, Infallible>>> {
    let caller = st.identify(&headers, q.key.as_deref());
    let audience = if caller.is_friend() {
        Audience::Friend
    } else {
        Audience::Public
    };
    let is_agent = matches!(caller, Caller::Device(_));

    let rx = st.tx.subscribe();
    let guard = if is_agent {
        ViewerGuard(None)
    } else {
        st.viewers.fetch_add(1, Ordering::Relaxed);
        st.send_viewers();
        ViewerGuard(Some(st.clone()))
    };

    let initial = {
        let state = SseEvent::State(Box::new(st.view(audience)));
        let viewers = SseEvent::Viewers {
            count: st.viewers.load(Ordering::Relaxed),
        };
        [state, viewers].map(|ev| {
            Ok(Event::default()
                .event(ev.name())
                .data(serde_json::to_string(&ev).unwrap_or_default()))
        })
    };

    let live = BroadcastStream::new(rx).filter_map(move |msg| {
        let _keep = &guard;
        let out = match msg {
            Ok(o) => Some(Ok(Event::default()
                .event(o.name)
                .data(o.for_audience(audience).as_ref()))),
            // Lagged: the next state event will resync the client.
            Err(_) => None,
        };
        std::future::ready(out)
    });

    Sse::new(stream::iter(initial).chain(live)).keep_alive(
        KeepAlive::new()
            .interval(Duration::from_secs(20))
            .text("ping"),
    )
}

use crate::{auth::verify_access_token, AppState};
use axum::{
    extract::{Query, State},
    http::{header::AUTHORIZATION, HeaderMap, StatusCode},
    response::{
        sse::{Event, KeepAlive, Sse},
        IntoResponse,
    },
    Json,
};
use futures_util::stream::Stream;
use serde::Deserialize;
use shared_types::{ApiResponse, SseEventPayload};
use std::{convert::Infallible, sync::Arc, time::Duration};
use tokio_stream::{wrappers::BroadcastStream, StreamExt};

#[derive(Debug, Deserialize)]
pub struct SseQuery {
    pub token: Option<String>,
}

pub async fn sse_events_handler(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Query(query): Query<SseQuery>,
) -> impl IntoResponse {
    let raw_token = query.token.or_else(|| {
        headers
            .get(AUTHORIZATION)
            .and_then(|v| v.to_str().ok())
            .and_then(|s| s.strip_prefix("Bearer "))
            .map(|s| s.to_string())
    });

    let Some(token) = raw_token else {
        return (
            StatusCode::UNAUTHORIZED,
            Json(ApiResponse::err("UNAUTHORIZED", "Thiếu token kết nối SSE", None)),
        )
            .into_response();
    };

    let Some(claims) = verify_access_token(&token, &state.jwt_secret) else {
        return (
            StatusCode::UNAUTHORIZED,
            Json(ApiResponse::err("TOKEN_INVALID", "Token SSE không hợp lệ hoặc đã hết hạn", None)),
        )
            .into_response();
    };

    let role = claims.role;
    let rx = state.event_tx.subscribe();
    let initial = tokio_stream::once(Ok::<Event, Infallible>(
        Event::default()
            .comment("connected")
            .retry(Duration::from_secs(3)),
    ));
    let events = BroadcastStream::new(rx).filter_map(move |res| match res {
        Ok(payload) if payload.is_allowed_for_role(role) => {
            let name = payload.event_name();
            let data = serde_json::to_string(&payload).unwrap_or_default();
            Some(Ok::<Event, Infallible>(Event::default().event(name).data(data)))
        }
        _ => None,
    });
    let stream = initial.chain(events);

    fn check_stream<S: Stream<Item = Result<Event, Infallible>> + Send + 'static>(
        s: S,
    ) -> Sse<S> {
        Sse::new(s).keep_alive(
            KeepAlive::new()
                .interval(Duration::from_secs(15))
                .text("ping"),
        )
    }

    check_stream(stream).into_response()
}

pub fn emit_event(state: &AppState, payload: SseEventPayload) {
    let _ = state.event_tx.send(payload);
}

//! Server-sent change notifications so open dashboards refetch as soon as anything mutates.

use crate::AppState;
use axum::{
    extract::State,
    http::HeaderName,
    response::{
        sse::{Event, KeepAlive, Sse},
        IntoResponse,
    },
    routing::get,
    Router,
};
use futures_util::{stream, Stream, StreamExt};
use std::{convert::Infallible, sync::Arc};
use tokio::sync::{
    broadcast::{self, error::RecvError},
    watch,
};

pub fn routes() -> Router<AppState> {
    Router::new().route("/events", get(events))
}

/// Yields the slug of each changed project, or `None` when this subscriber fell behind
/// and missed some. Ends on shutdown, so graceful shutdown is not held open by idle streams.
fn changes(
    rx: broadcast::Receiver<Arc<str>>,
    shutdown: watch::Receiver<()>,
) -> impl Stream<Item = Option<Arc<str>>> {
    stream::unfold((rx, shutdown), |(mut rx, mut shutdown)| async move {
        let slug = tokio::select! {
            biased;
            _ = shutdown.changed() => return None,
            r = rx.recv() => match r {
                Ok(slug) => Some(slug),
                Err(RecvError::Lagged(_)) => None,
                Err(RecvError::Closed) => return None,
            },
        };
        Some((slug, (rx, shutdown)))
    })
}

/// `GET /api/events`: one `change` event per mutation with data `{"slug": "<project>"}`.
/// A null slug means "some events were dropped, refetch everything".
async fn events(State(st): State<AppState>) -> impl IntoResponse {
    let stream = changes(st.changes.subscribe(), st.shutdown.clone()).map(|slug| {
        let data = serde_json::json!({ "slug": slug.as_deref() }).to_string();
        Ok::<_, Infallible>(Event::default().event("change").data(data))
    });
    // nginx buffers proxied responses by default, which would hold events back.
    let no_buffering = (HeaderName::from_static("x-accel-buffering"), "no");
    ([no_buffering], Sse::new(stream).keep_alive(KeepAlive::default()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn streams_changes_flags_lag_and_ends_on_shutdown() {
        let (tx, rx) = broadcast::channel::<Arc<str>>(2);
        let (stop, stopped) = watch::channel(());
        let mut s = std::pin::pin!(changes(rx, stopped));

        tx.send("a".into()).unwrap();
        assert_eq!(s.next().await.unwrap().as_deref(), Some("a"));

        // Overflow the 2-slot buffer: the subscriber learns it missed something, then resumes.
        for slug in ["b", "c", "d"] {
            tx.send(slug.into()).unwrap();
        }
        assert_eq!(s.next().await, Some(None));
        assert_eq!(s.next().await.unwrap().as_deref(), Some("c"));

        stop.send(()).unwrap();
        assert_eq!(s.next().await, None);
    }
}

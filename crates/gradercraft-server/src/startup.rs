//! Starting a server: shared by `gradercraft serve` and the desktop app, so
//! both check the settings and open the course list the same way.

use crate::{AppState, Outside, router};
use anyhow::Context;
use gradercraft_core::code_stamp::code_stamp;
use gradercraft_core::registry::Registry;
use gradercraft_core::settings::{SIGN_IN_FILE, ServerSettings};
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;
use tokio::net::TcpListener;
use tokio::sync::Notify;

/// How long requests still being answered may take after Quit. A stuck one
/// must not keep GraderCraft open.
const STOP_WITHIN: Duration = Duration::from_secs(5);

/// The usual local port.
pub const DEFAULT_PORT: u16 = 8100;

/// A server ready to run: its state, and what to tell the person starting it.
pub struct Prepared {
    pub state: AppState,
    /// Notified when the person at this computer presses Quit.
    pub shutdown: Arc<Notify>,
    /// Courses whose temporary folder is gone, forgotten at start.
    pub forgotten: Vec<PathBuf>,
}

impl Prepared {
    /// The server id of this home's registry, as `GET /api/server` gives it.
    pub fn server_id(&self) -> &str {
        &self.state.inner.server_id
    }

    /// Whether sign-in is on.
    pub fn auth_enabled(&self) -> bool {
        self.state.inner.settings.auth_enabled
    }
}

/// Load the sign-in settings and open the course list of the server home.
pub fn prepare(home: &Path) -> anyhow::Result<Prepared> {
    let settings = ServerSettings::load(home)?;
    if settings.auth_enabled && (settings.google.is_some() || settings.microsoft.is_some()) {
        // Not built yet: refuse rather than run without them.
        anyhow::bail!(
            "Google and Microsoft sign-in are not available in this version of GraderCraft yet. \
             Remove their client ids (in {} or GRADERCRAFT_GOOGLE_CLIENT_ID and \
             GRADERCRAFT_MICROSOFT_CLIENT_ID) to start the server with invite links and passwords.",
            home.join(SIGN_IN_FILE).display()
        );
    }
    let registry = Registry::open(home).with_context(|| format!("opening {}", home.display()))?;
    let forgotten = registry.forget_vanished_temporary()?;
    let shutdown = Arc::new(Notify::new());
    let state = AppState::new(
        registry,
        code_stamp(),
        Some(shutdown.clone()),
        settings,
        Outside::system(),
    )?;
    Ok(Prepared {
        state,
        shutdown,
        forgotten,
    })
}

/// Listen on this computer only: other computers reach GraderCraft through a
/// proxy with sign-in, never directly. Port 0 picks a free one.
pub async fn listen(port: u16) -> std::io::Result<TcpListener> {
    TcpListener::bind(SocketAddr::from(([127, 0, 0, 1], port))).await
}

/// Serve until Quit is pressed or `stop` finishes, then give the requests
/// being answered a few seconds to end.
pub async fn run(
    listener: TcpListener,
    prepared: Prepared,
    stop: impl Future<Output = ()> + Send + 'static,
) -> std::io::Result<()> {
    let shutdown = prepared.shutdown.clone();
    let state = prepared.state.clone();
    let mut stopping = state.inner.stopping.subscribe();
    let app = router(prepared.state).into_make_service_with_connect_info::<SocketAddr>();
    let serving = axum::serve(listener, app).with_graceful_shutdown(async move {
        tokio::select! {
            _ = shutdown.notified() => {}
            _ = stop => {}
        }
        // Ends the change feeds, which no page closes by itself.
        state.inner.stopping.send_replace(true);
    });
    let too_long = async move {
        let _ = stopping.wait_for(|stop| *stop).await;
        tokio::time::sleep(STOP_WITHIN).await;
    };
    tokio::select! {
        done = serving => done,
        _ = too_long => Ok(()),
    }
}

/// The server id a GraderCraft server on this computer's `port` reports, or
/// `None` when nothing answers there like GraderCraft.
pub async fn running_server_id(port: u16) -> Option<String> {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let ask = async {
        let mut stream = tokio::net::TcpStream::connect(("127.0.0.1", port))
            .await
            .ok()?;
        let request = format!(
            "GET /api/server HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n\r\n"
        );
        stream.write_all(request.as_bytes()).await.ok()?;
        let mut answer = Vec::new();
        stream.take(64 * 1024).read_to_end(&mut answer).await.ok()?;
        let text = String::from_utf8_lossy(&answer);
        let (head, body) = text.split_once("\r\n\r\n")?;
        if !head.starts_with("HTTP/1.1 200") {
            return None;
        }
        let info: serde_json::Value = serde_json::from_str(body.trim()).ok()?;
        info.get("id")?.as_str().map(str::to_string)
    };
    tokio::time::timeout(std::time::Duration::from_secs(2), ask)
        .await
        .ok()
        .flatten()
}

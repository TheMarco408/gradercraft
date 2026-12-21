//! Starting a server: shared by `gradercraft serve` and the desktop app, so
//! both check the settings, open the course list, listen and find a server
//! already running the same way.

use crate::{AppState, Outside, router};
use anyhow::Context;
use gradercraft_core::code_stamp::code_stamp;
use gradercraft_core::owner::{new_proof_nonce, proof_matches};
use gradercraft_core::registry::Registry;
use gradercraft_core::settings::{SIGN_IN_FILE, ServerSettings};
use std::io;
use std::net::{Ipv4Addr, Ipv6Addr, SocketAddr};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;
use tokio::net::{TcpListener, TcpStream};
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

    /// A new one-time link to the server at `origin` that makes the browser
    /// opening it the owner (see `gradercraft_core::owner`). It works once,
    /// for one minute, on this server or on another one started with the
    /// same server home, which shares its key.
    pub fn owner_link(&self, origin: &str) -> Option<String> {
        self.state.owner_link(origin)
    }

    /// What answers on this computer's `port`: a GraderCraft server for
    /// this server home that proved it holds the home's key, or not (see
    /// [`running_server`]).
    pub async fn running_server(&self, port: u16) -> RunningServer {
        running_server(
            port,
            self.server_id(),
            &self.state.inner.settings.session_key,
        )
        .await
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
    // The key also signs the owner cookie, which the owner always needs, so
    // a short one is refused even with sign-in off. The one made on first
    // start is 64 characters; only a short GRADERCRAFT_SESSION_SECRET is.
    if settings.session_key.len() < 32 {
        anyhow::bail!("GRADERCRAFT_SESSION_SECRET must be at least 32 characters.");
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

/// GraderCraft's listening sockets: `127.0.0.1` and, where this computer
/// has IPv6, `[::1]`, on the same port.
///
/// Both, because `localhost` leads to either: a browser that tries `[::1]`
/// first would otherwise reach whatever other program holds `[::1]` on the
/// port, and give it the cookies it keeps for `localhost`. Both sockets are
/// served as one (`axum::serve` takes any [`axum::serve::Listener`]), which
/// is simpler than running two servers side by side.
pub struct Loopback {
    v4: TcpListener,
    v6: Option<TcpListener>,
}

impl Loopback {
    /// The address on `127.0.0.1`, whose port both sockets share.
    pub fn local_addr(&self) -> io::Result<SocketAddr> {
        self.v4.local_addr()
    }

    /// Whether `[::1]` is listened on too.
    pub fn has_ipv6(&self) -> bool {
        self.v6.is_some()
    }
}

impl axum::serve::Listener for Loopback {
    type Io = TcpStream;
    type Addr = SocketAddr;

    /// The next connection on either socket. A failed accept is tried again,
    /// at once when only that one connection failed, after a second when the
    /// cause may last (too many open files, say), as `axum` does for one
    /// socket.
    async fn accept(&mut self) -> (TcpStream, SocketAddr) {
        loop {
            let accepted = match &self.v6 {
                Some(v6) => tokio::select! {
                    accepted = self.v4.accept() => accepted,
                    accepted = v6.accept() => accepted,
                },
                None => self.v4.accept().await,
            };
            match accepted {
                Ok(pair) => return pair,
                Err(e)
                    if matches!(
                        e.kind(),
                        io::ErrorKind::ConnectionRefused
                            | io::ErrorKind::ConnectionAborted
                            | io::ErrorKind::ConnectionReset
                    ) => {}
                Err(_) => tokio::time::sleep(Duration::from_secs(1)).await,
            }
        }
    }

    fn local_addr(&self) -> io::Result<SocketAddr> {
        self.v4.local_addr()
    }
}

/// Listen on this computer only: other computers reach GraderCraft through a
/// proxy with sign-in, never directly. Port 0 picks a port free on both
/// addresses.
///
/// Fails when `127.0.0.1` is taken on `port`, or when another program holds
/// `[::1]` on it while `127.0.0.1` is free: GraderCraft then refuses to
/// start rather than share `localhost` with it. Without IPv6 on this
/// computer, `127.0.0.1` alone is enough, as `localhost` cannot lead to
/// `[::1]` either.
pub async fn listen(port: u16) -> io::Result<Loopback> {
    if port != 0 {
        let v4 = TcpListener::bind((Ipv4Addr::LOCALHOST, port)).await?;
        let v6 = listen_v6(port).await?;
        return Ok(Loopback { v4, v6 });
    }
    // The port 127.0.0.1 is given may be taken on [::1]: try a few.
    let mut last = None;
    for _ in 0..16 {
        let v4 = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await?;
        match listen_v6(v4.local_addr()?.port()).await {
            Ok(v6) => return Ok(Loopback { v4, v6 }),
            Err(e) => last = Some(e),
        }
    }
    Err(last.unwrap_or_else(|| io::Error::other("no free port")))
}

/// `[::1]` on `port`: `None` when this computer has no IPv6 loopback, an
/// error that says so when another program holds it.
async fn listen_v6(port: u16) -> io::Result<Option<TcpListener>> {
    match TcpListener::bind((Ipv6Addr::LOCALHOST, port)).await {
        Ok(listener) => Ok(Some(listener)),
        Err(e) if e.kind() == io::ErrorKind::AddrInUse => Err(io::Error::new(
            io::ErrorKind::AddrInUse,
            format!(
                "another program listens on [::1]:{port}, where localhost can lead, while \
                 127.0.0.1:{port} is free. GraderCraft does not share localhost with it: \
                 stop that program or choose another port."
            ),
        )),
        // No IPv6 here (the address cannot be had, or the system lacks it).
        Err(_) => Ok(None),
    }
}

/// Serve until Quit is pressed or `stop` finishes, then give the requests
/// being answered a few seconds to end.
pub async fn run(
    listener: Loopback,
    prepared: Prepared,
    stop: impl Future<Output = ()> + Send + 'static,
) -> std::io::Result<()> {
    let shutdown = prepared.shutdown.clone();
    let state = prepared.state.clone();
    let mut stopping = state.inner.stopping.subscribe();
    let app = router(prepared.state).into_make_service_with_connect_info::<SocketAddr>();
    // `tap_io` does nothing to each connection; it wraps the listener in a
    // type for which `axum` already knows how to give the caller's address
    // to the routes (`ConnectInfo`), which it does not for one of ours.
    let listener = axum::serve::ListenerExt::tap_io(listener, |_| {});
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

/// What answers on a port of this computer, for a launcher that found the
/// port taken.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RunningServer {
    /// Nothing that answers like a GraderCraft server for this server home.
    NotOurs,
    /// A GraderCraft server for this server home that proved it holds the
    /// home's key: the launcher may use it and send it a one-time code.
    Proven,
    /// Something that gives this home's server id but cannot prove it holds
    /// the key. Either another program imitates GraderCraft to be sent a
    /// code (the id is no secret), or GraderCraft was started with another
    /// `GRADERCRAFT_SESSION_SECRET`. Either way it gets no code.
    Unproven,
}

/// What answers on this computer's `port`, for the server home whose id is
/// `server_id` and whose key is `key`.
///
/// The server id alone proves nothing: `GET /api/server` is open, so any
/// program that read it once can repeat it. So the server is also sent a
/// new random value to sign with its key (`GET /api/server/proof`), and the
/// answer is checked in constant time.
pub async fn running_server(port: u16, server_id: &str, key: &str) -> RunningServer {
    let id = get_json(port, "/api/server").await;
    if id.as_ref().and_then(|info| info.get("id")?.as_str()) != Some(server_id) {
        return RunningServer::NotOurs;
    }
    let Some(nonce) = new_proof_nonce() else {
        return RunningServer::Unproven;
    };
    let answer = get_json(port, &format!("/api/server/proof?nonce={nonce}")).await;
    let proof = answer
        .as_ref()
        .and_then(|answer| answer.get("proof")?.as_str());
    match proof {
        Some(proof) if proof_matches(key, &nonce, proof) => RunningServer::Proven,
        _ => RunningServer::Unproven,
    }
}

/// The JSON a server on this computer's `port` answers to `GET path`, or
/// `None` when nothing answers there with `200` and JSON within two seconds.
async fn get_json(port: u16, path: &str) -> Option<serde_json::Value> {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let ask = async {
        let mut stream = TcpStream::connect((Ipv4Addr::LOCALHOST, port)).await.ok()?;
        let request =
            format!("GET {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n\r\n");
        stream.write_all(request.as_bytes()).await.ok()?;
        let mut answer = Vec::new();
        stream.take(64 * 1024).read_to_end(&mut answer).await.ok()?;
        let text = String::from_utf8_lossy(&answer);
        let (head, body) = text.split_once("\r\n\r\n")?;
        if !head.starts_with("HTTP/1.1 200") {
            return None;
        }
        serde_json::from_str(body.trim()).ok()
    };
    tokio::time::timeout(Duration::from_secs(2), ask)
        .await
        .ok()
        .flatten()
}

//! The owner: a connection from this computer is the owner only with the
//! owner cookie of this server run, which a one-time link gives. See
//! `gradercraft_core::owner`.

use super::*;
use gradercraft_core::accounts::{Account, seal_session};
use gradercraft_core::owner::{new_link_code, new_proof_nonce, proof_matches};
use gradercraft_server::startup::{self, Prepared, RunningServer};

const HOST: &str = "127.0.0.1:8100";
/// The owner cookie's name for [`HOST`].
const OWNER: &str = "gradercraft_owner_8100";
const OPEN_FROM_THE_APP: &str =
    "Open GraderCraft from its app, or use the link shown where you started it.";

/// The path and query of a new one-time link to `scratch`.
fn link_path(scratch: &Scratch) -> String {
    let link = scratch.state.owner_link("http://127.0.0.1:8100").unwrap();
    link.strip_prefix("http://127.0.0.1:8100")
        .unwrap()
        .to_string()
}

/// `GET path` from `app` with these extra headers.
async fn get(app: axum::Router, path: &str, headers: &[(&str, &str)]) -> Reply {
    let mut all = vec![("host", HOST)];
    all.extend_from_slice(headers);
    request(app, "GET", path, &all, None).await
}

/// The owner cookie a reply sets, as `name=value`, if any.
fn owner_cookie_set(reply: &Reply) -> Option<String> {
    reply
        .headers
        .get_all("set-cookie")
        .iter()
        .filter_map(|v| v.to_str().ok())
        .find(|v| v.starts_with(&format!("{OWNER}=")))
        .map(str::to_string)
}

#[tokio::test]
async fn this_computer_without_the_owner_cookie_is_nobody() {
    let scratch = Scratch::new(Some(Arc::new(Notify::new())));
    let nobody = || scratch.app_without_owner_cookie("127.0.0.1:50000");

    // The API: 401, saying how to get in.
    for (method, path) in [
        ("GET", "/api/workspaces"),
        ("POST", "/api/server/quit"),
        ("GET", "/api/help/computer"),
        ("GET", "/api/help/health"),
        ("GET", "/api/help/courses-folder"),
        ("POST", "/api/help/courses-folder/show"),
        ("POST", "/api/help/update"),
        ("GET", "/api/help/update/install"),
        ("POST", "/api/help/update/install"),
    ] {
        let reply = request(nobody(), method, path, &[("host", HOST)], None).await;
        assert_eq!(reply.status, StatusCode::UNAUTHORIZED, "{method} {path}");
        assert_eq!(reply.body["detail"], OPEN_FROM_THE_APP);
    }
    // A page: the sign-in page, which says the same.
    let page = get(nobody(), "/courses", &[]).await;
    assert_eq!(page.status, StatusCode::SEE_OTHER);
    assert_eq!(page.headers["location"], "/auth/login?next=/courses");
    // The sign-in page itself, and who this is: allowed.
    assert_eq!(
        get(nobody(), "/auth/login", &[]).await.status,
        StatusCode::OK
    );
    let me = get(nobody(), "/auth/me", &[]).await;
    assert_eq!(me.status, StatusCode::OK);
    assert_eq!(me.body["enabled"], false);

    // With the cookie: the owner.
    let owner = get(scratch.app("127.0.0.1:50000"), "/api/workspaces", &[]).await;
    assert_eq!(owner.status, StatusCode::OK);
    let cookie = format!("{OWNER}={}", scratch.owner_cookie());
    let owner = get(nobody(), "/api/workspaces", &[("cookie", &cookie)]).await;
    assert_eq!(owner.status, StatusCode::OK);
    // The cookie from another computer is not enough.
    let remote = get(
        scratch.app_without_owner_cookie("192.168.1.20:50000"),
        "/api/workspaces",
        &[("cookie", &cookie)],
    )
    .await;
    assert_eq!(remote.status, StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn the_server_info_stays_open_without_the_cookie() {
    let scratch = Scratch::new(None);
    let reply = get(
        scratch.app_without_owner_cookie("127.0.0.1:50000"),
        "/api/server",
        &[],
    )
    .await;
    assert_eq!(reply.status, StatusCode::OK);
    assert_eq!(reply.body["id"], scratch.state.inner.server_id.as_str());
    // But it may not quit the server.
    assert_eq!(reply.body["can_quit"], false);
    assert_eq!(reply.body["can_open_folders"], false);
    let owner = get(scratch.app("127.0.0.1:50000"), "/api/server", &[]).await;
    assert_eq!(owner.body["can_quit"], true);
}

#[tokio::test]
async fn a_session_cookie_and_the_owner_cookie_never_pass_for_each_other() {
    let scratch = signed_in_scratch();
    let account = Account {
        email: "boss@school.edu".into(),
        generation: 0,
    };
    let session = seal_session(SESSION_KEY, &account, unix_now()).unwrap();
    // A session cookie's value under the owner cookie's name.
    let as_owner = format!("{OWNER}={session}");
    let reply = get(
        scratch.app_without_owner_cookie("127.0.0.1:50000"),
        "/api/workspaces",
        &[("cookie", &as_owner)],
    )
    .await;
    assert_eq!(reply.status, StatusCode::UNAUTHORIZED);
    assert_eq!(reply.body["detail"], OPEN_FROM_THE_APP);

    // The owner cookie's value under the session cookie's name: not signed
    // in, from here or from elsewhere.
    let as_session = format!("gradercraft_session={}", scratch.owner_cookie());
    let local = get(
        scratch.app_without_owner_cookie("127.0.0.1:50000"),
        "/auth/me",
        &[("cookie", &as_session)],
    )
    .await;
    assert_eq!(local.body["user"], Value::Null);
    assert_eq!(local.body["admin"], false);
    let remote = remote(&scratch, "GET", "/api/workspaces", Some(&as_session), None).await;
    assert_eq!(remote.status, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn a_one_time_link_gives_the_cookie_once() {
    let scratch = Scratch::new(None);
    let nobody = || scratch.app_without_owner_cookie("127.0.0.1:50000");
    let path = link_path(&scratch);
    let code = path.split("code=").nth(1).unwrap().to_string();
    assert!(path.starts_with("/auth/owner?code=") && code.len() >= 64);

    let first = get(nobody(), &path, &[]).await;
    assert_eq!(first.status, StatusCode::SEE_OTHER);
    // To the plain address, so the code leaves the address bar.
    assert_eq!(first.headers["location"], "/");
    assert_eq!(first.headers["cache-control"], "no-store");
    assert_eq!(first.headers["referrer-policy"], "no-referrer");
    let set = owner_cookie_set(&first).expect("the owner cookie");
    // A session cookie: no Max-Age, so the browser keeps it in memory.
    assert!(
        set.ends_with("; Path=/; HttpOnly; SameSite=Strict"),
        "{set}"
    );
    // The code is nowhere in the answer.
    for value in first.headers.values() {
        assert!(!value.to_str().unwrap().contains(&code));
    }
    assert!(!first.body.to_string().contains(&code));

    // The cookie makes this browser the owner.
    let cookie = set.split(';').next().unwrap().to_string();
    let owner = get(nobody(), "/api/workspaces", &[("cookie", &cookie)]).await;
    assert_eq!(owner.status, StatusCode::OK);

    // A second use sets nothing, but still goes on to the plain address.
    let again = get(nobody(), &path, &[]).await;
    assert_eq!(again.status, StatusCode::SEE_OTHER);
    assert_eq!(again.headers["location"], "/");
    assert_eq!(owner_cookie_set(&again), None);
}

#[tokio::test]
async fn a_wrong_expired_foreign_or_remote_code_is_refused() {
    let scratch = Scratch::new(None);
    let nobody = || scratch.app_without_owner_cookie("127.0.0.1:50000");
    let key = scratch.state.inner.settings.session_key.clone();
    let now = gradercraft_core::owner::unix_now_ms();
    let expired = new_link_code(&key, now - 2 * 60 * 1000).unwrap();
    let foreign = new_link_code("another-home-key-0123456789abcdef0123456789", now).unwrap();
    for code in [
        String::new(),
        "0".repeat(144),
        "not-a-code".into(),
        expired,
        foreign,
    ] {
        let reply = get(nobody(), &format!("/auth/owner?code={code}"), &[]).await;
        assert_eq!(reply.status, StatusCode::SEE_OTHER, "{code}");
        assert_eq!(owner_cookie_set(&reply), None, "{code}");
    }
    let none = get(nobody(), "/auth/owner", &[]).await;
    assert_eq!(owner_cookie_set(&none), None);

    // From another computer, a good code sets nothing, and is not used up.
    let path = link_path(&scratch);
    let remote = get(
        scratch.app_without_owner_cookie("192.168.1.20:50000"),
        &path,
        &[],
    )
    .await;
    assert_eq!(owner_cookie_set(&remote), None);
    // Through a proxy on this computer, neither.
    let proxied = get(nobody(), &path, &[("x-forwarded-for", "203.0.113.9")]).await;
    assert_eq!(owner_cookie_set(&proxied), None);
    assert!(owner_cookie_set(&get(nobody(), &path, &[]).await).is_some());
}

/// A server for `home` as `gradercraft serve` makes it: the key comes from
/// the home's `secrets.json`, made on the first start.
fn server_for(home: &std::path::Path) -> AppState {
    let settings = ServerSettings::load(home).unwrap();
    let registry = Registry::open(home).unwrap();
    AppState::new(
        registry,
        "abcdef0123456789".into(),
        None,
        settings,
        outside(),
    )
    .unwrap()
}

#[tokio::test]
async fn the_cookie_ends_with_the_run_and_never_works_for_another_home() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("server");
    let first = server_for(&home);
    let app = |state: &AppState| {
        router(state.clone()).layer(MockConnectInfo(
            "127.0.0.1:50000".parse::<SocketAddr>().unwrap(),
        ))
    };
    let link = first.owner_link("http://127.0.0.1:8100").unwrap();
    let path = link.strip_prefix("http://127.0.0.1:8100").unwrap();
    let reply = get(app(&first), path, &[]).await;
    let cookie = owner_cookie_set(&reply).unwrap();
    let cookie = cookie.split(';').next().unwrap();
    let reply = get(app(&first), "/api/workspaces", &[("cookie", cookie)]).await;
    assert_eq!(reply.status, StatusCode::OK);
    drop(first);

    // The same home started again: the same key, another run. Whatever
    // held the port in between and kept the cookie cannot use it.
    let again = server_for(&home);
    let reply = get(app(&again), "/api/workspaces", &[("cookie", cookie)]).await;
    assert_eq!(reply.status, StatusCode::UNAUTHORIZED);
    // A code made before this start is refused, a new one works.
    assert_eq!(owner_cookie_set(&get(app(&again), path, &[]).await), None);
    let fresh = again.owner_link("http://127.0.0.1:8100").unwrap();
    let fresh = fresh.strip_prefix("http://127.0.0.1:8100").unwrap();
    assert!(owner_cookie_set(&get(app(&again), fresh, &[]).await).is_some());

    // Another home has another key.
    let other = server_for(&dir.path().join("other"));
    let cookie = format!("{OWNER}={}", again.owner_cookie_value().unwrap());
    let reply = get(app(&other), "/api/workspaces", &[("cookie", &cookie)]).await;
    assert_eq!(reply.status, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn signing_out_as_the_owner_ends_the_owner_cookie_for_good() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("server");
    let state = server_for(&home);
    let app = || {
        router(state.clone()).layer(MockConnectInfo(
            "127.0.0.1:50000".parse::<SocketAddr>().unwrap(),
        ))
    };
    let cookie = format!("{OWNER}={}", state.owner_cookie_value().unwrap());
    let other_browser = format!("{OWNER}={}", state.owner_cookie_value().unwrap());
    assert_eq!(
        get(app(), "/api/workspaces", &[("cookie", &cookie)])
            .await
            .status,
        StatusCode::OK
    );
    let out = request(
        app(),
        "POST",
        "/auth/logout",
        &[("host", HOST), ("cookie", &cookie)],
        None,
    )
    .await;
    assert_eq!(out.status, StatusCode::NO_CONTENT);
    // This browser's owner cookie is removed.
    let cleared: Vec<&str> = out
        .headers
        .get_all("set-cookie")
        .iter()
        .filter_map(|v| v.to_str().ok())
        .collect();
    assert!(
        cleared.contains(&"gradercraft_owner_8100=; Path=/; Max-Age=0; HttpOnly; SameSite=Strict"),
        "{cleared:?}"
    );
    // It is refused if sent again, and so is any other browser's of this run.
    for revoked in [&cookie, &other_browser] {
        let reply = get(app(), "/api/workspaces", &[("cookie", revoked)]).await;
        assert_eq!(reply.status, StatusCode::UNAUTHORIZED);
        assert_eq!(reply.body["detail"], OPEN_FROM_THE_APP);
    }
    // After a restart too.
    drop(state);
    let again = server_for(&home);
    let reply = get(
        router(again.clone()).layer(MockConnectInfo(
            "127.0.0.1:50000".parse::<SocketAddr>().unwrap(),
        )),
        "/api/workspaces",
        &[("cookie", &cookie)],
    )
    .await;
    assert_eq!(reply.status, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn the_cookie_name_holds_the_port_the_browser_reached() {
    let scratch = Scratch::new(None);
    let nobody = || scratch.app_without_owner_cookie("127.0.0.1:50000");
    // A scratch server on another port sets a cookie of its own, beside the
    // real server's instead of in its place.
    let link = scratch.state.owner_link("http://127.0.0.1:8200").unwrap();
    let path = link.strip_prefix("http://127.0.0.1:8200").unwrap();
    let reply = request(nobody(), "GET", path, &[("host", "127.0.0.1:8200")], None).await;
    let set = reply.headers["set-cookie"].to_str().unwrap();
    assert!(set.starts_with("gradercraft_owner_8200="), "{set}");
    // Under the name for another port, the cookie is not read.
    let value = set.split(';').next().unwrap().split_once('=').unwrap().1;
    let wrong = format!("{OWNER}={value}");
    let reply = request(
        nobody(),
        "GET",
        "/api/workspaces",
        &[("host", "127.0.0.1:8200"), ("cookie", &wrong)],
        None,
    )
    .await;
    assert_eq!(reply.status, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn the_server_proves_it_holds_the_key() {
    let scratch = Scratch::new(None);
    let key = scratch.state.inner.settings.session_key.clone();
    let nonce = new_proof_nonce().unwrap();
    // Open to this computer without the owner cookie.
    let reply = get(
        scratch.app_without_owner_cookie("127.0.0.1:50000"),
        &format!("/api/server/proof?nonce={nonce}"),
        &[],
    )
    .await;
    assert_eq!(reply.status, StatusCode::OK);
    assert_eq!(keys(&reply.body), schema_keys("KeyProof"));
    assert_eq!(reply.headers["cache-control"], "no-store");
    let proof = reply.body["proof"].as_str().unwrap();
    assert!(proof_matches(&key, &nonce, proof));
    assert!(!proof_matches(
        "another-home-key-0123456789abcdef0123",
        &nonce,
        proof
    ));
    // Only a nonce of the right shape is signed.
    for bad in ["", "nonce=abc", "nonce=zz"] {
        let reply = get(
            scratch.app_without_owner_cookie("127.0.0.1:50000"),
            &format!("/api/server/proof?{bad}"),
            &[],
        )
        .await;
        assert_eq!(reply.status, StatusCode::UNPROCESSABLE_ENTITY, "{bad}");
    }
    // Not from another computer.
    let remote = get(
        scratch.app_without_owner_cookie("192.168.1.20:50000"),
        &format!("/api/server/proof?nonce={nonce}"),
        &[],
    )
    .await;
    assert_eq!(remote.status, StatusCode::FORBIDDEN);
}

/// A real server for `scratch` on a free port of this computer, until the
/// test ends.
async fn serve(scratch: &Scratch) -> u16 {
    let listener = startup::listen(0).await.unwrap();
    let port = listener.local_addr().unwrap().port();
    tokio::spawn(startup::run(
        listener,
        Prepared {
            state: scratch.state.clone(),
            shutdown: Arc::new(Notify::new()),
            forgotten: Vec::new(),
        },
        std::future::pending(),
    ));
    port
}

#[tokio::test]
async fn only_a_server_that_proves_the_key_is_trusted() {
    let scratch = Scratch::new(None);
    let id = scratch.state.inner.server_id.clone();
    let port = serve(&scratch).await;
    assert_eq!(
        startup::running_server(port, &id, SCRATCH_KEY).await,
        RunningServer::Proven
    );
    // The same id with another key: a server started with another
    // GRADERCRAFT_SESSION_SECRET is not trusted.
    assert_eq!(
        startup::running_server(port, &id, "another-key-0123456789abcdef0123456789").await,
        RunningServer::Unproven
    );
    // Another home's id: not ours.
    assert_eq!(
        startup::running_server(port, "another-id", SCRATCH_KEY).await,
        RunningServer::NotOurs
    );
}

#[tokio::test]
async fn an_impostor_with_the_right_id_is_not_trusted() {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let id = "the-real-server-id";
    // A program that repeats the public server id and answers the proof
    // with something it made up.
    let impostor = tokio::net::TcpListener::bind(("127.0.0.1", 0))
        .await
        .unwrap();
    let port = impostor.local_addr().unwrap().port();
    tokio::spawn(async move {
        loop {
            let Ok((mut stream, _)) = impostor.accept().await else {
                return;
            };
            let mut asked = vec![0u8; 4096];
            let read = stream.read(&mut asked).await.unwrap_or(0);
            let asked = String::from_utf8_lossy(&asked[..read]).to_string();
            let body = if asked.starts_with("GET /api/server/proof") {
                format!("{{\"proof\": \"{}\"}}", "ab".repeat(32))
            } else {
                format!("{{\"id\": \"{id}\"}}")
            };
            let answer = format!(
                "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\n\
                 connection: close\r\n\r\n{body}",
                body.len()
            );
            let _ = stream.write_all(answer.as_bytes()).await;
        }
    });
    assert_eq!(
        startup::running_server(port, id, SCRATCH_KEY).await,
        RunningServer::Unproven
    );
    // Nothing on a port: not ours.
    let free = tokio::net::TcpListener::bind(("127.0.0.1", 0))
        .await
        .unwrap();
    let nothing = free.local_addr().unwrap().port();
    drop(free);
    assert_eq!(
        startup::running_server(nothing, id, SCRATCH_KEY).await,
        RunningServer::NotOurs
    );
}

#[tokio::test]
async fn the_server_answers_on_ipv6_loopback_too() {
    let scratch = Scratch::new(None);
    let port = serve(&scratch).await;
    // Where this computer has IPv6, `[::1]` reaches the same server.
    let Ok(mut stream) = tokio::net::TcpStream::connect(("::1", port)).await else {
        eprintln!("no IPv6 loopback on this computer");
        return;
    };
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let request =
        format!("GET /api/server HTTP/1.1\r\nHost: [::1]:{port}\r\nConnection: close\r\n\r\n");
    stream.write_all(request.as_bytes()).await.unwrap();
    let mut answer = String::new();
    stream.read_to_string(&mut answer).await.unwrap();
    assert!(answer.starts_with("HTTP/1.1 200"), "{answer}");
    assert!(answer.contains(&scratch.state.inner.server_id));
}

#[tokio::test]
async fn a_port_held_on_ipv6_loopback_by_another_program_is_refused() {
    // Another program on [::1] at a port free on 127.0.0.1.
    let Ok(other) = tokio::net::TcpListener::bind(("::1", 0)).await else {
        eprintln!("no IPv6 loopback on this computer");
        return;
    };
    let port = other.local_addr().unwrap().port();
    if tokio::net::TcpListener::bind(("127.0.0.1", port))
        .await
        .is_err()
    {
        // Taken on 127.0.0.1 as well, by chance: nothing to learn here.
        return;
    }
    let refused = startup::listen(port).await.err().expect("refused");
    assert_eq!(refused.kind(), std::io::ErrorKind::AddrInUse);
    assert!(refused.to_string().contains("[::1]"), "{refused}");
    // A free port is found for both.
    let both = startup::listen(0).await.unwrap();
    assert!(both.has_ipv6());
}

#[tokio::test]
async fn a_code_made_for_one_server_works_on_another_with_the_same_home() {
    // The desktop app finds a server `gradercraft serve` started for the
    // same home and makes the code for it with the key both read.
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("server");
    let running = server_for(&home);
    let desktop_settings = ServerSettings::load(&home).unwrap();
    let link =
        gradercraft_core::owner::new_link(&desktop_settings.session_key, "http://127.0.0.1:8100")
            .unwrap();
    let path = link.strip_prefix("http://127.0.0.1:8100").unwrap();
    let app = router(running).layer(MockConnectInfo(
        "127.0.0.1:50000".parse::<SocketAddr>().unwrap(),
    ));
    assert!(owner_cookie_set(&get(app, path, &[]).await).is_some());
}

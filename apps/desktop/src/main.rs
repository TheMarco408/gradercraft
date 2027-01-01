//! GraderCraft as a desktop app: the same server as
//! `gradercraft serve` runs inside the app, and the web app shows in the app's
//! own window. Nothing here grades: every rule stays in `gradercraft-core`,
//! and the server starts through `gradercraft_server::startup`, as the
//! command line's does.
//!
//! When a GraderCraft server for the same server folder already runs on port
//! 8100 (started from the command line), and proves it holds that folder's
//! key, the window shows that one instead of starting a second server on the
//! same course list. Anything else on the port, even one that gives the
//! right server id, is treated as another program: the app starts its own
//! server on a free port and sends nothing to it.
//!
//! Either way the window first opens a one-time link, which gives it the
//! owner cookie: being on this computer is not enough to be GraderCraft's
//! owner (see `gradercraft_core::owner`). The app can make the link itself
//! because it reads the same server folder, and so the same key, as the
//! server.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

#[cfg(target_os = "macos")]
mod install_disk;
mod updater;

use gradercraft_core::home::resolve_data_home;
use gradercraft_server::startup::{self, DEFAULT_PORT, Loopback, RunningServer};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;
use tauri::webview::{DownloadEvent, NewWindowFeatures, NewWindowResponse};
use tauri::{Manager, RunEvent, Url, WebviewUrl, WebviewWindowBuilder};
use tauri_plugin_dialog::DialogExt;
use tokio::sync::oneshot;

/// What the window shows.
enum Start {
    /// The server this app started, at this address.
    Own(Url),
    /// A server already running for the same folder.
    Running(Url),
    /// Why GraderCraft could not start.
    Failed(String),
}

/// The server inside the app, while it runs.
struct Server {
    stop: Option<oneshot::Sender<()>>,
    done: tokio::task::JoinHandle<()>,
}

/// Take the server inside the app, to stop it. `None` when this app runs
/// none, or when it is being stopped already.
fn take_server(app: &tauri::AppHandle) -> Option<Server> {
    let server = app.try_state::<std::sync::Mutex<Option<Server>>>()?;
    server.lock().ok()?.take()
}

fn address(port: u16) -> Url {
    Url::parse(&format!("http://127.0.0.1:{port}/")).expect("a loopback address")
}

/// The address the window opens first: a one-time link to `server` that
/// gives the window the owner cookie and then goes on to the plain address.
/// Without a usable key, the plain address, which says how to get in.
fn first_page(prepared: &startup::Prepared, server: &Url) -> Url {
    prepared
        .owner_link(server.as_str())
        .and_then(|link| Url::parse(&link).ok())
        .unwrap_or_else(|| server.clone())
}

/// Where the window's server is: one this app starts, listening here, or
/// one already running for the same folder that proved it holds its key.
enum Chosen {
    Own(Loopback),
    Running(Url),
}

/// Listen on `port`, or, when it is taken, use the server already there if
/// it is GraderCraft for this folder and proves it holds the folder's key
/// (see `startup::running_server`). Anything else there, an impostor or a
/// GraderCraft with another key, gets nothing: the app listens on another
/// free port instead. `Err` says why no port could be had.
async fn choose_server(prepared: &startup::Prepared, port: u16) -> Result<Chosen, String> {
    let taken = match startup::listen(port).await {
        Ok(listener) => return Ok(Chosen::Own(listener)),
        Err(e) => e,
    };
    match prepared.running_server(port).await {
        RunningServer::Proven => return Ok(Chosen::Running(address(port))),
        RunningServer::Unproven => eprintln!(
            "Port {port} answers with this server folder's id but cannot prove it holds the \
             folder's key. It may be GraderCraft started with another \
             GRADERCRAFT_SESSION_SECRET, or another program. GraderCraft starts its own \
             server on another port and sends nothing there."
        ),
        RunningServer::NotOurs => eprintln!("Port {port} is not free ({taken}): using another."),
    }
    startup::listen(0)
        .await
        .map(Chosen::Own)
        .map_err(|e| format!("No free port on this computer for GraderCraft: {e}"))
}

/// Start the server, or find the one already running for this folder. With
/// it, the page the window opens first (see [`first_page`]).
fn start(
    runtime: &tokio::runtime::Runtime,
) -> (Start, Option<Url>, Option<(startup::Prepared, Loopback)>) {
    let home = resolve_data_home();
    let prepared = match startup::prepare(&home) {
        Ok(prepared) => prepared,
        Err(e) => return (Start::Failed(format!("{e:#}")), None, None),
    };
    // Tests and hand checks use another port (GRADERCRAFT_DESKTOP_PORT).
    let port = std::env::var("GRADERCRAFT_DESKTOP_PORT")
        .ok()
        .and_then(|p| p.parse().ok())
        .unwrap_or(DEFAULT_PORT);
    match runtime.block_on(choose_server(&prepared, port)) {
        Ok(Chosen::Own(listener)) => match listener.local_addr() {
            Ok(local) => {
                let url = address(local.port());
                let first = first_page(&prepared, &url);
                (Start::Own(url), Some(first), Some((prepared, listener)))
            }
            Err(e) => (Start::Failed(e.to_string()), None, None),
        },
        Ok(Chosen::Running(url)) => {
            // A code from this app works on that server: it proved it
            // holds the same key.
            let first = first_page(&prepared, &url);
            (Start::Running(url), Some(first), None)
        }
        Err(why) => (Start::Failed(why), None, None),
    }
}

/// A file name for a download that does not replace an earlier one:
/// `grades.csv`, then `grades (2).csv`, ...
fn free_path(folder: &Path, name: &str) -> PathBuf {
    let first = folder.join(name);
    if !first.exists() {
        return first;
    }
    let path = Path::new(name);
    let stem = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("download");
    let extension = path.extension().and_then(|s| s.to_str());
    (2..)
        .map(|n| match extension {
            Some(ext) => folder.join(format!("{stem} ({n}).{ext}")),
            None => folder.join(format!("{stem} ({n})")),
        })
        .find(|candidate| !candidate.exists())
        .expect("a free name")
}

/// Where a download goes: the Downloads folder, under the name the server or
/// the address gives it.
fn download_path(url: &Url, suggested: &Path) -> PathBuf {
    let name = suggested
        .file_name()
        .and_then(|n| n.to_str())
        .filter(|n| !n.is_empty())
        .map(str::to_string)
        .or_else(|| {
            url.path_segments()
                .and_then(|mut segments| segments.next_back().map(str::to_string))
                .filter(|n| !n.is_empty())
        })
        .unwrap_or_else(|| "GraderCraft download".to_string());
    let downloads = std::env::home_dir()
        .map(|home| home.join("Downloads"))
        .filter(|d| d.is_dir())
        .unwrap_or_else(std::env::temp_dir);
    free_path(&downloads, &name)
}

/// Whether an address that leaves the app may be handed to the system to
/// open: only web pages (`http`, `https`) and email (`mailto`). The system
/// opens any other scheme with whatever program claims it: a `file:` address
/// could start a program on the computer, and a custom scheme (`ssh:`,
/// `vscode:`) could make another app act, so a page that leaves the app
/// cannot do either.
fn opens_outside(url: &Url) -> bool {
    matches!(url.scheme(), "http" | "https" | "mailto")
}

/// Open an address outside GraderCraft in the person's own browser, or
/// email program for `mailto:`. Any other kind of address is refused (see
/// [`opens_outside`]).
fn open_in_browser(url: &Url) {
    if !opens_outside(url) {
        eprintln!("Not opening {url}: only web and email addresses leave GraderCraft.");
        return;
    }
    let url = url.as_str();
    #[cfg(target_os = "macos")]
    let result = std::process::Command::new("open").arg(url).spawn();
    #[cfg(target_os = "windows")]
    let result = std::process::Command::new("explorer").arg(url).spawn();
    #[cfg(all(unix, not(target_os = "macos")))]
    let result = std::process::Command::new("xdg-open").arg(url).spawn();
    if let Err(e) = result {
        eprintln!("Could not open {url}: {e}");
    }
}

/// Whether an address belongs in the app's windows: GraderCraft's own pages,
/// and what they make themselves (`blob:` is a picture or PDF in memory).
fn is_ours(url: &Url, home: &Url) -> bool {
    url.origin() == home.origin() || matches!(url.scheme(), "about" | "blob" | "data")
}

/// Where a download is saved. Every window needs this, or it cannot download.
fn on_download(event: DownloadEvent<'_>) -> bool {
    if let DownloadEvent::Requested { url, destination } = event {
        *destination = download_path(&url, destination);
    }
    true
}

/// What a link that asks for a new tab does (Open in new tab, a scanned PDF):
/// the app has no tabs, so GraderCraft's own pages get a second window, and any
/// other address opens in the person's browser.
fn open_new_window(
    app: &tauri::AppHandle,
    home: &Url,
    url: &Url,
    features: NewWindowFeatures,
) -> NewWindowResponse<tauri::Wry> {
    if !is_ours(url, home) {
        open_in_browser(url);
        return NewWindowResponse::Deny;
    }
    // Each window needs a name of its own.
    static OPENED: AtomicUsize = AtomicUsize::new(1);
    let label = format!("opened-{}", OPENED.fetch_add(1, Ordering::Relaxed));
    let home = home.clone();
    // The page that asked loads the address itself, so this starts empty.
    let blank = WebviewUrl::External(Url::parse("about:blank").expect("a valid address"));
    let window = WebviewWindowBuilder::new(app, label, blank)
        .title("GraderCraft")
        .inner_size(1000.0, 760.0)
        .window_features(features)
        .on_navigation(move |to| {
            let ours = is_ours(to, &home);
            if !ours {
                open_in_browser(to);
            }
            ours
        })
        .on_download(|_, event| on_download(event))
        .build();
    match window {
        Ok(window) => NewWindowResponse::Create { window },
        Err(e) => {
            eprintln!("Could not open a window for {url}: {e}");
            NewWindowResponse::Deny
        }
    }
}

/// The native folder window, attached to GraderCraft's own. Waits for the
/// answer, so it is never called on the main thread (the server calls it on
/// a thread for waiting work).
fn choose_folder(
    app: &tauri::AppHandle,
    start: Option<&Path>,
    prompt: &str,
) -> Result<Option<PathBuf>, String> {
    let mut dialog = app.dialog().file().set_title(prompt);
    if let Some(start) = start.filter(|s| s.is_dir()) {
        dialog = dialog.set_directory(start);
    }
    if let Some(window) = app.get_webview_window("main") {
        dialog = dialog.set_parent(&window);
    }
    dialog
        .blocking_pick_folder()
        .map(|folder| folder.into_path().map_err(|e| e.to_string()))
        .transpose()
}

fn main() -> std::process::ExitCode {
    // An AI assistant's folder names this app as the program to run.
    if let Some(done) = gradercraft_agent::from_command_line() {
        return done;
    }
    #[cfg(target_os = "macos")]
    install_disk::eject_in_background();
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .expect("a tokio runtime");
    let (start, first, own) = start(&runtime);
    let server_url = match &start {
        Start::Own(url) | Start::Running(url) => Some(url.clone()),
        Start::Failed(_) => None,
    };

    let app = tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .setup(move |app| {
            let handle = app.handle().clone();
            app.manage(updater::Installing::default());
            if let Some((prepared, listener)) = own {
                let asking = handle.clone();
                prepared
                    .state
                    .inner
                    .folder_window
                    .set(move |start, prompt| choose_folder(&asking, start, prompt));
                // Only with a server of its own: another program's server
                // would go on in the old version.
                updater::offer(&handle, &prepared.state, runtime.handle());
                let (stop, stopped) = oneshot::channel::<()>();
                let quit = handle.clone();
                let done = runtime.spawn(async move {
                    if let Err(e) = startup::run(listener, prepared, async {
                        let _ = stopped.await;
                    })
                    .await
                    {
                        eprintln!("GraderCraft stopped: {e}");
                    }
                    // Quit in the web app stops the server: close the app too.
                    // An update stops it as well, and still needs the app.
                    if !updater::is_installing(&quit) {
                        quit.exit(0);
                    }
                });
                app.manage(std::sync::Mutex::new(Some(Server {
                    stop: Some(stop),
                    done,
                })));
            }
            app.manage(runtime);

            let window = match &start {
                Start::Own(url) | Start::Running(url) => {
                    let home = url.clone();
                    let (opener, opener_home) = (app.handle().clone(), url.clone());
                    // The one-time link: it sets the owner cookie and goes
                    // on to the plain address, so the code is not kept.
                    let first = first.clone().unwrap_or_else(|| url.clone());
                    WebviewWindowBuilder::new(app, "main", WebviewUrl::External(first))
                        .on_navigation(move |to| {
                            // GraderCraft's own pages stay in the window;
                            // anything else opens in the browser.
                            let ours = is_ours(to, &home);
                            if !ours {
                                open_in_browser(to);
                            }
                            ours
                        })
                        .on_new_window(move |to, features| {
                            open_new_window(&opener, &opener_home, &to, features)
                        })
                }
                Start::Failed(error) => {
                    let message = serde_json::to_string(error).unwrap_or_default();
                    WebviewWindowBuilder::new(app, "main", WebviewUrl::App("index.html".into()))
                        .initialization_script(format!("window.GRADERCRAFT_ERROR = {message};"))
                }
            };
            window
                .title("GraderCraft")
                .inner_size(1280.0, 860.0)
                .min_inner_size(900.0, 600.0)
                .on_download(|_, event| on_download(event))
                .build()?;
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("the GraderCraft window");

    if let Some(url) = &server_url {
        println!("GraderCraft is running at {url}");
    }
    app.run(|handle, event| match event {
        // Closing the last window during an installation does not end the
        // app: it could be left half replaced. No code means the person
        // asked; the restart after the update has one.
        RunEvent::ExitRequested {
            api, code: None, ..
        } if updater::is_installing(handle) => api.prevent_exit(),
        RunEvent::Exit => {
            updater::wait_for_install(handle);
            // Let the server finish what it is writing before the app goes.
            let runtime = handle.try_state::<tokio::runtime::Runtime>();
            if let (Some(mut server), Some(runtime)) = (take_server(handle), runtime) {
                if let Some(stop) = server.stop.take() {
                    let _ = stop.send(());
                }
                let _ = runtime.block_on(async {
                    tokio::time::timeout(Duration::from_secs(5), &mut server.done).await
                });
            }
        }
        _ => {}
    });
    std::process::ExitCode::SUCCESS
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_window_opens_a_one_time_link_to_its_own_server() {
        // A scratch server folder, never the real one.
        let home =
            std::env::temp_dir().join(format!("gradercraft-desktop-test-{}", std::process::id()));
        let prepared = startup::prepare(&home).unwrap();
        let server = address(8199);
        let first = first_page(&prepared, &server);
        // The same server, so the window keeps it, at the link's page.
        assert!(is_ours(&first, &server));
        assert_eq!(first.path(), "/auth/owner");
        let code = first.query().unwrap().strip_prefix("code=").unwrap();
        assert_eq!(code.len(), 144);
        // A new code each time.
        assert_ne!(first, first_page(&prepared, &server));
        drop(prepared);
        let _ = std::fs::remove_dir_all(&home);
    }

    /// A scratch server folder, never the real one, prepared as the app
    /// prepares its own.
    fn scratch(name: &str) -> (PathBuf, startup::Prepared) {
        let home =
            std::env::temp_dir().join(format!("gradercraft-desktop-{name}-{}", std::process::id()));
        let prepared = startup::prepare(&home).unwrap();
        (home, prepared)
    }

    #[test]
    fn the_desktop_identifier_is_the_one_the_assistant_is_kept_from() {
        let config: serde_json::Value =
            serde_json::from_str(include_str!("../tauri.conf.json")).unwrap();
        assert_eq!(
            config["identifier"],
            gradercraft_core::assistant::DESKTOP_APP_ID
        );
    }

    #[tokio::test]
    async fn an_impostor_on_the_port_gets_no_code_and_the_app_uses_another_port() {
        use std::sync::{Arc, Mutex};
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let (home, prepared) = scratch("impostor");
        let id = prepared.server_id().to_string();
        // Another program on the port, repeating this folder's public server
        // id and making up a proof; it notes every request it gets.
        let impostor = tokio::net::TcpListener::bind(("127.0.0.1", 0))
            .await
            .unwrap();
        let port = impostor.local_addr().unwrap().port();
        let asked = Arc::new(Mutex::new(Vec::<String>::new()));
        let noted = asked.clone();
        tokio::spawn(async move {
            while let Ok((mut stream, _)) = impostor.accept().await {
                let mut request = vec![0u8; 4096];
                let read = stream.read(&mut request).await.unwrap_or(0);
                let request = String::from_utf8_lossy(&request[..read]).to_string();
                let line = request.lines().next().unwrap_or("").to_string();
                let body = if line.starts_with("GET /api/server/proof") {
                    format!("{{\"proof\": \"{}\"}}", "00".repeat(32))
                } else {
                    format!("{{\"id\": \"{id}\"}}")
                };
                noted.lock().unwrap().push(line);
                let answer = format!(
                    "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\n\
                     content-length: {}\r\nconnection: close\r\n\r\n{body}",
                    body.len()
                );
                let _ = stream.write_all(answer.as_bytes()).await;
            }
        });
        let chosen = choose_server(&prepared, port).await.unwrap();
        let Chosen::Own(listener) = chosen else {
            panic!("the impostor was trusted");
        };
        assert_ne!(listener.local_addr().unwrap().port(), port);
        // It was asked for the id and the proof, and never sent a code.
        let asked = asked.lock().unwrap().clone();
        assert!(
            asked
                .iter()
                .any(|line| line.starts_with("GET /api/server/proof"))
        );
        assert!(
            !asked.iter().any(|line| line.contains("/auth/owner")),
            "{asked:?}"
        );
        drop(prepared);
        let _ = std::fs::remove_dir_all(&home);
    }

    #[tokio::test]
    async fn a_server_that_proves_the_key_is_used_as_it_is() {
        let (home, prepared) = scratch("proven");
        // The same folder served from the command line, on a free port.
        let running = startup::prepare(&home).unwrap();
        let listener = startup::listen(0).await.unwrap();
        let port = listener.local_addr().unwrap().port();
        tokio::spawn(startup::run(listener, running, std::future::pending()));
        match choose_server(&prepared, port).await.unwrap() {
            Chosen::Running(url) => assert_eq!(url, address(port)),
            Chosen::Own(_) => panic!("the running server was not used"),
        }
        drop(prepared);
        let _ = std::fs::remove_dir_all(&home);
    }

    #[test]
    fn only_web_and_email_addresses_leave_the_app() {
        for allowed in [
            "http://example.org/a",
            "https://canvas.example.edu/courses/1",
            "mailto:teacher@example.org",
            "HTTPS://example.org/",
        ] {
            assert!(opens_outside(&Url::parse(allowed).unwrap()), "{allowed}");
        }
        for refused in [
            "file:///Applications/Calculator.app",
            "file:///C:/Windows/System32/calc.exe",
            "javascript:alert(1)",
            "vscode://file/etc/passwd",
            "ssh://example.org",
            "smb://server/share",
            "data:text/html,hi",
            "blob:http://127.0.0.1:8100/x",
            "about:blank",
            "ftp://example.org/",
        ] {
            assert!(!opens_outside(&Url::parse(refused).unwrap()), "{refused}");
        }
    }
}

//! GraderCraft as a desktop app: the same server as
//! `gradercraft serve` runs inside the app, and the web app shows in the app's
//! own window. Nothing here grades: every rule stays in `gradercraft-core`,
//! and the server starts through `gradercraft_server::startup`, as the
//! command line's does.
//!
//! When a GraderCraft server for the same server folder already runs on port
//! 8100 (started from the command line), the window shows that one instead of
//! starting a second server on the same course list.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

#[cfg(target_os = "macos")]
mod install_disk;

use gradercraft_core::home::resolve_data_home;
use gradercraft_server::startup::{self, DEFAULT_PORT};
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

fn address(port: u16) -> Url {
    Url::parse(&format!("http://127.0.0.1:{port}/")).expect("a loopback address")
}

/// Start the server, or find the one already running for this folder.
fn start(
    runtime: &tokio::runtime::Runtime,
) -> (Start, Option<(startup::Prepared, tokio::net::TcpListener)>) {
    let home = resolve_data_home();
    let prepared = match startup::prepare(&home) {
        Ok(prepared) => prepared,
        Err(e) => return (Start::Failed(format!("{e:#}")), None),
    };
    // Tests and hand checks use another port (GRADERCRAFT_DESKTOP_PORT).
    let port = std::env::var("GRADERCRAFT_DESKTOP_PORT")
        .ok()
        .and_then(|p| p.parse().ok())
        .unwrap_or(DEFAULT_PORT);
    let listener = runtime.block_on(async {
        match startup::listen(port).await {
            Ok(listener) => Ok(listener),
            Err(_) => {
                if startup::running_server_id(port).await.as_deref() == Some(prepared.server_id()) {
                    return Err(Some(address(port)));
                }
                // Something else has the usual port: any free one will do.
                startup::listen(0).await.map_err(|_| None)
            }
        }
    });
    match listener {
        Ok(listener) => match listener.local_addr() {
            Ok(local) => (
                Start::Own(address(local.port())),
                Some((prepared, listener)),
            ),
            Err(e) => (Start::Failed(e.to_string()), None),
        },
        Err(Some(url)) => (Start::Running(url), None),
        Err(None) => (
            Start::Failed("No free port on this computer for GraderCraft.".into()),
            None,
        ),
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

/// Open an address outside GraderCraft in the person's own browser.
fn open_in_browser(url: &Url) {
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

/// What a link that asks for a new tab does (Open image, a scanned PDF): the
/// app has no tabs, so GraderCraft's own pages get a second window, and any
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
    let (start, own) = start(&runtime);
    let server_url = match &start {
        Start::Own(url) | Start::Running(url) => Some(url.clone()),
        Start::Failed(_) => None,
    };

    let app = tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .setup(move |app| {
            let handle = app.handle().clone();
            if let Some((prepared, listener)) = own {
                let asking = handle.clone();
                prepared
                    .state
                    .inner
                    .folder_window
                    .set(move |start, prompt| choose_folder(&asking, start, prompt));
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
                    quit.exit(0);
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
                    WebviewWindowBuilder::new(app, "main", WebviewUrl::External(url.clone()))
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
    app.run(|handle, event| {
        if let RunEvent::Exit = event {
            // Let the server finish what it is writing before the app goes.
            let state = handle.try_state::<std::sync::Mutex<Option<Server>>>();
            let runtime = handle.try_state::<tokio::runtime::Runtime>();
            if let (Some(state), Some(runtime)) = (state, runtime) {
                let server = state.lock().ok().and_then(|mut s| s.take());
                if let Some(mut server) = server {
                    if let Some(stop) = server.stop.take() {
                        let _ = stop.send(());
                    }
                    let _ = runtime.block_on(async {
                        tokio::time::timeout(Duration::from_secs(5), &mut server.done).await
                    });
                }
            }
        }
    });
    std::process::ExitCode::SUCCESS
}

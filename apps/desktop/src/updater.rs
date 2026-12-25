//! Update and restart: replaces the installed app with the newest version,
//! for the button on the This computer page. The page only asks the server;
//! everything here is driven from Rust, and the page is given no way to
//! reach the updater itself.
//!
//! The order matters, because the app contains the server that writes the
//! grades ([`update`]):
//!
//! 1. Download the update. `tauri-plugin-updater` checks its signature with
//!    the public key built into this app, and gives an error instead of the
//!    file when it is wrong, so nothing else ever reaches step 4.
//! 2. Hold the server still: refuse new changes, let the ones being saved
//!    finish, and give up if other work has begun during the download.
//! 3. Stop the server.
//! 4. Install. On a Mac the plugin swaps the app's folder for the new one; on
//!    Windows it starts the installer and ends this process at once, which is
//!    why nothing may still be writing by then.
//! 5. Open GraderCraft again. When step 4 failed that is the old version,
//!    after a message that says why.
//!
//! A failure in steps 1 or 2 changes nothing: the app goes on as it was, and
//! the page says why.

use crate::take_server;
use gradercraft_core::update_install::{InstallRun, still_busy};
use gradercraft_server::AppState;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Manager, Url};
use tauri_plugin_dialog::{DialogExt, MessageDialogKind};
use tauri_plugin_updater::{Error, Update, UpdaterBuilder, UpdaterExt};

/// How long asking which version is the newest may take.
const ASK_WITHIN: Duration = Duration::from_secs(30);
/// How long a connection may take to open, and a download may stand still.
/// The plugin itself waits for ever. A slow download that goes on is fine.
const STALLED: Duration = Duration::from_secs(60);
/// How long the server may take to stop. It gives itself five seconds; by
/// now it is only sending pages.
const STOP_WITHIN: Duration = Duration::from_secs(15);
/// How long quitting waits for an installation under way (see
/// [`wait_for_install`]).
const INSTALL_WITHIN: Duration = Duration::from_secs(60);

/// Whether the server is being stopped, or was, to install an update. The
/// app then stays open, although its server ends and its window may close.
#[derive(Default)]
pub struct Installing(AtomicBool);

/// Whether an update is being installed right now.
pub fn is_installing(app: &AppHandle) -> bool {
    app.state::<Installing>().0.load(Ordering::SeqCst)
}

fn set_installing(app: &AppHandle, installing: bool) {
    app.state::<Installing>()
        .0
        .store(installing, Ordering::SeqCst);
}

/// Before the app ends by a way that cannot be refused (Quit in the Mac's
/// menu, shutting down): let an installation under way finish, so the app is
/// not left half replaced. Not for ever: the person wants to quit.
pub fn wait_for_install(app: &AppHandle) {
    let started = Instant::now();
    while is_installing(app) && started.elapsed() < INSTALL_WITHIN {
        std::thread::sleep(Duration::from_millis(100));
    }
}

/// Turn on updating for `server`, which runs inside this app, when this app
/// can replace itself. Otherwise the page offers the download instead.
pub fn offer(app: &AppHandle, server: &AppState, runtime: &tokio::runtime::Handle) {
    if !can_replace_itself(app) {
        return;
    }
    let (app, runtime) = (app.clone(), runtime.clone());
    // Weak: the server's state holds this closure, which must not hold it.
    let inner = std::sync::Arc::downgrade(&server.inner);
    server.inner.installer.set(move |run| {
        let Some(inner) = inner.upgrade() else {
            return;
        };
        let desktop = Desktop { app: app.clone() };
        runtime.spawn(async move { update(&desktop, &AppState { inner }, run).await });
    });
}

/// Whether this app was released with an update key and runs from a place
/// where it can be replaced.
fn can_replace_itself(app: &AppHandle) -> bool {
    // A build for development is replaced by building it again.
    !cfg!(debug_assertions)
        && has_key(&app.config().plugins.0)
        && tauri::process::current_binary(&app.env()).is_ok_and(|exe| is_installed(&exe))
}

/// Whether `tauri.conf.json` names the public key updates are checked with.
/// Without it no update could be trusted, so none is offered.
fn has_key(plugins: &std::collections::HashMap<String, serde_json::Value>) -> bool {
    plugins
        .get("updater")
        .and_then(|updater| updater["pubkey"].as_str())
        .is_some_and(|key| !key.trim().is_empty())
}

/// On a Mac: whether `exe` is in an app (`GraderCraft.app/Contents/MacOS/`)
/// that is neither on the installer's disk nor a passing copy of it.
#[cfg(target_os = "macos")]
fn is_installed(exe: &Path) -> bool {
    let Some(app) = bundle(exe) else {
        return false;
    };
    // macOS opens an app that was just downloaded and never moved from a
    // hidden read-only copy in a folder of this name.
    let translocated = app.iter().any(|part| part == "AppTranslocation");
    // The installer's disk image cannot be written to.
    let read_only = rustix::fs::statvfs(app).map_or(true, |volume| {
        volume
            .f_flag
            .contains(rustix::fs::StatVfsMountFlags::RDONLY)
    });
    !translocated && !read_only
}

/// The `.app` folder `exe` is the program of.
#[cfg(target_os = "macos")]
fn bundle(exe: &Path) -> Option<&Path> {
    let programs = exe.parent().filter(|p| p.ends_with("Contents/MacOS"))?;
    let app = programs.parent()?.parent()?;
    app.extension()
        .is_some_and(|kind| kind == "app")
        .then_some(app)
}

/// On Windows: whether the installer put this program here. Tauri's bundler
/// writes the kind of installer into the program.
#[cfg(target_os = "windows")]
fn is_installed(_exe: &Path) -> bool {
    use tauri::utils::{config::BundleType, platform::bundle_type};
    matches!(bundle_type(), Some(BundleType::Nsis))
}

/// GraderCraft has no installer for other systems.
#[cfg(not(any(target_os = "macos", target_os = "windows")))]
fn is_installed(_exe: &Path) -> bool {
    false
}

/// The steps that need the network, the installed app or a window, so that
/// tests can check the order without them.
trait World: Sync {
    /// A downloaded update whose signature is right.
    type Package: Send;

    /// Download the newest version and check its signature, or say why not.
    fn fetch(&self, run: &InstallRun)
    -> impl Future<Output = Result<Self::Package, String>> + Send;
    /// Stop the server and wait for its end. `false` when it is not there to
    /// be stopped, because the app is quitting already.
    fn stop_server(&self) -> impl Future<Output = bool> + Send;
    /// Replace the app, or say why it was not. Does not return on Windows
    /// when it succeeds.
    fn install(&self, package: Self::Package) -> impl Future<Output = Result<(), String>> + Send;
    /// Open the app again, after telling the person `problem`, if any.
    fn reopen(&self, problem: Option<String>) -> impl Future<Output = ()> + Send;
}

/// Do one update from beginning to end, in the order the file's comment gives.
async fn update(world: &impl World, server: &AppState, run: InstallRun) {
    let package = match world.fetch(&run).await {
        Ok(package) => package,
        Err(why) => return run.failed(why),
    };
    run.installing();
    // Kept until the end: nothing may be written again before the app ends.
    let paused = match server.pause_for_update().await {
        Ok(paused) => paused,
        Err(busy) => return run.failed(still_busy(&busy)),
    };
    if !world.stop_server().await {
        drop(paused);
        return run.failed("GraderCraft is closing. Open it again to update it.");
    }
    // From here on there is no server and no page: whatever happens, the app
    // has to be opened again.
    let problem = world.install(package).await.err();
    world.reopen(problem).await;
}

/// The real steps, in the app.
struct Desktop {
    app: AppHandle,
}

/// An update that was downloaded and checked, ready to install.
struct Package {
    update: Update,
    bytes: Vec<u8>,
}

impl World for Desktop {
    type Package = Package;

    async fn fetch(&self, run: &InstallRun) -> Result<Package, String> {
        fetch(self.app.updater_builder(), run).await
    }

    async fn stop_server(&self) -> bool {
        // First, so that the server's end does not close the app.
        set_installing(&self.app, true);
        let Some(mut server) = take_server(&self.app) else {
            set_installing(&self.app, false);
            return false;
        };
        self.show_waiting_page();
        if let Some(stop) = server.stop.take() {
            let _ = stop.send(());
        }
        // Everything that writes has ended already (`pause_for_update`), so a
        // server that does not stop in time holds nothing that could be lost.
        let _ = tokio::time::timeout(STOP_WITHIN, &mut server.done).await;
        true
    }

    async fn install(&self, package: Package) -> Result<(), String> {
        // It unpacks files, and may wait for the person's password, which
        // needs the main thread free: so on a thread for waiting work.
        tokio::task::spawn_blocking(move || install(&package))
            .await
            .unwrap_or_else(|_| Err("The installation stopped unexpectedly.".into()))
    }

    async fn reopen(&self, problem: Option<String>) {
        set_installing(&self.app, false);
        if let Some(why) = problem {
            let dialog = self
                .app
                .dialog()
                .message(why)
                .title("GraderCraft was not updated")
                .kind(MessageDialogKind::Error);
            let _ = tokio::task::spawn_blocking(move || dialog.blocking_show()).await;
        }
        let still_there =
            tauri::process::current_binary(&self.app.env()).is_ok_and(|exe| exe.exists());
        if still_there {
            self.app.request_restart();
        } else {
            // The message said where the app was left.
            self.app.exit(0);
        }
    }
}

impl Desktop {
    /// Show that GraderCraft is being updated, instead of a page whose server
    /// is gone. Other windows (an opened scan) close.
    fn show_waiting_page(&self) {
        for (label, window) in self.app.webview_windows() {
            let shown = if label == "main" {
                window.navigate(waiting_page())
            } else {
                window.destroy()
            };
            if let Err(e) = shown {
                eprintln!("A window could not show that GraderCraft is being updated: {e}");
            }
        }
    }
}

/// The page shown while the app is replaced, as an address that holds the
/// page itself, because no server is there to give it.
fn waiting_page() -> Url {
    let html = include_str!("../loading/updating.html");
    let mut address = String::from("data:text/html;charset=utf-8,");
    for byte in html.bytes() {
        if byte.is_ascii_alphanumeric() {
            address.push(byte.into());
        } else {
            address.push_str(&format!("%{byte:02X}"));
        }
    }
    Url::parse(&address).expect("a valid address")
}

/// Find and download the newest version with `updater`. The plugin checks
/// the download's signature before it gives it out.
async fn fetch(updater: UpdaterBuilder, run: &InstallRun) -> Result<Package, String> {
    let found = async {
        updater
            .timeout(ASK_WITHIN)
            .configure_client(|client| client.connect_timeout(STALLED).read_timeout(STALLED))
            // On Windows the plugin would hide the windows before it starts
            // the installer. If the installer cannot start, a hidden app
            // would be left; when it does start, this process ends anyway.
            .on_before_exit(|| {})
            .build()?
            .check()
            .await
    };
    let update = found
        .await
        .map_err(|e| reason(&e))?
        .ok_or("GraderCraft is up to date: there is no newer version to install.")?;
    run.found(&update.version);
    let bytes = update
        .download(|more, total| run.received(more as u64, total), || {})
        .await
        .map_err(|e| reason(&e))?;
    Ok(Package { update, bytes })
}

/// Put the update in the place of this app.
fn install(package: &Package) -> Result<(), String> {
    package.update.install(&package.bytes).map_err(|e| match e {
        // The one case in which the old app is not where it was.
        Error::PreviousAppNotRestored(_) => reason(&e),
        _ => format!(
            "{} Your GraderCraft was not changed and opens again now.",
            reason(&e)
        ),
    })
}

/// Why an update failed, for the person. The exact error goes to the log.
fn reason(error: &Error) -> String {
    eprintln!("The update failed: {error}");
    match error {
        Error::Reqwest(_) | Error::Network(_) | Error::ReleaseNotFound => {
            "The update could not be downloaded. Check your internet connection and try again."
                .into()
        }
        Error::Minisign(_)
        | Error::Base64(_)
        | Error::SignatureUtf8(_)
        | Error::SignedVersionMismatch { .. }
        | Error::MissingSignedVersion => {
            "The downloaded update did not pass its safety check, so it was not installed. \
             Try again later, or download the new version from GraderCraft's GitHub page."
                .into()
        }
        Error::TargetNotFound(_) | Error::TargetsNotFound(_) => {
            "The new version has no update for this kind of computer.".into()
        }
        Error::Io(e) if e.kind() == std::io::ErrorKind::PermissionDenied => {
            "GraderCraft was not allowed to replace itself. Ask someone who may install \
             programs on this computer."
                .into()
        }
        Error::PreviousAppNotRestored(kept) => format!(
            "The update could not be installed, and GraderCraft could not be put back in its \
             place. It is here: {}. Move it to your Applications folder to use it. Your courses \
             are not affected.",
            kept.display()
        ),
        _ => format!("The update could not be installed ({error})."),
    }
}

#[cfg(test)]
mod tests;

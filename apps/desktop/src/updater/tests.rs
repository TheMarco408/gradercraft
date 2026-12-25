//! The order of an update, with stand-ins for the network, the app and the
//! window; and the plugin itself, with a made-up key, a made-up app in a
//! scratch folder and a server on this computer that gives out the update.
//! Nothing here reaches the internet or the installed GraderCraft.

use super::*;
use base64::{Engine, engine::general_purpose::STANDARD};
use gradercraft_core::update_install::{InstallStatus, UpdateInstall};
use minisign::{KeyAlgorithm, KeyPair};
use std::sync::{Arc, Mutex};
use tauri::test::{MockRuntime, mock_builder, mock_context, noop_assets};

/// A server's state in a scratch folder, never the real one.
fn scratch() -> (tempfile::TempDir, AppState) {
    let dir = tempfile::tempdir().unwrap();
    let prepared = gradercraft_server::startup::prepare(&dir.path().join("server")).unwrap();
    let state = prepared.state.clone();
    (dir, state)
}

/// Stand-ins that note each step they are asked for.
#[derive(Default)]
struct Fake {
    steps: Mutex<Vec<String>>,
    /// The download fails.
    offline: bool,
    /// Work that starts while the update is downloaded.
    starts: Mutex<Option<gradercraft_core::activity::Activities>>,
    /// Kept so that the work goes on.
    work: Mutex<Option<gradercraft_core::activity::Doing>>,
    /// The app is quitting, so there is no server to stop.
    quitting: bool,
    /// The app cannot be replaced.
    install_fails: bool,
}

impl Fake {
    fn note(&self, step: impl Into<String>) {
        self.steps.lock().unwrap().push(step.into());
    }
}

impl World for Fake {
    type Package = &'static str;

    async fn fetch(&self, run: &InstallRun) -> Result<&'static str, String> {
        self.note("fetch");
        run.found("1.2.3");
        if self.offline {
            return Err("No internet.".into());
        }
        if let Some(activities) = self.starts.lock().unwrap().take() {
            *self.work.lock().unwrap() = Some(activities.begin("Scans are being processed"));
        }
        Ok("package")
    }

    async fn stop_server(&self) -> bool {
        self.note("stop");
        !self.quitting
    }

    async fn install(&self, package: &'static str) -> Result<(), String> {
        self.note(format!("install {package}"));
        if self.install_fails {
            Err("The disk is full.".into())
        } else {
            Ok(())
        }
    }

    async fn reopen(&self, problem: Option<String>) {
        self.note(format!("reopen {problem:?}"));
    }
}

/// Run one update with these stand-ins: the steps it took, and what the page
/// would show then.
async fn run(fake: Fake, server: &AppState) -> (Vec<String>, UpdateInstall) {
    let started = Arc::new(Mutex::new(None));
    let kept = started.clone();
    let installer = &server.inner.installer;
    installer.set(move |run| *kept.lock().unwrap() = Some(run));
    installer.begin(Vec::new()).unwrap();
    let run = started.lock().unwrap().take().unwrap();
    update(&fake, server, run).await;
    let steps = fake.steps.lock().unwrap().clone();
    (steps, installer.state(Vec::new()))
}

#[tokio::test]
async fn an_update_stops_the_server_before_it_installs_and_reopens_after() {
    let (_dir, server) = scratch();
    let (steps, _) = run(Fake::default(), &server).await;
    assert_eq!(steps, ["fetch", "stop", "install package", "reopen None"]);
}

#[tokio::test]
async fn a_failed_download_stops_nothing() {
    let (_dir, server) = scratch();
    let fake = Fake {
        offline: true,
        ..Fake::default()
    };
    let (steps, state) = run(fake, &server).await;
    assert_eq!(steps, ["fetch"]);
    assert_eq!(
        (state.status(), state.message()),
        (InstallStatus::Failed, "No internet.")
    );
}

#[tokio::test]
async fn work_begun_during_the_download_is_not_interrupted() {
    let (_dir, server) = scratch();
    let fake = Fake {
        starts: Mutex::new(Some(server.inner.activities.clone())),
        ..Fake::default()
    };
    let (steps, state) = run(fake, &server).await;
    assert_eq!(steps, ["fetch"]);
    assert_eq!(state.status(), InstallStatus::Failed);
    assert!(
        state.message().contains("Scans are being processed"),
        "{}",
        state.message()
    );
    // Changes are taken again.
    assert!(server.inner.activities.admit(None).is_some());
}

#[tokio::test]
async fn an_app_that_is_quitting_is_not_replaced() {
    let (_dir, server) = scratch();
    let fake = Fake {
        quitting: true,
        ..Fake::default()
    };
    let (steps, state) = run(fake, &server).await;
    assert_eq!(steps, ["fetch", "stop"]);
    assert_eq!(state.status(), InstallStatus::Failed);
}

#[tokio::test]
async fn when_installing_fails_the_app_reopens_and_says_why() {
    let (_dir, server) = scratch();
    let fake = Fake {
        install_fails: true,
        ..Fake::default()
    };
    let (steps, _) = run(fake, &server).await;
    assert_eq!(
        steps,
        [
            "fetch",
            "stop",
            "install package",
            "reopen Some(\"The disk is full.\")"
        ]
    );
}

#[test]
fn the_update_settings_are_accepted_and_an_empty_key_turns_updating_off() {
    let config: serde_json::Value =
        serde_json::from_str(include_str!("../../tauri.conf.json")).unwrap();
    let updater = config["plugins"]["updater"].clone();
    let with_key = |key: &str| {
        let mut updater = updater.clone();
        updater["pubkey"] = key.into();
        std::collections::HashMap::from([("updater".to_string(), updater)])
    };
    assert!(!has_key(&with_key("")));
    assert!(!has_key(&with_key("  ")));
    assert!(!has_key(&Default::default()));
    assert!(has_key(&with_key("abc")));
    // The app starts with either.
    for key in ["", "abc"] {
        let mut context = mock_context::<MockRuntime, _>(noop_assets());
        context.config_mut().plugins.0 = with_key(key);
        mock_builder()
            .plugin(tauri_plugin_updater::Builder::new().build())
            .build(context)
            .unwrap();
    }
}

#[test]
fn the_waiting_page_is_whole_and_stays_in_the_window() {
    let page = waiting_page();
    assert_eq!(page.scheme(), "data");
    assert!(page.as_str().contains("Updating%20GraderCraft"));
    let home = Url::parse("http://127.0.0.1:8199/").unwrap();
    assert!(crate::is_ours(&page, &home));
}

#[cfg(target_os = "macos")]
#[test]
fn only_an_app_on_a_disk_that_can_be_written_to_replaces_itself() {
    let dir = tempfile::tempdir().unwrap();
    let exe = |folder: &str| {
        let programs = dir.path().join(folder).join("Contents/MacOS");
        std::fs::create_dir_all(&programs).unwrap();
        programs.join("GraderCraft")
    };
    assert!(is_installed(&exe("Applications/GraderCraft.app")));
    assert!(!is_installed(&exe("AppTranslocation/1/d/GraderCraft.app")));
    // A build's program, in no app.
    assert!(!is_installed(
        &dir.path().join("target/release/gradercraft")
    ));
    assert!(!is_installed(&exe("GraderCraft")));
    // The system's own disk is read-only, like an installer's.
    assert!(!is_installed(Path::new(
        "/System/Applications/Calculator.app/Contents/MacOS/Calculator"
    )));
}

/// Gives out a made-up release on this computer: the list of versions at
/// `/latest.json`, and the update itself anywhere else. Returns its address.
async fn releases(version: &str, signature: String, file: Vec<u8>) -> String {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0))
        .await
        .unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let latest = serde_json::json!({
        "version": version,
        "url": format!("{base}/update"),
        "signature": signature,
    })
    .to_string();
    tokio::spawn(async move {
        while let Ok((mut stream, _)) = listener.accept().await {
            let mut request = vec![0u8; 8192];
            let read = stream.read(&mut request).await.unwrap_or(0);
            let body = if request[..read].starts_with(b"GET /latest.json") {
                latest.clone().into_bytes()
            } else {
                file.clone()
            };
            let head = format!(
                "HTTP/1.1 200 OK\r\ncontent-length: {}\r\nconnection: close\r\n\r\n",
                body.len()
            );
            let _ = stream.write_all(head.as_bytes()).await;
            let _ = stream.write_all(&body).await;
        }
    });
    format!("{base}/latest.json")
}

/// Sign `file` as Tauri's bundler does.
fn sign(keys: &KeyPair, file: &[u8]) -> String {
    let signature = minisign::sign(None, &keys.sk, file, Some("made up"), None).unwrap();
    STANDARD.encode(signature.into_string())
}

/// What [`fetch`] makes of `file` with `signature`, published as `version`,
/// for the made-up app whose program is `exe` and which trusts `keys`.
async fn fetched(
    keys: &KeyPair,
    exe: &Path,
    version: &str,
    signature: String,
    file: Vec<u8>,
) -> (Result<Package, String>, UpdateInstall) {
    let app = mock_builder()
        .plugin(tauri_plugin_updater::Builder::new().build())
        .build({
            let mut context = mock_context::<MockRuntime, _>(noop_assets());
            context.config_mut().plugins.0.insert(
                "updater".into(),
                serde_json::json!({"pubkey": "", "endpoints": []}),
            );
            context
        })
        .unwrap();
    let endpoint = releases(version, signature, file).await;
    let updater = app
        .updater_builder()
        .no_proxy()
        .executable_path(exe)
        .pubkey(STANDARD.encode(keys.pk.to_box().unwrap().into_string()))
        .endpoints(vec![Url::parse(&endpoint).unwrap()])
        .unwrap();
    let progress = gradercraft_core::update_install::UpdateInstaller::default();
    let started = Arc::new(Mutex::new(None));
    let kept = started.clone();
    progress.set(move |run| *kept.lock().unwrap() = Some(run));
    progress.begin(Vec::new()).unwrap();
    let run = started.lock().unwrap().take().unwrap();
    let done = fetch(updater, &run).await;
    (done, progress.state(Vec::new()))
}

/// An app of one file, in `folder`, whose program says `says`.
fn made_up_app(folder: &Path, says: &str) -> std::path::PathBuf {
    let programs = folder.join("GraderCraft.app/Contents/MacOS");
    std::fs::create_dir_all(&programs).unwrap();
    std::fs::write(programs.join("GraderCraft"), says).unwrap();
    programs.join("GraderCraft")
}

#[tokio::test]
async fn an_update_that_fails_its_check_is_never_given_out() {
    let dir = tempfile::tempdir().unwrap();
    let exe = made_up_app(dir.path(), "old");
    let keys = KeyPair::generate_unencrypted_keypair(KeyAlgorithm::Ed25519).unwrap();
    let others = KeyPair::generate_unencrypted_keypair(KeyAlgorithm::Ed25519).unwrap();
    let file = b"the new version".to_vec();
    for (case, signature, file) in [
        ("tampered", sign(&keys, &file), b"something else".to_vec()),
        ("another key", sign(&others, &file), file.clone()),
        ("no signature", String::new(), file.clone()),
    ] {
        let (refused, _) = fetched(&keys, &exe, "9.0.0", signature, file).await;
        let why = refused.err().expect(case);
        assert!(why.contains("safety check"), "{case}: {why}");
        assert_eq!(std::fs::read_to_string(&exe).unwrap(), "old");
    }
}

#[tokio::test]
async fn an_older_or_equal_version_is_not_installed() {
    let dir = tempfile::tempdir().unwrap();
    let exe = made_up_app(dir.path(), "old");
    let keys = KeyPair::generate_unencrypted_keypair(KeyAlgorithm::Ed25519).unwrap();
    let file = b"an old version".to_vec();
    let (refused, _) = fetched(&keys, &exe, "0.0.1", sign(&keys, &file), file).await;
    assert!(refused.err().unwrap().contains("up to date"));
}

/// The plugin's own installing, on a Mac, of an app in a scratch folder.
#[cfg(target_os = "macos")]
#[tokio::test]
async fn a_good_update_replaces_the_app_and_a_damaged_package_leaves_it() {
    let dir = tempfile::tempdir().unwrap();
    let exe = made_up_app(&dir.path().join("Applications"), "old");
    made_up_app(&dir.path().join("new"), "new");
    let packed = std::process::Command::new("/usr/bin/tar")
        .env("COPYFILE_DISABLE", "1")
        .args(["-czf", "-", "-C"])
        .arg(dir.path().join("new"))
        .arg("GraderCraft.app")
        .output()
        .unwrap();
    assert!(packed.status.success());
    let keys = KeyPair::generate_unencrypted_keypair(KeyAlgorithm::Ed25519).unwrap();

    // Rightly signed, but not an app: the old one stays and works.
    let junk = b"not an archive".to_vec();
    let (package, _) = fetched(&keys, &exe, "9.0.0", sign(&keys, &junk), junk).await;
    let package = package.unwrap();
    let why = tokio::task::spawn_blocking(move || install(&package))
        .await
        .unwrap()
        .unwrap_err();
    assert!(why.contains("was not changed"), "{why}");
    assert_eq!(std::fs::read_to_string(&exe).unwrap(), "old");

    let size = packed.stdout.len();
    let signature = sign(&keys, &packed.stdout);
    let (package, state) = fetched(&keys, &exe, "9.0.0", signature, packed.stdout).await;
    let state = serde_json::to_value(state).unwrap();
    assert_eq!(
        (&state["version"], &state["downloaded"], &state["total"]),
        (&"9.0.0".into(), &size.into(), &size.into())
    );
    let package = package.unwrap();
    tokio::task::spawn_blocking(move || install(&package))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(std::fs::read_to_string(&exe).unwrap(), "new");
}

//! Updates with a local stand-in for GitHub and for the installer. Nothing is installed
//! and no network is used. All data under .test-data.
#![cfg(windows)]
use everybackup_native::{model::*, runtime::Runtime, store::Store, update::*};
use serde_json::json;
use sha2::{Digest, Sha256};
use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
    sync::{
        atomic::{AtomicBool, AtomicUsize, Ordering::SeqCst},
        Arc, Mutex,
    },
    time::{Duration, Instant},
};
fn fixture() -> tempfile::TempDir {
    let base = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .join(".test-data");
    fs::create_dir_all(&base).unwrap();
    tempfile::Builder::new()
        .prefix("update 한글-")
        .tempdir_in(base)
        .unwrap()
}
fn fake() -> PathBuf {
    let p = Path::new(env!("CARGO_BIN_EXE_everybackup-native"))
        .parent()
        .unwrap()
        .join("examples")
        .join("fake_setup.exe");
    assert!(p.is_file(), "cargo test builds examples: {}", p.display());
    p
}
fn sha(b: &[u8]) -> String {
    format!("{:x}", Sha256::digest(b))
}
fn release_json(tag: &str) -> serde_json::Value {
    let name = format!(
        "EveryBackup-Rust-Setup-{}-x64.exe",
        tag.trim_start_matches('v')
    );
    json!({"tag_name":tag,"draft":false,"prerelease":false,"body":"notes",
        "assets":[{"name":name},{"name":format!("{name}.sha256")}]})
}
/// Serves release JSON, the .sha256 and the setup bytes; counts requests.
fn server(tag: &str, setup: Vec<u8>, hash: String) -> (Fetch, Arc<AtomicUsize>) {
    let count = Arc::new(AtomicUsize::new(0));
    let (n, json) = (count.clone(), release_json(tag).to_string());
    let fetch: Fetch = Arc::new(move |url, sink| {
        n.fetch_add(1, SeqCst);
        if url == "https://api.github.com/repos/Hogrima/EveryBackup/releases/latest" {
            return sink(json.as_bytes(), None);
        }
        assert!(
            url.starts_with("https://github.com/Hogrima/EveryBackup/releases/download/v"),
            "{url}"
        );
        if url.ends_with(".sha256") {
            return sink(format!("{hash}  setup.exe\n").as_bytes(), None);
        }
        for chunk in setup.chunks(40_000) {
            sink(chunk, Some(setup.len() as u64))?;
        }
        Ok(())
    });
    (fetch, count)
}
#[test]
fn only_newer_complete_stable_releases_are_offered() {
    let get = |v: serde_json::Value, cur: &str| newer(v.to_string().as_bytes(), cur);
    assert_eq!(
        get(release_json("v2.10.0"), "2.9.9")
            .unwrap()
            .unwrap()
            .version,
        "2.10.0"
    );
    assert!(get(release_json("v2.1.0"), "2.1.0").unwrap().is_none());
    assert!(get(release_json("v2.0.9"), "2.1.0").unwrap().is_none());
    let mut v = release_json("v3.0.0");
    v["prerelease"] = json!(true);
    assert!(get(v, "2.1.0").unwrap().is_none());
    let mut v = release_json("v3.0.0");
    v["assets"] = json!([{"name":"EveryBackup-Rust-Setup-3.0.0-x64.exe"}]);
    assert!(get(v, "2.1.0").is_err());
    for bad in ["v3.0", "3.0.0-beta", "v3.0.0/../../x", "latest", "v+3.0.0"] {
        assert!(get(release_json(bad), "2.1.0").is_err(), "{bad}");
    }
    assert!(newer(b"<html>", "2.1.0").is_err());
}
#[test]
fn a_changed_download_is_discarded() {
    let d = fixture();
    let good = vec![7u8; 100_000];
    let (fetch, _) = server("v9.0.0", good.clone(), sha(&good));
    let r = check(&fetch, "2.1.0").unwrap().unwrap();
    let percent = AtomicUsize::new(0);
    let (path, _) = download(
        &fetch,
        &r,
        &d.path().join("ok"),
        &|p| percent.store(p as usize, SeqCst),
        &AtomicBool::new(false),
    )
    .unwrap();
    assert_eq!((fs::read(path).unwrap(), percent.load(SeqCst)), (good, 100));
    for (hash, word) in [(sha(b"other"), "SHA-256"), ("not a hash".into(), "SHA-256")] {
        let (fetch, _) = server("v9.0.0", vec![7u8; 100_000], hash);
        let dir = d.path().join("bad");
        let e = download(&fetch, &r, &dir, &|_| {}, &AtomicBool::new(false))
            .unwrap_err()
            .to_string();
        assert!(e.contains(word), "{e}");
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 0);
    }
}
struct Rig {
    _dir: tempfile::TempDir,
    root: PathBuf,
    install: PathBuf,
    host: Host,
    free: Arc<AtomicBool>,
    exits: Arc<AtomicUsize>,
    notes: Arc<Mutex<Vec<String>>>,
    requests: Arc<AtomicUsize>,
}
fn rig() -> Rig {
    let dir = fixture();
    let (root, install) = (dir.path().join("profile"), dir.path().join("설치 폴더"));
    fs::create_dir_all(&root).unwrap();
    fs::create_dir_all(&install).unwrap();
    fs::copy(fake(), install.join("EveryBackup.exe")).unwrap();
    fs::write(install.join("Uninstall.exe"), "x").unwrap();
    let setup = fs::read(fake()).unwrap();
    let hash = sha(&setup);
    let (fetch, requests) = server("v9.0.0", setup, hash);
    let (free, exits) = (
        Arc::new(AtomicBool::new(true)),
        Arc::new(AtomicUsize::new(0)),
    );
    let notes = Arc::new(Mutex::new(vec![]));
    let (f, e, n) = (free.clone(), exits.clone(), notes.clone());
    let host = Host {
        current: "2.1.0".into(),
        exe: install.join("EveryBackup.exe"),
        fetch,
        hold: Arc::new(move || f.load(SeqCst)),
        release: Arc::new(|| {}),
        exit: Arc::new(move || {
            e.fetch_add(1, SeqCst);
        }),
        hidden: Arc::new(AtomicBool::new(false)),
        dirty: Arc::new(AtomicBool::new(false)),
        notify: Arc::new(move |title, _, _| n.lock().unwrap().push(title.into())),
    };
    Rig {
        _dir: dir,
        root,
        install,
        host,
        free,
        exits,
        notes,
        requests,
    }
}
#[test]
fn notification_only_mode_never_downloads() {
    let r = rig();
    let u = Updater::default();
    let mut w = Worker::for_test(&u, r.host.clone(), r.root.clone(), None);
    // Everything off: not even a request.
    w.step(false, false);
    assert_eq!((r.requests.load(SeqCst), u.state().phase), (0, Phase::Idle));
    for _ in 0..3 {
        w.step(true, false);
    }
    assert_eq!(u.state().phase, Phase::Available);
    assert_eq!(r.requests.load(SeqCst), 1);
    assert_eq!(*r.notes.lock().unwrap(), ["새 버전 9.0.0"]);
    assert_eq!(r.exits.load(SeqCst), 0);
}
#[test]
fn automatic_update_waits_for_hidden_window_saved_editor_and_idle_backups() {
    let r = rig();
    let u = Updater::default();
    let mut w = Worker::for_test(&u, r.host.clone(), r.root.clone(), None);
    w.step(true, true);
    assert_eq!((u.state().phase, r.exits.load(SeqCst)), (Phase::Ready, 0));
    r.host.hidden.store(true, SeqCst);
    r.host.dirty.store(true, SeqCst);
    w.step(true, true);
    assert_eq!(r.exits.load(SeqCst), 0);
    r.host.dirty.store(false, SeqCst);
    r.free.store(false, SeqCst);
    w.step(true, true);
    assert_eq!(r.exits.load(SeqCst), 0);
    r.free.store(true, SeqCst);
    w.step(true, true);
    assert_eq!(
        (u.state().phase, r.exits.load(SeqCst)),
        (Phase::Installing, 1)
    );
    let plan: Plan =
        serde_json::from_slice(&fs::read(r.root.join("updates/plan.json")).unwrap()).unwrap();
    assert!(plan.hidden && plan.install_dir == r.install && plan.version == "9.0.0");
    assert_eq!(sha(&fs::read(&plan.setup).unwrap()), plan.sha256);
    // One download for all attempts: JSON, hash, setup.
    assert_eq!(r.requests.load(SeqCst), 3);
}
#[test]
fn a_failed_version_is_not_retried_automatically_but_the_button_works() {
    let r = rig();
    r.host.hidden.store(true, SeqCst);
    let u = Updater::default();
    let mut w = Worker::for_test(&u, r.host.clone(), r.root.clone(), Some("9.0.0".into()));
    w.step(true, true);
    w.step(true, true);
    assert_eq!(
        (u.state().phase, r.exits.load(SeqCst)),
        (Phase::Available, 0)
    );
    u.install_now();
    w.step(true, true);
    assert_eq!(r.exits.load(SeqCst), 1);
}
#[test]
fn portable_copies_are_told_but_not_replaced() {
    let mut r = rig();
    fs::remove_file(r.install.join("Uninstall.exe")).unwrap();
    r.host.hidden.store(true, SeqCst);
    r.host.exe = r.install.join("EveryBackup.exe");
    let u = Updater::default();
    let mut w = Worker::for_test(&u, r.host.clone(), r.root.clone(), None);
    u.install_now();
    w.step(true, true);
    assert_eq!(
        (u.state().phase, r.exits.load(SeqCst)),
        (Phase::Available, 0)
    );
    assert_eq!(r.requests.load(SeqCst), 1);
}
/// Runs the real helper entry point of the app against the stand-in installer.
fn helper(r: &Rig, prepare: impl Fn(&Path, &mut Plan)) -> (Outcome, Duration) {
    let dir = r.root.join("updates");
    fs::create_dir_all(&dir).unwrap();
    let setup = dir.join("EveryBackup-Rust-Setup-9.0.0-x64.exe");
    fs::copy(fake(), &setup).unwrap();
    let mut running = Command::new("ping")
        .args(["-n", "3", "127.0.0.1"])
        .stdout(std::process::Stdio::null())
        .spawn()
        .unwrap();
    let mut plan = Plan {
        sha256: sha(&fs::read(&setup).unwrap()),
        setup,
        install_dir: r.install.clone(),
        version: "9.0.0".into(),
        hidden: true,
        pid: running.id(),
    };
    prepare(&dir, &mut plan);
    let file = dir.join("plan.json");
    fs::write(&file, serde_json::to_vec(&plan).unwrap()).unwrap();
    let start = Instant::now();
    let status = Command::new(env!("CARGO_BIN_EXE_everybackup-native"))
        .arg(HELPER_FLAG)
        .arg(&file)
        .status()
        .unwrap();
    let took = start.elapsed();
    running.wait().unwrap();
    for _ in 0..100 {
        if r.install.join("launched.txt").exists() {
            break;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    // The stand-in app is running from this file for a moment.
    std::thread::sleep(Duration::from_millis(200));
    assert_eq!(
        fs::read_to_string(r.install.join("launched.txt")).unwrap(),
        TRAY_FLAG,
        "the app must start again, hidden"
    );
    let outcome: Outcome =
        serde_json::from_slice(&fs::read(dir.join("result.json")).unwrap()).unwrap();
    assert_eq!(status.success(), outcome.ok);
    (outcome, took)
}
#[test]
fn helper_waits_for_the_app_then_installs_into_the_same_folder_and_restarts() {
    let r = rig();
    let before = fs::read(r.install.join("EveryBackup.exe")).unwrap();
    let (o, took) = helper(&r, |_, _| {});
    assert!(o.ok, "{}", o.message);
    assert!(took > Duration::from_millis(1200), "{took:?}");
    assert_ne!(fs::read(r.install.join("EveryBackup.exe")).unwrap(), before);
    assert_eq!(
        fs::read_to_string(r.root.join("updates/setup-args.txt")).unwrap(),
        // Split at every space: the folder was passed unquoted, as NSIS requires.
        format!("/S /D={}", r.install.display()).replace(' ', "|")
    );
    // The next start reports it once and removes the downloaded files.
    fs::write(r.root.join("updates/keep.txt"), "not ours").unwrap();
    assert_eq!(take_outcome(&r.root), Some(o));
    assert_eq!(take_outcome(&r.root), None);
    assert!(!r
        .root
        .join("updates/EveryBackup-Rust-Setup-9.0.0-x64.exe")
        .exists());
    assert!(r.root.join("updates/keep.txt").exists());
}
#[test]
fn failed_installs_restart_the_old_version_and_report() {
    for (case, word) in [("fail", "실패"), ("noop", "바꾸지"), ("tampered", "바뀌어")] {
        let r = rig();
        let before = fs::read(r.install.join("EveryBackup.exe")).unwrap();
        let (o, _) = helper(&r, |dir, plan| match case {
            "tampered" => plan.sha256 = "0".repeat(64),
            marker => fs::write(dir.join(marker), "").unwrap(),
        });
        assert!(!o.ok && o.message.contains(word), "{case}: {}", o.message);
        assert_eq!(fs::read(r.install.join("EveryBackup.exe")).unwrap(), before);
        if case == "tampered" {
            assert!(!r.root.join("updates/setup-args.txt").exists());
        }
    }
}
#[test]
fn held_runtime_starts_nothing_until_released() {
    let d = fixture();
    let root = d.path().join("profile");
    let store = Store::open(&root).unwrap();
    let t = Task {
        kind: "dummy".into(),
        name: "이벤트".into(),
        ..Task::default()
    };
    store.save_task(&t).unwrap();
    let mut rt = Runtime::new(root.clone()).unwrap();
    let gate = rt.gate();
    while !gate.hold() {
        std::thread::sleep(Duration::from_millis(10));
    }
    rt.backup(t).unwrap();
    std::thread::sleep(Duration::from_millis(900));
    assert_eq!(store.runs().unwrap().len(), 0);
    // Work is waiting now, so an update may not begin either.
    assert!(!gate.hold());
    gate.release();
    let start = Instant::now();
    while rt.snapshot().completed == 0 && start.elapsed() < Duration::from_secs(10) {
        std::thread::sleep(Duration::from_millis(20));
    }
    assert_eq!(store.runs().unwrap().len(), 1);
    rt.shutdown();
}
#[test]
fn settings_saved_by_older_versions_still_load() {
    let old = r#"{"launchAtLogin":true,"startMinimized":false,"closeToTray":true,"notifications":true,"sevenZipPath":"x"}"#;
    let s: Settings = serde_json::from_str(old).unwrap();
    assert!(s.launch_at_login && s.update_check && !s.auto_update);
}

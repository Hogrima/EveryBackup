use everybackup_native::{engine, model::*, naming, schedule, store::Store};
use serde_json::json;
use std::{
    fs,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
};
fn fixture() -> tempfile::TempDir {
    let base = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .join(".test-data");
    fs::create_dir_all(&base).unwrap();
    engine::plain(&base).unwrap();
    tempfile::Builder::new()
        .prefix("rust-")
        .tempdir_in(base)
        .unwrap()
}
fn task(root: &Path) -> Task {
    let src = root.join("source");
    let dst = root.join("destination");
    fs::create_dir_all(&src).unwrap();
    fs::create_dir_all(&dst).unwrap();
    Task {
        sources: vec![src.to_str().unwrap().into()],
        destination: dst.to_str().unwrap().into(),
        name: "문서스캔".into(),
        storage_group: "서류관리Full".into(),
        // These regression tests cover the 2.0 data/sNNN layout; Cobian-compatible
        // layouts are covered in tests/cobian.rs.
        payload_layout: "everybackup".into(),
        ..Task::default()
    }
}
fn backup(t: &Task, history: &mut Vec<Run>, root: &Path, seconds: i64) -> Run {
    let mut r = Run::new(t);
    r.started_at = (chrono::Utc::now() + chrono::Duration::seconds(seconds)).to_rfc3339();
    engine::backup(
        t,
        &mut r,
        history,
        &Settings::default(),
        &Arc::new(AtomicBool::new(false)),
        &|_| {},
        &root.join("work"),
    )
    .unwrap();
    r.status = "succeeded".into();
    history.push(r.clone());
    r
}
#[test]
fn document_names_and_legacy_recognition() {
    let name = naming::format_name(
        "文書 한글",
        "2026-11-07T11:18:18+09:00",
        "incremental",
        "7z",
    )
    .unwrap();
    assert!(!name.starts_with('('));
    assert!(name.ends_with(" (Incremental).7z"));
    assert!(naming::recognize(&name).is_some());
    assert!(naming::recognize("사무국 2026-11-06 20;26;16 (Differential)").is_some());
    assert!(naming::recognize("안치관리 2025-02-30 18-00-00 (Full).zip").is_none());
    assert!(naming::recognize("worker.lock").is_none());
    assert!(naming::format_name("../escape", "2026-11-07T00:00:00Z", "full", "none").is_err());
}
#[test]
fn mixed_chain_roundtrip_and_source_protection() {
    let f = fixture();
    let mut t = task(f.path());
    let src = Path::new(&t.sources[0]);
    fs::write(src.join("한글.txt"), "one").unwrap();
    fs::create_dir(src.join("빈 폴더")).unwrap();
    let mut runs = vec![];
    let full = backup(&t, &mut runs, f.path(), 0);
    fs::write(src.join("한글.txt"), "two").unwrap();
    backup(&t, &mut runs, f.path(), 1);
    t.kind = "differential".into();
    fs::write(src.join("두번째.txt"), "three").unwrap();
    backup(&t, &mut runs, f.path(), 2);
    t.kind = "incremental".into();
    fs::remove_file(src.join("한글.txt")).unwrap();
    let last = backup(&t, &mut runs, f.path(), 3);
    let chain = engine::chain(&last.id, &runs).unwrap();
    assert_eq!(chain.len(), 3);
    let target = f.path().join("restore");
    let cancel = Arc::new(AtomicBool::new(false));
    engine::restore(
        &last.id,
        &runs,
        &target,
        &Settings::default(),
        &cancel,
        &|_| {},
    )
    .unwrap();
    assert_eq!(
        fs::read_to_string(target.join("s000/두번째.txt")).unwrap(),
        "three"
    );
    assert!(!target.join("s000/한글.txt").exists());
    assert!(target.join("s000/빈 폴더").is_dir());
    assert!(engine::restore(
        &full.id,
        &runs,
        &src.join("inside"),
        &Settings::default(),
        &cancel,
        &|_| {}
    )
    .is_err());
    assert!(!src.join("inside").exists());
    assert!(engine::restore(
        &last.id,
        &runs,
        &target,
        &Settings::default(),
        &cancel,
        &|_| {}
    )
    .is_err());
}
#[test]
fn named_group_layout_collision_and_immutable_sets() {
    let f = fixture();
    let t = task(f.path());
    fs::write(Path::new(&t.sources[0]).join("a.txt"), "keep").unwrap();
    let mut history = vec![];
    let r = backup(&t, &mut history, f.path(), 0);
    let m = engine::load(Path::new(r.manifest_path.as_ref().unwrap())).unwrap();
    let payload = PathBuf::from(m.payload_path.unwrap());
    assert_eq!(
        payload.parent().unwrap().file_name().unwrap(),
        "서류관리Full"
    );
    assert!(payload
        .file_name()
        .unwrap()
        .to_str()
        .unwrap()
        .starts_with("문서스캔 "));
    let mut duplicate = Run::new(&t);
    duplicate.started_at = r.started_at.clone();
    assert!(engine::backup(
        &t,
        &mut duplicate,
        &[],
        &Settings::default(),
        &Arc::new(AtomicBool::new(false)),
        &|_| {},
        &f.path().join("work")
    )
    .is_err());
    assert_eq!(
        fs::read_to_string(payload.join("data/s000/a.txt")).unwrap(),
        "keep"
    );
}
#[test]
fn unrelated_corrupt_full_does_not_block_restore() {
    let f = fixture();
    let mut t = task(f.path());
    t.kind = "full".into();
    fs::write(Path::new(&t.sources[0]).join("a.txt"), "safe").unwrap();
    let mut runs = vec![];
    let old = backup(&t, &mut runs, f.path(), 0);
    let last = backup(&t, &mut runs, f.path(), 1);
    fs::write(old.manifest_path.unwrap(), "{broken").unwrap();
    engine::restore(
        &last.id,
        &runs,
        &f.path().join("restore"),
        &Settings::default(),
        &Arc::new(AtomicBool::new(false)),
        &|_| {},
    )
    .unwrap();
}
#[test]
fn invalid_baseline_refused_before_new_success() {
    let f = fixture();
    let t = task(f.path());
    fs::write(Path::new(&t.sources[0]).join("a.txt"), "safe").unwrap();
    let mut runs = vec![];
    let old = backup(&t, &mut runs, f.path(), 0);
    let p = old.manifest_path.unwrap();
    let mut v: serde_json::Value = serde_json::from_slice(&fs::read(&p).unwrap()).unwrap();
    v["copied"] = json!([]);
    fs::write(p, serde_json::to_vec(&v).unwrap()).unwrap();
    let mut r = Run::new(&t);
    assert!(engine::backup(
        &t,
        &mut r,
        &runs,
        &Settings::default(),
        &Arc::new(AtomicBool::new(false)),
        &|_| {},
        &f.path().join("work")
    )
    .is_err());
    assert!(r.manifest_path.is_none());
}
#[test]
fn cancelled_run_cannot_commit() {
    let f = fixture();
    let t = task(f.path());
    fs::write(Path::new(&t.sources[0]).join("a.txt"), "safe").unwrap();
    let c = Arc::new(AtomicBool::new(false));
    c.store(true, Ordering::Relaxed);
    let mut r = Run::new(&t);
    assert!(engine::backup(
        &t,
        &mut r,
        &[],
        &Settings::default(),
        &c,
        &|_| {},
        &f.path().join("work")
    )
    .is_err());
    assert!(r.manifest_path.is_none());
}
#[test]
fn legacy_interval_and_row_updates() {
    let f = fixture();
    let t = task(f.path());
    let store = Store::open(&f.path().join("profile")).unwrap();
    store.save_task(&t).unwrap();
    let mut r = Run::new(&t);
    r.status = "failed".into();
    store.save_run(&r).unwrap();
    let before = store.connection.total_changes();
    store.save_settings(&Settings::default()).unwrap();
    assert_eq!(store.connection.total_changes() - before, 1);
    store.delete_task(&t.id).unwrap();
    assert_eq!(store.runs().unwrap().len(), 1);
    let at = chrono::DateTime::parse_from_rfc3339("2026-11-07T10:00:00+09:00")
        .unwrap()
        .with_timezone(&chrono::Utc);
    let next = schedule::next(&json!({"kind":"interval","minutes":2880}), at)
        .unwrap()
        .unwrap();
    let next = chrono::DateTime::parse_from_rfc3339(&next)
        .unwrap()
        .with_timezone(&chrono::Utc);
    assert_eq!((next - at).num_hours(), 48);
}
#[test]
fn zip_and_7z_payloads_at_group_root() {
    let f = fixture();
    for (i, format) in ["zip", "7z"].iter().enumerate() {
        let mut t = task(f.path());
        t.compression.format = (*format).into();
        fs::write(Path::new(&t.sources[0]).join("한글.txt"), "compressed 한글").unwrap();
        let mut runs = vec![];
        let r = backup(&t, &mut runs, f.path(), i as i64);
        let m = engine::load(Path::new(r.manifest_path.as_ref().unwrap())).unwrap();
        let archive = PathBuf::from(m.payload_path.unwrap());
        assert_eq!(archive.extension().unwrap(), *format);
        assert_eq!(
            archive.parent().unwrap().file_name().unwrap(),
            "서류관리Full"
        );
        let target = f.path().join(format!("restore-{format}"));
        engine::restore(
            &r.id,
            &runs,
            &target,
            &Settings::default(),
            &Arc::new(AtomicBool::new(false)),
            &|_| {},
        )
        .unwrap();
        assert_eq!(
            fs::read_to_string(target.join("s000/한글.txt")).unwrap(),
            "compressed 한글"
        );
    }
}

#[test]
fn retention_pin_and_restore_quarantine() {
    let f = fixture();
    let mut t = task(f.path());
    t.kind = "full".into();
    t.retention = Some(json!({"keepFullCount":1,"keepDays":0}));
    fs::write(Path::new(&t.sources[0]).join("a.txt"), "saved").unwrap();
    let store = Store::open(&f.path().join("profile")).unwrap();
    let mut runs = vec![];
    for n in 0..3 {
        let mut r = backup(&t, &mut runs, f.path(), n);
        if n == 0 {
            r.pinned = true;
        }
        store.save_run(&r).unwrap();
    }
    assert_eq!(everybackup_native::retention::apply(&store, &t).unwrap(), 1);
    let all = store.runs().unwrap();
    let q = all
        .iter()
        .find(|r| r.storage_state.as_deref() == Some("quarantined"))
        .unwrap();
    engine::restore(
        &q.id,
        &all,
        &f.path().join("restored-quarantine"),
        &Settings::default(),
        &Arc::new(AtomicBool::new(false)),
        &|_| {},
    )
    .unwrap();
}
#[test]
fn legacy_v1_folder_manifest_restores() {
    let f = fixture();
    let t = task(f.path());
    fs::write(Path::new(&t.sources[0]).join("legacy.txt"), "v1 payload").unwrap();
    let mut runs = vec![];
    let mut r = backup(&t, &mut runs, f.path(), 0);
    let m = engine::load(Path::new(r.manifest_path.as_ref().unwrap())).unwrap();
    let root = PathBuf::from(m.payload_path.clone().unwrap());
    let mut value = serde_json::to_value(m).unwrap();
    value["version"] = json!(1);
    value.as_object_mut().unwrap().remove("payloadPath");
    value.as_object_mut().unwrap().remove("sourceRoots");
    fs::write(
        root.join("manifest.json"),
        serde_json::to_vec_pretty(&value).unwrap(),
    )
    .unwrap();
    r.manifest_path = Some(root.join("manifest.json").to_string_lossy().into());
    engine::restore(
        &r.id,
        &[r.clone()],
        &f.path().join("legacy-restored"),
        &Settings::default(),
        &Arc::new(AtomicBool::new(false)),
        &|_| {},
    )
    .unwrap();
    assert_eq!(
        fs::read_to_string(f.path().join("legacy-restored/s000/legacy.txt")).unwrap(),
        "v1 payload"
    );
}
#[test]
fn finally_failure_does_not_leave_a_committed_set() {
    let f = fixture();
    let mut t = task(f.path());
    fs::write(Path::new(&t.sources[0]).join("a.txt"), "safe").unwrap();
    t.events = vec![
        json!({"kind":"execute","stage":"finally","executable":"C:\\Windows\\System32\\cmd.exe","args":["/c","exit","42"],"onFailure":"abort","timeoutMs":3000}),
    ];
    let mut r = Run::new(&t);
    assert!(engine::backup(
        &t,
        &mut r,
        &[],
        &Settings::default(),
        &Arc::new(AtomicBool::new(false)),
        &|_| {},
        &f.path().join("work")
    )
    .is_err());
    assert!(r.manifest_path.is_none());
    assert!(!Path::new(&t.destination)
        .join(&t.storage_group)
        .join(naming::format_name(&t.name, &r.started_at, "full", "none").unwrap())
        .exists());
}
#[test]
fn legacy_profile_import_is_read_only_and_disables_schedules() {
    let f = fixture();
    let t = task(f.path());
    let old = Store::open(&f.path().join("old")).unwrap();
    old.save_task(&t).unwrap();
    let mut r = Run::new(&t);
    r.status = "failed".into();
    old.save_run(&r).unwrap();
    old.connection
        .execute_batch("PRAGMA wal_checkpoint(TRUNCATE)")
        .unwrap();
    let file = f.path().join("old/everybackup.db");
    let before = fs::read(&file).unwrap();
    let new = Store::open(&f.path().join("new")).unwrap();
    assert_eq!(new.import_legacy(&file).unwrap(), (1, 1));
    assert!(!new.tasks().unwrap()[0].enabled);
    assert_eq!(new.runs().unwrap()[0].id, r.id);
    assert_eq!(fs::read(file).unwrap(), before);
}
#[test]
fn scheduler_runs_without_any_gui_frames() {
    let f = fixture();
    let mut t = task(f.path());
    t.kind = "dummy".into();
    t.enabled = true;
    t.dummy_message = "background-run".into();
    let at = (chrono::Utc::now() + chrono::Duration::milliseconds(200)).to_rfc3339();
    t.schedule = json!({"kind":"once","at":at});
    let root = f.path().join("background-profile");
    let store = Store::open(&root).unwrap();
    store.save_task(&t).unwrap();
    store.next(&t.id, Some(at)).unwrap();
    let runtime = everybackup_native::runtime::Runtime::new(root).unwrap();
    let (tx, rx) = std::sync::mpsc::channel();
    runtime.set_notifier(Arc::new(move |title, message, ok| {
        let _ = tx.send((title.to_string(), message.to_string(), ok));
    }));
    let until = std::time::Instant::now() + std::time::Duration::from_secs(6);
    while runtime.snapshot().completed == 0 && std::time::Instant::now() < until {
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    assert_eq!(runtime.snapshot().completed, 1);
    assert!(!runtime.snapshot().faulted);
    let rows = store.runs().unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].status, "succeeded");
    assert_eq!(rows[0].message, "background-run");
    assert_eq!(store.due(&t.id).unwrap(), None);
    let notice = rx.recv_timeout(std::time::Duration::from_secs(1)).unwrap();
    assert!(notice.0.contains(&t.name));
    assert_eq!(notice.1, "background-run");
    assert!(notice.2);
}
#[test]
fn sqlite_pages_filter_and_reach_older_restore_points() {
    use everybackup_native::store::{RunQuery, PAGE_SIZE};
    let f = fixture();
    let t = task(f.path());
    let store = Store::open(&f.path().join("pages")).unwrap();
    for i in 0..305 {
        let mut r = Run::new(&t);
        r.task_name = if i % 2 == 0 { "한글 검색" } else { "other" }.into();
        r.started_at = (chrono::DateTime::parse_from_rfc3339("2026-01-05T12:00:00Z").unwrap()
            + chrono::Duration::seconds(i))
        .to_rfc3339();
        r.status = "succeeded".into();
        r.manifest_path = Some("page-test-only.json".into());
        store.save_run(&r).unwrap();
    }
    let q = RunQuery {
        restore_only: true,
        ..Default::default()
    };
    let (first, total) = store.run_page(&q, 0).unwrap();
    assert_eq!(total, 305);
    assert_eq!(first.len(), PAGE_SIZE);
    let (last, n) = store.run_page(&q, 6).unwrap();
    assert_eq!(n, 305);
    assert_eq!(last.len(), 5);
    assert!(first[0].started_at > last[0].started_at);
    assert!(store.run_page(&q, 7).unwrap().0.is_empty());
    let q = RunQuery {
        text: "한글".into(),
        from: "2026-01-05".into(),
        to: "2026-01-06".into(),
        restore_only: true,
        ..Default::default()
    };
    assert_eq!(store.run_page(&q, 0).unwrap().1, 153);
    assert!(store
        .run_page(
            &RunQuery {
                from: "bad-date".into(),
                ..q
            },
            0
        )
        .is_err());
}
#[test]
fn retention_preview_rejects_a_changed_pin_plan() {
    let f = fixture();
    let mut t = task(f.path());
    t.kind = "full".into();
    t.retention = Some(json!({"keepFullCount":1,"keepDays":0}));
    fs::write(Path::new(&t.sources[0]).join("a.txt"), "immutable").unwrap();
    let store = Store::open(&f.path().join("plan-profile")).unwrap();
    let mut runs = vec![];
    for n in 0..3 {
        let r = backup(&t, &mut runs, f.path(), n);
        store.save_run(&r).unwrap();
    }
    let before = everybackup_native::retention::preview(&store, &t).unwrap();
    assert_eq!(before.len(), 2);
    assert!(!Path::new(&t.destination)
        .join(&t.storage_group)
        .join(".quarantine")
        .exists());
    let ids: Vec<_> = before.iter().map(|r| r.id.clone()).collect();
    let mut pinned = before[0].clone();
    pinned.pinned = true;
    store.save_run(&pinned).unwrap();
    assert!(everybackup_native::retention::apply_expected(&store, &t, Some(&ids)).is_err());
    for r in &runs {
        let m = engine::load(Path::new(r.manifest_path.as_ref().unwrap())).unwrap();
        assert!(Path::new(m.payload_path.as_ref().unwrap()).exists());
    }
    let now = everybackup_native::retention::preview(&store, &t).unwrap();
    let ids: Vec<_> = now.iter().map(|r| r.id.clone()).collect();
    assert_eq!(
        everybackup_native::retention::apply_expected(&store, &t, Some(&ids)).unwrap(),
        1
    );
}
#[test]
fn continue_policy_records_all_event_stage_warnings() {
    let f = fixture();
    let mut t = task(f.path());
    t.kind = "dummy".into();
    t.events=["pre","post","finally"].iter().map(|s|json!({"kind":"execute","stage":s,"executable":r"C:\Windows\System32\cmd.exe","args":["/d","/c","exit","42"],"onFailure":"continue","timeoutMs":30000})).collect();
    let mut r = Run::new(&t);
    engine::backup(
        &t,
        &mut r,
        &[],
        &Settings::default(),
        &Arc::new(AtomicBool::new(false)),
        &|_| {},
        &f.path().join("work"),
    )
    .unwrap();
    assert_eq!(r.message.matches("이벤트 실패").count(), 3);
    assert!(r.manifest_path.is_none());
}
#[test]
fn invalid_runtime_config_is_rejected_even_for_empty_sources() {
    let f = fixture();
    let mut t = task(f.path());
    let store = Store::open(&f.path().join("config-validation")).unwrap();
    for s in [
        json!({"kind":"unknown","time":"21:00"}),
        json!({"kind":"interval","minutes":i64::MAX}),
        json!({"kind":"weekly","time":"09:00","days":[]}),
    ] {
        t.schedule = s;
        assert!(store.save_task(&t).is_err());
    }
    t.schedule = json!({"kind":"manual"});
    t.filters = vec![json!({"kind":"future-filter","type":"include"})];
    assert!(store.save_task(&t).is_err());
    t.filters.clear();
    t.events = vec![
        json!({"kind":"service-start","stage":"pre","args":[],"timeoutMs":30000,"onFailure":"abort"}),
    ];
    assert!(store.save_task(&t).is_err());
    assert!(store.tasks().unwrap().is_empty());
}
#[test]
fn undeclared_compressed_entries_are_rejected_before_restore() {
    use std::os::windows::process::CommandExt;
    let f = fixture();
    let mut t = task(f.path());
    t.compression.format = "zip".into();
    fs::write(Path::new(&t.sources[0]).join("a.txt"), "saved").unwrap();
    let mut runs = vec![];
    let r = backup(&t, &mut runs, f.path(), 0);
    let m = engine::load(Path::new(r.manifest_path.as_ref().unwrap())).unwrap();
    fs::write(f.path().join("undeclared.txt"), "not part of snapshot").unwrap();
    let status = std::process::Command::new(&Settings::default().seven_zip_path)
        .args([
            "a",
            "-y",
            "--",
            m.payload_path.as_ref().unwrap(),
            "undeclared.txt",
        ])
        .current_dir(f.path())
        .creation_flags(0x08000000)
        .output()
        .unwrap()
        .status;
    assert!(status.success());
    let target = f.path().join("tampered-restore");
    assert!(engine::restore(
        &r.id,
        &runs,
        &target,
        &Settings::default(),
        &Arc::new(AtomicBool::new(false)),
        &|_| {}
    )
    .is_err());
    assert_eq!(fs::read_dir(&target).unwrap().count(), 0);
    assert!(!f.path().join("tampered-restore/undeclared.txt").exists());
}
#[test]
fn generated_legacy_v1_zip_and_7z_restore() {
    use std::os::windows::process::CommandExt;
    let f = fixture();
    let t = task(f.path());
    fs::write(
        Path::new(&t.sources[0]).join("legacy.txt"),
        "legacy compressed payload",
    )
    .unwrap();
    let mut history = vec![];
    let r = backup(&t, &mut history, f.path(), 0);
    let m = engine::load(Path::new(r.manifest_path.as_ref().unwrap())).unwrap();
    for format in ["zip", "7z"] {
        let root = f.path().join(format!("legacy-{format}"));
        fs::create_dir_all(root.join("data/s000")).unwrap();
        fs::copy(
            Path::new(m.payload_path.as_ref().unwrap()).join("data/s000/legacy.txt"),
            root.join("data/s000/legacy.txt"),
        )
        .unwrap();
        let mut v = serde_json::to_value(&m).unwrap();
        v["version"] = json!(1);
        v["format"] = json!(format);
        v["archiveName"] = json!(format!("payload.{format}"));
        v.as_object_mut().unwrap().remove("payloadPath");
        v.as_object_mut().unwrap().remove("sourceRoots");
        fs::write(
            root.join("manifest.json"),
            serde_json::to_vec_pretty(&v).unwrap(),
        )
        .unwrap();
        let output = std::process::Command::new(&Settings::default().seven_zip_path)
            .args([
                "a",
                &format!("-t{format}"),
                "-y",
                "--",
                &format!("payload.{format}"),
                "data",
                "manifest.json",
            ])
            .current_dir(&root)
            .creation_flags(0x08000000)
            .output()
            .unwrap();
        assert!(output.status.success());
        let mut old = r.clone();
        old.manifest_path = Some(root.join("manifest.json").to_string_lossy().into());
        let target = f.path().join(format!("old-restored-{format}"));
        engine::restore(
            &old.id,
            &[old.clone()],
            &target,
            &Settings::default(),
            &Arc::new(AtomicBool::new(false)),
            &|_| {},
        )
        .unwrap();
        assert_eq!(
            fs::read_to_string(target.join("s000/legacy.txt")).unwrap(),
            "legacy compressed payload"
        );
        assert!(engine::restore(
            &old.id,
            &[old.clone()],
            &Path::new(&t.sources[0]).join(format!("forbidden-{format}")),
            &Settings::default(),
            &Arc::new(AtomicBool::new(false)),
            &|_| {}
        )
        .is_err());
    }
}
#[test]
fn restore_canonicalizes_dot_segments_and_forward_slashes_before_source_check() {
    let f = fixture();
    let t = task(f.path());
    fs::write(Path::new(&t.sources[0]).join("a.txt"), "unchanged").unwrap();
    let mut runs = vec![];
    let r = backup(&t, &mut runs, f.path(), 0);
    let outside = f.path().join("outside");
    fs::create_dir(&outside).unwrap();
    let target = outside.join("..").join("source").join("must-not-create");
    for spelling in [
        target.clone(),
        PathBuf::from(target.to_string_lossy().replace('\\', "/")),
    ] {
        assert!(engine::restore(
            &r.id,
            &runs,
            &spelling,
            &Settings::default(),
            &Arc::new(AtomicBool::new(false)),
            &|_| {}
        )
        .is_err());
        assert!(!Path::new(&t.sources[0]).join("must-not-create").exists());
    }
    assert_eq!(
        fs::read_to_string(Path::new(&t.sources[0]).join("a.txt")).unwrap(),
        "unchanged"
    );
}
#[test]
fn malformed_manifest_ids_and_paths_are_rejected() {
    let f = fixture();
    let t = task(f.path());
    fs::write(Path::new(&t.sources[0]).join("a.txt"), "safe").unwrap();
    let mut history = vec![];
    let r = backup(&t, &mut history, f.path(), 0);
    let path = Path::new(r.manifest_path.as_ref().unwrap());
    let original: serde_json::Value = serde_json::from_slice(&fs::read(path).unwrap()).unwrap();
    for bad in ["../escape", "C:\\outside"] {
        let mut v = original.clone();
        v["runId"] = json!(bad);
        fs::write(path, serde_json::to_vec(&v).unwrap()).unwrap();
        assert!(engine::load(path).is_err());
    }
    for bad in ["../escape", "s000/NUL", "s000/COM¹", "s000/file:ads"] {
        let mut v = original.clone();
        v["files"][0]["key"] = json!(bad);
        v["copied"] = json!([bad]);
        fs::write(path, serde_json::to_vec(&v).unwrap()).unwrap();
        assert!(engine::load(path).is_err());
    }
    assert!(naming::safe_component(&"한".repeat(80)).is_ok());
}
#[test]
fn invalid_date_filter_fails_closed() {
    let f = fixture();
    let mut t = task(f.path());
    fs::write(
        Path::new(&t.sources[0]).join("private.txt"),
        "do not silently include",
    )
    .unwrap();
    t.filters = vec![json!({"kind":"date","type":"include","minDate":"not-a-date"})];
    let mut r = Run::new(&t);
    assert!(engine::backup(
        &t,
        &mut r,
        &[],
        &Settings::default(),
        &Arc::new(AtomicBool::new(false)),
        &|_| {},
        &f.path().join("work")
    )
    .is_err());
    assert!(r.manifest_path.is_none());
}
#[test]
fn login_intent_rolls_back_if_sqlite_save_fails() {
    let f = fixture();
    let store = Store::open(&f.path().join("readonly-profile")).unwrap();
    store
        .connection
        .execute_batch("PRAGMA query_only=ON")
        .unwrap();
    let next = Settings {
        launch_at_login: true,
        ..Settings::default()
    };
    let mut calls = vec![];
    assert!(store
        .commit_settings(&next, |s| {
            calls.push(s.launch_at_login);
            Ok(())
        })
        .is_err());
    assert_eq!(calls, vec![true, false]);
}

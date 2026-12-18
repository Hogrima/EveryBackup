//! Cobian 11 compatible layout, archive passwords, file error policy, hash reuse,
//! skip-unchanged, daily Full and scheduler robustness. All data under .test-data.
use everybackup_native::{engine, model::*, naming, schedule, store::Store};
use serde_json::json;
use std::{
    collections::HashSet,
    fs,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::{atomic::AtomicBool, Arc},
};
fn fixture() -> tempfile::TempDir {
    let base = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .join(".test-data");
    fs::create_dir_all(&base).unwrap();
    engine::plain(&base).unwrap();
    tempfile::Builder::new()
        .prefix("cobian-")
        .tempdir_in(base)
        .unwrap()
}
/// Mirrors the 안치관리 job on the existing server: source folder 안치관리,
/// group folder 안치관리, hourly incremental.
fn task(root: &Path, format: &str) -> Task {
    let src = root.join("원본").join("안치관리");
    let dst = root.join("BackUp");
    fs::create_dir_all(src.join("봉안현황").join("로그")).unwrap();
    fs::create_dir_all(src.join("빈폴더")).unwrap();
    fs::create_dir_all(&dst).unwrap();
    fs::write(src.join("안치관리_be.accdb"), "db-v1").unwrap();
    fs::write(
        src.join("봉안현황").join("로그").join("현황발행로그.txt"),
        "log-v1",
    )
    .unwrap();
    let mut t = Task {
        sources: vec![src.to_str().unwrap().into()],
        destination: dst.to_str().unwrap().into(),
        name: "안치관리".into(),
        storage_group: "안치관리".into(),
        ..Task::default()
    };
    t.compression.format = format.into();
    t
}
fn secrets(pw: &'static str) -> impl Fn(&str) -> anyhow::Result<String> {
    move |_| Ok(pw.to_string())
}
fn run(
    t: &Task,
    history: &mut Vec<Run>,
    root: &Path,
    at: chrono::DateTime<chrono::Utc>,
    pw: Option<&'static str>,
) -> anyhow::Result<Run> {
    let mut r = Run::new(t);
    r.started_at = at.to_rfc3339();
    let lookup = secrets(pw.unwrap_or(""));
    engine::backup_with(
        t,
        &mut r,
        history,
        &Settings::default(),
        &Arc::new(AtomicBool::new(false)),
        &|_| {},
        &root.join("work"),
        &lookup,
    )?;
    if r.status != "skipped" {
        r.status = "succeeded".into();
    }
    history.push(r.clone());
    Ok(r)
}
fn now_plus(seconds: i64) -> chrono::DateTime<chrono::Utc> {
    chrono::Utc::now() + chrono::Duration::seconds(seconds)
}
fn payload(r: &Run) -> PathBuf {
    let m = engine::load(Path::new(r.manifest_path.as_ref().unwrap())).unwrap();
    PathBuf::from(m.payload_path.unwrap())
}
fn listing(archive: &Path) -> Vec<String> {
    let out = Command::new(Settings::default().seven_zip_path)
        .args(["l", "-slt", "-ba", "-sccUTF-8", "--"])
        .arg(archive)
        .stdin(Stdio::null())
        .output()
        .unwrap();
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .filter_map(|l| l.strip_prefix("Path = "))
        .map(|p| p.replace('\\', "/"))
        .collect()
}
fn relative_files(root: &Path) -> HashSet<String> {
    fn go(base: &Path, p: &Path, out: &mut HashSet<String>) {
        for e in fs::read_dir(p).unwrap() {
            let e = e.unwrap();
            let rel = e
                .path()
                .strip_prefix(base)
                .unwrap()
                .to_string_lossy()
                .replace('\\', "/");
            if e.file_type().unwrap().is_dir() {
                out.insert(format!("{rel}/"));
                go(base, &e.path(), out);
            } else {
                out.insert(rel);
            }
        }
    }
    let mut out = HashSet::new();
    go(root, root, &mut out);
    out
}
fn restore(r: &Run, runs: &[Run], target: &Path, pw: Option<&'static str>) -> anyhow::Result<()> {
    let lookup = secrets(pw.unwrap_or(""));
    engine::restore_with(
        &r.id,
        runs,
        target,
        &Settings::default(),
        &Arc::new(AtomicBool::new(false)),
        &|_| {},
        &lookup,
    )
}

#[test]
fn names_match_the_existing_server_sets() {
    // Names observed in \\cmpinformation\BackUp (read-only survey).
    for (job, local, kind, format, expected) in [
        (
            "안치관리",
            "2026-12-18T09:18:18+09:00",
            "incremental",
            "7z",
            "안치관리 2026-12-18 09-18-18 (Incremental).7z",
        ),
        (
            "사무국",
            "2026-12-17T21:18:11+09:00",
            "incremental",
            "none",
            "사무국 2026-12-17 21-18-11 (Incremental)",
        ),
        (
            "문서스캔",
            "2026-07-10T16:15:48+09:00",
            "full",
            "7z",
            "문서스캔 2026-07-10 16-15-48 (Full).7z",
        ),
        (
            "안치관리",
            "2025-01-01T08:32:15+09:00",
            "incremental",
            "zip",
            "안치관리 2025-01-01 08-32-15 (Incremental).zip",
        ),
    ] {
        // format_name renders PC local time; compare in the +09:00 zone used on site.
        let name = naming::format_name(job, local, kind, format).unwrap();
        let at = chrono::DateTime::parse_from_rfc3339(local).unwrap();
        let shown = at
            .with_timezone(&chrono::Local)
            .format("%Y-%m-%d %H-%M-%S")
            .to_string();
        assert_eq!(
            name,
            expected.replace(&at.format("%Y-%m-%d %H-%M-%S").to_string(), &shown)
        );
        let parsed = naming::recognize(expected).unwrap();
        assert_eq!(parsed.job, job);
        assert_eq!(parsed.kind, kind);
    }
    assert!(naming::recognize("안치관리 2025-02-24 18;00.7z").is_none());
    assert!(naming::recognize("안치관리_be2026-07-31-15-53.accdb").is_none());
}

#[test]
fn folder_sets_hold_source_contents_like_cobian() {
    let f = fixture();
    let mut t = task(f.path(), "none");
    t.kind = "incremental".into();
    let src = PathBuf::from(&t.sources[0]);
    let mut runs = vec![];
    let full = run(&t, &mut runs, f.path(), now_plus(0), None).unwrap();
    assert_eq!(full.effective_type, "full");
    let set = payload(&full);
    assert_eq!(set.parent().unwrap().file_name().unwrap(), "안치관리");
    assert!(set
        .file_name()
        .unwrap()
        .to_string_lossy()
        .ends_with(" (Full)"));
    assert_eq!(
        relative_files(&set),
        [
            "안치관리_be.accdb",
            "봉안현황/",
            "봉안현황/로그/",
            "봉안현황/로그/현황발행로그.txt",
            "빈폴더/",
        ]
        .iter()
        .map(|s| s.to_string())
        .collect()
    );
    // Metadata is kept out of the set and hidden next to it.
    let meta = set.parent().unwrap().join(".everybackup");
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        assert_ne!(fs::metadata(&meta).unwrap().file_attributes() & 2, 0);
    }
    fs::write(src.join("안치관리_be.accdb"), "db-v2").unwrap();
    let inc = run(&t, &mut runs, f.path(), now_plus(1), None).unwrap();
    assert_eq!(inc.effective_type, "incremental");
    assert_eq!(
        relative_files(&payload(&inc)),
        ["안치관리_be.accdb".to_string()].into_iter().collect()
    );
    fs::remove_file(src.join("봉안현황").join("로그").join("현황발행로그.txt")).unwrap();
    let del = run(&t, &mut runs, f.path(), now_plus(2), None).unwrap();
    let target = f.path().join("복원");
    restore(&del, &runs, &target, None).unwrap();
    assert_eq!(
        fs::read_to_string(target.join("안치관리_be.accdb")).unwrap(),
        "db-v2"
    );
    assert!(target.join("빈폴더").is_dir());
    assert!(!target.join("봉안현황/로그/현황발행로그.txt").exists());
    // The originals and the earlier sets are untouched.
    assert_eq!(
        fs::read_to_string(src.join("안치관리_be.accdb")).unwrap(),
        "db-v2"
    );
    assert_eq!(
        fs::read_to_string(payload(&full).join("안치관리_be.accdb")).unwrap(),
        "db-v1"
    );
}

#[test]
fn password_7z_matches_cobian_and_restores() {
    let f = fixture();
    let mut t = task(f.path(), "7z");
    t.kind = "incremental".into();
    t.encryption = Some(Encryption {
        secret_id: uuid::Uuid::new_v4().to_string(),
        encrypt_names: false,
    });
    let mut runs = vec![];
    let full = run(&t, &mut runs, f.path(), now_plus(0), Some("비번 Test#1")).unwrap();
    let archive = payload(&full);
    let entries = listing(&archive);
    assert!(entries.contains(&"안치관리/안치관리_be.accdb".to_string()));
    assert!(entries.contains(&"안치관리/빈폴더".to_string()));
    assert!(entries
        .iter()
        .all(|e| e == "안치관리" || e.starts_with("안치관리/")));
    // Without the password the archive does not test (stdin closed: no hang).
    let status = Command::new(Settings::default().seven_zip_path)
        .args(["t", "--"])
        .arg(&archive)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .unwrap();
    assert!(!status.success());
    fs::write(
        PathBuf::from(&t.sources[0]).join("안치관리_be.accdb"),
        "db-v2",
    )
    .unwrap();
    let inc = run(&t, &mut runs, f.path(), now_plus(1), Some("비번 Test#1")).unwrap();
    assert_eq!(listing(&payload(&inc)), vec!["안치관리/안치관리_be.accdb"]);
    // The password never lands in the manifest.
    let manifest = fs::read_to_string(inc.manifest_path.as_ref().unwrap()).unwrap();
    assert!(!manifest.contains("비번"));
    assert!(restore(&inc, &runs, &f.path().join("틀림"), Some("wrong")).is_err());
    assert!(engine::restore(
        &inc.id,
        &runs,
        &f.path().join("없음"),
        &Settings::default(),
        &Arc::new(AtomicBool::new(false)),
        &|_| {}
    )
    .is_err());
    let target = f.path().join("복원");
    restore(&inc, &runs, &target, Some("비번 Test#1")).unwrap();
    assert_eq!(
        fs::read_to_string(target.join("안치관리/안치관리_be.accdb")).unwrap(),
        "db-v2"
    );
    assert_eq!(
        fs::read_to_string(target.join("안치관리/봉안현황/로그/현황발행로그.txt")).unwrap(),
        "log-v1"
    );
}

#[test]
fn password_zip_uses_aes_and_rejects_non_ascii() {
    let f = fixture();
    let mut t = task(f.path(), "zip");
    t.encryption = Some(Encryption {
        secret_id: uuid::Uuid::new_v4().to_string(),
        encrypt_names: false,
    });
    let mut runs = vec![];
    assert!(run(&t, &mut runs, f.path(), now_plus(0), Some("한글비번")).is_err());
    let r = run(&t, &mut runs, f.path(), now_plus(1), Some("Abc-123 !")).unwrap();
    let out = Command::new(Settings::default().seven_zip_path)
        .args(["l", "-slt", "-ba", "--"])
        .arg(payload(&r))
        .stdin(Stdio::null())
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(text.contains("Encrypted = +"));
    assert!(text.contains("AES-256"));
    let target = f.path().join("복원");
    restore(&r, &runs, &target, Some("Abc-123 !")).unwrap();
    assert_eq!(
        fs::read_to_string(target.join("안치관리/안치관리_be.accdb")).unwrap(),
        "db-v1"
    );
    assert!(everybackup_native::secret::validate("a\nb", "7z").is_err());
    assert!(everybackup_native::secret::validate("한글", "7z").is_ok());
}

#[cfg(windows)]
#[test]
fn locked_file_is_skipped_and_keeps_its_last_backup() {
    use std::os::windows::fs::OpenOptionsExt;
    let f = fixture();
    let mut t = task(f.path(), "none");
    t.kind = "incremental".into();
    let src = PathBuf::from(&t.sources[0]);
    let db = src.join("안치관리_be.accdb");
    let mut runs = vec![];
    run(&t, &mut runs, f.path(), now_plus(0), None).unwrap();
    fs::write(&db, "db-v2-locked").unwrap();
    fs::write(src.join("새파일.txt"), "new").unwrap();
    let lock = fs::OpenOptions::new()
        .read(true)
        .share_mode(0)
        .open(&db)
        .unwrap();
    let mut strict = t.clone();
    strict.file_errors = "fail".into();
    assert!(run(&strict, &mut runs.clone(), f.path(), now_plus(1), None).is_err());
    let inc = run(&t, &mut runs, f.path(), now_plus(2), None).unwrap();
    drop(lock);
    assert_eq!(inc.warnings, 1);
    assert!(inc.message.contains("건너뜀"));
    let m = engine::load(Path::new(inc.manifest_path.as_ref().unwrap())).unwrap();
    assert_eq!(m.skipped, vec!["s000/안치관리_be.accdb"]);
    assert!(m.deleted.is_empty());
    assert_eq!(m.copied, vec!["s000/새파일.txt"]);
    let target = f.path().join("복원1");
    restore(&inc, &runs, &target, None).unwrap();
    assert_eq!(
        fs::read_to_string(target.join("안치관리_be.accdb")).unwrap(),
        "db-v1"
    );
    assert_eq!(
        fs::read_to_string(target.join("새파일.txt")).unwrap(),
        "new"
    );
    // Next run picks the file up again.
    let next = run(&t, &mut runs, f.path(), now_plus(3), None).unwrap();
    assert_eq!(next.warnings, 0);
    let target = f.path().join("복원2");
    restore(&next, &runs, &target, None).unwrap();
    assert_eq!(
        fs::read_to_string(target.join("안치관리_be.accdb")).unwrap(),
        "db-v2-locked"
    );
}

#[test]
fn unchanged_files_reuse_hashes_and_empty_runs_can_be_skipped() {
    let f = fixture();
    let mut t = task(f.path(), "none");
    t.kind = "incremental".into();
    t.skip_unchanged = true;
    let src = PathBuf::from(&t.sources[0]);
    let mut runs = vec![];
    run(&t, &mut runs, f.path(), now_plus(0), None).unwrap();
    let skipped = run(&t, &mut runs, f.path(), now_plus(1), None).unwrap();
    assert_eq!(skipped.status, "skipped");
    assert!(skipped.manifest_path.is_none());
    let sets = fs::read_dir(f.path().join("BackUp").join("안치관리"))
        .unwrap()
        .filter(|e| {
            !e.as_ref()
                .unwrap()
                .file_name()
                .to_string_lossy()
                .starts_with('.')
        })
        .count();
    assert_eq!(sets, 1);
    // Same size and modification time: the stored hash is reused (file not re-read),
    // the same rule Cobian's change detection follows.
    let db = src.join("봉안현황").join("로그").join("현황발행로그.txt");
    let stamp = filetime::FileTime::from_last_modification_time(&fs::metadata(&db).unwrap());
    fs::write(&db, "log-vX").unwrap();
    filetime::set_file_mtime(&db, stamp).unwrap();
    let same = run(&t, &mut runs, f.path(), now_plus(2), None).unwrap();
    assert_eq!(
        same.status, "skipped",
        "{} files={}",
        same.message, same.files
    );
    // A real change is copied.
    fs::write(&db, "log-v22").unwrap();
    let inc = run(&t, &mut runs, f.path(), now_plus(3), None).unwrap();
    assert_eq!(inc.status, "succeeded");
    assert_eq!(inc.files, 1);
    // Skipped runs never become baselines.
    let m = engine::load(Path::new(inc.manifest_path.as_ref().unwrap())).unwrap();
    assert_eq!(Some(runs[0].id.clone()), m.parent_id);
}

#[test]
fn daily_first_run_is_full() {
    let f = fixture();
    let mut t = task(f.path(), "none");
    t.kind = "incremental".into();
    let mut runs = vec![];
    run(&t, &mut runs, f.path(), now_plus(-86400 * 2), None).unwrap();
    fs::write(PathBuf::from(&t.sources[0]).join("a.txt"), "a").unwrap();
    assert_eq!(
        run(&t, &mut runs, f.path(), now_plus(-86400 * 2 + 5), None)
            .unwrap()
            .effective_type,
        "incremental"
    );
    t.daily_first_full = true;
    fs::write(PathBuf::from(&t.sources[0]).join("b.txt"), "b").unwrap();
    assert_eq!(
        run(&t, &mut runs, f.path(), now_plus(0), None)
            .unwrap()
            .effective_type,
        "full"
    );
    fs::write(PathBuf::from(&t.sources[0]).join("c.txt"), "c").unwrap();
    assert_eq!(
        run(&t, &mut runs, f.path(), now_plus(5), None)
            .unwrap()
            .effective_type,
        "incremental"
    );
}

#[test]
fn business_hours_weekdays_skip_dates_and_missed_policy() {
    use chrono::{Local, TimeZone};
    let s = json!({"kind":"interval","minutes":60,"startTime":"09:18","endTime":"18:18","days":[1,2,3,4,5]});
    let local = |y, m, d, h, min| {
        Local
            .with_ymd_and_hms(y, m, d, h, min, 0)
            .earliest()
            .unwrap()
            .with_timezone(&chrono::Utc)
    };
    let at = |v: Option<String>| {
        chrono::DateTime::parse_from_rfc3339(&v.unwrap())
            .unwrap()
            .with_timezone(&Local)
            .format("%Y-%m-%d %H:%M")
            .to_string()
    };
    // 2026-12-18 is a Friday.
    assert_eq!(
        at(schedule::next(&s, local(2026, 12, 18, 9, 0)).unwrap()),
        "2026-12-18 09:18"
    );
    assert_eq!(
        at(schedule::next(&s, local(2026, 12, 18, 9, 18)).unwrap()),
        "2026-12-18 10:18"
    );
    assert_eq!(
        at(schedule::next(&s, local(2026, 12, 18, 18, 0)).unwrap()),
        "2026-12-18 18:18"
    );
    assert_eq!(
        at(schedule::next(&s, local(2026, 12, 18, 18, 30)).unwrap()),
        "2026-12-21 09:18"
    );
    let mut holiday = s.clone();
    holiday["skipDates"] = json!(["2026-12-21"]);
    assert_eq!(
        at(schedule::next(&holiday, local(2026, 12, 18, 18, 30)).unwrap()),
        "2026-12-22 09:18"
    );
    let daily = json!({"kind":"daily","time":"21:18","days":[1,2,3,4,5]});
    assert_eq!(
        at(schedule::next(&daily, local(2026, 12, 18, 22, 0)).unwrap()),
        "2026-12-21 21:18"
    );
    assert!(schedule::next(
        &json!({"kind":"daily","time":"21:18","days":[]}),
        chrono::Utc::now()
    )
    .is_err());
    assert!(schedule::next(
        &json!({"kind":"daily","time":"21:18","days":[7]}),
        chrono::Utc::now()
    )
    .is_err());
    assert!(schedule::next(
        &json!({"kind":"daily","time":"21:18","skipDates":["2026-13-01"]}),
        chrono::Utc::now()
    )
    .is_err());
    assert!(schedule::next(
        &json!({"kind":"daily","time":"21:18","missed":"later"}),
        chrono::Utc::now()
    )
    .is_err());
    let due = local(2026, 12, 18, 10, 18);
    let mut skip = s.clone();
    skip["missed"] = json!("skip");
    assert!(!schedule::skip_missed(
        &skip,
        due,
        due + chrono::Duration::minutes(5)
    ));
    assert!(schedule::skip_missed(
        &skip,
        due,
        due + chrono::Duration::minutes(30)
    ));
    assert!(!schedule::skip_missed(
        &s,
        due,
        due + chrono::Duration::hours(5)
    ));
}

#[test]
fn a_broken_schedule_does_not_stop_other_tasks() {
    let f = fixture();
    let root = f.path().join("profile");
    let store = Store::open(&root).unwrap();
    // A corrupted row (written behind validation) must not kill the scheduler.
    let mut bad = Task::default();
    bad.kind = "dummy".into();
    bad.enabled = true;
    bad.schedule = json!({"kind":"interval","minutes":0,"startTime":"09:00","endTime":"18:00"});
    store
        .connection
        .execute(
            "INSERT INTO tasks VALUES(?1,?2,1,'','dummy',?3,?4)",
            rusqlite::params![
                bad.id,
                bad.name,
                serde_json::to_string(&bad).unwrap(),
                bad.updated_at
            ],
        )
        .unwrap();
    store
        .next(
            &bad.id,
            Some((chrono::Utc::now() - chrono::Duration::minutes(1)).to_rfc3339()),
        )
        .unwrap();
    let mut good = Task::default();
    good.name = "정상".into();
    good.kind = "dummy".into();
    good.enabled = true;
    good.dummy_message = "ok".into();
    let at = (chrono::Utc::now() + chrono::Duration::milliseconds(300)).to_rfc3339();
    good.schedule = json!({"kind":"once","at":at});
    store.save_task(&good).unwrap();
    store.next(&good.id, Some(at)).unwrap();
    // A manual task with a NULL row is not rewritten on every tick.
    let mut manual = Task::default();
    manual.kind = "dummy".into();
    manual.enabled = true;
    store.save_scheduled_task(&manual).unwrap();
    let runtime = everybackup_native::runtime::Runtime::new(root).unwrap();
    let until = std::time::Instant::now() + std::time::Duration::from_secs(8);
    while store
        .runs()
        .unwrap()
        .iter()
        .filter(|r| r.task_id == good.id && r.status == "succeeded")
        .count()
        == 0
        && std::time::Instant::now() < until
    {
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    let status = runtime.snapshot();
    assert!(!status.faulted, "{}", status.message);
    let runs = store.runs().unwrap();
    assert!(runs
        .iter()
        .any(|r| r.task_id == good.id && r.status == "succeeded"));
    // Queue: a second manual request for the same task while queued is refused.
    runtime.backup(manual.clone()).unwrap();
    let _ = runtime.backup(manual.clone());
    assert!(runtime.queued() <= 1);
}

#[cfg(windows)]
#[test]
fn passwords_are_dpapi_protected_in_the_profile() {
    let f = fixture();
    let store = Store::open(&f.path().join("profile")).unwrap();
    let id = store.save_secret("업무비번#2026").unwrap();
    assert_eq!(store.secret(&id).unwrap(), "업무비번#2026");
    let blob: Vec<u8> = store
        .connection
        .query_row("SELECT blob FROM secrets WHERE id=?1", [&id], |r| r.get(0))
        .unwrap();
    let needle = "업무비번".as_bytes();
    assert!(!blob.windows(needle.len()).any(|w| w == needle));
    assert!(store.secret(&uuid::Uuid::new_v4().to_string()).is_err());
    // A second password gets its own id; the first one keeps restoring older sets.
    let other = store.save_secret("new").unwrap();
    assert_ne!(id, other);
    assert_eq!(store.secret(&id).unwrap(), "업무비번#2026");
}

#[cfg(windows)]
#[test]
fn open_access_backend_is_backed_up_in_its_current_state() {
    use std::io::{Seek, SeekFrom, Write};
    let f = fixture();
    let mut t = task(f.path(), "7z");
    t.kind = "incremental".into();
    let src = PathBuf::from(&t.sources[0]);
    let db = src.join("안치관리_be.accdb");
    fs::write(&db, vec![b'A'; 300_000]).unwrap();
    let mut runs = vec![];
    run(&t, &mut runs, f.path(), now_plus(0), None).unwrap();
    // Access keeps the backend open for writing (shared mode) all day.
    let mut access = fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(&db)
        .unwrap();
    let stamp = filetime::FileTime::from_last_modification_time(&fs::metadata(&db).unwrap());
    access.seek(SeekFrom::Start(1000)).unwrap();
    access.write_all(b"RECORD-2").unwrap();
    access.flush().unwrap();
    // Worst case: the modified time has not moved yet while the file stays open.
    filetime::set_file_mtime(&db, stamp).unwrap();
    let inc = run(&t, &mut runs, f.path(), now_plus(1), None).unwrap();
    assert_eq!(inc.warnings, 0, "{}", inc.message);
    assert_eq!(listing(&payload(&inc)), vec!["안치관리/안치관리_be.accdb"]);
    // Unchanged open backend: nothing copied (content compare, no false change).
    let mut skip = t.clone();
    skip.skip_unchanged = true;
    let none = run(&skip, &mut runs, f.path(), now_plus(2), None).unwrap();
    assert_eq!(none.status, "skipped", "{}", none.message);
    let target = f.path().join("복원");
    restore(&inc, &runs, &target, None).unwrap();
    let restored = fs::read(target.join("안치관리/안치관리_be.accdb")).unwrap();
    assert_eq!(&restored[1000..1008], b"RECORD-2");
    assert_eq!(restored.len(), 300_000);
    // The backup never blocked the open handle.
    access.seek(SeekFrom::Start(0)).unwrap();
    access.write_all(b"STILL-OK").unwrap();
    drop(access);
    assert_eq!(&fs::read(&db).unwrap()[..8], b"STILL-OK");
}

#[test]
fn file_written_during_the_copy_is_kept_not_skipped() {
    use std::io::{Seek, SeekFrom, Write};
    let f = fixture();
    let mut t = task(f.path(), "none");
    t.kind = "incremental".into();
    t.file_errors = "fail".into();
    let db = PathBuf::from(&t.sources[0]).join("안치관리_be.accdb");
    fs::write(&db, vec![0u8; 24 * 1024 * 1024]).unwrap();
    let mut runs = vec![];
    run(&t, &mut runs, f.path(), now_plus(0), None).unwrap();
    let stop = Arc::new(AtomicBool::new(false));
    let writer = {
        let (db, stop) = (db.clone(), stop.clone());
        std::thread::spawn(move || {
            let mut h = fs::OpenOptions::new().write(true).open(&db).unwrap();
            let mut n: u64 = 0;
            while !stop.load(std::sync::atomic::Ordering::Relaxed) {
                h.seek(SeekFrom::Start((n * 4096) % (24 * 1024 * 1024)))
                    .unwrap();
                h.write_all(&n.to_le_bytes()).unwrap();
                n += 1;
            }
            n
        })
    };
    std::thread::sleep(std::time::Duration::from_millis(50));
    let inc = run(&t, &mut runs, f.path(), now_plus(1), None);
    stop.store(true, std::sync::atomic::Ordering::Relaxed);
    let writes = writer.join().unwrap();
    let inc = inc.unwrap();
    assert!(writes > 0);
    assert_eq!(inc.warnings, 0, "{}", inc.message);
    let m = engine::load(Path::new(inc.manifest_path.as_ref().unwrap())).unwrap();
    assert_eq!(m.copied, vec!["s000/안치관리_be.accdb"]);
    let target = f.path().join("복원");
    restore(&inc, &runs, &target, None).unwrap();
    assert_eq!(
        fs::metadata(target.join("안치관리_be.accdb"))
            .unwrap()
            .len(),
        24 * 1024 * 1024
    );
}

#[test]
fn schedule_descriptions_read_naturally() {
    use schedule::describe;
    assert_eq!(describe(&json!({"kind":"manual"})), "수동 실행");
    assert_eq!(
        describe(
            &json!({"kind":"interval","minutes":60,"startTime":"09:18","endTime":"18:18","days":[5,1,2,3,4]})
        ),
        "평일 09:18~18:18 · 1시간마다"
    );
    assert_eq!(
        describe(&json!({"kind":"interval","minutes":90})),
        "90분마다 (직전 실행 기준)"
    );
    assert_eq!(
        describe(&json!({"kind":"daily","time":"21:18"})),
        "매일 21:18"
    );
    assert_eq!(
        describe(&json!({"kind":"weekly","time":"18:00","days":[1,3,5],"missed":"skip"})),
        "매주 월·수·금 18:00 · 놓치면 건너뜀"
    );
    assert_eq!(
        describe(&json!({"kind":"daily","time":"20:00","days":[0,6],"skipDates":["2027-01-01"]})),
        "주말 20:00 · 제외일 1개"
    );
    assert_eq!(
        describe(&json!({"kind":"monthly","time":"21:00","day":15})),
        "매월 15일 21:00"
    );
    let s = json!({"kind":"interval","minutes":60,"startTime":"09:18","endTime":"18:18","days":[1,2,3,4,5]});
    let next = schedule::upcoming(&s, chrono::Utc::now(), 3).unwrap();
    assert_eq!(next.len(), 3);
    assert!(next.windows(2).all(|w| w[0] < w[1]));
    assert!(
        schedule::upcoming(&json!({"kind":"manual"}), chrono::Utc::now(), 3)
            .unwrap()
            .is_empty()
    );
}

//! Moved or renamed backup folders: keep backing up, find old sets again, never guess.
//! All data under .test-data.
use everybackup_native::{engine, locate, model::*, naming, store::Store};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::{atomic::AtomicBool, Arc},
};
fn fixture() -> tempfile::TempDir {
    let base = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .join(".test-data");
    fs::create_dir_all(&base).unwrap();
    tempfile::Builder::new()
        .prefix("moved-")
        .tempdir_in(base)
        .unwrap()
}
fn task(root: &Path, group: &str) -> Task {
    let source = root.join("원본");
    let destination = root.join("저장");
    fs::create_dir_all(&source).unwrap();
    fs::create_dir_all(&destination).unwrap();
    fs::write(source.join("a.txt"), "1").unwrap();
    Task {
        name: "장부".into(),
        sources: vec![source.to_string_lossy().into()],
        destination: destination.to_string_lossy().into(),
        storage_group: group.into(),
        ..Task::default()
    }
}
/// Runs one backup, a few seconds after the previous one so set names never collide.
fn run(t: &Task, history: &mut Vec<Run>, root: &Path) -> anyhow::Result<Run> {
    let mut r = Run::new(t);
    r.started_at =
        (chrono::Utc::now() + chrono::Duration::seconds(history.len() as i64 * 2)).to_rfc3339();
    engine::backup(
        t,
        &mut r,
        history,
        &Settings::default(),
        &Arc::new(AtomicBool::new(false)),
        &|_| {},
        &root.join("work"),
    )?;
    r.status = "succeeded".into();
    history.push(r.clone());
    Ok(r)
}
#[test]
fn a_new_destination_works_after_the_old_folder_was_moved_away() {
    let f = fixture();
    let mut t = task(f.path(), "장부");
    let mut runs = vec![];
    run(&t, &mut runs, f.path()).unwrap();
    let moved = f.path().join("옮긴 곳");
    fs::rename(&t.destination, &moved).unwrap();
    t.name = "새 이름".into();
    t.destination = moved.to_string_lossy().into();
    let r = run(&t, &mut runs, f.path()).unwrap();
    assert_eq!(r.effective_type, "full");
}
fn relink(store: &Store, t: &Task, folder: &Path) -> usize {
    locate::relink(store, Some(&t.id), folder).unwrap()
}
fn restored(id: &str, runs: &[Run], target: &Path) -> anyhow::Result<String> {
    engine::restore(
        id,
        runs,
        target,
        &Settings::default(),
        &Arc::new(AtomicBool::new(false)),
        &|_| {},
    )?;
    Ok(fs::read_to_string(target.join("a.txt"))?)
}
/// Full + incremental, saved in a store. Returns the task, the store and both runs.
fn two_sets(root: &Path, group: &str) -> (Task, Store, Vec<Run>) {
    let t = task(root, group);
    let store = Store::open(&root.join("profile")).unwrap();
    let mut runs = vec![];
    run(&t, &mut runs, root).unwrap();
    fs::write(root.join("원본/a.txt"), "22").unwrap();
    assert_eq!(
        run(&t, &mut runs, root).unwrap().effective_type,
        "incremental"
    );
    for r in &runs {
        store.save_run(r).unwrap();
    }
    (t, store, runs)
}
#[test]
fn the_task_name_is_never_a_folder_and_renaming_changes_nothing() {
    let f = fixture();
    let mut t = task(f.path(), "");
    let mut runs = vec![];
    run(&t, &mut runs, f.path()).unwrap();
    assert!(!Path::new(&t.destination).join("장부").exists());
    t.name = "새 이름".into();
    fs::write(f.path().join("원본/a.txt"), "22").unwrap();
    let r = run(&t, &mut runs, f.path()).unwrap();
    assert_eq!(r.effective_type, "incremental");
    let sets: Vec<String> = fs::read_dir(&t.destination)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|n| n != ".everybackup")
        .collect();
    assert_eq!(sets.len(), 2, "{sets:?}");
    assert!(
        sets.iter().any(|s| s.starts_with("장부 "))
            && sets.iter().any(|s| s.starts_with("새 이름 "))
    );
    assert_eq!(
        restored(&r.id, &runs, &f.path().join("복원")).unwrap(),
        "22"
    );
}
#[test]
fn moved_sets_are_found_in_the_new_destination_and_restore() {
    let f = fixture();
    let (mut t, store, runs) = two_sets(f.path(), "장부");
    let new = f.path().join("새 저장");
    fs::create_dir(&new).unwrap();
    fs::rename(f.path().join("저장/장부"), new.join("다른 이름")).unwrap();
    let e = restored(&runs[1].id, &runs, &f.path().join("실패")).unwrap_err();
    assert!(e.to_string().contains("찾을 수 없습니다"), "{e}");
    t.destination = new.to_string_lossy().into();
    assert_eq!(locate::before_backup(&store, &t).unwrap(), 2);
    let mut history = store.runs().unwrap();
    assert_eq!(
        restored(&runs[1].id, &history, &f.path().join("복원")).unwrap(),
        "22"
    );
    assert_eq!(
        restored(&runs[0].id, &history, &f.path().join("복원1")).unwrap(),
        "1"
    );
    // A new location starts with a Full, and nothing is searched again.
    assert_eq!(
        run(&t, &mut history, f.path()).unwrap().effective_type,
        "full"
    );
    assert_eq!(locate::before_backup(&store, &t).unwrap(), 0);
}
#[test]
fn sets_moved_without_the_hidden_folder_are_reconnected() {
    let f = fixture();
    let (t, store, runs) = two_sets(f.path(), "장부");
    let new = f.path().join("보관");
    fs::create_dir(&new).unwrap();
    for e in fs::read_dir(f.path().join("저장/장부")).unwrap().flatten() {
        if e.file_name() != ".everybackup" {
            fs::rename(e.path(), new.join(e.file_name())).unwrap();
        }
    }
    // The catalogue is still there but the data is not: an incremental would be useless.
    let mut history = runs.clone();
    let r = run(&t, &mut history, f.path()).unwrap();
    assert_eq!(
        (r.effective_type.as_str(), r.warnings),
        ("full", 1),
        "{}",
        r.message
    );
    assert!(restored(&runs[1].id, &runs, &f.path().join("실패")).is_err());
    assert_eq!(relink(&store, &t, &new), 2);
    let history = store.runs().unwrap();
    assert_eq!(
        restored(&runs[1].id, &history, &f.path().join("복원")).unwrap(),
        "22"
    );
}
#[test]
fn a_set_of_another_run_is_not_connected() {
    let f = fixture();
    let (t, store, runs) = two_sets(f.path(), "장부");
    let new = f.path().join("보관");
    fs::rename(f.path().join("저장/장부"), &new).unwrap();
    let names: Vec<PathBuf> = runs
        .iter()
        .map(|r| new.join(".everybackup").join(format!("{}.json", r.id)))
        .collect();
    fs::copy(&names[0], &names[1]).unwrap();
    assert_eq!(relink(&store, &t, &new), 1);
    assert_eq!(
        store.runs().unwrap()[1].manifest_path,
        runs[1].manifest_path
    );
}
#[test]
fn missing_paths_are_named_and_nothing_is_created() {
    let f = fixture();
    let mut t = task(f.path(), "");
    let source = t.sources[0].clone();
    t.sources[0] = f.path().join("없는 원본").to_string_lossy().into();
    let e = run(&t, &mut vec![], f.path()).unwrap_err().to_string();
    assert!(
        e.contains("없는 원본") && e.contains(engine::FIX_PATHS),
        "{e}"
    );
    assert_eq!(fs::read_dir(&t.destination).unwrap().count(), 0);
    t.sources[0] = source;
    t.destination = f.path().join("없는 저장소").to_string_lossy().into();
    let e = run(&t, &mut vec![], f.path()).unwrap_err().to_string();
    assert!(
        e.contains("없는 저장소") && e.contains(engine::FIX_PATHS),
        "{e}"
    );
    assert!(!Path::new(&t.destination).exists());
}
#[test]
fn existing_tasks_keep_their_folder_and_chain_after_the_update() {
    let f = fixture();
    // As 2.1.1 stored it: an empty group, sets in the folder named after the task.
    let (named, store, _) = two_sets(f.path(), "장부");
    let mut old = named.clone();
    old.storage_group = String::new();
    store.save_task(&old).unwrap();
    let mut runs = store.runs().unwrap();
    // Those manifests carry the fingerprint of the empty group.
    let empty = {
        let other = fixture();
        let mut t = old.clone();
        t.kind = "full".into();
        t.destination = named.destination.clone();
        let r = run(&t, &mut vec![], other.path()).unwrap();
        engine::load(Path::new(r.manifest_path.as_ref().unwrap()))
            .unwrap()
            .fingerprint
    };
    for r in &runs {
        let p = r.manifest_path.as_ref().unwrap();
        let mut v: serde_json::Value = serde_json::from_slice(&fs::read(p).unwrap()).unwrap();
        v["fingerprint"] = empty.clone().into();
        fs::write(p, serde_json::to_vec(&v).unwrap()).unwrap();
    }
    store
        .connection
        .execute_batch("PRAGMA user_version=3")
        .unwrap();
    drop(store);
    let store = Store::open(&f.path().join("profile")).unwrap();
    let mut t = store.tasks().unwrap().remove(0);
    assert_eq!(t.storage_group, "장부");
    t.name = "새 이름".into();
    let r = run(&t, &mut runs, f.path()).unwrap();
    assert_eq!(r.effective_type, "incremental");
    assert!(f
        .path()
        .join("저장/장부")
        .join(naming::format_name("새 이름", &r.started_at, "incremental", "none").unwrap())
        .exists());
    assert_eq!(
        restored(&r.id, &runs, &f.path().join("복원")).unwrap(),
        "22"
    );
    // Only once: a subfolder cleared later stays cleared.
    t.storage_group = String::new();
    store.save_task(&t).unwrap();
    drop(store);
    let store = Store::open(&f.path().join("profile")).unwrap();
    assert_eq!(store.tasks().unwrap()[0].storage_group, "");
}
#[test]
fn retention_ignores_moved_sets_and_does_not_count_them_as_kept() {
    let f = fixture();
    let mut t = task(f.path(), "");
    t.kind = "full".into();
    t.retention = Some(serde_json::json!({"keepFullCount":2,"keepDays":0}));
    let store = Store::open(&f.path().join("profile")).unwrap();
    let mut runs = vec![];
    for _ in 0..4 {
        run(&t, &mut runs, f.path()).unwrap();
    }
    for r in &runs {
        store.save_run(r).unwrap();
    }
    // The third set is gone: the second must now be one of the two that are kept.
    let m = engine::load(Path::new(runs[2].manifest_path.as_ref().unwrap())).unwrap();
    fs::rename(m.payload_path.unwrap(), f.path().join("다른 곳")).unwrap();
    let plan = everybackup_native::retention::preview(&store, &t).unwrap();
    assert_eq!(
        plan.iter().map(|r| &r.id).collect::<Vec<_>>(),
        vec![&runs[0].id]
    );
    // Sets in an earlier folder are left alone instead of stopping the cleanup.
    t.storage_group = "새 폴더".into();
    fs::create_dir(Path::new(&t.destination).join("새 폴더")).unwrap();
    assert!(everybackup_native::retention::preview(&store, &t)
        .unwrap()
        .is_empty());
}

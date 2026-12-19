//! Exclusions: what is left out, what must still be backed up, and restore integrity.
//! All data under .test-data.
use everybackup_native::{engine, exclude, model::*};
use std::{
    collections::BTreeSet,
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
        .prefix("exclude-")
        .tempdir_in(base)
        .unwrap()
}
fn write(root: &Path, rel: &str) {
    let p = root.join(rel);
    fs::create_dir_all(p.parent().unwrap()).unwrap();
    fs::write(p, rel).unwrap();
}
fn task(root: &Path) -> Task {
    let src = root.join("원본");
    for f in [
        "문서.txt",
        "메모.TMP",
        "~$문서.xlsx",
        "보관[1]/a.txt",
        "보관2/b.txt",
        "임시/c.txt",
        "임시2/d.txt",
        "web/node_modules/x/index.js",
        "web/src/node_modules.txt",
        "web/src/main.js",
    ] {
        write(&src, f);
    }
    fs::create_dir_all(root.join("백업")).unwrap();
    Task {
        sources: vec![src.to_str().unwrap().into()],
        destination: root.join("백업").to_str().unwrap().into(),
        name: "제외".into(),
        ..Task::default()
    }
}
fn run(t: &Task, history: &mut Vec<Run>, root: &Path) -> anyhow::Result<Run> {
    let mut r = Run::new(t);
    r.started_at =
        (chrono::Utc::now() + chrono::Duration::seconds(history.len() as i64)).to_rfc3339();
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
fn manifest(r: &Run) -> Manifest {
    serde_json::from_slice(&fs::read(r.manifest_path.as_ref().unwrap()).unwrap()).unwrap()
}
fn files(r: &Run) -> BTreeSet<String> {
    manifest(r)
        .files
        .into_iter()
        .map(|f| f.relative_path)
        .collect()
}
fn set(items: &[&str]) -> BTreeSet<String> {
    items.iter().map(|s| s.to_string()).collect()
}
#[test]
fn paths_folder_names_and_patterns_leave_out_exactly_what_they_name() {
    let d = fixture();
    let root = d.path();
    let mut t = task(root);
    let src = root.join("원본");
    t.excludes = vec![
        // Different case and slashes; brackets are literal; siblings must survive.
        src.join("보관[1]").to_str().unwrap().to_uppercase(),
        format!("{}/", src.join("임시").to_str().unwrap().replace('\\', "/")),
        "node_modules\\".into(),
        "*.tmp".into(),
        "~$*".into(),
    ];
    let r = run(&t, &mut vec![], root).unwrap();
    assert_eq!(
        files(&r),
        set(&[
            "문서.txt",
            "보관2/b.txt",
            "임시2/d.txt",
            "web/src/node_modules.txt",
            "web/src/main.js"
        ])
    );
    // An excluded folder is not recorded either, so restore does not create it.
    assert!(manifest(&r)
        .directories
        .iter()
        .all(|x| !x.key.contains("node_modules") && !x.key.ends_with("/임시")));
    // Sources are untouched.
    assert!(src.join("임시/c.txt").is_file() && src.join("메모.TMP").is_file());
    let history = vec![r.clone()];
    let out = root.join("복원");
    engine::restore(
        &r.id,
        &history,
        &out,
        &Settings::default(),
        &Arc::new(AtomicBool::new(false)),
        &|_| {},
    )
    .unwrap();
    assert!(!out.join("원본/임시").exists() && !out.join("임시").exists());
}
#[test]
fn absolute_patterns_and_single_files() {
    let d = fixture();
    let root = d.path();
    let mut t = task(root);
    let src = root.join("원본");
    t.excludes = vec![
        src.join("보관*").to_str().unwrap().into(),
        src.join("web/src/main.js").to_str().unwrap().into(),
        "web/node_modules".into(),
    ];
    let got = files(&run(&t, &mut vec![], root).unwrap());
    assert!(got.iter().all(|f| !f.starts_with("보관")));
    assert!(!got.contains("web/src/main.js") && !got.iter().any(|f| f.contains("index.js")));
    assert!(got.contains("web/src/node_modules.txt") && got.contains("임시/c.txt"));
}
#[test]
fn changing_exclusions_starts_a_full_and_keeps_old_restore_points() {
    let d = fixture();
    let root = d.path();
    let mut t = task(root);
    let mut history = vec![];
    let before = run(&t, &mut history, root).unwrap();
    t.excludes = vec!["임시\\".into()];
    let after = run(&t, &mut history, root).unwrap();
    assert_eq!(after.effective_type, "full");
    assert!(manifest(&after).deleted.is_empty());
    assert!(files(&before).contains("임시/c.txt") && !files(&after).contains("임시/c.txt"));
    let next = run(&t, &mut history, root).unwrap();
    assert_eq!(next.effective_type, "incremental");
    let out = root.join("복원");
    engine::restore(
        &before.id,
        &history,
        &out,
        &Settings::default(),
        &Arc::new(AtomicBool::new(false)),
        &|_| {},
    )
    .unwrap();
    let restored = walk(&out);
    assert!(
        restored.iter().any(|p| p.ends_with("c.txt")),
        "{restored:?}"
    );
}
fn walk(p: &Path) -> Vec<PathBuf> {
    let mut out = vec![];
    for e in fs::read_dir(p).unwrap() {
        let p = e.unwrap().path();
        if p.is_dir() {
            out.extend(walk(&p))
        } else {
            out.push(p)
        }
    }
    out
}
#[test]
fn excluding_the_whole_source_fails_instead_of_saving_an_empty_set() {
    let d = fixture();
    let root = d.path();
    let mut t = task(root);
    for entry in [root.join("원본"), root.to_path_buf()] {
        t.excludes = vec![entry.to_str().unwrap().into()];
        let error = run(&t, &mut vec![], root).unwrap_err().to_string();
        assert!(error.contains("원본 전체"), "{error}");
    }
    assert_eq!(walk(&root.join("백업")).len(), 0);
}
#[test]
fn entries_are_explained_and_checked() {
    let sources = [r"C:\자료", r"\\서버\공유"];
    assert_eq!(exclude::problem("*.tmp", &sources), None);
    assert_eq!(exclude::problem(r"c:/자료/임시/", &sources), None);
    assert_eq!(exclude::problem(r"\\서버\공유\임시", &sources), None);
    // A name that merely starts like the source is outside it.
    assert!(!exclude::problem(r"C:\자료2\임시", &sources).unwrap().0);
    assert!(exclude::problem(r"C:\", &sources).unwrap().0);
    assert!(exclude::problem(r"C:\자료\..\x", &sources).unwrap().0);
    assert!(exclude::problem("a[", &sources).unwrap().0);
    assert!(exclude::problem("\\", &sources).unwrap().0);
    assert_eq!(exclude::describe(r"cache\"), "이름이 같은 모든 폴더");
    assert_eq!(exclude::describe("*.tmp"), "이름이 맞는 모든 파일");
}
#[cfg(windows)]
#[test]
fn an_excluded_junction_no_longer_stops_the_backup() {
    let d = fixture();
    let root = d.path();
    let mut t = task(root);
    let link = root.join("원본").join("연결");
    let made = std::process::Command::new("cmd")
        .args(["/d", "/c", "mklink", "/J"])
        .arg(&link)
        .arg(root.join("백업"))
        .output()
        .unwrap();
    assert!(made.status.success());
    assert!(run(&t, &mut vec![], root).is_err());
    t.excludes = vec!["연결\\".into()];
    assert!(files(&run(&t, &mut vec![], root).unwrap()).contains("문서.txt"));
    fs::remove_dir(&link).unwrap();
}

//! Create real, small backups for visual QA, strictly inside an empty .test-data fixture.
use anyhow::{bail, Result};
use everybackup_native::{engine, model::*, store::Store};
use std::{
    fs,
    path::PathBuf,
    sync::{atomic::AtomicBool, Arc},
};
fn main() -> Result<()> {
    let base = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .join(".test-data")
        .canonicalize()?;
    let root = PathBuf::from(
        std::env::args_os()
            .nth(1)
            .ok_or_else(|| anyhow::anyhow!("빈 테스트 폴더가 필요합니다."))?,
    )
    .canonicalize()?;
    engine::plain(&base)?;
    engine::plain(&root)?;
    if root == base || !root.starts_with(&base) || fs::read_dir(&root)?.next().is_some() {
        bail!(".test-data 내부의 비어 있는 독립 폴더만 허용합니다.")
    }
    let store = Store::open(&root.join("profile"))?;
    let destination = root.join("backups");
    fs::create_dir(&destination)?;
    for (name, group, files, enabled) in [
        (
            "업무 문서 백업 — 운영 계약서 및 오래 보관할 프로젝트 문서 전체",
            "Documents",
            vec![
                ("업무일지.txt", "업무 파일 백업 확인"),
                ("프로젝트 메모.md", "# 실제 파일 백업"),
                ("일정.txt", "일정 원본"),
            ],
            true,
        ),
        (
            "프로젝트 소스",
            "Projects",
            vec![("main.rs", "fn main() {}"), ("README.md", "# Project")],
            false,
        ),
    ] {
        let source = root.join("sources").join(group);
        fs::create_dir_all(&source)?;
        for (file, text) in files {
            fs::write(source.join(file), text)?;
        }
        let task = Task {
            name: name.into(),
            storage_group: if enabled { group.into() } else { String::new() },
            sources: vec![source.to_string_lossy().into()],
            destination: destination.to_string_lossy().into(),
            enabled,
            schedule: if enabled {
                serde_json::json!({"kind":"daily","time":"21:00"})
            } else {
                serde_json::json!({"kind":"manual"})
            },
            ..Task::default()
        };
        store.save_scheduled_task(&task)?;
        let mut run = Run::new(&task);
        engine::backup(
            &task,
            &mut run,
            &[],
            &Settings::default(),
            &Arc::new(AtomicBool::new(false)),
            &|_| {},
            &root.join("work"),
        )?;
        run.status = "succeeded".into();
        run.finished_at = Some(chrono::Utc::now().to_rfc3339());
        store.save_run(&run)?;
    }
    // An hourly business-hours job and a failed / warning history for visual QA.
    let source = root.join("sources").join("안치관리");
    fs::create_dir_all(&source)?;
    fs::write(source.join("안치관리_be.accdb"), "db")?;
    let hourly = Task {
        name: "안치관리".into(),
        storage_group: "안치관리".into(),
        sources: vec![source.to_string_lossy().into()],
        destination: destination.to_string_lossy().into(),
        enabled: true,
        schedule: serde_json::json!({"kind":"interval","minutes":60,"startTime":"09:18","endTime":"18:18","days":[1,2,3,4,5]}),
        ..Task::default()
    };
    store.save_scheduled_task(&hourly)?;
    let mut warn = Run::new(&hourly);
    warn.status = "succeeded".into();
    warn.effective_type = "full".into();
    warn.warnings = 1;
    warn.files = 1;
    warn.message = "1개 파일 검증 완료 · 경고 1건: 건너뜀 안치관리_be.accdb: 열 수 없음".into();
    warn.finished_at = Some(chrono::Utc::now().to_rfc3339());
    store.save_run(&warn)?;
    let tasks = store.tasks()?;
    if let Some(project) = tasks.iter().find(|t| t.name == "프로젝트 소스") {
        let mut failed = Run::new(project);
        failed.status = "failed".into();
        failed.message = format!(
            "원본을 찾을 수 없습니다: D:\\업무\\Projects. 옮겼거나 이름을 바꿨다면 {}",
            engine::FIX_PATHS
        );
        failed.finished_at = Some(chrono::Utc::now().to_rfc3339());
        store.save_run(&failed)?;
    }
    println!("{}", root.join("profile").display());
    Ok(())
}

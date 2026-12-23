use crate::{engine, model::*, store::Store};
use anyhow::{bail, Result};
use std::{
    collections::{HashMap, HashSet},
    fs,
    path::PathBuf,
};
type Planned = (Run, Manifest, PathBuf, PathBuf);
fn plan(store: &Store, t: &Task) -> Result<(PathBuf, Vec<Planned>)> {
    let all = store.runs()?;
    let runs: Vec<_> = all
        .iter()
        .filter(|r| {
            r.task_id == t.id
                && r.status == "succeeded"
                && r.effective_type != "dummy"
                && r.storage_state.as_deref().is_none_or(|s| s == "active")
        })
        .collect();
    let keep = t
        .retention
        .as_ref()
        .and_then(|r| r["keepFullCount"].as_u64())
        .unwrap_or(3)
        .max(1) as usize;
    let days = t
        .retention
        .as_ref()
        .and_then(|r| r["keepDays"].as_i64())
        .unwrap_or(0);
    // Sets that were moved away are neither counted as kept nor touched. Each manifest is
    // read once; only the links between sets are kept in memory.
    let mut parents: HashMap<String, Option<String>> = HashMap::new();
    for r in &runs {
        if let Ok((m, _)) = engine::find_set(r)? {
            parents.insert(m.run_id, m.parent_id);
        }
    }
    // The set and everything it depends on, or None when one of them is missing.
    let chain = |id: &str| -> Option<Vec<String>> {
        let mut out: Vec<String> = vec![];
        let mut next = Some(id.to_string());
        while let Some(id) = next {
            next = parents.get(&id)?.clone();
            if out.contains(&id) {
                return None;
            }
            out.push(id);
        }
        Some(out)
    };
    let chains: Vec<_> = runs.iter().map(|r| chain(&r.id)).collect();
    let full: HashSet<_> = runs
        .iter()
        .zip(&chains)
        .rev()
        .filter(|(r, chain)| r.effective_type == "full" && chain.is_some())
        .take(keep)
        .map(|(r, _)| r.id.clone())
        .collect();
    let mut protected = HashSet::new();
    let mut since_full = vec![];
    for (r, chain) in runs.iter().zip(&chains) {
        if r.effective_type == "full" {
            since_full.clear();
        }
        since_full.push(r.id.clone());
        let Some(chain) = chain else {
            // It may come back (reconnected drive or folder): keep all it could depend on.
            protected.extend(since_full.iter().cloned());
            continue;
        };
        let recent = days > 0
            && chrono::DateTime::parse_from_rfc3339(&r.started_at)
                .is_ok_and(|at| chrono::Utc::now().signed_duration_since(at).num_days() <= days);
        // The chain ends at its Full.
        if r.pinned || recent || chain.last().is_some_and(|base| full.contains(base)) {
            protected.extend(chain.iter().cloned());
        }
    }
    let root = t.folder(&fs::canonicalize(&t.destination)?)?;
    engine::plain(&root)?;
    let mut plan = vec![];
    for r in runs.iter().filter(|r| !protected.contains(&r.id)) {
        let Ok((m, meta)) = engine::find_set(r)? else {
            continue;
        };
        if !(2..=3).contains(&m.version) {
            continue;
        }
        if m.task_id != t.id || m.run_id != r.id {
            bail!("보관 소유권 불일치")
        }
        let payload = PathBuf::from(
            m.payload_path
                .as_ref()
                .ok_or_else(|| anyhow::anyhow!("보관 payload 없음"))?,
        );
        // Sets outside the current folder (earlier destination or folder name) stay as they are.
        if payload.parent() != Some(root.as_path())
            || meta.parent() != Some(root.join(".everybackup").as_path())
        {
            continue;
        }
        engine::plain(&payload)?;
        plan.push(((*r).clone(), m, payload, meta));
    }
    Ok((root, plan))
}
pub fn preview(store: &Store, t: &Task) -> Result<Vec<Run>> {
    Ok(plan(store, t)?.1.into_iter().map(|x| x.0).collect())
}
pub fn apply_expected(store: &Store, t: &Task, expected: Option<&[String]>) -> Result<usize> {
    let (root, plan) = plan(store, t)?;
    if let Some(expected) = expected {
        let wanted: HashSet<_> = expected.iter().collect();
        let actual: HashSet<_> = plan.iter().map(|x| &x.0.id).collect();
        if wanted != actual {
            bail!("미리보기 이후 보관 대상이 바뀌었습니다. 다시 계획을 확인하세요.")
        }
    }
    if plan.is_empty() {
        return Ok(0);
    }
    let quarantine = root.join(".quarantine");
    if quarantine.exists() {
        engine::plain(&quarantine)?;
    }
    fs::create_dir_all(&quarantine)?;
    engine::plain(&quarantine)?;
    let mut count = 0;
    for (mut r, mut m, payload, meta) in plan {
        let target = quarantine.join(payload.file_name().unwrap());
        if target.exists() {
            bail!("격리 이름 충돌")
        }
        fs::rename(&payload, &target)?;
        m.payload_path = Some(target.to_string_lossy().into());
        let tmp = meta.with_extension(format!("{}.tmp", uuid::Uuid::new_v4()));
        {
            let f = fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&tmp)?;
            serde_json::to_writer_pretty(&f, &m)?;
            f.sync_all()?;
        }
        fs::rename(&tmp, &meta)?;
        r.payload_path = None;
        r.storage_state = Some("quarantined".into());
        store.save_run(&r)?;
        count += 1;
    }
    Ok(count)
}
pub fn apply(store: &Store, t: &Task) -> Result<usize> {
    apply_expected(store, t, None)
}

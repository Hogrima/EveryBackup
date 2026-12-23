//! Finds backup sets again after the user moved or renamed their folders.
//! Only the run history is updated; files in the backup folders are never changed.
use crate::{engine, model::*, store::Store};
use anyhow::{Context, Result};
use std::{
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
};
/// True when the path does not exist. An unreachable drive or server is an error, not "gone".
pub fn gone(p: &Path) -> Result<bool> {
    Ok(!p
        .try_exists()
        .with_context(|| format!("백업 위치에 접근할 수 없습니다: {}", p.display()))?)
}
/// The folder that holds the sets, from the path of one set's manifest: both
/// `<folder>/.everybackup/<id>.json` and the old `<folder>/<set>/manifest.json`.
pub fn owner(manifest: &Path) -> Option<&Path> {
    manifest.parent()?.parent()
}
/// Where the data of a set is now: the reconnected or recorded place, otherwise next to
/// its manifest. None = the recorded place is returned by the manifest folder itself (v1).
pub fn payload(r: &Run, m: &Manifest, manifest: &Path) -> Option<PathBuf> {
    let recorded = PathBuf::from(r.payload_path.as_ref().or(m.payload_path.as_ref())?);
    if !recorded.exists() {
        if let (Some(folder), Some(name)) = (owner(manifest), recorded.file_name()) {
            for p in [folder.join(name), folder.join(".quarantine").join(name)] {
                if p.exists() {
                    return Some(p);
                }
            }
        }
    }
    Some(recorded)
}
/// `folder` itself and its direct subfolders, without links and hidden bookkeeping folders.
fn places(folder: &Path) -> Vec<PathBuf> {
    let mut out = vec![folder.to_path_buf()];
    if let Ok(entries) = fs::read_dir(folder) {
        for e in entries.flatten() {
            if e.file_type().is_ok_and(|t| t.is_dir())
                && !e.file_name().to_string_lossy().starts_with('.')
            {
                out.push(e.path());
            }
        }
    }
    out
}
/// Reconnects sets that are missing at their recorded place and are found in `folder` or
/// one level below it. A manifest must carry the id of its run, so nothing is guessed.
/// Returns how many sets were reconnected.
pub fn relink(store: &Store, task_id: Option<&str>, folder: &Path) -> Result<usize> {
    let runs = match task_id {
        Some(id) => store.task_runs(id)?,
        None => store.runs()?,
    };
    let folder = fs::canonicalize(folder)
        .with_context(|| format!("폴더를 찾을 수 없습니다: {}", folder.display()))?;
    let places = places(&folder);
    // One listing per place instead of one lookup per run and place.
    let mut found: HashMap<String, PathBuf> = HashMap::new();
    for place in &places {
        for dir in [
            place.clone(),
            place.join(".everybackup"),
            place.join(".quarantine"),
        ] {
            for e in fs::read_dir(&dir).into_iter().flatten().flatten() {
                found
                    .entry(e.file_name().to_string_lossy().to_lowercase())
                    .or_insert_with(|| e.path());
            }
        }
    }
    let lookup = |name: &std::ffi::OsStr| found.get(&name.to_string_lossy().to_lowercase());
    let mut count = 0;
    for mut r in runs {
        if r.status != "succeeded" {
            continue;
        }
        let Some(recorded) = r.manifest_path.clone().map(PathBuf::from) else {
            continue;
        };
        let mut manifest = recorded.clone();
        if !recorded.exists() {
            let Some(name) = recorded.file_name() else {
                continue;
            };
            // Old sets keep manifest.json inside the set folder.
            let candidate = if name == "manifest.json" {
                recorded
                    .parent()
                    .and_then(Path::file_name)
                    .and_then(lookup)
                    .map(|p| p.join(name))
            } else {
                lookup(name).cloned()
            };
            match candidate {
                Some(p) if p.exists() => manifest = p,
                _ => continue,
            }
        }
        let Ok(m) = engine::load(&manifest) else {
            continue;
        };
        if m.run_id != r.id || m.task_id != r.task_id {
            continue;
        }
        let mut changed = manifest != recorded;
        if changed {
            r.manifest_path = Some(manifest.to_string_lossy().into());
        }
        if let Some(p) = payload(&r, &m, &manifest).filter(|p| !p.exists()) {
            // The sets were moved without their hidden .everybackup folder.
            if let Some(p) = p.file_name().and_then(lookup) {
                if p.is_dir() == (m.format == "none") {
                    r.payload_path = Some(p.to_string_lossy().into());
                    changed = true;
                }
            }
        }
        if changed {
            store.save_run(&r)?;
            count += 1;
        }
    }
    Ok(count)
}
/// Before a backup: when the newest sets are not at their recorded place, look for all
/// sets of the task in its current destination. Costs almost nothing when nothing moved.
pub fn before_backup(store: &Store, t: &Task) -> Result<usize> {
    if t.kind == "dummy" {
        return Ok(0);
    }
    let runs = store.task_runs(&t.id)?;
    let sets = || {
        runs.iter()
            .rev()
            .filter(|r| r.status == "succeeded" && r.manifest_path.is_some())
    };
    let missing = |r: &Run| {
        let manifest = Path::new(r.manifest_path.as_deref().unwrap_or_default());
        !manifest.exists()
            || engine::load(manifest)
                .is_ok_and(|m| payload(r, &m, manifest).is_some_and(|p| !p.exists()))
    };
    let newest = sets().next();
    let full = sets().find(|r| r.effective_type == "full");
    if newest.is_some_and(missing) || full.is_some_and(missing) {
        return relink(store, Some(&t.id), Path::new(&t.destination));
    }
    Ok(0)
}

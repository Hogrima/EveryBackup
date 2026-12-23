use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
#[derive(Clone, Serialize, Deserialize, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Task {
    pub id: String,
    pub name: String,
    pub enabled: bool,
    #[serde(default)]
    pub group: String,
    #[serde(rename = "type")]
    pub kind: String,
    pub sources: Vec<String>,
    pub destination: String,
    #[serde(default = "yes")]
    pub recursive: bool,
    #[serde(default)]
    pub excludes: Vec<String>,
    pub compression: Compression,
    pub schedule: Value,
    #[serde(default)]
    pub full_every: usize,
    #[serde(default)]
    pub dummy_message: String,
    pub created_at: String,
    pub updated_at: String,
    /// Subfolder of the destination for the sets; empty = directly in the destination.
    #[serde(default)]
    pub storage_group: String,
    #[serde(default)]
    pub events: Vec<Value>,
    #[serde(default)]
    pub filters: Vec<Value>,
    #[serde(default)]
    pub retention: Option<Value>,
    /// Payload layout: auto (folder=contents, archive=rootFolder, Cobian 11 compatible),
    /// contents, rootFolder, or everybackup (legacy data/sNNN + manifest.json).
    #[serde(default = "legacy_layout")]
    pub payload_layout: String,
    #[serde(default)]
    pub encryption: Option<Encryption>,
    /// Unreadable/changing source file policy: skip (warn and carry baseline) or fail.
    #[serde(default = "skip_policy")]
    pub file_errors: String,
    #[serde(default)]
    pub skip_unchanged: bool,
    #[serde(default)]
    pub daily_first_full: bool,
    /// File-name globs compared by content every run instead of size/modified time:
    /// databases kept open all day (Access backends) may not refresh their modified time.
    #[serde(default = "content_check_default")]
    pub content_check: Vec<String>,
}
pub fn content_check_default() -> Vec<String> {
    ["*.accdb", "*.mdb", "*.accde", "*.mde", "*.laccdb", "*.ldb"]
        .iter()
        .map(|s| s.to_string())
        .collect()
}
fn yes() -> bool {
    true
}
fn legacy_layout() -> String {
    "everybackup".into()
}
fn skip_policy() -> String {
    "skip".into()
}
/// Archive password reference. The password itself is DPAPI-protected in the profile DB.
#[derive(Clone, Serialize, Deserialize, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Encryption {
    pub secret_id: String,
    #[serde(default)]
    pub encrypt_names: bool,
}
#[derive(Clone, Serialize, Deserialize, Debug)]
pub struct Compression {
    pub format: String,
    pub level: u8,
}
impl Task {
    /// The folder that receives the sets. The task name is never used as a folder.
    pub fn folder(&self, destination: &std::path::Path) -> anyhow::Result<std::path::PathBuf> {
        Ok(if self.storage_group.trim().is_empty() {
            destination.to_path_buf()
        } else {
            destination.join(crate::naming::safe_component(&self.storage_group)?)
        })
    }
}
impl Default for Task {
    fn default() -> Self {
        let at = chrono::Utc::now().to_rfc3339();
        Self {
            id: uuid::Uuid::new_v4().to_string(),
            name: "새 백업".into(),
            enabled: false,
            group: String::new(),
            kind: "incremental".into(),
            sources: vec![],
            destination: String::new(),
            recursive: true,
            excludes: vec![],
            compression: Compression {
                format: "none".into(),
                level: 3,
            },
            schedule: json!({"kind":"manual"}),
            full_every: 0,
            dummy_message: String::new(),
            created_at: at.clone(),
            updated_at: at,
            storage_group: String::new(),
            events: vec![],
            filters: vec![],
            retention: None,
            payload_layout: "auto".into(),
            encryption: None,
            file_errors: skip_policy(),
            skip_unchanged: false,
            daily_first_full: false,
            content_check: content_check_default(),
        }
    }
}
#[derive(Clone, Serialize, Deserialize, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Run {
    pub id: String,
    pub task_id: String,
    pub task_name: String,
    pub requested_type: String,
    pub effective_type: String,
    pub status: String,
    pub started_at: String,
    #[serde(default)]
    pub finished_at: Option<String>,
    pub files: u64,
    pub bytes: u64,
    pub message: String,
    #[serde(default)]
    pub manifest_path: Option<String>,
    /// Set when the user moved the data of this set away from its manifest.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub payload_path: Option<String>,
    #[serde(default)]
    pub pinned: bool,
    #[serde(default)]
    pub storage_state: Option<String>,
    #[serde(default)]
    pub warnings: u64,
}
impl Run {
    pub fn new(t: &Task) -> Self {
        Self {
            id: uuid::Uuid::new_v4().to_string(),
            task_id: t.id.clone(),
            task_name: t.name.clone(),
            requested_type: t.kind.clone(),
            effective_type: t.kind.clone(),
            status: "running".into(),
            started_at: chrono::Utc::now().to_rfc3339(),
            finished_at: None,
            files: 0,
            bytes: 0,
            message: String::new(),
            manifest_path: None,
            payload_path: None,
            pinned: false,
            storage_state: None,
            warnings: 0,
        }
    }
}
#[derive(Clone, Serialize, Deserialize, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Entry {
    pub key: String,
    pub source: String,
    pub relative_path: String,
    pub size: u64,
    pub mtime_ms: f64,
    pub sha256: String,
}
#[derive(Clone, Serialize, Deserialize, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Directory {
    pub key: String,
    pub mtime_ms: f64,
}
#[derive(Clone, Serialize, Deserialize, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Manifest {
    pub version: u32,
    pub run_id: String,
    pub task_id: String,
    #[serde(rename = "type")]
    pub kind: String,
    pub fingerprint: String,
    pub created_at: String,
    pub base_full_id: String,
    pub parent_id: Option<String>,
    pub files: Vec<Entry>,
    #[serde(default)]
    pub directories: Vec<Directory>,
    pub copied: Vec<String>,
    pub deleted: Vec<String>,
    pub format: String,
    #[serde(default)]
    pub archive_name: Option<String>,
    #[serde(default)]
    pub payload_path: Option<String>,
    #[serde(default)]
    pub source_roots: Vec<String>,
    /// v3: payload prefix per source index ("" = contents at payload root).
    /// None = legacy data/<key> layout.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub payload_roots: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub secret_id: Option<String>,
    /// Keys skipped this run (unreadable/changing); carried from the baseline when present.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub skipped: Vec<String>,
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Settings {
    pub launch_at_login: bool,
    pub start_minimized: bool,
    pub close_to_tray: bool,
    pub notifications: bool,
    pub seven_zip_path: String,
    /// Look for a new version once a day and tell the user.
    #[serde(default = "yes")]
    pub update_check: bool,
    /// Install new versions without asking, while hidden in the tray and idle.
    #[serde(default)]
    pub auto_update: bool,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            launch_at_login: false,
            start_minimized: false,
            close_to_tray: true,
            notifications: true,
            seven_zip_path: r"C:\Program Files\7-Zip\7z.exe".into(),
            update_check: true,
            auto_update: false,
        }
    }
}

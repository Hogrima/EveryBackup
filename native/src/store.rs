use crate::model::*;
use anyhow::{bail, Result};
use rusqlite::{params, Connection};
use std::path::{Path, PathBuf};
pub struct Store {
    pub connection: Connection,
    pub root: PathBuf,
}
#[derive(Default, Clone)]
pub struct RunQuery {
    pub text: String,
    pub from: String,
    pub to: String,
    pub restore_only: bool,
    /// Exact task id ("" = all tasks).
    pub task_id: String,
    /// "" = all, "problem" = failed/cancelled/interrupted/missed or succeeded with
    /// warnings, otherwise an exact status.
    pub status: String,
}
pub const PAGE_SIZE: usize = 50;
impl Store {
    pub fn open(root: &Path) -> Result<Self> {
        std::fs::create_dir_all(root)?;
        let c = Connection::open(root.join("everybackup.db"))?;
        c.busy_timeout(std::time::Duration::from_secs(5))?;
        let version: i64 = c.query_row("PRAGMA user_version", [], |row| row.get(0))?;
        // v3: archive password secrets + run index. v4: an empty storage group means "directly
        // in the destination". Older binaries refuse newer files, so they cannot silently drop
        // encryption settings or store sets in another folder.
        if version > 4 {
            bail!("더 최신 버전의 데이터베이스입니다. 이전 버전으로 열 수 없습니다.");
        }
        c.execute_batch("PRAGMA journal_mode=WAL; PRAGMA synchronous=FULL; PRAGMA foreign_keys=ON; CREATE TABLE IF NOT EXISTS tasks(id TEXT PRIMARY KEY,name TEXT NOT NULL,enabled INTEGER NOT NULL,group_name TEXT NOT NULL,backup_type TEXT NOT NULL,json TEXT NOT NULL,updated_at TEXT NOT NULL); CREATE TABLE IF NOT EXISTS runs(id TEXT PRIMARY KEY,task_id TEXT NOT NULL,status TEXT NOT NULL,started_at TEXT NOT NULL,finished_at TEXT,json TEXT NOT NULL); CREATE TABLE IF NOT EXISTS settings(key TEXT PRIMARY KEY,json TEXT NOT NULL); CREATE TABLE IF NOT EXISTS next_runs(task_id TEXT PRIMARY KEY,next_run_at TEXT); CREATE TABLE IF NOT EXISTS secrets(id TEXT PRIMARY KEY,blob BLOB NOT NULL,created_at TEXT NOT NULL); CREATE INDEX IF NOT EXISTS runs_task_started ON runs(task_id,started_at);")?;
        if version < 4 {
            Self::keep_folders(&c)?;
        }
        Ok(Self {
            connection: c,
            root: root.into(),
        })
    }
    /// Until v3 an empty storage group meant the task name. Write that folder into the task,
    /// so existing tasks keep their folder and renaming them no longer changes it.
    fn keep_folders(c: &Connection) -> Result<()> {
        c.execute_batch("BEGIN IMMEDIATE")?;
        let result = c.execute_batch(
            "UPDATE tasks SET json=json_set(json,'$.storageGroup',trim(name)) WHERE (SELECT user_version FROM pragma_user_version)<4 AND backup_type<>'dummy' AND trim(coalesce(json_extract(json,'$.storageGroup'),''))=''; PRAGMA user_version=4; COMMIT;",
        );
        if result.is_err() {
            let _ = c.execute_batch("ROLLBACK");
        }
        Ok(result?)
    }
    pub fn tasks(&self) -> Result<Vec<Task>> {
        self.read("SELECT json FROM tasks ORDER BY name")
    }
    pub fn runs(&self) -> Result<Vec<Run>> {
        self.read("SELECT json FROM runs ORDER BY started_at")
    }
    pub fn task_runs(&self, id: &str) -> Result<Vec<Run>> {
        let mut stmt = self
            .connection
            .prepare("SELECT json FROM runs WHERE task_id=?1 ORDER BY started_at")?;
        let rows = stmt.query_map([id], |r| r.get::<_, String>(0))?;
        rows.map(|v| Ok(serde_json::from_str(&v?)?)).collect()
    }
    pub fn interrupted_runs(&self) -> Result<Vec<Run>> {
        self.read("SELECT json FROM runs WHERE status='running'")
    }
    pub fn run_page(&self, q: &RunQuery, page: usize) -> Result<(Vec<Run>, usize)> {
        for date in [&q.from, &q.to].into_iter().filter(|s| !s.is_empty()) {
            let parsed = chrono::NaiveDate::parse_from_str(date, "%Y-%m-%d")?;
            if parsed.format("%Y-%m-%d").to_string() != *date {
                bail!("날짜는 YYYY-MM-DD 형식이어야 합니다.")
            }
        }
        if !q.from.is_empty() && !q.to.is_empty() && q.from > q.to {
            bail!("검색 기간이 거꾸로입니다.")
        }
        let clause=" FROM runs WHERE instr(lower(json_extract(json,'$.taskName')),lower(?1))>0 AND (?2='' OR date(started_at,'localtime')>=?2) AND (?3='' OR date(started_at,'localtime')<=?3) AND (?4=0 OR (status='succeeded' AND json_extract(json,'$.manifestPath') IS NOT NULL)) AND (?5='' OR task_id=?5) AND (?6='' OR (?6='problem' AND (status IN ('failed','cancelled','interrupted','missed') OR (status='succeeded' AND coalesce(json_extract(json,'$.warnings'),0)>0))) OR status=?6)";
        let total: i64 = self.connection.query_row(
            &format!("SELECT count(*){clause}"),
            params![q.text, q.from, q.to, q.restore_only, q.task_id, q.status],
            |r| r.get(0),
        )?;
        let mut stmt = self.connection.prepare(&format!(
            "SELECT json{clause} ORDER BY julianday(started_at) DESC,id DESC LIMIT ?7 OFFSET ?8"
        ))?;
        let rows = stmt.query_map(
            params![
                q.text,
                q.from,
                q.to,
                q.restore_only,
                q.task_id,
                q.status,
                PAGE_SIZE as i64,
                page.saturating_mul(PAGE_SIZE).min(i64::MAX as usize) as i64
            ],
            |r| r.get::<_, String>(0),
        )?;
        Ok((
            rows.map(|v| Ok(serde_json::from_str(&v?)?))
                .collect::<Result<_>>()?,
            total as usize,
        ))
    }
    fn read<T: serde::de::DeserializeOwned>(&self, sql: &str) -> Result<Vec<T>> {
        let mut s = self.connection.prepare(sql)?;
        let rows = s.query_map([], |r| r.get::<_, String>(0))?;
        rows.map(|v| Ok(serde_json::from_str(&v?)?)).collect()
    }
    pub fn save_task(&self, t: &Task) -> Result<()> {
        crate::validation::task(t)?;
        uuid::Uuid::parse_str(&t.id)?;
        crate::naming::safe_component(&t.name)?;
        if !["full", "incremental", "differential", "dummy"].contains(&t.kind.as_str())
            || !["none", "zip", "7z"].contains(&t.compression.format.as_str())
            || t.compression.level > 9
        {
            bail!("백업 유형 또는 압축 설정이 잘못되었습니다.");
        }
        if t.sources.len() > 64 || t.filters.len() > 100 || t.events.len() > 20 {
            bail!("작업 설정의 항목 수 한도를 초과했습니다.");
        }
        if t.kind != "dummy" && (t.sources.is_empty() || t.destination.is_empty()) {
            bail!("원본과 저장 폴더가 필요합니다.");
        }
        self.connection.execute("INSERT INTO tasks VALUES(?1,?2,?3,?4,?5,?6,?7) ON CONFLICT(id) DO UPDATE SET name=excluded.name,enabled=excluded.enabled,group_name=excluded.group_name,backup_type=excluded.backup_type,json=excluded.json,updated_at=excluded.updated_at",params![t.id,t.name,t.enabled,t.group,t.kind,serde_json::to_string(t)?,t.updated_at])?;
        Ok(())
    }
    pub fn save_scheduled_task(&self, t: &Task) -> Result<()> {
        let next = if t.enabled {
            crate::schedule::next(&t.schedule, chrono::Utc::now())?
        } else {
            None
        };
        self.connection.execute_batch("BEGIN IMMEDIATE")?;
        let result = self.save_task(t).and_then(|_| self.next(&t.id, next));
        if let Err(e) = result {
            self.connection.execute_batch("ROLLBACK")?;
            return Err(e);
        }
        self.connection.execute_batch("COMMIT")?;
        Ok(())
    }
    pub fn save_run(&self, r: &Run) -> Result<()> {
        self.connection.execute("INSERT INTO runs VALUES(?1,?2,?3,?4,?5,?6) ON CONFLICT(id) DO UPDATE SET status=excluded.status,finished_at=excluded.finished_at,json=excluded.json",params![r.id,r.task_id,r.status,r.started_at,r.finished_at,serde_json::to_string(r)?])?;
        Ok(())
    }
    pub fn delete_task(&self, id: &str) -> Result<()> {
        let fk: i64 = self.connection.query_row(
            "SELECT count(*) FROM pragma_foreign_key_list('runs')",
            [],
            |r| r.get(0),
        )?;
        if fk > 0 {
            bail!("구형 SQLite 외래 키가 있습니다. 원본을 보존하고 먼저 1.0.1로 이전하세요.");
        }
        self.connection
            .execute("DELETE FROM tasks WHERE id=?1", [id])?;
        self.connection
            .execute("DELETE FROM next_runs WHERE task_id=?1", [id])?;
        Ok(())
    }
    pub fn settings(&self) -> Result<Settings> {
        use rusqlite::OptionalExtension;
        let v: Option<String> = self
            .connection
            .query_row("SELECT json FROM settings WHERE key='global'", [], |r| {
                r.get(0)
            })
            .optional()?;
        Ok(v.map(|s| serde_json::from_str(&s))
            .transpose()?
            .unwrap_or_default())
    }
    pub fn save_settings(&self, s: &Settings) -> Result<()> {
        self.connection.execute(
            "INSERT OR REPLACE INTO settings VALUES('global',?1)",
            [serde_json::to_string(s)?],
        )?;
        Ok(())
    }
    pub fn due(&self, id: &str) -> Result<Option<String>> {
        use rusqlite::OptionalExtension;
        Ok(self
            .connection
            .query_row(
                "SELECT next_run_at FROM next_runs WHERE task_id=?1",
                [id],
                |r| r.get::<_, Option<String>>(0),
            )
            .optional()?
            .flatten())
    }
    /// Whether a next-run row (possibly NULL) exists, so the scheduler does not rewrite
    /// rows for manual/finished tasks on every tick.
    pub fn has_next_row(&self, id: &str) -> Result<bool> {
        let n: i64 = self.connection.query_row(
            "SELECT count(*) FROM next_runs WHERE task_id=?1",
            [id],
            |r| r.get(0),
        )?;
        Ok(n > 0)
    }
    /// Stores an archive password as a DPAPI blob and returns its id. Existing ids are
    /// never overwritten so older backup sets keep their own password.
    pub fn save_secret(&self, plain: &str) -> Result<String> {
        let id = uuid::Uuid::new_v4().to_string();
        let blob = crate::secret::protect(plain)?;
        self.connection.execute(
            "INSERT INTO secrets VALUES(?1,?2,?3)",
            params![id, blob, chrono::Utc::now().to_rfc3339()],
        )?;
        Ok(id)
    }
    pub fn secret(&self, id: &str) -> Result<String> {
        use rusqlite::OptionalExtension;
        uuid::Uuid::parse_str(id)?;
        let blob: Option<Vec<u8>> = self
            .connection
            .query_row("SELECT blob FROM secrets WHERE id=?1", [id], |r| r.get(0))
            .optional()?;
        crate::secret::unprotect(
            &blob.ok_or_else(|| anyhow::anyhow!("저장된 압축 비밀번호가 없습니다."))?,
        )
    }
    /// (succeeded without warnings, succeeded with warnings, failed/cancelled/missed)
    /// since the given time.
    pub fn outcome_counts(&self, since: &str) -> Result<(u64, u64, u64)> {
        Ok(self.connection.query_row(
            "SELECT coalesce(sum(status='succeeded' AND coalesce(json_extract(json,'$.warnings'),0)=0),0), coalesce(sum(status='succeeded' AND coalesce(json_extract(json,'$.warnings'),0)>0),0), coalesce(sum(status IN ('failed','cancelled','interrupted','missed')),0) FROM runs WHERE julianday(started_at)>=julianday(?1)",
            [since],
            |r| Ok((r.get::<_, i64>(0)? as u64, r.get::<_, i64>(1)? as u64, r.get::<_, i64>(2)? as u64)),
        )?)
    }
    /// Latest run per task (for dashboard cards), one query.
    pub fn last_runs(&self) -> Result<std::collections::HashMap<String, Run>> {
        let rows: Vec<Run> = self.read(
            "SELECT json FROM runs r WHERE started_at=(SELECT max(started_at) FROM runs x WHERE x.task_id=r.task_id)",
        )?;
        Ok(rows.into_iter().map(|r| (r.task_id.clone(), r)).collect())
    }
    pub fn next(&self, id: &str, value: Option<String>) -> Result<()> {
        self.connection.execute(
            "INSERT OR REPLACE INTO next_runs VALUES(?1,?2)",
            params![id, value],
        )?;
        Ok(())
    }
}
impl Store {
    pub fn import_legacy(&self, path: &Path) -> Result<(usize, usize)> {
        if !self.tasks()?.is_empty() || !self.runs()?.is_empty() {
            bail!("기존 자료를 보호하기 위해 비어 있는 Rust 프로필에서만 가져올 수 있습니다.")
        }
        let source = Connection::open_with_flags(path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        let mut stmt = source.prepare("SELECT json FROM tasks")?;
        let tasks: Vec<Task> = stmt
            .query_map([], |r| r.get::<_, String>(0))?
            .map(|v| Ok(serde_json::from_str::<Task>(&v?)?))
            .collect::<Result<_>>()?;
        let mut stmt = source.prepare("SELECT json FROM runs ORDER BY started_at")?;
        let runs: Vec<Run> = stmt
            .query_map([], |r| r.get::<_, String>(0))?
            .map(|v| Ok(serde_json::from_str::<Run>(&v?)?))
            .collect::<Result<_>>()?;
        self.connection.execute_batch("BEGIN IMMEDIATE")?;
        let result = (|| -> Result<()> {
            for t in &tasks {
                let mut t = t.clone();
                t.enabled = false;
                // The Electron version stored sets in a folder with the task name.
                if t.storage_group.trim().is_empty() && t.kind != "dummy" {
                    t.storage_group = t.name.trim().into();
                }
                self.save_task(&t)?;
            }
            for r in &runs {
                if r.status == "running" {
                    bail!("기존 앱 실행 중인 이력이 있습니다. 먼저 기존 앱을 종료하고 확인하세요.")
                }
                self.save_run(r)?;
            }
            Ok(())
        })();
        match result {
            Ok(()) => self.connection.execute_batch("COMMIT")?,
            Err(e) => {
                self.connection.execute_batch("ROLLBACK")?;
                return Err(e);
            }
        }
        Ok((tasks.len(), runs.len()))
    }
}
impl Store {
    pub fn commit_settings(
        &self,
        next: &Settings,
        mut apply: impl FnMut(&Settings) -> Result<()>,
    ) -> Result<()> {
        let previous = self.settings()?;
        if let Err(error) = apply(next).and_then(|_| self.save_settings(next)) {
            if let Err(rollback) = apply(&previous) {
                bail!("설정 저장 실패: {error}; 자동 실행 복구 실패: {rollback}")
            }
            return Err(error);
        }
        Ok(())
    }
}

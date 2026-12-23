//! Background execution is independent of GUI repaint/minimization.
//! One worker thread runs commands one at a time from a queue. A failure of one task
//! (bad schedule, failed save) is recorded and never stops the other schedules.
use crate::{engine, model::*, schedule, store::Store};
use anyhow::{bail, Result};
use std::{
    collections::{HashMap, VecDeque},
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex,
    },
    thread,
    time::Duration,
};
#[derive(Clone, Default)]
pub struct Status {
    pub message: String,
    pub completed: u64,
    pub faulted: bool,
    /// Commands waiting behind the current one.
    pub queued: usize,
    /// Name of the task currently running, if any.
    pub current: Option<String>,
}
pub type Notifier = Arc<dyn Fn(&str, &str, bool) + Send + Sync>;
enum Command {
    Backup(Task),
    Restore(String, PathBuf),
    Retention(Task, Vec<String>),
}
type Queue = Arc<Mutex<VecDeque<Command>>>;
pub struct Runtime {
    queue: Queue,
    busy: Arc<AtomicBool>,
    cancel: engine::Cancel,
    stop: Arc<AtomicBool>,
    status: Arc<Mutex<Status>>,
    notifier: Arc<Mutex<Option<Notifier>>>,
    gate: Gate,
    thread: Option<thread::JoinHandle<()>>,
}
/// Lets the updater stop new work. The worker picks a command and becomes busy under the
/// same lock, so `hold` can never succeed in the moment a backup is starting.
#[derive(Clone)]
pub struct Gate {
    held: Arc<Mutex<bool>>,
    busy: Arc<AtomicBool>,
    queue: Queue,
}
impl Gate {
    pub fn hold(&self) -> bool {
        let Ok(mut held) = self.held.lock() else {
            return false;
        };
        if self.busy.load(Ordering::SeqCst) || self.queue.lock().map_or(true, |q| !q.is_empty()) {
            return false;
        }
        *held = true;
        true
    }
    pub fn release(&self) {
        if let Ok(mut held) = self.held.lock() {
            *held = false;
        }
    }
}
fn set_message(state: &Mutex<Status>, message: String) {
    if let Ok(mut p) = state.lock() {
        p.message = message;
    }
}
/// Picks the most overdue enabled task and advances its next-run row.
/// `broken` remembers tasks whose schedule cannot be computed until they are edited.
fn due_task(
    store: &Store,
    broken: &mut HashMap<String, String>,
    state: &Mutex<Status>,
) -> Result<Option<Task>> {
    let now = chrono::Utc::now();
    let mut best: Option<(chrono::DateTime<chrono::Utc>, Task)> = None;
    for t in store.tasks()?.into_iter().filter(|t| t.enabled) {
        if broken.get(&t.id) == Some(&t.updated_at) {
            continue;
        }
        let due = match store.due(&t.id)? {
            Some(at) => chrono::DateTime::parse_from_rfc3339(&at)
                .map(|d| d.with_timezone(&chrono::Utc))
                .ok(),
            None => {
                // Manual / finished one-time tasks keep a NULL row: write it only once.
                if !store.has_next_row(&t.id)? {
                    match schedule::next(&t.schedule, now) {
                        Ok(n) => store.next(&t.id, n)?,
                        Err(e) => {
                            broken.insert(t.id.clone(), t.updated_at.clone());
                            set_message(state, format!("{} 예약 계산 오류: {e}", t.name));
                        }
                    }
                }
                continue;
            }
        };
        let Some(due) = due else {
            // Unreadable stored time: recompute instead of stopping the scheduler.
            store.next(&t.id, schedule::next(&t.schedule, now).ok().flatten())?;
            continue;
        };
        if due <= now && best.as_ref().is_none_or(|(at, _)| due < *at) {
            best = Some((due, t));
        }
    }
    let Some((due, t)) = best else {
        return Ok(None);
    };
    match schedule::next(&t.schedule, now) {
        Ok(n) => store.next(&t.id, n)?,
        Err(e) => {
            store.next(&t.id, None)?;
            broken.insert(t.id.clone(), t.updated_at.clone());
            set_message(state, format!("{} 예약 계산 오류: {e}", t.name));
        }
    }
    if schedule::skip_missed(&t.schedule, due, now) {
        let mut r = Run::new(&t);
        r.status = "missed".into();
        r.effective_type = "none".into();
        r.finished_at = Some(now.to_rfc3339());
        r.message = format!(
            "예약 시각 {}을(를) 놓쳐 설정에 따라 건너뛰었습니다.",
            due.with_timezone(&chrono::Local).format("%Y-%m-%d %H:%M")
        );
        store.save_run(&r)?;
        return Ok(None);
    }
    Ok(Some(t))
}
struct Worker {
    root: PathBuf,
    cancel: engine::Cancel,
    state: Arc<Mutex<Status>>,
    notifier: Arc<Mutex<Option<Notifier>>>,
}
impl Worker {
    fn notify(&self, store: &Store, title: &str, message: &str, ok: bool) {
        if store.settings().map(|s| s.notifications).unwrap_or(true) {
            if let Some(notify) = self.notifier.lock().ok().and_then(|n| n.clone()) {
                notify(title, message, ok);
            }
        }
    }
    fn execute(&self, store: &Store, command: Command) -> Result<()> {
        let state = self.state.clone();
        let update = move |message: String| set_message(&state, message);
        let c = &self.cancel;
        let secrets = |id: &str| store.secret(id);
        match command {
            Command::Backup(t) => {
                let mut r = Run::new(&t);
                store.save_run(&r)?;
                let result = (|| {
                    // A problem here is reported by the backup itself with a clearer message.
                    let _ = crate::locate::before_backup(store, &t);
                    let history = store.task_runs(&t.id)?;
                    let settings = store.settings()?;
                    engine::backup_with(
                        &t,
                        &mut r,
                        &history,
                        &settings,
                        c,
                        &update,
                        &self.root.join("native-work"),
                        &secrets,
                    )
                })();
                r.status = match &result {
                    Ok(()) if r.status == "skipped" => "skipped",
                    Ok(()) => "succeeded",
                    Err(_) if c.load(Ordering::Relaxed) => "cancelled",
                    Err(_) => "failed",
                }
                .into();
                if let Err(e) = result {
                    r.message = format!("{e:#}");
                }
                r.finished_at = Some(chrono::Utc::now().to_rfc3339());
                store.save_run(&r)?;
                if r.status == "succeeded"
                    && t.retention.as_ref().is_some_and(|p| p["enabled"] == true)
                {
                    match crate::retention::apply(store, &t) {
                        Ok(n) => r.message.push_str(&format!(" · {n}개 격리")),
                        Err(e) => r.message.push_str(&format!(" · 보관 중단: {e}")),
                    }
                    store.save_run(&r)?;
                }
                if r.status != "skipped" {
                    let label = match r.status.as_str() {
                        "succeeded" if r.warnings > 0 => "완료(경고)",
                        "succeeded" => "완료",
                        "cancelled" => "취소",
                        _ => "실패",
                    };
                    self.notify(
                        store,
                        &format!("{} · {label}", t.name),
                        &r.message,
                        r.status == "succeeded" && r.warnings == 0,
                    );
                }
                update(r.message);
            }
            Command::Restore(id, target) => {
                let result = store.runs().and_then(|runs| {
                    engine::restore_with(
                        &id,
                        &runs,
                        &target,
                        &store.settings()?,
                        c,
                        &update,
                        &secrets,
                    )
                });
                let message = match &result {
                    Ok(()) => "복원 및 저장 바이트 검증 완료".to_string(),
                    Err(e) => format!("복원 중단: {e:#}"),
                };
                self.notify(store, "에브리백업 복원", &message, result.is_ok());
                update(message);
            }
            Command::Retention(task, ids) => {
                match crate::retention::apply_expected(store, &task, Some(&ids)) {
                    Ok(n) => update(format!("미리보기와 일치하는 {n}개 세트를 격리했습니다.")),
                    Err(e) => update(format!("보관 중단: {e}")),
                }
            }
        }
        Ok(())
    }
}
impl Runtime {
    pub fn new(root: PathBuf) -> Result<Self> {
        let queue: Queue = Arc::new(Mutex::new(VecDeque::new()));
        let busy = Arc::new(AtomicBool::new(false));
        let cancel = Arc::new(AtomicBool::new(false));
        let stop = Arc::new(AtomicBool::new(false));
        let status = Arc::new(Mutex::new(Status::default()));
        let notifier: Arc<Mutex<Option<Notifier>>> = Arc::new(Mutex::new(None));
        let worker = Worker {
            root: root.clone(),
            cancel: cancel.clone(),
            state: status.clone(),
            notifier: notifier.clone(),
        };
        let gate = Gate {
            held: Arc::new(Mutex::new(false)),
            busy: busy.clone(),
            queue: queue.clone(),
        };
        let held = gate.held.clone();
        let (q, b, s) = (queue.clone(), busy.clone(), stop.clone());
        let handle = thread::spawn(move || {
            let state = worker.state.clone();
            let store = match Store::open(&root) {
                Ok(store) => store,
                Err(e) => {
                    if let Ok(mut p) = state.lock() {
                        p.message = format!("실행기 중지: {e}");
                        p.faulted = true;
                        p.completed += 1;
                    }
                    return;
                }
            };
            let mut broken = HashMap::new();
            while !s.load(Ordering::Relaxed) {
                let gate = held.lock().unwrap_or_else(|e| e.into_inner());
                let queued = if *gate {
                    drop(gate);
                    thread::sleep(Duration::from_millis(200));
                    continue;
                } else {
                    q.lock().ok().and_then(|mut q| q.pop_front())
                };
                let command = match queued {
                    Some(command) => Some(command),
                    None => match due_task(&store, &mut broken, &state) {
                        Ok(task) => task.map(Command::Backup),
                        Err(e) => {
                            set_message(&state, format!("예약 확인 오류(다음 주기에 재시도): {e}"));
                            None
                        }
                    },
                };
                let Some(command) = command else {
                    drop(gate);
                    thread::sleep(Duration::from_millis(500));
                    continue;
                };
                worker.cancel.store(false, Ordering::SeqCst);
                b.store(true, Ordering::SeqCst);
                drop(gate);
                if let Ok(mut p) = state.lock() {
                    p.current = match &command {
                        Command::Backup(t) => Some(t.name.clone()),
                        Command::Restore(..) => Some("복원".into()),
                        Command::Retention(t, _) => Some(format!("{} 보관 정리", t.name)),
                    };
                    p.queued = q.lock().map(|q| q.len()).unwrap_or(0);
                }
                if let Err(e) = worker.execute(&store, command) {
                    set_message(&state, format!("실행 기록 저장 실패: {e}"));
                }
                b.store(false, Ordering::SeqCst);
                if let Ok(mut p) = state.lock() {
                    p.completed += 1;
                    p.current = None;
                    p.queued = q.lock().map(|q| q.len()).unwrap_or(0);
                }
            }
            b.store(false, Ordering::SeqCst);
        });
        Ok(Self {
            queue,
            busy,
            cancel,
            stop,
            status,
            notifier,
            gate,
            thread: Some(handle),
        })
    }
    pub fn gate(&self) -> Gate {
        self.gate.clone()
    }
    pub fn snapshot(&self) -> Status {
        self.status.lock().map(|s| s.clone()).unwrap_or(Status {
            faulted: true,
            message: "실행기 상태 잠금 오류".into(),
            ..Default::default()
        })
    }
    pub fn set_notifier(&self, notify: Notifier) {
        if let Ok(mut n) = self.notifier.lock() {
            *n = Some(notify);
        }
    }
    pub fn is_busy(&self) -> bool {
        self.busy.load(Ordering::SeqCst)
    }
    /// Queued commands, not counting the running one.
    pub fn queued(&self) -> usize {
        self.queue.lock().map(|q| q.len()).unwrap_or(0)
    }
    fn submit(&self, command: Command) -> Result<()> {
        if self.snapshot().faulted {
            bail!("실행기를 다시 시작해야 합니다.")
        }
        let mut q = self
            .queue
            .lock()
            .map_err(|_| anyhow::anyhow!("실행 대기열 잠금 오류"))?;
        if let Command::Backup(t) = &command {
            if q.iter()
                .any(|c| matches!(c, Command::Backup(x) if x.id == t.id && x.kind == t.kind))
            {
                bail!("{}은(는) 이미 실행 대기 중입니다.", t.name)
            }
        }
        if q.len() >= 100 {
            bail!("실행 대기열이 가득 찼습니다.")
        }
        q.push_back(command);
        if let Ok(mut p) = self.status.lock() {
            p.queued = q.len();
        }
        Ok(())
    }
    pub fn backup(&self, t: Task) -> Result<()> {
        self.submit(Command::Backup(t))
    }
    pub fn restore(&self, id: String, target: PathBuf) -> Result<()> {
        self.submit(Command::Restore(id, target))
    }
    pub fn retention(&self, t: Task, ids: Vec<String>) -> Result<()> {
        self.submit(Command::Retention(t, ids))
    }
    /// Cancels the running command. Queued commands stay queued.
    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::SeqCst);
    }
    /// Removes every waiting command; returns how many were dropped.
    pub fn clear_queue(&self) -> usize {
        let n = self
            .queue
            .lock()
            .map(|mut q| {
                let n = q.len();
                q.clear();
                n
            })
            .unwrap_or(0);
        if let Ok(mut p) = self.status.lock() {
            p.queued = 0;
        }
        n
    }
    pub fn shutdown(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        self.clear_queue();
        self.cancel();
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}
impl Drop for Runtime {
    fn drop(&mut self) {
        self.shutdown();
    }
}

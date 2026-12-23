#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
use eframe::egui;
use everybackup_native::{
    model::*,
    naming,
    store::{RunQuery, Store},
    update,
};
use serde_json::{json, Value};
use std::{collections::HashMap, path::PathBuf, time::Duration};
#[cfg(feature = "ui-audit")]
mod audit;
mod dashboard;
mod design;
mod desktop;
mod editor;
mod pages;
mod shell;
mod ui;
mod updates;
use std::sync::atomic::Ordering;

struct App {
    _instance: std::fs::File,
    store: Store,
    tasks: Vec<Task>,
    runs: Vec<Run>,
    editor: Task,
    sources: String,
    excludes: String,
    settings: Settings,
    page: usize,
    message: String,
    runtime: everybackup_native::runtime::Runtime,
    seen_completed: u64,
    seen_message: String,
    restore_folder: String,
    closing: bool,
    faulted: bool,
    query: String,
    entries: Vec<String>,
    smoke_frames: u32,
    #[cfg(windows)]
    desktop: Option<desktop::Desktop>,
    logo: Option<egui::TextureHandle>,
    hide_when_ready: bool,
    controls: desktop::Controls,
    first_frame: bool,
    history_page: usize,
    history_total: usize,
    restore_page: usize,
    restore_total: usize,
    restore_points: Vec<Run>,
    date_from: String,
    date_to: String,
    retention_plan: Option<(Task, Vec<Run>)>,
    delete_pending: Option<String>,
    editor_tab: usize,
    /// Next run per task and latest run per task, refreshed on runtime changes only
    /// (not queried every frame).
    due: HashMap<String, Option<String>>,
    last: HashMap<String, Run>,
    /// New archive password typed in the editor; stored only as a DPAPI blob on save.
    password: String,
    password_confirm: String,
    skip_dates: String,
    content_check: String,
    seen_current: Option<String>,
    /// Run history page (page 6) with its own filters.
    history_rows: Vec<Run>,
    history_query: RunQuery,
    history_view_page: usize,
    history_view_total: usize,
    selected_run: Option<String>,
    /// Restore page: task filter and the selected restore point.
    restore_task: String,
    selected_restore: Option<Run>,
    restore_detail: String,
    /// Retention page: the task being reviewed.
    retention_task: String,
    retention_rows: Vec<Run>,
    retention_page: usize,
    retention_total: usize,
    /// Editor snapshot at open time, for unsaved-change detection.
    editor_original: String,
    pending_page: Option<usize>,
    /// (ok, warnings, problems) in the last 24 hours.
    outcomes: (u64, u64, u64),
    /// "Add exclusion" row in the editor.
    exclude_input: String,
    exclude_folder: bool,
    updater: update::Updater,
    /// Unsaved editor changes, read by the updater thread.
    dirty: std::sync::Arc<std::sync::atomic::AtomicBool>,
    update_dismissed: String,
    #[cfg(feature = "ui-audit")]
    audit: Option<audit::Audit>,
}
impl App {
    fn new(store: Store) -> anyhow::Result<Self> {
        let mut lock = std::fs::OpenOptions::new();
        lock.write(true).create(true);
        #[cfg(windows)]
        {
            use std::os::windows::fs::OpenOptionsExt;
            lock.share_mode(0);
        }
        let instance = lock.open(store.root.join("native-instance.lock"))?;
        let tasks = store.tasks()?;
        for r in &mut store.interrupted_runs()? {
            if r.status == "running" {
                r.status = "interrupted".into();
                r.message = "이전 실행 중단 · 기준점에 포함하지 않습니다.".into();
                store.save_run(r)?;
            }
        }
        let (runs, history_total) = store.run_page(&Default::default(), 0)?;
        let settings = store.settings()?;
        Ok(Self {
            _instance: instance,
            tasks,
            runs,
            editor: Task::default(),
            sources: String::new(),
            excludes: String::new(),
            settings,
            page: 0,
            message: String::new(),
            runtime: everybackup_native::runtime::Runtime::new(store.root.clone())?,
            seen_completed: 0,
            seen_message: String::new(),
            restore_folder: String::new(),
            closing: false,
            faulted: false,
            query: String::new(),
            entries: vec![],
            smoke_frames: 0,
            #[cfg(windows)]
            desktop: None,
            logo: None,
            hide_when_ready: false,
            controls: desktop::Controls::default(),
            first_frame: true,
            history_page: 0,
            history_total,
            restore_page: 0,
            restore_total: 0,
            restore_points: vec![],
            date_from: String::new(),
            date_to: String::new(),
            retention_plan: None,
            delete_pending: None,
            editor_tab: 0,
            due: HashMap::new(),
            last: HashMap::new(),
            password: String::new(),
            password_confirm: String::new(),
            skip_dates: String::new(),
            content_check: content_check_default().join("\n"),
            seen_current: None,
            history_rows: vec![],
            history_query: RunQuery::default(),
            history_view_page: 0,
            history_view_total: 0,
            selected_run: None,
            restore_task: String::new(),
            selected_restore: None,
            restore_detail: String::new(),
            retention_task: String::new(),
            retention_rows: vec![],
            retention_page: 0,
            retention_total: 0,
            editor_original: String::new(),
            pending_page: None,
            outcomes: (0, 0, 0),
            exclude_input: String::new(),
            exclude_folder: false,
            updater: Default::default(),
            dirty: Default::default(),
            update_dismissed: String::new(),
            #[cfg(feature = "ui-audit")]
            audit: audit::Audit::new(&store.root),
            store,
        })
        .map(|mut app| {
            app.refresh_summary();
            app.refresh_history();
            app.refresh_retention();
            app.editor_original = app.editor_snapshot();
            app
        })
    }
    fn refresh_summary(&mut self) {
        self.due = self
            .tasks
            .iter()
            .map(|t| (t.id.clone(), self.store.due(&t.id).ok().flatten()))
            .collect();
        match self.store.last_runs() {
            Ok(v) => self.last = v,
            Err(e) => self.message = e.to_string(),
        }
        let since = (chrono::Utc::now() - chrono::Duration::hours(24)).to_rfc3339();
        if let Ok(v) = self.store.outcome_counts(&since) {
            self.outcomes = v;
        }
    }
    fn refresh_history(&mut self) {
        match self
            .store
            .run_page(&self.history_query, self.history_view_page)
        {
            Ok((rows, n)) => {
                self.history_rows = rows;
                self.history_view_total = n;
            }
            Err(e) => {
                self.history_rows.clear();
                self.history_view_total = 0;
                self.message = format!("실행 기록 검색: {e}");
            }
        }
    }
    /// Everything that the editor can change, to detect unsaved edits.
    fn editor_snapshot(&self) -> String {
        serde_json::to_string(&json!([
            self.editor,
            self.sources,
            self.excludes,
            self.skip_dates,
            self.content_check,
            self.password.is_empty() && self.password_confirm.is_empty()
        ]))
        .unwrap_or_default()
    }
    fn editor_dirty(&self) -> bool {
        self.page == 1 && self.editor_snapshot() != self.editor_original
    }
    /// Navigates, asking first when the editor has unsaved changes.
    fn go(&mut self, page: usize) {
        if page != 1 && self.editor_dirty() {
            self.pending_page = Some(page);
        } else {
            self.page = page;
        }
    }
    fn open_history(&mut self, task_id: &str, status: &str) {
        self.history_query = RunQuery {
            task_id: task_id.into(),
            status: status.into(),
            ..Default::default()
        };
        self.history_view_page = 0;
        self.selected_run = None;
        self.refresh_history();
        self.go(6);
    }
    fn open_restore(&mut self, task_id: &str) {
        self.restore_task = task_id.into();
        self.query.clear();
        self.date_from.clear();
        self.date_to.clear();
        self.restore_page = 0;
        self.selected_restore = None;
        self.refresh_restore();
        self.go(2);
    }
    fn open_retention(&mut self, task_id: &str) {
        self.retention_task = task_id.into();
        self.retention_plan = None;
        self.retention_page = 0;
        self.refresh_retention();
        self.go(5);
    }
    fn refresh_retention(&mut self) {
        if self.retention_task.is_empty() {
            if let Some(t) = self.tasks.iter().find(|t| t.kind != "dummy") {
                self.retention_task = t.id.clone();
            }
        }
        let q = RunQuery {
            task_id: self.retention_task.clone(),
            restore_only: true,
            ..Default::default()
        };
        match self.store.run_page(&q, self.retention_page) {
            Ok((rows, n)) => {
                self.retention_rows = rows;
                self.retention_total = n;
            }
            Err(e) => self.message = e.to_string(),
        }
    }
    fn task_name(&self, id: &str) -> String {
        self.tasks
            .iter()
            .find(|t| t.id == id)
            .map(|t| t.name.clone())
            .unwrap_or_else(|| "삭제된 작업".into())
    }
    fn refresh(&mut self) {
        match self.store.tasks() {
            Ok(v) => self.tasks = v,
            Err(e) => self.message = e.to_string(),
        }
        match self.store.run_page(&Default::default(), self.history_page) {
            Ok((v, n)) => {
                self.runs = v;
                self.history_total = n;
            }
            Err(e) => self.message = e.to_string(),
        }
        self.refresh_restore();
        self.refresh_summary();
        self.refresh_history();
        self.refresh_retention();
        self.retention_plan = None;
    }
    fn edit(&mut self, t: Task) {
        self.sources = t.sources.join("\n");
        self.excludes = t.excludes.join("\n");
        self.skip_dates = t.schedule["skipDates"]
            .as_array()
            .map(|a| {
                a.iter()
                    .filter_map(|v| v.as_str())
                    .collect::<Vec<_>>()
                    .join("\n")
            })
            .unwrap_or_default();
        self.password.clear();
        self.password_confirm.clear();
        self.content_check = t.content_check.join("\n");
        self.exclude_input.clear();
        self.editor = t;
        self.page = 1;
        self.editor_tab = 0;
        self.editor_original = self.editor_snapshot();
    }
    fn start(&mut self, t: Task) {
        if let Err(e) = self.runtime.backup(t) {
            self.message = e.to_string();
        }
    }
    fn restore(&mut self, id: String) {
        if let Err(e) = self
            .runtime
            .restore(id, PathBuf::from(&self.restore_folder))
        {
            self.message = e.to_string();
        }
    }
}
impl Drop for App {
    fn drop(&mut self) {
        self.updater.stop();
        self.runtime.shutdown();
    }
}
fn text(ui: &mut egui::Ui, label: &str, value: &mut String) {
    design::field(ui, label, value, "");
}
fn option(ui: &mut egui::Ui, label: &str, value: &mut String, options: &[(&str, &str)]) {
    ui.label(egui::RichText::new(label).size(14.).strong());
    egui::ComboBox::from_id_salt(label)
        .width(240.)
        .selected_text(
            options
                .iter()
                .find(|(k, _)| *k == value)
                .map(|(_, v)| *v)
                .unwrap_or(value),
        )
        .show_ui(ui, |ui| {
            for (k, v) in options {
                ui.selectable_value(value, k.to_string(), *v);
            }
        });
}
fn valtext(ui: &mut egui::Ui, label: &str, v: &mut Value, key: &str) {
    let mut s = v[key].as_str().unwrap_or("").to_owned();
    text(ui, label, &mut s);
    v[key] = json!(s);
}
impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        #[cfg(feature = "ui-audit")]
        if let Some(audit) = &mut self.audit {
            match audit.begin(ctx, &mut self.page, &mut self.editor_tab) {
                Ok(true) => self.closing = true,
                Ok(false) => {}
                Err(e) => {
                    self.message = format!("UI 검사 실패: {e}");
                    self.closing = true;
                }
            }
        }
        ctx.request_repaint_after(Duration::from_millis(if self.runtime.is_busy() {
            100
        } else {
            500
        }));
        if self.controls.cancel.swap(false, Ordering::SeqCst) {
            self.runtime.cancel();
        }
        if self.controls.quit.load(Ordering::SeqCst) {
            self.closing = true;
            self.runtime.clear_queue();
            self.runtime.cancel();
        }
        if self.first_frame {
            self.first_frame = false;
            self.refresh_restore();
            if !std::env::args().any(|a| a == "--ui-audit") {
                if let Some(monitor) = ctx.input(|i| i.viewport().monitor_size) {
                    let size = egui::vec2(
                        1120_f32.min((monitor.x - 40.).max(320.)),
                        780_f32.min((monitor.y - 96.).max(260.)),
                    );
                    ctx.send_viewport_cmd(egui::ViewportCommand::MinInnerSize(egui::vec2(
                        600_f32.min(size.x),
                        360_f32.min(size.y),
                    )));
                    ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(size));
                }
            }
            #[cfg(windows)]
            if (self.settings.start_minimized || std::env::args().any(|a| a == update::TRAY_FLAG))
                && self.desktop.is_some()
                && !std::env::args().any(|a| a == "--smoke" || a == "--ui-audit")
            {
                self.hide_when_ready = true;
            }
        }
        // Without a tray icon there would be no way to open the hidden window again.
        if self.hide_when_ready {
            if self.controls.tray.load(Ordering::SeqCst) {
                self.hide_when_ready = false;
                self.controls.hidden.store(true, Ordering::SeqCst);
                ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
            } else if ctx.input(|i| i.pointer.any_pressed()) {
                self.hide_when_ready = false;
            }
        }
        // Keyboard shortcuts: Ctrl+S save (editor), Ctrl+N new task, F5 refresh.
        let (save, new, reload) = ctx.input(|i| {
            (
                i.modifiers.command && i.key_pressed(egui::Key::S),
                i.modifiers.command && i.key_pressed(egui::Key::N),
                i.key_pressed(egui::Key::F5),
            )
        });
        if save && self.page == 1 {
            self.save_from_editor();
        }
        if new && self.page != 1 {
            self.edit(Task::default());
        }
        if reload {
            self.refresh();
        }
        self.dirty.store(self.editor_dirty(), Ordering::SeqCst);
        let status = self.runtime.snapshot();
        if status.completed != self.seen_completed {
            self.seen_completed = status.completed;
            self.refresh();
        } else if status.current != self.seen_current {
            self.refresh_summary();
        }
        self.seen_current = status.current.clone();
        if status.message != self.seen_message {
            self.seen_message = status.message.clone();
            self.message = status.message;
        }
        self.faulted = status.faulted;
        if std::env::args().any(|a| a == "--smoke") {
            self.smoke_frames += 1;
            self.page = ((self.smoke_frames / 5) % 7) as usize;
            #[cfg(windows)]
            if self.smoke_frames == 10 {
                if let Some(d) = &self.desktop {
                    d.smoke_show();
                }
            }
            if self.smoke_frames == 40 {
                let report = json!({"version":env!("CARGO_PKG_VERSION"),"frames":40,"runtime":"Rust eframe / background controller","profile":self.store.root,"trayOpenCommands":self.controls.opens.load(Ordering::SeqCst),"trayIcon":self.controls.tray.load(Ordering::SeqCst),"trayHideCommands":self.controls.hides.load(Ordering::SeqCst)});
                let _ = std::fs::write(
                    self.store.root.join("gui-smoke.json"),
                    serde_json::to_vec_pretty(&report).unwrap(),
                );
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        }
        if ctx.input(|i| i.viewport().close_requested())
            && !self.closing
            && !std::env::args().any(|a| a == "--smoke")
        {
            #[cfg(windows)]
            if self.settings.close_to_tray && self.controls.tray.load(Ordering::SeqCst) {
                self.controls.hidden.store(true, Ordering::SeqCst);
                ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
                ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
            } else if self.runtime.is_busy() {
                ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
                self.closing = true;
                self.runtime.clear_queue();
                self.runtime.cancel();
            }
        }
        if self.closing && !self.runtime.is_busy() {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
        self.shell(ctx);
        #[cfg(feature = "ui-audit")]
        if let Some(audit) = &mut self.audit {
            audit.end(ctx);
        }
    }
}
fn save_startup(enabled: bool) -> anyhow::Result<()> {
    #[cfg(windows)]
    {
        use winreg::{enums::*, RegKey};
        let key = RegKey::predef(HKEY_CURRENT_USER)
            .create_subkey(r"Software\Microsoft\Windows\CurrentVersion\Run")?
            .0;
        if enabled {
            let path = std::env::current_exe()?;
            key.set_value("EveryBackupRust", &format!("\"{}\"", path.display()))?;
        } else {
            match key.delete_value("EveryBackupRust") {
                Ok(()) => {}
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                Err(e) => return Err(e.into()),
            }
        }
    }
    Ok(())
}
fn run() -> anyhow::Result<()> {
    let data = std::env::var_os("EVERYBACKUP_DATA_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(std::env::var_os("APPDATA").unwrap_or_default())
                .join("EveryBackupRust")
                .join("data")
        });
    if std::env::args().any(|a| a == "--smoke" || a == "--ui-audit")
        && !data.components().any(|p| p.as_os_str() == ".test-data")
    {
        anyhow::bail!("GUI 검사는 .test-data 프로필에서만 실행할 수 있습니다.")
    }
    let mut app = match App::new(Store::open(&data)?) {
        Ok(app) => app,
        Err(e) => {
            #[cfg(windows)]
            if desktop::bring_existing(&data) {
                return Ok(());
            }
            return Err(e);
        }
    };
    let desktop_data = data.clone();
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            // Empty: keeps eframe's own logo off; desktop.rs sets the embedded icon.
            .with_icon(egui::IconData::default())
            .with_inner_size([1120., 780.])
            .with_min_inner_size([600., 360.])
            .with_clamp_size_to_monitor_size(true),
        ..Default::default()
    };
    eframe::run_native(
        "에브리백업 Rust",
        options,
        Box::new(move |cc| {
            let mut fonts = egui::FontDefinitions::default();
            if let Ok(bytes) = std::fs::read(r"C:\Windows\Fonts\malgun.ttf") {
                fonts
                    .font_data
                    .insert("korean".into(), egui::FontData::from_owned(bytes).into());
                fonts
                    .families
                    .get_mut(&egui::FontFamily::Proportional)
                    .unwrap()
                    .insert(0, "korean".into());
            }
            let mut display = fonts.families[&egui::FontFamily::Proportional].clone();
            if let Ok(bytes) = std::fs::read(r"C:\Windows\Fonts\malgunbd.ttf") {
                fonts.font_data.insert(
                    "korean-bold".into(),
                    egui::FontData::from_owned(bytes).into(),
                );
                display.insert(0, "korean-bold".into());
            }
            fonts
                .families
                .insert(egui::FontFamily::Name("display".into()), display);
            cc.egui_ctx.set_fonts(fonts);
            design::configure(&cc.egui_ctx);
            #[cfg(windows)]
            match desktop::Desktop::new(cc.egui_ctx.clone(), &desktop_data, {
                use raw_window_handle::{HasWindowHandle, RawWindowHandle};
                cc.window_handle()
                    .ok()
                    .and_then(|h| match h.as_raw() {
                        RawWindowHandle::Win32(w) => Some(w.hwnd.get() as usize),
                        _ => None,
                    })
                    .unwrap_or(0)
            }) {
                Ok(d) => {
                    app.runtime.set_notifier(d.notifier());
                    app.controls = d.controls.clone();
                    app.desktop = Some(d);
                }
                Err(e) => {
                    app.message = format!("트레이 비활성: {e}. 창을 닫으면 예약도 종료됩니다.")
                }
            }
            app.start_updater(&cc.egui_ctx);
            Ok(Box::new(app))
        }),
    )
    .map_err(|e| anyhow::anyhow!("화면 시작 실패: {e}"))
}
fn main() {
    let args: Vec<_> = std::env::args_os().collect();
    if args.len() == 3 && args[1] == update::HELPER_FLAG {
        // The result is shown by the app that the helper starts again.
        let ok = update::apply(std::path::Path::new(&args[2])).is_ok_and(|o| o.ok);
        std::process::exit(if ok { 0 } else { 1 });
    }
    if let Err(e) = run() {
        #[cfg(windows)]
        unsafe {
            use windows_sys::Win32::UI::WindowsAndMessaging::*;
            let message: Vec<u16> = format!("에브리백업을 시작할 수 없습니다.\n{e:#}")
                .encode_utf16()
                .chain(Some(0))
                .collect();
            let title: Vec<u16> = "에브리백업 시작 오류"
                .encode_utf16()
                .chain(Some(0))
                .collect();
            if !std::env::args().any(|a| a == "--smoke") {
                MessageBoxW(
                    std::ptr::null_mut(),
                    message.as_ptr(),
                    title.as_ptr(),
                    MB_OK | MB_ICONERROR,
                );
            }
        }
        eprintln!("{e:#}");
        std::process::exit(1);
    }
}

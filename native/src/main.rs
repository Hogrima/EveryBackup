#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
use eframe::egui;
use everybackup_native::{model::*, naming, store::Store};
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
            #[cfg(feature = "ui-audit")]
            audit: audit::Audit::new(&store.root),
            store,
        })
        .map(|mut app| {
            app.refresh_summary();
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
        self.editor = t;
        self.page = 1;
        self.editor_tab = 0;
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
            if self.settings.start_minimized
                && self.desktop.is_some()
                && !std::env::args().any(|a| a == "--smoke" || a == "--ui-audit")
            {
                ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
            }
        }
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
            self.page = ((self.smoke_frames / 5) % 6) as usize;
            #[cfg(windows)]
            if self.smoke_frames == 10 {
                if let Some(d) = &self.desktop {
                    d.smoke_show();
                }
            }
            if self.smoke_frames == 40 {
                let report = json!({"version":"2.0.0-dev","frames":40,"runtime":"Rust eframe / background controller","profile":self.store.root,"trayOpenCommands":self.controls.opens.load(Ordering::SeqCst),"trayHideCommands":self.controls.hides.load(Ordering::SeqCst)});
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
            if self.settings.close_to_tray && self.desktop.is_some() {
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
            Ok(Box::new(app))
        }),
    )
    .map_err(|e| anyhow::anyhow!("화면 시작 실패: {e}"))
}
fn main() {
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

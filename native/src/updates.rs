//! Update banner and settings card. The work itself is in the library's `update` module.
use super::*;
use design::*;
use update::{Phase, State};
impl App {
    pub(super) fn start_updater(&mut self, ctx: &egui::Context) {
        if std::env::args().any(|a| a == "--smoke" || a == "--ui-audit") {
            #[cfg(feature = "ui-audit")]
            {
                self.updater.preview("9.9.9");
                self.excludes = "C:\\업무자료\\임시보관\\아주 긴 폴더 이름으로 줄임 표시를 확인하는 경로\nnode_modules\\\n*.tmp".into();
            }
            return;
        }
        let previous = update::take_outcome(&self.store.root);
        if let Some(o) = &previous {
            self.message = o.message.clone();
        }
        #[cfg(windows)]
        {
            let gate = self.runtime.gate();
            let back = gate.clone();
            let (quit, ctx) = (self.controls.quit.clone(), ctx.clone());
            let close = self.desktop.as_ref().map(|d| d.closer());
            let notify: everybackup_native::runtime::Notifier = match &self.desktop {
                Some(d) => d.notifier(),
                None => std::sync::Arc::new(|_, _, _| {}),
            };
            if let Some(o) = &previous {
                notify("에브리백업 업데이트", &o.message, o.ok);
            }
            let Ok(exe) = std::env::current_exe() else {
                return;
            };
            self.updater.start(
                self.store.root.clone(),
                update::Host {
                    current: env!("CARGO_PKG_VERSION").into(),
                    exe,
                    fetch: update::https(),
                    hold: std::sync::Arc::new(move || gate.hold()),
                    release: std::sync::Arc::new(move || back.release()),
                    exit: std::sync::Arc::new(move || {
                        quit.store(true, Ordering::SeqCst);
                        if let Some(close) = &close {
                            close();
                        }
                        ctx.request_repaint();
                    }),
                    hidden: self.controls.hidden.clone(),
                    dirty: self.dirty.clone(),
                    notify,
                },
                previous.as_ref(),
            );
        }
        #[cfg(not(windows))]
        let _ = ctx;
    }
    fn installed(&self) -> bool {
        cfg!(feature = "ui-audit")
            || std::env::current_exe().is_ok_and(|e| update::install_dir(&e).is_some())
    }
    /// Button for the current state; the same in the banner and in the settings.
    fn update_action(&mut self, ui: &mut egui::Ui, s: &State) {
        let Some(r) = &s.release else { return };
        match s.phase {
            Phase::Available | Phase::Failed | Phase::Ready if self.installed() => {
                let label = if s.phase == Phase::Ready {
                    "지금 다시 시작해 업데이트"
                } else {
                    "지금 업데이트"
                };
                if ui
                    .add(primary(label))
                    .on_hover_text("내려받아 확인한 뒤 앱을 다시 시작합니다. 백업 중이면 끝난 다음 설치합니다.")
                    .clicked()
                {
                    self.updater.install_now();
                }
            }
            Phase::Downloading => {
                ui.spinner();
                ui.label(format!("내려받는 중 {}%", s.percent));
            }
            Phase::Installing => {
                ui.spinner();
                ui.label("설치를 위해 다시 시작합니다");
            }
            _ => {}
        }
        if ui.add(secondary("변경 내용")).clicked() {
            #[cfg(windows)]
            desktop::open_page(&r.page);
        }
    }
    /// Shown above the task list while a newer version exists.
    pub(super) fn update_banner(&mut self, ui: &mut egui::Ui) {
        let s = self.updater.state();
        let Some(r) = &s.release else { return };
        if self.update_dismissed == r.version && s.phase == Phase::Available {
            return;
        }
        card(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                badge(ui, "새 버전", ACCENT);
                ui.label(
                    egui::RichText::new(format!(
                        "에브리백업 {} 사용 가능 (현재 {})",
                        r.version,
                        env!("CARGO_PKG_VERSION")
                    ))
                    .strong(),
                );
                if !self.installed() {
                    ui.label(
                        egui::RichText::new("설치형이 아니어서 직접 받아야 합니다.")
                            .size(12.)
                            .color(MUTED),
                    );
                }
            });
            if s.phase == Phase::Failed {
                ui.colored_label(egui::Color32::from_rgb(189, 71, 80), &s.message);
            }
            ui.horizontal_wrapped(|ui| {
                self.update_action(ui, &s);
                if s.phase == Phase::Available && ui.add(secondary("나중에")).clicked() {
                    self.update_dismissed = r.version.clone();
                }
            });
        });
        ui.add_space(7.);
    }
    pub(super) fn update_settings(&mut self, ui: &mut egui::Ui) {
        let s = self.updater.state();
        card(ui, |ui| {
            heading(
                ui,
                "업데이트",
                "GitHub에 올라온 새 버전을 확인합니다. 작업 설정이나 파일 정보는 보내지 않습니다.",
            );
            let text = match (s.phase, &s.release) {
                (Phase::Checking, _) => "새 버전을 확인하는 중입니다.".into(),
                (_, Some(r)) => format!("새 버전 {}이(가) 있습니다.", r.version),
                (Phase::UpToDate, _) => "최신 버전입니다.".into(),
                (Phase::Failed, _) => s.message.clone(),
                _ => "아직 확인하지 않았습니다.".into(),
            };
            ui.label(
                egui::RichText::new(format!("현재 버전 {} · {text}", env!("CARGO_PKG_VERSION")))
                    .strong(),
            );
            if let Some(at) = s.checked_at {
                ui.label(
                    egui::RichText::new(format!("마지막 확인 {}", at.format("%Y-%m-%d %H:%M")))
                        .size(12.)
                        .color(MUTED),
                );
            }
            if s.release.is_some() && !s.message.is_empty() {
                ui.colored_label(egui::Color32::from_rgb(189, 71, 80), &s.message);
            }
            ui.horizontal_wrapped(|ui| {
                let free = !matches!(
                    s.phase,
                    Phase::Checking | Phase::Downloading | Phase::Ready | Phase::Installing
                );
                if ui.add_enabled(free, secondary("업데이트 확인")).clicked() {
                    self.updater.check_now();
                }
                self.update_action(ui, &s);
            });
            ui.add_space(6.);
            setting(
                ui,
                "새 버전 알림",
                "하루에 한 번 새 버전을 확인하고 있으면 Windows 알림으로 알려줍니다.",
                &mut self.settings.update_check,
            );
            ui.separator();
            setting(
                ui,
                "자동 업데이트",
                "새 버전을 자동으로 설치합니다. 창이 트레이로 숨겨져 있고 실행 중인 백업이 없을 때만 다시 시작합니다.",
                &mut self.settings.auto_update,
            );
            if !self.installed() {
                ui.label(
                    egui::RichText::new("지금 실행한 파일은 설치형이 아니어서 앱 안에서 업데이트할 수 없습니다. 새 버전 확인과 알림만 동작합니다.")
                        .size(12.)
                        .color(MUTED),
                );
            }
        });
    }
}

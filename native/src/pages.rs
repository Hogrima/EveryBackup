use super::*;
use design::*;
fn local(s: &str) -> String {
    chrono::DateTime::parse_from_rfc3339(s)
        .map(|v| {
            v.with_timezone(&chrono::Local)
                .format("%Y.%m.%d  %H:%M:%S")
                .to_string()
        })
        .unwrap_or_else(|_| s.into())
}
impl App {
    pub(super) fn page_restore(&mut self, ui: &mut egui::Ui) {
        card(ui, |ui| {
            heading(
                ui,
                "복원 지점 찾기",
                "성공한 백업과 격리 보관된 백업을 검색할 수 있습니다.",
            );
            field(ui, "작업명", &mut self.query, "백업 작업 이름으로 검색");
            ui.columns(2, |cols| {
                field(
                    &mut cols[0],
                    "시작 날짜",
                    &mut self.date_from,
                    "YYYY-MM-DD · 비우면 전체",
                );
                field(
                    &mut cols[1],
                    "종료 날짜",
                    &mut self.date_to,
                    "YYYY-MM-DD · 비우면 전체",
                );
            });
            ui.horizontal(|ui| {
                if ui.add(primary("복원 지점 검색")).clicked() {
                    self.restore_page = 0;
                    self.refresh_restore();
                }
                if ui.add(crate::design::secondary("전체 보기")).clicked() {
                    self.query.clear();
                    self.date_from.clear();
                    self.date_to.clear();
                    self.restore_page = 0;
                    self.refresh_restore();
                }
            });
        });
        ui.add_space(8.);
        card(ui, |ui| {
            heading(
                ui,
                "복원할 위치",
                "원본과 겹치지 않는 새 폴더 또는 비어 있는 폴더가 필요합니다.",
            );
            field(
                ui,
                "대상 폴더",
                &mut self.restore_folder,
                "예: D:\\복원\\문서_확인",
            );
            ui.horizontal(|ui| {
                if ui.add(crate::design::secondary("폴더 찾아보기")).clicked() {
                    if let Some(p) = rfd::FileDialog::new().pick_folder() {
                        self.restore_folder = p.to_string_lossy().into();
                    }
                }
                if ui
                    .add(crate::design::secondary("새 복원 폴더 제안"))
                    .clicked()
                {
                    if let Some(p) = rfd::FileDialog::new().pick_folder() {
                        self.restore_folder = p
                            .join(format!(
                                "에브리백업_복원_{}",
                                chrono::Local::now().format("%Y%m%d_%H%M%S")
                            ))
                            .to_string_lossy()
                            .into();
                    }
                }
            });
        });
        ui.add_space(8.);
        let mut selected = None;
        card(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new("복원 가능한 백업").size(18.).strong());
                badge(ui, &format!("{}개", self.restore_total), ACCENT);
            });
            if self.restore_points.is_empty() {
                ui.add_space(16.);
                ui.label(
                    egui::RichText::new(
                        "검색된 복원 지점이 없습니다. 백업 실행 후 여기서 확인할 수 있어요.",
                    )
                    .color(MUTED),
                );
                ui.add_space(16.);
            }
            for r in &self.restore_points {
                ui.push_id(&r.id, |ui| {
                    ui.separator();
                    ui.horizontal(|ui| {
                        icon_box(ui, Icon::Restore, ACCENT, 42.);
                        ui.allocate_ui_with_layout(
                            egui::vec2((ui.available_width() - 160.).max(0.), 0.),
                            egui::Layout::top_down(egui::Align::Min),
                            |ui| {
                                ui.label(egui::RichText::new(&r.task_name).size(16.).strong());
                                ui.label(
                                    egui::RichText::new(format!(
                                        "{} · {}",
                                        local(&r.started_at),
                                        kind(&r.effective_type)
                                    ))
                                    .size(12.)
                                    .color(MUTED),
                                );
                            },
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui
                                .add_enabled(
                                    !self.runtime.is_busy()
                                        && !self.faulted
                                        && !self.restore_folder.is_empty(),
                                    primary("이 시점 복원"),
                                )
                                .clicked()
                            {
                                selected = Some(r.id.clone());
                            }
                            if r.storage_state.as_deref() == Some("quarantined") {
                                badge(ui, "격리 보관", MUTED);
                            }
                        });
                    });
                });
            }
            if self.restore_total > 50 {
                if crate::ui::pager(ui, &mut self.restore_page, self.restore_total) {
                    self.refresh_restore();
                }
            }
        });
        if let Some(id) = selected {
            self.restore(id);
        }
    }
    pub(super) fn page_settings(&mut self, ui: &mut egui::Ui) {
        ui.add_enabled_ui(!self.runtime.is_busy(),|ui|{
            card(ui,|ui|{
                heading(ui,"시작 및 백그라운드","매번 앱을 열지 않아도 백업을 이어갈 수 있게 설정하세요.");
                setting(ui,"로그인 시 자동 실행","Windows에 로그인하면 에브리백업을 시작합니다.",&mut self.settings.launch_at_login);ui.separator();
                setting(ui,"시작할 때 트레이로 숨기기","화면을 띄우지 않고 알림 영역에서 실행합니다.",&mut self.settings.start_minimized);ui.separator();
                setting(ui,"창을 닫아도 계속 실행","X 버튼을 누르면 트레이로 숨기고 예약을 유지합니다.",&mut self.settings.close_to_tray);ui.separator();
                setting(ui,"작업 결과 알림","백업과 복원 결과를 Windows 알림으로 알려줍니다.",&mut self.settings.notifications);
                if ui.add(crate::design::secondary("자동 실행 실제 등록 상태 확인")).clicked(){self.message=crate::ui::startup_status().unwrap_or_else(|e|e.to_string());}
            });ui.add_space(8.);
            card(ui,|ui|{
                heading(ui,"압축 도구","ZIP / 7z 백업에 사용할 7-Zip 실행 파일을 선택하세요.");field(ui,"7-Zip 경로",&mut self.settings.seven_zip_path,"C:\\Program Files\\7-Zip\\7z.exe");
                if ui.add(crate::design::secondary("7z.exe 찾아보기")).clicked(){if let Some(p)=rfd::FileDialog::new().pick_file(){self.settings.seven_zip_path=p.to_string_lossy().into();}}
            });ui.add_space(8.);
            card(ui,|ui|{
                heading(ui,"내 데이터와 이전","기존 Electron 프로필은 원본을 유지한 채 읽기 전용으로 가져옵니다.");
                ui.label(egui::RichText::new("현재 프로필").size(12.).color(MUTED));ui.label(egui::RichText::new(self.store.root.display().to_string()).size(13.));
                if ui.add(crate::design::secondary("기존 SQLite 프로필 가져오기")).clicked(){if let Some(p)=rfd::FileDialog::new().add_filter("EveryBackup SQLite",&["db"]).pick_file(){self.message=self.store.import_legacy(&p).map(|(t,r)|format!("작업 {t}개 · 이력 {r}개를 가져왔습니다. 가져온 예약은 비활성입니다.")).unwrap_or_else(|e|e.to_string());self.refresh();}}
                ui.label(egui::RichText::new("비어 있는 Rust 프로필에서만 가능합니다. 먼저 기존 앱을 종료하세요.").size(12.).color(MUTED));
            });ui.add_space(10.);
            if ui.add(primary("환경설정 저장")).clicked(){self.message=self.store.commit_settings(&self.settings,|s|save_startup(s.launch_at_login)).map(|_|"환경설정을 저장했습니다.".into()).unwrap_or_else(|e|e.to_string());}
            ui.add_space(10.);ui.label(egui::RichText::new("로그인 전 Windows 서비스 · VSS · 원격 전송 · 분할 압축은 지원하지 않습니다. 압축 비밀번호는 작업 설정 › 저장 위치에서 지정합니다.").size(12.).color(MUTED));
        });
    }
    pub(super) fn page_catalog(&mut self, ui: &mut egui::Ui) {
        card(ui, |ui| {
            heading(
                ui,
                "외장 드라이브의 백업 살펴보기",
                "파일 이름으로 형식을 분류합니다. 기존 파일은 변경하거나 재명명하지 않습니다.",
            );
            ui.label(
                egui::RichText::new(
                    "하이픈 / 세미콜론 시각과 Full · Incremental · Differential 표기를 인식합니다.",
                )
                .size(13.)
                .color(MUTED),
            );
            if ui.add(primary("조사할 폴더 선택")).clicked() {
                if let Some(p) = rfd::FileDialog::new().pick_folder() {
                    match std::fs::read_dir(p) {
                        Ok(it) => {
                            self.entries = it
                                .filter_map(|e| e.ok())
                                .map(|e| {
                                    let name = e.file_name().to_string_lossy().into_owned();
                                    let ty = e.file_type().ok();
                                    match naming::recognize(&name) {
                                        Some(x) => {
                                            let shape = if ty.is_some_and(|k| {
                                                !k.is_symlink()
                                                    && if x.format == "none" {
                                                        k.is_dir()
                                                    } else {
                                                        k.is_file()
                                                    }
                                            }) {
                                                "형식 일치"
                                            } else {
                                                "실제 종류 확인 필요"
                                            };
                                            format!("{}  ·  {}  ·  {shape}", name, x.kind)
                                        }
                                        None => format!("{name}  ·  유형 미확인"),
                                    }
                                })
                                .collect();
                            self.entries.sort();
                        }
                        Err(e) => self.message = e.to_string(),
                    }
                }
            }
        });
        ui.add_space(8.);
        card(ui, |ui| {
            heading(
                ui,
                &format!("확인한 항목 {}개", self.entries.len()),
                "파일명만으로 백업 성공 여부나 증분 체인을 판단하지 않습니다.",
            );
            if self.entries.is_empty() {
                ui.add_space(15.);
                ui.label(
                    egui::RichText::new("폴더를 선택하면 이곳에 백업 자료가 표시됩니다.")
                        .color(MUTED),
                );
                ui.add_space(15.);
            }
            for entry in &self.entries {
                ui.separator();
                ui.label(egui::RichText::new(entry).size(13.));
            }
        });
    }
    pub(super) fn page_retention(&mut self, ui: &mut egui::Ui) {
        let mut selected = None;
        card(ui, |ui| {
            heading(
                ui,
                "보관 계획 확인",
                "정책에 따라 격리할 항목을 먼저 확인합니다. 영구 삭제하지 않습니다.",
            );
            if self.tasks.is_empty() {
                ui.label(
                    egui::RichText::new("백업 작업을 등록하면 보관 계획을 확인할 수 있어요.")
                        .color(MUTED),
                );
            }
            for t in &self.tasks {
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new(&t.name).strong());
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui
                            .add_enabled(
                                !self.runtime.is_busy(),
                                crate::design::secondary("계획 미리보기"),
                            )
                            .clicked()
                        {
                            selected = Some(t.clone());
                        }
                    });
                });
            }
        });
        if let Some(t) = selected {
            match everybackup_native::retention::preview(&self.store, &t) {
                Ok(rows) => self.retention_plan = Some((t, rows)),
                Err(e) => self.message = e.to_string(),
            }
        }
        let mut apply = None;
        if let Some((t, rows)) = &self.retention_plan {
            ui.add_space(8.);
            card(ui, |ui| {
                heading(
                    ui,
                    &format!("{} · 격리 예정 {}개", t.name, rows.len()),
                    "고정한 시점과 보호된 백업의 필수 조상은 제외됩니다.",
                );
                for r in rows {
                    ui.label(format!(
                        "{}   {}   {}",
                        r.task_name,
                        local(&r.started_at),
                        kind(&r.effective_type)
                    ));
                }
                if ui
                    .add_enabled(
                        !rows.is_empty() && !self.runtime.is_busy() && !self.faulted,
                        primary("확인한 세트 격리"),
                    )
                    .clicked()
                {
                    apply = Some((t.clone(), rows.iter().map(|r| r.id.clone()).collect()));
                }
            });
        }
        if let Some((t, ids)) = apply {
            if let Err(e) = self.runtime.retention(t, ids) {
                self.message = e.to_string();
            }
            self.retention_plan = None;
        }
        ui.add_space(8.);
        let mut pin = None;
        card(ui, |ui| {
            heading(
                ui,
                "꼭 남길 백업 고정",
                "고정한 백업은 자동 보관 정책에서도 보존됩니다.",
            );
            if self.history_total > 50 {
                if crate::ui::pager(ui, &mut self.history_page, self.history_total) {
                    self.refresh();
                }
            }
            for r in self
                .runs
                .iter()
                .filter(|r| r.status == "succeeded" && r.manifest_path.is_some())
            {
                ui.push_id(&r.id, |ui| {
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.label(egui::RichText::new(&r.task_name).strong());
                            ui.label(
                                egui::RichText::new(local(&r.started_at))
                                    .size(12.)
                                    .color(MUTED),
                            );
                        });
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui
                                .add_enabled(
                                    !self.runtime.is_busy(),
                                    crate::design::secondary(if r.pinned {
                                        "고정 해제"
                                    } else {
                                        "이 백업 고정"
                                    }),
                                )
                                .clicked()
                            {
                                let mut n = r.clone();
                                n.pinned = !n.pinned;
                                pin = Some(n);
                            }
                            if r.pinned {
                                badge(ui, "고정됨", ACCENT);
                            }
                        });
                    });
                });
            }
            if self.runs.is_empty() {
                ui.label(
                    egui::RichText::new("백업 실행 후 보존할 시점을 선택할 수 있어요.")
                        .color(MUTED),
                );
            }
        });
        if let Some(r) = pin {
            self.message = self
                .store
                .save_run(&r)
                .map(|_| "고정 상태를 저장했습니다.".into())
                .unwrap_or_else(|e| e.to_string());
            self.refresh();
        }
    }
}

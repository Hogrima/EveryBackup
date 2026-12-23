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
    /// Loads what the selected restore point needs (chain, size, protection) and
    /// proposes a fresh destination folder.
    pub(super) fn load_restore_detail(&mut self) {
        let Some(r) = self.selected_restore.clone() else {
            return;
        };
        let chain = || {
            self.store
                .runs()
                .and_then(|runs| everybackup_native::engine::chain(&r.id, &runs))
        };
        let mut found = chain();
        if found.is_err() {
            // The sets may have been moved to the current destination of the task.
            let folder = self
                .tasks
                .iter()
                .find(|t| t.id == r.task_id)
                .map(|t| t.destination.clone());
            if folder.is_some_and(|f| {
                everybackup_native::locate::relink(&self.store, Some(&r.task_id), f.as_ref())
                    .is_ok_and(|n| n > 0)
            }) {
                found = chain();
            }
        }
        self.restore_detail = match found {
            Ok(chain) => {
                let last = &chain.last().unwrap().0;
                let size: u64 = last.files.iter().map(|f| f.size).sum();
                let protected = chain.iter().any(|(m, _)| m.secret_id.is_some());
                let base = chain
                    .first()
                    .map(|(m, _)| local(&m.created_at))
                    .unwrap_or_default();
                format!(
                    "복원 결과: 파일 {}개 · {}\n필요한 세트: {}개 (Full {base}{}){}",
                    last.files.len(),
                    bytes(size),
                    chain.len(),
                    if chain.len() > 1 {
                        format!(" + 이후 {}개", chain.len() - 1)
                    } else {
                        String::new()
                    },
                    if protected {
                        "\n비밀번호 보호 세트 · 저장된 비밀번호로 자동으로 엽니다"
                    } else {
                        ""
                    }
                )
            }
            Err(e) => format!("이 지점은 지금 복원할 수 없습니다: {e}"),
        };
        let home = std::env::var_os("USERPROFILE")
            .map(std::path::PathBuf::from)
            .unwrap_or_else(|| std::path::PathBuf::from("C:\\"));
        let desktop = if home.join("Desktop").is_dir() {
            home.join("Desktop")
        } else {
            home
        };
        let task = naming::safe_component(&r.task_name).unwrap_or_else(|_| "복원".into());
        let stamp = chrono::DateTime::parse_from_rfc3339(&r.started_at)
            .map(|d| {
                d.with_timezone(&chrono::Local)
                    .format("%Y%m%d_%H%M")
                    .to_string()
            })
            .unwrap_or_default();
        self.restore_folder = desktop
            .join("에브리백업 복원")
            .join(format!("{task}_{stamp}"))
            .to_string_lossy()
            .into();
    }
    pub(super) fn page_restore(&mut self, ui: &mut egui::Ui) {
        let mut changed = false;
        card(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.label(egui::RichText::new("작업").strong());
                let selected = if self.restore_task.is_empty() {
                    "전체 작업".to_string()
                } else {
                    self.task_name(&self.restore_task)
                };
                egui::ComboBox::from_id_salt("restore_task")
                    .width(220.)
                    .selected_text(selected)
                    .show_ui(ui, |ui| {
                        changed |= ui
                            .selectable_value(&mut self.restore_task, String::new(), "전체 작업")
                            .changed();
                        for t in self.tasks.iter().filter(|t| t.kind != "dummy") {
                            changed |= ui
                                .selectable_value(&mut self.restore_task, t.id.clone(), &t.name)
                                .changed();
                        }
                    });
                ui.add_space(10.);
                ui.label("기간");
                ui.add(
                    egui::TextEdit::singleline(&mut self.date_from)
                        .desired_width(110.)
                        .hint_text("YYYY-MM-DD"),
                );
                ui.label("~");
                ui.add(
                    egui::TextEdit::singleline(&mut self.date_to)
                        .desired_width(110.)
                        .hint_text("YYYY-MM-DD"),
                );
                if ui.add(primary("검색")).clicked() {
                    changed = true;
                }
                if ui.add(secondary("초기화")).clicked() {
                    self.restore_task.clear();
                    self.query.clear();
                    self.date_from.clear();
                    self.date_to.clear();
                    changed = true;
                }
                if ui
                    .add(secondary("옮긴 백업 찾기"))
                    .on_hover_text("백업 폴더를 다른 곳으로 옮겼다면 새 위치를 지정하세요. 그 폴더와 바로 아래 폴더에서 찾으며, 백업 파일은 바꾸지 않습니다.")
                    .clicked()
                {
                    if let Some(folder) = rfd::FileDialog::new().pick_folder() {
                        self.message =
                            match everybackup_native::locate::relink(&self.store, None, &folder) {
                                Ok(0) => format!(
                                    "새로 연결할 백업이 없습니다: {}",
                                    folder.display()
                                ),
                                Ok(n) => format!("옮긴 백업 {n}개를 새 위치에 연결했습니다."),
                                Err(e) => format!("옮긴 백업 찾기 실패: {e:#}"),
                            };
                        changed = true;
                    }
                }
            });
        });
        if changed {
            self.restore_page = 0;
            self.selected_restore = None;
            self.refresh_restore();
        }
        ui.add_space(8.);
        let mut picked = None;
        card(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new("1. 복원 지점 선택").size(17.).strong());
                badge(ui, &format!("{}개", self.restore_total), ACCENT);
            });
            ui.label(
                egui::RichText::new("고른 시점의 모든 파일을 그 시점 상태로 되살립니다. 증분 세트를 골라도 필요한 이전 세트를 자동으로 함께 사용합니다.")
                    .size(12.)
                    .color(MUTED),
            );
            if self.restore_points.is_empty() {
                ui.add_space(12.);
                ui.label(
                    egui::RichText::new(
                        "조건에 맞는 복원 지점이 없습니다. 백업이 성공하면 여기에 나타납니다.",
                    )
                    .color(MUTED),
                );
                ui.add_space(12.);
            }
            for r in &self.restore_points {
                ui.push_id(&r.id, |ui| {
                    let selected = self.selected_restore.as_ref().is_some_and(|s| s.id == r.id);
                    ui.separator();
                    ui.horizontal(|ui| {
                        if ui
                            .add(egui::SelectableLabel::new(
                                selected,
                                egui::RichText::new(local(&r.started_at)).size(14.),
                            ))
                            .on_hover_text("이 시점 선택")
                            .clicked()
                        {
                            picked = Some(r.clone());
                        }
                        let w = ui.available_width();
                        ui.allocate_ui_with_layout(
                            egui::vec2(w, 0.),
                            egui::Layout::top_down(egui::Align::Min),
                            |ui| {
                                ui.set_width(w);
                                if ui
                                    .add(
                                        egui::Label::new(
                                            egui::RichText::new(&r.task_name).size(14.).strong(),
                                        )
                                        .truncate()
                                        .sense(egui::Sense::click()),
                                    )
                                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                                    .clicked()
                                {
                                    picked = Some(r.clone());
                                }
                                ui.horizontal_wrapped(|ui| {
                                    badge(ui, kind(&r.effective_type), MUTED);
                                    ui.label(
                                        egui::RichText::new(format!(
                                            "{}개 · {}",
                                            r.files,
                                            bytes(r.bytes)
                                        ))
                                        .size(12.)
                                        .color(MUTED),
                                    );
                                    if r.pinned {
                                        badge(ui, "고정", ACCENT);
                                    }
                                    if r.storage_state.as_deref() == Some("quarantined") {
                                        badge(ui, "격리 보관", MUTED);
                                    }
                                });
                            },
                        );
                    });
                });
            }
            if self.restore_total > 50
                && crate::ui::pager(ui, &mut self.restore_page, self.restore_total)
            {
                self.refresh_restore();
            }
        });
        if let Some(r) = picked {
            self.selected_restore = Some(r);
            self.load_restore_detail();
        }
        let Some(r) = self.selected_restore.clone() else {
            return;
        };
        ui.add_space(8.);
        let mut start = false;
        card(ui, |ui| {
            ui.label(egui::RichText::new("2. 복원 위치 확인").size(17.).strong());
            ui.label(
                egui::RichText::new(format!(
                    "{} · {} · {}",
                    r.task_name,
                    local(&r.started_at),
                    kind(&r.effective_type)
                ))
                .strong(),
            );
            for line in self.restore_detail.lines() {
                ui.label(egui::RichText::new(line).size(12.).color(MUTED));
            }
            ui.add_space(6.);
            ui.horizontal(|ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut self.restore_folder)
                        .desired_width((ui.available_width() - 120.).max(120.))
                        .margin(egui::vec2(12., 8.)),
                );
                if ui.add(secondary("다른 위치…")).clicked() {
                    if let Some(p) = rfd::FileDialog::new().pick_folder() {
                        self.restore_folder = p.to_string_lossy().into();
                    }
                }
            });
            let target = std::path::Path::new(self.restore_folder.trim());
            let problem = if self.restore_folder.trim().is_empty() {
                Some("복원할 폴더를 지정하세요.")
            } else if !target.is_absolute() {
                Some("전체 경로(예: D:\\복원\\문서)를 입력하세요.")
            } else if std::fs::read_dir(target).is_ok_and(|mut d| d.next().is_some()) {
                Some("비어 있지 않은 폴더입니다. 새 폴더나 빈 폴더를 지정하세요.")
            } else {
                None
            };
            ui.label(
                egui::RichText::new(
                    problem.unwrap_or(
                        "새 폴더를 만들어 복원합니다. 원본과 기존 백업은 바꾸지 않습니다.",
                    ),
                )
                .size(12.)
                .color(if problem.is_some() {
                    egui::Color32::from_rgb(189, 71, 80)
                } else {
                    MUTED
                }),
            );
            ui.add_space(6.);
            start = ui
                .add_enabled(
                    problem.is_none()
                        && !self.faulted
                        && !self.restore_detail.starts_with("이 지점은"),
                    primary(if self.runtime.is_busy() {
                        "복원 대기열에 추가"
                    } else {
                        "3. 복원 시작"
                    }),
                )
                .clicked();
        });
        if start {
            self.restore_folder = self.restore_folder.trim().to_string();
            self.restore(r.id.clone());
            if self.message.is_empty() || !self.message.contains("실패") {
                self.message = format!(
                    "'{}' 복원을 시작합니다 → {}",
                    r.task_name, self.restore_folder
                );
            }
        }
    }
    pub(super) fn page_settings(&mut self, ui: &mut egui::Ui) {
        ui.vertical(|ui|{
            card(ui,|ui|{
                heading(ui,"시작 및 백그라운드","매번 앱을 열지 않아도 백업을 이어갈 수 있게 설정하세요.");
                setting(ui,"로그인 시 자동 실행","Windows에 로그인하면 에브리백업을 시작합니다.",&mut self.settings.launch_at_login);ui.separator();
                setting(ui,"시작할 때 트레이로 숨기기","화면을 띄우지 않고 알림 영역에서 실행합니다.",&mut self.settings.start_minimized);ui.separator();
                setting(ui,"창을 닫아도 계속 실행","X 버튼을 누르면 트레이로 숨기고 예약을 유지합니다.",&mut self.settings.close_to_tray);ui.separator();
                setting(ui,"작업 결과 알림","백업과 복원 결과를 Windows 알림으로 알려줍니다.",&mut self.settings.notifications);
                if ui.add(crate::design::secondary("자동 실행 실제 등록 상태 확인")).clicked(){self.message=crate::ui::startup_status().unwrap_or_else(|e|e.to_string());}
            });ui.add_space(8.);
            self.update_settings(ui);ui.add_space(8.);
            card(ui,|ui|{
                heading(ui,"압축 도구","ZIP / 7z 백업에 사용할 7-Zip 실행 파일을 선택하세요.");field(ui,"7-Zip 경로",&mut self.settings.seven_zip_path,"C:\\Program Files\\7-Zip\\7z.exe");
                if ui.add(crate::design::secondary("7z.exe 찾아보기")).clicked(){if let Some(p)=rfd::FileDialog::new().pick_file(){self.settings.seven_zip_path=p.to_string_lossy().into();}}
                if std::path::Path::new(&self.settings.seven_zip_path).is_file(){ui.colored_label(ACCENT,"● 7-Zip을 찾았습니다.");}else{ui.colored_label(egui::Color32::from_rgb(189,71,80),"7-Zip을 찾을 수 없습니다. 압축 백업이 실패합니다.");}
            });ui.add_space(8.);
            card(ui,|ui|{
                heading(ui,"내 데이터와 이전","기존 Electron 프로필은 원본을 유지한 채 읽기 전용으로 가져옵니다.");
                ui.label(egui::RichText::new("현재 프로필").size(12.).color(MUTED));ui.label(egui::RichText::new(self.store.root.display().to_string()).size(13.));
                if ui.add(crate::design::secondary("기존 SQLite 프로필 가져오기")).clicked(){if let Some(p)=rfd::FileDialog::new().add_filter("EveryBackup SQLite",&["db"]).pick_file(){self.message=self.store.import_legacy(&p).map(|(t,r)|format!("작업 {t}개 · 이력 {r}개를 가져왔습니다. 가져온 예약은 비활성입니다.")).unwrap_or_else(|e|e.to_string());self.refresh();}}
                ui.label(egui::RichText::new("비어 있는 Rust 프로필에서만 가능합니다. 먼저 기존 앱을 종료하세요.").size(12.).color(MUTED));
            });ui.add_space(10.);
            if ui.add(primary("환경설정 저장")).clicked(){self.message=self.store.commit_settings(&self.settings,|s|save_startup(s.launch_at_login)).map(|_|"환경설정을 저장했습니다.".into()).unwrap_or_else(|e|e.to_string());}
            ui.add_space(10.);ui.label(egui::RichText::new("로그인 전 Windows 서비스 · VSS · 원격 전송 · 분할 압축은 지원하지 않습니다. 압축 비밀번호는 작업 편집 › 2단계(어디에)에서 지정합니다.").size(12.).color(MUTED));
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
        if self.retention_task.is_empty() && self.tasks.iter().any(|t| t.kind != "dummy") {
            self.refresh_retention();
        }
        let Some(task) = self
            .tasks
            .iter()
            .find(|t| t.id == self.retention_task)
            .cloned()
        else {
            card(ui, |ui| {
                ui.label(
                    egui::RichText::new(
                        "백업 작업을 등록하면 작업별 보관 정책과 고정 시점을 관리할 수 있어요.",
                    )
                    .color(MUTED),
                );
            });
            return;
        };
        let mut changed = false;
        let mut preview = false;
        let mut edit = false;
        card(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.label(egui::RichText::new("작업").strong());
                egui::ComboBox::from_id_salt("retention_task")
                    .width(240.)
                    .selected_text(&task.name)
                    .show_ui(ui, |ui| {
                        for t in self.tasks.iter().filter(|t| t.kind != "dummy") {
                            changed |= ui
                                .selectable_value(&mut self.retention_task, t.id.clone(), &t.name)
                                .changed();
                        }
                    });
            });
            ui.add_space(6.);
            let p = task.retention.clone().unwrap_or_default();
            let summary = if p["enabled"] == true {
                let days = p["keepDays"].as_u64().unwrap_or(0);
                format!(
                    "보관 정책 사용 · 최근 Full {}세대{} 보존 · 성공한 백업 뒤 자동 격리",
                    p["keepFullCount"].as_u64().unwrap_or(3),
                    if days > 0 {
                        format!(" + 최근 {days}일")
                    } else {
                        String::new()
                    }
                )
            } else {
                "보관 정책 꺼짐 · 모든 세트를 보존합니다 (수동 격리만 가능)".to_string()
            };
            ui.label(egui::RichText::new(summary).strong());
            ui.label(
                egui::RichText::new("격리는 영구 삭제가 아닙니다. 그룹 폴더의 .quarantine으로 옮기며, 고정한 시점과 그 시점 복원에 필요한 이전 세트는 항상 보호됩니다.")
                    .size(12.)
                    .color(MUTED),
            );
            ui.horizontal_wrapped(|ui| {
                preview = ui.add(primary("격리 계획 미리보기")).clicked();
                edit = ui.add(secondary("정책 편집")).clicked();
            });
        });
        if changed {
            self.retention_plan = None;
            self.retention_page = 0;
            self.refresh_retention();
            return;
        }
        if edit {
            self.edit(task.clone());
            self.editor_tab = 3;
            return;
        }
        if preview {
            let _ = everybackup_native::locate::before_backup(&self.store, &task);
            match everybackup_native::retention::preview(&self.store, &task) {
                Ok(rows) => self.retention_plan = Some((task.clone(), rows)),
                Err(e) => self.message = e.to_string(),
            }
        }
        let mut apply = None;
        if let Some((t, rows)) = &self.retention_plan {
            ui.add_space(8.);
            card(ui, |ui| {
                heading(
                    ui,
                    &format!("격리 예정 {}개", rows.len()),
                    if rows.is_empty() {
                        "지금 정책으로 격리할 세트가 없습니다."
                    } else {
                        "아래 세트만 격리합니다. 실행 전 목록이 바뀌면 중단합니다."
                    },
                );
                for r in rows {
                    ui.label(format!(
                        "{}   {}",
                        local(&r.started_at),
                        kind(&r.effective_type)
                    ));
                }
                if !rows.is_empty()
                    && ui
                        .add_enabled(!self.faulted, primary("이 목록대로 격리"))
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
                &format!("복원 시점 {}개 · 꼭 남길 시점 고정", self.retention_total),
                "고정한 시점은 보관 정책이 격리하지 않습니다.",
            );
            for r in &self.retention_rows {
                ui.push_id(&r.id, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(egui::RichText::new(local(&r.started_at)).strong());
                        badge(ui, kind(&r.effective_type), MUTED);
                        if r.pinned {
                            badge(ui, "고정됨", ACCENT);
                        }
                        if r.storage_state.as_deref() == Some("quarantined") {
                            badge(ui, "격리 보관", MUTED);
                        }
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui
                                .add(secondary(if r.pinned { "고정 해제" } else { "고정" }))
                                .clicked()
                            {
                                let mut n = r.clone();
                                n.pinned = !n.pinned;
                                pin = Some(n);
                            }
                        });
                    });
                });
            }
            if self.retention_rows.is_empty() {
                ui.label(egui::RichText::new("아직 복원 시점이 없습니다.").color(MUTED));
            }
            if self.retention_total > 50
                && crate::ui::pager(ui, &mut self.retention_page, self.retention_total)
            {
                self.refresh_retention();
            }
        });
        if let Some(r) = pin {
            self.message = self
                .store
                .save_run(&r)
                .map(|_| {
                    if r.pinned {
                        "시점을 고정했습니다.".into()
                    } else {
                        "고정을 해제했습니다.".into()
                    }
                })
                .unwrap_or_else(|e| e.to_string());
            self.retention_plan = None;
            self.refresh();
        }
    }
}

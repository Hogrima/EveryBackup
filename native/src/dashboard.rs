use super::*;
use design::*;
fn date(s: &str) -> String {
    chrono::DateTime::parse_from_rfc3339(s)
        .map(|v| {
            v.with_timezone(&chrono::Local)
                .format("%m.%d  %H:%M")
                .to_string()
        })
        .unwrap_or_else(|_| s.into())
}
impl App {
    pub(super) fn page_tasks(&mut self, ui: &mut egui::Ui) {
        let mut create = false;
        egui::Frame::new()
            .fill(NAVY)
            .corner_radius(14)
            .inner_margin(24)
            .show(ui, |ui| {
                let width = ui.available_width();
                let illustrated = width >= 850.;
                ui.horizontal(|ui| {
                    let text_width = if illustrated { width - 240. } else { width };
                    ui.allocate_ui_with_layout(
                        egui::vec2(text_width, 0.),
                        egui::Layout::top_down(egui::Align::Min),
                        |ui| {
                            ui.set_width(text_width);
                            ui.label(
                                design::title(
                                    "파일은 안전하게, 백업은 간편하게.",
                                    if illustrated { 25. } else { 22. },
                                )
                                .color(egui::Color32::WHITE),
                            );
                            ui.label(
                                egui::RichText::new(if self.tasks.is_empty() {
                                    "첫 작업을 등록하고 소중한 파일의 복사본을 만들어 보세요."
                                } else {
                                    "작업 상태를 확인하고, 중요한 파일의 백업을 이어가세요."
                                })
                                .size(14.)
                                .color(egui::Color32::from_rgb(168, 191, 211)),
                            );
                            ui.add_space(8.);
                            create = ui
                                .add(primary(if self.tasks.is_empty() {
                                    "+ 첫 백업 시작하기"
                                } else {
                                    "+ 새 백업 작업"
                                }))
                                .clicked();
                        },
                    );
                    if illustrated {
                        let (rect, _) =
                            ui.allocate_exact_size(egui::vec2(218., 145.), egui::Sense::hover());
                        let p = ui.painter();
                        p.circle_filled(
                            rect.center() + egui::vec2(20., 0.),
                            72.,
                            egui::Color32::from_rgb(29, 53, 72),
                        );
                        let drive = egui::Rect::from_center_size(
                            rect.center() + egui::vec2(-10., -1.),
                            egui::vec2(126., 94.),
                        );
                        p.rect_filled(drive, 12, egui::Color32::from_rgb(222, 234, 241));
                        p.rect_filled(
                            drive.shrink2(egui::vec2(10., 20.)),
                            5,
                            egui::Color32::from_rgb(173, 196, 210),
                        );
                        for n in 0..3 {
                            p.circle_filled(
                                drive.left_bottom() + egui::vec2(17. + n as f32 * 10., -11.),
                                2.,
                                if n == 0 {
                                    ACCENT
                                } else {
                                    egui::Color32::from_rgb(138, 161, 179)
                                },
                            );
                        }
                        let shield = egui::Rect::from_center_size(
                            drive.right_bottom() + egui::vec2(-8., -13.),
                            egui::vec2(58., 68.),
                        );
                        p.circle_filled(shield.center(), 36., ACCENT);
                        icon(p, shield.shrink(8.), Icon::Shield, egui::Color32::WHITE);
                    }
                });
            });
        if create {
            self.edit(Task::default());
        }
        ui.add_space(7.);
        let enabled = self
            .tasks
            .iter()
            .filter(|t| t.enabled && t.schedule["kind"] != "manual")
            .count();
        let soon = self
            .tasks
            .iter()
            .filter(|t| t.enabled)
            .filter_map(|t| self.due.get(&t.id).cloned().flatten())
            .min();
        let status = self.runtime.snapshot();
        if status.current.is_some() || status.queued > 0 {
            ui.add_space(7.);
            card(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.spinner();
                    ui.label(
                        egui::RichText::new(format!(
                            "실행 중: {}",
                            status.current.as_deref().unwrap_or("대기")
                        ))
                        .strong(),
                    );
                    if status.queued > 0 {
                        badge(ui, &format!("대기 {}건", status.queued), MUTED);
                    }
                    if status.current.is_some()
                        && ui.add(crate::design::danger("현재 작업 취소")).clicked()
                    {
                        self.runtime.cancel();
                    }
                    if status.queued > 0
                        && ui.add(crate::design::secondary("대기열 비우기")).clicked()
                    {
                        let n = self.runtime.clear_queue();
                        self.message = format!("대기 중인 {n}건을 취소했습니다.");
                    }
                });
                ui.label(egui::RichText::new(&status.message).size(12.).color(MUTED));
            });
        }
        ui.columns(3, |cols| {
            for (i, label, value, sub, ic) in [
                (
                    0,
                    "등록한 백업 작업",
                    format!("{}", self.tasks.len()),
                    "내 파일을 지키는 작업".to_string(),
                    Icon::Folder,
                ),
                (
                    1,
                    "자동 예약",
                    format!("{enabled}"),
                    "활성화된 일정".into(),
                    Icon::Clock,
                ),
                (
                    2,
                    "다음 백업",
                    soon.as_deref()
                        .map(date)
                        .unwrap_or_else(|| "예약 없음".into()),
                    if soon.is_some() {
                        "PC와 앱이 실행 중일 때 진행".into()
                    } else {
                        "작업 설정에서 예약할 수 있어요".into()
                    },
                    Icon::Shield,
                ),
            ] {
                card(&mut cols[i], |ui| {
                    if ui.available_width() > 190. {
                        ui.horizontal(|ui| {
                            icon_box(ui, ic, ACCENT, 32.);
                            ui.label(egui::RichText::new(label).color(MUTED).size(12.));
                        });
                    } else {
                        ui.label(egui::RichText::new(label).color(MUTED).size(12.));
                    }
                    ui.label(
                        egui::RichText::new(value)
                            .size(if i == 2 { 22. } else { 29. })
                            .strong(),
                    );
                    ui.label(egui::RichText::new(sub).color(MUTED).size(11.));
                });
            }
        });
        ui.add_space(7.);
        let (mut edit, mut launch, mut toggle, mut duplicate) = (None, None, None, None);
        card(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new("내 백업 작업").size(18.).strong());
                badge(ui, &format!("{}개", self.tasks.len()), MUTED);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.add(crate::design::secondary("새로고침")).clicked() {
                        self.refresh();
                    }
                });
            });
            ui.add_space(6.);
            if self.tasks.is_empty() {
                ui.vertical_centered(|ui| {
                    ui.add_space(15.);
                    icon_box(ui, Icon::Folder, ACCENT, 50.);
                    ui.label(
                        egui::RichText::new("아직 등록된 백업 작업이 없어요")
                            .size(16.)
                            .strong(),
                    );
                    ui.label(
                        egui::RichText::new("원본 폴더와 저장 위치를 선택하면 준비가 끝납니다.")
                            .color(MUTED)
                            .size(13.),
                    );
                    ui.add_space(12.);
                });
            }
            for t in &self.tasks {
                ui.push_id(&t.id, |ui| {
                    ui.separator();
                    ui.add_space(5.);
                    ui.horizontal(|ui| {
                        icon_box(ui, Icon::Folder, ACCENT, 44.);
                        ui.allocate_ui_with_layout(
                            egui::vec2((ui.available_width() - 4.).max(0.), 0.),
                            egui::Layout::top_down(egui::Align::Min),
                            |ui| {
                                ui.set_max_width(ui.available_width());
                                ui.label(egui::RichText::new(&t.name).size(16.).strong());
                                ui.label(
                                    egui::RichText::new(format!(
                                        "{} · {}",
                                        kind(&t.kind),
                                        if t.compression.format == "none" {
                                            "폴더"
                                        } else {
                                            &t.compression.format
                                        }
                                    ))
                                    .size(12.)
                                    .color(MUTED),
                                );
                            },
                        );
                    });
                    ui.horizontal_wrapped(|ui| {
                        ui.horizontal_wrapped(|ui| {
                            ui.menu_button("···", |ui| {
                                if ui.add(crate::design::secondary("작업 복제")).clicked() {
                                    duplicate = Some(t.clone());
                                    ui.close_menu();
                                }
                                if ui
                                    .add_enabled(
                                        t.kind != "dummy" && !self.faulted,
                                        crate::design::secondary("이번에는 Full 실행"),
                                    )
                                    .clicked()
                                {
                                    let mut n = t.clone();
                                    n.kind = "full".into();
                                    launch = Some(n);
                                    ui.close_menu();
                                }
                                if ui
                                    .add(crate::design::danger("설정 삭제 · 백업 보존"))
                                    .clicked()
                                {
                                    self.delete_pending = Some(t.id.clone());
                                    ui.close_menu();
                                }
                            });
                            if ui.add(crate::design::secondary("편집")).clicked() {
                                edit = Some(t.clone());
                            }
                            if ui
                                .add_enabled(
                                    !self.faulted,
                                    primary(if self.runtime.is_busy() {
                                        "대기열에 추가"
                                    } else {
                                        "지금 백업"
                                    }),
                                )
                                .clicked()
                            {
                                launch = Some(t.clone());
                            }
                            let mut on = t.enabled;
                            if ui.checkbox(&mut on, "예약").changed() {
                                let mut n = t.clone();
                                n.enabled = on;
                                toggle = Some(n);
                            }
                        });
                    });
                    ui.horizontal_wrapped(|ui| {
                        ui.label(
                            egui::RichText::new(format!(
                                "다음 실행  {}",
                                self.due
                                    .get(&t.id)
                                    .cloned()
                                    .flatten()
                                    .filter(|_| t.enabled)
                                    .map(|s| date(&s))
                                    .unwrap_or_else(|| "수동 실행".into())
                            ))
                            .size(12.)
                            .color(MUTED),
                        );
                        match self.last.get(&t.id) {
                            Some(r) => {
                                ui.label(
                                    egui::RichText::new(format!("·  최근 {}", date(&r.started_at)))
                                        .size(12.)
                                        .color(MUTED),
                                );
                                let (label, color) = run_status(r);
                                badge(ui, &label, color).on_hover_text(&r.message);
                            }
                            None => {
                                ui.label(
                                    egui::RichText::new("·  실행 기록 없음")
                                        .size(12.)
                                        .color(MUTED),
                                );
                            }
                        }
                    });
                    ui.add_space(3.);
                });
            }
            if self.delete_pending.is_some() {
                ui.separator();
                ui.label("작업 설정만 삭제합니다. 기존 백업과 복원 이력은 유지합니다.");
                ui.horizontal(|ui| {
                    if ui.add(crate::design::danger("설정 삭제 확인")).clicked() {
                        if let Some(id) = self.delete_pending.take() {
                            self.message = self
                                .store
                                .delete_task(&id)
                                .map(|_| "작업 설정 삭제 완료 · 백업 보존".into())
                                .unwrap_or_else(|e| e.to_string());
                            self.refresh();
                        }
                    }
                    if ui.add(crate::design::secondary("돌아가기")).clicked() {
                        self.delete_pending = None;
                    }
                });
            }
        });
        if let Some(t) = edit {
            self.edit(t)
        }
        if let Some(t) = launch {
            self.start(t)
        }
        if let Some(mut t) = duplicate {
            t.id = uuid::Uuid::new_v4().to_string();
            t.name.push_str(" 복사");
            t.enabled = false;
            t.created_at = chrono::Utc::now().to_rfc3339();
            self.edit(t);
        }
        if let Some(t) = toggle {
            self.message = self
                .store
                .save_scheduled_task(&t)
                .map(|_| "예약 설정 저장 완료".into())
                .unwrap_or_else(|e| e.to_string());
            self.refresh();
        }
        ui.add_space(7.);
        card(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new("최근 실행 기록").size(18.).strong());
                ui.label(
                    egui::RichText::new(format!("총 {}건", self.history_total))
                        .color(MUTED)
                        .size(12.),
                );
            });
            if self.runs.is_empty() {
                ui.add_space(18.);
                ui.label(
                    egui::RichText::new("첫 백업을 실행하면 여기에 결과가 표시됩니다.")
                        .color(MUTED),
                );
                ui.add_space(18.);
            } else {
                let column_width = ((ui.available_width() - 60.) / 4.).max(40.);
                egui::Grid::new("history_table")
                    .striped(true)
                    .num_columns(4)
                    .spacing(egui::vec2(20., 12.))
                    .min_col_width(column_width)
                    .max_col_width(column_width)
                    .show(ui, |ui| {
                        for label in ["백업 작업", "실행 시각", "결과", "저장 용량"] {
                            ui.label(egui::RichText::new(label).size(12.).color(MUTED));
                        }
                        ui.end_row();
                        for r in &self.runs {
                            ui.add(
                                egui::Label::new(egui::RichText::new(&r.task_name).size(14.))
                                    .truncate(),
                            )
                            .on_hover_text(&r.message);
                            ui.label(
                                egui::RichText::new(date(&r.started_at))
                                    .size(13.)
                                    .color(MUTED),
                            );
                            let (label, color) = run_status(r);
                            badge(ui, &label, color).on_hover_text(&r.message);
                            ui.label(egui::RichText::new(bytes(r.bytes)).size(13.));
                            ui.end_row();
                        }
                    });
            }
            if self.history_total > 50 {
                if crate::ui::pager(ui, &mut self.history_page, self.history_total) {
                    self.refresh();
                }
            }
        });
    }
}

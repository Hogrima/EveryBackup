use super::*;
use design::*;
use everybackup_native::schedule;
pub(super) fn date(s: &str) -> String {
    chrono::DateTime::parse_from_rfc3339(s)
        .map(|v| {
            v.with_timezone(&chrono::Local)
                .format("%m.%d  %H:%M")
                .to_string()
        })
        .unwrap_or_else(|_| s.into())
}
pub(super) fn duration(r: &Run) -> String {
    let parse = |s: &str| chrono::DateTime::parse_from_rfc3339(s).ok();
    match (
        parse(&r.started_at),
        r.finished_at.as_deref().and_then(parse),
    ) {
        (Some(a), Some(b)) => {
            let s = (b - a).num_seconds().max(0);
            if s >= 3600 {
                format!("{}시간 {}분", s / 3600, s % 3600 / 60)
            } else if s >= 60 {
                format!("{}분 {}초", s / 60, s % 60)
            } else {
                format!("{s}초")
            }
        }
        _ => "-".into(),
    }
}
fn short_path(p: &str) -> String {
    let n = p.chars().count();
    if n <= 48 {
        p.to_string()
    } else {
        format!("…{}", p.chars().skip(n - 46).collect::<String>())
    }
}
/// Actions collected while drawing, applied afterwards (keeps borrows simple).
enum Act {
    Edit(Task),
    /// Opens the editor at the source and destination step.
    Paths(Task),
    Run(Task),
    Full(Task),
    Toggle(Task),
    Duplicate(Task),
    Delete(String),
    Restore(String),
    History(String, String),
    Retention(String),
    Settings,
}
const WARN: egui::Color32 = egui::Color32::from_rgb(195, 133, 47);
const BAD: egui::Color32 = egui::Color32::from_rgb(207, 69, 87);
impl App {
    pub(super) fn page_tasks(&mut self, ui: &mut egui::Ui) {
        let mut acts = vec![];
        self.update_banner(ui);
        self.summary_tiles(ui, &mut acts);
        self.attention(ui, &mut acts);
        self.running(ui);
        ui.add_space(7.);
        self.task_list(ui, &mut acts);
        ui.add_space(7.);
        self.recent_runs(ui, &mut acts);
        self.delete_dialog(ui);
        for act in acts {
            self.apply(act);
        }
    }
    fn apply(&mut self, act: Act) {
        match act {
            Act::Edit(t) => self.edit(t),
            Act::Run(t) => self.start(t),
            Act::Full(mut t) => {
                t.kind = "full".into();
                self.start(t)
            }
            Act::Paths(t) => {
                self.edit(t);
                self.editor_tab = 1;
            }
            Act::Toggle(t) => {
                self.message = self
                    .store
                    .save_scheduled_task(&t)
                    .map(|_| {
                        if t.enabled {
                            format!("'{}' 예약을 켰습니다.", t.name)
                        } else {
                            format!("'{}' 예약을 껐습니다.", t.name)
                        }
                    })
                    .unwrap_or_else(|e| format!("예약을 바꾸지 못했습니다: {e}"));
                self.refresh();
            }
            Act::Duplicate(mut t) => {
                t.id = uuid::Uuid::new_v4().to_string();
                t.name.push_str(" 복사");
                t.enabled = false;
                t.created_at = chrono::Utc::now().to_rfc3339();
                self.edit(t);
                // A duplicate is new and unsaved by definition.
                self.editor_original.clear();
            }
            Act::Delete(id) => self.delete_pending = Some(id),
            Act::Restore(id) => self.open_restore(&id),
            Act::History(id, status) => self.open_history(&id, &status),
            Act::Retention(id) => self.open_retention(&id),
            Act::Settings => self.go(3),
        }
    }
    fn summary_tiles(&mut self, ui: &mut egui::Ui, acts: &mut Vec<Act>) {
        let scheduled = self.tasks.iter().filter(|t| t.enabled).count();
        let soon = self
            .tasks
            .iter()
            .filter(|t| t.enabled)
            .filter_map(|t| {
                self.due
                    .get(&t.id)
                    .cloned()
                    .flatten()
                    .map(|d| (d, t.name.clone()))
            })
            .min();
        let (ok, warn, bad) = self.outcomes;
        ui.columns(3, |cols| {
            card(&mut cols[0], |ui| {
                ui.label(egui::RichText::new("백업 작업").color(MUTED).size(12.));
                ui.label(
                    egui::RichText::new(format!("{}개", self.tasks.len()))
                        .size(24.)
                        .strong(),
                );
                ui.label(
                    egui::RichText::new(format!("예약 사용 {scheduled}개"))
                        .color(MUTED)
                        .size(12.),
                );
            });
            card(&mut cols[1], |ui| {
                ui.label(egui::RichText::new("다음 백업").color(MUTED).size(12.));
                // Narrow (zoomed) tiles: smaller figure, never wrapped mid-date.
                let size = if ui.available_width() < 300. {
                    18.
                } else {
                    24.
                };
                ui.add(
                    egui::Label::new(
                        egui::RichText::new(
                            soon.as_ref()
                                .map(|(d, _)| date(d).replace("  ", " "))
                                .unwrap_or_else(|| "예약 없음".into()),
                        )
                        .size(size)
                        .strong(),
                    )
                    .truncate(),
                );
                ui.add(
                    egui::Label::new(
                        egui::RichText::new(
                            soon.as_ref()
                                .map(|(_, n)| n.clone())
                                .unwrap_or_else(|| "작업을 편집해 예약을 켜세요".into()),
                        )
                        .color(MUTED)
                        .size(12.),
                    )
                    .truncate(),
                );
            });
            card(&mut cols[2], |ui| {
                ui.label(egui::RichText::new("최근 24시간").color(MUTED).size(12.));
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new(format!("성공 {ok}")).size(24.).strong());
                });
                ui.horizontal_wrapped(|ui| {
                    ui.label(
                        egui::RichText::new(format!("경고 {warn}"))
                            .color(if warn > 0 { WARN } else { MUTED })
                            .size(12.),
                    );
                    ui.label(
                        egui::RichText::new(format!("· 실패/놓침 {bad}"))
                            .color(if bad > 0 { BAD } else { MUTED })
                            .size(12.),
                    );
                    if warn + bad > 0 && ui.small_button("문제 보기").clicked() {
                        acts.push(Act::History(String::new(), "problem".into()));
                    }
                });
            });
        });
    }
    /// Items that need the user's attention, each with the action that resolves it.
    fn attention(&mut self, ui: &mut egui::Ui, acts: &mut Vec<Act>) {
        let seven_zip = std::path::Path::new(&self.settings.seven_zip_path).is_file();
        let mut items: Vec<(egui::Color32, String, Vec<(&str, Act)>)> = vec![];
        for t in &self.tasks {
            if let Some(r) = self.last.get(&t.id) {
                match r.status.as_str() {
                    "failed" | "cancelled" | "interrupted" | "missed" => items.push((
                        BAD,
                        format!(
                            "{} · 최근 실행 {} ({}) — {}",
                            t.name,
                            status(&r.status).0,
                            date(&r.started_at),
                            r.message
                        ),
                        vec![
                            if r.message.contains(everybackup_native::engine::FIX_PATHS) {
                                ("경로 수정", Act::Paths(t.clone()))
                            } else {
                                ("기록", Act::History(t.id.clone(), String::new()))
                            },
                            ("다시 실행", Act::Run(t.clone())),
                        ],
                    )),
                    "succeeded" if r.warnings > 0 => items.push((
                        WARN,
                        format!("{} · 경고 {}건 — {}", t.name, r.warnings, r.message),
                        vec![("기록", Act::History(t.id.clone(), String::new()))],
                    )),
                    _ => {}
                }
            }
            if t.enabled
                && t.schedule["kind"] != "manual"
                && self.due.get(&t.id).cloned().flatten().is_none()
            {
                items.push((
                    WARN,
                    format!("{} · 예약이 켜져 있지만 다음 실행 시각이 없습니다.", t.name),
                    vec![("편집", Act::Edit(t.clone()))],
                ));
            }
            if t.compression.format != "none" && !seven_zip {
                items.push((
                    BAD,
                    format!("{} · 7-Zip을 찾을 수 없어 압축 백업이 실패합니다.", t.name),
                    vec![("환경설정", Act::Settings)],
                ));
            }
        }
        if items.is_empty() {
            return;
        }
        ui.add_space(7.);
        card(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new("확인 필요").size(16.).strong());
                badge(ui, &format!("{}건", items.len()), BAD);
            });
            for (color, text, buttons) in items {
                ui.separator();
                ui.horizontal(|ui| {
                    let (r, _) = ui.allocate_exact_size(egui::vec2(8., 8.), egui::Sense::hover());
                    ui.painter().circle_filled(r.center(), 4., color);
                    let width = (ui.available_width() - 190.).max(120.);
                    ui.allocate_ui_with_layout(
                        egui::vec2(width, 20.),
                        egui::Layout::left_to_right(egui::Align::Center),
                        |ui| {
                            ui.set_width(width);
                            ui.add(
                                egui::Label::new(egui::RichText::new(&text).size(13.)).truncate(),
                            )
                            .on_hover_text(&text);
                        },
                    );
                    for (label, act) in buttons {
                        if ui.add(secondary(label)).clicked() {
                            acts.push(act);
                        }
                    }
                });
            }
        });
    }
    fn running(&mut self, ui: &mut egui::Ui) {
        let status = self.runtime.snapshot();
        if status.current.is_none() && status.queued == 0 {
            return;
        }
        ui.add_space(7.);
        card(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.spinner();
                ui.label(
                    egui::RichText::new(format!(
                        "실행 중: {}",
                        status.current.as_deref().unwrap_or("다음 작업 준비")
                    ))
                    .strong(),
                );
                if status.queued > 0 {
                    badge(ui, &format!("대기 {}건", status.queued), MUTED);
                }
                if status.current.is_some() && ui.add(danger("현재 작업 취소")).clicked() {
                    self.runtime.cancel();
                }
                if status.queued > 0 && ui.add(secondary("대기열 비우기")).clicked() {
                    let n = self.runtime.clear_queue();
                    self.message = format!("대기 중인 {n}건을 취소했습니다.");
                }
            });
            ui.add(
                egui::Label::new(egui::RichText::new(&status.message).size(12.).color(MUTED))
                    .truncate(),
            );
        });
    }
    fn task_list(&mut self, ui: &mut egui::Ui, acts: &mut Vec<Act>) {
        card(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new("내 백업 작업").size(18.).strong());
                badge(ui, &format!("{}개", self.tasks.len()), MUTED);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.add(secondary("새로고침")).on_hover_text("F5").clicked() {
                        self.refresh();
                    }
                });
            });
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
                        egui::RichText::new(
                            "원본 폴더와 저장 위치, 실행 시각만 정하면 준비가 끝납니다.",
                        )
                        .color(MUTED)
                        .size(13.),
                    );
                    ui.add_space(8.);
                    if ui.add(primary("+ 첫 백업 작업 만들기")).clicked() {
                        acts.push(Act::Edit(Task::default()));
                    }
                    ui.add_space(12.);
                });
            }
            for t in &self.tasks {
                ui.push_id(&t.id, |ui| {
                    ui.separator();
                    ui.add_space(4.);
                    self.task_row(ui, t, acts);
                    ui.add_space(4.);
                });
            }
        });
    }
    fn task_row(&self, ui: &mut egui::Ui, t: &Task, acts: &mut Vec<Act>) {
        let wide = ui.available_width() > 760.;
        let buttons = |ui: &mut egui::Ui, acts: &mut Vec<Act>| {
            ui.menu_button("···", |ui| {
                for (label, act, enabled) in [
                    (
                        "이번에는 Full로 실행",
                        Act::Full(t.clone()),
                        t.kind != "dummy",
                    ),
                    (
                        "복원 지점 보기",
                        Act::Restore(t.id.clone()),
                        t.kind != "dummy",
                    ),
                    (
                        "실행 기록 보기",
                        Act::History(t.id.clone(), String::new()),
                        true,
                    ),
                    (
                        "보관 정책·고정 관리",
                        Act::Retention(t.id.clone()),
                        t.kind != "dummy",
                    ),
                    ("작업 복제", Act::Duplicate(t.clone()), true),
                ] {
                    if ui.add_enabled(enabled, secondary(label)).clicked() {
                        acts.push(act);
                        ui.close_menu();
                    }
                }
                ui.separator();
                if ui.add(danger("작업 삭제 (백업 파일은 보존)")).clicked() {
                    acts.push(Act::Delete(t.id.clone()));
                    ui.close_menu();
                }
            });
            if ui.add(secondary("편집")).clicked() {
                acts.push(Act::Edit(t.clone()));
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
                acts.push(Act::Run(t.clone()));
            }
        };
        ui.horizontal(|ui| {
            icon_box(
                ui,
                Icon::Folder,
                if t.enabled { ACCENT } else { MUTED },
                40.,
            );
            let width = (ui.available_width() - if wide { 250. } else { 0. }).max(120.);
            ui.allocate_ui_with_layout(
                egui::vec2(width, 0.),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    ui.set_width(width);
                    ui.add(
                        egui::Label::new(egui::RichText::new(&t.name).size(16.).strong())
                            .truncate(),
                    )
                    .on_hover_text(&t.name);
                    ui.horizontal_wrapped(|ui| {
                        badge(ui, kind(&t.kind), MUTED);
                        if t.kind != "dummy" {
                            badge(
                                ui,
                                &format!(
                                    "{}{}",
                                    match t.compression.format.as_str() {
                                        "none" => "폴더",
                                        f => f,
                                    },
                                    if t.encryption.is_some() {
                                        " · 비밀번호"
                                    } else {
                                        ""
                                    }
                                ),
                                MUTED,
                            );
                        }
                        let mut on = t.enabled;
                        if ui
                            .checkbox(&mut on, "예약 사용")
                            .on_hover_text("끄면 '지금 백업'으로만 실행합니다.")
                            .changed()
                        {
                            let mut n = t.clone();
                            n.enabled = on;
                            acts.push(Act::Toggle(n));
                        }
                    });
                    ui.label(
                        egui::RichText::new(format!(
                            "⏱ {}",
                            if t.enabled {
                                schedule::describe(&t.schedule)
                            } else {
                                format!("예약 꺼짐 (설정: {})", schedule::describe(&t.schedule))
                            }
                        ))
                        .size(12.)
                        .color(INK),
                    );
                    if t.kind != "dummy" {
                        let source = match t.sources.len() {
                            0 => "원본 없음".to_string(),
                            1 => short_path(&t.sources[0]),
                            n => format!("{} 외 {}개", short_path(&t.sources[0]), n - 1),
                        };
                        let target = crate::editor::shown_folder(&t.destination, &t.storage_group);
                        ui.add(
                            egui::Label::new(
                                egui::RichText::new(format!(
                                    "{source}  →  {}",
                                    short_path(&target)
                                ))
                                .size(12.)
                                .color(MUTED),
                            )
                            .truncate(),
                        )
                        .on_hover_text(format!("{}\n→ {target}", t.sources.join("\n")));
                    }
                    ui.horizontal_wrapped(|ui| {
                        let next = self
                            .due
                            .get(&t.id)
                            .cloned()
                            .flatten()
                            .filter(|_| t.enabled)
                            .map(|s| date(&s))
                            .unwrap_or_else(|| "-".into());
                        ui.label(
                            egui::RichText::new(format!("다음 {next}"))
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
                                if badge(ui, &label, color)
                                    .on_hover_text(&r.message)
                                    .interact(egui::Sense::click())
                                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                                    .clicked()
                                {
                                    acts.push(Act::History(t.id.clone(), String::new()));
                                }
                            }
                            None => {
                                ui.label(
                                    egui::RichText::new("·  아직 실행 기록 없음")
                                        .size(12.)
                                        .color(MUTED),
                                );
                            }
                        }
                    });
                },
            );
            if wide {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    buttons(ui, acts);
                });
            }
        });
        if !wide {
            ui.horizontal_wrapped(|ui| buttons(ui, acts));
        }
    }
    fn recent_runs(&mut self, ui: &mut egui::Ui, acts: &mut Vec<Act>) {
        card(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new("최근 실행").size(18.).strong());
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.add(secondary("전체 기록 보기 →")).clicked() {
                        acts.push(Act::History(String::new(), String::new()));
                    }
                });
            });
            if self.runs.is_empty() {
                ui.add_space(12.);
                ui.label(
                    egui::RichText::new("첫 백업을 실행하면 여기에 결과가 표시됩니다.")
                        .color(MUTED),
                );
                ui.add_space(12.);
                return;
            }
            run_table(
                ui,
                "recent_runs",
                &self.runs[..self.runs.len().min(6)],
                None,
                |r| {
                    acts.push(Act::History(r.task_id.clone(), String::new()));
                },
            );
        });
    }
    fn delete_dialog(&mut self, ui: &mut egui::Ui) {
        let Some(id) = self.delete_pending.clone() else {
            return;
        };
        let name = self.task_name(&id);
        let mut choice = None;
        egui::Modal::new(egui::Id::new("delete_task")).show(ui.ctx(), |ui| {
            ui.set_width(400.);
            ui.label(title(format!("'{name}' 작업을 삭제할까요?"), 18.));
            ui.label(
                egui::RichText::new(
                    "작업 설정과 예약만 지웁니다. 이미 만든 백업 파일과 실행 기록, 복원 지점은 그대로 남습니다.",
                )
                .color(MUTED),
            );
            ui.add_space(10.);
            ui.horizontal(|ui| {
                if ui.add(danger("작업 삭제")).clicked() {
                    choice = Some(true);
                }
                if ui.add(secondary("취소")).clicked() {
                    choice = Some(false);
                }
            });
        });
        match choice {
            Some(true) => {
                self.delete_pending = None;
                self.message = self
                    .store
                    .delete_task(&id)
                    .map(|_| format!("'{name}' 작업을 삭제했습니다. 백업 파일은 보존됩니다."))
                    .unwrap_or_else(|e| e.to_string());
                self.refresh();
            }
            Some(false) => self.delete_pending = None,
            None => {}
        }
    }
    pub(super) fn page_history(&mut self, ui: &mut egui::Ui) {
        let mut changed = false;
        card(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.label(egui::RichText::new("작업").strong());
                let selected = if self.history_query.task_id.is_empty() {
                    "전체 작업".to_string()
                } else {
                    self.task_name(&self.history_query.task_id)
                };
                egui::ComboBox::from_id_salt("history_task")
                    .width(220.)
                    .selected_text(selected)
                    .show_ui(ui, |ui| {
                        changed |= ui
                            .selectable_value(
                                &mut self.history_query.task_id,
                                String::new(),
                                "전체 작업",
                            )
                            .changed();
                        for t in &self.tasks {
                            changed |= ui
                                .selectable_value(
                                    &mut self.history_query.task_id,
                                    t.id.clone(),
                                    &t.name,
                                )
                                .changed();
                        }
                    });
                ui.add_space(10.);
                for (value, label) in [
                    ("", "전체"),
                    ("problem", "문제만"),
                    ("succeeded", "성공"),
                    ("skipped", "변경 없음"),
                    ("missed", "놓침"),
                ] {
                    if ui
                        .add(choice(label, self.history_query.status == value))
                        .clicked()
                    {
                        self.history_query.status = value.into();
                        changed = true;
                    }
                }
            });
            ui.horizontal_wrapped(|ui| {
                ui.label("기간");
                ui.add(
                    egui::TextEdit::singleline(&mut self.history_query.from)
                        .desired_width(110.)
                        .hint_text("YYYY-MM-DD"),
                );
                ui.label("~");
                ui.add(
                    egui::TextEdit::singleline(&mut self.history_query.to)
                        .desired_width(110.)
                        .hint_text("YYYY-MM-DD"),
                );
                if ui.add(secondary("기간 적용")).clicked() {
                    changed = true;
                }
                for (label, days) in [("오늘", 0), ("7일", 6), ("30일", 29)] {
                    if ui.small_button(label).clicked() {
                        let today = chrono::Local::now().date_naive();
                        self.history_query.from = (today - chrono::Duration::days(days))
                            .format("%Y-%m-%d")
                            .to_string();
                        self.history_query.to = today.format("%Y-%m-%d").to_string();
                        changed = true;
                    }
                }
                if ui.add(secondary("초기화")).clicked() {
                    self.history_query = Default::default();
                    changed = true;
                }
            });
        });
        if changed {
            self.history_view_page = 0;
            self.selected_run = None;
            self.refresh_history();
        }
        ui.add_space(8.);
        let mut picked = None;
        card(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new("실행 결과").size(18.).strong());
                badge(ui, &format!("{}건", self.history_view_total), MUTED);
            });
            if self.history_rows.is_empty() {
                ui.add_space(12.);
                ui.label(egui::RichText::new("조건에 맞는 실행 기록이 없습니다.").color(MUTED));
                ui.add_space(12.);
            } else {
                run_table(
                    ui,
                    "history_table",
                    &self.history_rows,
                    self.selected_run.as_deref(),
                    |r| picked = Some(r.id.clone()),
                );
            }
            if self.history_view_total > everybackup_native::store::PAGE_SIZE
                && crate::ui::pager(ui, &mut self.history_view_page, self.history_view_total)
            {
                self.refresh_history();
            }
        });
        if let Some(id) = picked {
            self.selected_run = if self.selected_run.as_deref() == Some(&id) {
                None
            } else {
                Some(id)
            };
        }
        let Some(r) = self
            .selected_run
            .as_ref()
            .and_then(|id| self.history_rows.iter().find(|r| &r.id == id))
            .cloned()
        else {
            return;
        };
        ui.add_space(8.);
        let mut acts = vec![];
        card(ui, |ui| {
            let (label, color) = run_status(&r);
            ui.horizontal_wrapped(|ui| {
                ui.label(egui::RichText::new(&r.task_name).size(17.).strong());
                badge(ui, &label, color);
                badge(ui, kind(&r.effective_type), MUTED);
            });
            ui.label(
                egui::RichText::new(format!(
                    "{} · 소요 {} · 파일 {}개 · {}",
                    date(&r.started_at),
                    duration(&r),
                    r.files,
                    bytes(r.bytes)
                ))
                .size(12.)
                .color(MUTED),
            );
            let mut message = r.message.clone();
            ui.add(
                egui::TextEdit::multiline(&mut message)
                    .desired_width(f32::INFINITY)
                    .desired_rows(3)
                    .interactive(true),
            );
            ui.horizontal_wrapped(|ui| {
                if r.status == "succeeded"
                    && r.manifest_path.is_some()
                    && ui.add(primary("이 시점 복원")).clicked()
                {
                    acts.push(Act::Restore(r.task_id.clone()));
                }
                if let Some(t) = self.tasks.iter().find(|t| t.id == r.task_id) {
                    if ui.add(secondary("작업 편집")).clicked() {
                        acts.push(Act::Edit(t.clone()));
                    }
                    if ui.add(secondary("다시 실행")).clicked() {
                        acts.push(Act::Run(t.clone()));
                    }
                }
            });
        });
        let restore_this = acts.iter().any(|a| matches!(a, Act::Restore(_)));
        for act in acts {
            self.apply(act);
        }
        if restore_this {
            self.selected_restore = Some(r.clone());
            self.load_restore_detail();
        }
    }
}
/// Shared run table: time, task, type, result, files/size, duration.
fn run_table(
    ui: &mut egui::Ui,
    id: &str,
    rows: &[Run],
    selected: Option<&str>,
    mut pick: impl FnMut(&Run),
) {
    let width = ui.available_width();
    let columns: &[(&str, f32)] = if width > 760. {
        &[
            ("실행 시각", 0.16),
            ("작업", 0.30),
            ("유형", 0.13),
            ("결과", 0.16),
            ("파일 · 용량", 0.15),
            ("소요", 0.10),
        ]
    } else {
        &[("실행 시각", 0.25), ("작업", 0.4), ("결과", 0.35)]
    };
    let usable = (width - 20. * columns.len() as f32).max(200.);
    egui::Grid::new(id)
        .striped(true)
        .num_columns(columns.len())
        .spacing(egui::vec2(20., 10.))
        .show(ui, |ui| {
            for (label, _) in columns {
                ui.label(egui::RichText::new(*label).size(12.).color(MUTED));
            }
            ui.end_row();
            for r in rows {
                let w = |i: usize| usable * columns[i].1;
                let is_selected = selected == Some(r.id.as_str());
                if ui
                    .add_sized(
                        egui::vec2(w(0), 18.),
                        egui::SelectableLabel::new(
                            is_selected,
                            egui::RichText::new(date(&r.started_at)).size(13.),
                        ),
                    )
                    .on_hover_text("자세히 보기")
                    .clicked()
                {
                    pick(r);
                }
                ui.allocate_ui_with_layout(
                    egui::vec2(w(1), 18.),
                    egui::Layout::left_to_right(egui::Align::Center),
                    |ui| {
                        ui.set_width(w(1));
                        ui.add(
                            egui::Label::new(egui::RichText::new(&r.task_name).size(13.))
                                .truncate(),
                        )
                        .on_hover_text(&r.message);
                    },
                );
                if columns.len() > 3 {
                    ui.label(
                        egui::RichText::new(kind(&r.effective_type))
                            .size(12.)
                            .color(MUTED),
                    );
                }
                let (label, color) = run_status(r);
                badge(ui, &label, color).on_hover_text(&r.message);
                if columns.len() > 3 {
                    ui.label(
                        egui::RichText::new(format!("{}개 · {}", r.files, bytes(r.bytes)))
                            .size(12.),
                    );
                    ui.label(egui::RichText::new(duration(r)).size(12.).color(MUTED));
                }
                ui.end_row();
            }
        });
}

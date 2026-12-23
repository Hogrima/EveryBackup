use super::*;
use design::*;
/// A problem found before saving. Blocking issues stop the save; others are advice.
pub(super) struct Issue {
    pub tab: usize,
    pub text: String,
    pub blocking: bool,
}
const STEPS: [&str; 4] = ["무엇을", "어디에", "언제", "고급"];
/// The folder that receives the sets, as text for the screen.
pub(super) fn shown_folder(destination: &str, group: &str) -> String {
    let root = destination.trim().trim_end_matches(['\\', '/']);
    let root = if root.is_empty() {
        "<저장 폴더>"
    } else {
        root
    };
    match group.trim() {
        "" => root.to_string(),
        group => format!("{root}\\{group}"),
    }
}
impl App {
    pub(super) fn editor_issues(&self) -> Vec<Issue> {
        let mut out = vec![];
        let mut add = |tab: usize, text: String, blocking: bool| {
            out.push(Issue {
                tab,
                text,
                blocking,
            })
        };
        if let Err(e) = naming::safe_component(&self.editor.name) {
            add(0, format!("작업 이름: {e}"), true);
        }
        if !self.editor.storage_group.trim().is_empty() {
            if let Err(e) = naming::safe_component(&self.editor.storage_group) {
                add(1, format!("하위 폴더: {e}"), true);
            }
        }
        if self.editor.kind != "dummy" {
            let sources: Vec<&str> = self
                .sources
                .lines()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .collect();
            if sources.is_empty() {
                add(1, "백업할 파일·폴더를 하나 이상 추가하세요.".into(), true);
            }
            for s in &sources {
                if !std::path::Path::new(s).exists() {
                    add(1, format!("지금 찾을 수 없는 원본: {s}"), false);
                }
            }
            for entry in self.excludes.lines().filter(|s| !s.trim().is_empty()) {
                if let Some((blocking, text)) =
                    everybackup_native::exclude::problem(entry, &sources)
                {
                    add(1, text, blocking);
                }
            }
            if self.editor.destination.trim().is_empty() {
                add(1, "백업을 저장할 폴더를 지정하세요.".into(), true);
            } else if !std::path::Path::new(self.editor.destination.trim()).is_dir() {
                add(
                    1,
                    "저장 폴더에 지금 접근할 수 없습니다. 옮겼다면 새 위치를 지정하고, 네트워크 드라이브라면 연결 상태를 확인하세요.".into(),
                    false,
                );
            }
            if self.editor.compression.format != "none"
                && !std::path::Path::new(&self.settings.seven_zip_path).is_file()
            {
                add(
                    1,
                    "7-Zip을 찾을 수 없습니다. 환경설정에서 7z.exe 경로를 지정하세요.".into(),
                    false,
                );
            }
            if self.password != self.password_confirm {
                add(1, "새 비밀번호와 확인이 다릅니다.".into(), true);
            } else if !self.password.is_empty() {
                if let Err(e) = everybackup_native::secret::validate(
                    &self.password,
                    &self.editor.compression.format,
                ) {
                    add(1, e.to_string(), true);
                }
            }
            if self.editor.encryption.is_some() && self.editor.compression.format == "none" {
                add(1, "폴더 형식에서는 비밀번호를 쓸 수 없습니다.".into(), true);
            }
        }
        if let Err(e) =
            everybackup_native::schedule::next(&self.editor.schedule, chrono::Utc::now())
        {
            add(2, format!("예약: {e}"), true);
        }
        if self.editor.enabled && self.editor.schedule["kind"] == "manual" {
            add(
                2,
                "예약이 켜져 있지만 예약 종류가 '수동'입니다.".into(),
                false,
            );
        }
        if !self.editor.enabled && self.editor.schedule["kind"] != "manual" {
            add(
                2,
                "예약 종류를 정했지만 '예약 사용'이 꺼져 있어 자동 실행되지 않습니다.".into(),
                false,
            );
        }
        if self.editor.kind == "incremental"
            && self.editor.full_every == 0
            && !self.editor.daily_first_full
        {
            add(
                2,
                "주기 Full이 없어 증분 체인이 계속 길어집니다.".into(),
                false,
            );
        }
        out
    }
    pub(super) fn save_from_editor(&mut self) -> bool {
        if let Some(i) = self.editor_issues().into_iter().find(|i| i.blocking) {
            self.editor_tab = i.tab;
            self.message = format!("저장하지 못했습니다: {}", i.text);
            return false;
        }
        match self.save_editor() {
            Ok(()) => {
                self.message = format!("'{}' 작업을 저장했습니다.", self.editor.name);
                self.editor_original = self.editor_snapshot();
                self.refresh();
                true
            }
            Err(e) => {
                self.message = format!("저장하지 못했습니다: {e:#}");
                false
            }
        }
    }
    fn editor_actions(&mut self, ui: &mut egui::Ui, issues: &[Issue]) {
        ui.horizontal_wrapped(|ui| {
            for (i, name) in STEPS.iter().enumerate() {
                let selected = self.editor_tab == i;
                // Malgun Gothic has no check-mark glyph: state is shown with colour and ●.
                let (mark, color) = if issues.iter().any(|x| x.tab == i && x.blocking) {
                    ("  ●", egui::Color32::from_rgb(207, 69, 87))
                } else if issues.iter().any(|x| x.tab == i) {
                    ("  ●", egui::Color32::from_rgb(195, 133, 47))
                } else {
                    ("", if selected { ACCENT } else { INK })
                };
                let text = egui::RichText::new(format!("{}  {name}{mark}", i + 1))
                    .color(color)
                    .strong();
                let button = egui::Button::new(text)
                    .fill(if selected {
                        egui::Color32::from_rgb(222, 242, 236)
                    } else {
                        egui::Color32::WHITE
                    })
                    .stroke(egui::Stroke::new(
                        1.0_f32,
                        if selected { ACCENT } else { LINE },
                    ))
                    .min_size(egui::vec2(112., 40.));
                let hover = issues
                    .iter()
                    .filter(|x| x.tab == i)
                    .map(|x| x.text.as_str())
                    .collect::<Vec<_>>()
                    .join("\n");
                let mut r = ui.add(button);
                if !hover.is_empty() {
                    r = r.on_hover_text(hover);
                }
                if r.clicked() {
                    self.editor_tab = i;
                }
            }
            ui.add_space(8.);
            if self.editor_dirty() {
                badge(ui, "저장 안 됨", egui::Color32::from_rgb(195, 133, 47));
            }
            if ui.add(primary("저장")).on_hover_text("Ctrl+S").clicked() && self.save_from_editor()
            {
                self.page = 0;
            }
            if ui.add(secondary("닫기")).clicked() {
                self.go(0);
            }
        });
    }
    pub(super) fn page_editor(&mut self, ui: &mut egui::Ui) {
        let issues = self.editor_issues();
        self.editor_actions(ui, &issues);
        ui.add_space(10.);
        match self.editor_tab {
            0 => self.step_what(ui),
            1 => self.step_where(ui),
            2 => self.step_when(ui),
            _ => self.step_advanced(ui),
        }
        ui.add_space(10.);
        self.editor_preview(ui, &issues);
        ui.add_space(8.);
        ui.horizontal_wrapped(|ui| {
            if self.editor_tab > 0 && ui.add(secondary("← 이전 단계")).clicked() {
                self.editor_tab -= 1;
            }
            if self.editor_tab < 3 && ui.add(secondary("다음 단계 →")).clicked() {
                self.editor_tab += 1;
            }
            if ui.add(primary("저장")).clicked() && self.save_from_editor() {
                self.page = 0;
            }
        });
    }
    /// Live summary that ties the steps together: final path, inner layout,
    /// protection, schedule and the next runs.
    fn editor_preview(&mut self, ui: &mut egui::Ui, issues: &[Issue]) {
        let jump = std::cell::Cell::new(None);
        egui::Frame::new()
            .fill(egui::Color32::from_rgb(232, 242, 250))
            .corner_radius(9)
            .inner_margin(15)
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(
                    egui::RichText::new("이 작업이 만들 백업")
                        .size(13.)
                        .strong(),
                );
                if self.editor.kind == "dummy" {
                    ui.label("파일 없이 이벤트만 실행합니다.");
                } else {
                    let kind = if self.editor.kind == "full" {
                        "full"
                    } else {
                        &self.editor.kind
                    };
                    match naming::format_name(
                        &self.editor.name,
                        &chrono::Utc::now().to_rfc3339(),
                        kind,
                        &self.editor.compression.format,
                    ) {
                        Ok(name) => {
                            ui.label(
                                egui::RichText::new(format!(
                                    "{}\\{name}",
                                    shown_folder(
                                        &self.editor.destination,
                                        &self.editor.storage_group
                                    )
                                ))
                                .size(14.)
                                .strong(),
                            );
                        }
                        Err(e) => {
                            ui.colored_label(egui::Color32::from_rgb(189, 71, 80), e.to_string());
                        }
                    }
                    ui.label(
                        egui::RichText::new(format!(
                            "{} · {}{}",
                            layout_example(&self.editor),
                            match self.editor.compression.format.as_str() {
                                "none" => "폴더 그대로".to_string(),
                                f => format!("{f} 압축 수준 {}", self.editor.compression.level),
                            },
                            if self.editor.encryption.is_some() || !self.password.is_empty() {
                                " · 비밀번호 보호"
                            } else {
                                ""
                            }
                        ))
                        .size(12.)
                        .color(MUTED),
                    );
                    if self.editor.kind != "full" {
                        ui.label(
                            egui::RichText::new(
                                "첫 실행과 백업 설정 변경 후 첫 실행은 Full로 만들어집니다.",
                            )
                            .size(12.)
                            .color(MUTED),
                        );
                    }
                }
                ui.add_space(4.);
                let schedule = everybackup_native::schedule::describe(&self.editor.schedule);
                let upcoming = everybackup_native::schedule::upcoming(
                    &self.editor.schedule,
                    chrono::Utc::now(),
                    3,
                );
                let when = match (&upcoming, self.editor.enabled) {
                    (_, false) => "예약 꺼짐 · 수동 실행".to_string(),
                    (Ok(v), true) if !v.is_empty() => format!(
                        "{schedule} · 다음 {}",
                        v.iter()
                            .map(|t| t
                                .with_timezone(&chrono::Local)
                                .format("%m.%d %H:%M")
                                .to_string())
                            .collect::<Vec<_>>()
                            .join(", ")
                    ),
                    (Ok(_), true) => format!("{schedule} · 예정된 실행 없음"),
                    (Err(e), true) => format!("예약 오류: {e}"),
                };
                ui.label(egui::RichText::new(format!("⏱ {when}")).size(13.));
                if !issues.is_empty() {
                    ui.add_space(6.);
                    for issue in issues {
                        ui.horizontal_wrapped(|ui| {
                            let color = if issue.blocking {
                                egui::Color32::from_rgb(189, 71, 80)
                            } else {
                                egui::Color32::from_rgb(170, 110, 30)
                            };
                            ui.colored_label(
                                color,
                                format!(
                                    "{} {}",
                                    if issue.blocking {
                                        "저장 불가 ·"
                                    } else {
                                        "확인 ·"
                                    },
                                    issue.text
                                ),
                            );
                            if self.editor_tab != issue.tab
                                && ui
                                    .small_button(format!("{}단계로", issue.tab + 1))
                                    .clicked()
                            {
                                jump.set(Some(issue.tab));
                            }
                        });
                    }
                }
            });
        if let Some(tab) = jump.get() {
            self.editor_tab = tab;
        }
    }
    fn step_what(&mut self, ui: &mut egui::Ui) {
        card(ui, |ui| {
            heading(
                ui,
                "무엇을 백업할까요?",
                "작업 이름과 백업 방식을 정하세요. 이름은 백업 파일명 앞부분에만 쓰이고, 폴더는 만들지 않습니다.",
            );
            field(
                ui,
                "작업 이름",
                &mut self.editor.name,
                "예: 안치관리, 사무국",
            );
            ui.add_space(12.);
            ui.label(egui::RichText::new("백업 방식").strong());
            for (value, label, help) in [
                (
                    "incremental",
                    "증분 (Incremental) · 권장",
                    "직전 백업 이후 바뀐 파일만 보관합니다. 매시간·매일 백업에 적합합니다.",
                ),
                (
                    "differential",
                    "차등 (Differential)",
                    "마지막 Full 이후 바뀐 파일을 보관합니다. 복원이 단순합니다.",
                ),
                (
                    "full",
                    "전체 (Full)",
                    "매번 모든 파일을 새 세트에 보관합니다.",
                ),
                (
                    "dummy",
                    "이벤트만 (Dummy)",
                    "파일 없이 지정한 프로그램·서비스 이벤트만 실행합니다.",
                ),
            ] {
                let selected = self.editor.kind == value;
                let r = egui::Frame::new()
                    .fill(if selected {
                        egui::Color32::from_rgb(237, 249, 245)
                    } else {
                        egui::Color32::WHITE
                    })
                    .stroke(egui::Stroke::new(
                        1.0_f32,
                        if selected { ACCENT } else { LINE },
                    ))
                    .corner_radius(9)
                    .inner_margin(12)
                    .show(ui, |ui| {
                        ui.set_min_width(ui.available_width());
                        ui.horizontal_wrapped(|ui| {
                            if ui
                                .radio(selected, egui::RichText::new(label).strong())
                                .clicked()
                            {
                                self.editor.kind = value.into();
                            }
                            ui.label(egui::RichText::new(help).size(12.).color(MUTED));
                        });
                    })
                    .response
                    .interact(egui::Sense::click());
                if r.clicked() {
                    self.editor.kind = value.into();
                }
            }
            if self.editor.kind == "dummy" {
                ui.add_space(10.);
                field(
                    ui,
                    "이력에 남길 메시지",
                    &mut self.editor.dummy_message,
                    "이벤트 실행 목적을 적어 주세요",
                );
            }
        });
    }
    fn step_where(&mut self, ui: &mut egui::Ui) {
        card(ui, |ui| {
            heading(
                ui,
                "원본과 저장 위치",
                "원본 파일은 변경하지 않습니다. 원본과 저장 위치는 서로 겹치면 안 됩니다.",
            );
            ui.label(egui::RichText::new("백업할 파일 / 폴더").strong());
            ui.add(
                egui::TextEdit::multiline(&mut self.sources)
                    .desired_width(f32::INFINITY)
                    .desired_rows(3)
                    .margin(egui::vec2(12., 10.))
                    .hint_text("한 줄에 경로 하나 · 아래 버튼으로 추가할 수 있습니다"),
            );
            ui.horizontal_wrapped(|ui| {
                if ui.add(secondary("+ 폴더 추가")).clicked() {
                    if let Some(p) = rfd::FileDialog::new().pick_folder() {
                        self.add_source(p);
                    }
                }
                if ui.add(secondary("+ 파일 추가")).clicked() {
                    if let Some(paths) = rfd::FileDialog::new().pick_files() {
                        for p in paths {
                            self.add_source(p);
                        }
                    }
                }
                ui.checkbox(&mut self.editor.recursive, "하위 폴더 포함");
            });
            ui.add_space(14.);
            ui.label(egui::RichText::new("백업 저장 폴더").strong());
            ui.horizontal(|ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut self.editor.destination)
                        .desired_width((ui.available_width() - 110.).max(120.))
                        .margin(egui::vec2(12., 8.))
                        .hint_text("예: \\\\서버\\BackUp 또는 E:\\백업"),
                );
                if ui.add(secondary("찾아보기")).clicked() {
                    if let Some(p) = rfd::FileDialog::new().pick_folder() {
                        self.editor.destination = p.to_string_lossy().into();
                    }
                }
            });
            ui.add_space(10.);
            field(
                ui,
                "하위 폴더 (선택)",
                &mut self.editor.storage_group,
                "비우면 위 폴더에 바로 저장 · 예: 사무국full",
            );
            ui.label(
                egui::RichText::new("작업 이름을 바꿔도 저장 위치는 바뀌지 않습니다. 저장 위치를 바꾸면 다음 백업은 Full로 시작하며, 이전 백업을 새 위치로 옮겨 두었으면 자동으로 찾아 연결합니다.")
                    .size(12.)
                    .color(MUTED),
            );
        });
        ui.add_space(8.);
        card(ui, |ui| self.edit_excludes(ui));
        ui.add_space(8.);
        card(ui, |ui| {
            heading(
                ui,
                "보관 형식",
                "압축하면 비밀번호를 걸 수 있습니다. 압축에는 7-Zip이 필요합니다.",
            );
            ui.horizontal_wrapped(|ui| {
                for (value, label) in [
                    ("none", "폴더 그대로"),
                    ("zip", "ZIP 압축"),
                    ("7z", "7z 압축 (권장)"),
                ] {
                    if ui
                        .add(design::choice(
                            label,
                            self.editor.compression.format == value,
                        ))
                        .clicked()
                    {
                        self.editor.compression.format = value.into();
                    }
                }
            });
            if self.editor.compression.format != "none" {
                ui.add(
                    egui::Slider::new(&mut self.editor.compression.level, 0..=9)
                        .text("압축 수준 (높을수록 작고 느림)"),
                );
            }
            ui.add_space(8.);
            option(
                ui,
                "세트 내부 구조",
                &mut self.editor.payload_layout,
                &[
                    (
                        "auto",
                        "기존 Cobian 방식 (폴더=내용부터, 압축=폴더 이름부터)",
                    ),
                    ("contents", "원본 폴더 안의 내용부터"),
                    ("rootFolder", "원본 폴더 이름부터"),
                    ("everybackup", "에브리백업 2.0 구형 (data/s000 + manifest)"),
                ],
            );
        });
        ui.add_space(8.);
        card(ui, |ui| self.edit_password(ui));
    }
    fn add_exclude(&mut self, entry: &str) {
        let entry = entry.trim();
        let same = |line: &str| line.trim().eq_ignore_ascii_case(entry);
        if entry.is_empty() || self.excludes.lines().any(same) {
            return;
        }
        if !self.excludes.is_empty() && !self.excludes.ends_with('\n') {
            self.excludes.push('\n');
        }
        self.excludes.push_str(entry);
    }
    fn edit_excludes(&mut self, ui: &mut egui::Ui) {
        heading(
            ui,
            "제외할 파일 · 폴더",
            "여기 적은 항목은 백업하지 않습니다. 원본 파일은 그대로 둡니다.",
        );
        // Start the pickers inside the first source: only paths below a source matter.
        let first = self.sources.lines().map(str::trim).find(|s| !s.is_empty());
        let start = first.map(PathBuf::from).filter(|p| p.is_dir());
        let dialog = || match &start {
            Some(p) => rfd::FileDialog::new().set_directory(p),
            None => rfd::FileDialog::new(),
        };
        ui.horizontal_wrapped(|ui| {
            if ui.add(secondary("+ 제외 폴더 선택")).clicked() {
                for p in dialog().pick_folders().unwrap_or_default() {
                    self.add_exclude(&p.to_string_lossy());
                }
            }
            if ui.add(secondary("+ 제외 파일 선택")).clicked() {
                for p in dialog().pick_files().unwrap_or_default() {
                    self.add_exclude(&p.to_string_lossy());
                }
            }
        });
        ui.add_space(6.);
        ui.label(egui::RichText::new("이름으로 제외").strong());
        ui.horizontal_wrapped(|ui| {
            ui.radio_value(&mut self.exclude_folder, false, "파일 이름");
            ui.radio_value(&mut self.exclude_folder, true, "폴더 이름");
            let hint = if self.exclude_folder {
                "예: node_modules, 임시*"
            } else {
                "예: *.tmp, ~$*"
            };
            let r = ui.add(
                egui::TextEdit::singleline(&mut self.exclude_input)
                    .desired_width(220.)
                    .margin(egui::vec2(10., 7.))
                    .hint_text(hint),
            );
            let enter = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            if ui.add(secondary("추가")).clicked() || enter {
                let mut entry = self.exclude_input.trim().to_string();
                if self.exclude_folder && !entry.is_empty() && !entry.ends_with(['\\', '/']) {
                    entry.push('\\');
                }
                self.add_exclude(&entry);
                self.exclude_input.clear();
            }
        });
        ui.horizontal_wrapped(|ui| {
            ui.label(egui::RichText::new("자주 쓰는 항목").size(12.).color(MUTED));
            for (label, entries) in [
                ("임시 파일", &["*.tmp", "*.temp", "~$*"][..]),
                ("Access 잠금 파일", &["*.laccdb", "*.ldb"][..]),
                ("Thumbs.db 등", &["Thumbs.db", "desktop.ini"][..]),
                ("node_modules", &["node_modules\\"][..]),
            ] {
                if ui
                    .small_button(label)
                    .on_hover_text(entries.join(", "))
                    .clicked()
                {
                    for e in entries {
                        self.add_exclude(e);
                    }
                }
            }
        });
        let entries: Vec<String> = self
            .excludes
            .lines()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect();
        ui.add_space(4.);
        if entries.is_empty() {
            ui.label(egui::RichText::new("제외 항목 없음").size(12.).color(MUTED));
        }
        let mut remove = None;
        for (i, entry) in entries.iter().enumerate() {
            ui.separator();
            ui.horizontal(|ui| {
                if ui.small_button("삭제").clicked() {
                    remove = Some(i);
                }
                ui.label(
                    egui::RichText::new(everybackup_native::exclude::describe(entry))
                        .size(12.)
                        .color(MUTED),
                );
                ui.add(egui::Label::new(entry).truncate())
                    .on_hover_text(entry);
            });
        }
        if let Some(i) = remove {
            let mut left = entries.clone();
            left.remove(i);
            self.excludes = left.join("\n");
        }
        if self
            .tasks
            .iter()
            .any(|t| t.id == self.editor.id && t.excludes != entries)
        {
            ui.label(
                egui::RichText::new("제외 항목을 바꾸면 다음 백업은 Full로 새로 시작합니다. 이전 백업에 든 파일은 지워지지 않습니다.")
                    .size(12.)
                    .color(egui::Color32::from_rgb(170, 110, 30)),
            );
        }
    }
    fn step_when(&mut self, ui: &mut egui::Ui) {
        card(ui, |ui| {
            heading(
                ui,
                "언제 실행할까요?",
                "PC에 로그인하고 에브리백업이 실행 중(트레이 포함)일 때 예약이 동작합니다.",
            );
            ui.checkbox(
                &mut self.editor.enabled,
                egui::RichText::new("예약 사용").strong(),
            );
            ui.add_space(6.);
            self.edit_schedule(ui);
        });
        ui.add_space(8.);
        card(ui, |ui| {
            heading(
                ui,
                "전체(Full) 백업 주기",
                "증분이 길게 이어지면 복원에 모든 세트가 필요합니다. 주기적으로 Full을 만들면 안전합니다.",
            );
            ui.checkbox(
                &mut self.editor.daily_first_full,
                "매일 첫 실행은 Full로 만들기",
            );
            ui.add(
                egui::DragValue::new(&mut self.editor.full_every)
                    .range(0..=1_000_000)
                    .prefix("성공한 백업 ")
                    .suffix("회마다 Full (0 = 사용 안 함)"),
            );
        });
    }
    fn step_advanced(&mut self, ui: &mut egui::Ui) {
        card(ui, |ui| {
            heading(
                ui,
                "사용 중인 파일",
                "업무 중 열려 있는 파일(Access 백엔드 등)을 어떻게 다룰지 정합니다.",
            );
            option(
                ui,
                "열 수 없는 파일",
                &mut self.editor.file_errors,
                &[
                    ("skip", "건너뛰고 경고 기록 (이전 백업본 유지)"),
                    ("fail", "백업 전체를 실패 처리"),
                ],
            );
            ui.label(
                egui::RichText::new("공유 모드로 열린 파일은 복사 시점 상태 그대로 백업합니다. 전용 모드로 잠긴 파일만 이 설정을 따릅니다.")
                    .size(12.)
                    .color(MUTED),
            );
            ui.add_space(6.);
            ui.label(
                egui::RichText::new("내용으로 변경을 확인할 파일 (한 줄에 패턴 하나)").strong(),
            );
            ui.add(
                egui::TextEdit::multiline(&mut self.content_check)
                    .desired_rows(2)
                    .hint_text("*.accdb"),
            );
            ui.checkbox(
                &mut self.editor.skip_unchanged,
                "바뀐 파일이 없으면 빈 세트를 만들지 않기",
            );
        });
        ui.add_space(8.);
        card(ui, |ui| {
            heading(
                ui,
                "보관 정책",
                "오래된 세트는 영구 삭제하지 않고 격리합니다. 고정한 시점과 필요한 조상은 보호됩니다.",
            );
            self.edit_retention(ui);
        });
        ui.add_space(8.);
        card(ui, |ui| {
            heading(
                ui,
                "파일 필터",
                "정규식·크기·날짜로 더 세밀하게 고릅니다. 폴더와 파일 제외는 2단계에서 설정하세요.",
            );
            self.edit_filters(ui);
        });
        ui.add_space(8.);
        card(ui, |ui| {
            heading(
                ui,
                "프로그램 이벤트",
                "백업 전후의 프로그램 실행과 서비스 제어를 설정하세요.",
            );
            self.edit_events(ui);
        });
    }
}
fn layout_example(t: &Task) -> String {
    let source = t
        .sources
        .first()
        .and_then(|s| std::path::Path::new(s).file_name())
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "원본폴더".into());
    let layout = everybackup_native::engine::resolved_layout(t);
    let inside = match layout {
        "contents" => "문서.xlsx".to_string(),
        "rootFolder" => format!("{source}\\문서.xlsx"),
        _ => "data\\s000\\문서.xlsx + manifest.json".to_string(),
    };
    format!("세트 내부 예: {inside}   (원본: …\\{source}\\문서.xlsx)")
}
impl App {
    fn edit_password(&mut self, ui: &mut egui::Ui) {
        heading(
            ui,
            "압축 비밀번호",
            "비밀번호는 Windows 계정 보호(DPAPI)로 암호화해 저장하며 명령줄·로그에 남기지 않습니다.",
        );
        if self.editor.compression.format == "none" {
            ui.label(
                egui::RichText::new("폴더 그대로 보관할 때는 비밀번호를 사용할 수 없습니다. ZIP 또는 7z를 선택하세요.")
                    .size(12.)
                    .color(MUTED),
            );
            return;
        }
        ui.label(if self.editor.encryption.is_some() {
            "현재: 비밀번호 사용 중 · 새로 입력하면 이후 세트부터 바뀝니다 (이전 세트는 기존 비밀번호로 복원)."
        } else {
            "현재: 비밀번호 없음"
        });
        ui.horizontal_wrapped(|ui| {
            ui.label("새 비밀번호");
            ui.add(
                egui::TextEdit::singleline(&mut self.password)
                    .password(true)
                    .desired_width(200.),
            );
            ui.label("확인");
            ui.add(
                egui::TextEdit::singleline(&mut self.password_confirm)
                    .password(true)
                    .desired_width(200.),
            );
        });
        if self.editor.compression.format == "zip" {
            ui.label(
                egui::RichText::new("ZIP은 AES-256으로 암호화합니다. 파일 이름은 보호되지 않으며 비밀번호는 영문·숫자·기호만 가능합니다.")
                    .size(12.)
                    .color(MUTED),
            );
        }
        if let Some(e) = &mut self.editor.encryption {
            if self.editor.compression.format == "7z" {
                ui.checkbox(
                    &mut e.encrypt_names,
                    "파일 이름도 암호화 (-mhe · 기존 Cobian 세트는 사용 안 함)",
                );
            }
            if ui
                .add(crate::design::danger("비밀번호 사용 해제"))
                .clicked()
            {
                self.editor.encryption = None;
                self.password.clear();
                self.password_confirm.clear();
            }
        }
    }
    fn save_editor(&mut self) -> anyhow::Result<()> {
        let lines = |text: &str| -> Vec<String> {
            text.lines()
                .filter(|s| !s.trim().is_empty())
                .map(|s| s.trim().into())
                .collect()
        };
        self.editor.sources = lines(&self.sources);
        self.editor.excludes = lines(&self.excludes);
        self.editor.content_check = lines(&self.content_check);
        let dates = lines(&self.skip_dates);
        if let Some(map) = self.editor.schedule.as_object_mut() {
            if dates.is_empty() {
                map.remove("skipDates");
            } else {
                map.insert("skipDates".into(), json!(dates));
            }
        }
        let format = self.editor.compression.format.clone();
        if !self.password.is_empty() || !self.password_confirm.is_empty() {
            if self.password != self.password_confirm {
                anyhow::bail!("비밀번호와 확인이 다릅니다.")
            }
            everybackup_native::secret::validate(&self.password, &format)?;
            let id = self.store.save_secret(&self.password)?;
            let names = self
                .editor
                .encryption
                .as_ref()
                .is_some_and(|e| e.encrypt_names);
            self.editor.encryption = Some(Encryption {
                secret_id: id,
                encrypt_names: names && format == "7z",
            });
        } else if let Some(e) = &self.editor.encryption {
            if format == "none" {
                anyhow::bail!("폴더 형식에서는 비밀번호를 쓸 수 없습니다. 비밀번호 사용을 해제하거나 압축 형식을 선택하세요.")
            }
            everybackup_native::secret::validate(&self.store.secret(&e.secret_id)?, &format)?;
        }
        if let Some(e) = &mut self.editor.encryption {
            if format != "7z" {
                e.encrypt_names = false;
            }
        }
        self.editor.updated_at = chrono::Utc::now().to_rfc3339();
        self.store.save_scheduled_task(&self.editor)?;
        self.password.clear();
        self.password_confirm.clear();
        Ok(())
    }
}

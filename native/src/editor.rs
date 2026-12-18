use super::*;
use design::*;
impl App {
    pub(super) fn page_editor(&mut self, ui: &mut egui::Ui) {
        ui.horizontal_wrapped(|ui| {
            for (i, name) in ["기본 정보", "저장 위치", "자동 예약", "고급 옵션"]
                .iter()
                .enumerate()
            {
                let selected = self.editor_tab == i;
                if ui
                    .add(
                        egui::Button::new(
                            egui::RichText::new(format!("{}  {name}", i + 1))
                                .color(if selected { ACCENT } else { MUTED })
                                .strong(),
                        )
                        .fill(if selected {
                            egui::Color32::from_rgb(222, 242, 236)
                        } else {
                            egui::Color32::WHITE
                        })
                        .stroke(egui::Stroke::new(
                            1.0_f32,
                            if selected { ACCENT } else { LINE },
                        ))
                        .min_size(egui::vec2(140., 43.)),
                    )
                    .clicked()
                {
                    self.editor_tab = i;
                }
            }
        });
        ui.add_space(10.);
        // Editing is allowed while a backup runs: the running job keeps its own copy.
        ui.vertical(|ui| {
            match self.editor_tab {
                0 => card(ui, |ui| {
                    heading(
                        ui,
                        "어떤 백업을 만들까요?",
                        "이름과 백업 방식을 정하세요. 첫 데이터 백업은 항상 Full로 시작합니다.",
                    );
                    field(
                        ui,
                        "작업 이름",
                        &mut self.editor.name,
                        "예: 업무 문서, 가족 사진",
                    );
                    ui.add_space(8.);
                    field(
                        ui,
                        "저장 그룹",
                        &mut self.editor.storage_group,
                        "비우면 작업명 사용 · 예: 서류관리Full",
                    );
                    ui.label(
                        egui::RichText::new("백업 루트 안에서 작업을 묶어 보관하는 폴더입니다.")
                            .size(12.)
                            .color(MUTED),
                    );
                    ui.add_space(12.);
                    ui.label(egui::RichText::new("백업 방식").strong());
                    for (value, label, help) in [
                        (
                            "full",
                            "Full · 전체 백업",
                            "선택한 모든 파일을 새 세트에 보관합니다.",
                        ),
                        (
                            "incremental",
                            "Incremental · 증분 백업",
                            "직전 성공 백업 이후 달라진 파일을 보관합니다.",
                        ),
                        (
                            "differential",
                            "Differential · 차등 백업",
                            "마지막 Full 이후 달라진 파일을 보관합니다.",
                        ),
                        (
                            "dummy",
                            "Dummy · 이벤트만 실행",
                            "파일 없이 지정한 프로그램 이벤트만 실행합니다.",
                        ),
                    ] {
                        let selected = self.editor.kind == value;
                        egui::Frame::new()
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
                            });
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
                }),
                1 => {
                    card(ui, |ui| {
                        heading(
                            ui,
                            "원본과 저장 위치",
                            "원본 파일은 변경하지 않습니다. 서로 겹치지 않는 경로를 선택하세요.",
                        );
                        ui.label(egui::RichText::new("백업할 파일 / 폴더").strong());
                        ui.add(
                            egui::TextEdit::multiline(&mut self.sources)
                                .desired_width(f32::INFINITY)
                                .desired_rows(4)
                                .margin(egui::vec2(12., 10.))
                                .hint_text("한 줄에 파일 또는 폴더 경로 하나"),
                        );
                        ui.horizontal_wrapped(|ui| {
                            if ui.add(crate::design::secondary("+ 폴더 추가")).clicked() {
                                if let Some(p) = rfd::FileDialog::new().pick_folder() {
                                    self.add_source(p);
                                }
                            }
                            if ui.add(crate::design::secondary("+ 파일 추가")).clicked() {
                                if let Some(paths) = rfd::FileDialog::new().pick_files() {
                                    for p in paths {
                                        self.add_source(p);
                                    }
                                }
                            }
                            ui.checkbox(&mut self.editor.recursive, "하위 폴더 포함");
                        });
                        ui.add_space(14.);
                        field(
                            ui,
                            "백업 저장 루트",
                            &mut self.editor.destination,
                            "외장 드라이브 또는 별도 백업 폴더",
                        );
                        if ui
                            .add(crate::design::secondary("저장 폴더 찾아보기"))
                            .clicked()
                        {
                            if let Some(p) = rfd::FileDialog::new().pick_folder() {
                                self.editor.destination = p.to_string_lossy().into();
                            }
                        }
                    });
                    ui.add_space(8.);
                    card(ui, |ui| {
                        heading(
                            ui,
                            "파일 보관 형식",
                            "압축 파일을 사용할 때는 환경설정에 7-Zip 경로가 필요합니다.",
                        );
                        ui.horizontal_wrapped(|ui| {
                            for (value, label) in [
                                ("none", "폴더 그대로"),
                                ("zip", "ZIP 압축"),
                                ("7z", "7z 압축"),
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
                                    .text("압축 수준"),
                            );
                        }
                    });
                    ui.add_space(8.);
                    card(ui, |ui| {
                        heading(
                            ui,
                            "세트 내부 구조",
                            "기존 Cobian 백업과 같은 구조로 저장하면 그대로 교체할 수 있습니다.",
                        );
                        option(
                            ui,
                            "내부 배치",
                            &mut self.editor.payload_layout,
                            &[
                                ("auto", "기존 Cobian 방식 (폴더=내용부터, 압축=폴더 이름부터)"),
                                ("contents", "원본 폴더 안의 내용부터"),
                                ("rootFolder", "원본 폴더 이름부터"),
                                ("everybackup", "에브리백업 2.0 구형 (data/s000 + manifest)"),
                            ],
                        );
                        ui.label(
                            egui::RichText::new(layout_example(&self.editor))
                                .size(12.)
                                .color(MUTED),
                        );
                    });
                    ui.add_space(8.);
                    card(ui, |ui| self.edit_password(ui));
                }
                2 => card(ui, |ui| {
                    heading(
                        ui,
                        "백업을 자동으로 실행하세요",
                        "PC에 로그인하고 앱이 실행 중일 때 예약이 동작합니다.",
                    );
                    ui.checkbox(&mut self.editor.enabled, "이 작업의 예약 활성화");
                    ui.add_space(10.);
                    self.edit_schedule(ui);
                    ui.add_space(12.);
                    ui.label(egui::RichText::new("주기적으로 전체 백업 만들기").strong());
                    ui.add(
                        egui::DragValue::new(&mut self.editor.full_every)
                            .range(0..=1_000_000)
                            .prefix("성공 데이터 백업 ")
                            .suffix("회마다 Full · 0 = 사용 안 함"),
                    );
                    ui.checkbox(
                        &mut self.editor.daily_first_full,
                        "매일 첫 실행은 Full로 만들기 (증분 체인이 하루를 넘지 않음)",
                    );
                    if self.editor.kind == "incremental"
                        && self.editor.full_every == 0
                        && !self.editor.daily_first_full
                    {
                        ui.colored_label(
                            egui::Color32::from_rgb(195, 133, 47),
                            "주기 Full이 없으면 증분 체인이 계속 길어집니다. 복원 시 첫 Full부터 모든 증분이 필요하며, 중간 세트 하나가 손상되면 이후 시점을 복원할 수 없습니다.",
                        );
                    }
                }),
                _ => {
                    card(ui, |ui| {
                        heading(
                            ui,
                            "읽을 수 없는 파일",
                            "업무 중 열려 있거나 복사 도중 바뀐 파일의 처리 방법입니다.",
                        );
                        option(
                            ui,
                            "처리 방법",
                            &mut self.editor.file_errors,
                            &[
                                ("skip", "건너뛰고 경고 기록 (이전 백업본 유지)"),
                                ("fail", "백업 전체를 실패 처리"),
                            ],
                        );
                        ui.label(
                            egui::RichText::new("건너뛴 파일은 직전 백업본을 복원 지점에 유지하고 다음 실행에서 다시 시도합니다. Windows 볼륨 섀도 복사(VSS)는 아직 지원하지 않습니다.")
                                .size(12.)
                                .color(MUTED),
                        );
                        ui.add_space(6.);
                        ui.label(egui::RichText::new("열어 둔 채 쓰는 파일 (내용으로 변경 확인)").strong());
                        ui.label(
                            egui::RichText::new("Access 백엔드처럼 계속 열려 있는 파일은 수정 시각이 늦게 바뀔 수 있어 매번 내용을 비교합니다. 열려 있어도 공유 모드라면 복사 시점의 상태 그대로 백업합니다. 한 줄에 파일 이름 패턴 하나.")
                                .size(12.)
                                .color(MUTED),
                        );
                        ui.add(
                            egui::TextEdit::multiline(&mut self.content_check)
                                .desired_rows(3)
                                .hint_text("*.accdb"),
                        );
                        ui.add_space(6.);
                        ui.checkbox(
                            &mut self.editor.skip_unchanged,
                            "변경된 파일이 없으면 빈 세트를 만들지 않기",
                        );
                    });
                    ui.add_space(8.);
                    card(ui, |ui| {
                        heading(
                            ui,
                            "보관 정책",
                            "오래된 백업은 격리하며, 고정한 복원 지점과 필요한 조상을 보호합니다.",
                        );
                        self.edit_retention(ui);
                    });
                    ui.add_space(8.);
                    card(ui, |ui| {
                        heading(ui, "파일 필터", "필요한 파일만 포함하거나 제외하세요.");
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
            ui.add_space(10.);
            if self.editor.kind != "dummy" {
                egui::Frame::new()
                    .fill(egui::Color32::from_rgb(232, 242, 250))
                    .corner_radius(9)
                    .inner_margin(15)
                    .show(ui, |ui| {
                        ui.label(
                            egui::RichText::new("생성될 파일명 예시")
                                .size(12.)
                                .color(MUTED),
                        );
                        match naming::format_name(
                            &self.editor.name,
                            &chrono::Utc::now().to_rfc3339(),
                            &self.editor.kind,
                            &self.editor.compression.format,
                        ) {
                            Ok(name) => {
                                ui.label(egui::RichText::new(name).size(14.).strong());
                            }
                            Err(e) => {
                                ui.colored_label(
                                    egui::Color32::from_rgb(189, 71, 80),
                                    e.to_string(),
                                );
                            }
                        }
                    });
            }
            ui.add_space(8.);
            ui.horizontal_wrapped(|ui| {
                if ui.add(primary("설정 저장")).clicked() {
                    match self.save_editor() {
                        Ok(()) => {
                            self.message = "백업 작업을 저장했습니다.".into();
                            self.refresh();
                            self.page = 0;
                        }
                        Err(e) => self.message = format!("{e:#}"),
                    }
                }
                if self.editor_tab > 0 && ui.add(crate::design::secondary("이전 단계")).clicked()
                {
                    self.editor_tab -= 1;
                }
                if self.editor_tab < 3 && ui.add(crate::design::secondary("다음 단계 →")).clicked()
                {
                    self.editor_tab += 1;
                }
                if ui.add(crate::design::secondary("대시보드로")).clicked() {
                    self.page = 0;
                }
            });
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

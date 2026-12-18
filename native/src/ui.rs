use super::*;
use everybackup_native::store::{RunQuery, PAGE_SIZE};
pub(super) fn pager(ui: &mut egui::Ui, page: &mut usize, total: usize) -> bool {
    let mut changed = false;
    let pages = total.div_ceil(PAGE_SIZE).max(1);
    ui.horizontal(|ui| {
        if ui
            .add_enabled(*page > 0, crate::design::secondary("이전"))
            .clicked()
        {
            *page -= 1;
            changed = true;
        }
        ui.label(format!("{} / {} 페이지 · {}건", *page + 1, pages, total));
        if ui
            .add_enabled(*page + 1 < pages, crate::design::secondary("다음"))
            .clicked()
        {
            *page += 1;
            changed = true;
        }
    });
    changed
}
impl App {
    pub(super) fn refresh_restore(&mut self) {
        let q = RunQuery {
            text: self.query.clone(),
            from: self.date_from.clone(),
            to: self.date_to.clone(),
            restore_only: true,
        };
        match self.store.run_page(&q, self.restore_page) {
            Ok((rows, n)) => {
                self.restore_points = rows;
                self.restore_total = n;
            }
            Err(e) => {
                self.restore_points.clear();
                self.restore_total = 0;
                self.message = format!("복원 검색: {e}");
            }
        }
    }
    pub(super) fn add_source(&mut self, p: PathBuf) {
        if !self.sources.is_empty() {
            self.sources.push('\n')
        }
        self.sources.push_str(&p.to_string_lossy());
    }
    pub(super) fn edit_schedule(&mut self, ui: &mut egui::Ui) {
        egui::CollapsingHeader::new("예약")
            .default_open(true)
            .show(ui, |ui| {
                let mut kind = self.editor.schedule["kind"]
                    .as_str()
                    .unwrap_or("manual")
                    .to_string();
                option(
                    ui,
                    "예약 종류",
                    &mut kind,
                    &[
                        ("manual", "수동"),
                        ("once", "한 번"),
                        ("interval", "간격"),
                        ("daily", "매일"),
                        ("weekly", "매주"),
                        ("monthly", "매월"),
                        ("yearly", "매년"),
                    ],
                );
                self.editor.schedule["kind"] = json!(kind);
                match kind.as_str() {
                    "once" => valtext(
                        ui,
                        "일시 (예: 2026-11-08T21:00:00+09:00)",
                        &mut self.editor.schedule,
                        "at",
                    ),
                    "interval" => {
                        let mut n = self.editor.schedule["minutes"].as_u64().unwrap_or(60);
                        ui.add(
                            egui::DragValue::new(&mut n)
                                .range(1..=525600)
                                .prefix("분 간격 "),
                        );
                        self.editor.schedule["minutes"] = json!(n);
                        let mut window = self.editor.schedule.get("startTime").is_some();
                        if ui
                            .checkbox(&mut window, "매일 정해진 시간대 안에서만 실행")
                            .changed()
                        {
                            if window {
                                self.editor.schedule["startTime"] = json!("09:00");
                                self.editor.schedule["endTime"] = json!("18:00");
                            } else if let Some(map) = self.editor.schedule.as_object_mut() {
                                map.remove("startTime");
                                map.remove("endTime");
                            }
                        }
                        if window {
                            valtext(ui, "시작 HH:mm", &mut self.editor.schedule, "startTime");
                            valtext(
                                ui,
                                "종료 HH:mm (시작보다 늦어야 함)",
                                &mut self.editor.schedule,
                                "endTime",
                            );
                        } else {
                            ui.label(
                                "구형 간격과 동일하게 실행 후 경과 시간을 기준으로 계산합니다.",
                            );
                        }
                    }
                    "manual" => {}
                    _ => {
                        if self.editor.schedule.get("time").is_none() {
                            self.editor.schedule["time"] = json!("21:00");
                        }
                        valtext(ui, "시각 HH:mm", &mut self.editor.schedule, "time");
                        if kind == "weekly" {
                            weekday_picker(ui, &mut self.editor.schedule);
                        }
                        if kind == "monthly" || kind == "yearly" {
                            let mut n = self.editor.schedule["day"].as_u64().unwrap_or(1);
                            ui.add(egui::DragValue::new(&mut n).range(1..=31).prefix("일 "));
                            self.editor.schedule["day"] = json!(n);
                            ui.label("해당 날짜가 없는 달은 건너뜁니다.");
                        }
                        if kind == "yearly" {
                            let mut n = self.editor.schedule["month"].as_u64().unwrap_or(1);
                            ui.add(egui::DragValue::new(&mut n).range(1..=12).prefix("월 "));
                            self.editor.schedule["month"] = json!(n);
                        }
                    }
                }
                let windowed =
                    kind == "interval" && self.editor.schedule.get("startTime").is_some();
                if kind == "daily" || windowed {
                    let mut limit = self.editor.schedule.get("days").is_some();
                    if ui
                        .checkbox(&mut limit, "요일 지정 (예: 월~금 업무일만)")
                        .changed()
                    {
                        if limit {
                            self.editor.schedule["days"] = json!([1, 2, 3, 4, 5]);
                        } else if let Some(map) = self.editor.schedule.as_object_mut() {
                            map.remove("days");
                        }
                    }
                    if limit {
                        weekday_picker(ui, &mut self.editor.schedule);
                    }
                } else if kind != "weekly" {
                    if let Some(map) = self.editor.schedule.as_object_mut() {
                        map.remove("days");
                    }
                }
                if kind != "manual" && kind != "once" {
                    let mut missed = self.editor.schedule["missed"]
                        .as_str()
                        .unwrap_or("run")
                        .to_string();
                    option(
                        ui,
                        "놓친 예약 (PC 꺼짐·절전·앞 작업 지연)",
                        &mut missed,
                        &[
                            ("run", "늦게라도 한 번 실행"),
                            ("skip", "10분 넘게 지났으면 건너뛰고 기록"),
                        ],
                    );
                    self.editor.schedule["missed"] = json!(missed);
                    if kind != "interval" || windowed {
                        ui.label("제외 날짜 (공휴일 등) · 한 줄에 YYYY-MM-DD");
                        ui.add(
                            egui::TextEdit::multiline(&mut self.skip_dates)
                                .desired_rows(2)
                                .hint_text("2027-01-01"),
                        );
                    }
                }
            });
    }
    pub(super) fn edit_retention(&mut self, ui: &mut egui::Ui) {
        egui::CollapsingHeader::new("보관 정책").show(ui, |ui| {
            let mut p = self
                .editor
                .retention
                .clone()
                .unwrap_or(json!({"enabled":false,"keepFullCount":3,"keepDays":0}));
            let mut enabled = p["enabled"].as_bool().unwrap_or(false);
            ui.checkbox(&mut enabled, "성공 후 만료 세트 격리 (영구 삭제 안 함)");
            p["enabled"] = json!(enabled);
            let mut n = p["keepFullCount"].as_u64().unwrap_or(3);
            ui.add(
                egui::DragValue::new(&mut n)
                    .range(1..=10000)
                    .prefix("Full 세대 수 "),
            );
            p["keepFullCount"] = json!(n);
            let mut days = p["keepDays"].as_u64().unwrap_or(0);
            ui.add(
                egui::DragValue::new(&mut days)
                    .range(0..=36500)
                    .prefix("보관 일수 (0=사용 안 함) "),
            );
            p["keepDays"] = json!(days);
            self.editor.retention = Some(p);
        });
    }
    pub(super) fn edit_filters(&mut self, ui: &mut egui::Ui) {
        egui::CollapsingHeader::new("고급 포함·제외 필터").show(ui, |ui| {
            let mut remove = None;
            for (i, rule) in self.editor.filters.iter_mut().enumerate() {
                ui.push_id(i, |ui| {
                    ui.group(|ui| {
                        let mut action = rule["type"].as_str().unwrap_or("include").to_string();
                        option(
                            ui,
                            "동작",
                            &mut action,
                            &[("include", "포함"), ("exclude", "제외")],
                        );
                        rule["type"] = json!(action);
                        let mut kind = rule["kind"].as_str().unwrap_or("glob").to_string();
                        option(
                            ui,
                            "조건",
                            &mut kind,
                            &[
                                ("glob", "glob"),
                                ("regex", "정규식"),
                                ("size", "크기 범위"),
                                ("date", "날짜 범위"),
                            ],
                        );
                        rule["kind"] = json!(kind);
                        if kind == "glob" || kind == "regex" {
                            valtext(ui, "패턴", rule, "pattern");
                        }
                        if kind == "size" {
                            for key in ["minSize", "maxSize"] {
                                let mut n = rule[key].as_u64().unwrap_or(if key == "maxSize" {
                                    u64::MAX
                                } else {
                                    0
                                });
                                ui.add(egui::DragValue::new(&mut n).prefix(key));
                                rule[key] = json!(n);
                            }
                        }
                        if kind == "date" {
                            valtext(ui, "시작 일시 ISO (비우면 제한 없음)", rule, "minDate");
                            valtext(ui, "종료 일시 ISO (비우면 제한 없음)", rule, "maxDate");
                        }
                        if ui.add(crate::design::secondary("필터 삭제")).clicked() {
                            remove = Some(i);
                        }
                    });
                });
            }
            if let Some(i) = remove {
                self.editor.filters.remove(i);
            }
            if ui.add(crate::design::secondary("필터 추가")).clicked() {
                self.editor
                    .filters
                    .push(json!({"type":"include","kind":"glob","pattern":"**/*"}));
            }
            ui.label("제외 glob: 한 줄에 하나");
            ui.text_edit_multiline(&mut self.excludes);
        });
    }
    pub(super) fn edit_events(&mut self, ui: &mut egui::Ui) {
        egui::CollapsingHeader::new("프로그램·서비스 이벤트").show(ui,|ui|{
        ui.label("실행 파일과 인자를 분리하며 암시적인 셸을 사용하지 않습니다. 서비스 제어는 계정 권한이 필요합니다.");
        let mut remove=None;
        for(i,e)in self.editor.events.iter_mut().enumerate(){ui.push_id(i,|ui|{ui.group(|ui|{
            let mut stage=e["stage"].as_str().unwrap_or("pre").to_string();option(ui,"단계",&mut stage,&[("pre","실행 전"),("post","성공 시 / 커밋 전"),("failure","실패 시"),("finally","마무리 / 커밋 전")]);e["stage"]=json!(stage);
            let mut kind=e["kind"].as_str().unwrap_or("execute").to_string();option(ui,"이벤트 종류",&mut kind,&[("execute","프로그램 실행"),("service-start","서비스 시작"),("service-stop","서비스 중지")]);e["kind"]=json!(kind);
            if kind=="execute"{valtext(ui,"실행 파일 절대 경로",e,"executable");}
            let mut args=e["args"].as_array().map(|a|a.iter().filter_map(|v|v.as_str()).collect::<Vec<_>>().join("\n")).unwrap_or_default();
            ui.label(if kind=="execute"{"인자: 한 줄에 하나 (비밀정보 입력 금지)"}else{"서비스 이름 하나"});ui.text_edit_multiline(&mut args);e["args"]=json!(args.lines().collect::<Vec<_>>());
            let mut timeout=e["timeoutMs"].as_u64().unwrap_or(30000);ui.add(egui::DragValue::new(&mut timeout).range(100..=86_400_000).prefix("제한 시간 ms "));e["timeoutMs"]=json!(timeout);
            let mut failure=e["onFailure"].as_str().unwrap_or("abort").to_string();option(ui,"실패 정책",&mut failure,&[("abort","작업 중단"),("continue","경고를 기록하고 계속")]);e["onFailure"]=json!(failure);
            if ui.add(crate::design::secondary("이벤트 삭제")).clicked(){remove=Some(i);}
        });});}
        if let Some(i)=remove{self.editor.events.remove(i);}
        if ui.add(crate::design::secondary("이벤트 추가")).clicked(){self.editor.events.push(json!({"kind":"execute","stage":"pre","executable":"","args":[],"timeoutMs":30000,"onFailure":"abort"}));}
    });
    }
}
fn weekday_picker(ui: &mut egui::Ui, schedule: &mut Value) {
    let mut days = schedule["days"].as_array().cloned().unwrap_or_default();
    ui.horizontal(|ui| {
        for (i, name) in ["일", "월", "화", "수", "목", "금", "토"]
            .iter()
            .enumerate()
        {
            let mut on = days.contains(&json!(i));
            if ui.checkbox(&mut on, *name).changed() {
                days.retain(|d| *d != json!(i));
                if on {
                    days.push(json!(i));
                }
            }
        }
    });
    days.sort_by_key(|d| d.as_u64());
    schedule["days"] = json!(days);
}
pub(super) fn startup_status() -> anyhow::Result<String> {
    #[cfg(windows)]
    {
        use winreg::{enums::*, RegKey};
        let value = RegKey::predef(HKEY_CURRENT_USER)
            .open_subkey(r"Software\Microsoft\Windows\CurrentVersion\Run")
            .and_then(|key| key.get_value::<String, _>("EveryBackupRust"));
        return match value {
            Ok(v) => {
                let expected = format!("\"{}\"", std::env::current_exe()?.display());
                Ok(if v == expected {
                    "현재 실행 파일로 로그인 자동 실행 등록됨".into()
                } else {
                    "다른 경로가 등록됨 · 설정 저장으로 현재 경로를 적용할 수 있습니다.".into()
                })
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                Ok("로그인 자동 실행 등록 안 됨".into())
            }
            Err(e) => Err(e.into()),
        };
    }
    #[cfg(not(windows))]
    Ok("Windows 전용 기능입니다.".into())
}

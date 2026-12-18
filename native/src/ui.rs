use super::*;
use crate::design::MUTED;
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
            task_id: self.restore_task.clone(),
            ..Default::default()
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
        ui.label(egui::RichText::new("빠른 설정").size(12.).color(MUTED));
        ui.horizontal_wrapped(|ui| {
            for (label, preset) in [
                (
                    "업무시간 매시간 (평일 09~18시)",
                    json!({"kind":"interval","minutes":60,"startTime":"09:00","endTime":"18:00","days":[1,2,3,4,5]}),
                ),
                ("매일 밤 21시", json!({"kind":"daily","time":"21:00"})),
                ("평일 퇴근 후 19시", json!({"kind":"daily","time":"19:00","days":[1,2,3,4,5]})),
                ("매주 금요일 18시", json!({"kind":"weekly","time":"18:00","days":[5]})),
                ("수동으로만", json!({"kind":"manual"})),
            ] {
                if ui.add(crate::design::secondary(label)).clicked() {
                    self.editor.schedule = preset;
                    self.editor.enabled = self.editor.schedule["kind"] != "manual";
                }
            }
        });
        ui.add_space(8.);
        let mut kind = self.editor.schedule["kind"]
            .as_str()
            .unwrap_or("manual")
            .to_string();
        let before = kind.clone();
        option(
            ui,
            "반복 방식",
            &mut kind,
            &[
                ("manual", "수동 (예약 안 함)"),
                ("interval", "일정 간격 (예: 매시간)"),
                ("daily", "매일"),
                ("weekly", "매주"),
                ("monthly", "매월"),
                ("yearly", "매년"),
                ("once", "한 번만"),
            ],
        );
        if kind != before {
            // Start each kind from sensible defaults instead of leftover fields.
            self.editor.schedule = match kind.as_str() {
                "interval" => {
                    json!({"kind":"interval","minutes":60,"startTime":"09:00","endTime":"18:00"})
                }
                "weekly" => json!({"kind":"weekly","time":"21:00","days":[1]}),
                "monthly" => json!({"kind":"monthly","time":"21:00","day":1}),
                "yearly" => json!({"kind":"yearly","time":"21:00","month":1,"day":1}),
                "once" => {
                    json!({"kind":"once","at":(chrono::Local::now() + chrono::Duration::hours(1)).format("%Y-%m-%dT%H:00:00%:z").to_string()})
                }
                "daily" => json!({"kind":"daily","time":"21:00"}),
                _ => json!({"kind":"manual"}),
            };
        }
        let s = &mut self.editor.schedule;
        match kind.as_str() {
            "manual" => {
                ui.label(
                    egui::RichText::new("작업 목록의 '지금 백업'으로만 실행합니다.")
                        .size(12.)
                        .color(MUTED),
                );
            }
            "once" => once_picker(ui, s),
            "interval" => {
                ui.horizontal_wrapped(|ui| {
                    let mut n = s["minutes"].as_u64().unwrap_or(60);
                    ui.label("간격");
                    ui.add(egui::DragValue::new(&mut n).range(1..=525600).suffix(" 분"));
                    for (m, label) in [(30, "30분"), (60, "1시간"), (120, "2시간"), (240, "4시간")]
                    {
                        if ui.selectable_label(n == m, label).clicked() {
                            n = m;
                        }
                    }
                    s["minutes"] = json!(n);
                });
                let mut window = s.get("startTime").is_some();
                if ui
                    .checkbox(&mut window, "정해진 시간대 안에서만 실행 (권장)")
                    .changed()
                {
                    if window {
                        s["startTime"] = json!("09:00");
                        s["endTime"] = json!("18:00");
                    } else if let Some(map) = s.as_object_mut() {
                        map.remove("startTime");
                        map.remove("endTime");
                        map.remove("days");
                    }
                }
                if window {
                    ui.horizontal_wrapped(|ui| {
                        time_picker(ui, "시작", s, "startTime");
                        ui.add_space(12.);
                        time_picker(ui, "마지막 실행", s, "endTime");
                    });
                    ui.label(
                        egui::RichText::new("시작 시각부터 간격마다 실행하며, 마지막 실행 시각도 포함합니다. 예: 09:18~18:18 · 1시간 → 하루 10회")
                            .size(12.)
                            .color(MUTED),
                    );
                } else {
                    ui.label(
                        egui::RichText::new("직전 실행 시각부터 간격을 계산합니다 (구형 방식).")
                            .size(12.)
                            .color(MUTED),
                    );
                }
            }
            _ => {
                time_picker(ui, "실행 시각", s, "time");
                if kind == "weekly" {
                    weekday_picker(ui, s);
                }
                if kind == "monthly" || kind == "yearly" {
                    ui.horizontal(|ui| {
                        if kind == "yearly" {
                            let mut m = s["month"].as_u64().unwrap_or(1);
                            ui.add(egui::DragValue::new(&mut m).range(1..=12).suffix(" 월"));
                            s["month"] = json!(m);
                        }
                        let mut d = s["day"].as_u64().unwrap_or(1);
                        ui.add(egui::DragValue::new(&mut d).range(1..=31).suffix(" 일"));
                        s["day"] = json!(d);
                    });
                    ui.label(
                        egui::RichText::new("해당 날짜가 없는 달(예: 31일)은 건너뜁니다.")
                            .size(12.)
                            .color(MUTED),
                    );
                }
            }
        }
        let windowed = kind == "interval" && s.get("startTime").is_some();
        if kind == "daily" || windowed {
            let mut limit = s.get("days").is_some();
            if ui.checkbox(&mut limit, "요일 지정").changed() {
                if limit {
                    s["days"] = json!([1, 2, 3, 4, 5]);
                } else if let Some(map) = s.as_object_mut() {
                    map.remove("days");
                }
            }
            if limit {
                weekday_picker(ui, s);
            }
        }
        if kind != "manual" && kind != "once" {
            ui.add_space(6.);
            egui::CollapsingHeader::new("놓친 예약 · 제외 날짜")
                .default_open(s["missed"] == "skip" || !self.skip_dates.trim().is_empty())
                .show(ui, |ui| {
                    let mut missed = s["missed"].as_str().unwrap_or("run").to_string();
                    option(
                        ui,
                        "PC가 꺼져 있었거나 앞 작업이 길어 시각을 놓치면",
                        &mut missed,
                        &[
                            ("run", "켜지는 즉시 한 번 실행"),
                            ("skip", "10분 넘게 지났으면 건너뛰고 기록"),
                        ],
                    );
                    s["missed"] = json!(missed);
                    if kind != "interval" || windowed {
                        ui.label("제외 날짜 (공휴일 등) · 한 줄에 YYYY-MM-DD");
                        ui.add(
                            egui::TextEdit::multiline(&mut self.skip_dates)
                                .desired_rows(2)
                                .hint_text("2027-01-01"),
                        );
                    }
                });
        }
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
/// Hour/minute picker bound to an "HH:MM" field.
fn time_picker(ui: &mut egui::Ui, label: &str, schedule: &mut Value, key: &str) {
    let (mut h, mut m) = schedule[key]
        .as_str()
        .and_then(|t| chrono::NaiveTime::parse_from_str(t, "%H:%M").ok())
        .map(|t| {
            use chrono::Timelike;
            (t.hour(), t.minute())
        })
        .unwrap_or((21, 0));
    ui.horizontal(|ui| {
        ui.label(label);
        ui.add(egui::DragValue::new(&mut h).range(0..=23).suffix(" 시"));
        ui.add(egui::DragValue::new(&mut m).range(0..=59).suffix(" 분"));
    });
    schedule[key] = json!(format!("{h:02}:{m:02}"));
}
/// Date and time picker for a one-time schedule (stored as RFC 3339 with local offset).
fn once_picker(ui: &mut egui::Ui, schedule: &mut Value) {
    use chrono::{Datelike, TimeZone, Timelike};
    let current = chrono::DateTime::parse_from_rfc3339(schedule["at"].as_str().unwrap_or(""))
        .map(|d| d.with_timezone(&chrono::Local))
        .unwrap_or_else(|_| chrono::Local::now() + chrono::Duration::hours(1));
    let (mut y, mut mo, mut d) = (current.year(), current.month(), current.day());
    let (mut h, mut mi) = (current.hour(), current.minute());
    ui.horizontal_wrapped(|ui| {
        ui.label("날짜");
        ui.add(
            egui::DragValue::new(&mut y)
                .range(2020..=2100)
                .suffix(" 년"),
        );
        ui.add(egui::DragValue::new(&mut mo).range(1..=12).suffix(" 월"));
        ui.add(egui::DragValue::new(&mut d).range(1..=31).suffix(" 일"));
        ui.add_space(12.);
        ui.label("시각");
        ui.add(egui::DragValue::new(&mut h).range(0..=23).suffix(" 시"));
        ui.add(egui::DragValue::new(&mut mi).range(0..=59).suffix(" 분"));
    });
    let mut date = None;
    let mut day = d;
    while date.is_none() && day > 0 {
        date = chrono::NaiveDate::from_ymd_opt(y, mo, day);
        day -= 1;
    }
    if let Some(at) = date
        .and_then(|date| date.and_hms_opt(h, mi, 0))
        .and_then(|t| chrono::Local.from_local_datetime(&t).earliest())
    {
        schedule["at"] = json!(at.to_rfc3339());
        if at < chrono::Local::now() {
            ui.colored_label(
                egui::Color32::from_rgb(189, 71, 80),
                "이미 지난 시각입니다. 저장해도 실행되지 않습니다.",
            );
        }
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

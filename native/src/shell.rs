use super::*;
use design::*;
impl App {
    fn logo(&mut self, ctx: &egui::Context) -> egui::TextureHandle {
        self.logo
            .get_or_insert_with(|| {
                let png = include_bytes!("../../resources/icon.png");
                let data = eframe::icon_data::from_png_bytes(png).expect("embedded icon");
                let size = [data.width as usize, data.height as usize];
                ctx.load_texture(
                    "logo",
                    egui::ColorImage::from_rgba_unmultiplied(size, &data.rgba),
                    egui::TextureOptions::LINEAR
                        .with_mipmap_mode(Some(egui::TextureFilter::Linear)),
                )
            })
            .clone()
    }
    pub(super) fn shell(&mut self, ctx: &egui::Context) {
        let compact = ctx.screen_rect().width() < 980. || ctx.screen_rect().height() < 550.;
        let padding = if compact { 16 } else { 26 };
        egui::SidePanel::left("navigation")
            .exact_width(if compact { 74. } else { 216. })
            .resizable(false)
            .frame(
                egui::Frame::new()
                    .fill(NAVY)
                    .inner_margin(egui::Margin::symmetric(if compact { 9 } else { 16 }, 20)),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    let (rect, _) =
                        ui.allocate_exact_size(egui::vec2(38., 40.), egui::Sense::hover());
                    let logo = egui::Rect::from_center_size(rect.center(), egui::vec2(42., 42.));
                    egui::Image::new(&self.logo(ctx)).paint_at(ui, logo);
                    if !compact {
                        ui.vertical(|ui| {
                            ui.label(design::title("에브리백업", 19.).color(egui::Color32::WHITE));
                            ui.label(egui::RichText::new("EVERYBACKUP").size(10.).color(MUTED));
                        });
                    }
                });
                ui.add_space(if compact { 24. } else { 32. });
                if !compact {
                    ui.label(egui::RichText::new("워크스페이스").size(11.).color(MUTED));
                    ui.add_space(8.);
                }
                // The editor (page 1) belongs to "백업 작업"; it is opened from a task.
                for (page, label, ic) in [
                    (0, "백업 작업", Icon::Grid),
                    (6, "실행 기록", Icon::Clock),
                    (2, "복원", Icon::Restore),
                    (5, "보관 관리", Icon::Archive),
                    (4, "기존 자료 탐색", Icon::Search),
                    (3, "환경설정", Icon::Settings),
                ] {
                    let current = self.page == page || (page == 0 && self.page == 1);
                    if navigation(ui, label, ic, current) && self.page != page {
                        if page == 6 {
                            self.refresh_history();
                        }
                        self.go(page);
                    }
                    ui.add_space(3.);
                }
                if ui.available_height() > 90. {
                    ui.with_layout(egui::Layout::bottom_up(egui::Align::Min), |ui| {
                        if !compact {
                            ui.label(
                                egui::RichText::new(format!(
                                    "Rust Native · v{}",
                                    env!("CARGO_PKG_VERSION")
                                ))
                                .size(11.)
                                .color(MUTED),
                            );
                        }
                        let exit = egui::Button::new(
                            egui::RichText::new(if compact {
                                "종료"
                            } else {
                                "앱 종료 · 예약 중지"
                            })
                            .size(12.)
                            .color(egui::Color32::from_rgb(174, 194, 212)),
                        )
                        .fill(egui::Color32::TRANSPARENT)
                        .stroke(egui::Stroke::NONE)
                        .corner_radius(8)
                        .min_size(egui::vec2(0., 32.));
                        if ui
                            .add(exit)
                            .on_hover_text("예약 실행을 중지하고 종료")
                            .clicked()
                        {
                            self.closing = true;
                            self.runtime.cancel();
                        }
                        if !compact {
                            egui::Frame::new()
                                .fill(egui::Color32::from_rgb(29, 50, 68))
                                .corner_radius(9)
                                .inner_margin(10)
                                .show(ui, |ui| {
                                    ui.set_width(ui.available_width());
                                    ui.horizontal(|ui| {
                                        let (r, _) = ui.allocate_exact_size(
                                            egui::vec2(8., 8.),
                                            egui::Sense::hover(),
                                        );
                                        ui.painter().circle_filled(
                                            r.center(),
                                            3.5,
                                            if self.faulted {
                                                egui::Color32::LIGHT_RED
                                            } else {
                                                egui::Color32::from_rgb(61, 209, 176)
                                            },
                                        );
                                        ui.label(
                                            egui::RichText::new(if self.faulted {
                                                "실행기 확인 필요"
                                            } else if self.runtime.is_busy() {
                                                "백업 진행 중"
                                            } else {
                                                "예약 실행 대기"
                                            })
                                            .size(12.)
                                            .color(egui::Color32::from_rgb(191, 211, 226)),
                                        );
                                    });
                                });
                        }
                    });
                }
            });
        let editing = if self.tasks.iter().any(|t| t.id == self.editor.id) {
            format!("작업 편집 · {}", self.editor.name)
        } else {
            "새 백업 작업".to_string()
        };
        let (crumb, title, subtitle): (&str, &str, &str) = match self.page {
            0 => (
                "백업 작업",
                "백업 작업",
                "작업 상태와 다음 일정을 확인하고 바로 실행·복원하세요.",
            ),
            1 => (
                "백업 작업  /  편집",
                &editing,
                "무엇을 · 어디에 · 언제 보관할지 단계별로 설정하세요. Ctrl+S로 저장합니다.",
            ),
            2 => (
                "복원",
                "복원",
                "복원 지점을 고르면 필요한 내용과 복원 위치를 안내합니다.",
            ),
            3 => (
                "환경설정",
                "환경설정",
                "자동 실행, 업데이트, 7-Zip, 데이터 위치를 설정하세요.",
            ),
            4 => (
                "기존 자료 탐색",
                "기존 자료 탐색",
                "기존 백업 폴더의 이름과 형식을 확인하세요.",
            ),
            5 => (
                "보관 관리",
                "보관 관리",
                "작업별 보관 정책, 격리 계획, 고정 시점을 관리하세요.",
            ),
            _ => (
                "실행 기록",
                "실행 기록",
                "작업·결과·기간으로 실행 결과를 찾아보세요.",
            ),
        };
        let header = egui::TopBottomPanel::top("page_header")
            .frame(
                egui::Frame::new()
                    .fill(BACKGROUND)
                    .inner_margin(egui::Margin::symmetric(padding, 16)),
            )
            .show(ctx, |ui| {
                ui.label(
                    egui::RichText::new(format!("에브리백업  /  {crumb}"))
                        .size(11.)
                        .color(MUTED),
                );
                ui.horizontal(|ui| {
                    // Only the task list offers "new task" in the header; other pages keep
                    // their own primary action.
                    let show_new = self.page == 0;
                    let action = if !show_new {
                        0.
                    } else if ui.available_width() < 550. {
                        102.
                    } else {
                        145.
                    };
                    let width =
                        (ui.available_width() - action - ui.spacing().item_spacing.x).max(0.);
                    ui.allocate_ui_with_layout(
                        egui::vec2(width, 0.),
                        egui::Layout::top_down(egui::Align::Min),
                        |ui| {
                            ui.set_width(width);
                            ui.label(design::title(title, if compact { 24. } else { 27. }));
                            ui.label(egui::RichText::new(subtitle).size(13.).color(MUTED));
                        },
                    );
                    if show_new
                        && ui
                            .add_sized(
                                egui::vec2(action, 38.),
                                primary(if compact {
                                    "+ 새 작업"
                                } else {
                                    "+ 새 백업 작업"
                                }),
                            )
                            .on_hover_text("Ctrl+N")
                            .clicked()
                    {
                        self.edit(Task::default());
                    }
                });
            });
        #[cfg(feature = "ui-audit")]
        crate::audit::record(
            ctx,
            "header",
            header.response.rect,
            ctx.screen_rect().right(),
        );
        #[cfg(not(feature = "ui-audit"))]
        let _ = header;
        if !self.message.is_empty() || self.runtime.is_busy() {
            egui::TopBottomPanel::bottom("status")
                .frame(
                    egui::Frame::new()
                        .fill(egui::Color32::WHITE)
                        .stroke(egui::Stroke::new(1.0_f32, LINE))
                        .inner_margin(egui::Margin::symmetric(padding, 10)),
                )
                .show(ctx, |ui| {
                    ui.horizontal(|ui| {
                        if self.runtime.is_busy() {
                            ui.spinner();
                        }
                        let width = (ui.available_width()
                            - if self.runtime.is_busy() { 106. } else { 0. })
                        .max(0.);
                        ui.add_sized(
                            egui::vec2(width, 20.),
                            egui::Label::new(
                                egui::RichText::new(&self.message).size(12.).color(MUTED),
                            )
                            .truncate(),
                        )
                        .on_hover_text(&self.message);
                        if self.runtime.is_busy() && ui.add(secondary("작업 취소")).clicked() {
                            self.runtime.cancel();
                        }
                    });
                });
        }
        egui::CentralPanel::default()
            .frame(
                egui::Frame::new()
                    .fill(BACKGROUND)
                    .inner_margin(egui::Margin {
                        left: padding,
                        right: padding,
                        top: 0,
                        bottom: 20,
                    }),
            )
            .show(ctx, |ui| {
                let scroll = egui::ScrollArea::vertical()
                    .id_salt((self.page, self.editor_tab))
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        match self.page {
                            0 => self.page_tasks(ui),
                            1 => self.page_editor(ui),
                            2 => self.page_restore(ui),
                            3 => self.page_settings(ui),
                            4 => self.page_catalog(ui),
                            5 => self.page_retention(ui),
                            6 => self.page_history(ui),
                            _ => {}
                        }
                    });
                #[cfg(feature = "ui-audit")]
                crate::audit::record_width(
                    ctx,
                    "content",
                    scroll.content_size.x,
                    scroll.inner_rect.width(),
                );
                #[cfg(not(feature = "ui-audit"))]
                let _ = scroll;
            });
        if let Some(target) = self.pending_page {
            let mut choice = None;
            egui::Modal::new(egui::Id::new("unsaved")).show(ctx, |ui| {
                ui.set_width(380.);
                ui.label(design::title("저장하지 않은 변경이 있습니다", 18.));
                ui.label(
                    egui::RichText::new("이 화면을 떠나면 편집 중인 내용이 사라집니다.")
                        .color(MUTED),
                );
                ui.add_space(10.);
                ui.horizontal(|ui| {
                    if ui.add(primary("저장하고 이동")).clicked() {
                        choice = Some(0);
                    }
                    if ui.add(danger("저장하지 않고 이동")).clicked() {
                        choice = Some(1);
                    }
                    if ui.add(secondary("계속 편집")).clicked() {
                        choice = Some(2);
                    }
                });
            });
            match choice {
                Some(0) => {
                    self.pending_page = None;
                    if self.save_from_editor() {
                        self.page = target;
                    }
                }
                Some(1) => {
                    self.pending_page = None;
                    self.editor_original = self.editor_snapshot();
                    self.page = target;
                }
                Some(_) => self.pending_page = None,
                None => {}
            }
        }
    }
}

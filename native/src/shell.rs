use super::*;
use design::*;
impl App {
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
                    ui.painter().rect_filled(rect, 10, ACCENT);
                    icon(
                        ui.painter(),
                        rect.shrink(7.),
                        Icon::Shield,
                        egui::Color32::WHITE,
                    );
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
                for (page, label, ic) in [
                    (0, "대시보드", Icon::Grid),
                    (1, "작업 설정", Icon::Folder),
                    (2, "복원 센터", Icon::Restore),
                    (5, "보관 관리", Icon::Archive),
                    (4, "기존 자료 탐색", Icon::Search),
                    (3, "환경설정", Icon::Settings),
                ] {
                    if navigation(ui, label, ic, self.page == page) {
                        self.page = page;
                    }
                    ui.add_space(3.);
                }
                if ui.available_height() > 90. {
                    ui.with_layout(egui::Layout::bottom_up(egui::Align::Min), |ui| {
                        if !compact {
                            ui.label(
                                egui::RichText::new("Rust Native · v2.0 개발 빌드")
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
                                                "작업 진행 중"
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
        let (title, subtitle) = match self.page {
            0 => ("대시보드", "백업 현황과 다음 일정을 한눈에 확인하세요."),
            1 => (
                "백업 작업 설정",
                "무엇을, 어디에, 언제 보관할지 설정하세요.",
            ),
            2 => ("복원 센터", "필요한 시점의 파일을 새 폴더로 복원하세요."),
            3 => ("환경설정", "자동 실행과 백그라운드 동작을 설정하세요."),
            4 => ("기존 자료 탐색", "기존 백업의 이름과 형식을 확인하세요."),
            _ => ("보관 관리", "보존할 시점과 격리할 백업을 확인하세요."),
        };
        let header = egui::TopBottomPanel::top("page_header")
            .frame(
                egui::Frame::new()
                    .fill(BACKGROUND)
                    .inner_margin(egui::Margin::symmetric(padding, 16)),
            )
            .show(ctx, |ui| {
                ui.label(
                    egui::RichText::new(format!("내 컴퓨터  /  {title}"))
                        .size(11.)
                        .color(MUTED),
                );
                ui.horizontal(|ui| {
                    let action = if ui.available_width() < 550. {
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
                    if ui
                        .add_sized(
                            egui::vec2(action, 38.),
                            primary(if compact {
                                "+ 새 작업"
                            } else {
                                "+ 새 백업 작업"
                            }),
                        )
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
    }
}

//! Opt-in actual-frame visual audit; never reads or changes a production profile.
use super::*;
use anyhow::Result;
#[derive(Clone)]
struct Case {
    name: String,
    page: usize,
    tab: usize,
    width: f32,
    height: f32,
    zoom: f32,
}
pub struct Audit {
    cases: Vec<Case>,
    index: usize,
    frames: u32,
    pending: bool,
    reports: Vec<Value>,
    root: PathBuf,
}
const METRICS: &str = "ui-audit-metrics";
pub fn record(ctx: &egui::Context, name: &str, rect: egui::Rect, right: f32) {
    record_width(ctx, name, rect.right(), right)
}
pub fn record_width(ctx: &egui::Context, name: &str, actual: f32, limit: f32) {
    ctx.data_mut(|d|d.get_temp_mut_or_default::<Vec<Value>>(egui::Id::new(METRICS)).push(json!({"component":name,"actual":actual,"limit":limit,"overflow":(actual-limit).max(0.)})));
}
impl Audit {
    pub fn new(profile: &std::path::Path) -> Option<Self> {
        if !std::env::args().any(|a| a == "--ui-audit") {
            return None;
        }
        assert!(profile.components().any(|c| c.as_os_str() == ".test-data"));
        let mut cases = vec![];
        for (w, h, z, label) in [
            (1120., 780., 1., "default"),
            (800., 600., 1., "small"),
            (1000., 700., 1.5, "zoom150"),
            (1280., 800., 2., "zoom200"),
            (1320., 900., 1., "wide"),
        ] {
            for (page, tab, name) in [
                (0, 0, "dashboard"),
                (1, 0, "editor"),
                (1, 1, "paths"),
                (1, 2, "schedule"),
                (1, 3, "advanced"),
                (6, 0, "history"),
                (2, 0, "restore"),
                (3, 0, "settings"),
                (4, 0, "catalog"),
                (5, 0, "retention"),
            ] {
                cases.push(Case {
                    name: format!("{label}-{name}"),
                    page,
                    tab,
                    width: w,
                    height: h,
                    zoom: z,
                });
            }
        }
        Some(Self {
            cases,
            index: 0,
            frames: 0,
            pending: false,
            reports: vec![],
            root: profile.join("ui-audit"),
        })
    }
    pub fn begin(
        &mut self,
        ctx: &egui::Context,
        page: &mut usize,
        tab: &mut usize,
    ) -> Result<bool> {
        ctx.data_mut(|d| d.insert_temp(egui::Id::new(METRICS), Vec::<Value>::new()));
        let shots = ctx.input(|i| {
            i.events
                .iter()
                .filter_map(|e| {
                    if let egui::Event::Screenshot {
                        image, user_data, ..
                    } = e
                    {
                        user_data
                            .data
                            .as_ref()?
                            .downcast_ref::<usize>()
                            .map(|id| (*id, image.clone()))
                    } else {
                        None
                    }
                })
                .collect::<Vec<_>>()
        });
        for (id, image) in shots {
            let case = &self.cases[id];
            std::fs::create_dir_all(&self.root)?;
            let file = std::fs::File::create(self.root.join(format!("{}.png", case.name)))?;
            let mut encoder = png::Encoder::new(file, image.size[0] as u32, image.size[1] as u32);
            encoder.set_color(png::ColorType::Rgba);
            encoder.set_depth(png::BitDepth::Eight);
            let rgba: Vec<u8> = image.pixels.iter().flat_map(|c| c.to_array()).collect();
            encoder.write_header()?.write_image_data(&rgba)?;
            self.index += 1;
            self.frames = 0;
            self.pending = false;
        }
        if self.index == self.cases.len() {
            std::fs::write(
                self.root.join("report.json"),
                serde_json::to_vec_pretty(
                    &json!({"cases":self.reports,"profile":self.root,"osDisplaySettingsChanged":false}),
                )?,
            )?;
            return Ok(true);
        }
        let case = &self.cases[self.index];
        *page = case.page;
        *tab = case.tab;
        if self.frames == 0 {
            ctx.set_zoom_factor(case.zoom);
        }
        if self.frames < 4 {
            ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(egui::vec2(
                case.width / case.zoom,
                case.height / case.zoom,
            )));
        }
        self.frames += 1;
        ctx.request_repaint();
        Ok(false)
    }
    pub fn end(&mut self, ctx: &egui::Context) {
        if self.frames >= 12 && !self.pending && self.index < self.cases.len() {
            let metrics = ctx
                .data(|d| d.get_temp::<Vec<Value>>(egui::Id::new(METRICS)))
                .unwrap_or_default();
            self.reports.push(json!({"name":self.cases[self.index].name,"screenPoints":[ctx.screen_rect().width(),ctx.screen_rect().height()],"zoom":ctx.zoom_factor(),"metrics":metrics}));
            ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(egui::UserData::new(
                self.index,
            )));
            self.pending = true;
        }
    }
}

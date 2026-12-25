//! Difference between the picture shown and a reference: another recording or a remembered picture.

use super::*;

pub struct Compare {
    store: FrameStore,
    pub name: String,
    index: usize,
    pos_ms: f64,
    /// go along with the opened recording
    follow: bool,
    /// fixed colour range ±K instead of the largest difference
    fixed: bool,
    span: f32,
    texture: Option<TextureHandle>,
}

/// Everything shown for one pair of pictures.
pub struct Difference {
    w: usize,
    h: usize,
    a: Vec<f32>,
    b: Vec<f32>,
    pub d: Vec<f32>,
    /// main values of every tool: now, reference, difference
    pub tools: Vec<(f32, f32, f32)>,
}

impl Difference {
    /// Smallest, largest and mean difference.
    pub fn stats(&self) -> (f32, f32, f32) {
        let s = frame_stats(&self.d, self.w, self.h);
        (s.min, s.max, s.mean)
    }

    fn largest(&self) -> f32 {
        let (lo, hi, _) = self.stats();
        hi.abs().max(lo.abs())
    }
}

/// Blue (colder) – white (equal) – red (warmer).
fn palette() -> Vec<Color32> {
    let mix = |a: [f32; 3], b: [f32; 3], t: f32| Color32::from_rgb((a[0] + (b[0] - a[0]) * t) as u8, (a[1] + (b[1] - a[1]) * t) as u8, (a[2] + (b[2] - a[2]) * t) as u8);
    const COLDER: [f32; 3] = [20.0, 70.0, 200.0];
    const SAME: [f32; 3] = [245.0, 245.0, 245.0];
    const WARMER: [f32; 3] = [205.0, 25.0, 25.0];
    (0..=256).map(|i| if i <= 128 { mix(COLDER, SAME, i as f32 / 128.0) } else { mix(SAME, WARMER, (i - 128) as f32 / 128.0) }).collect()
}

fn color_of(pal: &[Color32], d: f32, span: f32) -> Color32 {
    pal[((d / span.max(0.05) * 128.0).round() + 128.0).clamp(0.0, 256.0) as usize]
}

impl ThermoApp {
    /// Difference with the current tools and emission values applied to both pictures.
    pub(super) fn difference(&mut self) -> Result<Difference, String> {
        let c = self.compare.as_mut().ok_or("kein Vergleichsbild")?;
        let fa = self.frame.clone().ok_or("noch kein Bild")?;
        if c.follow {
            if let Source::Playback(pb) = &self.source {
                c.index = c.store.index_at(pb.pos_ms + 0.5);
            }
        }
        let (t, fb) = c.store.read(c.index)?;
        c.pos_ms = t;
        if (fa.w, fa.h) != (fb.w, fb.h) {
            return Err(format!("Die Bilder sind verschieden groß ({}×{} und {}×{}) – bitte gleich drehen", fa.w, fa.h, fb.w, fb.h));
        }
        let b: Vec<f32> = fb.raw.iter().map(|r| self.lut.c(*r)).collect();
        let rb = measure_tools(&self.tools, &fb, &self.emission, &b, &mut self.luts);
        let tools = self
            .tools
            .iter()
            .zip(&rb)
            .map(|(t, r)| {
                let (x, y) = (tool_value(t), main_value(t, r));
                (x, y, x - y)
            })
            .collect();
        let a = self.temps.clone();
        let d = a.iter().zip(&b).map(|(a, b)| a - b).collect();
        Ok(Difference { w: fa.w, h: fa.h, a, b, d, tools })
    }

    fn set_reference(&mut self, store: FrameStore, name: String) {
        let follow = store.frames() > 1;
        self.compare = Some(Compare { store, name, index: 0, pos_ms: 0.0, follow, fixed: false, span: 5.0, texture: None });
        self.show_compare = true;
    }

    pub(super) fn remember_picture(&mut self) {
        if let Some(f) = self.frame.clone() {
            let name = format!("Bild von {}", self.picture_time().format("%d.%m.%Y %H:%M:%S"));
            self.log(format!("Vergleichsbild gemerkt: {name}"));
            self.set_reference(FrameStore::Memory { frames: vec![(0.0, f)], names: vec![name.clone()] }, name);
        }
    }

    pub(super) fn open_reference(&mut self, path: &std::path::Path) {
        match RawReader::open(path) {
            Ok(r) => {
                let name = path.file_name().unwrap_or_default().to_string_lossy().to_string();
                self.set_reference(FrameStore::File(r), name);
            }
            Err(e) => self.alert(format!("Vergleichsaufnahme nicht lesbar: {e}")),
        }
    }

    /// Picture with colour scale and tool differences, and the table of all differences.
    pub(super) fn save_difference(&mut self, d: &Difference, span: f32) -> Result<PathBuf, String> {
        let dir = self.recording_dir()?;
        let base = free_base(&dir, &timestamp_name("vergleich"), &[".png", "_differenz.csv"]);
        let pal = palette();
        let colors: Vec<Color32> = d.d.iter().map(|v| color_of(&pal, *v, span)).collect();
        let (s, u) = (self.photo_scale.max(1), self.unit);
        let img = render_rgb(&colors, d.w, d.h, s, &self.tool_marks(), None);
        let labels = self
            .tools
            .iter()
            .zip(&d.tools)
            .filter(|(t, _)| !t.is_diff())
            .map(|(t, v)| {
                let (x, y, _, _) = t.shape.bbox();
                let anchor = if t.shape.single() { Anchor::Point } else { Anchor::Corner };
                Label { x: (x + 0.5) * s as f32, y: (y + 0.5) * s as f32, anchor, text: format!("{} {}", t.name, fmt_diff(v.2, u)), color: Color32::WHITE }
            })
            .collect();
        let scale = ColorScale { lut: &pal, lo: u.from_diff(-span), hi: u.from_diff(span), unit: u.diff_label() };
        let (lo, hi, mean) = d.stats();
        let c = self.compare.as_ref().ok_or("kein Vergleichsbild")?;
        let info = [
            format!("Differenz zu {}", c.name),
            self.picture_time().format("%d.%m.%Y  %H:%M:%S").to_string(),
            format!("Größte {}   Kleinste {}   Mittel {}", fmt_diff(hi, u), fmt_diff(lo, u), fmt_diff(mean, u)),
        ];
        let img = annotate(img, font_px(s), &Annotations { labels, scale: Some(scale), info: Some(info) });
        let png = dir.join(format!("{base}.png"));
        save_png(&img, &png)?;
        save_matrix_csv(&d.d, d.w, d.h, &self.csv_style(), &dir.join(format!("{base}_differenz.csv")))?;
        Ok(png)
    }

    pub(super) fn compare_window(&mut self, ctx: &egui::Context) {
        if !self.show_compare {
            return;
        }
        let mut open = true;
        egui::Window::new("⇄ Vergleich").open(&mut open).default_size([560.0, 620.0]).default_pos([330.0, 90.0]).show(ctx, |ui| self.compare_ui(ui));
        self.show_compare = open;
    }

    fn compare_ui(&mut self, ui: &mut egui::Ui) {
        ui.horizontal_wrapped(|ui| {
            if ui.button("📂 Vergleichsaufnahme …").on_hover_text("Rohdaten (.tcraw), mit denen das gezeigte Bild verglichen wird").clicked() {
                if let Some(p) = rfd::FileDialog::new().set_title("Vergleichsaufnahme öffnen").add_filter("Rohdaten (*.tcraw)", &["tcraw"]).set_directory(&self.out_dir).pick_file() {
                    self.open_reference(&p);
                }
            }
            if ui.button("Jetziges Bild merken").on_hover_text("Zum Beispiel vor dem Einschalten; danach zeigt der Vergleich die Erwärmung").clicked() {
                self.remember_picture();
            }
        });
        let playing = matches!(&self.source, Source::Playback(pb) if pb.store.frames() > 1);
        let Some(c) = &mut self.compare else {
            ui.label(RichText::new("Der Vergleich zeigt für jedes Pixel und jedes Messwerkzeug: gezeigtes Bild minus Vergleichsbild. Beide werden mit den jetzigen Emissionswerten berechnet.").color(MUTED));
            return;
        };
        ui.label(format!("Vergleich mit: {}", c.name));
        let n = c.store.frames();
        if n > 1 {
            ui.horizontal(|ui| {
                if playing {
                    ui.checkbox(&mut c.follow, "läuft mit").on_hover_text("Beide Aufnahmen zeigen dieselbe Zeit seit ihrem Beginn");
                } else {
                    c.follow = false;
                }
                let mut i = c.index + 1;
                if ui.add_enabled(!c.follow, egui::Slider::new(&mut i, 1..=n).text(format!("Bild ({} s)", fmt_num((c.pos_ms / 1000.0) as f32, 1)))).changed() {
                    c.index = i - 1;
                }
            });
        }
        let d = match self.difference() {
            Ok(d) => d,
            Err(e) => {
                ui.label(RichText::new(e).color(REC));
                return;
            }
        };
        let u = self.unit;
        let c = self.compare.as_mut().unwrap();
        ui.horizontal(|ui| {
            ui.label("Farben:");
            ui.selectable_value(&mut c.fixed, false, "automatisch");
            ui.selectable_value(&mut c.fixed, true, "fest ±");
            ui.add_enabled(c.fixed, diff_dv(&mut c.span, u).range(0.1..=1000.0));
        });
        let span = if c.fixed { c.span } else { d.largest().max(0.5) };
        let (lo, hi, mean) = d.stats();
        let pal = palette();
        let img = ColorImage::new([d.w, d.h], d.d.iter().map(|v| color_of(&pal, *v, span)).collect());
        let opts = if self.smooth_view { TextureOptions::LINEAR } else { TextureOptions::NEAREST };
        match &mut c.texture {
            Some(t) => t.set(img, opts),
            None => c.texture = Some(ui.ctx().load_texture("vergleich", img, opts)),
        }
        let width = ui.available_width().min(ui.available_height().max(260.0) * 0.62 * d.w as f32 / d.h as f32);
        let (r, resp) = ui.allocate_exact_size(Vec2::new(width, width * d.h as f32 / d.w as f32), Sense::hover());
        let p = ui.painter().with_clip_rect(r);
        p.image(c.texture.as_ref().unwrap().id(), r, Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), Color32::WHITE);
        let k = r.width() / d.w as f32;
        let at = |x: f32, y: f32| r.min + Vec2::new((x + 0.5) * k, (y + 0.5) * k);
        let font = FontId::proportional(12.0);
        for (t, v) in self.tools.iter().zip(&d.tools) {
            let st = Stroke::new(1.5, Color32::BLACK);
            match t.shape {
                Shape::Spot { x, y } => {
                    p.circle_stroke(at(x, y), 4.0, st);
                }
                Shape::Line { x0, y0, x1, y1 } => {
                    p.line_segment([at(x0, y0), at(x1, y1)], st);
                }
                Shape::Circle { cx, cy, r } => {
                    p.circle_stroke(at(cx, cy), r * k, st);
                }
                Shape::Area { .. } | Shape::Poly { .. } => {
                    let c = match t.shape {
                        Shape::Area { x0, y0, x1, y1 } => vec![at(x0, y0), at(x1, y0), at(x1, y1), at(x0, y1)],
                        _ => t.shape.corners().iter().map(|c| at(c.0, c.1)).collect(),
                    };
                    p.add(egui::Shape::closed_line(c, st));
                }
                Shape::Delta { .. } => continue,
            }
            let (x, y, _, _) = t.shape.bbox();
            label_box(&p, at(x, y) + Vec2::new(4.0, -20.0), &format!("{} {}", t.name, fmt_diff(v.2, u)), Color32::WHITE, &font);
        }
        if let Some(pos) = resp.hover_pos() {
            let (x, y) = ((((pos.x - r.left()) / k) as usize).min(d.w - 1), (((pos.y - r.top()) / k) as usize).min(d.h - 1));
            let i = y * d.w + x;
            label_box(&p, pos + Vec2::new(14.0, 12.0), &format!("{}  ({} statt {})", fmt_diff(d.d[i], u), fmt_t(d.a[i], u), fmt_t(d.b[i], u)), Color32::WHITE, &font);
        }
        ui.horizontal(|ui| {
            ui.label(RichText::new(fmt_diff(-span, u)).color(COLD));
            let (r, _) = ui.allocate_exact_size(Vec2::new(200.0, 12.0), Sense::hover());
            for i in 0..100 {
                let x = r.left() + i as f32 * 2.0;
                ui.painter().rect_filled(Rect::from_min_size(Pos2::new(x, r.top()), Vec2::new(2.0, 12.0)), 0.0, pal[i * 256 / 99]);
            }
            ui.label(RichText::new(fmt_diff(span, u)).color(HOT));
        });
        ui.label(format!("Größte {}  ·  kleinste {}  ·  Mittel {}", fmt_diff(hi, u), fmt_diff(lo, u), fmt_diff(mean, u)));
        if !d.tools.is_empty() {
            egui::ScrollArea::vertical().max_height(160.0).show(ui, |ui| {
                egui::Grid::new("compare").num_columns(4).spacing([22.0, 4.0]).striped(true).show(ui, |ui| {
                    for h in ["Werkzeug", "jetzt", "Vergleich", "Differenz"] {
                        ui.label(RichText::new(h).strong());
                    }
                    ui.end_row();
                    for (t, v) in self.tools.iter().zip(&d.tools) {
                        ui.label(&t.name);
                        ui.label(t.fmt(v.0, u));
                        ui.label(t.fmt(v.1, u));
                        ui.label(RichText::new(fmt_diff(v.2, u)).strong());
                        ui.end_row();
                    }
                });
            });
        }
        if ui.button("Speichern (Bild und Tabelle)").clicked() {
            match self.save_difference(&d, span) {
                Ok(p) => self.log(format!("Vergleich gespeichert: {}", p.display())),
                Err(e) => self.alert(format!("Vergleich nicht gespeichert: {e}")),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{measuring_app, picture};
    use super::*;

    #[test]
    fn same_picture_has_no_difference_and_a_warmer_one_shows_it() {
        let (mut app, dir) = measuring_app("vergleich");
        app.remember_picture();
        let d = app.difference().unwrap();
        assert_eq!(d.stats(), (0.0, 0.0, 0.0));
        assert!(d.tools.iter().all(|t| t.2 == 0.0));
        let before: Vec<f32> = app.tools.iter().map(tool_value).collect();
        // one corner gets warmer
        let mut f = picture();
        for y in 0..20 {
            for x in 0..20 {
                f.raw[y * f.w + x] += 640;
            }
        }
        f.raw.iter_mut().skip(130 * 256).take(256 * 10).for_each(|r| *r += 100);
        app.incoming(f);
        let ctx = app.egui_ctx.clone();
        app.process(&ctx);
        let d = app.difference().unwrap();
        let (lo, hi, mean) = d.stats();
        assert!(lo == 0.0 && hi > 8.0 && mean > 0.0 && mean < hi, "{lo} {hi} {mean}");
        for (t, (v, b)) in app.tools.iter().zip(d.tools.iter().zip(before)) {
            assert_eq!((v.0, v.1, v.2), (tool_value(t), b, tool_value(t) - b), "{}", t.name);
        }
        app.csv_german = false;
        let png = app.save_difference(&d, 10.0).unwrap();
        assert!(png.is_file());
        let table = std::fs::read_to_string(png.to_string_lossy().replace(".png", "_differenz.csv")).unwrap();
        assert_eq!(table.lines().count(), 192);
        // a turned picture cannot be compared
        app.compare.as_mut().unwrap().store = FrameStore::Memory { frames: vec![(0.0, picture().transformed(1, false, false))], names: vec![] };
        assert!(app.difference().err().unwrap().contains("verschieden groß"));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn colours_are_symmetric_around_zero() {
        let p = palette();
        assert_eq!(color_of(&p, 0.0, 5.0), Color32::from_rgb(245, 245, 245));
        assert_eq!(color_of(&p, 50.0, 5.0), p[256]);
        assert_eq!(color_of(&p, -50.0, 5.0), p[0]);
    }
}

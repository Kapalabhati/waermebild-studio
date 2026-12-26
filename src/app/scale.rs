//! The colour scale beside the picture and changing the colour range on it.

use super::*;

#[derive(Clone, Copy, PartialEq, Debug)]
enum Grip {
    Top,
    Middle,
    Bottom,
}

/// Range and pointer when the drag began.
pub struct ScaleDrag {
    grip: Grip,
    y: f32,
    lo: f32,
    hi: f32,
}

/// Smallest range that can be dragged, in K.
const MIN_SPAN: f32 = 1.0;

impl ScaleDrag {
    /// New limits after the pointer moved to `y`; the whole scale is `height` points high.
    fn range(&self, y: f32, height: f32) -> (f32, f32) {
        let by = (self.y - y) / height.max(1.0) * (self.hi - self.lo);
        let tenth = |v: f32| (v * 10.0).round() / 10.0;
        let (lo, hi) = match self.grip {
            Grip::Top => (self.lo, (self.hi + by).max(self.lo + MIN_SPAN)),
            Grip::Bottom => ((self.lo + by).min(self.hi - MIN_SPAN), self.hi),
            Grip::Middle => (self.lo + by, self.hi + by),
        };
        (tenth(lo).clamp(-273.0, 5000.0 - MIN_SPAN), tenth(hi).clamp(MIN_SPAN - 273.0, 5000.0))
    }
}

impl ThermoApp {
    pub(super) fn scale_ui(&mut self, ui: &mut egui::Ui, bar: Rect) {
        self.scale_input(ui, bar);
        let (iso_from, iso_to) = self.iso_limits();
        let p = ui.painter();
        let n = 128;
        for i in 0..n {
            let f0 = i as f32 / n as f32;
            let f1 = (i + 1) as f32 / n as f32;
            let r = Rect::from_min_max(
                Pos2::new(bar.left(), bar.bottom() - f1 * bar.height()),
                Pos2::new(bar.right(), bar.bottom() - f0 * bar.height() + 0.5),
            );
            let mut c = self.view_lut[(f0 * 255.0) as usize];
            if self.iso_on && self.iso_mode.hit(iso_from, iso_to, self.cur_lo + f0 * (self.cur_hi - self.cur_lo)) {
                c = self.iso_color;
            }
            p.rect_filled(r, 0.0, c);
        }
        p.rect_stroke(bar, 2.0, Stroke::new(1.0, colors().border), StrokeKind::Outside);
        let small = FontId::proportional(12.0);
        p.text(Pos2::new(bar.center().x, bar.top() - 5.0), Align2::CENTER_BOTTOM, fmt_num(self.unit.from_c(self.cur_hi), 1), small.clone(), colors().strong);
        p.text(Pos2::new(bar.center().x, bar.bottom() + 5.0), Align2::CENTER_TOP, fmt_num(self.unit.from_c(self.cur_lo), 1), small.clone(), colors().strong);
        for k in 1..4 {
            let f = k as f32 / 4.0;
            let y = bar.bottom() - f * bar.height();
            p.line_segment([Pos2::new(bar.right(), y), Pos2::new(bar.right() + 4.0, y)], Stroke::new(1.0, colors().muted));
            let v = self.cur_lo + f * (self.cur_hi - self.cur_lo);
            p.text(Pos2::new(bar.right() + 6.0, y), Align2::LEFT_CENTER, fmt_num(self.unit.from_c(v), 1), small.clone(), colors().muted);
        }
        p.text(Pos2::new(bar.center().x, bar.bottom() + 20.0), Align2::CENTER_TOP, self.unit.label(), small.clone(), colors().muted);
        // grips at both ends
        for y in [bar.top(), bar.bottom()] {
            let r = Rect::from_center_size(Pos2::new(bar.center().x, y), Vec2::new(bar.width() + 8.0, 5.0));
            p.rect(r, 2.0, colors().strong, Stroke::new(1.0, colors().bg), StrokeKind::Outside);
        }
        if self.range_mode == RangeMode::Manual {
            p.text(Pos2::new(bar.center().x, bar.top() - 20.0), Align2::CENTER_BOTTOM, tr("fest"), small, colors().accent);
        }
    }

    /// Dragging an end sets one limit, dragging between them moves both, a double click goes back
    /// to the automatic range.
    fn scale_input(&mut self, ui: &mut egui::Ui, bar: Rect) {
        let r = ui
            .interact(bar.expand2(Vec2::new(8.0, 10.0)), ui.scope_id().with("scale"), Sense::click_and_drag())
            .on_hover_cursor(egui::CursorIcon::ResizeVertical)
            .on_hover_text(tr("Ziehen ändert den Farbbereich: oben die obere Grenze, unten die untere, dazwischen beide. Doppelklick: wieder automatisch"));
        if r.drag_started() {
            if let Some(p) = ui.input(|i| i.pointer.press_origin()) {
                let near = (bar.height() / 4.0).min(16.0);
                let grip = if p.y < bar.top() + near {
                    Grip::Top
                } else if p.y > bar.bottom() - near {
                    Grip::Bottom
                } else {
                    Grip::Middle
                };
                self.scale_drag = Some(ScaleDrag { grip, y: p.y, lo: self.cur_lo, hi: self.cur_hi });
            }
        }
        if let (true, Some(d), Some(p)) = (r.dragged(), &self.scale_drag, r.interact_pointer_pos()) {
            (self.man_lo, self.man_hi) = d.range(p.y, bar.height());
            self.range_mode = RangeMode::Manual;
        }
        if r.drag_stopped() {
            self.scale_drag = None;
        }
        if r.double_clicked() {
            self.range_mode = RangeMode::Auto;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{picture, test_app};
    use super::*;

    #[test]
    fn dragging_moves_only_what_it_should() {
        let d = |grip| ScaleDrag { grip, y: 100.0, lo: 10.0, hi: 50.0 };
        assert_eq!(d(Grip::Top).range(150.0, 200.0), (10.0, 40.0));
        assert_eq!(d(Grip::Top).range(50.0, 200.0), (10.0, 60.0));
        assert_eq!(d(Grip::Bottom).range(50.0, 200.0), (20.0, 50.0));
        assert_eq!(d(Grip::Middle).range(0.0, 200.0), (30.0, 70.0));
        // the limits never cross and stay possible temperatures
        assert_eq!(d(Grip::Top).range(9000.0, 200.0), (10.0, 11.0));
        assert_eq!(d(Grip::Bottom).range(-9000.0, 200.0), (49.0, 50.0));
        assert_eq!(d(Grip::Middle).range(90_000.0, 200.0), (-273.0, -272.0));
        assert_eq!(d(Grip::Middle).range(-90_000.0, 200.0), (4999.0, 5000.0));
    }

    /// Drags the scale in the drawn picture with a simulated mouse.
    #[test]
    fn dragging_the_scale_in_the_window() {
        let (mut app, _cmds, dir) = test_app("skala");
        let ctx = app.egui_ctx.clone();
        app.tools.clear();
        app.incoming(picture());
        app.process(&ctx);
        let temps = app.temps.clone();
        let (lo, hi) = (app.cur_lo, app.cur_hi);
        // the scale as laid out by image_view for this window
        let (screen, k) = (Rect::from_min_size(Pos2::ZERO, Vec2::new(1000.0, 800.0)), (1000.0 - 78.0) / 256.0);
        let (top, bottom, x) = (400.0 - 96.0 * k + 22.0, 400.0 + 96.0 * k - 36.0, 1000.0 - 78.0 + 24.0);
        let mut time = 0.0;
        let mut act = |app: &mut ThermoApp, steps: Vec<egui::Event>| {
            for e in steps {
                time += 0.05;
                let input = egui::RawInput { screen_rect: Some(screen), time: Some(time), events: vec![e], ..Default::default() };
                let _ = ctx.run_ui(input, |ui| {
                    app.process(&ctx);
                    egui::CentralPanel::default().frame(egui::Frame::new()).show(ui, |ui| app.image_view(ui));
                });
            }
        };
        let button = |y, pressed| egui::Event::PointerButton { pos: Pos2::new(x, y), button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
        let to = |y| egui::Event::PointerMoved(Pos2::new(x, y));
        let quarter = (bottom - top) / 4.0;
        act(&mut app, vec![to(top), to(top), button(top, true), to(top + 30.0), to(top + quarter), button(top + quarter, false)]);
        assert!(app.range_mode == RangeMode::Manual && app.scale_drag.is_none());
        let want = hi - (hi - lo) / 4.0;
        assert!((app.man_hi - want).abs() < 0.2 && (app.man_lo - lo).abs() < 0.1, "{} {} statt {want}", app.man_lo, app.man_hi);
        assert!((app.cur_hi - app.man_hi).abs() < 1e-4);
        assert_eq!(app.temps, temps, "Messwerte bleiben");
        assert!(app.tools.is_empty());
        // a double click goes back
        act(&mut app, vec![to(top + 80.0), button(top + 80.0, true), button(top + 80.0, false), button(top + 80.0, true), button(top + 80.0, false)]);
        assert!(app.range_mode == RangeMode::Auto);
        let _ = std::fs::remove_dir_all(dir);
    }
}

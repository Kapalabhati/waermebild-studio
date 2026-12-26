//! Changing tools at their handles, undo and redo, and the difference of two tools.

use super::*;

const MAX_STEPS: usize = 100;
const GRIP: f32 = 9.0;

/// Points of a tool that can be dragged to change its size.
pub fn handles(s: &Shape) -> Vec<(f32, f32)> {
    match *s {
        Shape::Area { x0, y0, x1, y1 } => {
            let (mx, my) = ((x0 + x1) / 2.0, (y0 + y1) / 2.0);
            vec![(x0, y0), (x1, y0), (x1, y1), (x0, y1), (mx, y0), (x1, my), (mx, y1), (x0, my)]
        }
        Shape::Line { x0, y0, x1, y1 } => vec![(x0, y0), (x1, y1)],
        Shape::Circle { cx, cy, r } => vec![(cx + r, cy), (cx, cy + r), (cx - r, cy), (cx, cy - r)],
        Shape::Poly { .. } => s.corners().to_vec(),
        Shape::Spot { .. } | Shape::Delta { .. } => Vec::new(),
    }
}

/// The shape after handle `i` was dragged to `p`.
pub fn move_handle(s: &Shape, i: usize, p: (f32, f32)) -> Shape {
    match *s {
        Shape::Area { mut x0, mut y0, mut x1, mut y1 } => {
            match i {
                0 => (x0, y0) = p,
                1 => (x1, y0) = p,
                2 => (x1, y1) = p,
                3 => (x0, y1) = p,
                4 => y0 = p.1,
                5 => x1 = p.0,
                6 => y1 = p.1,
                _ => x0 = p.0,
            }
            Shape::Area { x0: x0.min(x1), y0: y0.min(y1), x1: x0.max(x1), y1: y0.max(y1) }
        }
        Shape::Line { x0, y0, x1, y1 } => {
            if i == 0 {
                Shape::Line { x0: p.0, y0: p.1, x1, y1 }
            } else {
                Shape::Line { x0, y0, x1: p.0, y1: p.1 }
            }
        }
        Shape::Circle { cx, cy, .. } => Shape::Circle { cx, cy, r: ((p.0 - cx).powi(2) + (p.1 - cy).powi(2)).sqrt().max(1.0) },
        Shape::Poly { mut pts, n } => {
            if i < n as usize {
                pts[i] = p;
            }
            Shape::Poly { pts, n }
        }
        s => s,
    }
}

/// Tools and emission values at one moment.
#[derive(Clone)]
pub struct Snapshot {
    tools: Vec<Tool>,
    emission: EmissionSettings,
    material: Option<String>,
    /// the same as text, to notice changes
    key: String,
}

#[derive(Default)]
pub struct Undo {
    now: Option<Snapshot>,
    done: Vec<Snapshot>,
    undone: Vec<Snapshot>,
}

impl Undo {
    pub fn reset(&mut self, s: Snapshot) {
        *self = Undo { now: Some(s), ..Default::default() };
    }

    pub fn can_undo(&self) -> bool {
        !self.done.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.undone.is_empty()
    }

    /// Remembers a change, if there is one.
    fn note(&mut self, s: Snapshot) {
        match self.now.take() {
            Some(old) if old.key != s.key => {
                self.done.push(old);
                self.undone.clear();
                if self.done.len() > MAX_STEPS {
                    self.done.remove(0);
                }
            }
            _ => {}
        }
        self.now = Some(s);
    }

    fn step(&mut self, back: bool) -> Option<Snapshot> {
        let (from, to) = if back { (&mut self.done, &mut self.undone) } else { (&mut self.undone, &mut self.done) };
        let s = from.pop()?;
        to.extend(self.now.replace(s.clone()));
        Some(s)
    }
}

impl ThermoApp {
    pub(super) fn snapshot(&self) -> Snapshot {
        let mut l = Lines::new();
        self.measurement_lines(&mut l);
        let ids: Vec<u32> = self.tools.iter().map(|t| t.id).collect();
        Snapshot { tools: self.tools.clone(), emission: self.emission, material: self.material.clone(), key: format!("{ids:?}{}", l.text()) }
    }

    /// One step per finished change: not while dragging or typing.
    pub(super) fn undo_tick(&mut self, ctx: &egui::Context) {
        if self.drag.is_none() && !ctx.input(|i| i.pointer.any_down()) && !ctx.egui_wants_keyboard_input() {
            let s = self.snapshot();
            self.undo.note(s);
        }
    }

    /// Makes what comes next a step of its own.
    pub(super) fn undo_mark(&mut self) {
        let s = self.snapshot();
        self.undo.note(s);
    }

    pub(super) fn undo_step(&mut self, back: bool) {
        self.undo_mark();
        let Some(s) = self.undo.step(back) else { return };
        for t in self.tools.iter().filter(|t| !s.tools.iter().any(|n| n.id == t.id)) {
            for k in tool_keys(t.id) {
                self.history.hide(k);
            }
        }
        self.tools = s.tools;
        self.emission = s.emission;
        self.material = s.material;
        let (w, h) = self.frame_size();
        for t in &mut self.tools {
            clamp_shape(&mut t.shape, w as f32, h as f32);
            let keys = tool_keys(t.id);
            for c in self.history.series.iter_mut().filter(|c| keys.contains(&c.key)) {
                c.gone = false; // its curve comes back too
            }
        }
        self.drag = None;
        let known = |id: Option<u32>| id.filter(|id| self.tools.iter().any(|t| t.id == *id));
        (self.selected_tool, self.analysis_region) = (known(self.selected_tool), known(self.analysis_region));
        // the picture may be older than what was restored, so this is the new state
        self.undo.now = Some(self.snapshot());
        self.log(if back { tr("Änderung rückgängig gemacht") } else { tr("Änderung wiederhergestellt") });
    }

    pub(super) fn undo_buttons(&mut self, ui: &mut egui::Ui) {
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui.add_enabled(self.undo.can_redo(), egui::Button::new("↷")).on_hover_text(tr("Wiederherstellen (Strg+Y)")).clicked() {
                self.undo_step(false);
            }
            if ui.add_enabled(self.undo.can_undo(), egui::Button::new("↶")).on_hover_text(tr("Rückgängig (Strg+Z)")).clicked() {
                self.undo_step(true);
            }
        });
    }

    /// The handle of the selected tool under the pointer.
    pub(super) fn handle_at(&self, p: Pos2, to_screen: &impl Fn(f32, f32) -> Pos2) -> Option<(u32, usize)> {
        if !matches!(self.mode, ToolMode::Select | ToolMode::Spot) {
            return None;
        }
        let t = self.tools.iter().find(|t| Some(t.id) == self.selected_tool)?;
        let (i, d) = handles(&t.shape)
            .iter()
            .map(|h| to_screen(h.0, h.1).distance(p))
            .enumerate()
            .min_by(|a, b| a.1.total_cmp(&b.1))?;
        (d <= GRIP).then_some((t.id, i))
    }

    pub(super) fn draw_handles(&self, painter: &egui::Painter, to_screen: &impl Fn(f32, f32) -> Pos2) {
        if !matches!(self.mode, ToolMode::Select | ToolMode::Spot) {
            return;
        }
        let Some(t) = self.tools.iter().find(|t| Some(t.id) == self.selected_tool) else { return };
        for h in handles(&t.shape) {
            let r = Rect::from_center_size(to_screen(h.0, h.1), Vec2::splat(9.0));
            painter.rect_filled(r, 2.0, Color32::WHITE);
            painter.rect_stroke(r, 2.0, Stroke::new(1.5, Color32::BLACK), StrokeKind::Outside);
        }
    }

    /// Adds the difference `a` minus `b`.
    pub(super) fn add_delta(&mut self, a: u32, b: u32) -> Option<u32> {
        let ok = |id: u32| self.tools.iter().any(|t| t.id == id && !t.is_diff());
        if a == b || !ok(a) || !ok(b) || !self.tool_room() {
            return None;
        }
        let id = self.add_tool(Shape::Delta { a, b });
        let t = self.tools.last_mut().unwrap();
        (t.hi, t.lo) = (10.0, -10.0);
        let msg = trf!("Differenz {name} = {a} minus {b} hinzugefügt", name = t.name.clone(), a = self.tool_name(a), b = self.tool_name(b));
        self.log(msg);
        Some(id)
    }

    pub(super) fn delta_ui(&mut self, ui: &mut egui::Ui) {
        let list: Vec<(u32, String)> = self.tools.iter().filter(|t| !t.is_diff()).map(|t| (t.id, t.name.clone())).collect();
        if list.len() < 2 {
            return;
        }
        let (mut a, mut b) = self.delta_pick;
        // the first two tools until something else is chosen
        for (p, i) in [(&mut a, 0), (&mut b, 1)] {
            if !list.iter().any(|l| Some(l.0) == *p) {
                *p = Some(list[i].0);
            }
        }
        ui.horizontal_wrapped(|ui| {
            ui.label(tr("Differenz ΔT:"));
            for (p, salt) in [(&mut a, "delta_a"), (&mut b, "delta_b")] {
                if salt == "delta_b" {
                    ui.label(tr("minus"));
                }
                let name = list.iter().find(|l| Some(l.0) == *p).map(|l| l.1.as_str()).unwrap_or("");
                egui::ComboBox::from_id_salt(salt).width(64.0).selected_text(name).show_ui(ui, |ui| {
                    for (id, name) in &list {
                        ui.selectable_value(p, Some(*id), name);
                    }
                });
            }
            let pair = a.zip(b).filter(|(a, b)| a != b);
            if ui.add_enabled(pair.is_some(), egui::Button::new(tr("Hinzufügen"))).clicked() {
                if let Some((a, b)) = pair {
                    self.selected_tool = self.add_delta(a, b).or(self.selected_tool);
                }
            }
        });
        self.delta_pick = (a, b);
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::test_app;
    use super::*;

    #[test]
    fn handles_change_only_what_they_should() {
        let a = Shape::Area { x0: 10.0, y0: 20.0, x1: 30.0, y1: 40.0 };
        assert_eq!(move_handle(&a, 2, (35.0, 50.0)), Shape::Area { x0: 10.0, y0: 20.0, x1: 35.0, y1: 50.0 });
        assert_eq!(move_handle(&a, 7, (5.0, 99.0)), Shape::Area { x0: 5.0, y0: 20.0, x1: 30.0, y1: 40.0 });
        // dragged across the opposite corner
        assert_eq!(move_handle(&a, 0, (50.0, 60.0)), Shape::Area { x0: 30.0, y0: 40.0, x1: 50.0, y1: 60.0 });
        let l = Shape::Line { x0: 1.0, y0: 1.0, x1: 5.0, y1: 5.0 };
        assert_eq!(move_handle(&l, 1, (9.0, 2.0)), Shape::Line { x0: 1.0, y0: 1.0, x1: 9.0, y1: 2.0 });
        let c = Shape::Circle { cx: 10.0, cy: 10.0, r: 3.0 };
        assert_eq!(move_handle(&c, 0, (10.0, 16.0)), Shape::Circle { cx: 10.0, cy: 10.0, r: 6.0 });
        let p = move_handle(&Shape::poly(&[(0.0, 0.0), (4.0, 0.0), (4.0, 4.0)]), 1, (9.0, 1.0));
        assert_eq!(p.corners(), &[(0.0, 0.0), (9.0, 1.0), (4.0, 4.0)]);
        // every handle lies where the shape is changed
        for s in [a, l, c, p] {
            for (i, h) in handles(&s).into_iter().enumerate() {
                assert_eq!(move_handle(&s, i, h), s, "Griff {i}");
            }
        }
    }

    /// Drags a corner in the drawn picture with a simulated mouse.
    #[test]
    fn dragging_a_handle_in_the_window() {
        let (mut app, _cmds, dir) = test_app("griffe");
        let ctx = app.egui_ctx.clone();
        app.tools.clear();
        app.incoming(super::super::tests::picture());
        app.process(&ctx);
        let id = app.add_tool(Shape::Area { x0: 20.0, y0: 30.0, x1: 60.0, y1: 70.0 });
        app.selected_tool = Some(id);
        app.undo.reset(app.snapshot());
        // the picture fills the width beside the colour scale
        let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(1000.0, 800.0));
        let k = (1000.0 - 78.0) / 256.0;
        let at = |x: f32, y: f32| Pos2::new((x + 0.5) * k, 400.0 + (y + 0.5 - 96.0) * k);
        let button = |pos, pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
        let steps = [
            vec![egui::Event::PointerMoved(at(60.0, 70.0))],
            vec![button(at(60.0, 70.0), true)],
            vec![egui::Event::PointerMoved(at(70.0, 75.0))],
            vec![egui::Event::PointerMoved(at(90.0, 100.0))],
            vec![button(at(90.0, 100.0), false)],
            vec![],
        ];
        for (i, events) in steps.into_iter().enumerate() {
            let input = egui::RawInput { screen_rect: Some(screen), time: Some(i as f64 * 0.1), events, ..Default::default() };
            let _ = ctx.run_ui(input, |ui| {
                egui::CentralPanel::default().frame(egui::Frame::new()).show(ui, |ui| app.image_view(ui));
                app.undo_tick(&ctx);
            });
        }
        let Shape::Area { x0, y0, x1, y1 } = app.tools[0].shape else { panic!() };
        assert!((x0 - 20.0).abs() < 0.01 && (y0 - 30.0).abs() < 0.01 && (x1 - 90.0).abs() < 0.2 && (y1 - 100.0).abs() < 0.2, "{x0} {y0} {x1} {y1}");
        // the whole drag is one step
        app.undo_step(true);
        assert_eq!(app.tools[0].shape, Shape::Area { x0: 20.0, y0: 30.0, x1: 60.0, y1: 70.0 });
        assert!(!app.undo.can_undo());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn undo_and_redo_bring_back_tools_and_emission() {
        let (mut app, _cmds, dir) = test_app("rueckgaengig");
        let ctx = app.egui_ctx.clone();
        app.tools.clear();
        app.undo.reset(app.snapshot());
        let a = app.add_tool(Shape::Spot { x: 1.0, y: 2.0 });
        app.undo_tick(&ctx);
        app.undo_tick(&ctx); // nothing new
        app.tools[0].name = "Lager".into();
        app.undo_tick(&ctx);
        app.emission.emissivity = 0.5;
        app.undo_tick(&ctx);
        app.history.ensure(tool_keys(a)[0], "Lager", HOT, false);
        app.remove_tool(a);
        assert!(app.history.series.iter().any(|s| s.gone));
        app.undo_step(true);
        assert_eq!(app.tools[0].name, "Lager");
        assert_eq!(app.tools[0].id, a);
        assert!(app.history.series.iter().all(|s| !s.gone), "die Kurve ist wieder da");
        app.undo_step(true);
        assert_eq!(app.emission.emissivity, 0.95);
        app.undo_step(true);
        assert_eq!(app.tools[0].name, "P1");
        app.undo_step(false);
        app.undo_step(false);
        assert_eq!((app.tools[0].name.as_str(), app.emission.emissivity), ("Lager", 0.5));
        // a new change ends the redo list
        app.tools[0].hi = 77.0;
        app.undo_tick(&ctx);
        assert!(!app.undo.can_redo());
        for _ in 0..20 {
            app.undo_step(true);
        }
        assert!(app.tools.is_empty() && !app.undo.can_undo());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn deleting_a_tool_takes_its_differences_along() {
        let (mut app, _cmds, dir) = test_app("differenz_loeschen");
        app.tools.clear();
        let a = app.add_tool(Shape::Spot { x: 1.0, y: 2.0 });
        let b = app.add_tool(Shape::Spot { x: 5.0, y: 2.0 });
        let d = app.add_delta(a, b).unwrap();
        assert!(app.add_delta(a, d).is_none(), "keine Differenz einer Differenz");
        assert!(app.add_delta(a, a).is_none());
        app.remove_tool(b);
        assert_eq!(app.tools.len(), 1);
        while app.tools.len() < MAX_TOOLS {
            app.add_tool(Shape::Spot { x: 1.0, y: 1.0 });
        }
        assert!(app.notice.is_none());
        assert!(!app.tool_room());
        assert!(app.notice.take().unwrap().contains("höchstens 16"));
        let names: std::collections::HashSet<String> = app.tools.iter().map(|t| t.name.clone()).collect();
        assert_eq!(names.len(), MAX_TOOLS, "jeder Name nur einmal");
        let _ = std::fs::remove_dir_all(dir);
    }
}

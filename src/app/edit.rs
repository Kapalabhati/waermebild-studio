//! Changing tools at their handles, undo and redo, and the difference of two tools.

use super::*;

const MAX_STEPS: usize = 100;
const GRIP: f32 = 9.0;
const ARROWS: [(egui::Key, f32, f32); 4] =
    [(egui::Key::ArrowLeft, -1.0, 0.0), (egui::Key::ArrowRight, 1.0, 0.0), (egui::Key::ArrowUp, 0.0, -1.0), (egui::Key::ArrowDown, 0.0, 1.0)];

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

/// The shape moved by whole steps, but not beyond the border of the picture (`w` × `h` pixels).
pub fn nudged(s: &Shape, dx: f32, dy: f32, w: f32, h: f32) -> Shape {
    let (x0, y0, x1, y1) = match *s {
        Shape::Circle { cx, cy, .. } => (cx, cy, cx, cy), // may stand out, like when dragged
        _ => s.bbox(),
    };
    let by = |d: f32, lo: f32, hi: f32, max: f32| d.clamp((-lo).min(0.0), (max - 1.0 - hi).max(0.0));
    s.translate(by(dx, x0, x1, w), by(dy, y0, y1, h))
}

/// Position of the selected tool as numbers (pixels from the upper left corner).
pub fn position_ui(ui: &mut egui::Ui, s: &mut Shape, w: usize, h: usize) {
    let (mx, my) = (w as f32 - 1.0, h as f32 - 1.0);
    let field = |ui: &mut egui::Ui, v: &mut f32, lo: f32, hi: f32| {
        // a position between two pixels is only rounded when the field is used
        let mut n = v.round();
        if ui.add(egui::DragValue::new(&mut n).speed(0.2).range(lo.ceil()..=hi.max(lo).floor()).max_decimals(0)).changed() {
            *v = n;
        }
    };
    let name = |ui: &mut egui::Ui, t: &str| {
        ui.label(RichText::new(t).small().color(colors().muted));
    };
    ui.horizontal(|ui| match s {
        Shape::Spot { x, y } => {
            name(ui, tr("Position x, y:"));
            field(ui, x, 0.0, mx);
            field(ui, y, 0.0, my);
            name(ui, tr("3×3-Mittel"));
        }
        Shape::Area { x0, y0, x1, y1 } => {
            name(ui, tr("von x, y:"));
            field(ui, x0, 0.0, *x1);
            field(ui, y0, 0.0, *y1);
            name(ui, tr("bis:"));
            field(ui, x1, *x0, mx);
            field(ui, y1, *y0, my);
        }
        Shape::Line { x0, y0, x1, y1 } => {
            name(ui, tr("von x, y:"));
            field(ui, x0, 0.0, mx);
            field(ui, y0, 0.0, my);
            name(ui, tr("bis:"));
            field(ui, x1, 0.0, mx);
            field(ui, y1, 0.0, my);
        }
        Shape::Circle { cx, cy, r } => {
            name(ui, tr("Mitte x, y:"));
            field(ui, cx, 0.0, mx);
            field(ui, cy, 0.0, my);
            name(ui, tr("Radius:"));
            field(ui, r, 1.0, mx.max(my));
        }
        Shape::Poly { .. } => {
            let (x0, y0, x1, y1) = s.bbox();
            let (mut x, mut y) = (x0, y0);
            name(ui, tr("links oben x, y:"));
            field(ui, &mut x, 0.0, mx - (x1 - x0));
            field(ui, &mut y, 0.0, my - (y1 - y0));
            if (x, y) != (x0, y0) {
                *s = nudged(s, x - x0, y - y0, w as f32, h as f32);
            }
        }
        Shape::Delta { .. } => {}
    });
}

/// Begins the text of a copied tool on the clipboard; a line of the settings file follows.
const CLIP: &str = "wbs-werkzeug:";

pub fn clip_text(t: &Tool) -> String {
    format!("{CLIP}{}", tool_to_text(t, &[]))
}

/// Tools and emission values at one moment.
#[derive(Clone)]
pub struct Snapshot {
    tools: Vec<Tool>,
    emission: EmissionSettings,
    material: Option<String>,
    /// which calibration was in, see `calib.rs`
    turn: u32,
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

/// The same place of the object after the picture was turned or mirrored.
fn turned(s: &Shape, size: (usize, usize), from: Turn, to: Turn) -> Shape {
    let t = |x: f32, y: f32| turn_point((x, y), size, from, to);
    match *s {
        Shape::Spot { x, y } => {
            let (x, y) = t(x, y);
            Shape::Spot { x, y }
        }
        Shape::Area { x0, y0, x1, y1 } => {
            let (a, b) = (t(x0, y0), t(x1, y1));
            Shape::Area { x0: a.0.min(b.0), y0: a.1.min(b.1), x1: a.0.max(b.0), y1: a.1.max(b.1) }
        }
        Shape::Line { x0, y0, x1, y1 } => {
            let ((x0, y0), (x1, y1)) = (t(x0, y0), t(x1, y1));
            Shape::Line { x0, y0, x1, y1 }
        }
        Shape::Circle { cx, cy, r } => {
            let (cx, cy) = t(cx, cy);
            Shape::Circle { cx, cy, r }
        }
        Shape::Poly { .. } => Shape::poly(&s.corners().iter().map(|p| t(p.0, p.1)).collect::<Vec<_>>()),
        Shape::Delta { .. } => *s,
    }
}

impl ThermoApp {
    /// The live pictures come turned or mirrored from now on: every tool stays on its object, also
    /// in the steps that can be undone. `size`: the picture as the camera delivers it.
    pub(super) fn turn_tools(&mut self, size: (usize, usize)) {
        let (from, to) = (self.tools_turn, self.turn());
        if from == to {
            return;
        }
        self.tools_turn = to;
        // the still picture shows the old side
        (self.frozen, self.still, self.drag) = (false, None, None);
        for p in &mut self.poly_draft {
            *p = turn_point(*p, size, from, to);
        }
        let u = &mut self.undo;
        let steps = u.now.iter_mut().chain(&mut u.done).chain(&mut u.undone).flat_map(|s| &mut s.tools);
        for t in steps.chain(&mut self.tools) {
            t.shape = turned(&t.shape, size, from, to);
        }
        if self.undo.now.is_some() {
            self.undo_turned();
        }
    }

    /// Turning is no step to undo, but a change made just before it stays one.
    fn undo_turned(&mut self) {
        let mut key = self.undo.now.take();
        if let Some(s) = &mut key {
            let mine = std::mem::replace(&mut self.tools, s.tools.clone());
            let e = std::mem::replace(&mut self.emission, s.emission);
            let m = std::mem::replace(&mut self.material, s.material.clone());
            s.key = self.snapshot().key;
            (self.tools, self.emission, self.material) = (mine, e, m);
        }
        self.undo.now = key;
    }

    pub(super) fn snapshot(&self) -> Snapshot {
        let mut l = Lines::new();
        self.measurement_lines(&mut l);
        put_cal(&mut l, &self.emission.cal);
        let ids: Vec<u32> = self.tools.iter().map(|t| t.id).collect();
        Snapshot { tools: self.tools.clone(), emission: self.emission, material: self.material.clone(), turn: self.cal.turn, key: format!("{ids:?}{}", l.text()) }
    }

    /// One step per finished change: not while dragging or typing.
    pub(super) fn undo_tick(&mut self, ctx: &egui::Context) {
        let busy = |i: &egui::InputState| i.pointer.any_down() || ARROWS.iter().any(|a| i.key_down(a.0));
        if self.drag.is_none() && !ctx.input(busy) && !ctx.egui_wants_keyboard_input() {
            let s = self.snapshot();
            self.undo.note(s);
        }
    }

    /// Makes what comes next a step of its own.
    pub(super) fn undo_mark(&mut self) {
        let s = self.snapshot();
        self.undo.note(s);
    }

    /// What was just changed is no step to undo.
    pub(super) fn undo_here(&mut self) {
        self.undo.now = Some(self.snapshot());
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
        // points of an opened recording must not get into those of the camera, nor the other way round
        let cal = if s.turn == self.cal.turn { s.emission.cal } else { self.emission.cal };
        self.emission = EmissionSettings { cal, ..s.emission };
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

    /// The selected tool as text for the clipboard. A difference belongs to its two tools and
    /// cannot be copied.
    pub(super) fn copied_tool(&mut self) -> Option<String> {
        let t = self.tools.iter().find(|t| Some(t.id) == self.selected_tool)?;
        if t.is_diff() {
            self.log(tr("Eine Differenz lässt sich nicht kopieren"));
            return None;
        }
        let text = clip_text(t);
        let msg = trf!("Messwerkzeug {name} kopiert – einfügen mit Strg+V", name = t.name);
        self.log(msg);
        Some(text)
    }

    /// Adds the tool of a text from `copied_tool`, a little beside the first one. Any other text
    /// is ignored.
    pub(super) fn paste_tool(&mut self, text: &str) -> Option<u32> {
        let saved = tool_from_text(text.trim().strip_prefix(CLIP)?).filter(|t| !t.is_diff())?;
        if !self.tool_room() {
            return None;
        }
        self.undo_mark();
        let (w, h) = self.frame_size();
        let (w, h) = (w as f32, h as f32);
        let mut shape = saved.shape;
        clamp_shape(&mut shape, w, h);
        // the first free place in one of the four directions, so copies never cover each other
        let free = (1..=30).flat_map(|k| [(1.0, 1.0), (-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0)].map(|(x, y)| (x * 8.0 * k as f32, y * 8.0 * k as f32)));
        let mut places = free.filter(|d| nudged(&shape, d.0, d.1, w, h) == shape.translate(d.0, d.1)).map(|d| shape.translate(d.0, d.1));
        let place = places.find(|s| !self.tools.iter().any(|t| t.shape == *s)).unwrap_or(shape);
        let id = self.add_tool(place);
        let taken: Vec<String> = self.tools.iter().map(|t| t.name.clone()).collect();
        let t = self.tools.last_mut().unwrap();
        // „P1“ becomes the next free number, a name of one's own gets one: „Lager 2“
        let own = saved.name.trim().trim_end_matches(|c: char| c.is_ascii_digit());
        let auto = own == t.name.trim_end_matches(|c: char| c.is_ascii_digit()) || own.is_empty();
        let name = if auto { t.name.clone() } else { (1..).map(|n| if n == 1 { saved.name.clone() } else { format!("{} {n}", own.trim_end()) }).find(|n| !taken.contains(n)).unwrap() };
        *t = Tool { id, name: name.clone(), color: t.color, shape: place, ..saved };
        self.selected_tool = Some(id);
        self.log(trf!("Messwerkzeug {name} eingefügt", name = name));
        Some(id)
    }

    /// Moves the selected tool with the arrow keys, one pixel or with Shift ten.
    pub(super) fn arrow_keys(&mut self, ctx: &egui::Context) {
        let mut by = (0.0, 0.0);
        ctx.input(|i| {
            for e in &i.events {
                let egui::Event::Key { key, pressed: true, modifiers: m, .. } = e else { continue };
                if m.ctrl || m.alt || m.command {
                    continue;
                }
                if let Some(a) = ARROWS.iter().find(|a| a.0 == *key) {
                    let step = if m.shift { 10.0 } else { 1.0 };
                    by = (by.0 + a.1 * step, by.1 + a.2 * step);
                }
            }
        });
        if by == (0.0, 0.0) || self.drag.is_some() {
            return;
        }
        let (w, h) = self.frame_size();
        if let Some(t) = self.tools.iter_mut().find(|t| Some(t.id) == self.selected_tool && !t.is_diff()) {
            t.shape = nudged(&t.shape, by.0, by.1, w as f32, h as f32);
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
    fn copied_tools_keep_everything_but_place_and_name() {
        let (mut app, _cmds, dir) = test_app("kopieren");
        app.tools.clear();
        assert!(app.copied_tool().is_none(), "nichts angeklickt");
        let a = app.add_tool(Shape::Area { x0: 20.0, y0: 30.0, x1: 60.0, y1: 70.0 });
        let t = &mut app.tools[0];
        (t.hi_on, t.hi, t.hi_metric, t.hi_wait) = (true, 65.5, Metric::Avg, 5.0);
        (t.emissivity, t.metrics, t.in_chart) = (Some(0.8), [false, true, true], false);
        app.selected_tool = Some(a);
        app.undo.reset(app.snapshot());
        let text = app.copied_tool().unwrap();
        let b = app.paste_tool(&text).unwrap();
        assert_eq!((app.selected_tool, app.tools.len()), (Some(b), 2));
        let (x, y) = (&app.tools[0], &app.tools[1]);
        assert_eq!(y.shape, Shape::Area { x0: 28.0, y0: 38.0, x1: 68.0, y1: 78.0 });
        assert!(x.name != y.name && x.color != y.color && x.id != y.id);
        assert_eq!(tool_to_text(x, &[]).split(' ').skip(3).take(6).collect::<Vec<_>>(), tool_to_text(y, &[]).split(' ').skip(3).take(6).collect::<Vec<_>>());
        assert_eq!(y.emissivity, Some(0.8));
        // again and again: never on top of each other, always inside, names of one's own are numbered
        app.tools[0].name = "Lager".into();
        let text = { app.selected_tool = Some(a); app.copied_tool().unwrap() };
        while app.tools.len() < MAX_TOOLS {
            app.paste_tool(&text).unwrap();
        }
        assert_eq!((app.tools[2].name.as_str(), app.tools[3].name.as_str()), ("Lager 2", "Lager 3"));
        for (i, t) in app.tools.iter().enumerate() {
            let (x0, y0, x1, y1) = t.shape.bbox();
            assert!(x0 >= 0.0 && y0 >= 0.0 && x1 <= 255.0 && y1 <= 191.0 && x1 - x0 == 40.0);
            assert!(app.tools[..i].iter().all(|o| o.shape != t.shape && o.name != t.name));
        }
        assert!(app.paste_tool(&text).is_none() && app.notice.take().unwrap().contains("höchstens 16"));
        // each copy is one step back
        app.undo_step(true);
        assert_eq!(app.tools.len(), MAX_TOOLS - 1);
        // foreign and damaged texts
        for t in ["", "Hallo", "wbs-werkzeug:", "wbs-werkzeug:bereich 1,2", &text[..30], "wbs-werkzeug:differenz 1,2 #5ac8ff 100 ja nein 60 nein 5 D1"] {
            assert!(app.paste_tool(t).is_none(), "{t}");
        }
        assert_eq!(app.tools.len(), MAX_TOOLS - 1);
        // a tool from a larger picture comes into this one
        assert!(app.paste_tool("wbs-werkzeug:punkt 600,400 #5ac8ff 100 ja nein 60 nein 5 P1").is_some());
        let (x, y, _, _) = app.tools.last().unwrap().shape.bbox();
        assert!(x <= 255.0 && y <= 191.0);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn moving_stops_at_the_border() {
        let (w, h) = (256.0, 192.0);
        let l = Shape::Line { x0: 250.0, y0: 5.0, x1: 200.0, y1: 9.0 };
        assert_eq!(nudged(&l, 1.0, -1.0, w, h), Shape::Line { x0: 251.0, y0: 4.0, x1: 201.0, y1: 8.0 });
        assert_eq!(nudged(&l, 10.0, -10.0, w, h), Shape::Line { x0: 255.0, y0: 0.0, x1: 205.0, y1: 4.0 }, "Länge bleibt");
        let c = Shape::Circle { cx: 3.0, cy: 3.0, r: 9.0 };
        assert_eq!(nudged(&c, -10.0, 1.0, w, h), Shape::Circle { cx: 0.0, cy: 4.0, r: 9.0 });
        let a = Shape::Area { x0: 0.0, y0: 0.0, x1: 255.0, y1: 191.0 };
        assert_eq!(nudged(&a, 10.0, -10.0, w, h), a);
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

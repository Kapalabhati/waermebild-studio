//! Enlarging the picture in the window.
//!
//! Only the rectangle the whole picture is drawn into changes. Tools, marks and the pointer are
//! converted with this rectangle alone, so they fit at every size. Photos, videos and the
//! stream always show the whole picture.

use super::*;

const MOST: f32 = 16.0;

pub struct View {
    /// 1 = the whole picture
    zoom: f32,
    /// point of the picture in the middle of the window, 0 … 1
    middle: Vec2,
    /// rotation and mirroring of the pictures so far
    turn: (u8, bool, bool),
    /// the picture itself is being dragged
    pub grab: bool,
}

impl Default for View {
    fn default() -> Self {
        Self { zoom: 1.0, middle: Vec2::splat(0.5), turn: (0, false, false), grab: false }
    }
}

/// Point of the camera picture → the same point in the turned picture.
fn turned(p: Vec2, (q, h, v): (u8, bool, bool)) -> Vec2 {
    let mut r = match q % 4 {
        0 => p,
        1 => Vec2::new(1.0 - p.y, p.x),
        2 => Vec2::new(1.0 - p.x, 1.0 - p.y),
        _ => Vec2::new(p.y, 1.0 - p.x),
    };
    if h {
        r.x = 1.0 - r.x;
    }
    if v {
        r.y = 1.0 - r.y;
    }
    r
}

fn turned_back(mut p: Vec2, (q, h, v): (u8, bool, bool)) -> Vec2 {
    if h {
        p.x = 1.0 - p.x;
    }
    if v {
        p.y = 1.0 - p.y;
    }
    turned(p, ((4 - q % 4) % 4, false, false))
}

impl View {
    pub fn zoomed(&self) -> bool {
        self.zoom > 1.0
    }

    pub fn reset(&mut self) {
        (self.zoom, self.middle, self.grab) = (1.0, Vec2::splat(0.5), false);
    }

    /// Size of the whole picture on the screen; it just fits at zoom 1.
    fn size(&self, area: Rect, w: usize, h: usize) -> Vec2 {
        let aspect = w as f32 / h as f32;
        let mut size = Vec2::new(area.width(), area.width() / aspect);
        if size.y > area.height() {
            size = Vec2::new(area.height() * aspect, area.height());
        }
        size * self.zoom
    }

    /// Rectangle of the whole picture. It may be larger than `area`, but leaves no gap that
    /// could be filled.
    pub fn rect(&mut self, area: Rect, w: usize, h: usize) -> Rect {
        let size = self.size(area, w, h);
        for i in 0..2 {
            let half = 0.5 * area.size()[i] / size[i].max(1e-3);
            self.middle[i] = if half >= 0.5 { 0.5 } else { self.middle[i].clamp(half, 1.0 - half) };
        }
        Rect::from_center_size(area.center() + (Vec2::splat(0.5) - self.middle) * size, size)
    }

    /// Enlarges by `factor`; the point of the picture under `at` stays there.
    pub fn zoom_at(&mut self, factor: f32, at: Pos2, area: Rect, w: usize, h: usize) {
        let old = self.rect(area, w, h);
        let p = (at - old.min) / old.size();
        self.zoom = (self.zoom * factor).clamp(1.0, MOST);
        if self.zoom < 1.01 {
            return self.reset();
        }
        self.middle = p + (area.center() - at) / self.size(area, w, h);
        self.rect(area, w, h);
    }

    /// With the keyboard: around the middle of the window.
    pub fn step(&mut self, factor: f32) {
        self.zoom = (self.zoom * factor).clamp(1.0, MOST);
        if self.zoom < 1.01 {
            self.reset();
        }
    }

    pub fn pan(&mut self, by: Vec2, area: Rect, w: usize, h: usize) {
        self.middle -= by / self.size(area, w, h);
        self.rect(area, w, h);
    }

    /// The pictures come turned or mirrored from now on: the same detail stays in view.
    pub fn follow(&mut self, turn: (u8, bool, bool)) {
        if turn != self.turn {
            self.middle = turned(turned_back(self.middle, self.turn), turn);
            self.turn = turn;
        }
    }

    /// „3,5×“
    pub fn text(&self) -> String {
        format!("{}×", fmt_num(self.zoom, 1))
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{picture, test_app};
    use super::*;

    const SCREEN: Vec2 = Vec2::new(1000.0, 800.0);

    /// Drives the picture with a simulated mouse.
    struct Mouse {
        time: f64,
        ctx: egui::Context,
    }

    impl Mouse {
        fn act(&mut self, app: &mut ThermoApp, steps: Vec<egui::Event>) {
            for e in steps {
                self.time += 0.05;
                let input = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, SCREEN)), time: Some(self.time), events: vec![e], ..Default::default() };
                let ctx = self.ctx.clone();
                let _ = ctx.run_ui(input, |ui| {
                    app.process(&ctx);
                    app.shortcuts(&ctx);
                    egui::CentralPanel::default().frame(egui::Frame::new()).show(ui, |ui| app.image_view(ui));
                });
            }
        }

        fn drag(&mut self, app: &mut ThermoApp, b: egui::PointerButton, from: Pos2, to: Pos2) {
            let middle = from + (to - from) * 0.5;
            self.act(app, vec![moved(from), moved(from), button(b, from, true), moved(middle), moved(to), button(b, to, false)]);
        }

        fn click(&mut self, app: &mut ThermoApp, p: Pos2) {
            self.time += 1.0; // no double click
            self.act(app, vec![moved(p), moved(p), button(egui::PointerButton::Primary, p, true), button(egui::PointerButton::Primary, p, false)]);
        }

        fn wheel(&mut self, app: &mut ThermoApp, p: Pos2, y: f32) {
            let w = egui::Event::MouseWheel { unit: egui::MouseWheelUnit::Point, delta: Vec2::new(0.0, y), modifiers: Default::default(), phase: egui::TouchPhase::Move, source: egui::MouseWheelSource::Unknown };
            self.act(app, vec![moved(p), moved(p), w]);
            // smooth scrolling runs out
            self.act(app, vec![moved(p); 40]);
        }
    }

    fn moved(p: Pos2) -> egui::Event {
        egui::Event::PointerMoved(p)
    }

    fn button(button: egui::PointerButton, pos: Pos2, pressed: bool) -> egui::Event {
        egui::Event::PointerButton { pos, button, pressed, modifiers: Default::default() }
    }

    fn area() -> Rect {
        Rect::from_min_max(Pos2::ZERO, Pos2::new(SCREEN.x - 78.0, SCREEN.y))
    }

    /// Middle of a pixel on the screen, calculated independently of the program's own conversion.
    fn pixel(app: &mut ThermoApp, x: f32, y: f32) -> Pos2 {
        let (w, h) = app.frame_size();
        let r = app.view.rect(area(), w, h);
        r.min + Vec2::new((x + 0.5) / w as f32, (y + 0.5) / h as f32) * r.size()
    }

    fn setup(name: &str) -> (ThermoApp, PathBuf, Mouse) {
        let (mut app, _cmds, dir) = test_app(name);
        app.tools.clear();
        app.source = Source::Camera("Testkamera".into());
        app.noise_filter = 0;
        app.incoming(picture());
        let ctx = app.egui_ctx.clone();
        (app, dir, Mouse { time: 0.0, ctx })
    }

    #[test]
    fn whole_picture_as_before_and_point_under_the_pointer_stays() {
        let mut v = View::default();
        let a = area();
        let r = v.rect(a, 256, 192);
        assert_eq!(r, Rect::from_center_size(a.center(), Vec2::new(922.0, 691.5)));
        let p = Pos2::new(300.0, 500.0);
        let before = (p - r.min) / r.size();
        for _ in 0..8 {
            v.zoom_at(1.3, p, a, 256, 192);
        }
        let r = v.rect(a, 256, 192);
        assert!(((p - r.min) / r.size() - before).length() < 1e-4 && v.zoom > 8.0);
        // never beyond the border, never larger than allowed
        v.pan(Vec2::new(9e4, -9e4), a, 256, 192);
        let r = v.rect(a, 256, 192);
        assert!(r.left().abs() < 0.01 && (r.bottom() - a.bottom()).abs() < 0.01);
        v.zoom_at(1e6, p, a, 256, 192);
        assert_eq!(v.zoom, MOST);
        v.zoom_at(1e-6, p, a, 256, 192);
        assert!(!v.zoomed() && v.rect(a, 256, 192).center() == a.center());
    }

    #[test]
    fn view_turns_with_the_picture() {
        // the hottest pixel of the turned picture is where the calculation says
        let mut f = ThermalFrame { w: 8, h: 6, raw: vec![0; 48] };
        f.raw[6 + 8] = 9; // x 6, y 1
        let at = |f: &ThermalFrame| {
            let i = f.raw.iter().position(|v| *v == 9).unwrap();
            Vec2::new(((i % f.w) as f32 + 0.5) / f.w as f32, ((i / f.w) as f32 + 0.5) / f.h as f32)
        };
        for old in 0..16u8 {
            for new in 0..16u8 {
                let t = |k: u8| (k % 4, k & 4 != 0, k & 8 != 0);
                let turn = |k| at(&f.transformed(t(k).0, t(k).1, t(k).2));
                let mut v = View { zoom: 4.0, middle: turn(old), turn: t(old), grab: false };
                v.follow(t(new));
                assert!((v.middle - turn(new)).length() < 1e-5, "{old} {new}");
            }
        }
    }

    /// Points, handles and moving hit exactly, whatever is shown and however it is turned.
    #[test]
    fn tools_hit_exactly_when_enlarged_and_turned() {
        for (rotation, flip_h, flip_v) in [(0, false, false), (1, false, false), (2, true, false), (3, true, true)] {
            let (mut app, dir, mut m) = setup(&format!("lupe_{rotation}"));
            (app.rotation, app.flip_h, app.flip_v) = (rotation, flip_h, flip_v);
            app.incoming(picture());
            let (w, h) = app.frame_size();
            let target = (w as f32 * 0.7, h as f32 * 0.3);
            let target = (target.0.round(), target.1.round());
            let p = pixel(&mut app, target.0, target.1);
            m.wheel(&mut app, p, 500.0);
            assert!(app.view.zoom > 4.0, "{}", app.view.zoom);
            let after = pixel(&mut app, target.0, target.1);
            assert!(after.distance(p) < 1.0, "der Punkt unter der Maus bleibt: {p} {after}");
            // moved aside with the middle button: no tool
            app.mode = ToolMode::Line;
            m.drag(&mut app, egui::PointerButton::Middle, p, p + Vec2::new(60.0, 40.0));
            assert!(app.tools.is_empty() && pixel(&mut app, target.0, target.1).distance(p + Vec2::new(60.0, 40.0)) < 1.0);

            // a point exactly on this pixel
            app.mode = ToolMode::Spot;
            let p = pixel(&mut app, target.0, target.1);
            for near in [Vec2::ZERO, Vec2::splat(1.4)] {
                app.tools.clear();
                let near = near * app.view.zoom;
                m.click(&mut app, p + near);
                assert_eq!(app.tools[0].shape, Shape::Spot { x: target.0, y: target.1 });
            }
            m.act(&mut app, vec![moved(p)]); // measured with the next picture shown
            let (tx, ty) = (target.0 as usize, target.1 as usize);
            let want = (0..9).map(|i| app.temps[(ty + i / 3 - 1) * w + tx + i % 3 - 1]).sum::<f32>() / 9.0;
            assert!((app.tools[0].reading.value - want).abs() < 0.03, "{} {want}", app.tools[0].reading.value);

            // an area of exactly this size, then one handle, then the whole area
            app.tools.clear();
            app.mode = ToolMode::Area;
            app.area_kind = AreaKind::Rect;
            let (a, b) = (pixel(&mut app, target.0, target.1), pixel(&mut app, target.0 + 8.0, target.1 + 6.0));
            m.drag(&mut app, egui::PointerButton::Primary, a, b);
            let near = |s: Shape, want: [f32; 4]| {
                let (x0, y0, x1, y1) = s.bbox();
                [x0, y0, x1, y1].iter().zip(want).all(|(a, b)| (a - b).abs() < 0.02)
            };
            let (x, y) = target;
            assert!(near(app.tools[0].shape, [x, y, x + 8.0, y + 6.0]), "{:?}", app.tools[0].shape);
            app.mode = ToolMode::Select;
            let c = pixel(&mut app, x + 10.0, y + 9.0);
            m.drag(&mut app, egui::PointerButton::Primary, b, c);
            assert!(near(app.tools[0].shape, [x, y, x + 10.0, y + 9.0]), "{:?}", app.tools[0].shape);
            let (from, to) = (pixel(&mut app, x + 3.0, y + 3.0), pixel(&mut app, x + 1.0, y + 5.0));
            m.drag(&mut app, egui::PointerButton::Primary, from, to);
            assert!(near(app.tools[0].shape, [x - 2.0, y + 2.0, x + 8.0, y + 11.0]), "{:?}", app.tools[0].shape);

            // beside every tool the picture itself moves
            let (free, tools) = (pixel(&mut app, x - 6.0, y + 4.0), app.tools[0].shape);
            m.drag(&mut app, egui::PointerButton::Primary, free, free + Vec2::new(-50.0, 30.0));
            assert_eq!(app.tools[0].shape, tools);
            assert!(pixel(&mut app, x - 6.0, y + 4.0).distance(free + Vec2::new(-50.0, 30.0)) < 1.0);
            // values and photo are those of the whole picture
            let photo = app.render_capture(1, true);
            app.view.reset();
            assert!(app.render_capture(1, true) == photo);
            let _ = std::fs::remove_dir_all(dir);
        }
    }

    #[test]
    fn keys_and_other_pictures_reset_the_view() {
        let (mut app, dir, mut m) = setup("lupe_tasten");
        let key = |key| vec![egui::Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers: Default::default() }, egui::Event::Key { key, physical_key: None, pressed: false, repeat: false, modifiers: Default::default() }];
        // at normal size dragging beside the tools does nothing
        m.drag(&mut app, egui::PointerButton::Primary, Pos2::new(200.0, 300.0), Pos2::new(300.0, 300.0));
        assert!(!app.view.grab && app.view.middle == Vec2::splat(0.5));
        for _ in 0..3 {
            m.act(&mut app, key(egui::Key::Plus));
        }
        assert!((app.view.zoom - 1.25f32.powi(3)).abs() < 1e-3);
        m.act(&mut app, key(egui::Key::Minus));
        assert!((app.view.zoom - 1.25f32.powi(2)).abs() < 1e-3);
        m.act(&mut app, key(egui::Key::Num0));
        assert!(!app.view.zoomed());
        m.act(&mut app, key(egui::Key::Plus));
        // the button in the corner
        let r = app.view.rect(area(), 256, 192).intersect(area());
        m.click(&mut app, r.right_top() + Vec2::new(-30.0, 20.0));
        assert!(!app.view.zoomed() && app.tools.is_empty());
        m.act(&mut app, key(egui::Key::Plus));
        app.stop_source();
        assert!(!app.view.zoomed(), "eine andere Quelle beginnt mit dem ganzen Bild");
        let _ = std::fs::remove_dir_all(dir);
    }
}

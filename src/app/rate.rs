//! Alarm when a value rises or falls too fast.
//!
//! The speed is the difference between the median of the last and of the first third of a time
//! window, so noise and short peaks hardly count. When the whole picture changes at once – the
//! camera corrects itself with its shutter or is moved – the measurement begins anew.

use super::*;
use std::collections::HashMap;

/// Without pictures for longer than this nothing is known about the speed.
const GAP: f32 = 5.0;
/// After a jump of the whole picture: until the noise filter has settled.
const SETTLE: Duration = Duration::from_secs(1);
/// An alarm goes on until the speed is below this part of the limit.
const LET_GO: f32 = 0.8;
/// Smallest limit in K/min. Slower changes cannot be told from the drift of the camera.
const SLOWEST: f32 = 2.0;
/// Raw steps (1/64 K) of the whole picture that are a jump.
const JUMP: f32 = 3.0;

/// Limit of one tool, in K per minute.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct RateLimit {
    pub up: bool,
    pub down: bool,
    pub most: f32,
    /// measured; `None` = not known yet
    pub now: Option<f32>,
}

impl Default for RateLimit {
    fn default() -> Self {
        Self { up: false, down: false, most: 10.0, now: None }
    }
}

impl RateLimit {
    pub fn on(&self, up: bool) -> bool {
        if up {
            self.up
        } else {
            self.down
        }
    }

    pub fn used(&self) -> bool {
        self.up || self.down
    }

    /// Faster than `part` of the limit in this direction? `None` = not known.
    pub fn beyond(&self, up: bool, part: f32) -> Option<bool> {
        let r = self.now?;
        Some(self.on(up) && if up { r } else { -r } > self.most * part)
    }

    /// Is an alarm due or still going on?
    pub fn alarm(&self, up: bool, lasts: bool) -> Option<bool> {
        self.beyond(up, if lasts { LET_GO } else { 1.0 })
    }

    /// Time looked at, in s: the slower the change, the longer it takes to see it.
    fn window(&self) -> f32 {
        (90.0 / self.most).clamp(10.0, 45.0)
    }

    /// Part of a saved tool, nothing when not used.
    pub fn to_text(self) -> String {
        match (self.up, self.down) {
            (false, false) => String::new(),
            (up, down) => format!(":{}:{}", if up && down { "beide" } else if up { "auf" } else { "ab" }, self.most),
        }
    }

    pub fn from_text(t: &str) -> Option<Self> {
        let (dir, most) = t.split_once(':')?;
        let (up, down) = match dir {
            "auf" => (true, false),
            "ab" => (false, true),
            "beide" => (true, true),
            _ => return None,
        };
        let most = most.parse().ok().filter(|m| (SLOWEST..=1000.0).contains(m))?;
        Some(Self { up, down, most, now: None })
    }
}

/// „+12,5 K/min“
pub fn fmt_rate(v: f32, u: TempUnit) -> String {
    format!("{}/min", fmt_diff(v, u))
}

pub fn rate_text(up: bool, most: f32, u: TempUnit) -> String {
    let limit = format!("{} {}/min", fmt_num(u.from_diff(most), 1), u.diff_label());
    if up {
        trf!("steigt schneller als {limit}", limit = limit)
    } else {
        trf!("fällt schneller als {limit}", limit = limit)
    }
}

#[derive(Default)]
struct Track {
    /// what is measured; anything else begins anew
    key: String,
    values: VecDeque<(Instant, f32)>,
}

fn median(v: &mut [f32]) -> f32 {
    let m = v.len() / 2;
    *v.select_nth_unstable_by(m, f32::total_cmp).1
}

impl Track {
    fn speed(&self, window: f32) -> Option<f32> {
        let (first, last) = (self.values.front()?.0, self.values.back()?.0);
        let span = (last - first).as_secs_f32();
        if span < window * 0.95 {
            return None;
        }
        let part = |from: f32, to: f32| {
            let mut v: Vec<(f32, f32)> = self.values.iter().map(|(t, v)| ((*t - first).as_secs_f32(), *v)).filter(|p| p.0 >= span * from && p.0 <= span * to).collect();
            if v.len() < 3 {
                return None;
            }
            let time = v.iter().map(|p| p.0).sum::<f32>() / v.len() as f32;
            let mut v: Vec<f32> = v.drain(..).map(|p| p.1).collect();
            Some((time, median(&mut v)))
        };
        let (a, b) = (part(0.0, 1.0 / 3.0)?, part(2.0 / 3.0, 1.0)?);
        Some((b.1 - a.1) / (b.0 - a.0) * 60.0)
    }
}

#[derive(Default)]
pub struct Rates {
    tracks: HashMap<u32, Track>,
    /// every few pixels of the picture before
    last: Vec<u16>,
    size: (usize, usize),
    /// how much the whole picture changes otherwise, in raw steps
    usual: f32,
    jumped: bool,
    quiet_until: Option<Instant>,
}

impl Rates {
    /// Every picture before the noise filter: has everything changed at once?
    pub fn see(&mut self, f: &ThermalFrame) {
        let now: Vec<u16> = f.raw.iter().step_by(7).copied().collect();
        if self.size == (f.w, f.h) && self.last.len() == now.len() {
            let mut d: Vec<f32> = now.iter().zip(&self.last).map(|(a, b)| *a as f32 - *b as f32).collect();
            let shift = median(&mut d).abs();
            d.iter_mut().for_each(|v| *v = v.abs());
            // half of the picture differs by more than 0.5 K: another scene
            if shift >= JUMP && shift > 4.0 * self.usual || median(&mut d) > 32.0 {
                self.jumped = true;
            }
            self.usual += (shift - self.usual) * 0.1;
        } else {
            self.jumped = !self.last.is_empty();
            self.usual = 0.0;
        }
        (self.last, self.size) = (now, (f.w, f.h));
    }

    pub fn clear(&mut self) {
        *self = Self::default();
    }
}

impl ThermoApp {
    /// What the main value of a tool depends on.
    fn rate_key(&self, t: &Tool) -> String {
        let one = |t: &Tool| format!("{:?}{:?}{:?}", t.shape, t.emissivity, t.metrics);
        let mut k = format!("{:?}{}{}{}{}{}", self.emission, self.rotation, self.flip_h, self.flip_v, self.noise_filter, one(t));
        if let Shape::Delta { a, b } = t.shape {
            self.tools.iter().filter(|t| t.id == a || t.id == b).for_each(|t| k.push_str(&one(t)));
        }
        k
    }

    /// Speed of every tool that has such a limit, after each new picture.
    pub(super) fn rate_tick(&mut self, now: Instant) {
        if std::mem::take(&mut self.rates.jumped) {
            self.rates.quiet_until = Some(now + SETTLE);
        }
        // also when an opened recording went back
        let quiet = self.rates.quiet_until.is_some_and(|q| now < q && q - now <= SETTLE);
        self.rates.tracks.retain(|id, _| self.tools.iter().any(|t| t.id == *id && t.rate.used()));
        for i in 0..self.tools.len() {
            let t = &self.tools[i];
            if !t.rate.used() {
                self.tools[i].rate.now = None;
                continue;
            }
            let (key, value, window) = (self.rate_key(t), tool_value(t), t.rate.window());
            let track = self.rates.tracks.entry(t.id).or_default();
            let gap = track.values.back().is_some_and(|b| now < b.0 || (now - b.0).as_secs_f32() > GAP);
            if quiet || gap || track.key != key || !value.is_finite() {
                track.values.clear();
                track.key = key;
            }
            if !quiet && value.is_finite() {
                track.values.push_back((now, value));
            }
            while track.values.get(1).is_some_and(|v| (now - v.0).as_secs_f32() >= window) {
                track.values.pop_front();
            }
            self.tools[i].rate.now = track.speed(window);
        }
    }
}

/// Row at a tool: both directions, the limit and the speed now.
pub fn rate_ui(ui: &mut egui::Ui, t: &mut Tool, u: TempUnit) {
    let r = &mut t.rate;
    ui.horizontal_wrapped(|ui| {
        ui.label(RichText::new(tr("Alarm, wenn der Wert")).small().color(colors().muted))
            .on_hover_text(tr("Warnt vor schneller Änderung, bevor eine feste Grenze erreicht ist. Es zählt der angezeigte Hauptwert des Werkzeugs, gemessen über 10 bis 45 Sekunden."));
        ui.checkbox(&mut r.up, RichText::new(tr("steigt")).small());
        ui.checkbox(&mut r.down, RichText::new(tr("fällt")).small());
        if !r.used() {
            return;
        }
        ui.label(RichText::new(tr("schneller als")).small().color(colors().muted));
        let dv = egui::DragValue::new(&mut r.most).speed(0.2).range(SLOWEST..=1000.0).suffix(format!(" {}/min", u.diff_label()));
        ui.add(dv.custom_formatter(move |n, _| fmt_num(u.from_diff(n as f32), 1)).custom_parser(move |s| parse_number(s.split(['K', '°']).next()?).map(|v| u.diff_to_c(v as f32) as f64)));
        let now = match r.now {
            Some(v) => trf!("jetzt {rate}", rate = fmt_rate(v, u)),
            None => tr("wird gemessen …").to_string(),
        };
        ui.add(egui::Label::new(RichText::new(now).small().color(colors().muted)).extend()).on_hover_text(tr("Nach dem Einschalten, nach einer Änderung am Werkzeug und nach jeder Verschlusskorrektur der Kamera beginnt die Messung neu. Sie braucht mindestens ein Bild pro Sekunde."));
    });
}

#[cfg(test)]
mod tests {
    use super::super::tests::test_app;
    use super::*;

    /// A quiet scene of 22 °C with a warm spot, camera noise and shutter corrections.
    struct Scene {
        seed: u32,
        t0: Instant,
        i: u32,
    }

    impl Scene {
        fn noise(&mut self) -> f32 {
            // sum of four equal distributions, standard deviation about 4 raw steps = 60 mK
            (0..4)
                .map(|_| {
                    self.seed ^= self.seed << 13;
                    self.seed ^= self.seed >> 17;
                    self.seed ^= self.seed << 5;
                    (self.seed % 1000) as f32 / 1000.0 - 0.5
                })
                .sum::<f32>()
                * 7.0
        }

        /// `rate` in K/min of the spot, `offset` in K of the whole picture; ten pictures a second.
        fn run(&mut self, app: &mut ThermoApp, secs: u32, spot: impl Fn(f32) -> f32, offset: impl Fn(f32) -> f32) {
            let begin = self.i;
            for _ in 0..secs * 10 {
                let t = (self.i - begin) as f32 / 10.0;
                let raw = (0..64 * 48)
                    .map(|p| {
                        let (x, y) = (p % 64, p / 64);
                        let c = if (10..20).contains(&x) && (10..20).contains(&y) { spot(t) } else { 22.0 };
                        ((c + 273.15 + offset(t)) * 64.0 + self.noise()).round() as u16
                    })
                    .collect();
                let f = ThermalFrame { w: 64, h: 48, raw };
                let now = self.t0 + Duration::from_millis(self.i as u64 * 100);
                self.i += 1;
                app.incoming(f); // with the noise filter
                app.evaluate(false);
                app.rate_tick(now);
                app.alarm_tick(now);
            }
        }
    }

    fn setup(name: &str, most: f32) -> (ThermoApp, PathBuf, Scene) {
        let (mut app, _cmds, dir) = test_app(name);
        app.source = Source::Camera("Testkamera".into());
        app.noise_filter = 0;
        app.emission = EmissionSettings { emissivity: 1.0, distance_m: 0.0, ..Default::default() };
        app.lut = TempLut::build(&app.emission);
        app.tools.clear();
        app.add_tool(Shape::Spot { x: 15.0, y: 15.0 });
        app.tools[0].rate = RateLimit { up: true, down: true, most, now: None };
        (app, dir, Scene { seed: 7, t0: Instant::now(), i: 0 })
    }

    #[test]
    fn speed_is_measured_and_alarms_in_both_directions() {
        let (mut app, dir, mut s) = setup("rate_messen", 10.0);
        app.alarms.log = true;
        s.run(&mut app, 30, |_| 30.0, |_| 0.0);
        assert!(app.alarms.list.is_empty() && app.tools[0].rate.now.unwrap().abs() < 1.0);
        // 6 K/min is allowed, 15 K/min is not
        s.run(&mut app, 60, |t| 30.0 + t * 0.1, |_| 0.0);
        assert!(app.alarms.list.is_empty() && (app.tools[0].rate.now.unwrap() - 6.0).abs() < 1.0, "{:?}", app.tools[0].rate);
        s.run(&mut app, 40, |t| 36.0 + t * 0.25, |_| 0.0);
        assert!((app.tools[0].rate.now.unwrap() - 15.0).abs() < 1.0);
        assert_eq!((app.alarms.list.len(), app.alarms.open()), (1, 1), "ein Alarm, nicht viele");
        app.evaluate(false);
        assert!(app.tools[0].in_alarm && app.tools[0].alarm_text(TempUnit::Celsius) == "steigt schneller als 10,0 K/min");
        s.run(&mut app, 30, |_| 46.0, |_| 0.0);
        assert_eq!(app.alarms.open(), 0);
        s.run(&mut app, 20, |t| 46.0 - t * 0.5, |_| 0.0);
        assert_eq!((app.alarms.list.len(), app.alarms.open()), (2, 1));
        assert!(app.alarms.list[1].limit_text(TempUnit::Fahrenheit) == "fällt schneller als 18,0 °F/min" && app.alarms.list[1].peak < -20.0);
        app.end_alarms();
        let file = std::fs::read_dir(dir.join("aufnahmen")).unwrap().flatten().map(|e| e.path()).find(|p| p.to_string_lossy().contains("alarme_")).unwrap();
        let t = std::fs::read_to_string(file).unwrap();
        assert!(t.contains(";Anstieg;10,00;") && t.contains(";Abfall;10,00;-") && t.contains(";K/min;"), "{t}");
        let _ = std::fs::remove_dir_all(dir);
    }

    /// Noise, short peaks and shutter corrections of up to 2 K, at the lowest useful limit.
    #[test]
    fn camera_does_not_alarm_by_itself() {
        for filter in [0, 3] {
            let (mut app, dir, mut s) = setup(&format!("rate_ruhe_{filter}"), 3.0);
            app.noise_filter = filter;
            // the picture drifts and is set right by the shutter every 40 s
            let drift = |t: f32| (t % 40.0) / 40.0 * [0.5, -1.0, 0.8, -0.4][(t / 40.0) as usize % 4] + [0.0, 2.0, -1.0, 0.3][(t / 40.0) as usize % 4];
            s.run(&mut app, 320, |t| if t % 30.0 < 1.0 { 45.0 } else { 30.0 }, drift);
            assert!(app.alarms.list.is_empty(), "{:?}", app.alarms.list.iter().map(|a| a.cells(TempUnit::Celsius)).collect::<Vec<_>>());
            assert!(app.tools[0].rate.now.is_some(), "es wurde auch gemessen");
            // and a real rise is still seen
            s.run(&mut app, 80, |t| 30.0 + t * 0.1, |_| 0.0);
            assert_eq!(app.alarms.list.len(), 1);
            let _ = std::fs::remove_dir_all(dir);
        }
    }

    /// A shutter correction in the middle of an alarm neither ends nor doubles it.
    #[test]
    fn alarm_survives_a_shutter_correction() {
        let (mut app, dir, mut s) = setup("rate_verschluss", 10.0);
        s.run(&mut app, 90, |t| 30.0 + t * 0.4, |t| if t > 45.0 { 1.5 } else { 0.0 });
        assert_eq!((app.alarms.list.len(), app.alarms.open()), (1, 1));
        // moving the tool begins anew, a deleted tool ends the alarm
        app.tools[0].shape = Shape::Spot { x: 16.0, y: 15.0 };
        s.run(&mut app, 1, |_| 66.0, |_| 1.5);
        assert!(app.tools[0].rate.now.is_none() && app.alarms.open() == 1);
        app.tools[0].rate.up = false;
        s.run(&mut app, 1, |_| 66.0, |_| 1.5);
        assert_eq!(app.alarms.open(), 0);
        app.stop_source();
        assert!(app.rates.tracks.is_empty());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn gaps_and_few_pictures_give_no_speed() {
        let r = RateLimit { up: true, ..Default::default() };
        assert_eq!([2.0, 3.0, 100.0].map(|most| RateLimit { most, ..r }.window()), [45.0, 30.0, 10.0]);
        let t0 = Instant::now();
        let track = |step: f32, n: usize| Track { key: String::new(), values: (0..n).map(|i| (t0 + Duration::from_secs_f32(i as f32 * step), i as f32 * step)).collect() };
        assert!((track(1.0, 11).speed(10.0).unwrap() - 60.0).abs() < 0.1);
        assert_eq!((track(4.0, 4).speed(10.0), track(1.0, 9).speed(10.0), track(1.0, 0).speed(10.0)), (None, None, None));
    }

    #[test]
    fn saved_with_the_tool_and_old_files_unchanged() {
        let (mut app, dir, _) = setup("rate_text", 12.5);
        let line = tool_to_text(&app.tools[0], &app.tools);
        assert!(line.contains(" ja:beide:12.5 "), "{line}");
        assert_eq!(tool_from_text(&line).unwrap().rate, app.tools[0].rate);
        app.tools[0].rate = RateLimit { most: 99.0, ..Default::default() };
        let old = tool_to_text(&app.tools[0], &app.tools);
        assert!(!old.contains(':') && tool_from_text(&old).unwrap().rate == RateLimit::default());
        for bad in ["ja:auf", "ja:hoch:5", "ja:auf:1", "ja:auf:NaN", "ja:auf:1e9", "vielleicht:auf:5"] {
            assert!(tool_from_text(&line.replace("ja:beide:12.5", bad)).is_none(), "{bad}");
        }
        let _ = std::fs::remove_dir_all(dir);
    }
}

//! Temperature history: stored samples and the time chart.

use crate::lang::{decimal, tr, trf};
use crate::theme::{self, colors, readable};
use crate::thermal::{fmt_num, TempUnit};
use eframe::egui::{self, Align2, Color32, FontId, Pos2, Rect, Sense, Stroke, StrokeKind, Vec2};

/// More rows are never kept, however long the measurement lasts. With every curve possible
/// they need about 180 MB.
pub const MAX_SAMPLES: usize = 400_000;
/// The newest rows, which stay as they were measured.
const EXACT: usize = MAX_SAMPLES / 2;
/// Time sections the older part is divided into at most; each keeps up to three rows.
const SECTIONS: f64 = 50_000.0;

pub struct Series {
    pub key: u64,
    pub name: String,
    pub color: Color32,
    pub values: Vec<f32>,
    pub visible: bool,
    /// Values are temperature differences.
    pub diff: bool,
    /// The tool was deleted; its curve is kept hidden in case the deletion is undone.
    pub gone: bool,
}

impl Series {
    pub fn shown(&self) -> bool {
        self.visible && !self.gone
    }
    /// Drawn with the scale at the right.
    pub fn at_right(&self) -> bool {
        self.shown() && self.diff
    }
    /// Value in the display unit.
    pub fn conv(&self, unit: TempUnit, v: f32) -> f32 {
        if self.diff {
            unit.from_diff(v)
        } else {
            unit.from_c(v)
        }
    }
    pub fn unit(&self, unit: TempUnit) -> &'static str {
        if self.diff {
            unit.diff_label()
        } else {
            unit.label()
        }
    }
}

/// Columns of samples sharing one time axis (seconds since the app started).
pub struct History {
    pub times: Vec<f64>,
    pub series: Vec<Series>,
    /// notes at a moment, in the order of time
    pub marks: Vec<(f64, String)>,
    /// Samples before the first time are thinned out: of every section of so many seconds the
    /// lowest and the highest value are left.
    pub thinned: Option<(f64, f64)>,
}

impl History {
    pub fn new() -> Self {
        Self { times: Vec::new(), series: Vec::new(), marks: Vec::new(), thinned: None }
    }

    /// Length of the section sample `i` stands for; `None` = as measured.
    pub fn section_of(&self, i: usize) -> Option<f64> {
        self.thinned.filter(|(end, _)| self.times[i] < *end).map(|t| t.1)
    }

    /// Thins out everything but the newest samples. Sections begin at multiples of their
    /// length, which only ever doubles: thinning again keeps exactly the same extremes.
    fn thin_out(&mut self) {
        let old = self.times.len().saturating_sub(EXACT);
        if old == 0 {
            return;
        }
        let end = self.times[old];
        let mut step = self.thinned.map_or(0.25, |t| t.1);
        while (end - self.times[0]) / step > SECTIONS - 1.0 {
            step *= 2.0;
        }
        self.thinned = Some((end, step));
        // a row without any value is a gap in all curves, e.g. while the camera was lost
        let empty: Vec<bool> = (0..old).map(|i| self.series.iter().all(|s| !s.values[i].is_finite())).collect();
        // sections, and which of their rows stay
        let mut times = Vec::with_capacity(MAX_SAMPLES + 1);
        let mut sections = Vec::new();
        let mut from = 0;
        while from < old {
            let section = (self.times[from] / step).floor();
            let to = from + self.times[from..old].partition_point(|t| (t / step).floor() <= section).max(1);
            let rows = from..to;
            from = to;
            // the first and the last row with values carry the extremes, a gap stays where it was
            let first = rows.clone().find(|k| !empty[*k]);
            let last = rows.clone().rev().find(|k| !empty[*k]);
            let gap = first.zip(last).and_then(|(a, b)| (a..b).find(|k| empty[*k])).or_else(|| rows.clone().find(|k| empty[*k]));
            let mut keep = [first, last.filter(|_| last != first), gap];
            keep.sort_unstable();
            times.extend(keep.iter().flatten().map(|k| self.times[*k]));
            sections.push((rows, first, keep));
        }
        times.extend_from_slice(&self.times[old..]);
        for s in &mut self.series {
            let mut values = Vec::with_capacity(MAX_SAMPLES + 1);
            for (rows, first, keep) in &sections {
                let (mut low, mut high) = ((f32::INFINITY, 0), (f32::NEG_INFINITY, 0));
                for (k, v) in s.values[rows.clone()].iter().enumerate().filter(|v| v.1.is_finite()) {
                    low = if *v < low.0 { (*v, k) } else { low };
                    high = if *v > high.0 { (*v, k) } else { high };
                }
                // in the order they came
                let (one, two) = match (low.0.is_finite(), low.1 <= high.1) {
                    (false, _) => (f32::NAN, f32::NAN),
                    (_, true) => (low.0, high.0),
                    _ => (high.0, low.0),
                };
                values.extend(keep.iter().flatten().map(|k| if empty[*k] { f32::NAN } else if Some(*k) == *first { one } else { two }));
            }
            values.extend_from_slice(&s.values[old..]);
            s.values = values;
        }
        self.times = times;
    }

    pub fn ensure(&mut self, key: u64, name: &str, color: Color32, diff: bool) {
        if let Some(s) = self.series.iter_mut().find(|s| s.key == key) {
            s.name = name.to_string();
            s.color = color;
            s.gone = false;
            return;
        }
        self.series.push(Series {
            key,
            name: name.to_string(),
            color,
            values: vec![f32::NAN; self.times.len()],
            visible: true,
            diff,
            gone: false,
        });
    }

    pub fn remove(&mut self, key: u64) {
        self.series.retain(|s| s.key != key);
    }

    /// Hides the curve of a deleted tool; the oldest hidden ones are dropped at some point.
    pub fn hide(&mut self, key: u64) {
        if let Some(s) = self.series.iter_mut().find(|s| s.key == key) {
            s.gone = true;
        }
        const KEEP: usize = 60;
        let mut extra = self.series.iter().filter(|s| s.gone).count().saturating_sub(KEEP);
        self.series.retain(|s| {
            let drop = s.gone && extra > 0;
            extra -= drop as usize;
            !drop
        });
    }

    /// Add one sample; `values` holds (series key, value). Missing series get NaN.
    pub fn push(&mut self, t: f64, values: &[(u64, f32)]) {
        self.times.push(t);
        for s in &mut self.series {
            let v = values.iter().find(|(k, _)| *k == s.key).map(|(_, v)| *v).unwrap_or(f32::NAN);
            s.values.push(v);
        }
        if self.times.len() > MAX_SAMPLES {
            self.thin_out();
        }
    }

    /// Notes something at a moment; there is only one mark for each.
    pub fn mark(&mut self, t: f64, text: &str) {
        let i = self.marks.partition_point(|m| m.0 < t);
        match self.marks.get_mut(i).filter(|m| m.0 == t) {
            Some(m) => m.1 = text.to_string(),
            None => self.marks.insert(i, (t, text.to_string())),
        }
    }

    /// Marks between two times.
    pub fn marks_in(&self, from: f64, to: f64) -> impl Iterator<Item = &(f64, String)> {
        self.marks.iter().filter(move |m| m.0 >= from && m.0 <= to)
    }

    /// Texts of the marks that belong to sample `i`: the first one at or after the mark.
    pub fn marks_at(&self, i: usize) -> String {
        let after = if i == 0 { f64::NEG_INFINITY } else { self.times[i - 1] };
        let upto = if i + 1 == self.times.len() { f64::INFINITY } else { self.times[i] };
        let v: Vec<&str> = self.marks.iter().filter(|m| m.0 > after && m.0 <= upto).map(|m| m.1.as_str()).collect();
        v.join(" / ")
    }

    pub fn clear(&mut self) {
        self.times.clear();
        self.marks.clear();
        self.thinned = None;
        self.series.retain(|s| !s.gone);
        for s in &mut self.series {
            s.values.clear();
        }
    }
}

pub fn nice_step(range: f64, target: f64) -> f64 {
    let raw = (range / target).max(1e-9);
    let mag = 10f64.powf(raw.log10().floor());
    let n = raw / mag;
    let f = if n < 1.5 {
        1.0
    } else if n < 3.5 {
        2.0
    } else if n < 7.5 {
        5.0
    } else {
        10.0
    };
    f * mag
}

/// Values with a label on an axis, and their texts; differences carry their sign.
pub fn ticks(range: (f64, f64), target: f64, signed: bool) -> Vec<(f64, String)> {
    let step = nice_step(range.1 - range.0, target);
    let decimals = if step < 0.1 { 2 } else { (step < 1.0) as usize };
    let (a, b) = ((range.0 / step).ceil() as i64, (range.1 / step).floor() as i64);
    (a..=b)
        .map(|k| {
            let v = k as f64 * step; // whole multiples: zero is exactly zero
            (v, format!("{}{}", if signed && k > 0 { "+" } else { "" }, fmt_num(v as f32, decimals)))
        })
        .collect()
}

pub fn fmt_time(secs: f64, span: f64) -> String {
    let s = secs.max(0.0);
    let h = (s / 3600.0).floor();
    let m = ((s - h * 3600.0) / 60.0).floor();
    let sec = s - h * 3600.0 - m * 60.0;
    if h > 0.0 {
        format!("{}:{:02}:{:02}", h as u64, m as u64, sec as u64)
    } else if span < 20.0 {
        decimal(format!("{}:{:04.1}", m as u64, sec))
    } else {
        format!("{}:{:02}", m as u64, sec as u64)
    }
}

/// Length of a section of the thinned out part: „0,5 s“, „4 min“.
pub fn fmt_section(secs: f64) -> String {
    if secs < 100.0 {
        format!("{} s", fmt_num(secs as f32, if secs < 1.0 { 2 } else { 0 }))
    } else {
        format!("{} min", fmt_num((secs / 60.0) as f32, 1))
    }
}

/// Samples from `from` to `to`, plus one on each side so lines reach the edge.
fn span_index(times: &[f64], from: f64, to: f64) -> (usize, usize) {
    let a = times.partition_point(|t| *t < from).saturating_sub(1);
    let b = (times.partition_point(|t| *t <= to) + 1).min(times.len());
    (a, b.max(a))
}

/// Lowest and highest visible temperature in the display unit, with some room.
pub fn value_range(hist: &History, from: f64, to: f64, unit: TempUnit) -> Option<(f64, f64)> {
    axis_range(hist, from, to, unit, false)
}

/// The same for the temperature differences, which have a scale of their own at the right.
pub fn diff_range(hist: &History, from: f64, to: f64, unit: TempUnit) -> Option<(f64, f64)> {
    axis_range(hist, from, to, unit, true)
}

fn axis_range(hist: &History, from: f64, to: f64, unit: TempUnit, diff: bool) -> Option<(f64, f64)> {
    let (a, b) = (hist.times.partition_point(|t| *t < from), hist.times.partition_point(|t| *t <= to));
    let (mut lo, mut hi) = (f32::MAX, f32::MIN);
    for s in hist.series.iter().filter(|s| s.shown() && s.diff == diff) {
        for v in s.values.iter().take(b).skip(a).filter(|v| v.is_finite()) {
            let u = s.conv(unit, *v);
            lo = lo.min(u);
            hi = hi.max(u);
        }
    }
    let pad = ((hi - lo) * 0.08).max(0.5);
    (lo <= hi).then_some(((lo - pad) as f64, (hi + pad) as f64))
}

/// Which samples to draw on `columns` pixels: with many samples the lowest and highest of
/// every column, so short peaks stay visible. Gaps (no value) are kept.
pub fn visible_points(times: &[f64], values: &[f32], from: f64, to: f64, columns: usize) -> Vec<usize> {
    let (a, b) = span_index(times, from, to);
    let b = b.min(values.len());
    let n = b.saturating_sub(a);
    let columns = columns.max(1);
    if n <= columns * 2 {
        return (a..b).collect();
    }
    let mut out = Vec::with_capacity(columns * 3 + 2);
    // the samples outside only lead the line to the edge; they can be hours away
    let before = times[a] < from;
    let after = b - a > before as usize && times[b - 1] > to;
    let (a, b) = (a + before as usize, b - after as usize);
    if before {
        out.push(a - 1);
    }
    // columns of equal time, not of equal number: older samples can be thinned out
    let (begin, width) = (times[a], (times[b - 1] - times[a]) / columns as f64);
    let mut j = a;
    for c in 0..columns {
        let i = j;
        j = if c + 1 == columns { b } else { i + times[i..b].partition_point(|t| *t < begin + width * (c + 1) as f64) };
        let ok = || (i..j).filter(|k| values[*k].is_finite());
        let lo = ok().min_by(|x, y| values[*x].total_cmp(&values[*y]));
        let hi = ok().max_by(|x, y| values[*x].total_cmp(&values[*y]));
        let gap = (i..j).find(|k| !values[*k].is_finite());
        let mut keep: Vec<usize> = [lo, hi, gap].into_iter().flatten().collect();
        keep.sort_unstable();
        keep.dedup();
        out.extend(keep);
    }
    if after {
        out.push(b);
    }
    out
}

/// Rows for labels that begin at `x` and have a width, so that they do not cover each other as
/// long as there is room in three rows.
pub fn label_rows(labels: impl Iterator<Item = (f32, f32)>) -> Vec<usize> {
    let mut ends = [f32::MIN; 3];
    labels
        .map(|(x, w)| {
            let r = (0..ends.len()).find(|r| ends[*r] <= x).unwrap_or_else(|| (0..ends.len()).min_by(|a, b| ends[*a].total_cmp(&ends[*b])).unwrap());
            ends[r] = x + w;
            r
        })
        .collect()
}

/// Text of a mark for the label in the curve.
pub fn short_mark(t: &str) -> String {
    const MAX: usize = 24;
    if t.chars().count() > MAX {
        format!("{}…", t.chars().take(MAX - 1).collect::<String>().trim_end())
    } else {
        t.to_string()
    }
}

/// Shortest time span that can be shown.
const MIN_SPAN: f64 = 0.5;

/// Time range after zooming by `factor` (< 1 = closer) around `at`; `None` = everything again.
pub fn zoomed(range: (f64, f64), at: f64, factor: f64, full: (f64, f64)) -> Option<(f64, f64)> {
    let span = ((range.1 - range.0) * factor).max(MIN_SPAN);
    if span >= full.1 - full.0 {
        return None;
    }
    let f = ((at - range.0) / (range.1 - range.0).max(1e-9)).clamp(0.0, 1.0);
    Some(inside((at - f * span, at + (1.0 - f) * span), full))
}

/// Moves a range so that it lies within `full`.
fn inside(r: (f64, f64), full: (f64, f64)) -> (f64, f64) {
    let shift = if r.0 < full.0 {
        full.0 - r.0
    } else if r.1 > full.1 {
        full.1 - r.1
    } else {
        0.0
    };
    (r.0 + shift, r.1 + shift)
}

/// What the user did in the chart.
#[derive(Default)]
pub struct ChartAction {
    /// time clicked in the curve of an opened file
    pub seek: Option<f64>,
    /// new time range; `Some(None)` = back to the normal view
    pub zoom: Option<Option<(f64, f64)>>,
    /// time of the mark whose label was clicked
    pub mark: Option<f64>,
}

/// Draws the curves between the two times of `range`; `zoomed_in`: the range was chosen by
/// the user. `cursor` marks the picture shown of an opened file.
pub fn draw_chart(
    ui: &mut egui::Ui,
    hist: &History,
    range: (f64, f64),
    zoomed_in: bool,
    unit: TempUnit,
    start_label: f64,
    cursor: Option<f64>,
) -> ChartAction {
    let size = ui.available_size();
    let mut action = ChartAction::default();
    let (resp, painter) = ui.allocate_painter(Vec2::new(size.x, size.y.max(80.0)), Sense::click_and_drag());
    let full = resp.rect;
    painter.rect_filled(full, 4.0, colors().plot);
    let right_scale = hist.series.iter().any(|s| s.at_right());
    let plot = Rect::from_min_max(full.min + Vec2::new(52.0, 8.0), full.max - Vec2::new(if right_scale { 48.0 } else { 12.0 }, 22.0));
    if plot.width() < 40.0 || plot.height() < 20.0 {
        return action;
    }
    let (t_min, t_max) = range;
    let diffs = diff_range(hist, t_min, t_max, unit);
    let temps = value_range(hist, t_min, t_max, unit);
    let only_diffs = temps.is_none() && diffs.is_some();
    let temps = temps.unwrap_or((unit.from_c(15.0) as f64, unit.from_c(35.0) as f64));
    let x_at = |t: f64| plot.left() + ((t - t_min) / (t_max - t_min).max(1e-6)) as f32 * plot.width();
    let y_at = |v: f64, r: (f64, f64)| plot.bottom() - ((v - r.0) / (r.1 - r.0).max(1e-6)) as f32 * plot.height();
    let scale_of = |s: &Series| diffs.filter(|_| s.diff).unwrap_or(temps);
    let grid = Stroke::new(1.0, colors().grid);
    let label_c = colors().muted;
    let font = FontId::proportional(11.0);
    // horizontal grid
    let count = (plot.height() / 32.0).max(2.0) as f64;
    let line = |y: f32| painter.line_segment([Pos2::new(plot.left(), y), Pos2::new(plot.right(), y)], grid);
    if !only_diffs {
        for (v, text) in ticks(temps, count, false) {
            let y = y_at(v, temps);
            line(y);
            painter.text(Pos2::new(plot.left() - 6.0, y), Align2::RIGHT_CENTER, text, font.clone(), label_c);
        }
        painter.text(Pos2::new(full.left() + 4.0, full.top() + 2.0), Align2::LEFT_TOP, unit.label(), font.clone(), label_c);
    }
    // differences: own scale at the right
    if let Some(r) = diffs {
        for (v, text) in ticks(r, count, true) {
            let y = y_at(v, r);
            if only_diffs {
                line(y);
            }
            painter.line_segment([Pos2::new(plot.right(), y), Pos2::new(plot.right() + 4.0, y)], Stroke::new(1.0, label_c));
            painter.text(Pos2::new(plot.right() + 7.0, y), Align2::LEFT_CENTER, text, font.clone(), label_c);
        }
        painter.text(Pos2::new(full.right() - 4.0, full.bottom() - 4.0), Align2::RIGHT_BOTTOM, format!("ΔT {}", unit.diff_label()), font.clone(), label_c);
    }
    // vertical grid (time)
    let span = t_max - t_min;
    let xs = [1.0, 2.0, 5.0, 10.0, 15.0, 30.0, 60.0, 120.0, 300.0, 600.0, 900.0, 1800.0, 3600.0, 7200.0]
        .into_iter()
        .find(|s| span / s <= (plot.width() / 90.0) as f64)
        .unwrap_or_else(|| (span / 8.0 / 14400.0).ceil().max(1.0) * 14400.0); // days or years: still few lines
    let mut tx = (t_min / xs).ceil() * xs;
    while tx <= t_max {
        let x = x_at(tx);
        painter.line_segment([Pos2::new(x, plot.top()), Pos2::new(x, plot.bottom())], grid);
        if tx >= start_label - 1e-6 {
            painter.text(Pos2::new(x, plot.bottom() + 4.0), Align2::CENTER_TOP, fmt_time(tx - start_label, span), font.clone(), label_c);
        }
        tx += xs;
    }
    painter.rect_stroke(plot, 0.0, Stroke::new(1.0, colors().border), StrokeKind::Inside);
    // series
    let clip = painter.with_clip_rect(plot);
    for s in hist.series.iter().filter(|s| s.shown()) {
        let mut pts: Vec<Pos2> = Vec::new();
        let scale = scale_of(s);
        let line = Stroke::new(1.6, readable(s.color, theme::LINE));
        for i in visible_points(&hist.times, &s.values, t_min, t_max, plot.width() as usize) {
            let v = s.values[i];
            if v.is_finite() {
                pts.push(Pos2::new(x_at(hist.times[i]), y_at(s.conv(unit, v) as f64, scale)));
            } else if pts.len() > 1 {
                clip.line(std::mem::take(&mut pts), line);
            } else {
                pts.clear();
            }
        }
        if pts.len() > 1 {
            clip.line(pts, line);
        }
    }
    // marker of the picture shown
    if let Some(c) = cursor {
        let x = x_at(c);
        if x >= plot.left() - 1.0 && x <= plot.right() + 1.0 {
            painter.line_segment([Pos2::new(x, plot.top()), Pos2::new(x, plot.bottom())], Stroke::new(2.0, colors().accent));
        }
    }
    // marks set by the user
    let font_m = FontId::proportional(11.5);
    let shown: Vec<_> = hist.marks_in(t_min, t_max).map(|m| (m.0, painter.layout_no_wrap(short_mark(&m.1), font_m.clone(), colors().strong))).collect();
    let rows = label_rows(shown.iter().map(|m| (x_at(m.0), m.1.size().x + 10.0)));
    let mut on_label = None;
    for ((t, g), row) in shown.into_iter().zip(rows) {
        let x = x_at(t);
        clip.extend(egui::Shape::dashed_line(&[Pos2::new(x, plot.top()), Pos2::new(x, plot.bottom())], Stroke::new(1.4, colors().strong), 4.0, 3.0));
        let size = g.size() + Vec2::new(8.0, 2.0);
        // beside the line, at the right border on its other side
        let left = if x + size.x > plot.right() { (x - size.x).max(plot.left()) } else { x };
        let r = Rect::from_min_size(Pos2::new(left, plot.top() + 1.0 + row as f32 * (size.y + 1.0)), size);
        clip.rect(r, 3.0, colors().card, Stroke::new(1.0, colors().border), StrokeKind::Inside);
        clip.galley(r.min + Vec2::new(4.0, 1.0), g, colors().strong);
        if resp.interact_pointer_pos().or(resp.hover_pos()).is_some_and(|p| r.contains(p)) {
            on_label = Some(t);
        }
    }
    if on_label.is_some() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    let time_at = |x: f32| t_min + ((x - plot.left()) / plot.width()).clamp(0.0, 1.0) as f64 * (t_max - t_min);
    let everything = (hist.times.first().copied().unwrap_or(0.0).min(t_min), hist.times.last().copied().unwrap_or(0.0).max(t_max));
    if resp.double_clicked() {
        action.zoom = Some(None);
    } else if zoomed_in && resp.dragged() {
        let dt = resp.drag_delta().x as f64 / plot.width() as f64 * (t_max - t_min);
        action.zoom = Some(Some(inside((t_min - dt, t_max - dt), everything)));
    } else if resp.clicked() && on_label.is_some() {
        action.mark = on_label;
    } else if cursor.is_some() && (resp.clicked() || resp.dragged()) {
        action.seek = resp.interact_pointer_pos().map(|p| time_at(p.x));
    }
    if let Some(p) = resp.hover_pos().filter(|_| !hist.times.is_empty()) {
        let wheel = ui.input(|i| i.smooth_scroll_delta().y);
        if wheel != 0.0 {
            action.zoom = Some(zoomed(range, time_at(p.x), (-wheel as f64 * 0.004).exp(), everything));
        }
    }
    // hover readout
    if let Some(pos) = resp.hover_pos() {
        if plot.contains(pos) && !hist.times.is_empty() {
            let t = t_min + ((pos.x - plot.left()) / plot.width()) as f64 * (t_max - t_min);
            let idx = hist.times.partition_point(|x| *x < t).min(hist.times.len() - 1);
            let tt = hist.times[idx];
            let px = x_at(tt);
            painter.line_segment([Pos2::new(px, plot.top()), Pos2::new(px, plot.bottom())], Stroke::new(1.0, colors().muted));
            let mut lines = vec![format!("t = {}", fmt_time(tt - start_label, 1000.0))];
            if let Some(s) = hist.section_of(idx) {
                lines.push(trf!("verdichtet: kleinster oder größter Wert aus {time}", time = fmt_section(s)));
            }
            for s in hist.series.iter().filter(|s| s.shown()) {
                if let Some(v) = s.values.get(idx) {
                    if v.is_finite() {
                        clip.circle_filled(Pos2::new(px, y_at(s.conv(unit, *v) as f64, scale_of(s))), 3.0, readable(s.color, theme::LINE));
                        lines.push(format!("{}: {} {}", s.name, fmt_num(s.conv(unit, *v), 1), s.unit(unit)));
                    }
                }
            }
            let text = lines.join("\n");
            let galley = painter.layout_no_wrap(text, FontId::proportional(12.0), Color32::WHITE);
            let mut r = Rect::from_min_size(pos + Vec2::new(14.0, 10.0), galley.size() + Vec2::splat(10.0));
            if r.right() > full.right() {
                r = r.translate(Vec2::new(-r.width() - 28.0, 0.0));
            }
            if r.bottom() > full.bottom() {
                r = r.translate(Vec2::new(0.0, full.bottom() - r.bottom()));
            }
            painter.rect_filled(r, 4.0, Color32::from_rgba_unmultiplied(10, 12, 16, 235));
            painter.galley(r.min + Vec2::splat(5.0), galley, Color32::WHITE);
        }
    }
    if hist.times.is_empty() {
        painter.text(plot.center(), Align2::CENTER_CENTER, tr("Noch keine Messwerte"), FontId::proportional(14.0), label_c);
    }
    action
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn marks_belong_to_one_sample_each() {
        let mut h = History::new();
        h.ensure(1, "A", Color32::WHITE, false);
        for t in 0..5 {
            h.push(t as f64, &[(1, t as f32)]);
        }
        for (t, text) in [(2.5, "c"), (0.0, "a"), (1.2, "b"), (2.7, "d"), (9.0, "nachher"), (-1.0, "vorher")] {
            h.mark(t, text);
        }
        h.mark(1.2, "B");
        let all: Vec<String> = (0..5).map(|i| h.marks_at(i)).collect();
        assert_eq!(all, ["vorher / a", "", "B", "c / d", "nachher"]);
        assert_eq!(h.marks_in(1.0, 2.6).map(|m| m.1.as_str()).collect::<Vec<_>>(), ["B", "c"]);
        h.clear();
        assert!(h.marks.is_empty());
    }

    /// Two weeks with a value every 0.2 s: the beginning, all peaks, gaps and marks are still
    /// there, and there are never more rows than allowed.
    #[test]
    fn long_measurements_keep_their_beginning() {
        let mut h = History::new();
        h.ensure(1, "A", Color32::WHITE, false);
        h.ensure(2, "D", Color32::RED, true);
        h.mark(5.0, "alt");
        const N: usize = 6_000_000;
        let peaks = [777usize, 123_456, 200_001, 1_999_999, 4_500_000];
        let gaps = [50_000usize, 3_000_000];
        let time = |i: usize| i as f64 * 0.2 + 90.0;
        let (mut steps, mut most) = (vec![], 0);
        for i in 0..N {
            let v = 20.0 + (i % 100) as f32 * 0.01;
            if gaps.contains(&i) {
                h.push(time(i), &[]);
            } else if peaks.contains(&i) {
                h.push(time(i), &[(1, 500.0 + (i % 1000) as f32), (2, -90.0)]);
            } else {
                h.push(time(i), &[(1, v), (2, v - 20.0)]);
            }
            most = most.max(h.times.len());
            if let Some((_, s)) = h.thinned.filter(|t| steps.last() != Some(&t.1)) {
                steps.push(s);
            }
        }
        assert!(most <= MAX_SAMPLES, "{most} Zeilen");
        assert!(steps.windows(2).all(|w| w[1] == w[0] * 2.0) && steps.len() > 3, "{steps:?}");
        assert!(h.series.iter().all(|s| s.values.len() == h.times.len()));
        assert!(h.times.windows(2).all(|w| w[0] < w[1]));
        assert_eq!((h.times[0], *h.times.last().unwrap()), (time(0), time(N - 1)));
        assert_eq!(h.marks.len(), 1);
        let (end, step) = h.thinned.unwrap();
        // every peak once and within its section, in both curves
        for p in peaks {
            let want = 500.0 + (p % 1000) as f32;
            let at: Vec<usize> = (0..h.times.len()).filter(|k| h.series[0].values[*k] == want).collect();
            assert_eq!(at.len(), 1, "Spitze {p}");
            assert_eq!((h.times[at[0]] / step).floor(), (time(p) / step).floor());
        }
        assert_eq!(h.series[1].values.iter().filter(|v| **v == -90.0).count(), peaks.len());
        for g in gaps {
            assert!((0..h.times.len()).any(|k| h.series[0].values[k].is_nan() && h.times[k] == time(g)), "Lücke {g}");
        }
        // no value that was never measured, and the lowest and the highest of every section
        for k in (0..h.times.len()).filter(|k| h.section_of(*k).is_some()).step_by(997) {
            let v = h.series[0].values[k];
            assert!(v.is_nan() || v == 20.0 || v == 20.99 || v >= 500.0, "{v}");
        }
        // the newest half is as it was measured
        let first = h.times.partition_point(|t| *t < end);
        assert!(h.times.len() - first >= EXACT);
        assert!(h.section_of(first - 1).is_some() && h.section_of(first).is_none());
        assert!((h.times[first + 1] - h.times[first] - 0.2).abs() < 1e-6);
        h.clear();
        assert!(h.thinned.is_none());
    }

    #[test]
    fn thinning_never_loses_an_extreme_or_a_gap() {
        // many curves with values that come and go, against a plain calculation
        let mut h = History::new();
        for k in 0..5 {
            h.ensure(k, "x", Color32::WHITE, false);
        }
        let (mut seed, mut all) = (7u32, Vec::new());
        for i in 0..=MAX_SAMPLES {
            let mut row = Vec::new();
            for k in 0..5u64 {
                seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                let lost = i / 5000 % 7 == 3 || k == 4 && i < 90_000;
                if !lost && seed >> 28 != 0 {
                    row.push((k, (seed >> 8) as f32 * 1e-4));
                }
            }
            // irregular distance of the samples
            let t = i as f64 * if i < 100_000 { 0.1 } else { 0.7 };
            h.push(t, &row);
            all.push((t, row));
        }
        let (end, step) = h.thinned.unwrap();
        let mut want = std::collections::HashMap::new();
        for (t, row) in all.iter().filter(|r| r.0 < end) {
            for (k, v) in row {
                let e = want.entry(((t / step).floor() as i64, *k)).or_insert((*v, *v));
                *e = (e.0.min(*v), e.1.max(*v));
            }
        }
        let mut got = std::collections::HashMap::new();
        for (i, t) in h.times.iter().enumerate().filter(|t| *t.1 < end) {
            for s in h.series.iter().filter(|s| s.values[i].is_finite()) {
                let v = s.values[i];
                let e = got.entry(((t / step).floor() as i64, s.key)).or_insert((v, v));
                *e = (e.0.min(v), e.1.max(v));
            }
        }
        assert_eq!(want, got);
        // a loss of the camera is a gap in every curve, before and after
        for n in 0..(end / 0.7) as usize / 5000 {
            if n % 7 == 3 {
                let (a, b) = (all[n * 5000].0, all[n * 5000 + 4999].0);
                assert!((0..h.times.len()).any(|i| h.times[i] >= a && h.times[i] <= b && h.series.iter().all(|s| s.values[i].is_nan())), "Lücke {n}");
            }
        }
    }

    /// The old part gets its share of the width, although it has fewer samples.
    #[test]
    fn thinned_part_is_drawn_by_time() {
        let mut times: Vec<f64> = (0..1000).map(|i| i as f64 * 1000.0).collect();
        times.extend((0..9000).map(|i| 1e6 + i as f64));
        let values: Vec<f32> = (0..times.len()).map(|i| (i % 2) as f32).collect();
        let p = visible_points(&times, &values, 0.0, 1e9, 500);
        assert!(p.iter().filter(|i| **i < 1000).count() > 900);
        assert!(p.windows(2).all(|w| w[0] < w[1]) && p.len() <= 1500);
        // all at one moment: no crash
        assert!(!visible_points(&vec![5.0; 4000], &vec![1.0; 4000], 0.0, 9.0, 100).is_empty());
    }

    /// After a long pause of the camera, the samples before it are far outside the view. They
    /// must not take the width from those in view.
    #[test]
    fn long_pause_beside_the_view() {
        let mut times = vec![0.0, 1.0];
        times.extend((0..5000).map(|i| 36_000.0 + i as f64 * 0.04));
        times.push(90_000.0);
        let values: Vec<f32> = (0..times.len()).map(|i| (i % 7) as f32).collect();
        let p = visible_points(&times, &values, 35_990.0, 37_000.0, 800);
        assert!(p.len() > 1600 && p.len() <= 2402, "{}", p.len());
        assert_eq!((p[0], *p.last().unwrap()), (1, times.len() - 1), "die Linie reicht bis zum Rand");
        assert!(p.windows(2).all(|w| w[0] < w[1]));
        assert!(p[1..p.len() - 1].windows(2).all(|w| times[w[1]] - times[w[0]] < 1.0));
    }

    #[test]
    fn labels_do_not_cover_each_other() {
        assert_eq!(label_rows([(0.0, 50.0), (10.0, 50.0), (55.0, 20.0), (58.0, 9.0), (59.0, 9.0), (100.0, 9.0)].into_iter()), [0, 1, 0, 2, 1, 0]);
        assert_eq!(short_mark("Heizung ein"), "Heizung ein");
        let long = short_mark("Tür geöffnet, Lüfter an und Licht");
        assert!(long.starts_with("Tür geöffnet, Lüfter") && long.ends_with('…') && long.chars().count() <= 24, "{long}");
    }

    #[test]
    fn short_peaks_and_gaps_stay_visible() {
        let times: Vec<f64> = (0..100_000).map(|i| i as f64 * 0.1).collect();
        let mut values = vec![20.0f32; times.len()];
        values[54_321] = 90.0;
        values[77_777] = -5.0;
        values[30_000] = f32::NAN;
        let p = visible_points(&times, &values, 0.0, 1e9, 800);
        assert!(p.len() <= 2400);
        for i in [54_321, 77_777, 30_000] {
            assert!(p.contains(&i), "{i} fehlt");
        }
        assert!(p.windows(2).all(|w| w[0] < w[1]));
        // zoomed in: every sample, one more on each side
        assert_eq!(visible_points(&times, &values, 10.0, 11.0, 800), (99..=111).collect::<Vec<_>>());
        assert!(visible_points(&[], &[], 0.0, 1.0, 800).is_empty());
    }

    #[test]
    fn zoom_keeps_the_time_under_the_pointer() {
        let full = (0.0, 1000.0);
        let r = zoomed(full, 250.0, 0.5, full).unwrap();
        assert!((r.0 - 125.0).abs() < 1e-9 && (r.1 - 625.0).abs() < 1e-9);
        let near_end = zoomed(r, 625.0, 1.5, full).unwrap();
        assert!(near_end.0 >= 0.0 && near_end.1 <= 1000.0);
        assert!(zoomed(r, 300.0, 5.0, full).is_none(), "ganz herausgezoomt");
        let tiny = zoomed((5.0, 5.6), 5.3, 0.01, full).unwrap();
        assert!((tiny.1 - tiny.0 - MIN_SPAN).abs() < 1e-9);
        assert_eq!(inside((-5.0, 5.0), full), (0.0, 10.0));
    }

    #[test]
    fn wheel_and_double_click_in_the_window() {
        let mut h = History::new();
        h.ensure(1, "a", Color32::WHITE, false);
        for i in 0..200 {
            h.push(i as f64, &[(1, 20.0)]);
        }
        let ctx = egui::Context::default();
        let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(800.0, 300.0));
        let pos = Pos2::new(300.0, 150.0);
        let button = |pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
        let mut time = 0.0;
        let mut run = |events: Vec<egui::Event>, range: (f64, f64), zoomed_in: bool| {
            time += 0.05;
            let mut act = ChartAction::default();
            let _ = ctx.run_ui(egui::RawInput { screen_rect: Some(screen), time: Some(time), events, ..Default::default() }, |ui| {
                egui::CentralPanel::default().show(ui, |ui| act = draw_chart(ui, &h, range, zoomed_in, TempUnit::Celsius, 0.0, Some(5.0)));
            });
            act
        };
        let full = (0.0, 199.0);
        run(vec![egui::Event::PointerMoved(pos)], full, false);
        let mut zoom = None;
        for i in 0..5 {
            let ev = if i == 0 { vec![egui::Event::MouseWheel { source: egui::MouseWheelSource::Wheel, unit: egui::MouseWheelUnit::Point, delta: Vec2::new(0.0, 60.0), phase: egui::TouchPhase::Move, modifiers: Default::default() }] } else { vec![] };
            zoom = zoom.or(run(ev, full, false).zoom);
        }
        let (a, b) = zoom.flatten().expect("vergrößert");
        assert!(a > 0.0 && b < 199.0 && b - a < 199.0);
        // a click jumps to the picture, a second one right after it shows everything again
        run(vec![button(true)], (a, b), true);
        let click = run(vec![button(false)], (a, b), true);
        assert!(click.seek.is_some_and(|t| t > a && t < b));
        run(vec![button(true)], (a, b), true);
        assert_eq!(run(vec![button(false)], (a, b), true).zoom, Some(None));
    }

    #[test]
    fn y_range_uses_only_what_is_visible() {
        let mut h = History::new();
        h.ensure(1, "a", Color32::WHITE, false);
        for i in 0..100 {
            h.push(i as f64, &[(1, if i == 80 { 500.0 } else { 20.0 })]);
        }
        let (_, hi) = value_range(&h, 0.0, 70.0, TempUnit::Celsius).unwrap();
        assert!(hi < 21.0);
        let (_, hi) = value_range(&h, 0.0, 99.0, TempUnit::Celsius).unwrap();
        assert!(hi > 500.0);
        assert!(value_range(&h, 200.0, 300.0, TempUnit::Celsius).is_none());
    }

    #[test]
    fn differences_have_their_own_scale() {
        let mut h = History::new();
        h.ensure(1, "P1", Color32::WHITE, false);
        for i in 0..100 {
            h.push(i as f64, &[(1, 400.0 + i as f32)]);
        }
        let all = |h: &History, u| (value_range(h, 0.0, 99.0, u), diff_range(h, 0.0, 99.0, u));
        let before = all(&h, TempUnit::Celsius);
        assert!(before.1.is_none());
        h.ensure(2, "D1", Color32::RED, true);
        for (i, v) in h.series[1].values.iter_mut().enumerate() {
            *v = -1.0 + i as f32 * 0.02;
        }
        // the small difference neither changes the temperatures nor is flattened by them
        let (t, d) = all(&h, TempUnit::Celsius);
        assert_eq!(t, before.0);
        let (lo, hi) = d.unwrap();
        assert!((-1.6..=-1.4).contains(&lo) && (1.4..=1.6).contains(&hi), "{lo} {hi}");
        // °F: differences without the shift by 32
        let (lo, hi) = diff_range(&h, 0.0, 99.0, TempUnit::Fahrenheit).unwrap();
        assert!((lo + 2.3).abs() < 0.01 && (hi - 2.264).abs() < 0.01, "{lo} {hi}");
        h.series[1].visible = false;
        assert!(all(&h, TempUnit::Celsius).1.is_none() && !h.series[1].at_right());
    }

    #[test]
    fn axis_labels_are_distinct_and_have_a_plain_zero() {
        let text = |r, n, s| ticks(r, n, s).into_iter().map(|t| t.1).collect::<Vec<_>>();
        assert_eq!(text((-12.0, 11.0), 4.0, true), ["-10", "-5", "0", "+5", "+10"]);
        assert_eq!(text((-0.5, 0.5), 5.0, true), ["-0,4", "-0,2", "0,0", "+0,2", "+0,4"]);
        assert_eq!(text((15.0, 35.0), 4.0, false), ["15", "20", "25", "30", "35"]);
        let fine = text((20.0, 21.0), 15.0, false);
        assert!(fine.windows(2).all(|w| w[0] != w[1]), "{fine:?}");
    }

    /// Text and curves of the drawn chart, without and with a difference.
    #[test]
    fn right_scale_only_with_a_difference() {
        let draw = |h: &History| {
            let ctx = egui::Context::default();
            let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(800.0, 300.0));
            let out = ctx.run_ui(egui::RawInput { screen_rect: Some(screen), ..Default::default() }, |ui| {
                egui::CentralPanel::default().show(ui, |ui| {
                    draw_chart(ui, h, (0.0, 50.0), false, TempUnit::Celsius, 0.0, None);
                });
            });
            let mut texts = Vec::new();
            let mut curves = Vec::new();
            for s in out.shapes {
                match s.shape {
                    egui::Shape::Text(t) => texts.push(t.galley.text().to_string()),
                    egui::Shape::Path(p) if p.points.len() == 51 => curves.push(p.points),
                    _ => {}
                }
            }
            (texts, curves)
        };
        let mut h = History::new();
        h.ensure(1, "P1", Color32::WHITE, false);
        for i in 0..=50 {
            h.push(i as f64, &[(1, 100.0 + i as f32)]);
        }
        let (texts, plain) = draw(&h);
        assert!(!texts.iter().any(|t| t.contains("ΔT") || t.starts_with('+')), "{texts:?}");
        h.ensure(2, "D1", Color32::RED, true);
        h.series[1].values = (0..=50).map(|i| i as f32 / 50.0).collect();
        let (texts, both) = draw(&h);
        assert!(texts.contains(&"ΔT K".to_string()) && texts.contains(&"+1,0".to_string()), "{texts:?}");
        assert_eq!((plain.len(), both.len()), (1, 2));
        // same height of the temperatures, only a little narrower
        assert!(plain[0].iter().zip(&both[0]).all(|(a, b)| (a.y - b.y).abs() < 0.01 && a.x >= b.x));
        // one kelvin fills a good part of the height
        let y: Vec<f32> = both[1].iter().map(|p| p.y).collect();
        assert!(y[0] - y[50] > 80.0, "{} {}", y[0], y[50]);
    }
}

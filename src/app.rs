//! The main window.

use crate::camera::{CamCmd, CamMsg, CameraWorker, DemoSource, DeviceInfo};
use crate::can::{self, CanConfig, CanSender, Message, Signal};
use crate::chart::{draw_chart, History};
use crate::record::{
    free_base, free_space, open_folder, render_rgb, save_matrix_csv, save_png, save_raw_single, timestamp_name, CsvLogger, CsvStyle, Mark,
    load_matrix_csv, load_raw_series, temps_to_raw, FrameStore, RawReader, RawWriter, VideoRecorder, write_whole,
};
use crate::lang::{self, date_time, tr, trf, txt, LangChoice};
use crate::overlay::{annotate, font_px, Anchor, Annotations, ColorScale, Label};
use crate::recovery::{recover, Marker};
use crate::settings::{self, yes_no, Lines, Loaded, Values};
use crate::sim::DemoScene;
use crate::stream::{json_num, json_str, Command, StreamServer};
use crate::theme::{self, colors, readable, Design, ACCENT, COLD, HOT, REC};
use crate::thermal::*;
use eframe::egui::{
    self, Align, Align2, Color32, ColorImage, FontId, Layout, Pos2, Rect, RichText, Sense, Stroke,
    StrokeKind, TextureHandle, TextureOptions, Vec2,
};
use std::collections::VecDeque;

mod alarm;
mod batch;
mod calib;
mod compare;
mod edit;
mod event;
mod export;
mod full;
mod gallery;
mod help;
mod known;
mod marks;
mod rate;
mod report;
mod scale;
mod session;
mod video;
mod zoom;

use alarm::Alarms;
use batch::Batch;
use calib::{put_cal, read_cal, CalForm};
use compare::Compare;
use edit::Undo;
use event::EventRec;
use gallery::Gallery;
use export::{Export, ExportForm};
use marks::MarkEdit;
use rate::{RateLimit, Rates};
use report::ReportForm;
use scale::ScaleDrag;
use session::Offer;
use video::{VideoTable, Videos};
use zoom::View;

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

const TOOL_COLORS: [Color32; 8] = [
    Color32::from_rgb(0, 230, 160),
    Color32::from_rgb(255, 220, 60),
    Color32::from_rgb(90, 200, 255),
    Color32::from_rgb(255, 120, 220),
    Color32::from_rgb(170, 255, 90),
    Color32::from_rgb(255, 170, 90),
    Color32::from_rgb(180, 150, 255),
    Color32::from_rgb(240, 240, 240),
];

const KEY_MAX: u64 = 1;
const KEY_MIN: u64 = 2;
const KEY_AVG: u64 = 3;
const KEY_CENTER: u64 = 4;
const KEY_TOOL: u64 = 1000;

const SETTINGS_FILE: &str = "einstellungen.txt";
const HISTORY_KEYS: [(u64, &str); 4] =
    [(KEY_MAX, "verlauf_max"), (KEY_MIN, "verlauf_min"), (KEY_AVG, "verlauf_mittel"), (KEY_CENTER, "verlauf_mitte")];

#[derive(PartialEq, Clone, Copy)]
enum Tab {
    Measure,
    Image,
    Emission,
    Capture,
    Can,
}

#[derive(PartialEq, Clone, Copy)]
enum ToolMode {
    Select,
    Spot,
    Area,
    Line,
}

#[derive(PartialEq, Clone, Copy, Debug)]
enum Metric {
    Max,
    Avg,
    Min,
}

impl Metric {
    const ALL: [Metric; 3] = [Metric::Max, Metric::Avg, Metric::Min];

    fn short(&self) -> &'static str {
        match self {
            Metric::Max => tr("Max"),
            Metric::Avg => tr("Ø"),
            Metric::Min => tr("Min"),
        }
    }

    fn name(&self) -> &'static str {
        match self {
            Metric::Max => tr("Max"),
            Metric::Avg => tr("Mittel"),
            Metric::Min => tr("Min"),
        }
    }

    fn long(&self) -> &'static str {
        match self {
            Metric::Max => tr("Maximum"),
            Metric::Avg => tr("Mittelwert"),
            Metric::Min => tr("Minimum"),
        }
    }

    /// Word in files and in the remote control.
    fn key(&self) -> &'static str {
        match self {
            Metric::Max => "max",
            Metric::Avg => "mittel",
            Metric::Min => "min",
        }
    }

    fn from_key(t: &str) -> Option<Metric> {
        Self::ALL.into_iter().find(|m| m.key() == t)
    }
}

const MAX_POLY: usize = 24;

#[derive(Clone, Copy, PartialEq, Debug)]
enum Shape {
    Spot { x: f32, y: f32 },
    Area { x0: f32, y0: f32, x1: f32, y1: f32 },
    Line { x0: f32, y0: f32, x1: f32, y1: f32 },
    Circle { cx: f32, cy: f32, r: f32 },
    /// polygon with `n` corners (picture coordinates of pixel centres)
    Poly { pts: [(f32, f32); MAX_POLY], n: u8 },
    /// main value of tool `a` minus main value of tool `b` (tool ids)
    Delta { a: u32, b: u32 },
}

impl Shape {
    fn poly(points: &[(f32, f32)]) -> Shape {
        let mut pts = [(0.0, 0.0); MAX_POLY];
        let n = points.len().min(MAX_POLY);
        pts[..n].copy_from_slice(&points[..n]);
        Shape::Poly { pts, n: n as u8 }
    }

    /// One value instead of Max, Mittel and Min.
    fn single(&self) -> bool {
        matches!(self, Shape::Spot { .. } | Shape::Delta { .. })
    }

    fn corners(&self) -> &[(f32, f32)] {
        match self {
            Shape::Poly { pts, n } => &pts[..*n as usize],
            _ => &[],
        }
    }

    fn translate(&self, dx: f32, dy: f32) -> Shape {
        match *self {
            Shape::Spot { x, y } => Shape::Spot { x: x + dx, y: y + dy },
            Shape::Area { x0, y0, x1, y1 } => Shape::Area { x0: x0 + dx, y0: y0 + dy, x1: x1 + dx, y1: y1 + dy },
            Shape::Line { x0, y0, x1, y1 } => Shape::Line { x0: x0 + dx, y0: y0 + dy, x1: x1 + dx, y1: y1 + dy },
            Shape::Circle { cx, cy, r } => Shape::Circle { cx: cx + dx, cy: cy + dy, r },
            Shape::Poly { mut pts, n } => {
                for p in pts.iter_mut().take(n as usize) {
                    p.0 += dx;
                    p.1 += dy;
                }
                Shape::Poly { pts, n }
            }
            Shape::Delta { .. } => *self,
        }
    }

    /// Bounding box (x0, y0, x1, y1).
    fn bbox(&self) -> (f32, f32, f32, f32) {
        match *self {
            Shape::Spot { x, y } => (x, y, x, y),
            Shape::Delta { .. } => (0.0, 0.0, 0.0, 0.0),
            Shape::Area { x0, y0, x1, y1 } | Shape::Line { x0, y0, x1, y1 } => (x0.min(x1), y0.min(y1), x0.max(x1), y0.max(y1)),
            Shape::Circle { cx, cy, r } => (cx - r, cy - r, cx + r, cy + r),
            Shape::Poly { .. } => {
                let c = self.corners();
                let f = |g: fn(f32, f32) -> f32, i: usize, init: f32| c.iter().map(|p| if i == 0 { p.0 } else { p.1 }).fold(init, g);
                (f(f32::min, 0, f32::MAX), f(f32::min, 1, f32::MAX), f(f32::max, 0, f32::MIN), f(f32::max, 1, f32::MIN))
            }
        }
    }

    /// Is the picture point inside (areas, circles, polygons)?
    fn contains(&self, x: f32, y: f32) -> bool {
        match *self {
            Shape::Area { x0, y0, x1, y1 } => x >= x0.min(x1) && x <= x0.max(x1) && y >= y0.min(y1) && y <= y0.max(y1),
            Shape::Circle { cx, cy, r } => (x - cx).powi(2) + (y - cy).powi(2) <= r * r,
            Shape::Poly { .. } => point_in_poly(self.corners(), x, y),
            _ => false,
        }
    }
}

/// Even-odd rule.
fn point_in_poly(c: &[(f32, f32)], x: f32, y: f32) -> bool {
    let mut inside = false;
    let mut j = c.len().wrapping_sub(1);
    for i in 0..c.len() {
        let (xi, yi) = c[i];
        let (xj, yj) = c[j];
        if (yi > y) != (yj > y) && x < (xj - xi) * (y - yi) / (yj - yi) + xi {
            inside = !inside;
        }
        j = i;
    }
    inside
}

/// Which outline the area tool draws.
#[derive(Clone, Copy, PartialEq)]
enum AreaKind {
    Rect,
    Circle,
    Poly,
}

impl AreaKind {
    fn name(&self) -> &'static str {
        match self {
            AreaKind::Rect => tr("Rechteck"),
            AreaKind::Circle => tr("Kreis"),
            AreaKind::Poly => tr("Polygon"),
        }
    }
}

/// Small outline icon of an area kind, drawn into `r`.
fn area_icon(p: &egui::Painter, r: Rect, kind: AreaKind, col: Color32) {
    let st = Stroke::new(1.8, col);
    let c = r.center();
    let s = r.width().min(r.height()) * 0.5;
    match kind {
        AreaKind::Rect => {
            p.rect_stroke(Rect::from_center_size(c, Vec2::new(s * 1.6, s * 1.2)), 1.0, st, StrokeKind::Middle);
        }
        AreaKind::Circle => {
            p.circle_stroke(c, s * 0.75, st);
        }
        AreaKind::Poly => {
            let pts: Vec<Pos2> = [(-0.8, 0.2), (-0.3, -0.75), (0.65, -0.45), (0.8, 0.55), (-0.2, 0.75)]
                .iter()
                .map(|(x, y)| c + Vec2::new(x * s, y * s))
                .collect();
            p.add(egui::Shape::closed_line(pts, st));
        }
    }
}

#[derive(Clone, Copy, Default)]
struct Reading {
    value: f32,
    min: f32,
    max: f32,
    avg: f32,
    max_pos: (usize, usize),
    min_pos: (usize, usize),
}

impl Reading {
    fn one(v: f32) -> Self {
        Reading { value: v, min: v, max: v, avg: v, ..Default::default() }
    }
}

#[derive(Clone)]
struct Tool {
    id: u32,
    name: String,
    shape: Shape,
    color: Color32,
    /// which values of a line/area are shown and drawn (Max, Mittel, Min)
    metrics: [bool; 3],
    in_chart: bool,
    hi_on: bool,
    hi: f32,
    /// which value of a line/area is compared with the upper and the lower limit
    hi_metric: Metric,
    lo_on: bool,
    lo: f32,
    lo_metric: Metric,
    /// seconds the upper or the lower limit must be exceeded before there is an alarm
    hi_wait: f32,
    lo_wait: f32,
    /// alarm when the main value changes too fast
    rate: RateLimit,
    in_alarm: bool,
    /// limits in alarm right now, upper and lower
    sides: [bool; 2],
    /// changes too fast right now, rising and falling
    fast: [bool; 2],
    /// own emissivity instead of the one for the whole picture
    emissivity: Option<f32>,
    reading: Reading,
}

impl Tool {
    fn kind_name(&self) -> &'static str {
        match self.shape {
            Shape::Spot { .. } => tr("Punkt"),
            Shape::Area { .. } => tr("Bereich"),
            Shape::Line { .. } => tr("Linie"),
            Shape::Circle { .. } => tr("Kreis"),
            Shape::Poly { .. } => tr("Polygon"),
            Shape::Delta { .. } => tr("Differenz"),
        }
    }

    fn is_diff(&self) -> bool {
        matches!(self.shape, Shape::Delta { .. })
    }

    /// Value in the display unit.
    fn conv(&self, unit: TempUnit, v: f32) -> f32 {
        if self.is_diff() {
            unit.from_diff(v)
        } else {
            unit.from_c(v)
        }
    }

    fn unit(&self, unit: TempUnit) -> &'static str {
        if self.is_diff() {
            unit.diff_label()
        } else {
            unit.label()
        }
    }

    /// Value of this tool as text.
    fn fmt(&self, v: f32, unit: TempUnit) -> String {
        if self.is_diff() {
            fmt_diff(v, unit)
        } else {
            fmt_t(v, unit)
        }
    }

    /// Value compared with the upper (`over`) or the lower limit; `None` = there is only one.
    fn limit_metric(&self, over: bool) -> Option<Metric> {
        (!self.shape.single()).then_some(if over { self.hi_metric } else { self.lo_metric })
    }

    /// Do both limits watch the same value?
    fn one_metric(&self) -> bool {
        self.limit_metric(true) == self.limit_metric(false)
    }

    fn watched(&self, over: bool) -> f32 {
        self.limit_metric(over).map_or(self.reading.value, |m| metric_value(m, &self.reading))
    }

    /// „Mittel “ in front of a limit, nothing for tools with one value.
    fn watched_text(&self, over: bool) -> String {
        self.limit_metric(over).map(|m| format!("{} ", m.name())).unwrap_or_default()
    }

    fn wait(&self, over: bool) -> f32 {
        if over {
            self.hi_wait
        } else {
            self.lo_wait
        }
    }

    /// Limits in alarm right now, e.g. „Mittel über 50,0 °C“.
    fn alarm_text(&self, u: TempUnit) -> String {
        let v = alarm::violations(self);
        let parts = [true, false].into_iter().zip(v).zip(self.sides).filter(|p| p.1).map(|p| p.0).filter_map(|(over, v)| Some(limit_text(self.limit_metric(over), over, &self.fmt(v?.0, u))));
        let fast = [true, false].into_iter().zip(self.fast).filter(|p| p.1).map(|p| rate::rate_text(p.0, self.rate.most, u));
        parts.chain(fast).collect::<Vec<_>>().join(", ")
    }

    /// Name for tables; says when the tool has its own emissivity.
    fn title(&self) -> String {
        match self.emissivity {
            Some(e) => format!("{} (ε {})", self.name, fmt_num(e, 2)),
            None => self.name.clone(),
        }
    }
}

/// „Mittel über 50,0 °C“; `None`: the tool has only one value, which needs no name.
fn limit_text(m: Option<Metric>, over: bool, limit: &str) -> String {
    let what = m.map(|m| format!("{} ", m.name())).unwrap_or_default();
    if over {
        trf!("{what}über {limit}", what = what, limit = limit)
    } else {
        trf!("{what}unter {limit}", what = what, limit = limit)
    }
}

/// Tools of a running table with the number of columns each gets, and how it was begun:
/// unit and number format stay, whatever is switched meanwhile.
struct Columns {
    ids: Vec<(u32, usize)>,
    unit: TempUnit,
    style: CsvStyle,
}

impl std::ops::Deref for Columns {
    type Target = [(u32, usize)];
    fn deref(&self) -> &Self::Target {
        &self.ids
    }
}

/// What was opened: one file, or several shown as one series.
#[derive(Clone)]
enum Opened {
    File(String),
    Series(usize),
    Tables(usize),
}

impl std::fmt::Display for Opened {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Opened::File(name) => f.write_str(name),
            Opened::Series(n) => f.write_str(&trf!("Serie aus {n} Dateien", n = n)),
            Opened::Tables(n) => f.write_str(&trf!("{n} CSV-Tabellen", n = n)),
        }
    }
}

/// First words of the status bar, made into text only when shown.
enum Status {
    Demo,
    Searching,
    NoCamera,
    Connecting(String),
    Live(String),
    Lost,
    LostSearching,
    Disconnected,
    Analysis(Opened),
    Error(String),
}

impl Status {
    fn text(&self) -> String {
        match self {
            Status::Demo => tr("Demo-Modus (ohne Kamera)").into(),
            Status::Searching => tr("Demo-Modus – suche Wärmebildkamera …").into(),
            Status::NoCamera => tr("Keine Wärmebildkamera gefunden – Demo-Modus").into(),
            Status::Connecting(name) => trf!("Verbinde mit „{name}“ …", name = lang::camera(name)),
            Status::Live(name) => trf!("Live: {name}", name = lang::camera(name)),
            Status::Lost => tr("Kamera getrennt").into(),
            Status::LostSearching => tr("Kamera getrennt – wird gesucht").into(),
            Status::Disconnected => tr("Getrennt").into(),
            Status::Analysis(what) => trf!("Auswertung: {name}", name = what),
            Status::Error(e) => e.clone(),
        }
    }
}

struct Playback {
    store: FrameStore,
    index: usize,
    playing: bool,
    speed: f32,
    pos_ms: f64,
    /// time of the picture on display; `pos_ms` runs on until the next one
    shown_ms: f64,
    name: Opened,
}

enum Source {
    None,
    Demo(DemoSource),
    #[allow(dead_code)]
    Camera(String),
    Playback(Playback),
}

struct CsvImport {
    paths: Vec<PathBuf>,
    settings: EmissionSettings,
}

struct Drag {
    tool_id: u32,
    start: (f32, f32),
    orig: Shape,
    creating: bool,
    /// corner or end that is being dragged
    handle: Option<usize>,
}

struct Interval {
    active: bool,
    every_s: f32,
    max_count: u32,
    count: u32,
    began: Instant,
    next_at: Instant,
    folder: PathBuf,
    /// failures in a row; one hiccup of a network drive must not end the series
    failed: u32,
}

/// The camera vanished while it was in use; it is looked for until it is back.
struct Outage {
    device: DeviceInfo,
    since: Instant,
    next_try: Instant,
    /// an attempt is running in the camera thread
    trying: bool,
}

/// Longest time spent on pictures that arrived meanwhile before the window is drawn again.
const CATCH_UP: Duration = Duration::from_millis(80);
const RETRY_EVERY: Duration = Duration::from_secs(3);
/// Tools allowed at the same time.
const MAX_TOOLS: usize = 16;
/// Longest time a limit may be exceeded before there is an alarm, in s.
const MAX_WAIT: f32 = 3600.0;
/// Recordings stop cleanly before the drive is completely full …
const DISK_STOP: u64 = 200 << 20;
/// … and a warning comes earlier.
const DISK_WARN: u64 = 2 << 30;
/// A camera without pictures for so long delivers no values any more.
const NO_PICTURE: Duration = Duration::from_secs(5);

#[derive(PartialEq, Clone, Copy)]
enum RangeMode {
    Auto,
    Manual,
}

/// Which temperatures the isotherm marks.
#[derive(PartialEq, Clone, Copy, Debug)]
enum IsoMode {
    Above,
    Below,
    Between,
    /// at or below the dew point of the air
    Dew,
}

impl IsoMode {
    const ALL: [(IsoMode, &'static str, &'static str); 4] = [
        (IsoMode::Above, "über", txt("alles über")),
        (IsoMode::Below, "unter", txt("alles unter")),
        (IsoMode::Between, "zwischen", txt("zwischen")),
        (IsoMode::Dew, "taupunkt", txt("Taupunkt")),
    ];

    fn key(&self) -> &'static str {
        Self::ALL.iter().find(|m| m.0 == *self).unwrap().1
    }

    fn from_key(t: &str) -> Option<IsoMode> {
        Self::ALL.iter().find(|m| m.1 == t).map(|m| m.0)
    }

    fn hit(&self, from: f32, to: f32, t: f32) -> bool {
        match self {
            IsoMode::Above => t >= from,
            IsoMode::Below | IsoMode::Dew => t <= to,
            IsoMode::Between => t >= from.min(to) && t <= to.max(from),
        }
    }
}

/// Picture and values as they were when the display was stopped.
struct Still {
    frame: ThermalFrame,
    time: chrono::DateTime<chrono::Local>,
}

/// The live picture while a still picture is being shown.
struct Live {
    frame: Option<ThermalFrame>,
    temps: Vec<f32>,
    stats: FrameStats,
    colors: Vec<Color32>,
    lut: Vec<Color32>,
    range: (f32, f32),
}

/// Language and design given when the program is started, instead of the saved ones.
#[derive(Default)]
pub struct Look {
    pub lang: Option<LangChoice>,
    pub design: Option<Design>,
}

pub struct ThermoApp {
    worker: CameraWorker,
    devices: Vec<DeviceInfo>,
    probing: bool,
    selected_src: usize,
    source: Source,
    auto_connect: bool,
    status: Status,
    lang: LangChoice,
    design: Design,
    frame_times: VecDeque<Instant>,

    frame: Option<ThermalFrame>,
    /// when the last live picture arrived
    frame_at: Instant,
    /// pictures are still waiting to be measured
    behind: bool,
    ema: Option<Vec<f32>>,
    /// how the pictures in `ema` were turned and mirrored
    ema_turned: (u8, bool, bool),
    new_frame: bool,
    /// measured, but not yet offered to interval photos
    to_capture: bool,
    temps: Vec<f32>,
    stats: FrameStats,
    colors: Vec<Color32>,
    texture: Option<TextureHandle>,
    frozen: bool,
    still: Option<Still>,
    /// the still picture is swapped in right now
    in_still: bool,

    palette: Palette,
    pal_lut: Vec<Color32>,
    /// colours by frequency instead of evenly over the range
    spread: bool,
    /// colours from `cur_lo` to `cur_hi` for the picture on display
    view_lut: Vec<Color32>,
    pal_for: Palette,
    range_mode: RangeMode,
    man_lo: f32,
    man_hi: f32,
    cur_lo: f32,
    cur_hi: f32,
    smooth_view: bool,
    noise_filter: u8,
    rotation: u8,
    /// how the pictures were turned to which the tools belong
    tools_turn: Turn,
    flip_h: bool,
    flip_v: bool,
    show_max: bool,
    show_min: bool,
    show_center: bool,
    iso_on: bool,
    iso_mode: IsoMode,
    iso_above: f32,
    iso_to: f32,
    /// distance above the dew point that is still marked, in K
    iso_margin: f32,
    iso_color: Color32,
    unit: TempUnit,

    emission: EmissionSettings,
    cal: CalForm,
    /// Material last picked in the list; several share the same ε.
    material: Option<String>,
    lut: TempLut,
    luts: LutCache,
    /// temperature measured by other means, for finding ε
    known_c: f32,

    tools: Vec<Tool>,
    next_tool_id: u32,
    mode: ToolMode,
    area_kind: AreaKind,
    area_menu: bool,
    area_press: Option<f64>,
    area_long: bool,
    poly_draft: Vec<(f32, f32)>,
    drag: Option<Drag>,
    view: View,
    scale_drag: Option<ScaleDrag>,
    selected_tool: Option<u32>,
    delta_pick: (Option<u32>, Option<u32>),
    undo: Undo,
    alarms: Alarms,
    event: EventRec,
    rates: Rates,
    gallery: Gallery,
    batch: Batch,
    show_help: bool,
    offer: Option<Offer>,
    /// names of the saved templates; `None` = not read yet
    templates: Option<Vec<String>>,
    template_name: String,
    template_delete: Option<String>,
    own_materials: Vec<(String, f32)>,
    material_name: String,
    report: ReportForm,
    export: Option<Export>,
    export_form: ExportForm,
    compare: Option<Compare>,
    show_compare: bool,
    raw_began: chrono::DateTime<chrono::Local>,
    /// the file beside the raw recording is final until the next picture is recorded
    raw_settled: bool,
    chart_zoom: Option<(f64, f64)>,

    /// only picture and values, in full screen
    full: bool,
    history: History,
    mark_edit: MarkEdit,
    t0: Instant,
    t_offset: f64,
    sample_every: f64,
    last_sample: f64,
    chart_window: f64,
    chart_paused: bool,
    chart_now: f64,

    out_dir: PathBuf,
    out_dir_text: String,
    csv_german: bool,
    photo_scale: u32,
    photo_raw: bool,
    /// new raw files are packed
    raw_pack: bool,
    photo_csv: bool,
    photo_marks: bool,
    cap_labels: bool,
    cap_scale: bool,
    cap_info: bool,
    interval: Interval,
    video: Option<VideoRecorder>,
    video_csv: Option<VideoTable>,
    videos: Videos,
    video_scale: u32,
    video_with_csv: bool,
    raw_rec: Option<RawWriter>,
    logger: Option<(CsvLogger, Columns)>,
    log_every: f32,
    /// time lapse of the raw recording in s; 0 = every picture
    raw_every: f32,
    last_log: Option<Instant>,

    events: VecDeque<String>,
    tab: Tab,
    show_analysis: bool,
    analysis_region: Option<u32>,
    analysis_threshold: f32,

    csv_import: Option<CsvImport>,
    stream: Option<StreamServer>,
    stream_port: u16,
    stream_network: bool,
    stream_fps: f32,
    stream_scale: u32,
    stream_last: Option<Instant>,
    remote_on: bool,
    can: Option<CanSender>,
    can_channel: u8,
    can_baud: u32,
    can_base_id: u32,
    can_id_text: String,
    can_extended: bool,
    can_cycle_ms: u32,
    can_exported: Option<String>,
    remote_pw: String,
    egui_ctx: egui::Context,
    file_origin: Option<chrono::DateTime<chrono::Local>>,
    curve_for: Option<String>,

    /// Folder for settings and recovery notes; `None` = keep nothing (screenshot mode).
    data_dir: Option<PathBuf>,
    default_settings: String,
    saved_settings: String,
    settings_checked: Instant,
    reset_ask: bool,
    marker: Option<Marker>,
    recovered: Option<std::sync::mpsc::Receiver<Vec<String>>>,

    /// The camera last connected, for finding it again.
    cam_device: Option<DeviceInfo>,
    /// A connection was asked for and not cancelled since.
    expect_open: bool,
    outage: Option<Outage>,
    last_cam_frame: Instant,
    /// A file was opened then and no live picture has come since. Recordings begun earlier wait.
    file_since: Option<Instant>,
    /// Problem shown in a strip at the top until it is dismissed.
    notice: Option<String>,
    disk_free: Option<u64>,
    disk_checked: Option<Instant>,
    disk_warned: bool,

    screenshot: Option<PathBuf>,
    frames_drawn: u32,
    shot_requested: bool,
    shot_done: Arc<AtomicBool>,
}

fn default_out_dir() -> PathBuf {
    let base = std::env::var_os("USERPROFILE").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("."));
    base.join("Documents").join("Wärmebild-Studio")
}

impl ThermoApp {
    pub fn new(cc: &eframe::CreationContext<'_>, screenshot: Option<PathBuf>, look: Look) -> Self {
        let ctx = cc.egui_ctx.clone();
        theme::setup(&ctx);
        let worker = CameraWorker::start(ctx.clone());
        // WBS_DATA=<folder>: use this folder for settings (test); screenshots otherwise use none
        let data_dir = std::env::var_os("WBS_DATA")
            .map(PathBuf::from)
            .or_else(|| if screenshot.is_none() { settings::data_dir() } else { None });
        // before the first text is made
        let lang = look.lang.unwrap_or(LangChoice::Auto);
        lang::set(lang.lang());
        let mut app = Self::build(ctx, screenshot, worker, data_dir);
        app.lang = look.lang.unwrap_or(app.lang);
        app.design = look.design.unwrap_or(app.design);
        app.use_language();
        app.design.apply(&app.egui_ctx);
        app
    }

    fn build(ctx: egui::Context, screenshot: Option<PathBuf>, worker: CameraWorker, data_dir: Option<PathBuf>) -> Self {
        // WBS_LIVE=1 together with --screenshot: search and connect the real camera first (manual test).
        let live_test = std::env::var_os("WBS_LIVE").is_some();
        let screenshot_mode = screenshot.is_some() && !live_test;
        if !screenshot_mode {
            worker.send(CamCmd::Probe);
        }
        let emission = EmissionSettings::default();
        let out_dir = default_out_dir();
        let mut app = Self {
            worker,
            devices: Vec::new(),
            probing: !screenshot_mode,
            selected_src: 0,
            source: Source::Demo(DemoSource::start(ctx.clone())),
            auto_connect: true,
            status: if screenshot_mode { Status::Demo } else { Status::Searching },
            lang: LangChoice::Auto,
            design: Design::Dark,
            frame_times: VecDeque::new(),
            frame: None,
            frame_at: Instant::now(),
            behind: false,
            ema: None,
            ema_turned: (0, false, false),
            new_frame: false,
            to_capture: false,
            temps: Vec::new(),
            stats: FrameStats::default(),
            colors: Vec::new(),
            texture: None,
            frozen: false,
            still: None,
            in_still: false,
            palette: Palette::Iron,
            pal_lut: Palette::Iron.lut(),
            spread: false,
            view_lut: Palette::Iron.lut(),
            pal_for: Palette::Iron,
            range_mode: RangeMode::Auto,
            man_lo: 15.0,
            man_hi: 60.0,
            cur_lo: 15.0,
            cur_hi: 60.0,
            smooth_view: true,
            noise_filter: 1,
            rotation: 0,
            tools_turn: (0, false, false),
            flip_h: false,
            flip_v: false,
            show_max: true,
            show_min: true,
            show_center: true,
            iso_on: false,
            iso_mode: IsoMode::Above,
            iso_above: 50.0,
            iso_to: 60.0,
            iso_margin: 0.0,
            iso_color: Color32::from_rgb(0, 255, 120),
            unit: TempUnit::Celsius,
            lut: TempLut::build(&emission),
            luts: LutCache::default(),
            known_c: 60.0,
            emission,
            cal: CalForm::default(),
            material: None,
            tools: Vec::new(),
            next_tool_id: 1,
            mode: ToolMode::Select,
            area_kind: AreaKind::Rect,
            area_menu: false,
            area_press: None,
            area_long: false,
            poly_draft: Vec::new(),
            drag: None,
            view: View::default(),
            scale_drag: None,
            selected_tool: None,
            delta_pick: (None, None),
            undo: Undo::default(),
            alarms: Alarms::default(),
            event: EventRec::default(),
            rates: Rates::default(),
            gallery: Gallery::default(),
            batch: Batch::default(),
            show_help: false,
            offer: None,
            templates: None,
            template_name: String::new(),
            template_delete: None,
            own_materials: Vec::new(),
            material_name: String::new(),
            report: ReportForm::default(),
            export: None,
            export_form: ExportForm::default(),
            compare: None,
            show_compare: false,
            raw_began: chrono::Local::now(),
            raw_settled: false,
            chart_zoom: None,
            full: false,
            history: History::new(),
            mark_edit: MarkEdit::default(),
            t0: Instant::now(),
            t_offset: 0.0,
            sample_every: 0.2,
            last_sample: -1.0,
            chart_window: 120.0,
            chart_paused: false,
            chart_now: 0.0,
            out_dir_text: out_dir.display().to_string(),
            out_dir,
            csv_german: true,
            photo_scale: 4,
            photo_raw: true,
            raw_pack: false,
            photo_csv: false,
            photo_marks: true,
            cap_labels: true,
            cap_scale: true,
            cap_info: true,
            interval: Interval {
                active: false,
                every_s: 10.0,
                max_count: 0,
                count: 0,
                began: Instant::now(),
                next_at: Instant::now(),
                folder: PathBuf::new(),
                failed: 0,
            },
            video: None,
            video_csv: None,
            videos: Videos::default(),
            video_scale: 3,
            video_with_csv: true,
            raw_rec: None,
            logger: None,
            log_every: 1.0,
            raw_every: 0.0,
            last_log: None,
            events: VecDeque::new(),
            tab: Tab::Measure,
            show_analysis: false,
            analysis_region: None,
            analysis_threshold: 40.0,
            csv_import: None,
            stream: None,
            stream_port: 8080,
            stream_network: true,
            stream_fps: 10.0,
            stream_scale: 2,
            stream_last: None,
            remote_on: false,
            can: None,
            can_channel: 1,
            can_baud: 500_000,
            can_base_id: 0x700,
            can_id_text: "700".into(),
            can_extended: false,
            can_cycle_ms: 100,
            can_exported: None,
            remote_pw: String::new(),
            egui_ctx: ctx.clone(),
            file_origin: None,
            curve_for: None,
            data_dir,
            default_settings: String::new(),
            saved_settings: String::new(),
            settings_checked: Instant::now(),
            reset_ask: false,
            marker: None,
            recovered: None,
            cam_device: None,
            expect_open: false,
            outage: None,
            last_cam_frame: Instant::now(),
            file_since: None,
            notice: None,
            disk_free: None,
            disk_checked: None,
            disk_warned: false,
            screenshot,
            frames_drawn: 0,
            shot_requested: false,
            shot_done: Arc::new(AtomicBool::new(false)),
        };
        app.history.ensure(KEY_MAX, tr("Max"), HOT, false);
        app.history.ensure(KEY_MIN, tr("Min"), COLD, false);
        app.history.ensure(KEY_AVG, tr("Mittel"), Color32::from_gray(170), false);
        app.history.ensure(KEY_CENTER, tr("Mitte"), Color32::WHITE, false);
        if let Some(s) = app.history.series.iter_mut().find(|s| s.key == KEY_AVG) {
            s.visible = false;
        }
        app.add_demo_tools();
        app.log(tr("Programm gestartet"));
        app.start_data_dir();
        app.prefill_demo_history(90.0);
        app.undo.reset(app.snapshot());
        // WBS_TAB=can|aufnahme|bild|emission: open that tab (screenshot test)
        match std::env::var("WBS_TAB").as_deref() {
            Ok("can") => app.tab = Tab::Can,
            Ok("aufnahme") => app.tab = Tab::Capture,
            Ok("bild") => app.tab = Tab::Image,
            Ok("emission") => app.tab = Tab::Emission,
            _ => {}
        }
        // WBS_NOTICE=<text>: show the problem strip (screenshot test)
        if let Ok(t) = std::env::var("WBS_NOTICE") {
            app.notice = Some(t);
        }
        // WBS_SHAPES=1: add a circle and a polygon and open the area menu (screenshot test)
        if std::env::var_os("WBS_SHAPES").is_some() {
            app.add_tool(Shape::Circle { cx: 40.0, cy: 50.0, r: 18.0 });
            app.add_tool(Shape::poly(&[(120.0, 20.0), (175.0, 30.0), (185.0, 75.0), (140.0, 90.0), (110.0, 60.0)]));
            app.mode = ToolMode::Area;
            app.area_kind = AreaKind::Poly;
            app.area_menu = true;
        }
        // WBS_DEMO=1: differences, own emissivity, isotherm, alarms and a selected area (screenshot test)
        if std::env::var_os("WBS_DEMO").is_some() {
            let id = |i: usize| app.tools[i].id;
            let (p1, p2, b1) = (id(0), id(1), id(2));
            let d = app.add_delta(p1, p2);
            if let Some(t) = app.tools.iter_mut().find(|t| Some(t.id) == d) {
                (t.hi_on, t.hi) = (true, 20.0);
            }
            app.tools[0].emissivity = Some(0.8);
            app.selected_tool = Some(b1);
            (app.iso_on, app.iso_mode, app.iso_above, app.iso_to) = (true, IsoMode::Between, 20.0, 21.5);
            app.alarms.sound = false;
            if let Ok(what) = std::env::var("WBS_DEMO") {
                app.report.open = matches!(what.as_str(), "bericht" | "mehrbild");
                app.show_analysis = what == "auswertung";
                app.show_compare = what == "vergleich";
                app.spread = what == "farben";
                app.full = what == "vollbild";
                if what == "tempo" {
                    app.tools[0].rate = RateLimit { up: true, down: true, most: 3.0, now: None };
                    app.selected_tool = Some(p1);
                }
                if what == "lupe" {
                    let area = Rect::from_min_size(Pos2::ZERO, Vec2::new(800.0, 600.0));
                    app.view.zoom_at(3.0, Pos2::new(520.0, 340.0), area, 256, 192);
                }
                // records only into the folder given, never among the user's recordings
                if let Some(dir) = std::env::var_os("WBS_REPORT").filter(|_| what == "vorlauf") {
                    app.out_dir = PathBuf::from(dir);
                    app.event.on = true;
                }
                if what == "marken" {
                    // WBS_MARKS=<seconds=text;…>
                    let list = std::env::var("WBS_MARKS").unwrap_or_default();
                    for (t, text) in list.split(';').filter_map(|m| m.split_once('=')) {
                        if let Ok(t) = t.parse() {
                            app.history.mark(t, text);
                            app.edit_mark(t);
                        }
                    }
                }
                app.reset_ask = what == "ruecksetzen";
                if what == "alarm" {
                    for id in app.tools.iter().map(|t| t.id).filter(|id| *id != p2).collect::<Vec<_>>() {
                        app.remove_tool(id);
                    }
                    (app.tools[0].lo_on, app.tools[0].lo) = (true, 10.0);
                    app.save_template(tr("Kühlschrank"));
                }
            }
            app.show_help = std::env::var("WBS_DEMO").is_ok_and(|v| v == "hilfe");
            app.unit = if std::env::var("WBS_DEMO").is_ok_and(|v| v == "F") { TempUnit::Fahrenheit } else { app.unit };
        }
        // WBS_CAN=1: try to start the CAN output (manual test; logs the result)
        if std::env::var_os("WBS_CAN").is_some() {
            app.toggle_can();
            if let Some(e) = app.events.front() {
                eprintln!("{e}");
            }
        }
        // WBS_STREAM=<port>: start the network stream on this PC only (manual test)
        if let Some(port) = std::env::var("WBS_STREAM").ok().and_then(|v| v.parse().ok()) {
            if let Ok(pw) = std::env::var("WBS_REMOTE_PW") {
                app.remote_on = true;
                app.remote_pw = pw;
            }
            app.stream_port = port;
            app.stream_network = false;
            app.toggle_stream();
        }
        app
    }

    // ------------------------------------------------------------ helpers

    fn now_s(&self) -> f64 {
        self.t0.elapsed().as_secs_f64() + self.t_offset
    }

    /// When the picture being measured arrived. While the window is busy, pictures wait; their
    /// values still belong to this moment.
    fn measured_at(&self) -> Instant {
        match self.source {
            Source::Camera(_) | Source::Demo(_) => self.frame_at,
            _ => Instant::now(),
        }
    }

    fn log(&mut self, msg: impl Into<String>) {
        let line = format!("{}  {}", chrono::Local::now().format("%H:%M:%S"), msg.into());
        self.events.push_front(line);
        self.events.truncate(300);
    }

    /// Something went wrong that the user must not miss.
    fn alert(&mut self, msg: impl Into<String>) {
        let msg = msg.into();
        self.log(format!("⚠ {msg}"));
        self.notice = Some(msg);
    }

    /// Everything that keeps texts takes them over in the language chosen.
    fn use_language(&mut self) {
        lang::set(self.lang.lang());
        for (key, name) in self.series_names() {
            if let Some(s) = self.history.series.iter_mut().find(|s| s.key == key) {
                s.name = name;
            }
        }
    }

    // ------------------------------------------------------------ settings and recovery

    /// Reads the settings and completes recordings a crash has left behind.
    fn start_data_dir(&mut self) {
        self.default_settings = self.settings_text();
        let Some(dir) = self.data_dir.clone() else { return };
        if let Err(e) = std::fs::create_dir_all(&dir) {
            self.log(trf!("Einstellungen können nicht gespeichert werden: {e}", e = e));
            self.data_dir = None;
            return;
        }
        match settings::load(&dir.join(SETTINGS_FILE)) {
            Loaded::Missing => {}
            Loaded::Values(v) => {
                let bad = self.apply_settings(v);
                self.log(tr("Einstellungen vom letzten Mal geladen"));
                if !bad.is_empty() {
                    self.log(trf!("Unbrauchbare Einstellungen übergangen: {list}", list = bad.join(", ")));
                }
            }
            Loaded::Damaged(aside) => {
                self.alert(trf!("Die Einstellungen waren beschädigt, es gelten die Vorgaben. Alte Datei: {file}", file = aside.display()))
            }
        }
        self.saved_settings = self.settings_text();
        self.marker = Some(Marker::new(&dir));
        // checking a long video takes a moment, so not on this thread
        let (tx, rx) = std::sync::mpsc::channel();
        let ctx = self.egui_ctx.clone();
        let _ = std::thread::Builder::new().name("rettung".into()).spawn(move || {
            let _ = tx.send(recover(&dir));
            ctx.request_repaint();
        });
        self.recovered = Some(rx);
    }

    /// Everything that is kept until the next start. Not kept on purpose: the password of the
    /// remote control and whether stream, remote control or CAN output were on.
    fn settings_text(&self) -> String {
        let mut l = Lines::new();
        l.put("sprache", self.lang.key());
        l.put("design", self.design.key());
        l.put("palette", Palette::ALL.iter().position(|p| *p == self.palette).unwrap_or(0));
        l.put("bereich_fest", yes_no(self.range_mode == RangeMode::Manual));
        l.put("bereich_von", self.man_lo);
        l.put("bereich_bis", self.man_hi);
        l.put("weichzeichnen", yes_no(self.smooth_view));
        l.put("farben_nach_haeufigkeit", yes_no(self.spread));
        l.put("rauschfilter", self.noise_filter);
        l.put("drehung", self.rotation);
        l.put("spiegeln_h", yes_no(self.flip_h));
        l.put("spiegeln_v", yes_no(self.flip_v));
        l.put("marke_max", yes_no(self.show_max));
        l.put("marke_min", yes_no(self.show_min));
        l.put("marke_mitte", yes_no(self.show_center));
        l.put("isotherme", yes_no(self.iso_on));
        l.put("isotherme_art", self.iso_mode.key());
        l.put("isotherme_ab", self.iso_above);
        l.put("isotherme_bis", self.iso_to);
        l.put("isotherme_abstand", self.iso_margin);
        l.put("isotherme_farbe", hex(self.iso_color));
        l.put("einheit", self.unit.label());
        l.put("alarm_ton", yes_no(self.alarms.sound));
        l.put("alarm_foto", yes_no(self.alarms.photo));
        l.put("alarm_protokoll", yes_no(self.alarms.log));
        self.event.put(&mut l);
        l.put("verlauf_abstand", self.sample_every);
        for (key, name) in HISTORY_KEYS {
            l.put(name, yes_no(self.history.series.iter().any(|s| s.key == key && s.visible)));
        }
        l.put("ordner", self.out_dir.display());
        l.put("csv_deutsch", yes_no(self.csv_german));
        l.put("foto_groesse", self.photo_scale);
        l.put("foto_rohdaten", yes_no(self.photo_raw));
        l.put("foto_tabelle", yes_no(self.photo_csv));
        l.put("foto_werkzeuge", yes_no(self.photo_marks));
        l.put("schrift_werte", yes_no(self.cap_labels));
        l.put("schrift_skala", yes_no(self.cap_scale));
        l.put("schrift_info", yes_no(self.cap_info));
        l.put("intervall_alle", self.interval.every_s);
        l.put("intervall_anzahl", self.interval.max_count);
        l.put("video_groesse", self.video_scale);
        l.put("video_messwerte", yes_no(self.video_with_csv));
        l.put("protokoll_alle", self.log_every);
        l.put("rohdaten_alle", self.raw_every);
        l.put("rohdaten_packen", yes_no(self.raw_pack));
        l.put("stream_port", self.stream_port);
        l.put("stream_netzwerk", yes_no(self.stream_network));
        l.put("stream_bilder", self.stream_fps);
        l.put("stream_groesse", self.stream_scale);
        l.put("can_kanal", self.can_channel);
        l.put("can_baudrate", self.can_baud);
        l.put("can_basis_id", self.can_base_id);
        l.put("can_extended", yes_no(self.can_extended));
        l.put("can_zyklus", self.can_cycle_ms);
        self.material_lines(&mut l);
        self.measurement_lines(&mut l);
        put_cal(&mut l, &self.camera_cal());
        l.text()
    }

    /// Emission values and tools: the part of the settings that also belongs to a recording.
    fn measurement_lines(&self, l: &mut Lines) {
        let e = &self.emission;
        l.put("emissionsgrad", e.emissivity);
        l.put("material", self.material.as_deref().unwrap_or(""));
        l.put("reflektiert", e.reflected_c);
        l.put("luft", e.ambient_c);
        l.put("entfernung", e.distance_m);
        l.put("feuchte", e.humidity);
        l.put("offset", e.offset_c);
        l.put("werkzeuge", self.tools.len());
        for t in &self.tools {
            l.put("werkzeug", tool_to_text(t, &self.tools));
        }
    }

    /// Takes over settings; returns the names of those that were unusable.
    fn apply_settings(&mut self, mut v: Values) -> Vec<String> {
        let v = &mut v;
        let (lang, design) = (self.lang, self.design);
        v.read("sprache", &mut self.lang, LangChoice::from_key);
        v.read("design", &mut self.design, Design::from_key);
        if lang != self.lang {
            self.use_language();
        }
        if design != self.design {
            self.design.apply(&self.egui_ctx);
        }
        let mut pal = Palette::ALL.iter().position(|p| *p == self.palette).unwrap_or(0);
        v.num("palette", &mut pal, 0, Palette::ALL.len() - 1);
        self.palette = Palette::ALL[pal];
        let mut fixed = self.range_mode == RangeMode::Manual;
        v.flag("bereich_fest", &mut fixed);
        self.range_mode = if fixed { RangeMode::Manual } else { RangeMode::Auto };
        v.num("bereich_von", &mut self.man_lo, -300.0, 5000.0);
        v.num("bereich_bis", &mut self.man_hi, -300.0, 5000.0);
        v.flag("weichzeichnen", &mut self.smooth_view);
        v.flag("farben_nach_haeufigkeit", &mut self.spread);
        v.num("rauschfilter", &mut self.noise_filter, 0, 3);
        v.num("drehung", &mut self.rotation, 0, 3);
        v.flag("spiegeln_h", &mut self.flip_h);
        v.flag("spiegeln_v", &mut self.flip_v);
        v.flag("marke_max", &mut self.show_max);
        v.flag("marke_min", &mut self.show_min);
        v.flag("marke_mitte", &mut self.show_center);
        v.flag("isotherme", &mut self.iso_on);
        v.read("isotherme_art", &mut self.iso_mode, IsoMode::from_key);
        v.num("isotherme_ab", &mut self.iso_above, -300.0, 5000.0);
        v.num("isotherme_bis", &mut self.iso_to, -300.0, 5000.0);
        v.num("isotherme_abstand", &mut self.iso_margin, 0.0, 10.0);
        v.read("isotherme_farbe", &mut self.iso_color, from_hex);
        v.read("einheit", &mut self.unit, |t| {
            [TempUnit::Celsius, TempUnit::Fahrenheit, TempUnit::Kelvin].into_iter().find(|u| u.label() == t)
        });
        v.flag("alarm_ton", &mut self.alarms.sound);
        v.flag("alarm_foto", &mut self.alarms.photo);
        v.flag("alarm_protokoll", &mut self.alarms.log);
        self.event.read(v);
        v.num("verlauf_abstand", &mut self.sample_every, 0.1, 10.0);
        for (key, name) in HISTORY_KEYS {
            if let Some(s) = self.history.series.iter_mut().find(|s| s.key == key) {
                v.flag(name, &mut s.visible);
            }
        }
        v.read("ordner", &mut self.out_dir, |t| Some(PathBuf::from(t)).filter(|p| p.is_absolute()));
        self.out_dir_text = self.out_dir.display().to_string();
        v.flag("csv_deutsch", &mut self.csv_german);
        v.one_of("foto_groesse", &mut self.photo_scale, &[1, 2, 4, 6]);
        v.flag("foto_rohdaten", &mut self.photo_raw);
        v.flag("foto_tabelle", &mut self.photo_csv);
        v.flag("foto_werkzeuge", &mut self.photo_marks);
        v.flag("schrift_werte", &mut self.cap_labels);
        v.flag("schrift_skala", &mut self.cap_scale);
        v.flag("schrift_info", &mut self.cap_info);
        v.num("intervall_alle", &mut self.interval.every_s, 0.5, 86400.0);
        v.num("intervall_anzahl", &mut self.interval.max_count, 0, 100_000);
        v.one_of("video_groesse", &mut self.video_scale, &[1, 2, 3, 4]);
        v.flag("video_messwerte", &mut self.video_with_csv);
        v.num("protokoll_alle", &mut self.log_every, 0.0, 3600.0);
        v.num("rohdaten_alle", &mut self.raw_every, 0.0, 3600.0);
        v.flag("rohdaten_packen", &mut self.raw_pack);
        v.num("stream_port", &mut self.stream_port, 1024, 65535);
        v.flag("stream_netzwerk", &mut self.stream_network);
        v.one_of("stream_bilder", &mut self.stream_fps, &[2.0, 5.0, 10.0, 15.0, 25.0]);
        v.one_of("stream_groesse", &mut self.stream_scale, &[1, 2, 3]);
        v.num("can_kanal", &mut self.can_channel, 1, 8);
        let bauds: Vec<u32> = can::BAUDRATES.iter().map(|b| b.0).collect();
        v.one_of("can_baudrate", &mut self.can_baud, &bauds);
        v.num("can_basis_id", &mut self.can_base_id, 0, 0x1FFF_FFFF);
        self.can_id_text = format!("{:X}", self.can_base_id);
        v.flag("can_extended", &mut self.can_extended);
        v.num("can_zyklus", &mut self.can_cycle_ms, 10, 10_000);
        self.apply_materials(v);
        self.apply_measurement(v);
        read_cal(v, &mut self.emission);
        self.reset_camera_cal(self.emission.cal);
        std::mem::take(&mut v.bad)
    }

    fn apply_measurement(&mut self, v: &mut Values) {
        read_emission(v, &mut self.emission);
        self.material = v.text("material").filter(|m| !m.is_empty()).map(str::to_string);
        if v.text("werkzeuge").is_none() {
            return;
        }
        for id in self.tools.iter().map(|t| t.id).collect::<Vec<_>>() {
            for k in tool_keys(id) {
                self.history.hide(k);
            }
        }
        self.tools.clear();
        self.selected_tool = None;
        self.analysis_region = None;
        // the picture on display can still be turned as before
        let old = self.tools_turn.0 % 2 != self.rotation % 2 && matches!(self.source, Source::Camera(_) | Source::Demo(_));
        self.tools_turn = self.turn();
        let (w, h) = match &self.frame {
            Some(f) if old => (f.h, f.w),
            Some(f) => (f.w, f.h),
            None if self.rotation % 2 == 1 => (SENSOR_H, SENSOR_W),
            None => (SENSOR_W, SENSOR_H),
        };
        // number in the file → id
        let mut ids: Vec<(u32, u32)> = Vec::new();
        for mut saved in saved_tools(v) {
            if let Shape::Delta { a, b } = &mut saved.shape {
                let id = |n: u32| ids.iter().find(|i| i.0 == n).map_or(0, |i| i.1);
                (*a, *b) = (id(*a), id(*b));
            }
            let id = self.add_tool(saved.shape);
            ids.push((saved.id, id));
            let t = self.tools.last_mut().unwrap();
            *t = Tool { id, ..saved };
            clamp_shape(&mut t.shape, w as f32, h as f32);
        }
    }

    /// Saves changed settings; `now` = without waiting for the usual pause.
    fn settings_tick(&mut self, now: bool) {
        if !now && self.settings_checked.elapsed() < Duration::from_secs(2) {
            return;
        }
        self.settings_checked = Instant::now();
        let Some(dir) = &self.data_dir else { return };
        let text = self.settings_text();
        if text == self.saved_settings {
            return;
        }
        let r = write_whole(&dir.join(SETTINGS_FILE), text.as_bytes());
        self.saved_settings = text; // after an error try again only with the next change
        if let Err(e) = r {
            self.log(trf!("⚠ Einstellungen nicht gespeichert: {e}", e = e));
        }
    }

    fn reset_settings(&mut self) {
        if let Some(v) = Values::parse(&self.default_settings) {
            self.apply_settings(v);
            self.log(tr("Alle Einstellungen zurückgesetzt"));
        }
    }

    /// Files being written right now.
    fn open_recordings(&self) -> Vec<PathBuf> {
        let mut v = self.video.as_ref().map(|v| v.parts()).unwrap_or_default();
        v.extend(self.export_files());
        v.extend(self.video_csv.as_ref().map(|t| t.path.clone()));
        v.extend(self.videos.files());
        v.extend(self.raw_rec.as_ref().map(|r| r.path.clone()));
        v.extend(self.event.path());
        v.extend(self.logger.as_ref().map(|(l, _)| l.path.clone()));
        v
    }

    fn data_tick(&mut self) {
        let files = self.open_recordings();
        if let Some(m) = &mut self.marker {
            m.update(files);
        }
        let msgs = self.recovered.as_ref().and_then(|rx| rx.try_recv().ok());
        if let Some(msgs) = msgs {
            self.recovered = None;
            match msgs.len() {
                0 => {}
                1 => self.alert(msgs[0].clone()),
                n => {
                    for m in msgs {
                        self.log(m);
                    }
                    self.alert(trf!("{n} Aufnahmen nach unerwartetem Programmende geprüft – Einzelheiten unter „Ereignisse“", n = n));
                }
            }
        }
        self.settings_tick(false);
    }

    // ------------------------------------------------------------ disk space

    fn is_recording(&self) -> bool {
        self.video.is_some() || self.raw_rec.is_some() || self.logger.is_some() || self.interval.active || self.event.active()
    }

    /// Folders whose drives have to have room: those of the running recordings, which can have
    /// begun before another folder was chosen, otherwise the one chosen.
    fn watched_folders(&self) -> Vec<PathBuf> {
        let mut v: Vec<PathBuf> = self.open_recordings().iter().filter_map(|p| p.parent().map(PathBuf::from)).collect();
        if self.interval.active {
            v.push(self.interval.folder.clone());
        }
        v.dedup();
        if v.is_empty() {
            v.push(self.out_dir.clone());
        }
        v
    }

    fn disk_tick(&mut self) {
        if !self.is_recording() {
            self.disk_warned = false;
            if self.tab != Tab::Capture {
                return;
            }
        }
        if self.disk_checked.map(|t| t.elapsed() < Duration::from_secs(3)).unwrap_or(false) {
            return;
        }
        self.disk_checked = Some(Instant::now());
        let least = self.watched_folders().iter().filter_map(|d| free_space(d)).min();
        self.check_disk(least);
        self.disk_free = free_space(&self.out_dir); // shown below the folder chosen
    }

    /// Warns when space runs short and ends recordings while they can still be closed properly.
    fn check_disk(&mut self, free: Option<u64>) {
        self.disk_free = free;
        let Some(free) = free else { return };
        if !self.is_recording() {
            self.disk_warned = false;
        } else if free < DISK_STOP {
            self.interval.active = false;
            self.stop_video();
            self.stop_raw_recording(tr("beendet"));
            self.stop_event(tr("beendet"));
            self.stop_logger();
            self.alert(trf!("Datenträger fast voll (noch {free}) – alle Aufnahmen wurden beendet und gespeichert", free = fmt_bytes(free)));
        } else if free < DISK_WARN && !self.disk_warned {
            self.disk_warned = true;
            self.alert(trf!("Der Speicherplatz wird knapp: noch {free} frei", free = fmt_bytes(free)));
        }
    }

    /// Target folder for a longer recording; refuses when the drive is nearly full.
    fn recording_dir(&mut self) -> Result<PathBuf, String> {
        let dir = self.ensure_out_dir()?;
        match free_space(&dir) {
            Some(f) if f < DISK_STOP => Err(trf!("Datenträger fast voll (noch {free} frei) – Aufnahme nicht gestartet", free = fmt_bytes(f))),
            _ => Ok(dir),
        }
    }

    fn csv_style(&self) -> CsvStyle {
        CsvStyle { german: self.csv_german }
    }

    fn ensure_out_dir(&mut self) -> Result<PathBuf, String> {
        std::fs::create_dir_all(&self.out_dir).map_err(|e| trf!("Ordner „{folder}“: {e}", folder = self.out_dir.display(), e = e))?;
        Ok(self.out_dir.clone())
    }

    /// Temperatures of the picture with another emissivity.
    fn temps_with(&mut self, emissivity: f32) -> Vec<f32> {
        if emissivity == self.emission.emissivity {
            return self.temps.clone();
        }
        let lut = self.luts.get(&EmissionSettings { emissivity, ..self.emission });
        self.frame.as_ref().map(|f| f.raw.iter().map(|r| lut.c(*r)).collect()).unwrap_or_default()
    }

    fn frame_size(&self) -> (usize, usize) {
        self.frame.as_ref().map(|f| (f.w, f.h)).unwrap_or((SENSOR_W, SENSOR_H))
    }

    fn add_tool(&mut self, shape: Shape) -> u32 {
        let id = self.next_tool_id;
        self.next_tool_id += 1;
        let prefix = match shape {
            Shape::Spot { .. } => tr("P|Punkt"),
            Shape::Area { .. } => tr("B|Bereich"),
            Shape::Line { .. } => tr("L|Linie"),
            Shape::Circle { .. } => tr("K|Kreis"),
            Shape::Poly { .. } => tr("PG|Polygon"),
            Shape::Delta { .. } => tr("D|Differenz"),
        };
        // lowest free number, so no two tools get the same name
        let n = (1..).find(|n| !self.tools.iter().any(|t| t.name == format!("{prefix}{n}"))).unwrap();
        let color = TOOL_COLORS[(id as usize - 1) % TOOL_COLORS.len()];
        self.tools.push(Tool {
            id,
            name: format!("{prefix}{n}"),
            shape,
            color,
            metrics: [true, false, false],
            in_chart: true,
            hi_on: false,
            hi: 60.0,
            hi_metric: Metric::Max,
            lo_on: false,
            lo: 5.0,
            lo_metric: Metric::Max,
            hi_wait: 0.0,
            lo_wait: 0.0,
            rate: RateLimit::default(),
            in_alarm: false,
            sides: [false; 2],
            fast: [false; 2],
            emissivity: None,
            reading: Reading::default(),
        });
        id // its curves are created on the first sample
    }

    /// Room for another tool? If not, says so.
    fn tool_room(&mut self) -> bool {
        let room = self.tools.len() < MAX_TOOLS;
        if !room {
            self.notice = Some(trf!("Es sind höchstens {MAX_TOOLS} Messwerkzeuge möglich. Bitte zuerst eines löschen.", MAX_TOOLS = MAX_TOOLS));
        }
        room
    }

    fn remove_tool(&mut self, id: u32) {
        if let Some(t) = self.tools.iter().find(|t| t.id == id) {
            let name = t.name.clone();
            self.log(trf!("Messwerkzeug {name} entfernt", name = name));
        }
        // differences that refer to it make no sense without it
        let mut gone = vec![id];
        gone.extend(self.tools.iter().filter(|t| matches!(t.shape, Shape::Delta { a, b } if a == id || b == id)).map(|t| t.id));
        self.tools.retain(|t| !gone.contains(&t.id));
        for k in gone.iter().flat_map(|id| tool_keys(*id)) {
            self.history.hide(k);
        }
        if self.selected_tool.is_some_and(|s| gone.contains(&s)) {
            self.selected_tool = None;
        }
    }

    fn add_demo_tools(&mut self) {
        let p1 = self.add_tool(Shape::Spot { x: 150.0, y: 112.0 });
        self.add_tool(Shape::Spot { x: 218.0, y: 124.0 });
        self.add_tool(Shape::Area { x0: 12.0, y0: 106.0, x1: 76.0, y1: 148.0 });
        let l1 = self.add_tool(Shape::Line { x0: 96.0, y0: 128.0, x1: 246.0, y1: 128.0 });
        if let Some(t) = self.tools.iter_mut().find(|t| t.id == l1) {
            t.metrics = [true, true, true];
        }
        if let Some(t) = self.tools.iter_mut().find(|t| t.id == p1) {
            t.hi_on = true;
            t.hi = 60.0;
        }
    }

    /// Fill the chart with simulated history so the demo shows a curve right away.
    fn prefill_demo_history(&mut self, secs: f64) {
        let mut scene = DemoScene::new();
        let mut t = 0.0;
        while t < secs {
            let f = scene.frame(t);
            let temps: Vec<f32> = f.raw.iter().map(|r| self.lut.c(*r)).collect();
            let stats = frame_stats(&temps, f.w, f.h);
            let mut vals = vec![(KEY_MAX, stats.max), (KEY_MIN, stats.min), (KEY_AVG, stats.mean), (KEY_CENTER, stats.center)];
            let readings = measure_tools(&self.tools, &f, &self.emission, &temps, &mut self.luts);
            for (tool, r) in self.tools.iter().zip(&readings) {
                for (k, name, col, v, vis) in tool_series(tool, r) {
                    self.history.ensure(k, &name, col, tool.is_diff());
                    if let Some(s) = self.history.series.iter_mut().find(|s| s.key == k) {
                        s.visible = vis;
                    }
                    vals.push((k, v));
                }
            }
            self.history.push(t, &vals);
            t += 0.5;
        }
        self.t_offset = secs;
        self.last_sample = secs;
    }

    // ------------------------------------------------------------ sources

    fn stop_source(&mut self) {
        self.cancel_export(tr("die Aufnahme wurde geschlossen"));
        if matches!(self.source, Source::Camera(_)) {
            self.worker.send(CamCmd::Close);
        }
        self.end_event();
        self.end_alarms();
        self.rates.clear();
        self.source = Source::None;
        self.set_frozen(false);
        self.ema = None;
        self.expect_open = false;
        self.outage = None;
        self.offer = None;
        self.camera_cal_back();
        self.chart_zoom = None;
        self.view.reset();
    }

    fn start_demo(&mut self, ctx: &egui::Context) {
        self.stop_source();
        self.source = Source::Demo(DemoSource::start(ctx.clone()));
        self.status = Status::Demo;
        self.log(tr("Demo-Modus gestartet"));
    }

    fn connect_device(&mut self, d: DeviceInfo) {
        self.stop_source();
        self.status = Status::Connecting(d.name.clone());
        self.cam_device = Some(d.clone());
        self.expect_open = true;
        self.worker.send(CamCmd::Open(d));
    }

    /// The camera is gone although nobody disconnected it: keep recordings and curve, look
    /// for it again.
    fn camera_lost(&mut self) {
        self.source = Source::None;
        self.ema = None;
        self.frame_times.clear();
        self.history.push(self.now_s(), &[]); // gap in the curve
        let Some(device) = self.cam_device.clone() else {
            self.status = Status::Lost;
            return;
        };
        self.status = Status::LostSearching;
        self.log(if self.is_recording() {
            tr("⚠ Kamera getrennt – laufende Aufnahmen bleiben offen und gehen weiter, sobald sie wieder da ist")
        } else {
            tr("⚠ Kamera getrennt – sie wird gesucht und wieder verbunden")
        });
        self.expect_open = true;
        self.outage = Some(Outage { device, since: Instant::now(), next_try: Instant::now() + RETRY_EVERY, trying: false });
    }

    fn outage_tick(&mut self, ctx: &egui::Context) {
        let Some(o) = &mut self.outage else { return };
        if !o.trying && Instant::now() >= o.next_try {
            o.trying = true;
            self.worker.send(CamCmd::Reopen(o.device.clone()));
        }
        ctx.request_repaint_after(Duration::from_millis(500));
    }

    fn open_playback(&mut self) {
        let Some(paths) = rfd::FileDialog::new()
            .set_title(tr("Wärmebild-Dateien öffnen (mehrere = Serie)"))
            .add_filter(tr("Wärmebild-Dateien (*.tcraw, *.csv)"), &["tcraw", "csv"])
            .add_filter(tr("Rohdaten (*.tcraw)"), &["tcraw"])
            .add_filter(tr("Temperatur-Tabelle (*.csv)"), &["csv"])
            .set_directory(&self.out_dir)
            .pick_files()
        else {
            return;
        };
        self.open_paths(paths);
    }

    /// Opens .tcraw files (one recording, one photo or a whole series) or CSV tables.
    /// A folder stands for all .tcraw files in it.
    fn open_paths(&mut self, paths: Vec<PathBuf>) {
        let is_ext = |p: &PathBuf, e: &str| p.extension().map(|x| x.to_string_lossy().eq_ignore_ascii_case(e)).unwrap_or(false);
        let mut files = Vec::new();
        for p in paths {
            if p.is_dir() {
                if let Ok(rd) = std::fs::read_dir(&p) {
                    files.extend(rd.flatten().map(|e| e.path()).filter(|q| is_ext(q, "tcraw")));
                }
            } else {
                files.push(p);
            }
        }
        let raws: Vec<PathBuf> = files.iter().filter(|p| is_ext(p, "tcraw")).cloned().collect();
        let csvs: Vec<PathBuf> = files.iter().filter(|p| is_ext(p, "csv")).cloned().collect();
        if raws.is_empty() && csvs.is_empty() {
            self.log(tr("Keine .tcraw- oder .csv-Datei gewählt"));
            return;
        }
        if !raws.is_empty() {
            if !csvs.is_empty() {
                self.log(tr("Rohdaten und CSV gemischt – es werden nur die Rohdaten geöffnet"));
            }
            let label = if raws.len() == 1 {
                Opened::File(raws[0].file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default())
            } else {
                Opened::Series(raws.len())
            };
            let store = if raws.len() == 1 {
                RawReader::open(&raws[0]).map(|r| {
                    let note = r.cut_off.then(|| {
                        if r.packed() {
                            trf!("Die Aufnahme ist unvollständig oder beschädigt: Lesbar sind die ersten {frames}", frames = lang::pictures(r.frames))
                        } else {
                            tr("Die Aufnahme wurde unterbrochen: Das letzte, halbe Bild wird weggelassen").to_string()
                        }
                    });
                    (FrameStore::File(r), note.into_iter().collect())
                })
            } else {
                load_raw_series(&raws)
            };
            match store {
                Ok((store, notes)) => {
                    // of a packed recording more than half a picture can be missing
                    if matches!(&store, FrameStore::File(r) if r.packed()) {
                        self.notice = notes.first().cloned().or(self.notice.take());
                    }
                    for n in notes.iter().take(20) {
                        self.log(format!("⚠ {n}"));
                    }
                    if notes.len() > 20 {
                        self.log(trf!("⚠ … und {n} weitere", n = notes.len() - 20));
                    }
                    // series: first photo was taken when it was saved; a recording ends when its file was last written
                    let mut sorted = raws.clone();
                    sorted.sort();
                    let back = if raws.len() == 1 { store.duration_ms() } else { 0.0 };
                    let (began, offer, cal) = self.read_sidecar(&sorted[0]);
                    self.file_origin = began.or_else(|| file_time(&sorted[0]).map(|t| t - chrono::Duration::milliseconds(back.round() as i64)));
                    self.start_file_source(store, label, cal);
                    if let [one] = &raws[..] {
                        self.mark_noted_alarms(one);
                    }
                    self.offer = offer;
                }
                Err(e) => self.alert(trf!("Öffnen fehlgeschlagen: {e}", e = e)),
            }
        } else {
            // temperatures need the settings they were calculated with → ask first
            self.csv_import = Some(CsvImport { paths: csvs, settings: self.emission });
        }
    }

    fn finish_csv_import(&mut self, imp: CsvImport) {
        let lut = TempLut::build(&imp.settings);
        let mut paths = imp.paths;
        paths.sort();
        let mut frames: Vec<(f64, ThermalFrame)> = Vec::new();
        let mut names = Vec::new();
        for p in &paths {
            let name = p.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
            match load_matrix_csv(p) {
                Ok((w, h, temps)) => {
                    if let Some((_, f0)) = frames.first() {
                        if (f0.w, f0.h) != (w, h) {
                            self.log(trf!("{name}: andere Bildgröße – übersprungen", name = name));
                            continue;
                        }
                    }
                    frames.push((frames.len() as f64 * 1000.0, ThermalFrame { w, h, raw: temps_to_raw(&temps, &lut.table) }));
                    names.push(name);
                }
                Err(e) => self.log(format!("{name}: {e}")),
            }
        }
        if frames.is_empty() {
            return self.alert(tr("Keine der Tabellen ließ sich öffnen – Gründe stehen unter „Ereignisse“"));
        }
        let label = if names.len() == 1 { Opened::File(names[0].clone()) } else { Opened::Tables(names.len()) };
        // show the table with the settings it was saved with; from here on they can be changed
        self.settle_sidecar();
        self.emission = EmissionSettings { cal: self.emission.cal, ..imp.settings };
        self.file_origin = paths.first().and_then(|p| file_time(p));
        self.start_file_source(FrameStore::Memory { frames, names }, label, Some(imp.settings.cal));
    }

    fn start_file_source(&mut self, mut store: FrameStore, name: Opened, cal: Option<crate::calib::Calibration>) {
        self.settle_sidecar();
        self.stop_source();
        self.file_cal(cal);
        if self.file_since.is_none() {
            self.file_since = Some(Instant::now());
            if self.video.is_some() || self.raw_rec.is_some() || self.logger.is_some() || self.interval.active {
                self.log(tr("Laufende Aufnahmen warten, bis wieder ein Live-Bild kommt"));
            }
        }
        self.log(trf!("Geöffnet: {name} ({frames})", name = name, frames = lang::pictures(store.frames())));
        // usually the first; damage at the beginning must not hide the rest
        let first = (0..store.frames().min(1000)).find_map(|i| Some((i, store.read(i).ok()?.1)));
        let index = first.as_ref().map_or(0, |f| f.0);
        if let Some((_, f)) = first {
            self.set_frozen(false);
            self.incoming_from_file(f);
        }
        self.status = Status::Analysis(name.clone());
        self.history.clear();
        self.curve_for = None;
        let multi = store.frames() > 1;
        self.source = Source::Playback(Playback { store, index, playing: false, speed: 1.0, pos_ms: 0.0, shown_ms: 0.0, name });
        if multi {
            self.chart_window = 0.0;
            if let Some((n, e)) = self.compute_curve() {
                self.alert(trf!("Nicht lesbar in dieser Aufnahme: {frames}. Das erste: {e}", frames = lang::pictures(n), e = e));
            }
        }
        // values and colours at once: until the next refresh something may ask for the picture,
        // which can have another size. From far away the automatic range starts right at it.
        (self.cur_lo, self.cur_hi) = (-1e6, 1e6);
        self.use_settings(); // the file can have another calibration
        self.evaluate(true);
    }

    /// Values of an opened file do not belong into a recording begun with the live picture.
    fn waits_for_live(&self, began: Instant) -> bool {
        self.file_since.is_some_and(|t| began <= t)
    }

    /// Shows picture `i` of the opened file.
    fn seek_playback(&mut self, i: usize) {
        let mut nf = None;
        let mut failed = None;
        if let Source::Playback(pb) = &mut self.source {
            // also a damaged one: from there the next can be reached
            pb.index = i;
            match pb.store.read(i) {
                Ok((t, f)) => {
                    (pb.pos_ms, pb.shown_ms) = (t, t);
                    nf = Some(f);
                }
                Err(e) => failed = Some(e),
            }
        }
        if let Some(e) = failed.filter(|e| self.notice.as_ref() != Some(e)) {
            self.alert(e);
        }
        if let Some(f) = nf {
            let was = self.frozen;
            self.frozen = false;
            self.incoming_from_file(f);
            self.frozen = was;
        }
    }

    /// Temperature curve over the whole opened recording or series: Max, Min, Mittel,
    /// Mitte and all measuring tools, evaluated with the current emission settings.
    /// Returns how many of the pictures looked at are unreadable, and why the first is.
    fn compute_curve(&mut self) -> Option<(usize, String)> {
        let Source::Playback(pb) = &mut self.source else { return None };
        let mut unreadable: Option<(usize, String)> = None;
        let n = pb.store.frames();
        let step = (n / 5000).max(1);
        let lut = TempLut::build(&self.emission);
        let mut hist = std::mem::replace(&mut self.history, History::new());
        let marks = std::mem::take(&mut hist.marks);
        hist.clear();
        hist.marks = marks; // the times are those of the recording
        for t in &self.tools {
            for (k, name, col, _, _) in tool_series(t, &t.reading) {
                hist.ensure(k, &name, col, t.is_diff());
            }
        }
        let mut temps = Vec::new();
        let mut i = 0;
        while i < n {
            let read = pb.store.read(i);
            if let Err(e) = &read {
                unreadable.get_or_insert_with(|| (0, e.clone())).0 += 1;
            }
            if let Ok((t_ms, f)) = read {
                temps.clear();
                temps.extend(f.raw.iter().map(|r| lut.c(*r)));
                let st = frame_stats(&temps, f.w, f.h);
                let mut vals = vec![(KEY_MAX, st.max), (KEY_MIN, st.min), (KEY_AVG, st.mean), (KEY_CENTER, st.center)];
                let readings = measure_tools(&self.tools, &f, &self.emission, &temps, &mut self.luts);
                for (t, r) in self.tools.iter().zip(&readings) {
                    vals.extend(tool_series(t, r).into_iter().map(|(k, _, _, v, _)| (k, v)));
                }
                hist.push(t_ms / 1000.0, &vals);
            }
            i += step;
        }
        for t in &self.tools {
            for (k, _, _, _, vis) in tool_series(t, &t.reading) {
                if let Some(s) = hist.series.iter_mut().find(|s| s.key == k) {
                    s.visible = vis;
                }
            }
        }
        self.chart_now = hist.times.last().copied().unwrap_or(0.0);
        self.history = hist;
        self.curve_for = Some(self.curve_key());
        unreadable
    }

    /// What the computed curve depends on; when it changes, the curve is recalculated.
    fn curve_key(&self) -> String {
        let mut k = format!("{:?}", self.emission);
        for t in &self.tools {
            k.push_str(&format!("|{}:{:?}{:?}", t.id, t.shape, t.emissivity));
        }
        // a difference uses the main values, which depend on the chosen Max/Mittel/Min
        if self.tools.iter().any(|t| t.is_diff()) {
            k.push_str(&format!("{:?}", self.tools.iter().map(|t| t.metrics).collect::<Vec<_>>()));
        }
        k
    }

    fn camera_msg(&mut self, msg: CamMsg) {
        self.measure_waiting();
        match msg {
            CamMsg::Devices(list) => {
                self.probing = false;
                let n_th = list.iter().filter(|d| d.thermal).count();
                self.log(trf!("{n} Kamera(s) gefunden, davon {thermal} Wärmebildkamera(s)", n = list.len(), thermal = n_th));
                self.devices = list;
                if let Some((i, d)) = self.devices.iter().enumerate().find(|(_, d)| d.thermal) {
                    self.selected_src = i + 1;
                    if self.auto_connect && matches!(self.source, Source::Demo(_)) {
                        let d = d.clone();
                        self.connect_device(d);
                    }
                } else if matches!(self.source, Source::Demo(_)) {
                    self.status = Status::NoCamera;
                }
            }
            CamMsg::Opened(name) => {
                if !self.expect_open {
                    // cancelled in the meantime (e.g. a file was opened)
                    self.worker.send(CamCmd::Close);
                    return;
                }
                self.expect_open = false;
                self.last_cam_frame = Instant::now();
                self.status = Status::Live(name.clone());
                if let Some(o) = self.outage.take() {
                    self.log(trf!("Kamera wieder verbunden nach {secs} s: {name}", secs = o.since.elapsed().as_secs(), name = lang::camera(&name)));
                } else {
                    self.log(trf!("Kamera verbunden: {name}", name = lang::camera(&name)));
                    self.history.clear();
                }
                self.source = Source::Camera(name);
            }
            CamMsg::StillMissing => {
                if let Some(o) = &mut self.outage {
                    o.trying = false;
                    o.next_try = Instant::now() + RETRY_EVERY;
                }
            }
            CamMsg::Frame(f, at) => {
                self.worker.backlog.taken(&f);
                if matches!(self.source, Source::Camera(_)) {
                    self.last_cam_frame = Instant::now();
                    self.incoming_at(f, at);
                }
            }
            CamMsg::Closed => {
                if matches!(self.source, Source::Camera(_)) {
                    self.camera_lost();
                }
            }
            CamMsg::Error(e) => {
                self.status = Status::Error(e.clone());
                self.log(e);
            }
        }
    }

    fn poll_sources(&mut self, ctx: &egui::Context) {
        // every picture is measured, also those that arrived while the window was busy; after a
        // long wait in several steps, so that the window stays usable
        let begin = Instant::now();
        self.behind = false;
        while let Ok(msg) = self.worker.rx.try_recv() {
            self.camera_msg(msg);
            if begin.elapsed() >= CATCH_UP {
                self.behind = true;
                break;
            }
        }
        self.outage_tick(ctx);
        while !self.behind {
            let Source::Demo(d) = &self.source else { break };
            let Ok((f, at)) = d.rx.try_recv() else { break };
            d.backlog.taken(&f);
            self.measure_waiting();
            self.incoming_at(f, at);
            self.behind = begin.elapsed() >= CATCH_UP;
        }
        if self.behind {
            ctx.request_repaint();
        } else {
            let mut lost = self.worker.backlog.lost();
            if let Source::Demo(d) = &self.source {
                lost += d.backlog.lost();
            }
            if lost > 0 {
                self.alert(trf!("{frames} fehlen in Verlauf und Aufnahmen: Das Fenster stand zu lange still, zum Beispiel wegen eines offenen Dateidialogs.", frames = lang::pictures(lost)));
            }
        }
        // playback
        let dt = ctx.input(|i| i.stable_dt).min(0.2) as f64;
        let mut next: Option<ThermalFrame> = None;
        let mut failed = None;
        if let Source::Playback(p) = &mut self.source {
            if p.playing && !self.frozen {
                p.pos_ms += dt * 1000.0 * p.speed as f64;
                let idx = p.store.index_at(p.pos_ms);
                if idx != p.index {
                    p.index = idx;
                    match p.store.read(idx) {
                        Ok((t, f)) => {
                            p.shown_ms = t;
                            next = Some(f);
                        }
                        Err(e) => {
                            p.playing = false;
                            failed = Some(e);
                        }
                    }
                }
                if p.pos_ms >= p.store.duration_ms() {
                    p.playing = false;
                }
                ctx.request_repaint();
            }
        }
        if let Some(e) = failed {
            self.alert(trf!("Die Aufnahme ist nicht mehr lesbar: {e}", e = e));
        }
        if let Some(f) = next {
            self.incoming_from_file(f);
        }
    }

    /// A frame from an opened file: it was saved already rotated and filtered,
    /// so it is shown exactly as stored (no turning, no noise filter, no re-recording).
    fn incoming_from_file(&mut self, f: ThermalFrame) {
        if self.frozen {
            return;
        }
        self.ema = None;
        self.rates.see(&f);
        self.tools_turn = self.turn(); // the tools belong to this picture, whatever is set
        if let Some(old) = &self.frame {
            if old.w != f.w || old.h != f.h {
                let (w, h) = (f.w as f32, f.h as f32);
                for t in &mut self.tools {
                    clamp_shape(&mut t.shape, w, h);
                }
            }
        }
        self.frame = Some(f);
        self.new_frame = true;
    }

    fn turn(&self) -> Turn {
        (self.rotation, self.flip_h, self.flip_v)
    }

    #[cfg(test)]
    fn incoming(&mut self, raw: ThermalFrame) {
        self.incoming_at(raw, Instant::now());
    }

    /// A new frame from the camera or the demo, which arrived at `now`.
    fn incoming_at(&mut self, raw: ThermalFrame, now: Instant) {
        self.frame_at = now;
        self.frame_times.push_back(now);
        while let Some(f) = self.frame_times.front() {
            if now.duration_since(*f) > Duration::from_secs(1) {
                self.frame_times.pop_front();
            } else {
                break;
            }
        }
        let turned = self.turn();
        self.turn_tools((raw.w, raw.h));
        let f = raw.transformed(self.rotation, self.flip_h, self.flip_v);
        self.view.follow(turned);
        self.file_since = None; // recordings of the live picture go on
        self.event_frame(&f, now);
        self.rates.see(&f);
        // everything goes on behind a still picture; only the window shows the old one
        match self.raw_rec.as_mut().filter(|r| now >= r.started).map(|r| r.push_at((now - r.started).as_secs_f64() * 1000.0, &f)) {
            Some(Ok(true)) => self.raw_settled = false,
            Some(Ok(false)) => self.stop_raw_recording(tr("beendet (Bildgröße geändert)")),
            Some(Err(e)) => {
                let kept = self.raw_rec.take().map(|r| trf!("{frames} in {path}", frames = lang::pictures(r.frames), path = r.path.display())).unwrap_or_default();
                self.alert(trf!("Rohdaten-Aufzeichnung abgebrochen: {e} – gespeichert sind {kept}", e = e, kept = kept));
            }
            _ => {}
        }
        // temporal noise filter on the raw values
        let alpha = match self.noise_filter {
            0 => 1.0,
            1 => 0.5,
            2 => 0.25,
            _ => 0.12,
        };
        let filtered = if alpha >= 1.0 {
            self.ema = None;
            f
        } else {
            let reset = self.ema.as_ref().map(|e| e.len() != f.raw.len()).unwrap_or(true) || self.ema_turned != turned;
            self.ema_turned = turned;
            if reset {
                self.ema = Some(f.raw.iter().map(|v| *v as f32).collect());
            }
            let ema = self.ema.as_mut().unwrap();
            for (e, v) in ema.iter_mut().zip(&f.raw) {
                *e += (*v as f32 - *e) * alpha;
            }
            ThermalFrame { w: f.w, h: f.h, raw: ema.iter().map(|e| e.round() as u16).collect() }
        };
        if let Some(old) = &self.frame {
            if old.w != filtered.w || old.h != filtered.h {
                self.frozen = false; // the tools now belong to the turned picture
                self.still = None;
                let (w, h) = (filtered.w as f32, filtered.h as f32);
                for t in &mut self.tools {
                    clamp_shape(&mut t.shape, w, h);
                }
            }
        }
        self.frame = Some(filtered);
        self.new_frame = true;
    }

    // ------------------------------------------------------------ processing

    fn process(&mut self, ctx: &egui::Context) {
        if self.frame.is_none() {
            self.use_settings();
            return;
        }
        self.measure_waiting();
        if std::mem::take(&mut self.to_capture) {
            // drawing and saving photos takes much longer than measuring: only the newest picture
            self.capture_tick();
        } else {
            self.use_settings();
            self.evaluate(false);
        }
        if self.can.is_some() {
            self.can_tick();
        }
        ctx.request_repaint_after(Duration::from_millis(500));
    }

    /// Tables for the emission values and the palette chosen.
    fn use_settings(&mut self) {
        if self.lut.settings != self.emission {
            self.lut = TempLut::build(&self.emission);
        }
        if self.pal_for != self.palette {
            self.pal_lut = self.palette.lut();
            self.pal_for = self.palette;
        }
    }

    /// Measures the picture that arrived last, if that has not happened yet: values, alarms,
    /// curve and log.
    fn measure_waiting(&mut self) {
        if self.frame.is_none() || !std::mem::take(&mut self.new_frame) {
            return;
        }
        self.use_settings();
        self.evaluate(true);
        self.rate_tick(self.alarm_clock());
        self.alarm_tick(self.alarm_clock());
        self.sample_history();
        self.write_logs();
        self.video_picture();
        self.to_capture = true;
    }

    /// Temperatures, statistics, tool readings and colours of `self.frame`.
    /// `glide`: let the automatic colour range follow slowly (new live picture).
    fn evaluate(&mut self, glide: bool) {
        let Some(f) = self.frame.take() else { return };
        let (w, h) = (f.w, f.h);
        self.temps.clear();
        self.temps.extend(f.raw.iter().map(|r| self.lut.c(*r)));
        self.stats = frame_stats(&self.temps, w, h);
        self.frame = Some(f);
        self.read_tools();
        // colour range
        match self.range_mode {
            RangeMode::Auto => {
                let (mut lo, mut hi) = (self.stats.min, self.stats.max);
                if lo.is_nan() {
                    (lo, hi) = (self.cur_lo, self.cur_hi); // nothing has a value
                } else if hi - lo < 2.0 {
                    let m = (hi + lo) / 2.0;
                    lo = m - 1.0;
                    hi = m + 1.0;
                }
                if glide || self.in_still {
                    let k = if self.in_still { 1.0 } else { 0.35 };
                    self.cur_lo += (lo - self.cur_lo) * k;
                    self.cur_hi += (hi - self.cur_hi) * k;
                    if (self.cur_lo - lo).abs() > 30.0 || (self.cur_hi - hi).abs() > 30.0 {
                        self.cur_lo = lo;
                        self.cur_hi = hi;
                    }
                }
            }
            RangeMode::Manual => {
                self.cur_lo = self.man_lo.min(self.man_hi - 0.5);
                self.cur_hi = self.man_hi.max(self.man_lo + 0.5);
            }
        }
        let (lo, hi) = (self.cur_lo, self.cur_hi);
        let scale = 255.0 / (hi - lo).max(0.01);
        self.view_lut = if self.spread { crate::thermal::spread_colors(&self.pal_lut, &self.temps, lo, hi) } else { self.pal_lut.clone() };
        let (iso_from, iso_to) = self.iso_limits();
        self.colors.clear();
        for &t in &self.temps {
            let idx = ((t - lo) * scale).clamp(0.0, 255.0) as usize;
            let mut c = self.view_lut[idx];
            if self.iso_on && self.iso_mode.hit(iso_from, iso_to, t) {
                c = self.iso_color;
            }
            self.colors.push(c);
        }
    }

    /// The range of the picture as a fixed one.
    fn keep_range(&mut self) {
        if self.stats.min.is_finite() {
            self.man_lo = (self.stats.min * 2.0).floor() / 2.0;
            self.man_hi = (self.stats.max * 2.0).ceil() / 2.0;
        }
        self.range_mode = RangeMode::Manual;
    }

    fn upload_picture(&mut self, ctx: &egui::Context) {
        let (w, h) = self.frame_size();
        if self.colors.len() != w * h {
            return;
        }
        let img = ColorImage::new([w, h], self.colors.clone());
        let opts = if self.smooth_view { TextureOptions::LINEAR } else { TextureOptions::NEAREST };
        match &mut self.texture {
            Some(tex) => tex.set(img, opts),
            None => self.texture = Some(ctx.load_texture("waermebild", img, opts)),
        }
    }

    // ------------------------------------------------------------ still picture

    /// Stops or continues the display. Measuring, alarms and recordings always go on.
    fn set_frozen(&mut self, on: bool) {
        let time = self.picture_time();
        self.frozen = on;
        self.still = None;
        if on && matches!(self.source, Source::Camera(_) | Source::Demo(_)) {
            self.still = self.frame.clone().map(|frame| Still { frame, time });
        }
    }

    /// Puts the still picture in the place of the live one while the window is drawn.
    fn show_still(&mut self) -> Option<Live> {
        let frame = self.still.as_ref().filter(|_| self.frozen)?.frame.clone();
        let live = Live {
            frame: self.frame.replace(frame),
            temps: std::mem::take(&mut self.temps),
            stats: self.stats,
            colors: std::mem::take(&mut self.colors),
            lut: std::mem::take(&mut self.view_lut),
            range: (self.cur_lo, self.cur_hi),
        };
        self.in_still = true;
        self.evaluate(false);
        Some(live)
    }

    fn back_to_live(&mut self, live: Option<Live>) {
        self.in_still = false;
        let Some(l) = live else { return };
        if matches!(self.source, Source::Playback(_)) {
            return; // a file was opened meanwhile: its picture is already in place
        }
        self.frame = l.frame;
        self.temps = l.temps;
        self.stats = l.stats;
        self.colors = l.colors;
        self.view_lut = l.lut;
        (self.cur_lo, self.cur_hi) = l.range;
        self.read_tools();
    }

    fn read_tools(&mut self) {
        let Some(f) = &self.frame else { return };
        let readings = measure_tools(&self.tools, f, &self.emission, &self.temps, &mut self.luts);
        for (t, r) in self.tools.iter_mut().zip(readings) {
            t.reading = r;
            let v = alarm::violations(t);
            t.sides = [true, false].map(|over| v[!over as usize].is_some() && (t.wait(over) <= 0.0 || self.alarms.is_open(t.id, over)));
            t.fast = [true, false].map(|up| self.alarms.is_fast(t.id, up));
            t.in_alarm = t.sides.contains(&true) || t.fast.contains(&true);
        }
    }

    /// When the picture on display was taken.
    fn picture_time(&self) -> chrono::DateTime<chrono::Local> {
        match (&self.still, &self.source, self.file_origin) {
            (Some(s), _, _) if self.in_still => s.time,
            (_, Source::Playback(pb), Some(o)) => o + chrono::Duration::milliseconds(pb.shown_ms.round() as i64),
            // it can have waited, or be the last one before the camera was lost
            (_, Source::Camera(_) | Source::Demo(_), _) => clock_at(self.frame_at),
            (_, Source::None, _) if self.outage.is_some() => clock_at(self.frame_at),
            _ => chrono::Local::now(),
        }
    }

    fn sample_history(&mut self) {
        // opened files get their curve from compute_curve(), not from wall-clock time
        if let Source::Playback(pb) = &self.source {
            if pb.store.frames() > 1 {
                return;
            }
        }
        let now = self.measured_at().saturating_duration_since(self.t0).as_secs_f64() + self.t_offset;
        if now - self.last_sample < self.sample_every {
            return;
        }
        self.last_sample = now;
        let mut vals = vec![
            (KEY_MAX, self.stats.max),
            (KEY_MIN, self.stats.min),
            (KEY_AVG, self.stats.mean),
            (KEY_CENTER, self.stats.center),
        ];
        for t in &self.tools {
            for (k, name, col, v, vis) in tool_series(t, &t.reading) {
                self.history.ensure(k, &name, col, t.is_diff());
                if let Some(s) = self.history.series.iter_mut().find(|s| s.key == k) {
                    s.visible = vis;
                }
                vals.push((k, v));
            }
        }
        let before = self.history.thinned.map(|t| t.1);
        self.history.push(now, &vals);
        let after = self.history.thinned.map(|t| t.1);
        if let Some(s) = after.filter(|_| after != before) {
            self.log(trf!("Langer Verlauf: Ältere Werte sind ab jetzt verdichtet, je {time} bleiben der kleinste und der größte", time = crate::chart::fmt_section(s)));
        }
    }

    /// Columns of a table that begins now.
    fn csv_ids(&self) -> Columns {
        let ids = self.tools.iter().map(|t| (t.id, if t.shape.single() { 1 } else { 3 })).collect();
        Columns { ids, unit: self.unit, style: self.csv_style() }
    }

    fn csv_header(&self, ids: &Columns) -> Vec<String> {
        lang::neutral(|| self.csv_header_text(ids))
    }

    fn csv_header_text(&self, ids: &Columns) -> Vec<String> {
        let u = ids.unit.label();
        let mut h = vec![
            "Zeit".to_string(),
            "Millisekunden".to_string(),
            format!("Max [{u}]"),
            format!("Min [{u}]"),
            format!("Mittel [{u}]"),
            format!("Mitte [{u}]"),
        ];
        for (id, _) in ids.iter() {
            if let Some(t) = self.tools.iter().find(|t| t.id == *id) {
                let (n, u) = (t.title(), t.unit(ids.unit));
                if t.shape.single() {
                    h.push(ids.style.text(&format!("{n} [{u}]")));
                } else {
                    h.extend(["Max", "Mittel", "Min"].map(|m| ids.style.text(&format!("{n} {m} [{u}]"))));
                }
            }
        }
        h.push("Emissionsgrad".to_string());
        h
    }

    fn csv_row(&self, ids: &Columns, started: Instant) -> Vec<String> {
        let (st, u) = (ids.style, ids.unit);
        let n = |c: f32| st.num(u.from_c(c), 2);
        let at = self.measured_at();
        let mut r = vec![
            clock_at(at).format("%Y-%m-%d %H:%M:%S%.3f").to_string(),
            format!("{}", at.saturating_duration_since(started).as_millis()),
            n(self.stats.max),
            n(self.stats.min),
            n(self.stats.mean),
            n(self.stats.center),
        ];
        for (id, cells) in ids.iter() {
            if let Some(t) = self.tools.iter().find(|t| t.id == *id) {
                if t.shape.single() {
                    r.push(st.num(t.conv(u, t.reading.value), 2));
                } else {
                    r.extend([t.reading.max, t.reading.avg, t.reading.min].map(n));
                }
            } else {
                // deleted meanwhile: keep the other columns in place
                r.extend(vec![String::new(); *cells]);
            }
        }
        r.push(st.num(self.emission.emissivity, 2));
        r
    }

    fn write_logs(&mut self) {
        let now = self.measured_at();
        let due = match self.last_log {
            None => true,
            Some(t) => now.saturating_duration_since(t).as_secs_f32() >= self.log_every,
        };
        if due {
            // pictures from before the start can still have been waiting
            let row = self.logger.as_ref().filter(|(lg, _)| now >= lg.started && !self.waits_for_live(lg.started)).map(|(lg, ids)| self.csv_row(ids, lg.started));
            let mut r = Ok(());
            if let (Some(row), Some((lg, ids))) = (row, &mut self.logger) {
                r = lg.row(&row, &ids.style);
                self.last_log = Some(now);
            }
            if let Err(e) = r {
                self.logger = None;
                self.alert(trf!("Temperatur-Protokoll abgebrochen: {e}", e = e));
            }
        }
    }

    fn marks(&self) -> Vec<Mark> {
        let mut m = self.tool_marks();
        if self.show_center {
            let (w, h) = self.frame_size();
            m.push(Mark::Cross { x: (w / 2) as f32, y: (h / 2) as f32, color: Color32::WHITE });
        }
        if self.show_max && self.stats.max.is_finite() {
            m.push(Mark::Cross { x: self.stats.max_pos.0 as f32, y: self.stats.max_pos.1 as f32, color: HOT });
        }
        if self.show_min && self.stats.min.is_finite() {
            m.push(Mark::Cross { x: self.stats.min_pos.0 as f32, y: self.stats.min_pos.1 as f32, color: COLD });
        }
        m
    }

    fn tool_marks(&self) -> Vec<Mark> {
        let mut m = Vec::new();
        for t in &self.tools {
            match t.shape {
                Shape::Spot { x, y } => m.push(Mark::Cross { x, y, color: t.color }),
                Shape::Area { x0, y0, x1, y1 } => m.push(Mark::Rect { x0, y0, x1, y1, color: t.color }),
                Shape::Line { x0, y0, x1, y1 } => m.push(Mark::Line { x0, y0, x1, y1, color: t.color }),
                Shape::Circle { cx, cy, r } => {
                    let pts = (0..48).map(|i| {
                        let a = i as f32 / 48.0 * std::f32::consts::TAU;
                        (cx + r * a.cos(), cy + r * a.sin())
                    });
                    m.push(Mark::Poly { pts: pts.collect(), color: t.color });
                }
                Shape::Poly { .. } => m.push(Mark::Poly { pts: t.shape.corners().to_vec(), color: t.color }),
                Shape::Delta { .. } => {}
            }
        }
        m
    }

    /// Limits of the isotherm; without a dew point nothing is marked.
    fn iso_limits(&self) -> (f32, f32) {
        match self.iso_mode {
            IsoMode::Dew => (self.iso_above, self.emission.dew_point().map_or(f32::NEG_INFINITY, |d| d + self.iso_margin)),
            _ => (self.iso_above, self.iso_to),
        }
    }

    /// „11,1 °C“, or why there is none.
    fn dew_text(&self) -> String {
        self.emission.dew_point().map_or_else(|| tr("nicht bestimmbar (Luft −45 bis 60 °C, Feuchte ab 1 %)").into(), |d| fmt_t(d, self.unit))
    }

    fn iso_text(&self) -> String {
        let (a, b) = self.iso_limits();
        let (a, b) = (fmt_t(a, self.unit), fmt_t(b, self.unit));
        match self.iso_mode {
            IsoMode::Above => trf!("ab {a}", a = a),
            IsoMode::Below => trf!("bis {b}", b = b),
            IsoMode::Between => trf!("{a} bis {b}", a = a, b = b),
            IsoMode::Dew if self.emission.dew_point().is_none() => tr("Taupunkt").into(),
            IsoMode::Dew => trf!("bis {b} (Taupunkt)", b = b),
        }
    }

    /// Where the label of a difference goes: halfway between its two tools.
    fn delta_middle(&self, t: &Tool) -> Option<(f32, f32)> {
        let Shape::Delta { a, b } = t.shape else { return None };
        let mid = |id: u32| {
            let (x0, y0, x1, y1) = self.tools.iter().find(|t| t.id == id)?.shape.bbox();
            Some(((x0 + x1) / 2.0, (y0 + y1) / 2.0))
        };
        let (p, q) = (mid(a)?, mid(b)?);
        Some(((p.0 + q.0) / 2.0, (p.1 + q.1) / 2.0))
    }

    fn tool_name(&self, id: u32) -> &str {
        self.tools.iter().find(|t| t.id == id).map(|t| t.name.as_str()).unwrap_or("?")
    }

    // ------------------------------------------------------------ CAN bus

    /// Signals in bus order with their current values (°C): Max, Min, Mitte, Mittel of
    /// the whole picture, then every tool (points one value, areas/lines Max, Mittel, Min).
    fn can_signals(&self) -> (Vec<Signal>, Vec<f32>) {
        lang::neutral(|| self.can_signals_text())
    }

    fn can_signals_text(&self) -> (Vec<Signal>, Vec<f32>) {
        let mut used = Vec::new();
        let mut sig = Vec::new();
        let mut val = Vec::new();
        let mut add = |raw: &str, comment: String, v: f32, sig: &mut Vec<Signal>, val: &mut Vec<f32>| {
            sig.push(Signal { name: can::dbc_name(raw, &mut used), comment });
            val.push(v);
        };
        add("Bild_Max", "Hoechste Temperatur im Bild".into(), self.stats.max, &mut sig, &mut val);
        add("Bild_Min", "Niedrigste Temperatur im Bild".into(), self.stats.min, &mut sig, &mut val);
        add("Bild_Mitte", "Temperatur in der Bildmitte".into(), self.stats.center, &mut sig, &mut val);
        add("Bild_Mittel", "Mittelwert des ganzen Bildes".into(), self.stats.mean, &mut sig, &mut val);
        for t in &self.tools {
            match t.shape {
                Shape::Spot { x, y } => add(&t.name, format!("Messpunkt {} (x {}, y {})", t.name, x as i32, y as i32), t.reading.value, &mut sig, &mut val),
                Shape::Delta { a, b } => {
                    let c = format!("Differenz {} minus {} in K", self.tool_name(a), self.tool_name(b));
                    add(&t.name, c, t.reading.value, &mut sig, &mut val)
                }
                _ => {
                    let (x0, y0, x1, y1) = t.shape.bbox();
                    let pos = format!("{} {} ({} {} – {} {})", t.kind_name(), t.name, x0 as i32, y0 as i32, x1 as i32, y1 as i32);
                    add(&format!("{}_Max", t.name), format!("{pos}: Maximum"), t.reading.max, &mut sig, &mut val);
                    add(&format!("{}_Mittel", t.name), format!("{pos}: Mittelwert"), t.reading.avg, &mut sig, &mut val);
                    add(&format!("{}_Min", t.name), format!("{pos}: Minimum"), t.reading.min, &mut sig, &mut val);
                }
            }
        }
        // the last picture must not look like a live value on the bus
        let silent = matches!(self.source, Source::Camera(_)) && self.last_cam_frame.elapsed() >= NO_PICTURE;
        if silent || matches!(self.source, Source::None) {
            val.fill(f32::NAN);
        }
        (sig, val)
    }

    fn can_layout(&self) -> Vec<Message> {
        can::layout(&self.can_signals().0, self.can_base_id)
    }

    /// Identifies a layout, to warn when the exported DBC no longer matches.
    fn can_layout_key(&self) -> String {
        let mut k = format!("{:X}:{}:{}", self.can_base_id, self.can_extended, self.can_cycle_ms);
        for m in self.can_layout() {
            k.push_str(&format!("|{:X}", m.id));
            for s in &m.signals {
                k.push(',');
                k.push_str(&s.name);
            }
        }
        k
    }

    /// Highest ID allowed for the base ID with the current number of messages.
    fn can_id_problem(&self) -> Option<String> {
        let n = self.can_layout().len().max(1) as u32;
        let max = if self.can_extended { 0x1FFF_FFFF } else { 0x7FF };
        (self.can_base_id + n - 1 > max).then(|| trf!("Basis-ID zu hoch: {n} Botschaften brauchen IDs bis 0x{top} (erlaubt bis 0x{limit})", n = n, top = format!("{:X}", self.can_base_id + n - 1), limit = format!("{:X}", max)))
    }

    fn toggle_can(&mut self) {
        if self.can.take().is_some() {
            self.log(tr("CAN-Ausgabe beendet"));
            return;
        }
        if let Some(p) = self.can_id_problem() {
            return self.log(p);
        }
        let cfg = CanConfig {
            channel: self.can_channel,
            baud: self.can_baud,
            base_id: self.can_base_id,
            extended: self.can_extended,
            cycle_ms: self.can_cycle_ms,
        };
        match CanSender::start(cfg) {
            Ok(c) => {
                self.log(trf!("CAN-Ausgabe gestartet: PCAN-USB {channel}, {kbit} kBit/s, ab ID 0x{id}, alle {ms} ms", channel = self.can_channel, kbit = self.can_baud / 1000, id = format!("{:X}", self.can_base_id), ms = self.can_cycle_ms));
                if self.can_exported.as_deref() != Some(self.can_layout_key().as_str()) {
                    self.log(tr("Hinweis: Die DBC-Datei passt nicht zur aktuellen Belegung – bitte neu exportieren"));
                }
                self.can = Some(c);
                self.can_tick();
            }
            Err(e) => self.log(trf!("CAN-Ausgabe fehlgeschlagen: {e}", e = e)),
        }
    }

    /// Hands the current values to the sender thread.
    fn can_tick(&mut self) {
        let (sig, val) = self.can_signals();
        let msgs = can::layout(&sig, self.can_base_id);
        if let Some(c) = &self.can {
            c.update(&msgs, &val);
        }
    }

    fn export_dbc(&mut self) {
        if let Some(p) = self.can_id_problem() {
            return self.log(p);
        }
        let Some(path) = rfd::FileDialog::new()
            .set_title(tr("DBC-Datei speichern"))
            .add_filter(tr("CAN-Datenbank (*.dbc)"), &["dbc"])
            .set_directory(&self.out_dir)
            .set_file_name("waermebild_studio.dbc")
            .save_file()
        else {
            return;
        };
        let text = can::dbc(&self.can_layout(), self.can_extended, self.can_cycle_ms);
        match std::fs::write(&path, text) {
            Ok(()) => {
                self.can_exported = Some(self.can_layout_key());
                self.log(trf!("DBC gespeichert: {path}", path = path.display()));
            }
            Err(e) => self.log(trf!("DBC speichern fehlgeschlagen: {e}", e = e)),
        }
    }

    fn tab_can(&mut self, ui: &mut egui::Ui) {
        section(ui, tr("CAN-Bus (PEAK PCAN-USB)"));
        let running = self.can.is_some();
        ui.add_enabled_ui(!running, |ui| {
            egui::Grid::new("can_cfg").num_columns(2).spacing([10.0, 8.0]).show(ui, |ui| {
                ui.label(tr("Kanal"));
                egui::ComboBox::from_id_salt("can_ch").width(130.0).selected_text(format!("PCAN-USB {}", self.can_channel)).show_ui(ui, |ui| {
                    for c in 1..=8u8 {
                        ui.selectable_value(&mut self.can_channel, c, format!("PCAN-USB {c}"));
                    }
                });
                ui.end_row();
                ui.label(tr("Baudrate"));
                egui::ComboBox::from_id_salt("can_baud").width(130.0).selected_text(trf!("{kbit} kBit/s", kbit = self.can_baud / 1000)).show_ui(ui, |ui| {
                    for (b, _) in can::BAUDRATES {
                        ui.selectable_value(&mut self.can_baud, *b, trf!("{kbit} kBit/s", kbit = b / 1000));
                    }
                });
                ui.end_row();
                ui.label(tr("Basis-ID (hex)"));
                ui.horizontal(|ui| {
                    ui.label("0x");
                    let r = ui.add(egui::TextEdit::singleline(&mut self.can_id_text).desired_width(80.0).char_limit(8));
                    if r.changed() {
                        if let Ok(v) = u32::from_str_radix(self.can_id_text.trim(), 16) {
                            self.can_base_id = v;
                        }
                    }
                    if r.lost_focus() {
                        self.can_id_text = format!("{:X}", self.can_base_id);
                    }
                });
                ui.end_row();
                ui.label(tr("ID-Format"));
                ui.checkbox(&mut self.can_extended, tr("Extended (29 Bit)"));
                ui.end_row();
                ui.label(tr("Zykluszeit"));
                ui.add(egui::DragValue::new(&mut self.can_cycle_ms).range(10..=10000).speed(1.0).suffix(" ms"));
                ui.end_row();
            });
        });
        if let Some(p) = self.can_id_problem() {
            ui.label(RichText::new(p).small().color(colors().error));
        }
        let t = if let Some(c) = &self.can { trf!("⏹ CAN-Ausgabe beenden ({n} gesendet)", n = c.sent()) } else { tr("🚌 CAN-Ausgabe starten").into() };
        if ui.add(big_button(&t, running)).clicked() {
            self.toggle_can();
        }
        if let Some(c) = &self.can {
            if c.errors() > 0 {
                ui.label(RichText::new(trf!("{n} Sendefehler – zuletzt: {last}", n = c.errors(), last = c.last_error())).small().color(colors().error));
            }
        }

        section(ui, tr("Belegung"));
        let msgs = self.can_layout();
        egui::Grid::new("can_layout").num_columns(2).striped(true).spacing([10.0, 4.0]).show(ui, |ui| {
            for m in &msgs {
                ui.label(RichText::new(format!("0x{:X}", m.id)).monospace().strong());
                let names: Vec<&str> = m.signals.iter().map(|s| s.name.as_str()).collect();
                ui.label(RichText::new(names.join(", ")).small());
                ui.end_row();
            }
        });
        ui.label(
            RichText::new(tr("Je Botschaft 8 Byte = 4 Werte, signed 16 Bit, Intel (Little Endian), Faktor 0,1, Einheit °C (unabhängig von der Anzeige-Einheit). 0x8000 = kein Wert. Punkte belegen einen Wert, Bereiche und Linien drei (Max, Mittel, Min). Differenzen haben die Einheit K. Auch bei Standbild werden die Live-Werte gesendet."))
                .small()
                .color(colors().muted),
        );

        section(ui, tr("DBC-Datei"));
        let fresh = self.can_exported.as_deref() == Some(self.can_layout_key().as_str());
        if ui.button(tr("💾 DBC exportieren …")).clicked() {
            self.export_dbc();
        }
        if !fresh {
            ui.label(
                RichText::new(if self.can_exported.is_some() {
                    tr("Belegung geändert (Messwerkzeuge, ID oder Zykluszeit) – DBC bitte neu exportieren.")
                } else {
                    tr("Noch nicht exportiert.")
                })
                .small()
                .color(colors().accent),
            );
        } else {
            ui.label(RichText::new(tr("DBC passt zur aktuellen Belegung.")).small().color(colors().ok));
        }
        ui.label(RichText::new(tr("Tipp: Messwerkzeuge erst setzen, dann DBC exportieren. Hinzufügen, Löschen oder Umbenennen verschiebt die Belegung.")).small().color(colors().muted));
    }

    // ------------------------------------------------------------ network stream

    fn toggle_stream(&mut self) {
        if self.stream.take().is_some() {
            self.log(tr("Netzwerk-Stream beendet"));
            return;
        }
        match StreamServer::start(self.stream_port, self.stream_network, self.egui_ctx.clone()) {
            Ok(s) => {
                s.set_password(self.remote_password());
                let url = s.urls().first().cloned().unwrap_or_default();
                self.log(trf!("Netzwerk-Stream gestartet: {url}", url = url));
                self.stream = Some(s);
                self.stream_last = None;
            }
            Err(e) => self.log(trf!("Netzwerk-Stream fehlgeschlagen: {e}", e = e)),
        }
    }

    /// Current values for the web page (/werte.json).
    /// Texts in it stay German, whatever is chosen: other programs may read them, and the web
    /// pages translate them themselves.
    fn stream_json(&self) -> String {
        lang::neutral(|| self.stream_json_text())
    }

    fn stream_json_text(&self) -> String {
        let u = self.unit;
        let n = |c: f32| json_num(u.from_c(c));
        let mut tools = Vec::new();
        for t in &self.tools {
            let vals: Vec<String> = match t.shape {
                _ if t.shape.single() => vec![format!("\"Wert\":{}", json_num(t.conv(u, t.reading.value)))],
                _ => Metric::ALL
                    .iter()
                    .enumerate()
                    .filter(|(i, _)| t.metrics[*i])
                    .map(|(_, m)| format!("{}:{}", json_str(m.short()), n(metric_value(*m, &t.reading))))
                    .collect(),
            };
            let c = t.color;
            tools.push(format!(
                "{{\"name\":{},\"art\":{},\"farbe\":\"#{:02x}{:02x}{:02x}\",\"alarm\":{},\"alarm_text\":{},\"einheit\":{},\"werte\":{{{}}}}}",
                json_str(&t.name),
                json_str(t.kind_name()),
                c.r(),
                c.g(),
                c.b(),
                t.in_alarm,
                json_str(&t.alarm_text(u)),
                json_str(t.unit(u)),
                vals.join(",")
            ));
        }
        let quelle = match &self.source {
            Source::Camera(name) => format!("Live: {name}"),
            Source::Demo(_) => "Demo".to_string(),
            Source::Playback(pb) => format!("Datei: {}", pb.name),
            Source::None => "keine Quelle".to_string(),
        };
        format!(
            "{{\"zeit\":{},\"einheit\":{},\"max\":{},\"min\":{},\"mitte\":{},\"mittel\":{},\"emission\":{},\"quelle\":{},\"werkzeuge\":[{}]}}",
            json_str(&self.picture_time().format("%d.%m.%Y %H:%M:%S").to_string()),
            json_str(u.label()),
            n(self.stats.max),
            n(self.stats.min),
            n(self.stats.center),
            n(self.stats.mean),
            json_num(self.emission.emissivity),
            json_str(&quelle),
            tools.join(",")
        )
    }

    /// Settings and tools for the control page (/api/zustand).
    fn remote_state_json(&self) -> String {
        lang::neutral(|| self.remote_state_text())
    }

    fn remote_state_text(&self) -> String {
        let u = self.unit;
        let (w, h) = self.frame_size();
        let b = |v: bool| if v { "true" } else { "false" };
        let f = |v: f32| json_num(v);
        let pal_idx = Palette::ALL.iter().position(|p| *p == self.palette).unwrap_or(0);
        let paletten: Vec<String> = Palette::ALL.iter().map(|p| json_str(p.name())).collect();
        let materialien: Vec<String> = self.materials().iter().map(|(n, e)| format!("[{},{}]", json_str(n), f(*e))).collect();
        let einheit = match u {
            TempUnit::Celsius => "C",
            TempUnit::Fahrenheit => "F",
            TempUnit::Kelvin => "K",
        };
        let e = &self.emission;
        let einstellungen = format!(
            "{{\"palette\":\"{}\",\"bereich\":\"{}\",\"von\":{},\"bis\":{},\"iso\":{},\"iso_ab\":{},\"iso_art\":{},\"iso_bis\":{},\"weich\":{},\"rauschen\":\"{}\",\"drehung\":\"{}\",\"spiegel_h\":{},\"spiegel_v\":{},\"max\":{},\"min\":{},\"mitte\":{},\"standbild\":{},\"einheit\":\"{}\",\"e\":{},\"refl\":{},\"luft\":{},\"abstand\":{},\"feuchte\":{},\"offset\":{},\"foto_groesse\":\"{}\",\"intervall_alle\":{},\"intervall_anzahl\":{}}}",
            pal_idx,
            if self.range_mode == RangeMode::Auto { "auto" } else { "fest" },
            f(self.man_lo),
            f(self.man_hi),
            b(self.iso_on),
            f(self.iso_above),
            json_str(self.iso_mode.key()),
            f(self.iso_to),
            b(self.smooth_view),
            self.noise_filter,
            self.rotation,
            b(self.flip_h),
            b(self.flip_v),
            b(self.show_max),
            b(self.show_min),
            b(self.show_center),
            b(self.frozen),
            einheit,
            f(e.emissivity),
            f(e.reflected_c),
            f(e.ambient_c),
            f(e.distance_m),
            json_num((e.humidity * 100.0).round()),
            f(e.offset_c),
            self.photo_scale,
            f(self.interval.every_s),
            self.interval.max_count
        );
        let mut tools = Vec::new();
        for t in &self.tools {
            let details = match t.shape {
                Shape::Spot { x, y } => format!("Position {} / {}", x as i32, y as i32),
                Shape::Delta { a, b } => format!("{} minus {}", self.tool_name(a), self.tool_name(b)),
                _ => format!(
                    "Max {} · Ø {} · Min {}",
                    fmt_t(t.reading.max, u),
                    fmt_t(t.reading.avg, u),
                    fmt_t(t.reading.min, u)
                ),
            };
            let c = t.color;
            tools.push(format!(
                "{{\"id\":{},\"name\":{},\"art\":{},\"farbe\":\"#{:02x}{:02x}{:02x}\",\"metriken\":[{},{},{}],\"verlauf\":{},\"hi_an\":{},\"hi\":{},\"hi_wert\":\"{}\",\"lo_an\":{},\"lo\":{},\"lo_wert\":\"{}\",\"wert\":{},\"details\":{},\"alarm\":{}}}",
                t.id,
                json_str(&t.name),
                json_str(t.kind_name()),
                c.r(),
                c.g(),
                c.b(),
                b(t.metrics[0]),
                b(t.metrics[1]),
                b(t.metrics[2]),
                b(t.in_chart),
                b(t.hi_on),
                f(t.hi),
                t.hi_metric.key(),
                b(t.lo_on),
                f(t.lo),
                t.lo_metric.key(),
                json_str(&t.fmt(tool_value(t), u)),
                json_str(&details),
                b(t.in_alarm)
            ));
        }
        let ereignisse: Vec<String> = self.events.iter().take(12).map(|e| json_str(e)).collect();
        let quelle = match &self.source {
            Source::Camera(name) => format!("Live: {name}"),
            Source::Demo(_) => "Demo".to_string(),
            Source::Playback(pb) => format!("Datei: {}", pb.name),
            Source::None => "keine Quelle".to_string(),
        };
        format!(
            "{{\"zeit\":{},\"quelle\":{},\"breite\":{},\"hoehe\":{},\"skalierung\":{},\"einheit\":{},\"werte\":{{\"max\":{},\"min\":{},\"mitte\":{},\"mittel\":{}}},\"paletten\":[{}],\"materialien\":[{}],\"einstellungen\":{},\"werkzeuge\":[{}],\"aufnahme\":{{\"video\":{},\"intervall\":{},\"intervall_zaehler\":{},\"rohdaten\":{},\"protokoll\":{}}},\"ereignisse\":[{}]}}",
            json_str(&chrono::Local::now().format("%d.%m.%Y %H:%M:%S").to_string()),
            json_str(&quelle),
            w,
            h,
            self.stream_scale.max(1),
            json_str(u.label()),
            json_num(u.from_c(self.stats.max)),
            json_num(u.from_c(self.stats.min)),
            json_num(u.from_c(self.stats.center)),
            json_num(u.from_c(self.stats.mean)),
            paletten.join(","),
            materialien.join(","),
            einstellungen,
            tools.join(","),
            b(self.video.is_some()),
            b(self.interval.active),
            self.interval.count,
            b(self.raw_rec.is_some()),
            b(self.logger.is_some()),
            ereignisse.join(",")
        )
    }

    /// Carries out a command from the control page.
    fn apply_command(&mut self, c: Command) {
        let (w, h) = self.frame_size();
        match c.action.as_str() {
            "set" => {
                let key = c.get("key").unwrap_or("").to_string();
                let num = c.num("value");
                let on = c.flag("value").unwrap_or(false);
                let val = c.get("value").unwrap_or("");
                match (key.as_str(), num) {
                    ("palette", Some(v)) => {
                        if let Some(p) = Palette::ALL.get(v as usize) {
                            self.palette = *p;
                        }
                    }
                    ("bereich", _) => self.range_mode = if val == "fest" { RangeMode::Manual } else { RangeMode::Auto },
                    ("von", Some(v)) => self.man_lo = v.clamp(-50.0, 600.0),
                    ("bis", Some(v)) => self.man_hi = v.clamp(-50.0, 600.0),
                    ("iso", _) => self.iso_on = on,
                    ("iso_ab", Some(v)) => self.iso_above = v.clamp(-50.0, 600.0),
                    ("iso_art", _) => self.iso_mode = IsoMode::from_key(val).unwrap_or(self.iso_mode),
                    ("iso_bis", Some(v)) => self.iso_to = v.clamp(-50.0, 600.0),
                    ("weich", _) => self.smooth_view = on,
                    ("rauschen", Some(v)) => self.noise_filter = (v as u8).min(3),
                    ("drehung", Some(v)) => self.rotation = (v as u8) % 4,
                    ("spiegel_h", _) => self.flip_h = on,
                    ("spiegel_v", _) => self.flip_v = on,
                    ("max", _) => self.show_max = on,
                    ("min", _) => self.show_min = on,
                    ("mitte", _) => self.show_center = on,
                    ("einheit", _) => {
                        self.unit = match val {
                            "F" => TempUnit::Fahrenheit,
                            "K" => TempUnit::Kelvin,
                            _ => TempUnit::Celsius,
                        }
                    }
                    ("e", Some(v)) => self.emission.emissivity = v.clamp(0.01, 1.0),
                    ("refl", Some(v)) => self.emission.reflected_c = v.clamp(-50.0, 600.0),
                    ("luft", Some(v)) => self.emission.ambient_c = v.clamp(-50.0, 100.0),
                    ("abstand", Some(v)) => self.emission.distance_m = v.clamp(0.0, 100.0),
                    ("feuchte", Some(v)) => self.emission.humidity = (v / 100.0).clamp(0.0, 1.0),
                    ("offset", Some(v)) => self.emission.offset_c = v.clamp(-20.0, 20.0),
                    ("foto_groesse", Some(v)) => {
                        if [1, 2, 4, 6].contains(&(v as u32)) {
                            self.photo_scale = v as u32;
                        }
                    }
                    ("intervall_alle", Some(v)) => self.interval.every_s = v.clamp(0.5, 86400.0),
                    ("intervall_anzahl", Some(v)) => self.interval.max_count = v.clamp(0.0, 100000.0) as u32,
                    _ => {}
                }
            }
            "bereich_uebernehmen" => self.keep_range(),
            "emission_zuruecksetzen" => self.emission = EmissionSettings { cal: self.emission.cal, ..Default::default() },
            "standbild" => self.set_frozen(!self.frozen),
            "neu" => {
                let (Some(x0), Some(y0)) = (c.num("x0"), c.num("y0")) else { return };
                let cx = |v: f32| v.clamp(0.0, w as f32 - 1.0);
                let cy = |v: f32| v.clamp(0.0, h as f32 - 1.0);
                let (x1, y1) = (c.num("x1").unwrap_or(x0), c.num("y1").unwrap_or(y0));
                let shape = match c.get("art") {
                    Some("punkt") => Shape::Spot { x: cx(x0), y: cy(y0) },
                    Some("bereich") => Shape::Area { x0: cx(x0.min(x1)), y0: cy(y0.min(y1)), x1: cx(x0.max(x1)), y1: cy(y0.max(y1)) },
                    Some("linie") => Shape::Line { x0: cx(x0), y0: cy(y0), x1: cx(x1), y1: cy(y1) },
                    Some("kreis") => Shape::Circle { cx: cx(x0), cy: cy(y0), r: ((x1 - x0).powi(2) + (y1 - y0).powi(2)).sqrt().max(1.0) },
                    _ => return,
                };
                if !self.tool_room() {
                    return self.log(trf!("Fernsteuerung: mehr als {MAX_TOOLS} Messwerkzeuge sind nicht möglich", MAX_TOOLS = MAX_TOOLS));
                }
                let id = self.add_tool(shape);
                self.selected_tool = Some(id);
                self.log(tr("Messwerkzeug über die Fernsteuerung gesetzt"));
            }
            "werkzeug" => {
                let Some(id) = c.num("id").map(|v| v as u32) else { return };
                let field = c.get("feld").unwrap_or("").to_string();
                let num = c.num("wert");
                let on = c.flag("wert").unwrap_or(false);
                let text = c.get("wert").unwrap_or("").to_string();
                if let Some(t) = self.tools.iter_mut().find(|t| t.id == id) {
                    match (field.as_str(), num) {
                        ("name", _) => {
                            let n: String = text.trim().chars().take(12).collect();
                            if !n.is_empty() {
                                t.name = n;
                            }
                        }
                        ("metrik0", _) => t.metrics[0] = on,
                        ("metrik1", _) => t.metrics[1] = on,
                        ("metrik2", _) => t.metrics[2] = on,
                        ("verlauf", _) => t.in_chart = on,
                        ("hi_an", _) => t.hi_on = on,
                        ("hi", Some(v)) => t.hi = v.clamp(-50.0, 600.0),
                        ("hi_wert", _) => t.hi_metric = Metric::from_key(&text).unwrap_or(t.hi_metric),
                        ("lo_wert", _) => t.lo_metric = Metric::from_key(&text).unwrap_or(t.lo_metric),
                        ("lo_an", _) => t.lo_on = on,
                        ("lo", Some(v)) => t.lo = v.clamp(-50.0, 600.0),
                        _ => {}
                    }
                }
            }
            "loeschen" => {
                if let Some(id) = c.num("id") {
                    self.remove_tool(id as u32);
                }
            }
            "alle_loeschen" => {
                let ids: Vec<u32> = self.tools.iter().map(|t| t.id).collect();
                for id in ids {
                    self.remove_tool(id);
                }
            }
            "foto" => self.take_photo(),
            "intervall" => self.toggle_interval(),
            "video" => self.toggle_video(),
            "rohdaten" => self.toggle_raw(),
            "protokoll" => self.toggle_logger(),
            _ => {}
        }
    }

    /// Sends the current picture (only when someone watches) and values, at most `stream_fps` times a second.
    /// The control password, if remote control is switched on and the password is long enough.
    fn remote_password(&self) -> Option<String> {
        (self.remote_on && self.remote_pw.chars().count() >= 4).then(|| self.remote_pw.clone())
    }

    fn stream_tick(&mut self) {
        let Some(srv) = &self.stream else { return };
        srv.set_password(self.remote_password());
        let cmds = srv.take_commands();
        let had_cmds = !cmds.is_empty();
        for c in cmds {
            self.apply_command(c);
        }
        if had_cmds {
            self.stream_last = None; // show the effect right away
        }
        let Some(srv) = &self.stream else { return };
        if self.frame.is_none() {
            return;
        }
        let every = Duration::from_secs_f32(1.0 / self.stream_fps.max(0.5));
        if self.stream_last.map(|t| t.elapsed() < every).unwrap_or(false) {
            return;
        }
        self.stream_last = Some(Instant::now());
        if srv.sessions() > 0 {
            srv.publish_state(self.remote_state_json());
        }
        let Some(srv) = &self.stream else { return };
        let json = self.stream_json();
        if srv.viewers() == 0 {
            srv.publish_values(json);
            return;
        }
        let img = self.render_capture(self.stream_scale, true);
        let mut jpg = Vec::new();
        let enc = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpg, 85);
        if img.write_with_encoder(enc).is_ok() {
            if let Some(srv) = &self.stream {
                srv.publish(jpg, json);
            }
        }
    }

    fn capture_tick(&mut self) {
        // interval photos
        if self.interval.active && Instant::now() >= self.interval.next_at && !self.waits_for_live(self.interval.began) {
            self.interval.next_at = Instant::now() + Duration::from_secs_f32(self.interval.every_s.max(0.5));
            self.interval.count += 1;
            let dir = self.interval.folder.clone();
            let base = format!("bild_{:05}_{}", self.interval.count, chrono::Local::now().format("%H-%M-%S"));
            if let Err(e) = self.save_photo_to(&dir, &base) {
                self.interval.count -= 1;
                self.interval.failed += 1;
                if self.interval.failed >= 3 {
                    self.interval.active = false;
                    self.alert(trf!("Intervall-Serie nach {photos} abgebrochen, dreimal kein Foto möglich: {e}", photos = lang::photos(self.interval.count), e = e));
                } else {
                    self.log(trf!("⚠ Intervall-Foto fehlgeschlagen: {e}", e = e));
                }
            } else {
                self.interval.failed = 0;
            }
            if self.interval.active && self.interval.max_count > 0 && self.interval.count >= self.interval.max_count {
                self.interval.active = false;
                self.log(trf!("Intervall-Serie fertig: {photos}", photos = lang::photos(self.interval.count)));
            }
        }
    }

    // ------------------------------------------------------------ saving

    fn save_photo_to(&mut self, dir: &std::path::Path, base: &str) -> Result<String, String> {
        let Some(f) = self.frame.clone() else { return Err(tr("noch kein Bild").into()) };
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        let base = free_base(dir, base, &[".png", ".tcraw", ".tcraw.txt", "_temperaturen.csv"]);
        let img = self.render_capture(self.photo_scale, self.photo_marks);
        let png = dir.join(format!("{base}.png"));
        save_png(&img, &png)?;
        if self.photo_raw {
            let raw = dir.join(format!("{base}.tcraw"));
            save_raw_single(&f, raw.clone(), self.raw_pack)?;
            // a series needs them only once
            if !(self.interval.active && self.interval.folder == dir && self.interval.count > 1) {
                self.write_sidecar(&raw, self.picture_time());
            }
        }
        if self.photo_csv {
            save_matrix_csv(&self.temps, f.w, f.h, &self.csv_style(), &dir.join(format!("{base}_temperaturen.csv")))?;
        }
        Ok(png.display().to_string())
    }

    fn take_photo(&mut self) {
        match self.ensure_out_dir() {
            Ok(dir) => {
                let base = timestamp_name("foto");
                match self.save_photo_to(&dir, &base) {
                    Ok(p) => self.log(trf!("Foto gespeichert: {p}", p = p)),
                    Err(e) => self.alert(trf!("Foto fehlgeschlagen: {e}", e = e)),
                }
            }
            Err(e) => self.alert(e),
        }
    }

    fn toggle_interval(&mut self) {
        if self.interval.active {
            self.interval.active = false;
            self.log(trf!("Intervall-Fotos gestoppt ({photos})", photos = lang::photos(self.interval.count)));
            return;
        }
        match self.recording_dir() {
            Ok(dir) => {
                let folder = dir.join(free_base(&dir, &timestamp_name("intervall"), &[""]));
                self.interval.folder = folder.clone();
                self.interval.count = 0;
                self.interval.failed = 0;
                self.interval.active = true;
                self.interval.began = Instant::now();
                self.interval.next_at = self.interval.began;
                self.log(trf!("Intervall-Fotos alle {secs} s → {folder}", secs = fmt_num(self.interval.every_s, 1), folder = folder.display()));
            }
            Err(e) => self.alert(e),
        }
    }

    /// Bytes per second of a raw recording: about 98 KB per picture at 25 pictures per second,
    /// fewer with a time lapse. How well packing works shows only once a recording is running.
    fn raw_rate(&self) -> f64 {
        let packed = self.raw_rec.as_ref().filter(|r| r.packed() && r.frames > 0).map(|r| r.bytes() as f64 / r.frames as f64);
        packed.unwrap_or(98_312.0) / f64::max(self.raw_every as f64, 1.0 / 25.0)
    }

    fn toggle_raw(&mut self) {
        if self.raw_rec.is_some() {
            self.stop_raw_recording(tr("gestoppt"));
            return;
        }
        let dir = match self.recording_dir() {
            Ok(d) => d,
            Err(e) => return self.alert(e),
        };
        let (w, h) = self.frame_size();
        let path = dir.join(format!("{}.tcraw", free_base(&dir, &timestamp_name("rohdaten"), &[".tcraw", ".tcraw.txt"])));
        match RawWriter::create(path.clone(), w, h, self.raw_pack) {
            Ok(r) => {
                self.raw_rec = Some(r.every(self.raw_every));
                self.raw_settled = false;
                self.raw_began = chrono::Local::now();
                self.write_sidecar(&path, self.raw_began);
                self.log(trf!("Rohdaten-Aufzeichnung gestartet: {path}", path = path.display()));
            }
            Err(e) => self.alert(trf!("Rohdaten-Aufzeichnung fehlgeschlagen: {e}", e = e)),
        }
    }

    fn stop_raw_recording(&mut self, why: &str) {
        // once more: tools and emission values as they were at the end
        self.settle_sidecar();
        if let Some(r) = self.raw_rec.take() {
            let msg = trf!("Rohdaten-Aufzeichnung {why}: {frames}, {path}", why = why, frames = lang::pictures(r.frames), path = r.path.display());
            match r.finish() {
                Ok(()) => self.log(msg),
                Err(e) => self.alert(trf!("{msg} – die letzten Bilder fehlen: {e}", msg = msg, e = e)),
            }
        }
    }

    fn stop_logger(&mut self) {
        if let Some((l, _)) = self.logger.take() {
            let msg = trf!("Protokoll beendet: {rows}, {path}", rows = lang::rows(l.rows), path = l.path.display());
            match l.finish() {
                Ok(()) => self.log(msg),
                Err(e) => self.alert(trf!("{msg} – die letzten Zeilen fehlen: {e}", msg = msg, e = e)),
            }
        }
    }

    fn toggle_logger(&mut self) {
        if self.logger.is_some() {
            return self.stop_logger();
        }
        let dir = match self.recording_dir() {
            Ok(d) => d,
            Err(e) => return self.alert(e),
        };
        let ids = self.csv_ids();
        let header = self.csv_header(&ids);
        let path = dir.join(format!("{}.csv", free_base(&dir, &timestamp_name("temperaturverlauf"), &[".csv"])));
        match CsvLogger::create(path.clone(), &header, &self.csv_style()) {
            Ok(l) => {
                self.logger = Some((l, ids));
                self.last_log = None;
                self.log(trf!("Temperatur-Protokoll gestartet: {path}", path = path.display()));
            }
            Err(e) => self.alert(trf!("Protokoll fehlgeschlagen: {e}", e = e)),
        }
    }

    /// Wall-clock time of history time 0: for opened files the recording time,
    /// otherwise the moment the program's time axis started.
    fn history_origin(&self) -> chrono::DateTime<chrono::Local> {
        if let (Source::Playback(pb), Some(o)) = (&self.source, self.file_origin) {
            if pb.store.frames() > 1 {
                return o;
            }
        }
        chrono::Local::now() - chrono::Duration::milliseconds((self.now_s() * 1000.0).round() as i64)
    }

    /// Names of all curves in the language chosen.
    fn series_names(&self) -> Vec<(u64, String)> {
        let picture = [(KEY_MAX, tr("Max")), (KEY_MIN, tr("Min")), (KEY_AVG, tr("Mittel")), (KEY_CENTER, tr("Mitte"))];
        let tools = self.tools.iter().flat_map(|t| tool_series(t, &t.reading)).map(|s| (s.0, s.1));
        picture.into_iter().map(|(k, n)| (k, n.to_string())).chain(tools).collect()
    }

    fn export_history(&mut self) {
        let dir = match self.ensure_out_dir() {
            Ok(d) => d,
            Err(e) => return self.log(e),
        };
        let st = self.csv_style();
        let path = dir.join(format!("{}.csv", free_base(&dir, &timestamp_name("verlauf_export"), &[".csv"])));
        let mut header = vec!["Zeit".to_string(), "Millisekunden".to_string()];
        let names = lang::neutral(|| self.series_names());
        for s in self.history.series.iter().filter(|s| !s.gone) {
            let name = names.iter().find(|n| n.0 == s.key).map_or(&s.name, |n| &n.1);
            header.push(st.text(&format!("{name} [{}]", s.unit(self.unit))));
        }
        // only when something was thinned out, like the marks
        let thinned = self.history.thinned.is_some();
        if thinned {
            header.push("Verdichtet auf [s]".to_string());
        }
        // only with marks, so that tables without them look as always
        let marks = !self.history.marks.is_empty();
        if marks {
            header.push("Marke".to_string());
        }
        match CsvLogger::create(path.clone(), &header, &st) {
            Ok(mut l) => {
                let t_first = self.history.times.first().copied().unwrap_or(0.0);
                let origin = self.history_origin();
                for i in 0..self.history.times.len() {
                    let t = self.history.times[i];
                    let abs = origin + chrono::Duration::milliseconds((t * 1000.0).round() as i64);
                    let mut row = vec![
                        abs.format("%Y-%m-%d %H:%M:%S%.3f").to_string(),
                        format!("{}", ((t - t_first) * 1000.0).round() as i64),
                    ];
                    for s in self.history.series.iter().filter(|s| !s.gone) {
                        row.push(s.values.get(i).map(|v| st.num(s.conv(self.unit, *v), 2)).unwrap_or_default());
                    }
                    if thinned {
                        // seconds of which this is the lowest or highest value; 0 = as measured
                        row.push(st.num(self.history.section_of(i).unwrap_or(0.0) as f32, 2));
                    }
                    if marks {
                        row.push(match self.history.marks_at(i) {
                            m if m.is_empty() => m,
                            m => st.text(&m),
                        });
                    }
                    if let Err(e) = l.row(&row, &st) {
                        return self.alert(trf!("Export abgebrochen: {e}", e = e));
                    }
                }
                let n = l.rows;
                match l.finish() {
                    Ok(()) => {
                        self.log(trf!("Verlauf exportiert ({n}): {path}", n = lang::rows(n), path = path.display()));
                        if let Some((end, s)) = self.history.thinned {
                            let end = date_time(origin + chrono::Duration::milliseconds((end * 1000.0).round() as i64));
                            self.log(trf!("Darin sind Werte vor {end} verdichtet: je {time} der kleinste und der größte (Spalte „Verdichtet auf“)", end = end, time = crate::chart::fmt_section(s)));
                        }
                    }
                    Err(e) => self.alert(trf!("Export unvollständig: {e}", e = e)),
                }
            }
            Err(e) => self.log(trf!("Export fehlgeschlagen: {e}", e = e)),
        }
    }

    // ------------------------------------------------------------ UI: top bar

    fn top_bar(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        let mut fits = true;
        ui.horizontal(|ui| {
            ui.add_space(4.0);
            let (r, _) = ui.allocate_exact_size(Vec2::new(26.0, 26.0), Sense::hover());
            let p = ui.painter();
            for i in 0..12 {
                let f = i as f32 / 11.0;
                let c = self.pal_lut[(f * 255.0) as usize];
                p.circle_filled(r.center(), 13.0 * (1.0 - f * 0.85), c);
            }
            ui.label(RichText::new("Wärmebild-Studio").size(19.0).strong().color(colors().strong));
            ui.add_space(6.0);
            ui.separator();
            ui.label(RichText::new(tr("Quelle")).color(colors().muted));
            let names: Vec<String> = std::iter::once(tr("Demo (ohne Kamera)").to_string())
                .chain(self.devices.iter().map(|d| if d.thermal { format!("🌡 {}", lang::camera(&d.name)) } else { lang::camera(&d.name) }))
                .collect();
            let sel = self.selected_src.min(names.len() - 1);
            let shown = match &self.source {
                Source::Playback(_) => tr("📂 Datei-Auswertung").to_string(),
                _ => names[sel].clone(),
            };
            egui::ComboBox::from_id_salt("source")
                .width(156.0)
                .selected_text(shown)
                .show_ui(ui, |ui| {
                    for (i, n) in names.iter().enumerate() {
                        ui.selectable_value(&mut self.selected_src, i, n);
                    }
                });
            let connected = !matches!(self.source, Source::None) || self.outage.is_some();
            if ui.button(if connected { tr("⏏ Trennen") } else { tr("🔌 Verbinden") }).clicked() {
                if connected {
                    self.stop_source();
                    self.status = Status::Disconnected;
                    self.log(tr("Quelle getrennt"));
                } else if self.selected_src == 0 {
                    self.start_demo(&ctx);
                } else if let Some(d) = self.devices.get(self.selected_src - 1).cloned() {
                    self.connect_device(d);
                }
            }
            let can_probe = !self.probing && !matches!(self.source, Source::Camera(_));
            if ui
                .add_enabled(can_probe, egui::Button::new(if self.probing { tr("⏳ Suche …") } else { tr("🔄 Suchen") }))
                .on_hover_text(tr("Nach angeschlossenen Kameras suchen"))
                .clicked()
            {
                self.probing = true;
                self.worker.send(CamCmd::Probe);
            }
            if ui
                .button(tr("📂 Öffnen"))
                .on_hover_text(tr("Gespeicherte Dateien auswerten: Rohdaten-Aufnahme oder Foto (.tcraw), mehrere Fotos einer Intervall-Serie, Temperatur-Tabelle (.csv). Dateien oder Ordner können auch ins Fenster gezogen werden."))
                .clicked()
            {
                self.open_playback();
            }
            if ui.button("🗂").on_hover_text(tr("Übersicht der Aufnahmen mit kleinen Bildern")).clicked() {
                self.show_gallery();
            }

            // a second row if both groups do not fit side by side
            let vtxt = self.video_text();
            let texts = [tr("📷 Foto"), &vtxt, tr("⏱ Intervall"), tr("💾 Rohdaten"), tr("📝 Protokoll"), tr("📡 Stream"), tr("📊 Auswertung")];
            fits = buttons_width(ui, &texts) + 24.0 <= ui.available_width();
            if fits {
                self.record_buttons(ui);
            }
        });
        if !fits {
            ui.horizontal(|ui| self.record_buttons(ui));
        }
    }

    fn video_text(&self) -> String {
        match &self.video {
            Some(v) => format!("⏹ {}", fmt_dur(v.started.elapsed().as_secs())),
            None => tr("⏺ Video").to_string(),
        }
    }

    /// Buttons for recording and analysis at the right end of the row.
    fn record_buttons(&mut self, ui: &mut egui::Ui) {
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.add_space(6.0);
            if ui.add(egui::Button::new(tr("📊 Auswertung")).selected(self.show_analysis)).clicked() {
                self.show_analysis = !self.show_analysis;
            }
            ui.separator();
            if rec_button(ui, tr("📡 Stream"), self.stream.is_some(), tr("Live-Bild und Messwerte im Netzwerk freigeben (Browser, VLC, OBS)")).clicked() {
                self.toggle_stream();
            }
            if rec_button(ui, tr("📝 Protokoll"), self.logger.is_some(), tr("Temperaturverlauf als CSV mitschreiben")).clicked() {
                self.toggle_logger();
            }
            if rec_button(ui, tr("💾 Rohdaten"), self.raw_rec.is_some(), tr("Alle Rohdaten aufzeichnen – später mit anderem Emissionsgrad auswertbar")).clicked() {
                self.toggle_raw();
            }
            if rec_button(ui, tr("⏱ Intervall"), self.interval.active, tr("Fotos in festen Abständen")).clicked() {
                self.toggle_interval();
            }
            let vtxt = self.video_text();
            if rec_button(ui, &vtxt, self.video.is_some(), tr("Video (AVI) aufnehmen")).clicked() {
                self.toggle_video();
            }
            if ui
                .add(egui::Button::new(RichText::new(tr("📷 Foto")).strong()).fill(colors().button))
                .on_hover_text(tr("Bild speichern (PNG + Rohdaten)"))
                .clicked()
            {
                self.take_photo();
            }
        });
    }

    // ------------------------------------------------------------ UI: left tools

    /// Area tool button: shows the chosen outline; a long press (or right click) opens
    /// the choice Rechteck / Kreis / Polygon.
    fn area_button(&mut self, ui: &mut egui::Ui) {
        let b = egui::Button::new("").min_size(Vec2::new(40.0, 40.0)).selected(self.mode == ToolMode::Area);
        let r = ui.add(b).on_hover_text(trf!("Messbereich: {kind}\nLange drücken oder Rechtsklick: Rechteck, Kreis oder Polygon wählen", kind = self.area_kind.name()));
        let col = if self.mode == ToolMode::Area { colors().strong } else { colors().text };
        area_icon(ui.painter(), r.rect.shrink(9.0), self.area_kind, col);
        // small corner triangle = has a menu
        let c = r.rect.right_bottom() + Vec2::new(-5.0, -5.0);
        ui.painter().add(egui::Shape::convex_polygon(vec![c, c + Vec2::new(-6.0, 0.0), c + Vec2::new(0.0, -6.0)], colors().muted, Stroke::NONE));

        let now = ui.input(|i| i.time);
        if r.is_pointer_button_down_on() {
            let start = *self.area_press.get_or_insert(now);
            if now - start > 0.45 && !self.area_long {
                self.area_long = true;
                self.area_menu = true;
            }
            ui.ctx().request_repaint();
        } else {
            self.area_press = None;
        }
        if r.clicked() {
            if self.area_long {
                self.area_long = false; // the release after a long press only opens the menu
            } else {
                self.mode = ToolMode::Area;
            }
        }
        if r.secondary_clicked() {
            self.area_menu = !self.area_menu;
        }
        if !self.area_menu {
            return;
        }
        let menu = egui::Area::new(ui.scope_id().with("area_menu"))
            .order(egui::Order::Foreground)
            .fixed_pos(r.rect.right_top() + Vec2::new(6.0, 0.0))
            .show(ui.ctx(), |ui| {
                egui::Frame::new()
                    .fill(colors().panel)
                    .stroke(Stroke::new(1.0, colors().border))
                    .corner_radius(6.0)
                    .inner_margin(6.0)
                    .show(ui, |ui| {
                        ui.label(RichText::new(tr("Messbereich")).small().color(colors().muted));
                        for k in [AreaKind::Rect, AreaKind::Circle, AreaKind::Poly] {
                            let sel = self.area_kind == k;
                            let (row, resp) = ui.allocate_exact_size(Vec2::new(150.0, 30.0), Sense::click());
                            if resp.hovered() || sel {
                                ui.painter().rect_filled(row, 4.0, if sel { ACCENT.gamma_multiply(0.35) } else { colors().card });
                            }
                            area_icon(ui.painter(), Rect::from_min_size(row.min + Vec2::new(6.0, 5.0), Vec2::new(20.0, 20.0)), k, colors().strong);
                            ui.painter().text(row.left_center() + Vec2::new(34.0, 0.0), Align2::LEFT_CENTER, k.name(), FontId::proportional(14.0), colors().strong);
                            if resp.clicked() {
                                self.area_kind = k;
                                self.mode = ToolMode::Area;
                                self.area_menu = false;
                                self.poly_draft.clear();
                            }
                        }
                    });
            });
        if menu.response.clicked_elsewhere() && !r.hovered() {
            self.area_menu = false;
        }
        if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.area_menu = false;
        }
    }

    /// Height of the tools in one column.
    const TOOLS_HEIGHT: f32 = 588.0;

    /// `columns`: 1, or 2 where the window is too low for all tools below each other.
    fn tool_bar(&mut self, ui: &mut egui::Ui, columns: usize) {
        ui.add_space(6.0);
        if columns == 1 {
            ui.spacing_mut().item_spacing.y = 3.0;
        }
        let mut first = 0;
        for (n, group) in [4, 3, 4, 2].into_iter().enumerate() {
            if n > 0 {
                ui.add_space(if columns == 1 { 8.0 } else { 2.0 });
                ui.separator();
                if n < 3 && columns == 1 {
                    ui.add_space(4.0);
                }
            }
            if columns == 1 {
                ui.vertical_centered(|ui| (first..first + group).for_each(|i| self.tool_button(ui, i)));
            } else {
                for row in (first..first + group).step_by(columns) {
                    ui.horizontal(|ui| (row..(row + columns).min(first + group)).for_each(|i| self.tool_button(ui, i)));
                }
            }
            first += group;
        }
    }

    fn tool_button(&mut self, ui: &mut egui::Ui, i: usize) {
        let modes = [
            (ToolMode::Select, "☝", tr("Auswählen / Verschieben\nRechtsklick löscht ein Werkzeug")),
            (ToolMode::Spot, "+", tr("Messpunkt setzen (Klick ins Bild)")),
            (ToolMode::Area, "⬜", tr("Messbereich aufziehen")),
            (ToolMode::Line, "╱", tr("Messlinie ziehen (Profil)")),
        ];
        let small = |icon: &str, size: f32| egui::Button::new(RichText::new(icon).size(size)).min_size(Vec2::new(40.0, 34.0));
        let mark = |ui: &mut egui::Ui, icon: &str, tip: &str, on: &mut bool, col: Color32| {
            let text = RichText::new(icon).size(17.0).color(if *on { col } else { colors().muted });
            if ui.add(egui::Button::new(text).min_size(Vec2::new(40.0, 34.0)).selected(*on)).on_hover_text(tip).clicked() {
                *on = !*on;
            }
        };
        match i {
            2 => self.area_button(ui),
            0..=3 => {
                let (m, icon, tip) = modes[i];
                let b = egui::Button::new(RichText::new(icon).size(20.0)).min_size(Vec2::new(40.0, 40.0)).selected(self.mode == m);
                if ui.add(b).on_hover_text(tip).clicked() {
                    self.mode = m;
                }
            }
            4 => mark(ui, "▲", tr("Heißesten Punkt anzeigen"), &mut self.show_max, colors().hot),
            5 => mark(ui, "▼", tr("Kältesten Punkt anzeigen"), &mut self.show_min, colors().cold),
            6 => mark(ui, "⊕", tr("Bildmitte anzeigen"), &mut self.show_center, colors().strong),
            7 => {
                let text = RichText::new(if self.frozen { "▶" } else { "⏸" }).size(18.0).color(if self.frozen { colors().accent } else { colors().text });
                let b = egui::Button::new(text).min_size(Vec2::new(40.0, 34.0)).selected(self.frozen);
                if ui.add(b).on_hover_text(if self.frozen { tr("Live-Bild fortsetzen") } else { tr("Standbild – Bild anhalten zum genauen Auswerten") }).clicked() {
                    self.set_frozen(!self.frozen);
                }
            }
            8 => {
                if ui.add(small("⟳", 18.0)).on_hover_text(tr("Bild um 90° drehen")).clicked() {
                    self.rotation = (self.rotation + 1) % 4;
                }
            }
            9 => {
                if ui.add(small("⇋", 18.0).selected(self.flip_h)).on_hover_text(tr("Spiegeln")).clicked() {
                    self.flip_h = !self.flip_h;
                }
            }
            10 => {
                if ui.add(small("🖥", 17.0)).on_hover_text(tr("Vollbild nur mit Bild und Messwerten (F11)")).clicked() {
                    self.set_full(true);
                }
            }
            11 => {
                if ui.add(small("🗑", 17.0)).on_hover_text(tr("Alle Messwerkzeuge löschen")).clicked() {
                    let ids: Vec<u32> = self.tools.iter().map(|t| t.id).collect();
                    for id in ids {
                        self.remove_tool(id);
                    }
                }
            }
            _ => {
                if ui.add(small("❓", 17.0).selected(self.show_help)).on_hover_text(tr("Hilfe und Tastenkürzel (F1)")).clicked() {
                    self.show_help = !self.show_help;
                }
            }
        }
    }

    // ------------------------------------------------------------ UI: image

    fn image_view(&mut self, ui: &mut egui::Ui) {
        let avail = ui.available_rect_before_wrap();
        let bar_w = 78.0;
        let pb_h = if matches!(self.source, Source::Playback(_)) { 40.0 } else { 0.0 };
        let area = Rect::from_min_max(avail.min, Pos2::new(avail.max.x - bar_w, avail.max.y - pb_h));
        let (fw, fh) = self.frame_size();
        // the whole picture, and the part of it that is in the window
        let pic = self.view.rect(area, fw, fh);
        let img_rect = pic.intersect(area);
        let resp = ui.interact(img_rect, ui.scope_id().with("image"), Sense::click_and_drag());
        let painter = ui.painter().clone();
        painter.rect_filled(area, 6.0, Color32::from_rgb(12, 13, 16));
        if let Some(tex) = &self.texture {
            painter.with_clip_rect(img_rect).image(tex.id(), pic, Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), Color32::WHITE);
        } else {
            painter.text(img_rect.center(), Align2::CENTER_CENTER, tr("Kein Bild – bitte Quelle wählen"), FontId::proportional(18.0), Color32::from_gray(170));
        }
        let sx = pic.width() / fw as f32;
        let sy = pic.height() / fh as f32;
        let to_screen = |x: f32, y: f32| Pos2::new(pic.left() + (x + 0.5) * sx, pic.top() + (y + 0.5) * sy);
        let to_img = |p: Pos2| ((p.x - pic.left()) / sx - 0.5, (p.y - pic.top()) / sy - 0.5);
        let clampf = |v: (f32, f32)| (v.0.clamp(0.0, fw as f32 - 1.0), v.1.clamp(0.0, fh as f32 - 1.0));

        // ---- interaction
        let hit = |tools: &Vec<Tool>, p: Pos2| -> Option<u32> {
            let mut best: Option<(f32, u32)> = None;
            for t in tools.iter().rev() {
                let d = match t.shape {
                    Shape::Spot { x, y } => to_screen(x, y).distance(p),
                    Shape::Area { x0, y0, x1, y1 } => {
                        let r = Rect::from_two_pos(to_screen(x0, y0), to_screen(x1, y1)).expand(4.0);
                        if r.contains(p) {
                            0.5
                        } else {
                            f32::MAX
                        }
                    }
                    Shape::Line { x0, y0, x1, y1 } => seg_dist(p, to_screen(x0, y0), to_screen(x1, y1)),
                    Shape::Delta { .. } => f32::MAX,
                    Shape::Circle { .. } | Shape::Poly { .. } => {
                        let (ix, iy) = to_img(p);
                        if t.shape.contains(ix, iy) {
                            0.5
                        } else {
                            // near the outline also counts
                            let c = t.shape.corners();
                            match t.shape {
                                Shape::Circle { cx, cy, r } => ((to_screen(cx, cy).distance(p)) - r * sx).abs(),
                                _ => (0..c.len())
                                    .map(|i| seg_dist(p, to_screen(c[i].0, c[i].1), to_screen(c[(i + 1) % c.len()].0, c[(i + 1) % c.len()].1)))
                                    .fold(f32::MAX, f32::min),
                            }
                        }
                    }
                };
                if d < 12.0 && best.map(|b| d < b.0).unwrap_or(true) {
                    best = Some((d, t.id));
                }
            }
            best.map(|b| b.1)
        };
        let press = ui.input(|i| i.pointer.press_origin());
        if resp.drag_started_by(egui::PointerButton::Primary) {
            if let Some(p0) = press {
                let ip = clampf(to_img(p0));
                let hit_id = hit(&self.tools, p0);
                let handle = self.handle_at(p0, &to_screen);
                let creating = self.mode == ToolMode::Line || (self.mode == ToolMode::Area && self.area_kind != AreaKind::Poly);
                if creating {
                    if self.tool_room() {
                        let shape = match (self.mode, self.area_kind) {
                            (ToolMode::Area, AreaKind::Circle) => Shape::Circle { cx: ip.0, cy: ip.1, r: 0.0 },
                            (ToolMode::Area, _) => Shape::Area { x0: ip.0, y0: ip.1, x1: ip.0, y1: ip.1 },
                            _ => Shape::Line { x0: ip.0, y0: ip.1, x1: ip.0, y1: ip.1 },
                        };
                        let id = self.add_tool(shape);
                        self.selected_tool = Some(id);
                        self.drag = Some(Drag { tool_id: id, start: ip, orig: shape, creating: true, handle: None });
                    }
                } else if let Some((id, i)) = handle {
                    if let Some(t) = self.tools.iter().find(|t| t.id == id) {
                        self.drag = Some(Drag { tool_id: id, start: ip, orig: t.shape, creating: false, handle: Some(i) });
                    }
                } else if let Some(id) = hit_id {
                    if let Some(t) = self.tools.iter().find(|t| t.id == id) {
                        self.selected_tool = Some(id);
                        self.drag = Some(Drag { tool_id: id, start: ip, orig: t.shape, creating: false, handle: None });
                    }
                } else {
                    self.view.grab = self.view.zoomed();
                }
            }
        }
        if resp.dragged_by(egui::PointerButton::Middle) || self.view.grab && resp.dragged_by(egui::PointerButton::Primary) {
            self.view.pan(resp.drag_delta(), area, fw, fh);
            ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
        }
        if let Some(p) = resp.hover_pos() {
            let by = ui.input(|i| (i.smooth_scroll_delta().y * 0.004).exp() * i.zoom_delta());
            if by != 1.0 {
                self.view.zoom_at(by, p, area, fw, fh);
            }
        }
        if resp.dragged_by(egui::PointerButton::Primary) {
            if let (Some(d), Some(p)) = (&self.drag, resp.interact_pointer_pos()) {
                let ip = clampf(to_img(p));
                let (dx, dy) = (ip.0 - d.start.0, ip.1 - d.start.1);
                let (creating, start, orig, id) = (d.creating, d.start, d.orig, d.tool_id);
                if let Some(t) = self.tools.iter_mut().find(|t| t.id == id) {
                    t.shape = if creating {
                        match orig {
                            Shape::Area { .. } => Shape::Area { x0: start.0, y0: start.1, x1: ip.0, y1: ip.1 },
                            Shape::Line { .. } => Shape::Line { x0: start.0, y0: start.1, x1: ip.0, y1: ip.1 },
                            Shape::Circle { .. } => Shape::Circle { cx: start.0, cy: start.1, r: (dx * dx + dy * dy).sqrt() },
                            s => s,
                        }
                    } else if let Some(i) = d.handle {
                        edit::move_handle(&orig, i, ip)
                    } else {
                        let mut s = orig.translate(dx, dy);
                        clamp_shape(&mut s, fw as f32, fh as f32);
                        s
                    };
                }
            }
        }
        if resp.drag_stopped() {
            self.view.grab = false;
            if let Some(d) = self.drag.take() {
                if d.creating {
                    let small = self.tools.iter().find(|t| t.id == d.tool_id).map(|t| match t.shape {
                        Shape::Area { x0, y0, x1, y1 } => (x1 - x0).abs() < 2.0 || (y1 - y0).abs() < 2.0,
                        Shape::Line { x0, y0, x1, y1 } => (x1 - x0).abs() + (y1 - y0).abs() < 3.0,
                        Shape::Circle { r, .. } => r < 1.5,
                        _ => false,
                    });
                    if small == Some(true) {
                        self.tools.retain(|t| t.id != d.tool_id);
                        for k in tool_keys(d.tool_id) {
                            self.history.remove(k);
                        }
                    } else if let Some(t) = self.tools.iter_mut().find(|t| t.id == d.tool_id) {
                        if let Shape::Area { x0, y0, x1, y1 } = t.shape {
                            t.shape = Shape::Area { x0: x0.min(x1), y0: y0.min(y1), x1: x0.max(x1), y1: y0.max(y1) };
                        }
                        let name = t.name.clone();
                        self.log(trf!("Messwerkzeug {name} hinzugefügt", name = name));
                    }
                }
            }
        }
        // polygon: click corners, finish on the first corner, by double click, Enter or right click
        let drafting = self.mode == ToolMode::Area && self.area_kind == AreaKind::Poly;
        if !drafting {
            self.poly_draft.clear();
        }
        let mut finish_poly = false;
        if drafting {
            let (enter, esc, back) = ui.input(|i| (i.key_pressed(egui::Key::Enter), i.key_pressed(egui::Key::Escape), i.key_pressed(egui::Key::Backspace)));
            if esc {
                self.poly_draft.clear();
            }
            if back {
                self.poly_draft.pop();
            }
            if enter || resp.double_clicked() || (resp.secondary_clicked() && !self.poly_draft.is_empty()) {
                finish_poly = true;
            } else if resp.clicked() {
                if let Some(p) = resp.interact_pointer_pos() {
                    let ip = clampf(to_img(p));
                    let near_first = self.poly_draft.first().map(|f| to_screen(f.0, f.1).distance(p) < 10.0).unwrap_or(false);
                    let near_last = self.poly_draft.last().map(|l| to_screen(l.0, l.1).distance(p) < 3.0).unwrap_or(false);
                    if near_first && self.poly_draft.len() >= 3 {
                        finish_poly = true;
                    } else if !near_last && self.tool_room() {
                        self.poly_draft.push(ip);
                        if self.poly_draft.len() >= MAX_POLY {
                            finish_poly = true;
                        }
                    }
                }
            }
        }
        if finish_poly {
            let pts = std::mem::take(&mut self.poly_draft);
            if pts.len() >= 3 {
                let id = self.add_tool(Shape::poly(&pts));
                self.selected_tool = Some(id);
                let name = self.tools.last().map(|t| t.name.clone()).unwrap_or_default();
                self.log(trf!("Messwerkzeug {name} hinzugefügt ({n} Ecken)", name = name, n = pts.len()));
            }
        }
        if resp.clicked() && !drafting {
            if let Some(p) = resp.interact_pointer_pos() {
                let h = hit(&self.tools, p);
                if self.mode == ToolMode::Spot && h.is_none() {
                    if self.tool_room() {
                        let ip = clampf(to_img(p));
                        let id = self.add_tool(Shape::Spot { x: ip.0.round(), y: ip.1.round() });
                        self.selected_tool = Some(id);
                        let name = self.tools.last().map(|t| t.name.clone()).unwrap_or_default();
                        self.log(trf!("Messpunkt {name} gesetzt", name = name));
                    }
                } else {
                    self.selected_tool = h;
                }
            }
        }
        if resp.secondary_clicked() && !drafting {
            if let Some(p) = resp.interact_pointer_pos() {
                if let Some(id) = hit(&self.tools, p) {
                    self.remove_tool(id);
                }
            }
        }

        // ---- overlays
        let font = FontId::proportional(13.0);
        let (w, h) = (fw, fh);
        // labels may stand out over the border, but not those of tools outside an enlarged part
        let painter = painter.with_clip_rect(if self.view.zoomed() { area } else { img_rect.expand(60.0) });
        let blink_on = (ui.input(|i| i.time) * 3.0) as i64 % 2 == 0;
        for t in &self.tools {
            let sel = self.selected_tool == Some(t.id);
            let col = if t.in_alarm && blink_on { REC } else { t.color };
            let st = Stroke::new(if sel { 2.5 } else { 1.6 }, col);
            let shadow = Stroke::new(if sel { 4.5 } else { 3.5 }, Color32::from_black_alpha(140));
            let label = tool_label(t, self.unit);
            let text = if col == REC { theme::ALARM_TEXT } else { col };
            match t.shape {
                Shape::Spot { x, y } => {
                    let c = to_screen(x, y);
                    for s in [shadow, st] {
                        painter.line_segment([c - Vec2::new(10.0, 0.0), c - Vec2::new(3.0, 0.0)], s);
                        painter.line_segment([c + Vec2::new(3.0, 0.0), c + Vec2::new(10.0, 0.0)], s);
                        painter.line_segment([c - Vec2::new(0.0, 10.0), c - Vec2::new(0.0, 3.0)], s);
                        painter.line_segment([c + Vec2::new(0.0, 3.0), c + Vec2::new(0.0, 10.0)], s);
                    }
                    label_box(&painter, c + Vec2::new(12.0, -12.0), &label, text, &font);
                }
                Shape::Area { x0, y0, x1, y1 } => {
                    let r = Rect::from_two_pos(to_screen(x0, y0) - Vec2::new(sx, sy) * 0.5, to_screen(x1, y1) + Vec2::new(sx, sy) * 0.5);
                    painter.rect_stroke(r, 0.0, shadow, StrokeKind::Middle);
                    painter.rect_stroke(r, 0.0, st, StrokeKind::Middle);
                    extreme_marks(&painter, t, col, &to_screen);
                    label_box(&painter, r.left_top() + Vec2::new(0.0, -22.0), &label, text, &font);
                }
                Shape::Line { x0, y0, x1, y1 } => {
                    let (a, b) = (to_screen(x0, y0), to_screen(x1, y1));
                    painter.line_segment([a, b], shadow);
                    painter.line_segment([a, b], st);
                    painter.circle_filled(a, 3.0, col);
                    painter.circle_filled(b, 3.0, col);
                    extreme_marks(&painter, t, col, &to_screen);
                    label_box(&painter, a + Vec2::new(0.0, 8.0), &label, text, &font);
                }
                Shape::Circle { cx, cy, r } => {
                    let c = to_screen(cx, cy);
                    painter.circle_stroke(c, r * sx, shadow);
                    painter.circle_stroke(c, r * sx, st);
                    extreme_marks(&painter, t, col, &to_screen);
                    label_box(&painter, c + Vec2::new(-r * sx, -r * sx - 22.0), &label, text, &font);
                }
                Shape::Poly { .. } => {
                    let pts: Vec<Pos2> = t.shape.corners().iter().map(|p| to_screen(p.0, p.1)).collect();
                    painter.add(egui::Shape::closed_line(pts.clone(), shadow));
                    painter.add(egui::Shape::closed_line(pts.clone(), st));
                    extreme_marks(&painter, t, col, &to_screen);
                    let (x0, y0, _, _) = t.shape.bbox();
                    label_box(&painter, to_screen(x0, y0) + Vec2::new(0.0, -22.0), &label, text, &font);
                }
                Shape::Delta { a, b } => {
                    let mid = |id: u32| {
                        let (x0, y0, x1, y1) = self.tools.iter().find(|t| t.id == id)?.shape.bbox();
                        Some(to_screen((x0 + x1) / 2.0, (y0 + y1) / 2.0))
                    };
                    if let (Some(p), Some(q)) = (mid(a), mid(b)) {
                        painter.extend(egui::Shape::dashed_line(&[p, q], Stroke::new(1.2, col), 5.0, 4.0));
                        label_box(&painter, p + (q - p) * 0.5 + Vec2::new(4.0, -10.0), &label, text, &font);
                    }
                }
            }
        }
        self.draw_handles(&painter, &to_screen);
        // polygon being drawn
        if !self.poly_draft.is_empty() {
            let st = Stroke::new(2.0, ACCENT);
            let pts: Vec<Pos2> = self.poly_draft.iter().map(|p| to_screen(p.0, p.1)).collect();
            for w2 in pts.windows(2) {
                painter.line_segment([w2[0], w2[1]], st);
            }
            if let (Some(last), Some(hp)) = (pts.last(), resp.hover_pos()) {
                painter.line_segment([*last, hp], Stroke::new(1.2, ACCENT.gamma_multiply(0.7)));
            }
            for (i, p) in pts.iter().enumerate() {
                if i == 0 && pts.len() >= 3 {
                    painter.circle_stroke(*p, 8.0, Stroke::new(1.5, Color32::WHITE));
                }
                painter.circle_filled(*p, 3.5, ACCENT);
            }
        }
        if self.frame.is_some() {
            if self.show_center {
                let c = to_screen((w / 2) as f32, (h / 2) as f32);
                let s = Stroke::new(1.5, Color32::WHITE);
                painter.circle_stroke(c, 7.0, Stroke::new(3.0, Color32::from_black_alpha(120)));
                painter.circle_stroke(c, 7.0, s);
                painter.line_segment([c - Vec2::new(14.0, 0.0), c + Vec2::new(14.0, 0.0)], s);
                painter.line_segment([c - Vec2::new(0.0, 14.0), c + Vec2::new(0.0, 14.0)], s);
                label_box(&painter, c + Vec2::new(14.0, 6.0), &fmt_t(self.stats.center, self.unit), Color32::WHITE, &font);
            }
            if self.show_max && self.stats.max.is_finite() {
                let p = to_screen(self.stats.max_pos.0 as f32, self.stats.max_pos.1 as f32);
                triangle(&painter, p, true, HOT);
                label_box(&painter, p + Vec2::new(10.0, -24.0), &format!("▲ {}", fmt_t(self.stats.max, self.unit)), HOT, &font);
            }
            if self.show_min && self.stats.min.is_finite() {
                let p = to_screen(self.stats.min_pos.0 as f32, self.stats.min_pos.1 as f32);
                triangle(&painter, p, false, COLD);
                label_box(&painter, p + Vec2::new(10.0, 6.0), &format!("▼ {}", fmt_t(self.stats.min, self.unit)), COLD, &font);
            }
            // hover readout
            if let Some(p) = resp.hover_pos() {
                let ip = to_img(p);
                let (x, y) = (ip.0.round().clamp(0.0, w as f32 - 1.0) as usize, ip.1.round().clamp(0.0, h as f32 - 1.0) as usize);
                let v = self.temps.get(y * w + x).copied().unwrap_or(f32::NAN);
                let txt = format!("{}  ({}, {})", fmt_t(v, self.unit), x, y);
                let font = FontId::proportional(14.0);
                // stays beside the colour scale
                let right = area.right() - painter.layout_no_wrap(txt.clone(), font.clone(), Color32::WHITE).size().x - 6.0;
                label_box(&painter, Pos2::new((p.x + 16.0).min(right), p.y + 16.0), &txt, Color32::WHITE, &font);
            }
        }
        // status chips over the image
        let mut chips: Vec<(String, Color32)> = Vec::new();
        if self.frozen {
            chips.push((tr("⏸ STANDBILD").into(), ACCENT));
        }
        if let Some(v) = &self.video {
            let mut t = trf!("● REC {time}", time = fmt_dur(v.started.elapsed().as_secs()));
            if v.dropped > 0 {
                t.push_str(&trf!(" · {frames} ausgelassen", frames = lang::pictures(v.dropped)));
            }
            chips.push((t, REC));
        }
        if let Some(n) = self.videos.left() {
            chips.push((trf!("💾 Video wird fertig geschrieben ({frames})", frames = lang::pictures(n)), ACCENT));
        }
        if let Some(r) = &self.raw_rec {
            chips.push((trf!("● ROH {frames}", frames = lang::pictures(r.frames)), REC));
        }
        if let Some(n) = self.event.frames() {
            chips.push((trf!("● ALARM-ROH {frames}", frames = lang::pictures(n)), REC));
        }
        if let Some(n) = self.export.as_ref().map(|x| x.percent()) {
            chips.push((trf!("🎬 Ausgabe {n} %", n = n), ACCENT));
        }
        if self.interval.active {
            let left = self.interval.next_at.saturating_duration_since(Instant::now()).as_secs_f32();
            chips.push((trf!("⏱ Foto {n} · nächstes in {secs} s", n = self.interval.count, secs = fmt_num(left, 0)), ACCENT));
        }
        if self.logger.is_some() {
            chips.push((tr("📝 Protokoll läuft").into(), Color32::from_rgb(24, 110, 56)));
        }
        if self.tools.iter().any(|t| t.in_alarm) || self.alarms.open() > 0 {
            chips.push((tr("⚠ ALARM").into(), REC));
        }
        let mut chips_end = area.right();
        if self.view.zoomed() {
            let text = RichText::new(format!("🔍 {} ✕", self.view.text())).size(13.0).color(Color32::BLACK);
            let r = Rect::from_min_size(Pos2::new(img_rect.right() - 92.0, img_rect.top() + 8.0), Vec2::new(84.0, 24.0));
            if ui.put(r, egui::Button::new(text).fill(ACCENT)).on_hover_text(tr("Ganzes Bild zeigen (0). Verschieben: neben den Werkzeugen oder mit der mittleren Maustaste ziehen.")).clicked() {
                self.view.reset();
            }
            chips_end = r.left() - 6.0;
        }
        let (mut cx, mut cy) = (img_rect.left() + 8.0, img_rect.top() + 8.0);
        for (txt, col) in chips {
            let ink = if col == ACCENT { Color32::BLACK } else { Color32::WHITE };
            let g = painter.layout_no_wrap(txt, FontId::proportional(13.0), ink);
            let size = g.size() + Vec2::new(14.0, 8.0);
            if cx + size.x > chips_end && cx > img_rect.left() + 8.0 {
                (cx, cy) = (img_rect.left() + 8.0, cy + size.y + 5.0);
            }
            let r = Rect::from_min_size(Pos2::new(cx, cy), size);
            painter.rect_filled(r, 10.0, col);
            painter.galley(r.min + Vec2::new(7.0, 4.0), g, ink);
            cx = r.right() + 6.0;
        }
        let mode_hint = match self.mode {
            ToolMode::Select if self.full => "",
            ToolMode::Select => tr("Werkzeug ziehen zum Verschieben · angeklicktes Werkzeug an den Griffen ändern · Rechtsklick löscht · Mausrad vergrößert"),
            ToolMode::Spot => tr("Klicken, um einen Messpunkt zu setzen"),
            ToolMode::Area => match self.area_kind {
                AreaKind::Rect => tr("Ziehen, um ein Rechteck aufzuziehen"),
                AreaKind::Circle => tr("Vom Mittelpunkt aus ziehen, um einen Kreis aufzuziehen"),
                AreaKind::Poly => {
                    if self.poly_draft.is_empty() {
                        tr("Ecken des Polygons nacheinander anklicken")
                    } else {
                        tr("Weitere Ecken klicken · Abschluss: erste Ecke, Doppelklick, Enter oder Rechtsklick · Esc bricht ab")
                    }
                }
            },
            ToolMode::Line => tr("Ziehen, um eine Messlinie zu legen"),
        };
        let room = area.right() - img_rect.left() - 16.0;
        let hint = painter.layout(mode_hint.to_string(), FontId::proportional(12.0), Color32::from_white_alpha(200), room.max(80.0));
        let top = img_rect.bottom() - 11.0 - hint.size().y;
        if !mode_hint.is_empty() {
            galley_box(&painter, Pos2::new(img_rect.left() + 8.0, top), hint, Color32::from_white_alpha(200));
        }

        // ---- colour scale
        let bar = Rect::from_min_max(
            Pos2::new(avail.max.x - bar_w + 14.0, img_rect.top() + 22.0),
            Pos2::new(avail.max.x - bar_w + 34.0, img_rect.bottom() - 36.0),
        );
        self.scale_ui(ui, bar);

        // ---- playback controls
        if pb_h > 0.0 {
            let pr = Rect::from_min_max(Pos2::new(avail.left(), avail.bottom() - pb_h + 6.0), avail.max);
            let mut seek: Option<usize> = None;
            ui.scope_builder(egui::UiBuilder::new().max_rect(pr), |ui| {
                ui.horizontal(|ui| {
                    if let Source::Playback(pb) = &mut self.source {
                        if ui.button(if pb.playing { "⏸" } else { "▶" }).clicked() {
                            if !pb.playing && pb.index + 1 >= pb.store.frames() {
                                pb.pos_ms = 0.0;
                                pb.index = 0;
                                seek = Some(0);
                            }
                            pb.playing = !pb.playing;
                        }
                        if ui.button("⏮").on_hover_text(tr("Ein Bild zurück")).clicked() && pb.index > 0 {
                            seek = Some(pb.index - 1);
                        }
                        if ui.button("⏭").on_hover_text(tr("Ein Bild vor")).clicked() {
                            seek = Some((pb.index + 1).min(pb.store.frames() - 1));
                        }
                        let mut idx = pb.index;
                        let max = pb.store.frames().saturating_sub(1);
                        ui.spacing_mut().slider_width = (ui.available_width() - 360.0).max(100.0);
                        if ui.add(egui::Slider::new(&mut idx, 0..=max).show_value(false)).changed() {
                            seek = Some(idx);
                        }
                        ui.label(trf!("{pos} / {total}  ·  Bild {n}/{count}", pos = fmt_dur((pb.pos_ms / 1000.0) as u64), total = fmt_dur((pb.store.duration_ms() / 1000.0) as u64), n = pb.index + 1, count = pb.store.frames()));
                        let sp = |s: f32| format!("{}×", fmt_num(s, if s < 1.0 { 2 } else { 0 }));
                        egui::ComboBox::from_id_salt("speed").width(60.0).selected_text(sp(pb.speed)).show_ui(ui, |ui| {
                            for s in [0.25f32, 0.5, 1.0, 2.0, 4.0, 10.0, 60.0, 600.0] {
                                ui.selectable_value(&mut pb.speed, s, sp(s));
                            }
                        });
                        let cur = pb.store.name_of(pb.index);
                        ui.add(egui::Label::new(RichText::new(if cur.is_empty() { pb.name.to_string() } else { cur.to_string() }).color(colors().muted)).truncate());
                    }
                });
            });
            if let Some(i) = seek {
                self.seek_playback(i);
            }
        }
    }

    // ------------------------------------------------------------ UI: right panel

    fn side_panel(&mut self, ui: &mut egui::Ui) {
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            for (t, name) in [(Tab::Measure, tr("Messwerte")), (Tab::Image, tr("Bild")), (Tab::Emission, tr("Emission|Tab")), (Tab::Capture, tr("Aufnahme")), (Tab::Can, tr("CAN"))] {
                let sel = self.tab == t;
                let b = egui::Button::new(RichText::new(name).color(if sel { Color32::BLACK } else { colors().text }).strong())
                    .fill(if sel { ACCENT } else { colors().card })
                    .min_size(Vec2::new(if t == Tab::Can { 44.0 } else { 62.0 }, 28.0));
                if ui.add(b).clicked() {
                    self.tab = t;
                }
            }
        });
        ui.add_space(6.0);
        let mut area = egui::ScrollArea::vertical().auto_shrink([false, false]);
        // WBS_SCROLL=<points>: scroll the tab down (screenshot test)
        if let (Some(_), Ok(y)) = (&self.screenshot, std::env::var("WBS_SCROLL")) {
            area = area.vertical_scroll_offset(y.parse().unwrap_or(0.0));
        }
        area.show(ui, |ui| match self.tab {
            Tab::Measure => self.tab_measure(ui),
            Tab::Image => self.tab_image(ui),
            Tab::Emission => self.tab_emission(ui),
            Tab::Capture => self.tab_capture(ui),
            Tab::Can => self.tab_can(ui),
        });
    }

    fn tab_measure(&mut self, ui: &mut egui::Ui) {
        let u = self.unit;
        ui.columns(2, |cols| {
            readout(&mut cols[0], tr("▲ Maximum"), &fmt_t(self.stats.max, u), colors().hot);
            readout(&mut cols[1], tr("▼ Minimum"), &fmt_t(self.stats.min, u), colors().cold);
        });
        ui.columns(2, |cols| {
            readout(&mut cols[0], tr("⊕ Bildmitte"), &fmt_t(self.stats.center, u), colors().strong);
            readout(&mut cols[1], tr("Ø Mittelwert"), &fmt_t(self.stats.mean, u), colors().text);
        });
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            ui.label(RichText::new(tr("Messwerkzeuge")).strong().size(15.0));
            ui.label(RichText::new(trf!("({n} von {MAX_TOOLS})", n = self.tools.len(), MAX_TOOLS = MAX_TOOLS)).color(colors().muted));
            self.undo_buttons(ui);
        });
        if self.tools.is_empty() {
            ui.label(RichText::new(tr("Wählen Sie links + (Punkt), ⬜ (Bereich) oder ╱ (Linie) und klicken bzw. ziehen Sie im Bild.")).color(colors().muted));
        }
        let mut remove: Option<u32> = None;
        let mut select: Option<u32> = None;
        let selected = self.selected_tool;
        let names: Vec<(u32, String)> = self.tools.iter().map(|t| (t.id, t.name.clone())).collect();
        let name_of = |id: u32| names.iter().find(|n| n.0 == id).map(|n| n.1.as_str()).unwrap_or("?");
        let picture_e = self.emission.emissivity;
        let (fw, fh) = self.frame_size();
        let mut copy: Option<u32> = None;
        for t in &mut self.tools {
            let sel = selected == Some(t.id);
            let fill = if t.in_alarm {
                colors().card_alarm
            } else if sel {
                colors().card_chosen
            } else {
                colors().card
            };
            egui::Frame::new()
                .fill(fill)
                .corner_radius(6.0)
                .inner_margin(8.0)
                .stroke(Stroke::new(1.0, if sel { readable(t.color, theme::LINE) } else { Color32::TRANSPARENT }))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        let (r, resp) = ui.allocate_exact_size(Vec2::new(12.0, 12.0), Sense::click());
                        ui.painter().rect(r, 3.0, t.color, Stroke::new(1.0, colors().border), StrokeKind::Inside);
                        if resp.clicked() {
                            select = Some(t.id);
                        }
                        ui.add(egui::TextEdit::singleline(&mut t.name).desired_width(46.0));
                        ui.label(RichText::new(t.kind_name()).color(colors().muted).small());
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if ui.small_button("🗑").on_hover_text(tr("Löschen")).clicked() {
                                remove = Some(t.id);
                            }
                            if sel && !t.is_diff() && ui.small_button("📋").on_hover_text(tr("Kopie anlegen (auch Strg+C, Strg+V)")).clicked() {
                                copy = Some(t.id);
                            }
                            let v = tool_value(t);
                            ui.label(RichText::new(t.fmt(v, u)).size(18.0).strong().color(if t.in_alarm { colors().error } else { colors().strong }));
                        });
                    });
                    match t.shape {
                        Shape::Spot { .. } if sel => {}
                        Shape::Spot { x, y } => {
                            ui.label(RichText::new(trf!("Position {x} / {y}  ·  3×3-Mittel", x = x as i32, y = y as i32)).color(colors().muted).small());
                        }
                        Shape::Delta { a, b } => {
                            ui.label(RichText::new(trf!("{a} minus {b}", a = name_of(a), b = name_of(b))).color(colors().muted).small());
                        }
                        _ => {
                            ui.label(
                                RichText::new(trf!("Max {max}  ·  Ø {avg}  ·  Min {min}", max = fmt_t(t.reading.max, u), avg = fmt_t(t.reading.avg, u), min = fmt_t(t.reading.min, u)))
                                .small(),
                            );
                            ui.horizontal(|ui| {
                                ui.label(RichText::new(tr("Anzeige/Verlauf:")).small().color(colors().muted));
                                for (i, m) in Metric::ALL.iter().enumerate() {
                                    let on = t.metrics[i];
                                    if ui
                                        .add(egui::Button::new(RichText::new(m.name()).small()).selected(on))
                                        .on_hover_text(tr("Mehrere wählbar – im Bild, im Verlauf und auf Fotos"))
                                        .clicked()
                                    {
                                        t.metrics[i] = !on;
                                    }
                                }
                            });
                        }
                    }
                    if sel {
                        edit::position_ui(ui, &mut t.shape, fw, fh);
                    }
                    let diff = t.is_diff();
                    if !t.shape.single() {
                        ui.horizontal(|ui| {
                            ui.checkbox(&mut t.in_chart, RichText::new(tr("im Verlauf")).small());
                            own_eps_box(ui, &mut t.emissivity, picture_e);
                            own_eps_value(ui, &mut t.emissivity);
                        });
                        for (label, over) in [(tr("Alarm >"), true), (tr("Alarm <"), false)] {
                            let (on, limit, metric) = if over { (&mut t.hi_on, &mut t.hi, &mut t.hi_metric) } else { (&mut t.lo_on, &mut t.lo, &mut t.lo_metric) };
                            ui.horizontal(|ui| {
                                ui.checkbox(on, RichText::new(label).small());
                                ui.add_enabled(*on, temp_dv(limit, u));
                                ui.add_enabled_ui(*on, |ui| {
                                    ui.label(RichText::new(tr("zählt:")).small().color(colors().muted));
                                    for m in Metric::ALL {
                                        ui.add(egui::Button::new(RichText::new(m.name()).small()).selected(*metric == m))
                                            .on_hover_text(trf!("{what} des Werkzeugs mit dieser Grenze vergleichen", what = m.long()))
                                            .clicked()
                                            .then(|| *metric = m);
                                    }
                                });
                            });
                        }
                        alarm::wait_ui(ui, t);
                        if sel || t.rate.used() {
                            rate::rate_ui(ui, t, u);
                        }
                        return;
                    }
                    ui.horizontal(|ui| {
                        ui.checkbox(&mut t.in_chart, RichText::new(tr("im Verlauf")).small());
                        ui.checkbox(&mut t.hi_on, RichText::new(tr("Alarm >")).small());
                        ui.add_enabled(t.hi_on, if diff { diff_dv(&mut t.hi, u) } else { temp_dv(&mut t.hi, u) });
                    });
                    ui.horizontal(|ui| {
                        let x = ui.cursor().left();
                        if !diff {
                            own_eps_box(ui, &mut t.emissivity, picture_e);
                        }
                        ui.add_space(92.0 - (ui.cursor().left() - x));
                        ui.checkbox(&mut t.lo_on, RichText::new(tr("Alarm <")).small());
                        ui.add_enabled(t.lo_on, if diff { diff_dv(&mut t.lo, u) } else { temp_dv(&mut t.lo, u) });
                        own_eps_value(ui, &mut t.emissivity);
                    });
                    alarm::wait_ui(ui, t);
                    if sel || t.rate.used() {
                        rate::rate_ui(ui, t, u);
                    }
                });
            ui.add_space(4.0);
        }
        if let Some(id) = select {
            self.selected_tool = Some(id);
        }
        if let Some(t) = copy.and_then(|id| self.tools.iter().find(|t| t.id == id)) {
            let text = edit::clip_text(t);
            self.paste_tool(&text);
        }
        if let Some(id) = remove {
            self.remove_tool(id);
        }
        self.delta_ui(ui);
        self.alarm_ui(ui);
        self.templates_ui(ui);
        ui.add_space(8.0);
        ui.label(RichText::new(tr("Ereignisse")).strong().size(15.0));
        egui::Frame::new().fill(colors().plot).corner_radius(6.0).inner_margin(6.0).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.set_min_height(90.0);
            for e in self.events.iter().take(40) {
                let col = if e.contains('⚠') { colors().error } else { colors().text };
                ui.label(RichText::new(e).small().color(col));
            }
        });
    }

    fn tab_image(&mut self, ui: &mut egui::Ui) {
        section(ui, tr("Farbpalette"));
        egui::Grid::new("palettes").num_columns(2).spacing([8.0, 6.0]).show(ui, |ui| {
            for (i, p) in Palette::ALL.iter().enumerate() {
                let lut = p.lut();
                let (r, resp) = ui.allocate_exact_size(Vec2::new(140.0, 30.0), Sense::click());
                let painter = ui.painter();
                for k in 0..70 {
                    let f = k as f32 / 70.0;
                    let rr = Rect::from_min_max(
                        Pos2::new(r.left() + f * r.width(), r.top()),
                        Pos2::new(r.left() + (k + 1) as f32 / 70.0 * r.width() + 0.5, r.top() + 14.0),
                    );
                    painter.rect_filled(rr, 0.0, lut[(f * 255.0) as usize]);
                }
                let sel = self.palette == *p;
                painter.text(Pos2::new(r.left(), r.bottom()), Align2::LEFT_BOTTOM, p.name(), FontId::proportional(11.0), if sel { colors().accent } else { colors().text });
                if sel {
                    painter.rect_stroke(Rect::from_min_max(r.min, Pos2::new(r.right(), r.top() + 14.0)), 2.0, Stroke::new(2.0, colors().accent), StrokeKind::Outside);
                }
                if resp.clicked() {
                    self.palette = *p;
                }
                if i % 2 == 1 {
                    ui.end_row();
                }
            }
        });
        section(ui, tr("Temperaturbereich der Farben"));
        ui.horizontal(|ui| {
            ui.selectable_value(&mut self.range_mode, RangeMode::Auto, tr("Automatisch"));
            ui.selectable_value(&mut self.range_mode, RangeMode::Manual, tr("Fest"));
        });
        ui.add_enabled_ui(self.range_mode == RangeMode::Manual, |ui| {
            ui.horizontal(|ui| {
                ui.label(tr("von"));
                ui.add(temp_dv(&mut self.man_lo, self.unit));
                ui.label(tr("bis"));
                ui.add(temp_dv(&mut self.man_hi, self.unit));
            });
        });
        if ui.button(tr("Aktuellen Bereich übernehmen")).on_hover_text(tr("Aktuelle Min/Max-Werte als festen Bereich verwenden")).clicked() {
            self.keep_range();
        }
        ui.checkbox(&mut self.spread, tr("Farben nach Häufigkeit verteilen")).on_hover_text(tr("Viele Farben für häufige Temperaturen, wenige für seltene. Kleine Unterschiede bleiben sichtbar, auch neben etwas sehr Heißem. Messwerte ändern sich nicht."));
        section(ui, tr("Isotherme (Hervorhebung)"));
        ui.horizontal(|ui| {
            ui.checkbox(&mut self.iso_on, "");
            egui::ComboBox::from_id_salt("iso_mode")
                .width(96.0)
                .selected_text(IsoMode::ALL.iter().find(|m| m.0 == self.iso_mode).map_or("", |m| tr(m.2)))
                .show_ui(ui, |ui| {
                    for (m, _, name) in IsoMode::ALL {
                        ui.selectable_value(&mut self.iso_mode, m, tr(name));
                    }
                });
            if self.iso_mode == IsoMode::Dew {
                ui.label("+");
                ui.add(diff_dv(&mut self.iso_margin, self.unit).range(0.0..=10.0)).on_hover_text(tr("Auch markieren, was bis zu diesem Abstand über dem Taupunkt liegt"));
            }
            if matches!(self.iso_mode, IsoMode::Above | IsoMode::Between) {
                ui.add(temp_dv(&mut self.iso_above, self.unit));
            }
            if self.iso_mode == IsoMode::Between {
                ui.label(tr("und"));
            }
            if matches!(self.iso_mode, IsoMode::Below | IsoMode::Between) {
                ui.add(temp_dv(&mut self.iso_to, self.unit));
            }
            ui.color_edit_button_srgba(&mut self.iso_color);
        });
        if self.iso_mode == IsoMode::Dew {
            let t = trf!("Taupunkt {dew} bei {air} und {percent} % Luftfeuchte. Beides steht im Reiter „Emission“.", dew = self.dew_text(), air = fmt_t(self.emission.ambient_c, self.unit), percent = fmt_num(self.emission.humidity * 100.0, 0));
            ui.label(RichText::new(t).small().color(colors().muted));
        }
        section(ui, tr("Darstellung"));
        ui.checkbox(&mut self.smooth_view, tr("Bild weich zeichnen (Interpolation)"));
        ui.horizontal(|ui| {
            ui.label(tr("Rauschfilter"));
            for (v, n) in [(0u8, tr("Aus")), (1, tr("Leicht")), (2, tr("Mittel|Stärke")), (3, tr("Stark"))] {
                ui.selectable_value(&mut self.noise_filter, v, n);
            }
        });
        ui.horizontal(|ui| {
            ui.label(tr("Drehung"));
            for (v, n) in [(0u8, "0°"), (1, "90°"), (2, "180°"), (3, "270°")] {
                ui.selectable_value(&mut self.rotation, v, n);
            }
        });
        ui.horizontal(|ui| {
            ui.checkbox(&mut self.flip_h, tr("Horizontal spiegeln"));
            ui.checkbox(&mut self.flip_v, tr("Vertikal spiegeln"));
        });
        ui.horizontal(|ui| {
            ui.label(tr("Einheit"));
            ui.selectable_value(&mut self.unit, TempUnit::Celsius, "°C");
            ui.selectable_value(&mut self.unit, TempUnit::Fahrenheit, "°F");
            ui.selectable_value(&mut self.unit, TempUnit::Kelvin, "K");
        });
        ui.horizontal(|ui| {
            ui.checkbox(&mut self.show_max, tr("Max-Marke"));
            ui.checkbox(&mut self.show_min, tr("Min-Marke"));
            ui.checkbox(&mut self.show_center, tr("Mitte"));
        });
        section(ui, tr("Oberfläche"));
        egui::Grid::new("interface").num_columns(2).spacing([10.0, 8.0]).show(ui, |ui| {
            // also readable for someone who does not understand the language just set
            ui.label(if lang::lang() == lang::Lang::De { "Sprache / Language" } else { "Language / Sprache" }).on_hover_text(tr("Automatisch: Sprache von Windows"));
            ui.horizontal(|ui| {
                for c in LangChoice::ALL {
                    if ui.selectable_label(self.lang == c, c.name()).clicked() {
                        self.lang = c;
                        self.use_language();
                    }
                }
            });
            ui.end_row();
            ui.label(tr("Design")).on_hover_text(tr("System: wie in Windows eingestellt"));
            ui.horizontal(|ui| {
                for d in Design::ALL {
                    if ui.selectable_label(self.design == d, d.name()).clicked() {
                        self.design = d;
                        d.apply(ui.ctx());
                    }
                }
            });
            ui.end_row();
        });
    }

    /// Name of the material whose emissivity is set.
    fn current_material(&self) -> Option<String> {
        let list = self.materials();
        let fits = |m: &&(String, f32)| (m.1 - self.emission.emissivity).abs() < 0.001;
        let chosen = list.iter().filter(fits).find(|m| Some(&m.0) == self.material.as_ref());
        chosen.or_else(|| list.iter().find(fits)).map(|m| m.0.clone())
    }

    fn tab_emission(&mut self, ui: &mut egui::Ui) {
        section(ui, tr("Emissionsgrad ε"));
        ui.add(egui::Slider::new(&mut self.emission.emissivity, 0.01..=1.0).step_by(0.01).custom_formatter(|n, _| fmt_num(n as f32, 2)).custom_parser(parse_number));
        ui.horizontal(|ui| {
            ui.label(tr("Material:"));
            let cur = self.current_material().unwrap_or_else(|| tr("eigener Wert").into());
            let shown = lang::material(&cur);
            egui::ComboBox::from_id_salt("material").width(190.0).selected_text(shown).show_ui(ui, |ui| {
                for (name, e) in self.materials() {
                    if ui.selectable_label(name == cur, format!("{}  ({})", lang::material(&name), fmt_num(e, 2))).clicked() {
                        self.emission.emissivity = e;
                        self.material = Some(name);
                    }
                }
            });
        });
        self.own_materials_ui(ui);
        if self.stats.none > 0 && !self.temps.is_empty() {
            let part = self.stats.none as f32 * 100.0 / self.temps.len() as f32;
            let percent = if part < 0.1 { trf!("unter {p}", p = fmt_num(0.1, 1)) } else { fmt_num(part, 1) };
            ui.label(RichText::new(trf!("⚠ {percent} % des Bildes haben keinen Wert: Dort kommt weniger Strahlung an, als die Spiegelung der Umgebung allein ergäbe. Emissionsgrad oder reflektierte Temperatur passen nicht.", percent = percent)).small().color(colors().error));
        }
        ui.label(RichText::new(tr("Glänzende Metalle spiegeln stark – dort am besten mattes Klebeband aufkleben oder Kreidespray auftragen (ε 0,95) und darauf messen.")).small().color(colors().muted));
        self.known_ui(ui);
        section(ui, tr("Umgebung"));
        egui::Grid::new("env").num_columns(2).spacing([10.0, 8.0]).show(ui, |ui| {
            ui.label(tr("Reflektierte Temperatur"));
            ui.add(temp_dv(&mut self.emission.reflected_c, self.unit));
            ui.end_row();
            ui.label(tr("Lufttemperatur"));
            ui.add(temp_dv(&mut self.emission.ambient_c, self.unit));
            ui.end_row();
            ui.label(tr("Entfernung"));
            ui.add(egui::DragValue::new(&mut self.emission.distance_m).speed(0.05).range(0.0..=100.0).suffix(" m").custom_formatter(|n, _| fmt_num(n as f32, 2)).custom_parser(parse_number));
            ui.end_row();
            let mut hum = self.emission.humidity * 100.0;
            ui.label(tr("Luftfeuchte"));
            if ui.add(egui::DragValue::new(&mut hum).speed(1.0).range(0.0..=100.0).suffix(" %").max_decimals(0)).changed() {
                self.emission.humidity = hum / 100.0;
            }
            ui.end_row();
            ui.label(tr("Korrektur (Offset)"));
            ui.add(diff_dv(&mut self.emission.offset_c, self.unit).range(-20.0..=20.0));
            ui.end_row();
        });
        ui.label(RichText::new(trf!("Geschätzte Luft-Durchlässigkeit: {percent} %", percent = fmt_num(self.emission.transmission() * 100.0, 1))).small().color(colors().muted));
        ui.label(RichText::new(trf!("Taupunkt der Luft: {dew}", dew = self.dew_text())).small().color(colors().muted));
        ui.add_space(6.0);
        if ui.button(tr("Zurücksetzen (ε 0,95 · 22 °C · 1 m)")).clicked() {
            // the calibration is not a guess about the object, it has its own button
            self.emission = EmissionSettings { cal: self.emission.cal, ..Default::default() };
        }
        self.cal_ui(ui);
        section(ui, tr("So wird gerechnet"));
        ui.label(
            RichText::new(
                tr("Die Kamera liefert für jedes Pixel einen Rohwert. Die App rechnet daraus mit Emissionsgrad, reflektierter Temperatur und Luftweg die Objekttemperatur. Weil Rohdaten-Aufnahmen die Originalwerte speichern, können Sie diese Einstellungen auch nachträglich ändern und die Aufnahme neu auswerten."),
            )
            .small()
            .color(colors().muted),
        );
        if let Some(f) = &self.frame {
            let c = f.get(f.w / 2, f.h / 2);
            ui.label(
                RichText::new(trf!("Bildmitte: Rohwert {raw} → scheinbar {apparent} → korrigiert {corrected}", raw = c, apparent = fmt_t(c as f32 / 64.0 - 273.15, self.unit), corrected = fmt_t(self.lut.c(c), self.unit)))
                .small(),
            );
        }
    }

    fn tab_capture(&mut self, ui: &mut egui::Ui) {
        section(ui, tr("Speicherort"));
        let r = ui.add(egui::TextEdit::singleline(&mut self.out_dir_text).desired_width(ui.available_width() - 4.0));
        if r.lost_focus() {
            self.out_dir = PathBuf::from(self.out_dir_text.trim());
        }
        ui.horizontal(|ui| {
            if ui.button(tr("📁 Ändern …")).clicked() {
                if let Some(d) = rfd::FileDialog::new().set_title(tr("Speicherort wählen")).pick_folder() {
                    self.out_dir = d;
                    self.out_dir_text = self.out_dir.display().to_string();
                }
            }
            if ui.button(tr("Im Explorer öffnen")).clicked() {
                if let Ok(d) = self.ensure_out_dir() {
                    open_folder(&d);
                }
            }
            if ui.button(tr("🗂 Übersicht")).on_hover_text(tr("Übersicht der Aufnahmen mit kleinen Bildern")).clicked() {
                self.show_gallery();
            }
        });
        if let Some(free) = self.disk_free {
            let hours = free as f64 / (self.raw_rate() * 3600.0);
            let col = if free < DISK_WARN { colors().error } else { colors().muted };
            let t = trf!("Frei: {free} – reicht für etwa {hours} Stunden Rohdaten", free = fmt_bytes(free), hours = fmt_num(hours as f32, if hours < 10.0 { 1 } else { 0 }));
            ui.label(RichText::new(t).small().color(col));
        }
        ui.checkbox(&mut self.csv_german, tr("CSV für deutsches Excel (; und Komma)"));

        if ui.add(big_button(tr("📄 Messbericht …"), self.report.open)).on_hover_text(tr("Bild, Messwerte, Verlauf und Alarme als druckbare Datei")).clicked() {
            self.report.open = !self.report.open;
        }
        if ui.add(big_button(tr("📊 Viele Aufnahmen auswerten …"), self.batch.open)).on_hover_text(tr("Alle Rohdaten eines Ordners mit denselben Messwerkzeugen: eine Tabelle mit einer Zeile je Aufnahme")).clicked() {
            if self.batch.open {
                self.batch.open = false;
            } else {
                self.show_batch();
            }
        }
        self.export_ui(ui);
        section(ui, tr("🏷 Beschriftung (Foto, Intervall, Video)"));
        ui.add_enabled_ui(self.video.is_none(), |ui| {
            ui.checkbox(&mut self.cap_labels, tr("Messwerte an Messpunkten, Bereichen und Linien"));
            ui.checkbox(&mut self.cap_scale, tr("Farbskala mit Temperaturen"));
            ui.checkbox(&mut self.cap_info, tr("Datum, Uhrzeit und Max/Min/Mitte darunter"));
        });

        section(ui, tr("📷 Foto"));
        ui.horizontal(|ui| {
            ui.label(tr("Größe"));
            for s in [1u32, 2, 4, 6] {
                ui.selectable_value(&mut self.photo_scale, s, format!("{}×", s));
            }
        });
        ui.checkbox(&mut self.photo_marks, tr("Messwerkzeuge einzeichnen"));
        ui.checkbox(&mut self.photo_raw, tr("Rohdaten mitspeichern (.tcraw, für spätere Auswertung)"));
        ui.checkbox(&mut self.photo_csv, tr("Temperatur-Tabelle mitspeichern (CSV, jedes Pixel)"));
        if ui.add(big_button(tr("📷 Foto aufnehmen"), false)).clicked() {
            self.take_photo();
        }

        section(ui, tr("⏱ Intervall-Fotos"));
        ui.add_enabled_ui(!self.interval.active, |ui| {
            ui.horizontal(|ui| {
                ui.label(tr("alle"));
                ui.add(egui::DragValue::new(&mut self.interval.every_s).speed(0.5).range(0.5..=86400.0).suffix(" s").custom_formatter(|n, _| fmt_num(n as f32, 1)).custom_parser(parse_number));
                ui.label(tr("Anzahl"));
                ui.add(egui::DragValue::new(&mut self.interval.max_count).speed(1.0).range(0..=100000));
            });
            ui.label(RichText::new(tr("Anzahl 0 = unbegrenzt. Jede Serie bekommt einen eigenen Ordner.")).small().color(colors().muted));
        });
        let it = if self.interval.active { trf!("⏹ Stoppen ({photos})", photos = lang::photos(self.interval.count)) } else { tr("⏱ Intervall starten").into() };
        if ui.add(big_button(&it, self.interval.active)).clicked() {
            self.toggle_interval();
        }

        section(ui, tr("⏺ Video"));
        let (fw, fh) = self.frame_size();
        ui.add_enabled_ui(self.video.is_none(), |ui| {
            ui.horizontal(|ui| {
                ui.label(tr("Größe"));
                for s in [1u32, 2, 3, 4] {
                    ui.selectable_value(&mut self.video_scale, s, format!("{}×", s))
                        .on_hover_text(trf!("{w}×{h} Pixel", w = fw as u32 * s, h = fh as u32 * s));
                }
            });
            ui.checkbox(&mut self.video_with_csv, tr("Messwerte jedes Bildes als CSV dazu"));
        });
        let vt = if let Some(v) = &self.video {
            trf!("⏹ Stoppen ({time}, {frames})", time = fmt_dur(v.started.elapsed().as_secs()), frames = lang::pictures(v.frames))
        } else {
            tr("⏺ Video starten").into()
        };
        if ui.add(big_button(&vt, self.video.is_some())).clicked() {
            self.toggle_video();
        }
        ui.label(RichText::new(tr("Format: AVI (Motion-JPEG), läuft in den meisten Playern.")).small().color(colors().muted));

        section(ui, tr("📡 Netzwerk-Stream"));
        ui.add_enabled_ui(self.stream.is_none(), |ui| {
            ui.horizontal(|ui| {
                ui.radio_value(&mut self.stream_network, true, tr("im Netzwerk"));
                ui.radio_value(&mut self.stream_network, false, tr("nur dieser PC"));
                ui.label(tr("Port"));
                ui.add(egui::DragValue::new(&mut self.stream_port).range(1024..=65535).speed(1.0));
            });
        });
        ui.horizontal(|ui| {
            ui.label(tr("Größe"));
            for s in [1u32, 2, 3] {
                ui.selectable_value(&mut self.stream_scale, s, format!("{}×", s));
            }
            ui.label(tr("Bilder/s"));
            egui::ComboBox::from_id_salt("stream_fps").width(50.0).selected_text(fmt_num(self.stream_fps, 0)).show_ui(ui, |ui| {
                for f in [2.0f32, 5.0, 10.0, 15.0, 25.0] {
                    ui.selectable_value(&mut self.stream_fps, f, fmt_num(f, 0));
                }
            });
        });
        ui.checkbox(&mut self.remote_on, tr("Fernsteuerung im Browser erlauben (mit Passwort)"));
        ui.add_enabled_ui(self.remote_on, |ui| {
            ui.horizontal(|ui| {
                ui.label(tr("Passwort"));
                ui.add(egui::TextEdit::singleline(&mut self.remote_pw).password(true).desired_width(160.0));
            });
            if self.remote_on && self.remote_pw.chars().count() < 4 {
                ui.label(RichText::new(tr("Mindestens 4 Zeichen – vorher bleibt die Steuerung gesperrt.")).small().color(colors().error));
            }
        });
        let st = if let Some(s) = &self.stream { trf!("⏹ Stream beenden ({viewers})", viewers = lang::viewers(s.viewers())) } else { tr("📡 Stream starten").into() };
        if ui.add(big_button(&st, self.stream.is_some())).clicked() {
            self.toggle_stream();
        }
        if let Some(s) = &self.stream {
            ui.label(RichText::new(tr("Im Browser öffnen:")).small());
            for u in s.urls() {
                ui.hyperlink_to(RichText::new(&u).monospace(), &u);
            }
            ui.label(RichText::new(trf!("Für VLC/OBS: {url}stream.mjpg", url = s.urls()[0])).small().color(colors().muted));
            if self.remote_password().is_some() {
                let u = format!("{}steuerung", s.urls()[0]);
                ui.horizontal(|ui| {
                    ui.label(RichText::new(tr("Steuerung:")).small());
                    ui.hyperlink_to(RichText::new(&u).monospace(), &u);
                });
                if s.sessions() > 0 {
                    ui.label(RichText::new(trf!("{n} Steuerung(en) angemeldet", n = s.sessions())).small().color(colors().accent));
                }
            }
        }
        ui.label(
            RichText::new(tr("Zeigt Live-Bild mit Beschriftung und die Messwerte auf einer Webseite. Ansehen geht ohne Passwort – „im Netzwerk“ kann also jedes Gerät im selben Netz zusehen. Die Steuerseite verlangt das Passwort; es wird unverschlüsselt (HTTP) übertragen, daher nur in vertrauenswürdigen Netzen nutzen und kein Passwort verwenden, das woanders gilt. Das Passwort wird nicht gespeichert. Beim ersten Start fragt die Windows-Firewall nach."))
                .small()
                .color(colors().muted),
        );

        section(ui, tr("💾 Rohdaten-Aufzeichnung"));
        ui.add_enabled_ui(self.raw_rec.is_none(), |ui| {
            ui.horizontal(|ui| {
                ui.label(tr("Zeitraffer: ein Bild alle"));
                ui.add(egui::DragValue::new(&mut self.raw_every).speed(0.2).range(0.0..=3600.0).suffix(" s").custom_formatter(|n, _| fmt_num(n as f32, 1)).custom_parser(parse_number))
                    .on_hover_text(tr("0 zeichnet jedes Bild auf. Mit 10 s passt ein ganzer Tag in etwa 850 MB."));
            });
        });
        let rt = if let Some(r) = &self.raw_rec { trf!("⏹ Stoppen ({frames}, {size})", frames = lang::pictures(r.frames), size = fmt_bytes(r.bytes())) } else { tr("💾 Rohdaten aufzeichnen").into() };
        ui.checkbox(&mut self.raw_pack, tr("Rohdaten verlustfrei verkleinern"))
            .on_hover_text(tr("Gilt für alle neuen Rohdaten, auch bei Fotos und Alarmen. Jeder Messwert bleibt genau erhalten. Programmversionen bis 0.10.1 können solche Dateien nicht öffnen."));
        if ui.add(big_button(&rt, self.raw_rec.is_some())).clicked() {
            self.toggle_raw();
        }
        ui.label(
            RichText::new(tr("Speichert die echten Messwerte jedes Bildes (ca. 2,4 MB/s). Mit „Aufnahme öffnen“ abspielen und mit anderen Emissionseinstellungen neu auswerten."))
                .small()
                .color(colors().muted),
        );

        section(ui, tr("📝 Temperatur-Protokoll"));
        ui.add_enabled_ui(self.logger.is_none(), |ui| {
            ui.horizontal(|ui| {
                ui.label(tr("Eintrag alle"));
                ui.add(egui::DragValue::new(&mut self.log_every).speed(0.2).range(0.0..=3600.0).suffix(" s").custom_formatter(|n, _| fmt_num(n as f32, 1)).custom_parser(parse_number));
            });
        });
        let lt = if let Some((l, _)) = &self.logger { trf!("⏹ Stoppen ({rows})", rows = lang::rows(l.rows)) } else { tr("📝 Protokoll starten").into() };
        if ui.add(big_button(&lt, self.logger.is_some())).clicked() {
            self.toggle_logger();
        }
        ui.label(RichText::new(tr("Schreibt Max, Min, Mittel, Bildmitte und alle Messwerkzeuge mit Uhrzeit in eine CSV-Datei.")).small().color(colors().muted));

        section(ui, tr("⚙ Einstellungen"));
        ui.label(
            RichText::new(tr("Darstellung, Emissionswerte, Messwerkzeuge mit Alarmgrenzen und Aufnahme-Optionen gelten beim nächsten Start wieder. Sie stehen nur auf diesem PC; das Passwort der Fernsteuerung wird nicht gespeichert."))
                .small()
                .color(colors().muted),
        );
        if !self.reset_ask {
            self.reset_ask = ui.add_enabled(!self.is_recording(), egui::Button::new(tr("Alles zurücksetzen …"))).clicked();
        } else {
            ui.label(tr("Alle Einstellungen und Messwerkzeuge auf den Stand des ersten Starts setzen?"));
            ui.horizontal(|ui| {
                if ui.add_enabled(!self.is_recording(), egui::Button::new(tr("Ja, zurücksetzen"))).clicked() {
                    self.reset_settings();
                    self.reset_ask = false;
                }
                if ui.button(tr("Abbrechen")).clicked() {
                    self.reset_ask = false;
                }
            });
        }
    }

    // ------------------------------------------------------------ UI: chart

    /// Times shown in the chart.
    fn chart_range(&self) -> (f64, f64) {
        if let Some(z) = self.chart_zoom {
            return z;
        }
        let end = self.chart_now;
        // a short recording fills the whole width; live curves start with 10 seconds
        let least = if matches!(self.source, Source::Playback(_)) { 0.5 } else { 10.0 };
        let start = if self.chart_window > 0.0 { end - self.chart_window } else { self.history.times.first().copied().unwrap_or(0.0).min(end - least) };
        (start, end)
    }

    /// Texts of the buttons that show and hide the curves.
    fn curve_texts(&self) -> Vec<String> {
        let picture = self.history.series.iter().filter(|s| s.key < KEY_TOOL).map(|s| format!("■ {}", s.name));
        let tools = self.tools.iter().map(|t| {
            let unit = if t.is_diff() { format!(" [{}]", t.unit(self.unit)) } else { String::new() };
            format!("■ {}{unit}", t.name)
        });
        picture.chain(tools).collect()
    }

    fn curve_buttons(&mut self, ui: &mut egui::Ui) {
        let mut texts = self.curve_texts().into_iter();
        let button = |on: bool, color: Color32, text: Option<String>| {
            let text = RichText::new(text.unwrap_or_default()).color(if on { readable(color, theme::TEXT) } else { colors().muted });
            egui::Button::new(text).selected(on).small()
        };
        for s in self.history.series.iter_mut().filter(|s| s.key < KEY_TOOL) {
            if ui.add(button(s.visible, s.color, texts.next())).clicked() {
                s.visible = !s.visible;
            }
        }
        for t in &mut self.tools {
            let mut r = ui.add(button(t.in_chart, t.color, texts.next()));
            if t.is_diff() {
                r = r.on_hover_text(tr("Differenzen haben eine eigene Skala am rechten Rand"));
            }
            if r.clicked() {
                t.in_chart = !t.in_chart;
            }
        }
    }

    fn chart_panel(&mut self, ui: &mut egui::Ui) {
        ui.add_space(4.0);
        let mut curves_fit = true;
        ui.horizontal(|ui| {
            ui.label(RichText::new(tr("📈 Temperaturverlauf")).strong().size(15.0));
            ui.add_space(10.0);
            for (w, n) in [(60.0, tr("1 min")), (120.0, tr("2 min")), (600.0, tr("10 min")), (1800.0, tr("30 min")), (3600.0, tr("1 h")), (0.0, tr("alles"))] {
                if ui.selectable_label(self.chart_zoom.is_none() && self.chart_window == w, n).clicked() {
                    self.chart_window = w;
                    self.chart_zoom = None;
                }
            }
            if self.chart_zoom.is_some() && ui.add(egui::Button::new("🔍 ✕").selected(true)).on_hover_text(tr("Vergrößerung aufheben (Doppelklick in den Verlauf)")).clicked() {
                self.chart_zoom = None;
            }
            ui.separator();
            // beside the buttons at the right, or in rows of their own
            let texts = self.curve_texts();
            let texts: Vec<&str> = texts.iter().map(String::as_str).collect();
            curves_fit = buttons_width(ui, &texts) <= ui.available_width() - 370.0;
            if curves_fit {
                self.curve_buttons(ui);
            }
            for t in &self.tools {
                for (k, name, col, _, vis) in tool_series(t, &t.reading) {
                    if let Some(s) = self.history.series.iter_mut().find(|s| s.key == k) {
                        s.visible = vis;
                        s.name = name;
                        s.color = col;
                    }
                }
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui.button(tr("CSV-Export")).on_hover_text(tr("Ganzen Verlauf als CSV speichern")).clicked() {
                    self.export_history();
                }
                if ui.button(tr("Leeren")).clicked() {
                    self.history.clear();
                    self.chart_zoom = None;
                }
                if ui
                    .add(egui::Button::new(if self.chart_paused { "▶" } else { "⏸" }).selected(self.chart_paused))
                    .on_hover_text(tr("Anzeige anhalten (Messung läuft weiter)"))
                    .clicked()
                {
                    self.chart_paused = !self.chart_paused;
                }
                if ui.add_enabled(!self.history.times.is_empty(), egui::Button::new("📌")).on_hover_text(tr("Marke mit Text im Verlauf setzen (M)")).clicked() {
                    self.add_mark();
                }
                egui::ComboBox::from_id_salt("rate")
                    .width(70.0)
                    .selected_text(format!("{} s", fmt_num(self.sample_every as f32, 1)))
                    .show_ui(ui, |ui| {
                        for r in [0.1, 0.2, 0.5, 1.0, 5.0, 10.0] {
                            ui.selectable_value(&mut self.sample_every, r, format!("{} s", fmt_num(r as f32, 1)));
                        }
                    })
                    .response
                    .on_hover_text(tr("Abstand der Messwerte im Verlauf"));
            });
        });
        if !curves_fit {
            // at most two rows, the rest by scrolling: the chart needs the room
            egui::ScrollArea::vertical().id_salt("curves").max_height(46.0).auto_shrink([false, true]).show(ui, |ui| {
                ui.horizontal_wrapped(|ui| self.curve_buttons(ui));
            });
        }
        self.mark_ui(ui);
        let file_curve = matches!(&self.source, Source::Playback(pb) if pb.store.frames() > 1);
        if file_curve {
            self.chart_now = self.history.times.last().copied().unwrap_or(0.0);
        } else if !self.chart_paused {
            self.chart_now = self.now_s();
        }
        let start_label = self.history.times.first().copied().unwrap_or(0.0);
        let cursor = match &self.source {
            Source::Playback(pb) if file_curve => Some(pb.pos_ms / 1000.0),
            _ => None,
        };
        let act = draw_chart(ui, &self.history, self.chart_range(), self.chart_zoom.is_some(), self.unit, start_label, cursor);
        if let Some(z) = act.zoom {
            self.chart_zoom = z;
        }
        if let Some(t) = act.mark {
            self.edit_mark(t);
        }
        if let Some(t) = act.seek {
            let idx = match &mut self.source {
                Source::Playback(pb) => Some(pb.store.index_at(t * 1000.0 + 0.5)),
                _ => None,
            };
            if let Some(i) = idx {
                if let Source::Playback(pb) = &mut self.source {
                    pb.playing = false;
                }
                self.seek_playback(i);
            }
        }
    }

    /// Strip below the top bar: a lost camera, or a problem that has to be noticed.
    fn notice_strip(&mut self, ui: &mut egui::Ui) {
        if self.outage.is_none() && self.notice.is_none() {
            return;
        }
        egui::Panel::top("notice")
            .frame(egui::Frame::new().fill(colors().notice).inner_margin(egui::Margin::symmetric(12, 6)))
            .show(ui, |ui| {
                if let Some(o) = &self.outage {
                    let mut stop = false;
                    ui.horizontal(|ui| {
                        stop = ui.button(tr("Nicht weiter suchen")).clicked();
                        let rec = if self.is_recording() { tr(" Laufende Aufnahmen bleiben offen.") } else { "" };
                        let t = trf!("⚠ Kamera getrennt seit {secs} s – sie wird gesucht und wieder verbunden.{rec}", secs = o.since.elapsed().as_secs(), rec = rec);
                        ui.label(RichText::new(t).color(Color32::WHITE).strong());
                    });
                    if stop {
                        self.stop_source();
                        self.status = Status::Lost;
                    }
                }
                if let Some(n) = self.notice.clone() {
                    ui.horizontal_wrapped(|ui| {
                        if ui.button(tr("OK")).clicked() {
                            self.notice = None;
                        }
                        ui.label(RichText::new(format!("⚠ {n}")).color(Color32::WHITE).strong());
                    });
                }
            });
    }

    fn status_bar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            let (col, txt) = match &self.source {
                Source::Camera(_) => (colors().ok, tr("LIVE")),
                Source::Demo(_) => (colors().accent, tr("DEMO")),
                Source::Playback(_) => (colors().cold, tr("WIEDERGABE")),
                Source::None => (colors().muted, tr("AUS")),
            };
            let silent = self.last_cam_frame.elapsed().as_secs();
            if matches!(self.source, Source::Camera(_)) && silent >= NO_PICTURE.as_secs() {
                ui.label(RichText::new(trf!("⚠ seit {silent} s kein Bild von der Kamera", silent = silent)).color(colors().error).strong());
            }
            ui.label(RichText::new(format!("● {txt}")).color(col).strong());
            ui.scope(|ui| {
                ui.set_max_width((ui.available_width() * 0.4).max(120.0));
                ui.add(egui::Label::new(RichText::new(self.status.text()).color(colors().text)).truncate());
            });
            ui.separator();
            let (w, h) = self.frame_size();
            ui.label(RichText::new(trf!("{w}×{h} Pixel", w = w, h = h)).color(colors().muted));
            ui.label(RichText::new(trf!("{n} Bilder/s", n = self.frame_times.len())).color(colors().muted));
            ui.label(RichText::new(format!("ε {}", fmt_num(self.emission.emissivity, 2))).color(colors().muted));
            if let Some(s) = &self.stream {
                ui.separator();
                ui.label(RichText::new(trf!("📡 Stream: {viewers}", viewers = lang::viewers(s.viewers()))).color(colors().accent));
            }
            if let Some(c) = &self.can {
                ui.separator();
                let col = if c.errors() > 0 { colors().error } else { colors().accent };
                ui.label(RichText::new(trf!("🚌 CAN: {n} gesendet", n = c.sent())).color(col));
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let font = egui::TextStyle::Small.resolve(ui.style());
                let room = ui.available_width() - 12.0;
                let text = |folder: &str| trf!("Speicherort: {folder}", folder = folder);
                let full = self.out_dir.display().to_string();
                let fits = |p: &str| ui.painter().layout_no_wrap(text(p), font.clone(), Color32::WHITE).size().x <= room;
                if let Some(p) = short_path(&full, fits) {
                    let r = ui.label(RichText::new(text(&p)).color(colors().muted).small());
                    if p != full {
                        r.on_hover_text(full);
                    }
                }
            });
        });
    }

    // ------------------------------------------------------------ UI: analysis window

    /// Asks with which settings a CSV temperature table was calculated, so it can be
    /// turned back into raw values and evaluated again with other settings.
    fn csv_import_window(&mut self, ctx: &egui::Context) {
        let (unit, with) = (self.unit, self.emission.cal);
        let Some(imp) = &mut self.csv_import else { return };
        let mut go = false;
        let mut cancel = false;
        egui::Window::new(tr("CSV-Tabelle öffnen"))
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ctx, |ui| {
                ui.set_max_width(420.0);
                let n = imp.paths.len();
                ui.label(if n == 1 { tr("1 Tabelle gewählt.").to_string() } else { trf!("{n} Tabellen gewählt (werden als Serie geöffnet).", n = n) });
                ui.add_space(4.0);
                ui.label(tr("In der Tabelle stehen fertig berechnete Temperaturen. Damit Sie sie mit anderen Werten neu auswerten können, braucht das Programm die Einstellungen, mit denen sie gespeichert wurden:"));
                ui.add_space(6.0);
                let e = &mut imp.settings;
                egui::Grid::new("csvset").num_columns(2).spacing([10.0, 6.0]).show(ui, |ui| {
                    ui.label(tr("Emissionsgrad ε"));
                    ui.add(egui::DragValue::new(&mut e.emissivity).speed(0.01).range(0.01..=1.0).custom_formatter(|n, _| fmt_num(n as f32, 2)).custom_parser(parse_number));
                    ui.end_row();
                    ui.label(tr("Reflektierte Temperatur"));
                    ui.add(temp_dv(&mut e.reflected_c, unit));
                    ui.end_row();
                    ui.label(tr("Lufttemperatur"));
                    ui.add(temp_dv(&mut e.ambient_c, unit));
                    ui.end_row();
                    ui.label(tr("Entfernung"));
                    ui.add(egui::DragValue::new(&mut e.distance_m).speed(0.05).range(0.0..=100.0).suffix(" m").custom_formatter(|n, _| fmt_num(n as f32, 2)).custom_parser(parse_number));
                    ui.end_row();
                    let mut hum = e.humidity * 100.0;
                    ui.label(tr("Luftfeuchte"));
                    if ui.add(egui::DragValue::new(&mut hum).speed(1.0).range(0.0..=100.0).suffix(" %").max_decimals(0)).changed() {
                        e.humidity = hum / 100.0;
                    }
                    ui.end_row();
                    ui.label(tr("Korrektur (Offset)"));
                    ui.add(diff_dv(&mut e.offset_c, unit).range(-20.0..=20.0));
                    ui.end_row();
                });
                if !with.is_empty() {
                    let mut on = !e.cal.is_empty();
                    if ui.checkbox(&mut on, trf!("Mit dem Abgleich gespeichert ({points})", points = lang::points(with.points().len()))).changed() {
                        e.cal = if on { with } else { Default::default() };
                    }
                }
                ui.label(RichText::new(tr("Vorbelegt sind die aktuellen Einstellungen. Wissen Sie es nicht genau, lassen Sie sie so – angezeigt werden dann genau die Werte aus der Tabelle.")).small().color(colors().muted));
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if ui.add(big_button(tr("Öffnen"), false)).clicked() {
                        go = true;
                    }
                    if ui.button(tr("Abbrechen")).clicked() {
                        cancel = true;
                    }
                });
            });
        if go {
            if let Some(imp) = self.csv_import.take() {
                self.finish_csv_import(imp);
            }
        } else if cancel {
            self.csv_import = None;
        }
    }

    fn analysis_window(&mut self, ctx: &egui::Context) {
        let mut open = self.show_analysis;
        egui::Window::new(tr("📊 Rohdaten-Auswertung"))
            .open(&mut open)
            .default_size([520.0, 560.0])
            .default_pos([380.0, 120.0])
            .show(ctx, |ui| self.analysis_ui(ui));
        self.show_analysis = open;
    }

    fn analysis_ui(&mut self, ui: &mut egui::Ui) {
        let (w, h) = self.frame_size();
        if self.temps.len() != w * h {
            ui.label(tr("Noch kein Bild."));
            return;
        }
        ui.horizontal(|ui| {
            ui.label(tr("Bereich:"));
            let cur = self
                .analysis_region
                .and_then(|id| self.tools.iter().find(|t| t.id == id))
                .map(|t| format!("{} ({})", t.name, t.kind_name()))
                .unwrap_or_else(|| tr("Gesamtes Bild").into());
            egui::ComboBox::from_id_salt("region").width(180.0).selected_text(cur).show_ui(ui, |ui| {
                ui.selectable_value(&mut self.analysis_region, None, tr("Gesamtes Bild"));
                for t in &self.tools {
                    if !t.shape.single() {
                        ui.selectable_value(&mut self.analysis_region, Some(t.id), format!("{} ({})", t.name, t.kind_name()));
                    }
                }
            });
            if self.frozen {
                ui.label(RichText::new(tr("Standbild")).color(colors().accent));
            } else if ui.button(tr("⏸ Standbild")).clicked() {
                self.set_frozen(true);
            }
        });
        let shape = self.analysis_region.and_then(|id| self.tools.iter().find(|t| t.id == id)).map(|t| t.shape);
        let eps = self.analysis_region.and_then(|id| self.tools.iter().find(|t| t.id == id)).and_then(|t| t.emissivity).unwrap_or(self.emission.emissivity);
        let temps = self.temps_with(eps);
        let raw_vals = shape.map(|s| region_values(&s, &temps, w, h)).unwrap_or(temps);
        let is_line = matches!(shape, Some(Shape::Line { .. }));
        let mut sorted = raw_vals.clone();
        let Some(st) = region_stats(&mut sorted) else {
            ui.label(tr("kein Wert"));
            return;
        };
        let u = self.unit;
        let above = raw_vals.iter().filter(|v| **v >= self.analysis_threshold).count();
        egui::Grid::new("stats").num_columns(4).spacing([18.0, 6.0]).striped(true).show(ui, |ui| {
            ui.label(tr("Maximum"));
            ui.label(RichText::new(fmt_t(st.max, u)).color(colors().hot).strong());
            ui.label(tr("Minimum"));
            ui.label(RichText::new(fmt_t(st.min, u)).color(colors().cold).strong());
            ui.end_row();
            ui.label(tr("Mittelwert"));
            ui.label(RichText::new(fmt_t(st.mean, u)).strong());
            ui.label(tr("Median"));
            ui.label(RichText::new(fmt_t(st.median, u)).strong());
            ui.end_row();
            ui.label(tr("Streuung (σ)"));
            ui.label(format!("{} {}", fmt_num(u.from_diff(st.std), 2), u.diff_label()));
            ui.label(tr("Spannweite"));
            ui.label(format!("{} {}", fmt_num(u.from_diff(st.max - st.min), 1), u.diff_label()));
            ui.end_row();
            ui.label(tr("Pixel"));
            ui.label(format!("{}", st.count));
            ui.label(tr("Emissionsgrad"));
            ui.label(fmt_num(eps, 2));
            ui.end_row();
        });
        ui.horizontal(|ui| {
            ui.label(tr("Anteil über"));
            ui.add(temp_dv(&mut self.analysis_threshold, self.unit));
            ui.label(RichText::new(trf!("{percent} %  ({n} Pixel)", percent = fmt_num(above as f32 * 100.0 / st.count as f32, 1), n = above)).strong());
        });
        ui.add_space(4.0);
        ui.label(RichText::new(tr("Häufigkeitsverteilung (Histogramm)")).strong());
        let bins = 60usize;
        let span = (st.max - st.min).max(0.1);
        let mut hist = vec![0u32; bins];
        for v in &sorted {
            let b = (((v - st.min) / span) * bins as f32).floor().clamp(0.0, bins as f32 - 1.0) as usize;
            hist[b] += 1;
        }
        let hmax = *hist.iter().max().unwrap_or(&1) as f32;
        let (r, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 130.0), Sense::hover());
        let p = ui.painter();
        p.rect_filled(r, 4.0, colors().plot);
        let inner = r.shrink2(Vec2::new(8.0, 16.0));
        let bw = inner.width() / bins as f32;
        for (i, c) in hist.iter().enumerate() {
            let t = st.min + (i as f32 + 0.5) / bins as f32 * span;
            let idx = (((t - self.cur_lo) / (self.cur_hi - self.cur_lo).max(0.01)) * 255.0).clamp(0.0, 255.0) as usize;
            let hh = (*c as f32 / hmax.max(1.0)).sqrt() * inner.height();
            let br = Rect::from_min_max(
                Pos2::new(inner.left() + i as f32 * bw, inner.bottom() - hh),
                Pos2::new(inner.left() + (i + 1) as f32 * bw - 1.0, inner.bottom()),
            );
            p.rect_filled(br, 1.0, self.view_lut[idx]);
        }
        let f = FontId::proportional(11.0);
        p.text(Pos2::new(inner.left(), r.bottom() - 2.0), Align2::LEFT_BOTTOM, fmt_t(st.min, u), f.clone(), colors().muted);
        p.text(Pos2::new(inner.right(), r.bottom() - 2.0), Align2::RIGHT_BOTTOM, fmt_t(st.max, u), f.clone(), colors().muted);
        if let Some(pos) = resp.hover_pos() {
            if inner.contains(pos) {
                let i = (((pos.x - inner.left()) / bw) as usize).min(bins - 1);
                let a = st.min + i as f32 / bins as f32 * span;
                let b = a + span / bins as f32;
                p.text(
                    Pos2::new(inner.left(), r.top() + 2.0),
                    Align2::LEFT_TOP,
                    trf!("{a} – {b}: {n} Pixel", a = fmt_num(u.from_c(a), 1), b = fmt_t(b, u), n = hist[i]),
                    f.clone(),
                    colors().strong,
                );
            }
        }
        if is_line && raw_vals.len() > 1 {
            let prof = &raw_vals;
            ui.add_space(6.0);
            ui.label(RichText::new(tr("Temperaturprofil entlang der Linie")).strong());
            let (r, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 130.0), Sense::hover());
            let p = ui.painter();
            p.rect_filled(r, 4.0, colors().plot);
            let inner = r.shrink2(Vec2::new(40.0, 12.0));
            let at = |i: usize, v: f32| {
                Pos2::new(
                    inner.left() + i as f32 / (prof.len() - 1) as f32 * inner.width(),
                    inner.bottom() - (v - st.min) / span * inner.height(),
                )
            };
            // pixels without a value leave a gap
            let mut i = 0;
            for part in prof.split(|v| v.is_nan()) {
                match part {
                    [] => {}
                    [v] => {
                        p.circle_filled(at(i, *v), 1.5, colors().accent);
                    }
                    _ => {
                        p.line(part.iter().enumerate().map(|(k, v)| at(i + k, *v)).collect(), Stroke::new(2.0, colors().accent));
                    }
                }
                i += part.len() + 1;
            }
            p.text(Pos2::new(inner.left() - 4.0, inner.top()), Align2::RIGHT_CENTER, fmt_num(u.from_c(st.max), 1), f.clone(), colors().muted);
            p.text(Pos2::new(inner.left() - 4.0, inner.bottom()), Align2::RIGHT_CENTER, fmt_num(u.from_c(st.min), 1), f.clone(), colors().muted);
            if let Some(pos) = resp.hover_pos() {
                if inner.contains(pos) {
                    let i = (((pos.x - inner.left()) / inner.width()) * (prof.len() - 1) as f32).round() as usize;
                    let v = prof[i.min(prof.len() - 1)];
                    p.text(Pos2::new(inner.right(), r.top() + 2.0), Align2::RIGHT_TOP, trf!("Pixel {n}: {t}", n = i, t = fmt_t(v, u)), f.clone(), colors().strong);
                }
            }
        }
        ui.add_space(6.0);
        ui.horizontal_wrapped(|ui| {
            if ui.button(tr("Temperatur-Tabelle (CSV)")).on_hover_text(tr("Jedes Pixel des aktuellen Bildes in °C")).clicked() {
                if let Ok(dir) = self.ensure_out_dir() {
                    let p = dir.join(format!("{}.csv", free_base(&dir, &timestamp_name("temperaturen"), &[".csv"])));
                    let r = save_matrix_csv(&self.temps, w, h, &self.csv_style(), &p);
                    self.log(match r {
                        Ok(()) => trf!("Temperatur-Tabelle gespeichert: {path}", path = p.display()),
                        Err(e) => trf!("Speichern fehlgeschlagen: {e}", e = e),
                    });
                }
            }
            if ui.button(tr("Rohbild speichern (.tcraw)")).clicked() {
                if let (Ok(dir), Some(f)) = (self.ensure_out_dir(), self.frame.clone()) {
                    let p = dir.join(format!("{}.tcraw", free_base(&dir, &timestamp_name("rohbild"), &[".tcraw", ".tcraw.txt"])));
                    let r = save_raw_single(&f, p.clone(), self.raw_pack);
                    if r.is_ok() {
                        self.write_sidecar(&p, self.picture_time());
                    }
                    self.log(match r {
                        Ok(()) => trf!("Rohbild gespeichert: {path}", path = p.display()),
                        Err(e) => trf!("Speichern fehlgeschlagen: {e}", e = e),
                    });
                }
            }
            if ui.button(tr("📂 Aufnahme öffnen")).clicked() {
                self.open_playback();
            }
            if ui.button(tr("📄 Messbericht …")).clicked() {
                self.report.open = true;
            }
            if ui.button(tr("⇄ Vergleichen …")).on_hover_text(tr("Unterschied zu einer anderen Aufnahme oder einem gemerkten Bild")).clicked() {
                self.show_compare = true;
            }
        });
    }
}

// ---------------------------------------------------------------- free helpers

/// Temperatures of all pixels that `measure` looks at for a line or an area.
fn region_values(shape: &Shape, temps: &[f32], w: usize, h: usize) -> Vec<f32> {
    if let Shape::Line { x0, y0, x1, y1 } = *shape {
        return line_pixels(x0, y0, x1, y1, w, h).iter().map(|(x, y)| temps[y * w + x]).collect();
    }
    let (x0, y0, x1, y1) = shape.bbox();
    let round = matches!(shape, Shape::Area { .. });
    let cl = |v: f32, m: usize| (if round { v.round() } else { v }).clamp(0.0, (m - 1) as f32);
    let (a, b, c, d) = (cl(x0, w).floor() as usize, cl(y0, h).floor() as usize, cl(x1, w).ceil() as usize, cl(y1, h).ceil() as usize);
    let mut v = Vec::new();
    for y in b..=d {
        for x in a..=c {
            if round || shape.contains(x as f32, y as f32) {
                v.push(temps[y * w + x]);
            }
        }
    }
    if v.is_empty() {
        v.push(measure(shape, temps, w, h).value); // tiny outline
    }
    v
}

/// Readings of all tools for one picture. The only place where tool values come from, so
/// display, curve, tables, stream and CAN always agree. `temps`: the picture with `emission`.
fn measure_tools(tools: &[Tool], f: &ThermalFrame, emission: &EmissionSettings, temps: &[f32], luts: &mut LutCache) -> Vec<Reading> {
    let mut own: Vec<(f32, Vec<f32>)> = Vec::new();
    let mut out: Vec<Reading> = tools
        .iter()
        .map(|t| match t.emissivity.filter(|e| *e != emission.emissivity) {
            None => measure(&t.shape, temps, f.w, f.h),
            Some(e) => {
                let i = own.iter().position(|o| o.0 == e).unwrap_or_else(|| {
                    let lut = luts.get(&EmissionSettings { emissivity: e, ..*emission });
                    own.push((e, f.raw.iter().map(|r| lut.c(*r)).collect()));
                    own.len() - 1
                });
                measure(&t.shape, &own[i].1, f.w, f.h)
            }
        })
        .collect();
    for (i, t) in tools.iter().enumerate() {
        if let Shape::Delta { a, b } = t.shape {
            let val = |id: u32| tools.iter().position(|t| t.id == id && !t.is_diff()).map(|k| main_value(&tools[k], &out[k])).unwrap_or(f32::NAN);
            out[i] = Reading::one(val(a) - val(b));
        }
    }
    out
}

fn hex(c: Color32) -> String {
    format!("#{:02x}{:02x}{:02x}", c.r(), c.g(), c.b())
}

fn from_hex(t: &str) -> Option<Color32> {
    let v = t.strip_prefix('#').filter(|h| h.len() == 6)?;
    let v = u32::from_str_radix(v, 16).ok()?;
    Some(Color32::from_rgb((v >> 16) as u8, (v >> 8) as u8, v as u8))
}

/// One line of the settings file: kind (with `@` and its own emissivity), coordinates, colour, shown
/// values, chart, limits (`ja:mittel` = another value than the maximum counts, `ja:max:5` = alarm
/// only after 5 s), name.
fn tool_to_text(t: &Tool, all: &[Tool]) -> String {
    let (kind, xy) = match t.shape {
        Shape::Spot { x, y } => ("punkt", vec![x, y]),
        Shape::Area { x0, y0, x1, y1 } => ("bereich", vec![x0, y0, x1, y1]),
        Shape::Line { x0, y0, x1, y1 } => ("linie", vec![x0, y0, x1, y1]),
        Shape::Circle { cx, cy, r } => ("kreis", vec![cx, cy, r]),
        // a difference names its tools by their position in the list
        Shape::Delta { a, b } => ("differenz", [a, b].map(|id| all.iter().position(|t| t.id == id).map_or(0.0, |i| i as f32 + 1.0)).to_vec()),
        Shape::Poly { .. } => ("polygon", t.shape.corners().iter().flat_map(|p| [p.0, p.1]).collect()),
    };
    let xy: Vec<String> = xy.iter().map(|v| v.to_string()).collect();
    let limit = |on: bool, m: Metric, wait: f32| match (yes_no(on), m) {
        (on, m) if wait > 0.0 => format!("{on}:{}:{wait}", m.key()),
        (on, Metric::Max) => on.to_string(),
        (on, m) => format!("{on}:{}", m.key()),
    };
    let m: String = t.metrics.iter().map(|m| if *m { '1' } else { '0' }).collect();
    let line = format!(
        "{kind}{} {} {} {m} {}{} {} {} {} {} {}",
        t.emissivity.map(|e| format!("@{e}")).unwrap_or_default(),
        xy.join(","),
        hex(t.color),
        yes_no(t.in_chart),
        t.rate.to_text(),
        limit(t.hi_on, t.hi_metric, t.hi_wait),
        t.hi,
        limit(t.lo_on, t.lo_metric, t.lo_wait),
        t.lo,
        t.name.trim()
    );
    line.trim_end().to_string() // as it is read, also without a name
}

/// Reads a line of `tool_to_text` (the id is given later).
fn tool_from_text(line: &str) -> Option<Tool> {
    let mut p: Vec<&str> = line.splitn(10, ' ').collect();
    if p.len() == 9 {
        p.push(""); // the name was deleted
    }
    let limit = |t: &str| {
        let (on, m) = t.split_once(':').unwrap_or((t, Metric::Max.key()));
        let (m, wait) = m.split_once(':').unwrap_or((m, "0"));
        let wait = wait.parse::<f32>().ok().filter(|w| (0.0..=MAX_WAIT).contains(w))?;
        Some((settings::flag(on)?, Metric::from_key(m)?, wait))
    };
    let [kind, xy, color, m, chart, hi_on, hi, lo_on, lo, name] = p[..] else { return None };
    let (kind, eps) = match kind.split_once('@') {
        Some((k, e)) => (k, Some(e.parse::<f32>().ok().filter(|e| (0.01..=1.0).contains(e))?)),
        None => (kind, None),
    };
    let num = |t: &str, lim: f32| t.parse::<f32>().ok().filter(|v| v.abs() <= lim);
    let xy: Vec<f32> = xy.split(',').map(|t| num(t, 10_000.0)).collect::<Option<_>>()?;
    let shape = match (kind, &xy[..]) {
        ("punkt", &[x, y]) => Shape::Spot { x, y },
        ("bereich", &[x0, y0, x1, y1]) => Shape::Area { x0, y0, x1, y1 },
        ("linie", &[x0, y0, x1, y1]) => Shape::Line { x0, y0, x1, y1 },
        ("kreis", &[cx, cy, r]) if r > 0.0 => Shape::Circle { cx, cy, r },
        ("differenz", &[a, b]) if a >= 1.0 && b >= 1.0 && a != b => Shape::Delta { a: a as u32, b: b as u32 },
        ("polygon", c) if c.len() % 2 == 0 && (3..=MAX_POLY).contains(&(c.len() / 2)) => {
            Shape::poly(&c.chunks(2).map(|p| (p[0], p[1])).collect::<Vec<_>>())
        }
        _ => return None,
    };
    let m = m.as_bytes();
    if m.len() != 3 {
        return None;
    }
    let (chart, rate) = match chart.split_once(':') {
        Some((c, r)) => (c, RateLimit::from_text(r)?),
        None => (chart, RateLimit::default()),
    };
    let ((hi_on, hi_metric, hi_wait), (lo_on, lo_metric, lo_wait)) = (limit(hi_on)?, limit(lo_on)?);
    Some(Tool {
        id: 0,
        name: name.chars().take(40).collect(),
        shape,
        color: from_hex(color)?,
        metrics: [m[0] == b'1', m[1] == b'1', m[2] == b'1'],
        in_chart: settings::flag(chart)?,
        hi_on,
        hi: num(hi, 5000.0)?,
        hi_metric,
        lo_on,
        lo: num(lo, 5000.0)?,
        lo_metric,
        hi_wait,
        lo_wait,
        rate,
        in_alarm: false,
        sides: [false; 2],
        fast: [false; 2],
        emissivity: eps,
        reading: Reading::default(),
    })
}

/// Tools of a settings file, a template or a recording; their ids are their numbers in the file.
/// Lines that cannot be read are noted in `v.bad`.
fn saved_tools(v: &mut Values) -> Vec<Tool> {
    let mut out: Vec<Tool> = Vec::new();
    for (i, line) in v.all("werkzeug").into_iter().take(MAX_TOOLS).enumerate() {
        let there = |n: u32| out.iter().any(|t| t.id == n);
        let saved = tool_from_text(&line).filter(|t| !matches!(t.shape, Shape::Delta { a, b } if !there(a) || !there(b)));
        match saved {
            Some(t) => out.push(Tool { id: i as u32 + 1, ..t }),
            None => v.bad.push(trf!("Messwerkzeug „{line}“", line = line.chars().take(30).collect::<String>())),
        }
    }
    out
}

/// Reading of these pixels; those without a value do not count.
fn read_pixels(px: impl Iterator<Item = (usize, usize)>, temps: &[f32], w: usize) -> Reading {
    let mut r = Reading { min: f32::MAX, max: f32::MIN, ..Reading::one(f32::NAN) };
    let (mut sum, mut n) = (0.0f64, 0usize);
    for (x, y) in px {
        let t = temps[y * w + x];
        if t.is_nan() {
            continue;
        }
        sum += t as f64;
        n += 1;
        if t < r.min {
            r.min = t;
            r.min_pos = (x, y);
        }
        if t > r.max {
            r.max = t;
            r.max_pos = (x, y);
        }
    }
    if n == 0 {
        return Reading::one(f32::NAN);
    }
    r.avg = (sum / n as f64) as f32;
    r.value = r.max;
    r
}

fn measure(shape: &Shape, temps: &[f32], w: usize, h: usize) -> Reading {
    if temps.len() != w * h || w == 0 || h == 0 {
        return Reading::one(f32::NAN);
    }
    let cl = |v: f32, m: usize| v.clamp(0.0, (m - 1) as f32) as usize;
    match *shape {
        Shape::Delta { .. } => Reading::one(f32::NAN), // see measure_tools
        Shape::Circle { .. } | Shape::Poly { .. } => {
            // all pixels whose centre lies inside the outline
            let (bx0, by0, bx1, by1) = shape.bbox();
            let (a, c) = (cl(bx0.floor(), w), cl(bx1.ceil(), w));
            let (b, d) = (cl(by0.floor(), h), cl(by1.ceil(), h));
            let mut px = (b..=d).flat_map(|y| (a..=c).map(move |x| (x, y))).filter(|p| shape.contains(p.0 as f32, p.1 as f32)).peekable();
            if px.peek().is_none() {
                // tiny outline: use the pixel in the middle
                let (x, y) = (cl(((bx0 + bx1) / 2.0).round(), w), cl(((by0 + by1) / 2.0).round(), h));
                return Reading { max_pos: (x, y), min_pos: (x, y), ..Reading::one(temps[y * w + x]) };
            }
            read_pixels(px, temps, w)
        }
        Shape::Spot { x, y } => {
            let (xi, yi) = (cl(x.round(), w), cl(y.round(), h));
            Reading { max_pos: (xi, yi), min_pos: (xi, yi), ..Reading::one(spot_value(temps, w, h, xi, yi)) }
        }
        Shape::Area { x0, y0, x1, y1 } => {
            let (a, c) = (cl(x0.min(x1).round(), w), cl(x0.max(x1).round(), w));
            let (b, d) = (cl(y0.min(y1).round(), h), cl(y0.max(y1).round(), h));
            read_pixels((b..=d).flat_map(|y| (a..=c).map(move |x| (x, y))), temps, w)
        }
        Shape::Line { x0, y0, x1, y1 } => read_pixels(line_pixels(x0, y0, x1, y1, w, h).into_iter(), temps, w),
    }
}

/// Time of day at a moment that has just passed.
fn clock_at(at: Instant) -> chrono::DateTime<chrono::Local> {
    chrono::Local::now() - chrono::Duration::from_std(at.elapsed()).unwrap_or_default()
}

/// Last-modified time of a file as local time.
fn file_time(p: &std::path::Path) -> Option<chrono::DateTime<chrono::Local>> {
    std::fs::metadata(p).and_then(|m| m.modified()).ok().map(chrono::DateTime::<chrono::Local>::from)
}

fn metric_value(m: Metric, r: &Reading) -> f32 {
    match m {
        Metric::Max => r.max,
        Metric::Avg => r.avg,
        Metric::Min => r.min,
    }
}

/// Mix a colour towards grey (k = 0 unchanged … 1 grey) so the Ø/Min curves of a tool differ.
fn shade(c: Color32, to: u8, k: f32) -> Color32 {
    let m = |v: u8| (v as f32 * (1.0 - k) + to as f32 * k).round() as u8;
    Color32::from_rgb(m(c.r()), m(c.g()), m(c.b()))
}

/// Chart series of a tool: (key, name, colour, value, visible). Lines and areas always
/// record Max, Mittel and Min, so switching one on later still shows its past values.
fn tool_series(t: &Tool, r: &Reading) -> Vec<(u64, String, Color32, f32, bool)> {
    let base = KEY_TOOL + t.id as u64 * 4;
    match t.shape {
        _ if t.shape.single() => vec![(base, t.name.clone(), t.color, r.value, t.in_chart)],
        _ => Metric::ALL
            .iter()
            .enumerate()
            .map(|(i, m)| {
                let col = match m {
                    Metric::Max => t.color,
                    Metric::Avg => shade(t.color, 150, 0.45),
                    Metric::Min => shade(t.color, 40, 0.45),
                };
                (base + i as u64, format!("{} {}", t.name, m.short()), col, metric_value(*m, r), t.in_chart && t.metrics[i])
            })
            .collect(),
    }
}

fn tool_keys(id: u32) -> [u64; 3] {
    let b = KEY_TOOL + id as u64 * 4;
    [b, b + 1, b + 2]
}

/// Label text of a tool, e.g. "P1 50,2 °C" or "L1 Max 47,9 · Ø 30,1 · Min 12,0 °C".
fn tool_label(t: &Tool, unit: TempUnit) -> String {
    match t.shape {
        _ if t.shape.single() => format!("{} {}", t.name, t.fmt(t.reading.value, unit)),
        _ => {
            let parts: Vec<String> = Metric::ALL
                .iter()
                .enumerate()
                .filter(|(i, _)| t.metrics[*i])
                .map(|(_, m)| format!("{} {}", m.short(), fmt_num(unit.from_c(metric_value(*m, &t.reading)), 1)))
                .collect();
            if parts.is_empty() {
                t.name.clone()
            } else {
                format!("{} {} {}", t.name, parts.join(" · "), unit.label())
            }
        }
    }
}

/// The main value of a tool (first selected of Max, Mittel, Min).
fn tool_value(t: &Tool) -> f32 {
    main_value(t, &t.reading)
}

fn main_value(t: &Tool, r: &Reading) -> f32 {
    if t.shape.single() {
        return r.value;
    }
    let m = Metric::ALL.iter().enumerate().find(|(i, _)| t.metrics[*i]).map(|(_, m)| *m);
    metric_value(m.unwrap_or(Metric::Max), r)
}

fn clamp_shape(s: &mut Shape, w: f32, h: f32) {
    let cx = |v: f32| v.clamp(0.0, w - 1.0);
    let cy = |v: f32| v.clamp(0.0, h - 1.0);
    *s = match *s {
        Shape::Spot { x, y } => Shape::Spot { x: cx(x), y: cy(y) },
        Shape::Area { x0, y0, x1, y1 } => {
            // keep the size while pushing against the border
            let (bw, bh) = ((x1 - x0).abs().min(w - 1.0), (y1 - y0).abs().min(h - 1.0));
            let nx0 = x0.min(x1).clamp(0.0, w - 1.0 - bw);
            let ny0 = y0.min(y1).clamp(0.0, h - 1.0 - bh);
            Shape::Area { x0: nx0, y0: ny0, x1: nx0 + bw, y1: ny0 + bh }
        }
        Shape::Line { x0, y0, x1, y1 } => Shape::Line { x0: cx(x0), y0: cy(y0), x1: cx(x1), y1: cy(y1) },
        Shape::Circle { cx: x, cy: y, r } => Shape::Circle { cx: cx(x), cy: cy(y), r: r.min(w.max(h)) },
        Shape::Poly { .. } => {
            // move the whole polygon back inside, keeping its form
            let (x0, y0, x1, y1) = s.bbox();
            let dx = if x0 < 0.0 { -x0 } else if x1 > w - 1.0 { (w - 1.0 - x1).max(-x0) } else { 0.0 };
            let dy = if y0 < 0.0 { -y0 } else if y1 > h - 1.0 { (h - 1.0 - y1).max(-y0) } else { 0.0 };
            s.translate(dx, dy)
        }
        Shape::Delta { .. } => *s,
    };
}

fn seg_dist(p: Pos2, a: Pos2, b: Pos2) -> f32 {
    let ab = b - a;
    let t = if ab.length_sq() > 0.0 { ((p - a).dot(ab) / ab.length_sq()).clamp(0.0, 1.0) } else { 0.0 };
    (a + ab * t).distance(p)
}

fn label_box(p: &egui::Painter, pos: Pos2, text: &str, color: Color32, font: &FontId) {
    galley_box(p, pos, p.layout_no_wrap(text.to_string(), font.clone(), color), color);
}

fn galley_box(p: &egui::Painter, pos: Pos2, g: std::sync::Arc<egui::Galley>, color: Color32) {
    let r = Rect::from_min_size(pos, g.size() + Vec2::new(8.0, 4.0));
    p.rect_filled(r, 3.0, Color32::from_black_alpha(170));
    p.galley(r.min + Vec2::new(4.0, 2.0), g, color);
}

/// Marks where the Max (▲) and Min (▼) of a line or area are, when they are selected.
fn extreme_marks(p: &egui::Painter, t: &Tool, col: Color32, to_screen: &dyn Fn(f32, f32) -> Pos2) {
    if t.reading.max.is_nan() {
        return;
    }
    if t.metrics[0] {
        let c = to_screen(t.reading.max_pos.0 as f32, t.reading.max_pos.1 as f32);
        small_triangle(p, c, true, col);
    }
    if t.metrics[2] {
        let c = to_screen(t.reading.min_pos.0 as f32, t.reading.min_pos.1 as f32);
        small_triangle(p, c, false, col);
    }
}

fn small_triangle(p: &egui::Painter, c: Pos2, up: bool, color: Color32) {
    let s = 5.0;
    let pts = if up {
        vec![c + Vec2::new(0.0, -s), c + Vec2::new(s, s * 0.8), c + Vec2::new(-s, s * 0.8)]
    } else {
        vec![c + Vec2::new(0.0, s), c + Vec2::new(s, -s * 0.8), c + Vec2::new(-s, -s * 0.8)]
    };
    p.add(egui::Shape::convex_polygon(pts, color, Stroke::new(1.2, Color32::BLACK)));
}

fn triangle(p: &egui::Painter, c: Pos2, up: bool, color: Color32) {
    let s = 7.0;
    let pts = if up {
        vec![c + Vec2::new(0.0, -s), c + Vec2::new(s, s * 0.8), c + Vec2::new(-s, s * 0.8)]
    } else {
        vec![c + Vec2::new(0.0, s), c + Vec2::new(s, -s * 0.8), c + Vec2::new(-s, -s * 0.8)]
    };
    p.add(egui::Shape::convex_polygon(pts, color, Stroke::new(1.5, Color32::BLACK)));
}

fn readout(ui: &mut egui::Ui, title: &str, value: &str, color: Color32) {
    egui::Frame::new().fill(colors().card).corner_radius(6.0).inner_margin(egui::Margin::symmetric(10, 6)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.label(RichText::new(title).small().color(colors().muted));
        ui.label(RichText::new(value).size(20.0).strong().color(color));
    });
}

fn section(ui: &mut egui::Ui, title: &str) {
    ui.add_space(10.0);
    ui.label(RichText::new(title).strong().size(14.0).color(colors().accent));
    ui.add_space(2.0);
}

/// Width of a row of buttons with these texts.
fn buttons_width(ui: &egui::Ui, texts: &[&str]) -> f32 {
    let font = egui::TextStyle::Button.resolve(ui.style());
    let (pad, gap) = (ui.spacing().button_padding.x * 2.0, ui.spacing().item_spacing.x);
    texts.iter().map(|t| ui.painter().layout_no_wrap(t.to_string(), font.clone(), Color32::WHITE).size().x + pad + gap).sum()
}

/// The end of a folder's path, which says more than its beginning.
fn short_path(path: &str, fits: impl Fn(&str) -> bool) -> Option<String> {
    if fits(path) {
        return Some(path.to_string());
    }
    // from one folder to the next; the last one always stays whole
    path.char_indices().filter(|(_, c)| matches!(c, '\\' | '/')).map(|(i, _)| format!("…{}", &path[i..])).find(|p| fits(p))
}

fn rec_button(ui: &mut egui::Ui, text: &str, active: bool, tip: &str) -> egui::Response {
    let b = egui::Button::new(RichText::new(text).color(if active { Color32::WHITE } else { colors().text })).fill(if active { REC } else { colors().card });
    ui.add(b).on_hover_text(tip)
}

fn big_button(text: &str, active: bool) -> egui::Button<'static> {
    egui::Button::new(RichText::new(text.to_string()).strong().size(14.0).color(if active { Color32::WHITE } else { Color32::BLACK }))
        .fill(if active { REC } else { ACCENT })
        .min_size(Vec2::new(240.0, 30.0))
}

fn read_emission(v: &mut Values, e: &mut EmissionSettings) {
    v.num("emissionsgrad", &mut e.emissivity, 0.01, 1.0);
    v.num("reflektiert", &mut e.reflected_c, -273.0, 5000.0);
    v.num("luft", &mut e.ambient_c, -273.0, 5000.0);
    v.num("entfernung", &mut e.distance_m, 0.0, 100.0);
    v.num("feuchte", &mut e.humidity, 0.0, 1.0);
    v.num("offset", &mut e.offset_c, -20.0, 20.0);
}

fn fmt_dur(secs: u64) -> String {
    format!("{:02}:{:02}:{:02}", secs / 3600, (secs / 60) % 60, secs % 60)
}

fn fmt_bytes(b: u64) -> String {
    if b > 1 << 30 {
        format!("{} GB", fmt_num(b as f32 / (1u64 << 30) as f32, 2))
    } else {
        format!("{} MB", fmt_num(b as f32 / (1u64 << 20) as f32, 1))
    }
}

impl ThermoApp {
    /// Everything around the picture, and the picture itself.
    fn panels(&mut self, ui: &mut egui::Ui) {
        egui::Panel::top("top")
            .frame(egui::Frame::new().fill(colors().bar).inner_margin(egui::Margin::symmetric(8, 8)))
            .show(ui, |ui| self.top_bar(ui));
        self.notice_strip(ui);
        self.offer_ui(ui);
        egui::Panel::bottom("status")
            .frame(egui::Frame::new().fill(colors().bar).inner_margin(egui::Margin::symmetric(10, 4)))
            .show(ui, |ui| self.status_bar(ui));
        egui::Panel::bottom("chart")
            .resizable(true)
            .default_size(230.0)
            .min_size(140.0)
            .frame(egui::Frame::new().fill(colors().panel).inner_margin(egui::Margin::symmetric(10, 6)))
            .show(ui, |ui| self.chart_panel(ui));
        egui::Panel::right("side")
            .resizable(true)
            .default_size(350.0)
            .min_size(300.0)
            .frame(egui::Frame::new().fill(colors().panel).inner_margin(egui::Margin::symmetric(10, 4)))
            .show(ui, |ui| self.side_panel(ui));
        let columns = if ui.available_height() < Self::TOOLS_HEIGHT { 2 } else { 1 };
        egui::Panel::left("tools")
            .exact_size(if columns == 1 { 56.0 } else { 104.0 })
            .frame(egui::Frame::new().fill(colors().strip).inner_margin(egui::Margin::symmetric(6, 4)))
            .show(ui, |ui| {
                if columns == 1 {
                    self.tool_bar(ui, 1);
                } else {
                    // still too low with a large chart: scroll
                    egui::ScrollArea::vertical().id_salt("tools").auto_shrink([false, false]).show(ui, |ui| self.tool_bar(ui, columns));
                }
            });
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(colors().bg).inner_margin(10))
            .show(ui, |ui| self.image_view(ui));
    }
}

impl eframe::App for ThermoApp {
    /// --screenshot: the real mouse must not leave traces in the picture.
    fn raw_input_hook(&mut self, _ctx: &egui::Context, input: &mut egui::RawInput) {
        if self.screenshot.is_some() {
            input.events.retain(|e| !matches!(e, egui::Event::PointerMoved(_) | egui::Event::PointerButton { .. } | egui::Event::MouseWheel { .. }));
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        theme::follow(&ctx);
        self.poll_sources(&ctx);
        self.export_tick(&ctx);
        self.batch_tick();
        self.process(&ctx);
        if !self.behind {
            // pictures still waiting can belong to the recording of an alarm
            self.event_tick(Instant::now(), false);
        }
        self.video_tick();
        self.disk_tick();
        self.data_tick();
        let live = self.show_still();
        self.upload_picture(&ctx);
        self.shortcuts(&ctx);

        if self.full {
            self.notice_strip(ui);
            self.full_ui(ui);
        } else {
            self.panels(ui);
        }
        if self.show_analysis && !self.full {
            self.analysis_window(&ctx);
        }
        self.csv_import_window(&ctx);
        if !self.full {
            self.report_window(&ctx);
            self.compare_window(&ctx);
            self.gallery_window(&ctx);
            self.batch_window(&ctx);
        }
        self.help_window(&ctx);
        self.undo_tick(&ctx);

        // files dropped onto the window
        let dropped: Vec<PathBuf> = ctx.input(|i| i.raw.dropped_files.iter().map(|f| f.path().to_path_buf()).filter(|p| !p.as_os_str().is_empty()).collect());
        if !dropped.is_empty() {
            self.open_paths(dropped);
        }
        if ctx.input(|i| !i.raw.hovered_files.is_empty()) {
            let r = ctx.content_rect();
            let p = ctx.layer_painter(egui::LayerId::new(egui::Order::Foreground, egui::Id::unique("drop")));
            p.rect_filled(r, 0.0, Color32::from_black_alpha(170));
            p.text(r.center(), Align2::CENTER_CENTER, tr("Loslassen zum Öffnen\n(.tcraw, .csv oder Ordner einer Intervall-Serie)"), FontId::proportional(24.0), Color32::WHITE);
        }

        // keep the curve of an opened recording/series in step with tools and emission settings
        if self.drag.is_none() && matches!(&self.source, Source::Playback(pb) if pb.store.frames() > 1) {
            if self.curve_for.as_deref() != Some(self.curve_key().as_str()) {
                self.compute_curve();
            }
        }

        // keep live views ticking
        if !matches!(self.source, Source::None) || self.interval.active {
            ctx.request_repaint_after(Duration::from_millis(30));
        }
        if self.stream.is_some() {
            self.stream_tick();
            ctx.request_repaint_after(Duration::from_secs_f32(1.0 / self.stream_fps.max(0.5)));
        }

        self.back_to_live(live);

        // --screenshot: draw ~120 frames, save the window picture, exit
        if let Some(path) = self.screenshot.clone() {
            self.frames_drawn += 1;
            ctx.request_repaint();
            let live_wait = std::env::var_os("WBS_LIVE").is_some()
                && !matches!(self.source, Source::Camera(_))
                && self.frames_drawn < 2000;
            // WBS_OPEN=<file;file;…> together with --screenshot: open files (CSV with current settings).
            if self.frames_drawn == 5 {
                if let Some(list) = std::env::var_os("WBS_OPEN") {
                    let paths: Vec<PathBuf> = list.to_string_lossy().split(';').map(PathBuf::from).collect();
                    self.open_paths(paths);
                    // WBS_DEMO=import: leave the question for the settings of a table open
                    let ask = std::env::var("WBS_DEMO").is_ok_and(|v| v == "import");
                    if let Some(imp) = self.csv_import.take_if(|_| !ask) {
                        self.finish_csv_import(imp);
                    }
                }
            }
            // WBS_DEMO=uebersicht: recordings in the folder WBS_REPORT
            if self.frames_drawn == 12 && std::env::var("WBS_DEMO").is_ok_and(|v| v == "uebersicht") {
                if let Some(dir) = std::env::var_os("WBS_REPORT").map(PathBuf::from) {
                    self.out_dir = dir;
                    self.show_gallery();
                }
            }
            // WBS_DEMO=mehrfach: evaluate all recordings in the folder WBS_REPORT
            if self.frames_drawn == 12 && std::env::var("WBS_DEMO").is_ok_and(|v| v == "mehrfach") {
                if let Some(dir) = std::env::var_os("WBS_REPORT").map(PathBuf::from) {
                    self.out_dir = dir;
                    self.show_batch();
                    self.start_batch();
                }
            }
            // WBS_DEMO=mehrbild: report with two pictures
            if matches!(self.frames_drawn, 12 | 60) && std::env::var("WBS_DEMO").is_ok_and(|v| v == "mehrbild") {
                self.iso_on = self.frames_drawn == 60;
                let _ = self.add_page();
            }
            // WBS_DEMO=vergleich: compare with an earlier picture
            if self.frames_drawn == 12 && self.show_compare {
                self.remember_picture();
            }
            // WBS_DEMO=standbild: stop the picture; WBS_DEMO=ausgabe: write the opened recording as video
            if self.frames_drawn == 12 {
                match std::env::var("WBS_DEMO").as_deref() {
                    Ok("standbild") => self.set_frozen(true),
                    Ok("ausgabe") => {
                        // only into the folder given, never among the user's recordings
                        if let Some(dir) = std::env::var_os("WBS_REPORT").map(PathBuf::from) {
                            self.out_dir = dir;
                            self.start_export(true);
                        }
                    }
                    _ => {}
                }
            }
            // WBS_REPORT=<folder> together with --screenshot: save a report there
            if self.frames_drawn == 110 {
                if let Some(dir) = std::env::var_os("WBS_REPORT").map(PathBuf::from) {
                    self.out_dir = dir;
                    self.save_report();
                }
            }
            // WBS_RECORD=<folder> together with --screenshot: record video, raw data and log there.
            if self.frames_drawn == 10 {
                if let Some(dir) = std::env::var_os("WBS_RECORD").map(PathBuf::from) {
                    self.out_dir = dir;
                    self.toggle_video();
                    self.toggle_raw();
                    self.toggle_logger();
                }
            }
            // WBS_PHOTO=<folder> together with --screenshot: also save test photos (sizes 1×, 2×, 4×).
            if self.frames_drawn == 100 {
                if let Some(dir) = std::env::var_os("WBS_PHOTO").map(PathBuf::from) {
                    let keep = self.photo_scale;
                    let keep_csv = self.photo_csv;
                    self.photo_csv = true;
                    for s in [1u32, 2, 4] {
                        self.photo_scale = s;
                        let r = self.save_photo_to(&dir, &format!("testfoto_{s}x"));
                        self.photo_scale = keep;
                        self.photo_csv = keep_csv;
                        if let Err(e) = r {
                            eprintln!("Testfoto fehlgeschlagen: {e}");
                        }
                    }
                }
            }
            // WBS_DBC=<file> together with --screenshot: write the DBC for the demo tools.
            if self.frames_drawn == 108 {
                if let Some(p) = std::env::var_os("WBS_DBC") {
                    let _ = std::fs::write(p, can::dbc(&self.can_layout(), self.can_extended, self.can_cycle_ms));
                }
            }
            // WBS_EXPORT=<folder> together with --screenshot: export the chart history there.
            if self.frames_drawn == 110 {
                if let Some(dir) = std::env::var_os("WBS_EXPORT").map(PathBuf::from) {
                    self.out_dir = dir;
                    self.export_history();
                }
            }
            if self.frames_drawn >= 120 && !live_wait && !self.shot_requested {
                self.shot_requested = true;
                let done = self.shot_done.clone();
                ctx.request_screenshot(move |img| {
                    let [w, h] = img.size;
                    let mut bytes = Vec::with_capacity(w * h * 4);
                    for c in &img.pixels {
                        bytes.extend_from_slice(&c.to_srgba_unmultiplied());
                    }
                    if let Some(parent) = path.parent() {
                        if !parent.as_os_str().is_empty() {
                            let _ = std::fs::create_dir_all(parent);
                        }
                    }
                    if let Err(e) = image::save_buffer(&path, &bytes, w as u32, h as u32, image::ExtendedColorType::Rgba8) {
                        eprintln!("Screenshot konnte nicht gespeichert werden: {e}");
                    }
                    done.store(true, Ordering::SeqCst);
                });
            }
            if self.shot_done.load(Ordering::SeqCst) {
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        }
    }

    fn on_exit(&mut self) {
        self.can = None;
        self.stream = None;
        self.stop_raw_recording(tr("beendet"));
        self.stop_logger();
        self.end_event();
        self.finish_videos();
        self.cancel_export(tr("Programm beendet"));
        self.end_alarms();
        self.data_tick(); // removes the note about running recordings
        self.settings_tick(true);
    }
}

/// Temperature input (stored in °C) in the display unit, with decimal comma.
fn temp_dv(v: &mut f32, unit: TempUnit) -> egui::DragValue<'_> {
    egui::DragValue::new(v)
        .speed(0.5)
        .range(-273.0..=5000.0)
        .suffix(format!(" {}", unit.label()))
        .custom_formatter(move |n, _| fmt_num(unit.from_c(n as f32), 1))
        .custom_parser(move |s| parse_number(s).map(|v| unit.to_c(v as f32) as f64))
}

/// Input of a temperature difference in the display unit.
fn diff_dv(v: &mut f32, unit: TempUnit) -> egui::DragValue<'_> {
    egui::DragValue::new(v)
        .speed(0.1)
        .range(-5000.0..=5000.0)
        .suffix(format!(" {}", unit.diff_label()))
        .custom_formatter(move |n, _| fmt_num(unit.from_diff(n as f32), 1))
        .custom_parser(move |s| parse_number(s).map(|v| unit.diff_to_c(v as f32) as f64))
}

fn own_eps_box(ui: &mut egui::Ui, e: &mut Option<f32>, picture: f32) {
    let mut own = e.is_some();
    if ui.checkbox(&mut own, RichText::new(tr("eigenes ε")).small()).on_hover_text(tr("Eigener Emissionsgrad für ein Bauteil aus anderem Material als der Rest des Bildes")).changed() {
        *e = own.then_some(picture);
    }
}

fn own_eps_value(ui: &mut egui::Ui, e: &mut Option<f32>) {
    if let Some(e) = e {
        ui.add(eps_dv(e).prefix("ε ")).on_hover_text(tr("Emissionsgrad nur für dieses Werkzeug"));
    }
}

fn eps_dv(v: &mut f32) -> egui::DragValue<'_> {
    egui::DragValue::new(v)
        .speed(0.01)
        .range(0.01..=1.0)
        .custom_formatter(|n, _| fmt_num(n as f32, 2))
        .custom_parser(parse_number)
}

/// A typed number with comma or point; a unit behind it is ignored.
fn parse_number(s: &str) -> Option<f64> {
    s.replace(',', ".").trim().trim_end_matches(['°', 'C', 'F', 'K', ' ']).parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn long_folders_keep_their_end() {
        let p = r"C:\Messungen\Halle 3\Wärmebild-Studio";
        let short = |n: usize| short_path(p, |s| s.chars().count() <= n);
        assert_eq!(short(80).as_deref(), Some(p));
        assert_eq!(short(28).as_deref(), Some(r"…\Halle 3\Wärmebild-Studio"));
        assert_eq!(short(20).as_deref(), Some(r"…\Wärmebild-Studio"));
        assert_eq!(short(5), None);
    }

    /// 10×10 picture whose temperature is the x coordinate.
    fn ramp() -> Vec<f32> {
        (0..100).map(|i| (i % 10) as f32).collect()
    }

    #[test]
    fn circle_measure() {
        let r = measure(&Shape::Circle { cx: 5.0, cy: 5.0, r: 2.0 }, &ramp(), 10, 10);
        assert_eq!(r.min, 3.0);
        assert_eq!(r.max, 7.0);
        assert!((r.avg - 5.0).abs() < 1e-4);
        assert_eq!(r.max_pos.0, 7);
    }

    #[test]
    fn polygon_measure() {
        // triangle with its left edge at x = 1 and tip at x = 8
        let tri = Shape::poly(&[(1.0, 1.0), (8.0, 4.5), (1.0, 8.0)]);
        assert!(tri.contains(2.0, 4.0));
        assert!(!tri.contains(8.0, 1.0));
        let r = measure(&tri, &ramp(), 10, 10);
        assert_eq!(r.min, 1.0);
        assert!(r.max >= 6.0 && r.max <= 8.0);
        assert!(r.avg < 4.0, "more pixels near the wide left side: {}", r.avg);
    }

    #[test]
    fn polygon_moves_and_stays_inside() {
        let mut p = Shape::poly(&[(0.0, 0.0), (4.0, 0.0), (4.0, 4.0)]).translate(8.0, 8.0);
        clamp_shape(&mut p, 10.0, 10.0);
        let (x0, y0, x1, y1) = p.bbox();
        assert_eq!((x0, y0, x1, y1), (5.0, 5.0, 9.0, 9.0));
    }

    #[test]
    fn analysis_uses_the_same_pixels_as_the_tool() {
        let t = ramp();
        for s in [
            Shape::Circle { cx: 5.0, cy: 5.0, r: 2.0 },
            Shape::poly(&[(1.0, 1.0), (8.0, 4.5), (1.0, 8.0)]),
            Shape::Area { x0: 1.6, y0: 2.0, x1: 4.4, y1: 6.0 },
            Shape::Line { x0: 1.0, y0: 1.0, x1: 7.0, y1: 7.0 },
            Shape::Circle { cx: 3.4, cy: 3.4, r: 0.1 },
        ] {
            let r = measure(&s, &t, 10, 10);
            let v = region_values(&s, &t, 10, 10);
            let st = region_stats(&mut v.clone()).unwrap();
            assert!(v.len() < 100, "{s:?} must not cover the whole picture");
            assert_eq!((st.min, st.max), (r.min, r.max), "{s:?}");
            assert!((st.mean - r.avg).abs() < 1e-4, "{s:?}");
        }
    }

    /// Program without window and without camera thread; writes to an empty test folder.
    pub(super) fn test_app(name: &str) -> (ThermoApp, std::sync::mpsc::Receiver<CamCmd>, PathBuf) {
        let dir = std::env::temp_dir().join(format!("wbs_test_app_{name}_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let (app, cmds) = start_app(&dir);
        (app, cmds, dir)
    }

    pub(super) fn start_app(dir: &std::path::Path) -> (ThermoApp, std::sync::mpsc::Receiver<CamCmd>) {
        let (worker, cmds) = CameraWorker::idle();
        let mut app = ThermoApp::build(egui::Context::default(), Some(dir.join("x.png")), worker, Some(dir.join("daten")));
        app.stop_source(); // no demo pictures in between
        app.out_dir = dir.join("aufnahmen");
        (app, cmds)
    }

    fn device() -> DeviceInfo {
        DeviceInfo { index: 1, name: "Testkamera".into(), thermal: true, usb: None }
    }

    pub(super) fn picture() -> ThermalFrame {
        DemoScene::new().frame(1.0)
    }

    fn tool(app: &mut ThermoApp, shape: Shape, name: &str) -> u32 {
        let id = app.add_tool(shape);
        app.tools.last_mut().unwrap().name = name.into();
        id
    }

    /// A window that is busy for a while changes nothing in what is recorded: alarms, curve, log,
    /// raw data, time lapse and the time before an alarm are the same as with a quick one.
    #[test]
    fn busy_window_measures_the_same() {
        const N: usize = 400;
        type Table = Vec<(u16, f64)>;
        let run = |step: usize, every: f32| {
            let (mut app, dir) = measuring_app(&format!("beschaeftigt_{step}_{every}"));
            let ctx = app.egui_ctx.clone();
            app.tools.clear();
            app.add_tool(Shape::Spot { x: 100.0, y: 20.0 });
            app.add_tool(Shape::Area { x0: 90.0, y0: 10.0, x1: 110.0, y1: 30.0 });
            for (t, wait) in app.tools.iter_mut().zip([0.0, 0.1]) {
                (t.hi_on, t.hi, t.hi_wait) = (true, 60.0, wait);
            }
            app.history.clear();
            // the last of 400 pictures, one every 40 ms, arrives now
            let base = Instant::now() - Duration::from_millis(40 * N as u64);
            (app.t0, app.t_offset, app.last_sample) = (base, 0.0, -1.0);
            (app.noise_filter, app.log_every, app.sample_every) = (1, 0.0, 0.1);
            (app.event.on, app.event.before, app.event.after) = (true, 1.0, 0.7);
            app.raw_every = every;
            app.toggle_raw();
            app.toggle_logger();
            app.raw_rec.as_mut().unwrap().started = base;
            app.logger.as_mut().unwrap().0.started = base;
            let (raw, log) = (app.raw_rec.as_ref().unwrap().path.clone(), app.logger.as_ref().unwrap().0.path.clone());
            let (tx, rx) = std::sync::mpsc::channel();
            app.worker.rx = rx;
            let still = picture();
            for i in 0..N {
                let mut f = still.clone();
                // every 100 pictures a peak of 120 ms: too short for a slow window
                if i % 100 >= 60 && i % 100 < 63 {
                    f.raw.iter_mut().for_each(|r| *r += 64 * 80 + i as u16);
                }
                f.raw[0] = i as u16;
                tx.send(CamMsg::Frame(f, base + Duration::from_millis(40 * i as u64))).unwrap();
                if (i + 1) % step == 0 {
                    loop {
                        app.poll_sources(&ctx);
                        app.process(&ctx);
                        if !app.behind {
                            break;
                        }
                    }
                    app.event_tick(app.frame_at, false);
                }
            }
            app.stop_raw_recording("");
            app.stop_logger();
            app.end_event();
            let read = |p: &std::path::Path| -> Table {
                let mut r = RawReader::open(p).unwrap();
                (0..r.frames).map(|i| r.read(i).map(|(t, f)| (f.raw[0], t)).unwrap()).collect()
            };
            let mut events: Vec<PathBuf> = std::fs::read_dir(&app.out_dir).unwrap().flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| e == "tcraw") && *p != raw).collect();
            events.sort_by_key(|p| read(p)[0].0);
            // without the time of day, which is taken a moment later
            let rows: Vec<String> = std::fs::read_to_string(log).unwrap().lines().map(|l| l.split_once(';').unwrap().1.to_string()).collect();
            let alarms: Vec<_> = app.alarms.list.iter().map(|a| (a.peak, a.seconds, a.ended.is_some())).collect();
            let curve: Vec<_> = app.history.times.iter().copied().zip(app.history.series[0].values.iter().copied()).collect();
            let out = (alarms, curve, rows, read(&raw), events.iter().map(|p| read(p)).collect::<Vec<Table>>());
            let _ = std::fs::remove_dir_all(dir);
            out
        };
        for every in [0.0, 1.0] {
            let quick = run(1, every);
            assert_eq!((quick.2.len(), quick.3.len()), (N + 1, if every > 0.0 { 16 } else { N }));
            assert_eq!(quick.3.iter().map(|r| r.1.round() as u64).collect::<Vec<_>>(), (0..N as u64).step_by(if every > 0.0 { 25 } else { 1 }).map(|i| i * 40).collect::<Vec<_>>());
            assert_eq!(quick.4.len(), 4, "jede Spitze hat ihre eigene Aufzeichnung");
            assert!(quick.0.len() >= 4 && quick.0.iter().all(|a| a.0 > 80.0));
            for step in [5, 50, N] {
                let slow = run(step, every);
                assert!(quick == slow, "Fenster zeichnet nur jedes {step}. Bild");
            }
        }
    }

    /// Readings of version 0.6.0: they must never change with unchanged settings.
    #[test]
    fn same_tool_readings_as_before() {
        let f = picture();
        let e = EmissionSettings::default();
        let lut = TempLut::build(&e);
        let t: Vec<f32> = f.raw.iter().map(|r| lut.c(*r)).collect();
        for (s, want) in [
            (Shape::Spot { x: 150.0, y: 112.0 }, [54.87468, 54.87468, 54.87468]),
            (Shape::Area { x0: 12.0, y0: 106.0, x1: 76.0, y1: 148.0 }, [52.7247, 38.982876, 26.497223]),
            (Shape::Line { x0: 96.0, y0: 128.0, x1: 246.0, y1: 128.0 }, [52.39853, 27.845358, 5.8439026]),
            (Shape::Circle { cx: 40.0, cy: 50.0, r: 18.0 }, [12.890991, 12.013912, 11.810303]),
            (Shape::poly(&[(120.0, 20.0), (175.0, 30.0), (185.0, 75.0), (140.0, 90.0), (110.0, 60.0)]), [58.75232, 23.277733, 21.775177f32]),
        ] {
            let r = measure(&s, &t, f.w, f.h);
            assert_eq!(r.value, r.max);
            for (got, want) in [r.max, r.avg, r.min].into_iter().zip(want) {
                assert!((got - want).abs() < 1e-3, "{s:?}: {got} statt {want}");
            }
        }
        let st = frame_stats(&t, f.w, f.h);
        assert!((st.max - 58.963898).abs() < 1e-3 && (st.min - 4.975189).abs() < 1e-3 && (st.mean - 23.756811).abs() < 1e-3);
        assert_eq!((st.max_pos, st.min_pos), ((151, 88), (226, 98)));
    }

    /// App with a point, an area, a point with its own emissivity and two differences.
    pub(super) fn measuring_app(name: &str) -> (ThermoApp, PathBuf) {
        let (mut app, _cmds, dir) = test_app(name);
        app.tools.clear();
        app.source = Source::Camera("Testkamera".into());
        app.noise_filter = 0;
        let a = tool(&mut app, Shape::Spot { x: 150.0, y: 112.0 }, "Lager");
        let b = tool(&mut app, Shape::Area { x0: 12.0, y0: 106.0, x1: 76.0, y1: 148.0 }, "Wand");
        app.tools[1].metrics = [false, true, false];
        let c = tool(&mut app, Shape::Spot { x: 150.0, y: 112.0 }, "Blech");
        app.tools[2].emissivity = Some(0.6);
        app.add_delta(a, b).unwrap();
        app.add_delta(b, c).unwrap();
        app.incoming(picture());
        let ctx = app.egui_ctx.clone();
        app.process(&ctx);
        (app, dir)
    }

    #[test]
    fn differences_and_own_emissivity() {
        let (app, dir) = measuring_app("differenz");
        let v: Vec<f32> = app.tools.iter().map(tool_value).collect();
        assert!((v[0] - 54.87468).abs() < 1e-3);
        assert!((v[1] - 38.982876).abs() < 1e-3, "Hauptwert ist der gewählte Mittelwert");
        // the own emissivity gives what the whole picture would show with it
        let f = picture();
        let lut = TempLut::build(&EmissionSettings { emissivity: 0.6, ..app.emission });
        let t: Vec<f32> = f.raw.iter().map(|r| lut.c(*r)).collect();
        assert!((v[2] - measure(&app.tools[2].shape, &t, f.w, f.h).value).abs() < 1e-4);
        assert!(v[2] > v[0] + 5.0);
        assert!((v[3] - (v[0] - v[1])).abs() < 1e-4);
        assert!((v[4] - (v[1] - v[2])).abs() < 1e-4);
        assert_eq!(app.tools[3].fmt(v[3], TempUnit::Celsius), "+15,9 K");
        let _ = std::fs::remove_dir_all(dir);
    }

    /// Display, curve, table, stream and CAN show the same number for the same tool.
    #[test]
    fn same_number_everywhere() {
        let (mut app, dir) = measuring_app("gleiche_zahl");
        for unit in [TempUnit::Celsius, TempUnit::Fahrenheit, TempUnit::Kelvin] {
            app.unit = unit;
            app.last_sample = -1e9;
            app.sample_history();
            let ids = app.csv_ids();
            let (header, row) = (app.csv_header(&ids), app.csv_row(&ids, Instant::now()));
            assert_eq!(header.len(), row.len());
            let json = app.stream_json();
            let (sig, can) = app.can_signals();
            for t in &app.tools {
                let v = t.conv(unit, tool_value(t));
                let what = format!("{} in {}: {v}", t.name, unit.label());
                let two = fmt_num(v, 2);
                // display and photo
                assert!(tool_label(t, unit).contains(&fmt_num(v, 1)), "{what}: {}", tool_label(t, unit));
                // table
                let col = header.iter().position(|h| h.starts_with(&t.name) && (t.shape.single() || h.contains("Mittel"))).unwrap();
                assert_eq!(row[col], two, "{what}");
                assert!(header[col].ends_with(&format!("[{}]", t.unit(unit))), "{}", header[col]);
                // curve
                let s = app.history.series.iter().find(|s| tool_keys(t.id).contains(&s.key) && (t.shape.single() || s.name.contains("Ø"))).unwrap();
                assert!((s.conv(unit, *s.values.last().unwrap()) - v).abs() < 1e-3, "{what}");
                assert_eq!(s.unit(unit), t.unit(unit));
                // live page
                let part = json.split(&format!("\"name\":\"{}\"", t.name)).nth(1).unwrap().split('}').next().unwrap().to_string();
                let key = if t.shape.single() { "\"Wert\":" } else { "\"Ø\":" };
                let n: f32 = part.split(key).nth(1).unwrap().split([',', '}']).next().unwrap().parse().unwrap();
                assert!((n - v).abs() < 0.011, "{what}: {part}");
                assert!(part.contains(&format!("\"einheit\":\"{}\"", t.unit(unit))), "{part}");
                // CAN is always °C or K
                let i = sig.iter().position(|s| s.name.contains(&t.name) && (t.shape.single() || s.name.contains("Mittel"))).unwrap_or_else(|| panic!("{what}: {:?}", sig.iter().map(|s| &s.name).collect::<Vec<_>>()));
                assert!((can[i] - tool_value(t)).abs() < 1e-4, "{what}");
            }
        }
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn deleted_tool_keeps_the_table_in_line() {
        let (mut app, dir) = measuring_app("tabelle_geloescht");
        let ids = app.csv_ids();
        let header = app.csv_header(&ids);
        let before = app.csv_row(&ids, Instant::now());
        app.remove_tool(ids[1].0); // the area (3 columns) and both differences
        let row = app.csv_row(&ids, Instant::now());
        assert_eq!(row.len(), header.len());
        let col = header.iter().position(|h| h.starts_with("Blech")).unwrap();
        assert_eq!(row[col], before[col]);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn remote_control_keeps_the_limits() {
        let (mut app, dir) = measuring_app("fernsteuerung");
        let cmd = |action: &str, params: &[(&str, &str)]| Command { action: action.into(), params: params.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect() };
        app.apply_command(cmd("set", &[("key", "iso_art"), ("value", "zwischen")]));
        app.apply_command(cmd("set", &[("key", "iso_bis"), ("value", "77")]));
        assert_eq!((app.iso_mode, app.iso_to), (IsoMode::Between, 77.0));
        app.apply_command(cmd("set", &[("key", "iso_art"), ("value", "quer")]));
        assert_eq!(app.iso_mode, IsoMode::Between);
        let state = app.remote_state_json();
        assert!(state.contains("\"iso_art\":\"zwischen\"") && state.contains("Lager minus Wand"));
        // from the page: a click sets a point, up to the same number as in the window
        for _ in 0..MAX_TOOLS + 3 {
            app.apply_command(cmd("neu", &[("art", "punkt"), ("x0", "10"), ("y0", "10")]));
        }
        assert_eq!(app.tools.len(), MAX_TOOLS);
        app.apply_command(cmd("standbild", &[]));
        assert!(app.frozen && app.still.is_some());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn tool_lines_of_older_versions_are_read() {
        let t = tool_from_text("bereich 12,106,76,148 #5ac8ff 100 ja nein 60 nein 5 Mein Bereich").unwrap();
        assert_eq!((t.name.as_str(), t.emissivity), ("Mein Bereich", None));
        assert!(tool_from_text("punkt@7 1,2 #5ac8ff 100 ja nein 60 nein 5 P").is_none());
        assert_eq!(tool_from_text("punkt@0.3 1,2 #5ac8ff 100 ja nein 60 nein 5 P").unwrap().emissivity, Some(0.3));
        assert!(tool_from_text("differenz 1,1 #5ac8ff 100 ja nein 60 nein 5 D").is_none());
        let (mut app, _cmds, dir) = test_app("alte_werkzeuge");
        let mut v = Values::parse(&format!("{}werkzeuge = 2\nwerkzeug = punkt 1,2 #5ac8ff 100 ja nein 60 nein 5 P1\nwerkzeug = differenz 1,9 #5ac8ff 100 ja nein 60 nein 5 D1\n", Lines::new().text())).unwrap();
        app.apply_measurement(&mut v);
        assert_eq!((app.tools.len(), v.bad.len()), (1, 1), "eine Differenz ohne Bezug wird übergangen");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn isotherm_modes() {
        use IsoMode::*;
        assert!(Above.hit(50.0, 60.0, 50.0) && !Above.hit(50.0, 60.0, 49.9));
        assert!(Below.hit(50.0, 60.0, 60.0) && !Below.hit(50.0, 60.0, 60.1));
        assert!(Between.hit(50.0, 60.0, 55.0) && !Between.hit(50.0, 60.0, 61.0));
        assert!(Between.hit(60.0, 50.0, 55.0), "vertauschte Grenzen");
        assert!(!Between.hit(60.0, 50.0, 61.0));
        let (mut app, dir) = measuring_app("isotherme");
        (app.iso_on, app.iso_mode, app.iso_above, app.iso_to) = (true, Between, 40.0, 50.0);
        app.evaluate(false);
        for (t, c) in app.temps.iter().zip(&app.colors) {
            assert_eq!(*c == app.iso_color, (40.0..=50.0).contains(t));
        }
        // dew point 9.3 °C at 20 °C and 50 %, here with 1 K more
        (app.iso_mode, app.iso_margin, app.emission.ambient_c, app.emission.humidity) = (Dew, 1.0, 20.0, 0.5);
        app.process(&app.egui_ctx.clone());
        let marked = app.temps.iter().zip(&app.colors).filter(|(t, c)| {
            assert_eq!(**c == app.iso_color, **t <= app.emission.dew_point().unwrap() + 1.0);
            **c == app.iso_color
        });
        assert!((10..app.temps.len() / 2).contains(&marked.count()));
        assert_eq!(app.iso_text(), "bis 10,3 °C (Taupunkt)");
        // comes back after a restart, and is known to the remote control
        let v = Values::parse(&app.settings_text()).unwrap();
        (app.iso_mode, app.iso_margin) = (Above, 0.0);
        assert!(app.apply_settings(v).is_empty());
        assert_eq!((app.iso_mode, app.iso_margin), (Dew, 1.0));
        assert!(app.remote_state_json().contains("\"iso_art\":\"taupunkt\""));
        // dry air has none: nothing is marked
        app.emission.humidity = 0.0;
        app.process(&app.egui_ctx.clone());
        assert!(!app.colors.contains(&app.iso_color));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn typed_numbers() {
        assert_eq!(parse_number("98,6 °F"), Some(98.6));
        assert_eq!(parse_number("-3.5 K"), Some(-3.5));
        assert_eq!(parse_number("abc"), None);
    }

    #[test]
    fn recording_survives_a_lost_camera() {
        let (mut app, cmds, dir) = test_app("ausfall");
        let ctx = app.egui_ctx.clone();
        app.connect_device(device());
        assert!(matches!(cmds.try_recv(), Ok(CamCmd::Open(_))));
        app.camera_msg(CamMsg::Opened("Testkamera".into()));
        app.toggle_raw();
        for _ in 0..3 {
            app.camera_msg(CamMsg::Frame(picture(), Instant::now()));
            app.process(&ctx);
        }
        let samples = app.history.times.len();
        assert!(samples > 0);

        app.camera_msg(CamMsg::Closed);
        assert!(app.outage.is_some() && app.raw_rec.is_some());
        app.outage_tick(&ctx);
        assert!(cmds.try_recv().is_err(), "erst nach einer Pause suchen");
        app.outage.as_mut().unwrap().next_try = Instant::now();
        app.outage_tick(&ctx);
        app.outage_tick(&ctx);
        assert!(matches!(cmds.try_recv(), Ok(CamCmd::Reopen(_))));
        assert!(cmds.try_recv().is_err(), "nur ein Versuch zugleich");
        app.camera_msg(CamMsg::StillMissing);
        assert!(app.outage.is_some());

        app.camera_msg(CamMsg::Opened("Testkamera".into()));
        assert!(app.outage.is_none());
        assert!(app.history.times.len() > samples, "Verlauf bleibt, mit Lücke");
        assert!(app.history.series[0].values.last().unwrap().is_nan());
        app.camera_msg(CamMsg::Frame(picture(), Instant::now()));
        let path = app.raw_rec.as_ref().unwrap().path.clone();
        app.toggle_raw();
        assert_eq!(RawReader::open(&path).unwrap().frames, 4);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn disconnecting_on_purpose_does_not_reconnect() {
        let (mut app, cmds, dir) = test_app("trennen");
        app.connect_device(device());
        app.camera_msg(CamMsg::Opened("Testkamera".into()));
        app.stop_source();
        app.camera_msg(CamMsg::Closed);
        assert!(app.outage.is_none());
        // cancelled while the camera thread was still opening it
        app.connect_device(device());
        app.stop_source();
        app.camera_msg(CamMsg::Opened("Testkamera".into()));
        assert!(matches!(app.source, Source::None));
        assert!(matches!(cmds.try_iter().last(), Some(CamCmd::Close)));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn full_disk_ends_recordings_cleanly() {
        let (mut app, _cmds, dir) = test_app("voll");
        let ctx = app.egui_ctx.clone();
        app.source = Source::Camera("Testkamera".into());
        app.incoming(picture());
        app.process(&ctx);
        app.toggle_raw();
        app.toggle_logger();
        app.toggle_video();
        app.toggle_interval();
        for _ in 0..3 {
            app.incoming(picture());
            app.process(&ctx);
        }
        app.check_disk(Some(DISK_WARN - 1));
        assert!(app.is_recording() && app.notice.take().unwrap().contains("knapp"));
        app.check_disk(Some(DISK_WARN - 1));
        assert!(app.notice.is_none(), "nur einmal warnen");
        let files = app.open_recordings();
        assert_eq!(files.len(), 4);
        app.check_disk(Some(DISK_STOP - 1));
        assert!(!app.is_recording());
        assert!(app.notice.unwrap().contains("fast voll"));
        for f in files {
            assert!(std::fs::metadata(&f).unwrap().len() > 100, "{}", f.display());
        }
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn photos_in_one_second_are_all_kept() {
        let (mut app, _cmds, dir) = test_app("fotos");
        app.incoming(picture());
        app.process(&app.egui_ctx.clone());
        let out = dir.join("fotos");
        for _ in 0..3 {
            app.save_photo_to(&out, "foto").unwrap();
        }
        assert_eq!(std::fs::read_dir(&out).unwrap().count(), 9); // three pictures, three raw files with their settings
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn colors_by_frequency_change_no_values() {
        let (mut app, dir) = measuring_app("haeufigkeit");
        let ctx = app.egui_ctx.clone();
        let (temps, colors, max) = (app.temps.clone(), app.colors.clone(), app.stats.max);
        app.process(&ctx);
        assert!(app.colors == colors && app.view_lut == app.pal_lut, "ab Werk wie bisher");
        app.spread = true;
        app.process(&ctx);
        assert!(app.colors != colors && app.temps == temps && app.stats.max == max);
        assert_eq!(app.palette.lut(), app.pal_lut);
        // photo and window use the same colours, with the scale belonging to them
        let photo = app.render_capture(1, true);
        app.spread = false;
        app.process(&ctx);
        assert!(app.render_capture(1, true) != photo);
        // behind a still picture the live colours come back
        app.spread = true;
        app.process(&ctx);
        app.set_frozen(true);
        let mut other = picture();
        for v in &mut other.raw[..20_000] {
            *v += 900;
        }
        app.incoming(other);
        app.process(&ctx);
        let lut = app.view_lut.clone();
        let live = app.show_still();
        assert!(app.view_lut != lut);
        app.back_to_live(live);
        assert!(app.view_lut == lut);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn time_lapse_of_raw_data() {
        let (mut app, dir) = measuring_app("zeitraffer");
        assert!((app.raw_rate() - 2.46e6).abs() < 0.01e6, "ohne Zeitraffer wie bisher");
        app.raw_every = 3600.0;
        app.toggle_raw();
        for _ in 0..5 {
            app.incoming(picture());
        }
        let p = app.raw_rec.as_ref().unwrap().path.clone();
        assert_eq!(app.raw_rec.as_ref().unwrap().frames, 1, "das erste Bild sofort, dann warten");
        app.toggle_raw();
        assert_eq!(RawReader::open(&p).unwrap().frames, 1);
        app.raw_every = 10.0;
        assert!((app.raw_rate() * 86_400.0 / 850e6 - 1.0).abs() < 0.01, "so steht es im Hinweis");
        let _ = std::fs::remove_dir_all(dir);
    }

    /// The noise filter must not mix pictures from before and after turning.
    #[test]
    fn noise_filter_begins_anew_after_turning() {
        let (mut app, dir) = measuring_app("filter_drehen");
        let ctx = app.egui_ctx.clone();
        let mut hot = ThermalFrame { w: 256, h: 192, raw: vec![(295.0f32 * 64.0) as u16; 256 * 192] };
        for y in 0..20 {
            hot.raw[y * 256..y * 256 + 20].fill((373.0f32 * 64.0) as u16);
        }
        app.noise_filter = 3;
        type Turn = fn(&mut ThermoApp);
        let turns: [(Turn, (f32, f32)); 2] = [(|a| a.flip_h = true, (10.0, 10.0)), (|a| a.rotation = 2, (245.0, 10.0))];
        for (turn, (x, y)) in turns {
            app.incoming(hot.clone());
            turn(&mut app);
            app.incoming(hot.clone());
            app.process(&ctx);
            app.tools.clear();
            app.add_tool(Shape::Spot { x, y });
            app.read_tools();
            // the hot corner is somewhere else now, here it is as cold as everywhere
            let want = app.lut.c((295.0f32 * 64.0) as u16);
            assert!((app.tools[0].reading.value - want).abs() < 0.1, "{} statt {want}", app.tools[0].reading.value);
        }
        let _ = std::fs::remove_dir_all(dir);
    }

    /// A point on the cup stays on the cup: every kind of tool reads the same after turning and
    /// mirroring, also behind a still picture and after undoing.
    #[test]
    fn tools_turn_with_the_picture() {
        let (mut app, dir) = measuring_app("werkzeuge_drehen");
        let ctx = app.egui_ctx.clone();
        app.source = Source::Camera("Testkamera".into());
        app.tools.clear();
        let f = ThermalFrame { w: 256, h: 192, raw: (0..256 * 192).map(|i| 19_000 + (i % 256) as u16 * 7 + (i / 256) as u16 * 3).collect() };
        app.incoming(f.clone());
        let shapes = [
            Shape::Spot { x: 40.0, y: 30.0 },
            Shape::Area { x0: 100.0, y0: 20.0, x1: 140.0, y1: 35.0 },
            Shape::Line { x0: 10.0, y0: 150.0, x1: 60.0, y1: 150.0 },
            Shape::Circle { cx: 200.0, cy: 100.0, r: 12.0 },
            Shape::poly(&[(20.25, 80.25), (60.5, 90.25), (30.25, 120.75)]), // no pixel exactly on the outline
        ];
        let ids = shapes.map(|s| app.add_tool(s));
        app.add_tool(Shape::Delta { a: ids[0], b: ids[3] });
        app.undo.reset(app.snapshot());
        app.process(&ctx);
        let read = |app: &ThermoApp| app.tools.iter().map(|t| [t.reading.max, t.reading.avg, t.reading.min]).collect::<Vec<_>>();
        let same = |app: &ThermoApp, want: &[[f32; 3]]| read(app).iter().zip(want).all(|(a, b)| a.iter().zip(b).all(|(a, b)| (a - b).abs() < 0.02));
        let want = read(&app);
        for t in [(1, false, false), (1, true, false), (3, true, true), (2, false, true), (0, false, false)] {
            (app.rotation, app.flip_h, app.flip_v) = t;
            app.set_frozen(true);
            app.incoming(f.clone());
            app.process(&ctx);
            assert!(!app.frozen && same(&app, &want), "{t:?}: {:?} statt {want:?}", read(&app));
            app.undo_tick(&ctx);
            assert!(!app.undo.can_undo(), "Drehen ist kein Schritt");
        }
        assert_eq!(app.tools.iter().take(5).map(|t| t.shape).collect::<Vec<_>>(), shapes);

        // a step from before turning
        app.tools.remove(0);
        app.undo_tick(&ctx);
        app.rotation = 3;
        app.incoming(f.clone());
        app.undo_step(true);
        app.new_frame = true;
        app.process(&ctx);
        assert!(app.tools.len() == 6 && same(&app, &want), "{:?}", read(&app));

        // the settings know the tools as they are now, and the next start does not turn them again
        let shapes = app.tools.iter().map(|t| t.shape).collect::<Vec<_>>();
        app.settings_tick(true);
        let (mut b, _c) = start_app(&dir);
        b.source = Source::Camera("Testkamera".into());
        b.incoming(f.clone());
        assert_eq!(b.tools.iter().take(5).map(|t| t.shape).collect::<Vec<_>>(), shapes[..5]);

        // an opened file comes as it was saved: its tools stay
        b.incoming_from_file(f.clone());
        let before = b.tools.iter().map(|t| t.shape).collect::<Vec<_>>();
        b.rotation = 0;
        b.incoming_from_file(f);
        assert_eq!(b.tools.iter().map(|t| t.shape).collect::<Vec<_>>(), before);
        let _ = std::fs::remove_dir_all(dir);
    }

    /// Bare metal with a far too high reflected temperature: no value, so no alarm either, and
    /// empty cells in the log.
    #[test]
    fn impossible_temperatures_raise_no_alarm() {
        let (mut app, dir) = measuring_app("kein_wert");
        let ctx = app.egui_ctx.clone();
        app.source = Source::Camera("Testkamera".into());
        app.tools.clear();
        // left half 20 °C, right half 60 °C
        let f = ThermalFrame { w: 256, h: 192, raw: (0..256 * 192).map(|i| c_to_raw(if i % 256 < 128 { 20.0 } else { 60.0 })).collect() };
        for x0 in [10.0, 150.0, 100.0] {
            app.add_tool(Shape::Area { x0, y0: 10.0, x1: x0 + 50.0, y1: 50.0 });
            let t = app.tools.last_mut().unwrap();
            (t.lo_on, t.lo, t.lo_metric) = (true, -10.0, Metric::Min);
        }
        app.emission = EmissionSettings { emissivity: 0.2, reflected_c: 40.0, distance_m: 0.0, ..Default::default() };
        app.incoming(f.clone());
        app.process(&ctx);
        let r = |i: usize| app.tools[i].reading;
        assert!(r(0).max.is_nan() && r(0).avg.is_nan() && !app.tools.iter().any(|t| t.in_alarm));
        assert!(r(1).min > 60.0 && r(2).min == r(1).min, "zählt nur, was einen Wert hat");
        assert_eq!((app.stats.none, app.stats.min), (128 * 192, r(1).min));
        assert!(app.cur_lo.is_finite() && app.cur_hi.is_finite());
        // the same reading with settings that fit is an alarm
        app.emission.reflected_c = 28.0;
        app.incoming(f.clone());
        app.process(&ctx);
        assert!(app.tools[0].in_alarm && app.tools[0].reading.min < -10.0, "{}", app.tools[0].reading.min);

        // nothing at all has a value
        app.emission.reflected_c = 150.0;
        app.emission.emissivity = 0.05;
        app.incoming(f);
        app.process(&ctx);
        assert!(app.stats.max.is_nan() && app.stats.center.is_nan() && !app.tools.iter().any(|t| t.in_alarm));
        assert!(app.cur_lo.is_finite() && app.cur_hi > app.cur_lo);
        let ids = app.csv_ids();
        let row = app.csv_row(&ids, Instant::now());
        assert!(row[2..row.len() - 1].iter().all(|c| c.is_empty()), "{row:?}");
        assert!(app.can_signals().1.iter().take(4).all(|v| v.is_nan()));
        assert!(app.stream_json().contains("null") && !app.stream_json().contains("NaN"));
        let (lo, hi) = (app.man_lo, app.man_hi);
        app.keep_range();
        assert_eq!((app.man_lo, app.man_hi), (lo, hi));
        app.remember_picture();
        assert!(app.difference().unwrap().d.iter().all(|d| d.is_nan()));
        app.capture(app.look(2, true), chrono::Local::now()).draw();
        let _ = std::fs::remove_dir_all(dir);
    }

    /// Values of an opened file do not belong into recordings of the live picture.
    #[test]
    fn opened_file_stays_out_of_live_recordings() {
        let (mut app, dir) = measuring_app("datei_im_protokoll");
        let ctx = app.egui_ctx.clone();
        let mut old = picture();
        old.raw.iter_mut().for_each(|r| *r += 64 * 200);
        let file = dir.join("alt.tcraw");
        save_raw_single(&old, file.clone(), false).unwrap();
        (app.log_every, app.interval.every_s) = (0.0, 0.5);
        app.toggle_logger();
        app.toggle_video();
        app.toggle_interval();
        let live = |app: &mut ThermoApp| {
            app.source = Source::Camera("Testkamera".into());
            app.incoming(picture());
            app.process(&ctx);
        };
        live(&mut app);
        let rows = |app: &ThermoApp| (app.logger.as_ref().unwrap().0.rows, app.video.as_ref().unwrap().frames, app.interval.count);
        let before = rows(&app);
        assert!(before.0 == 1 && before.2 == 1);
        app.interval.next_at = Instant::now();
        app.open_paths(vec![file]);
        app.process(&ctx);
        app.seek_playback(0);
        app.process(&ctx);
        assert_eq!(rows(&app), before);
        // the live picture comes back: they go on
        live(&mut app);
        assert_eq!((rows(&app).0, rows(&app).2), (2, 2));
        // begun with the file on display, its values are meant
        app.stop_logger();
        app.open_paths(vec![dir.join("alt.tcraw")]);
        app.toggle_logger();
        app.seek_playback(0);
        app.process(&ctx);
        assert_eq!(app.logger.as_ref().unwrap().0.rows, 1);
        app.stop_video();
        let _ = std::fs::remove_dir_all(dir);
    }

    /// Without a picture the bus gets „no value“, not the last temperature for ever.
    #[test]
    fn can_has_no_values_without_a_camera() {
        let (mut app, dir) = measuring_app("can_ausfall");
        app.last_cam_frame = Instant::now();
        assert!(app.can_signals().1.iter().all(|v| v.is_finite()));
        let names = app.can_layout_key();
        app.last_cam_frame = Instant::now() - NO_PICTURE;
        assert!(app.can_signals().1.iter().all(|v| v.is_nan()), "die Kamera liefert nichts mehr");
        app.last_cam_frame = Instant::now();
        app.camera_lost();
        assert!(app.can_signals().1.iter().all(|v| v.is_nan()), "die Kamera ist weg");
        assert_eq!(app.can_layout_key(), names, "die Belegung bleibt");
        let _ = std::fs::remove_dir_all(dir);
    }

    /// Photos and alarms in an opened recording carry the time of the picture shown, also between
    /// two pictures of a time lapse and behind a stopped picture.
    #[test]
    fn played_picture_keeps_its_time() {
        let (mut app, dir) = measuring_app("wiedergabezeit");
        let ctx = app.egui_ctx.clone();
        let file = dir.join("reihe.tcraw");
        let mut w = RawWriter::create(file.clone(), 256, 192, false).unwrap();
        for i in 0..5 {
            w.push_at(i as f64 * 60_000.0, &picture()).unwrap();
        }
        w.finish().unwrap();
        app.open_paths(vec![file]);
        app.process(&ctx);
        let at = |app: &ThermoApp| (app.picture_time() - app.file_origin.unwrap()).num_seconds();
        let play = |app: &mut ThermoApp, speed: f32| {
            let Source::Playback(pb) = &mut app.source else { panic!() };
            (pb.playing, pb.speed) = (true, speed);
            app.poll_sources(&ctx);
            let Source::Playback(pb) = &app.source else { panic!() };
            (pb.index, pb.pos_ms)
        };
        // one step is at most 0.2 s of real time
        let (i, pos) = play(&mut app, 600.0);
        assert!(i == 0 && pos > 5_000.0, "{i} {pos}");
        assert_eq!(at(&app), 0, "es ist noch das erste Bild zu sehen");
        for _ in 0..100 {
            if play(&mut app, 600.0).0 > 0 {
                break;
            }
        }
        assert_eq!(at(&app), 60);
        app.set_frozen(true);
        let stood = play(&mut app, 100_000.0);
        assert_eq!((stood.0, at(&app)), (1, 60), "das Bild steht, also auch seine Zeit und Nummer");
        let _ = std::fs::remove_dir_all(dir);
    }

    /// The drive with the running recordings counts, also after another folder was chosen.
    #[test]
    fn disk_of_running_recordings_is_watched() {
        let (mut app, dir) = measuring_app("platz");
        assert_eq!(app.watched_folders(), [app.out_dir.clone()]);
        let old = app.out_dir.clone();
        app.toggle_logger();
        app.out_dir = dir.join("anderswo");
        assert_eq!(app.watched_folders(), [old.clone()]);
        app.toggle_interval();
        assert_eq!(app.watched_folders(), [old, app.interval.folder.clone()]);
        app.interval.active = false;
        // a later recording is warned about again
        app.disk_warned = true;
        app.stop_logger();
        app.tab = Tab::Measure;
        app.disk_tick();
        assert!(!app.disk_warned);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn raw_recording_goes_on_behind_a_still_picture() {
        let (mut app, _cmds, dir) = test_app("standbild");
        app.incoming(picture());
        app.toggle_raw();
        app.set_frozen(true);
        app.incoming(picture());
        assert_eq!(app.raw_rec.as_ref().unwrap().frames, 1);
        drop(app);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn settings_come_back_after_a_restart() {
        let (mut app, _cmds, dir) = test_app("einstellungen");
        app.palette = Palette::Arctic;
        app.unit = TempUnit::Kelvin;
        app.spread = true;
        app.raw_every = 7.5;
        app.emission.emissivity = 0.79;
        app.material = Some("Stahl, oxidiert".into());
        app.rotation = 2;
        app.can_base_id = 0x123;
        app.remote_on = true;
        app.remote_pw = "geheim99".into();
        app.remove_tool(1);
        let id = app.add_tool(Shape::poly(&[(10.0, 10.0), (30.5, 12.0), (20.0, 40.0)]));
        let t = app.tools.iter_mut().find(|t| t.id == id).unwrap();
        t.name = "Lager = links ä".into();
        t.lo_on = true;
        t.lo = -3.5;
        t.metrics = [false, true, true];
        app.settings_tick(true);
        let text = app.settings_text();
        let file = dir.join("daten").join(SETTINGS_FILE);
        assert!(!std::fs::read_to_string(&file).unwrap().contains("geheim99"));

        let (b, _c) = start_app(&dir);
        assert_eq!(b.saved_settings, text);
        assert_eq!(b.tools.last().unwrap().name, "Lager = links ä");
        assert_eq!(b.tools.last().unwrap().shape, app.tools.last().unwrap().shape);
        assert_eq!((b.palette, b.unit, b.can_id_text.as_str()), (Palette::Arctic, TempUnit::Kelvin, "123"));
        assert!(!b.remote_on && b.spread && b.raw_every == 7.5);

        // damaged lines: the rest still counts
        let broken = text.replace("emissionsgrad = 0.79", "emissionsgrad = 7").replace("polygon 10,10", "polygon 10,x");
        std::fs::write(&file, broken).unwrap();
        let (mut c, _c) = start_app(&dir);
        assert_eq!((c.emission.emissivity, c.palette), (0.95, Palette::Arctic));
        assert_eq!(c.tools.len(), b.tools.len() - 1);
        assert!(c.events.iter().any(|e| e.contains("emissionsgrad")));
        c.reset_settings();
        assert_eq!(c.settings_text(), c.default_settings);
        assert_eq!(c.tools.len(), 4);

        std::fs::write(&file, [0u8; 50]).unwrap();
        let (d, _c) = start_app(&dir);
        assert!(d.notice.unwrap().contains("beschädigt"));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn damaged_files_do_not_disturb_the_program() {
        let (mut app, _cmds, dir) = test_app("oeffnen");
        let ctx = app.egui_ctx.clone();
        let p = dir.join("a.tcraw");
        let mut w = RawWriter::create(p.clone(), 64, 48, false).unwrap();
        for i in 0..4 {
            w.push(&ThermalFrame { w: 64, h: 48, raw: vec![19000 + i; 64 * 48] }).unwrap();
        }
        w.finish().unwrap();
        let mut b = std::fs::read(&p).unwrap();
        let size = 8 + 64 * 48 * 2;
        b[24 + size..24 + size + 8].copy_from_slice(&f64::NAN.to_le_bytes());
        b[24 + 2 * size..24 + 2 * size + 8].copy_from_slice(&1e300f64.to_le_bytes());
        b.truncate(b.len() - 10);
        std::fs::write(&p, &b).unwrap();
        app.open_paths(vec![p.clone()]);
        app.process(&ctx);
        assert!(matches!(&app.source, Source::Playback(pb) if pb.store.frames() == 3));
        assert!(app.events.iter().any(|e| e.contains("unterbrochen")));
        app.export_history();
        assert!(app.events.iter().any(|e| e.contains("Verlauf exportiert (3 Zeilen)")));
        // the file is replaced by nonsense: message, program and picture stay
        std::fs::write(&p, b"kaputt").unwrap();
        app.open_paths(vec![p]);
        assert!(app.notice.as_ref().unwrap().contains("Öffnen fehlgeschlagen"));
        assert!(matches!(app.source, Source::Playback(_)));
        drop(app);
        let _ = std::fs::remove_dir_all(dir);
    }

    /// The columns say °C: switching the display must not write °F below them.
    #[test]
    fn running_tables_keep_their_unit_and_style() {
        let (mut app, dir) = measuring_app("tabelle_einheit");
        let ctx = app.egui_ctx.clone();
        app.log_every = 0.0;
        app.toggle_logger();
        app.toggle_video();
        let files = [app.logger.as_ref().unwrap().0.path.clone(), app.video_csv.as_ref().unwrap().path.clone()];
        for unit in [TempUnit::Celsius, TempUnit::Fahrenheit] {
            app.unit = unit;
            app.csv_german = unit == TempUnit::Celsius;
            app.incoming(picture());
            app.process(&ctx);
        }
        app.toggle_logger();
        app.finish_videos();
        for f in files {
            let text = std::fs::read_to_string(&f).unwrap();
            let rows: Vec<Vec<&str>> = text.lines().map(|l| l.split(';').collect()).collect();
            assert_eq!(rows.len(), 3, "{text}");
            assert_eq!(rows[1].len(), rows[0].len());
            assert_eq!(rows[1][2..], rows[2][2..], "gleiches Bild, gleiche Zahlen: {text}");
        }
        let _ = std::fs::remove_dir_all(dir);
    }

    /// Pictures that waited while the window was busy: those from before the log began do not
    /// belong into it, and a photo carries the time of its picture.
    #[test]
    fn waiting_pictures_and_their_time() {
        let (mut app, dir) = measuring_app("wartende_bilder");
        app.log_every = 0.0;
        app.toggle_logger();
        let began = Instant::now() - Duration::from_secs(20);
        let lg = &mut app.logger.as_mut().unwrap().0;
        lg.started = began;
        let path = lg.path.clone();
        for ms in [-80i64, -40, 0, 40] {
            let by = Duration::from_millis(ms.unsigned_abs());
            let at = if ms < 0 { began - by } else { began + by };
            app.incoming_at(picture(), at);
            app.measure_waiting();
        }
        app.toggle_logger();
        let ms: Vec<String> = std::fs::read_to_string(path).unwrap().lines().skip(1).map(|l| l.split(';').nth(1).unwrap().to_string()).collect();
        assert_eq!(ms, ["0", "40"]);
        let ago = |t: chrono::DateTime<chrono::Local>| (chrono::Local::now() - t).num_milliseconds();
        assert!((19_900..25_000).contains(&ago(app.picture_time())), "{}", ago(app.picture_time()));
        // stopped now: the still picture keeps the time it was taken
        app.set_frozen(true);
        let time = app.still.as_ref().unwrap().time;
        assert!((19_900..25_000).contains(&ago(time)));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn exported_curve_with_separators_in_names() {
        let (mut app, dir) = measuring_app("verlauf_namen");
        app.tools[0].name = "Lager; \"links\"".into();
        app.last_sample = -1e9;
        app.sample_history();
        app.export_history();
        let file = std::fs::read_dir(dir.join("aufnahmen")).unwrap().flatten().map(|e| e.path()).find(|p| p.to_string_lossy().contains("verlauf_export")).unwrap();
        let text = std::fs::read_to_string(file).unwrap();
        let (head, row) = (text.lines().next().unwrap(), text.lines().nth(1).unwrap());
        assert!(head.contains("\"Lager; \"\"links\"\" [°C]\""), "{head}");
        assert_eq!(head.replace("Lager; ", "").split(';').count(), row.split(';').count());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn tool_without_a_name_survives_a_restart() {
        let (mut app, _cmds, dir) = test_app("ohne_namen");
        app.tools.clear();
        let a = app.add_tool(Shape::Spot { x: 1.0, y: 2.0 });
        let b = app.add_tool(Shape::Spot { x: 3.0, y: 4.0 });
        app.add_delta(a, b).unwrap();
        app.tools[0].name = "  ".into();
        app.settings_tick(true);
        let (again, _cmds) = start_app(&dir);
        assert_eq!(again.tools.len(), 3, "{:?}", again.events);
        assert_eq!(again.tools[0].shape, Shape::Spot { x: 1.0, y: 2.0 });
        assert_eq!(again.settings_text(), app.settings_text());
        let _ = std::fs::remove_dir_all(dir);
    }

    /// Stream, compare and report may ask for the picture before the next evaluation.
    #[test]
    fn opening_a_larger_picture_is_consistent_at_once() {
        let (mut app, dir) = measuring_app("groesseres_bild");
        let p = dir.join("gross.tcraw");
        crate::record::save_raw_single(&ThermalFrame { w: 320, h: 240, raw: vec![19500; 320 * 240] }, p.clone(), false).unwrap();
        app.open_reference(&p);
        app.open_paths(vec![p]);
        assert!(app.render_capture(1, false).width() >= 320);
        assert!(app.cur_lo > app.stats.min - 1.5 && app.cur_hi < app.stats.max + 1.5, "die Farben passen sofort zum Bild");
        assert_eq!(app.difference().unwrap().d.len(), 320 * 240);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn chosen_alarm_values_in_files_and_remote_control() {
        let (mut app, dir) = measuring_app("kennwert_ueberall");
        // the default is written as before, so other versions read it
        assert!(app.settings_text().contains(" 010 ja nein 60 nein 5 Wand\n"));
        let id = app.tools[1].id.to_string();
        let mut set = |field: &str, value: &str| {
            let params = [("id", id.as_str()), ("feld", field), ("wert", value)].map(|(k, v)| (k.to_string(), v.to_string()));
            app.apply_command(Command { action: "werkzeug".into(), params: params.into_iter().collect() });
        };
        set("hi_wert", "mittel");
        set("lo_wert", "min");
        set("lo_wert", "median"); // unknown: stays
        set("hi_an", "1");
        set("hi", "38");
        assert_eq!((app.tools[1].hi_metric, app.tools[1].lo_metric), (Metric::Avg, Metric::Min));
        assert!(app.remote_state_json().contains("\"hi_an\":true,\"hi\":38.00,\"hi_wert\":\"mittel\",\"lo_an\":false,\"lo\":5.00,\"lo_wert\":\"min\""));
        app.evaluate(false);
        assert!(app.tools[1].in_alarm && app.stream_json().contains("\"alarm\":true,\"alarm_text\":\"Mittel über 38,0 °C\""));
        app.tools[1].hi = 45.0; // between mean and maximum
        app.evaluate(false);
        assert!(!app.tools[1].in_alarm && app.stream_json().contains("\"alarm\":false,\"alarm_text\":\"\""));

        let line = tool_to_text(&app.tools[1], &app.tools);
        assert!(line.ends_with(" 010 ja ja:mittel 45 nein:min 5 Wand"), "{line}");
        let back = tool_from_text(&line).unwrap();
        assert_eq!((back.hi_on, back.hi_metric, back.lo_on, back.lo_metric), (true, Metric::Avg, false, Metric::Min));
        let old = tool_from_text("bereich 12,106,76,148 #5ac8ff 100 ja ja 60 nein 5 B1").unwrap();
        assert_eq!((old.hi_on, old.hi_metric, old.lo_metric), (true, Metric::Max, Metric::Max));
        assert!(tool_from_text("bereich 12,106,76,148 #5ac8ff 100 ja ja:median 60 nein 5 B1").is_none());
        // a delay is an addition that only appears when it is used
        app.tools[1].hi_wait = 2.5;
        let line = tool_to_text(&app.tools[1], &app.tools);
        assert!(line.ends_with(" 010 ja ja:mittel:2.5 45 nein:min 5 Wand"), "{line}");
        let back = tool_from_text(&line).unwrap();
        assert_eq!((back.hi_metric, back.hi_wait, back.lo_wait), (Metric::Avg, 2.5, 0.0));
        app.tools[0].lo_wait = 10.0;
        assert!(tool_to_text(&app.tools[0], &app.tools).ends_with(" nein 60 nein:max:10 5 Lager"));
        for wrong in ["ja:max:", "ja:max:-1", "ja:max:99999", "ja:max:NaN", "ja:max:5:5", "ja:5"] {
            assert!(tool_from_text(&format!("punkt 1,2 #5ac8ff 100 ja {wrong} 60 nein 5 P")).is_none(), "{wrong}");
        }
        app.tools[0].lo_wait = 0.0;
        app.tools[1].hi_wait = 0.0;
        // settings and undo
        app.settings_tick(true);
        let (again, _cmds) = start_app(&dir);
        assert_eq!(again.tools[1].hi_metric, Metric::Avg);
        app.undo.reset(app.snapshot());
        app.tools[1].hi_metric = Metric::Min;
        app.undo_step(true);
        assert_eq!(app.tools[1].hi_metric, Metric::Avg);
        let _ = std::fs::remove_dir_all(dir);
    }

    /// Language and design: files of older versions, saving, starting again.
    #[test]
    fn language_and_design_are_saved() {
        let (mut app, _cmds, dir) = test_app("sprache");
        assert_eq!((app.lang, app.design), (LangChoice::Auto, Design::Dark));
        let text = app.settings_text();
        let old: String = text.lines().filter(|l| !l.starts_with("sprache") && !l.starts_with("design")).map(|l| format!("{l}\n")).collect();
        assert_ne!(old, text);
        assert!(app.apply_settings(Values::parse(&old).unwrap()).is_empty());
        assert_eq!((app.lang, app.design), (LangChoice::Auto, Design::Dark));
        (app.lang, app.design) = (LangChoice::En, Design::Light);
        app.use_language();
        let text = app.settings_text();
        assert!(text.contains("sprache = en\n") && text.contains("design = hell\n"), "{text}");
        lang::set(lang::Lang::De);
        let (mut next, _cmds) = start_app(&dir.join("zwei"));
        assert!(next.apply_settings(Values::parse(&text).unwrap()).is_empty());
        assert_eq!((next.lang, next.design, lang::lang()), (LangChoice::En, Design::Light, lang::Lang::En));
        assert_eq!(next.settings_text(), text);
        // unknown values change nothing
        next.apply_settings(Values::parse(&text.replace("sprache = en", "sprache = xx").replace("design = hell", "design = bunt")).unwrap());
        assert_eq!((next.lang, next.design), (LangChoice::En, Design::Light));
        lang::set(lang::Lang::De);
        let _ = std::fs::remove_dir_all(dir);
    }

    /// What other programs or this one read again is the same in every language.
    #[test]
    fn files_do_not_depend_on_the_language() {
        let (mut app, dir) = measuring_app("sprache_dateien");
        app.current_material();
        let files = |app: &ThermoApp| {
            let ids = app.csv_ids();
            let start = Instant::now();
            let (signals, values) = app.can_signals();
            let mut row = app.csv_row(&ids, start);
            row.drain(..2); // time
            let json = |s: String| s.split_once("\"quelle\"").map(|p| p.1.to_string()).unwrap();
            (app.csv_header(&ids), row, signals.iter().map(|s| format!("{} {}", s.name, s.comment)).collect::<Vec<_>>(), values, json(app.stream_json()), json(app.remote_state_json()), app.settings_text())
        };
        let de = files(&app);
        app.lang = LangChoice::En;
        app.use_language();
        app.lang = LangChoice::Auto;
        assert_eq!(app.history.series.iter().find(|s| s.key == KEY_CENTER).map(|s| s.name.as_str()).unwrap_or("Center"), "Center");
        let en = files(&app);
        assert_eq!(de, en);
        // the window itself changes
        assert_eq!(Status::Lost.text(), "Camera disconnected");
        assert_eq!(limit_text(Some(Metric::Avg), true, "5.0 °C"), "Avg above 5.0 °C");
        assert_eq!(fmt_num(1.26, 1), "1.3");
        lang::set(lang::Lang::De);
        assert_eq!(limit_text(Some(Metric::Avg), true, "5,0 °C"), "Mittel über 5,0 °C");
        let _ = std::fs::remove_dir_all(dir);
    }

    /// Pictures with everything burnt in, drawn by version 0.8.0: size and checksum.
    #[test]
    fn burnt_in_pictures_as_before() {
        use chrono::TimeZone;
        let (mut app, dir) = measuring_app("bild_wie_bisher");
        let ctx = app.egui_ctx.clone();
        app.add_tool(Shape::Circle { cx: 200.0, cy: 50.0, r: 18.0 });
        app.add_tool(Shape::poly(&[(120.0, 20.0), (175.0, 30.0), (185.0, 75.0), (140.0, 90.0), (110.0, 60.0)]));
        app.add_tool(Shape::Line { x0: 96.0, y0: 128.0, x1: 246.0, y1: 128.0 });
        // a fixed time of day
        let time = chrono::Local.with_ymd_and_hms(2026, 3, 4, 5, 6, 7).unwrap();
        app.still = app.frame.clone().map(|frame| Still { frame, time });
        app.in_still = true;
        let mut got = Vec::new();
        for (scale, marks, look) in [(3, true, 0), (1, true, 1), (4, true, 2), (2, false, 3), (3, true, 4)] {
            app.unit = if look == 1 { TempUnit::Fahrenheit } else { TempUnit::Celsius };
            (app.iso_on, app.iso_mode, app.iso_to) = (look == 2, IsoMode::Below, 21.0);
            (app.cap_labels, app.cap_scale, app.cap_info) = (look != 4, look != 3, look != 4);
            app.spread = look == 3;
            lang::set(if look == 2 { lang::Lang::En } else { lang::Lang::De });
            app.process(&ctx);
            let img = app.render_capture(scale, marks);
            let sum = img.as_raw().iter().fold(0xcbf2_9ce4_8422_2325u64, |h, b| (h ^ *b as u64).wrapping_mul(0x100_0000_01b3));
            got.push((img.width(), img.height(), sum));
        }
        lang::set(lang::Lang::De);
        let before = [
            (867, 633, 10005548570271520445),
            (312, 225, 12506965442479525913),
            (1146, 839, 10213447336566139271),
            (512, 429, 4813665144734865139),
            (867, 576, 13156608454836229738),
        ];
        assert_eq!(got, before);
        let _ = std::fs::remove_dir_all(dir);
    }
}

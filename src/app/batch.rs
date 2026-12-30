//! Many recordings evaluated at once with the same tools: a table with one row for each.
//!
//! A thread of its own reads every picture of every file, so short peaks are not missed. What
//! cannot be read is named in the row of the file and never ends the whole run.

use super::*;
use crate::record::io_text;
use std::sync::atomic::AtomicU64;
use std::sync::mpsc::{channel, Receiver, Sender};

/// Folders inside the chosen one are followed so deep.
const DEEPEST: usize = 8;
const ROW: f32 = 22.0;

/// A text for the window and the same one for the table, which does not depend on the language.
#[derive(Clone, Debug, PartialEq)]
struct Both {
    shown: String,
    table: String,
}

fn both(f: impl Fn() -> String) -> Both {
    Both { shown: f(), table: lang::neutral(&f) }
}

/// Values over all pictures of one recording, in °C.
#[derive(Clone, Debug)]
struct Summary {
    frames: usize,
    unreadable: usize,
    cut_off: bool,
    /// of a packed file more than the last picture can be missing
    packed: bool,
    secs: f64,
    emissivity: f32,
    max: f32,
    min: f32,
    avg: f32,
    /// highest, average and lowest value of every tool
    tools: Vec<[f32; 3]>,
    /// names of the tools beyond a limit in at least one picture
    beyond: Vec<String>,
}

#[derive(Clone, Debug)]
struct Row {
    path: PathBuf,
    /// name below the folder chosen
    name: String,
    began: Option<chrono::DateTime<chrono::Local>>,
    result: Result<Summary, Both>,
}

impl Row {
    fn note(&self) -> String {
        match &self.result {
            Err(e) => e.shown.clone(),
            Ok(v) => v.note(),
        }
    }
}

impl Summary {
    fn note(&self) -> String {
        let mut t = Vec::new();
        if self.unreadable > 0 {
            t.push(trf!("{frames} nicht lesbar", frames = lang::pictures(self.unreadable)));
        }
        if self.cut_off && self.packed {
            t.push(trf!("nur die ersten {frames} lesbar", frames = lang::pictures(self.frames + self.unreadable)));
        } else if self.cut_off {
            t.push(tr("letztes Bild unvollständig, weggelassen").to_string());
        }
        t.join(", ")
    }
}

/// How the recordings are evaluated.
#[derive(Clone)]
struct Plan {
    tools: Vec<Tool>,
    emission: EmissionSettings,
    /// emission values stored beside a recording come first
    own_emission: bool,
}

enum Msg {
    /// number and size of the files
    Found(usize, u64),
    Row(Row),
    /// the folder itself is not readable
    Failed(String),
}

struct Run {
    rx: Receiver<Msg>,
    stop: Arc<AtomicBool>,
    /// bytes looked at so far
    read: Arc<AtomicU64>,
}

impl Drop for Run {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

/// Where the tools come from.
#[derive(Clone, PartialEq, Default)]
enum Tools {
    #[default]
    Now,
    Template(String),
}

#[derive(Default)]
pub struct Batch {
    pub open: bool,
    dir: String,
    deep: bool,
    from: Tools,
    own_emission: bool,
    run: Option<Run>,
    files: usize,
    bytes: u64,
    /// tools of the table shown
    tools: Vec<Tool>,
    rows: Vec<Row>,
    stopped: bool,
    failed: Option<String>,
    began: Option<Instant>,
}

/// Raw files in the folder, sorted by name; what must not be read is left out.
fn files_in(dir: &std::path::Path, depth: usize, out: &mut Vec<(PathBuf, u64)>) -> Result<(), String> {
    let mut list: Vec<_> = std::fs::read_dir(dir).map_err(io_text)?.flatten().collect();
    list.sort_by_key(|e| e.path());
    for e in list {
        let (p, Ok(kind)) = (e.path(), e.file_type()) else { continue };
        if kind.is_dir() && depth > 0 {
            let _ = files_in(&p, depth - 1, out);
        } else if !kind.is_dir() && p.extension().is_some_and(|x| x.eq_ignore_ascii_case("tcraw")) {
            out.push((p, e.metadata().map(|m| m.len()).unwrap_or(0)));
        }
    }
    Ok(())
}

/// Highest, average and lowest of the values so far; missing values do not count.
#[derive(Clone, Copy)]
struct Span {
    max: f32,
    min: f32,
    sum: f64,
    n: usize,
}

impl Span {
    const EMPTY: Span = Span { max: f32::MIN, min: f32::MAX, sum: 0.0, n: 0 };

    fn add(&mut self, max: f32, avg: f32, min: f32) {
        if max.is_finite() && avg.is_finite() && min.is_finite() {
            self.max = self.max.max(max);
            self.min = self.min.min(min);
            self.sum += avg as f64;
            self.n += 1;
        }
    }

    fn values(&self) -> [f32; 3] {
        if self.n == 0 {
            [f32::NAN; 3]
        } else {
            [self.max, (self.sum / self.n as f64) as f32, self.min]
        }
    }
}

/// Every picture of one file; `None` = stopped meanwhile.
fn evaluate_file(path: &std::path::Path, plan: &Plan, luts: &mut LutCache, stop: &AtomicBool, read: &AtomicU64) -> Option<(Option<chrono::DateTime<chrono::Local>>, Result<Summary, Both>)> {
    let mut r = match RawReader::open(path) {
        Ok(r) => r,
        Err(_) => return Some((None, Err(both(|| RawReader::open(path).err().unwrap_or_default())))),
    };
    let mut emission = plan.emission;
    let mut began = None;
    if let Some(mut v) = session::read_values(&session::sidecar(path)) {
        began = session::began(&v);
        if plan.own_emission {
            read_emission(&mut v, &mut emission);
        }
        // belongs to the camera and not to the way of measuring
        read_cal(&mut v, &mut emission);
    }
    // without a note: a recording ends when its file was last written
    let began = began.or_else(|| file_time(path).map(|t| t - chrono::Duration::milliseconds(r.duration_ms.round() as i64)));
    let mut tools = plan.tools.clone();
    for t in &mut tools {
        clamp_shape(&mut t.shape, r.w as f32, r.h as f32);
    }
    let lut = TempLut::build(&emission);
    let mut picture = Span::EMPTY;
    let mut spans = vec![Span::EMPTY; tools.len()];
    let mut beyond = vec![false; tools.len()];
    let (mut unreadable, mut temps) = (0, Vec::new());
    for i in 0..r.frames {
        if stop.load(Ordering::Relaxed) {
            return None;
        }
        read.fetch_add(r.bytes_of(i), Ordering::Relaxed);
        let Ok((_, f)) = r.read(i) else {
            unreadable += 1;
            continue;
        };
        temps.clear();
        temps.extend(f.raw.iter().map(|r| lut.c(*r)));
        let s = frame_stats(&temps, f.w, f.h);
        picture.add(s.max, s.mean, s.min);
        let readings = measure_tools(&tools, &f, &emission, &temps, luts);
        for (((t, r), span), out) in tools.iter_mut().zip(readings).zip(&mut spans).zip(&mut beyond) {
            t.reading = r;
            span.add(r.max, if t.shape.single() { r.value } else { r.avg }, r.min);
            *out |= alarm::violations(t).iter().any(Option::is_some);
        }
    }
    if r.frames == unreadable {
        return Some((began, Err(both(|| tr("kein Bild lesbar").into()))));
    }
    let [max, avg, min] = picture.values();
    Some((
        began,
        Ok(Summary {
            frames: r.frames - unreadable,
            unreadable,
            cut_off: r.cut_off,
            packed: r.packed(),
            secs: r.duration_ms / 1000.0,
            emissivity: emission.emissivity,
            max,
            min,
            avg,
            tools: spans.iter().map(Span::values).collect(),
            beyond: tools.iter().zip(beyond).filter(|t| t.1).map(|t| t.0.name.clone()).collect(),
        }),
    ))
}

/// Runs in the background until all files are done or `stop` is set.
fn work(dir: PathBuf, deep: bool, busy: Vec<PathBuf>, plan: Plan, tx: Sender<Msg>, stop: Arc<AtomicBool>, read: Arc<AtomicU64>, ctx: egui::Context) {
    let mut files = Vec::new();
    if let Err(e) = files_in(&dir, if deep { DEEPEST } else { 0 }, &mut files) {
        let _ = tx.send(Msg::Failed(e));
        return;
    }
    let _ = tx.send(Msg::Found(files.len(), files.iter().map(|f| f.1).sum()));
    let mut luts = LutCache::default();
    let mut before = 0;
    for (path, bytes) in files {
        let name = path.strip_prefix(&dir).unwrap_or(&path).to_string_lossy().to_string();
        let (began, result) = if busy.contains(&path) {
            (None, Err(both(|| tr("wird gerade aufgenommen").into())))
        } else {
            match evaluate_file(&path, &plan, &mut luts, &stop, &read) {
                Some(r) => r,
                None => return,
            }
        };
        // also after a file that could not be read
        before += bytes;
        read.store(before, Ordering::Relaxed);
        if stop.load(Ordering::Relaxed) || tx.send(Msg::Row(Row { path, name, began, result })).is_err() {
            return;
        }
        ctx.request_repaint();
    }
}

/// The table as saved, the same in every language.
fn table_csv(rows: &[Row], tools: &[Tool], missing: usize, unit: TempUnit, st: &CsvStyle) -> String {
    lang::neutral(|| {
        let u = unit.label();
        let mut head = vec!["Datei".to_string(), "Beginn".into(), "Bilder".into(), "Dauer [s]".into(), format!("Max [{u}]"), format!("Min [{u}]"), format!("Mittel [{u}]")];
        for t in tools {
            head.extend(["Max", "Mittel", "Min"].map(|m| st.text(&format!("{} {m} [{}]", t.title(), t.unit(unit)))));
        }
        head.extend(["Grenze überschritten", "Emissionsgrad", "Hinweis"].map(String::from));
        let limits = tools.iter().any(|t| t.hi_on || t.lo_on);
        // Excel shows umlauts and °C correctly only with this mark
        let mut out = String::from(if st.german { "\u{feff}" } else { "" });
        let mut line = |cells: Vec<String>| {
            out.push_str(&cells.join(st.sep()));
            out.push('\n');
        };
        let columns = head.len();
        line(head);
        for r in rows {
            let mut c = vec![st.text(&r.name), r.began.map(|t| t.format("%Y-%m-%d %H:%M:%S").to_string()).unwrap_or_default()];
            match &r.result {
                Ok(v) => {
                    c.extend([v.frames.to_string(), st.num(v.secs as f32, 1)]);
                    c.extend([v.max, v.min, v.avg].map(|x| st.num(unit.from_c(x), 2)));
                    for (t, x) in tools.iter().zip(&v.tools) {
                        c.extend(x.map(|x| st.num(t.conv(unit, x), 2)));
                    }
                    c.push(match (limits, v.beyond.is_empty()) {
                        (false, _) => String::new(),
                        (_, true) => "nein".into(),
                        _ => st.text(&v.beyond.join(" / ")),
                    });
                    c.extend([st.num(v.emissivity, 2), st.text(&v.note())]);
                }
                Err(e) => {
                    c.resize(columns - 1, String::new());
                    c.push(st.text(&format!("nicht ausgewertet: {}", e.table)));
                }
            }
            line(c);
        }
        if missing > 0 {
            let mut c = vec![String::new(); columns - 1];
            c.push(st.text(&format!("abgebrochen: {missing} weitere Aufnahmen fehlen")));
            line(c);
        }
        out
    })
}

impl Batch {
    fn missing(&self) -> usize {
        self.files.saturating_sub(self.rows.len())
    }

    /// Texts of the table in the window: heading and width of the columns.
    fn columns(&self, unit: TempUnit) -> Vec<(String, f32)> {
        let u = unit.label();
        let mut c = vec![(tr("Aufnahme|Datei").to_string(), 250.0), (tr("Beginn").into(), 140.0), (tr("Bilder").into(), 60.0), (tr("Dauer").into(), 70.0)];
        c.extend([tr("Max"), tr("Min"), tr("Mittel")].map(|m| (format!("{m} [{u}]"), 80.0)));
        for t in &self.tools {
            c.extend([tr("Max"), tr("Mittel"), tr("Min")].map(|m| (format!("{} {m} [{}]", t.name, t.unit(unit)), 118.0)));
        }
        c.extend([(tr("Grenze überschritten").to_string(), 150.0), (tr("Hinweis").to_string(), 330.0)]);
        c
    }

    fn cells(&self, r: &Row, v: &Summary, unit: TempUnit) -> Vec<String> {
        let num = |v: f32| if v.is_finite() { fmt_num(v, 1) } else { "–".into() };
        let mut c = vec![r.name.clone(), r.began.map(date_time).unwrap_or_default(), v.frames.to_string(), fmt_dur(v.secs.round() as u64)];
        c.extend([v.max, v.min, v.avg].map(|x| num(unit.from_c(x))));
        for (t, x) in self.tools.iter().zip(&v.tools) {
            c.extend(x.map(|x| num(t.conv(unit, x))));
        }
        c.extend([v.beyond.join(", "), v.note()]);
        c
    }

    /// The table; returns the recording whose name was clicked.
    fn table_ui(&self, ui: &mut egui::Ui, unit: TempUnit) -> Option<PathBuf> {
        let columns = self.columns(unit);
        let width: f32 = columns.iter().map(|c| c.1).sum();
        let mut chosen = None;
        egui::ScrollArea::both().id_salt("batch").auto_shrink([false, false]).show_viewport(ui, |ui, view| {
            ui.set_min_size(Vec2::new(width, (self.rows.len() + 1) as f32 * ROW));
            let origin = ui.min_rect().min;
            let p = ui.painter().clone();
            let c = colors();
            let cell = |x: f32, y: f32, w: f32, t: &str, color: Color32| {
                let mut job = egui::text::LayoutJob::simple_singleline(t.to_string(), FontId::proportional(12.5), color);
                job.wrap = egui::text::TextWrapping::truncate_at_width(w - 10.0);
                p.galley(Pos2::new(x + 5.0, y + 3.0), p.layout_job(job), color);
            };
            let first = ((view.min.y / ROW).floor().max(0.0)) as usize;
            let last = (((view.max.y / ROW).ceil()) as usize).min(self.rows.len());
            for (i, r) in self.rows.iter().enumerate().take(last).skip(first) {
                let y = origin.y + (i + 1) as f32 * ROW;
                let line = Rect::from_min_size(Pos2::new(origin.x, y), Vec2::new(width, ROW));
                if i % 2 == 1 {
                    p.rect_filled(line, 0.0, c.card);
                }
                let name = Rect::from_min_size(line.min, Vec2::new(columns[0].1, ROW));
                let resp = ui.interact(name, ui.scope_id().with(("batch", i)), Sense::click());
                // the heading lies above the first row in view
                let covered = y < origin.y + view.min.y + ROW * 0.5;
                if r.result.is_ok() && !covered && resp.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(trf!("{name}\nKlick öffnet die Aufnahme", name = r.name)).clicked() {
                    chosen = Some(r.path.clone());
                }
                let Ok(v) = &r.result else {
                    // the reason right beside the name, not behind the empty columns
                    cell(name.left(), y, name.width(), &r.name, c.strong);
                    cell(name.right(), y, width - name.width(), &r.note(), c.error);
                    continue;
                };
                let mut x = origin.x;
                let bad = columns.len() - 1;
                for (k, (t, (_, w))) in self.cells(r, v, unit).iter().zip(&columns).enumerate() {
                    let color = match k {
                        0 => c.accent,
                        _ if k + 1 == bad || k == bad => c.error,
                        _ => c.strong,
                    };
                    cell(x, y, *w, t, color);
                    x += w;
                }
            }
            // always at the top
            let y = origin.y + view.min.y;
            p.rect_filled(Rect::from_min_size(Pos2::new(origin.x, y), Vec2::new(width.max(view.max.x), ROW)), 0.0, c.panel);
            let mut x = origin.x;
            for (t, w) in &columns {
                cell(x, y, *w, t, c.muted);
                x += w;
            }
        });
        chosen
    }
}

impl ThermoApp {
    pub(super) fn show_batch(&mut self) {
        self.batch.open = true;
        if self.batch.dir.is_empty() {
            self.batch.dir = self.out_dir.display().to_string();
        }
        self.templates = None; // read again
    }

    pub(super) fn start_batch(&mut self) {
        let mut plan = Plan { tools: self.tools.clone(), emission: self.saved_emission(), own_emission: self.batch.own_emission };
        if let Tools::Template(name) = self.batch.from.clone() {
            let Some(mut v) = self.template_values(&name) else {
                return self.alert(trf!("Die Vorlage „{name}“ ist nicht lesbar", name = name));
            };
            read_emission(&mut v, &mut plan.emission);
            plan.tools = saved_tools(&mut v);
            if !v.bad.is_empty() {
                self.alert(trf!("In der Vorlage „{name}“ nicht lesbar: {list}", name = name, list = v.bad.join(", ")));
            }
        }
        let busy = self.open_recordings();
        let b = &mut self.batch;
        let (tx, rx) = channel();
        let run = Run { rx, stop: Arc::new(AtomicBool::new(false)), read: Arc::new(AtomicU64::new(0)) };
        (b.rows, b.tools) = (Vec::new(), plan.tools.clone());
        (b.files, b.bytes, b.stopped, b.failed, b.began) = (0, 0, false, None, Some(Instant::now()));
        let (dir, deep, stop, read, ctx) = (PathBuf::from(b.dir.trim()), b.deep, run.stop.clone(), run.read.clone(), self.egui_ctx.clone());
        match std::thread::Builder::new().name("mehrfach".into()).spawn(move || work(dir, deep, busy, plan, tx, stop, read, ctx)) {
            Ok(_) => b.run = Some(run),
            Err(e) => b.failed = Some(e.to_string()),
        }
    }

    fn stop_batch(&mut self) {
        self.batch_tick();
        if self.batch.run.take().is_some() {
            self.batch.stopped = true;
            self.log(trf!("Auswertung abgebrochen: {done} von {all} Aufnahmen fertig", done = self.batch.rows.len(), all = self.batch.files));
        }
    }

    /// Takes over what is finished, also while the window is closed.
    pub(super) fn batch_tick(&mut self) {
        let b = &mut self.batch;
        let Some(run) = &b.run else { return };
        let done = loop {
            match run.rx.try_recv() {
                Ok(Msg::Found(n, bytes)) => (b.files, b.bytes) = (n, bytes),
                Ok(Msg::Row(r)) => b.rows.push(r),
                Ok(Msg::Failed(e)) => b.failed = Some(e),
                Err(std::sync::mpsc::TryRecvError::Empty) => break false,
                Err(_) => break true,
            }
        };
        if !done {
            return;
        }
        b.run = None;
        if let Some(e) = &b.failed {
            let e = trf!("Ordner „{folder}“: {e}", folder = b.dir.trim(), e = e);
            return self.log(format!("⚠ {e}"));
        }
        let bad = b.rows.iter().filter(|r| r.result.is_err()).count();
        let msg = trf!("{n} Aufnahmen ausgewertet, {bad} davon nicht lesbar", n = b.rows.len(), bad = bad);
        self.log(msg);
    }

    fn save_batch(&mut self) {
        let dir = match self.ensure_out_dir() {
            Ok(d) => d,
            Err(e) => return self.alert(e),
        };
        let st = self.csv_style();
        let path = dir.join(format!("{}.csv", free_base(&dir, &timestamp_name("auswertung"), &[".csv"])));
        let text = table_csv(&self.batch.rows, &self.batch.tools, self.batch.missing(), self.unit, &st);
        match write_whole(&path, text.as_bytes()) {
            Ok(()) => self.log(trf!("Auswertung gespeichert ({n}): {path}", n = lang::rows(self.batch.rows.len()), path = path.display())),
            Err(e) => self.alert(trf!("Auswertung nicht gespeichert: {e}", e = e)),
        }
    }

    pub(super) fn batch_window(&mut self, ctx: &egui::Context) {
        if !self.batch.open {
            return;
        }
        if self.templates.is_none() {
            self.list_templates();
        }
        let templates = self.templates.clone().unwrap_or_default();
        let running = self.batch.run.is_some();
        let (mut open, mut start, mut stop, mut save, mut chosen) = (true, false, false, false, None);
        let room = ctx.content_rect().size();
        egui::Window::new(tr("📊 Viele Aufnahmen auswerten"))
            .open(&mut open)
            .collapsible(false)
            .default_pos([60.0, 60.0])
            .default_size([(room.x - 120.0).min(1080.0), (room.y - 120.0).min(560.0)])
            .min_size([420.0, 320.0])
            .show(ctx, |ui| {
                let b = &mut self.batch;
                ui.add_enabled_ui(!running, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(tr("Ordner"));
                        ui.add(egui::TextEdit::singleline(&mut b.dir).desired_width(340.0));
                        if ui.button(tr("📁 Ändern …")).clicked() {
                            if let Some(d) = rfd::FileDialog::new().set_title(tr("Ordner mit Aufnahmen wählen")).pick_folder() {
                                b.dir = d.display().to_string();
                            }
                        }
                        ui.checkbox(&mut b.deep, tr("mit Unterordnern")).on_hover_text(tr("Auch die Ordner der Intervall-Serien; jedes Foto wird eine Zeile"));
                    });
                    ui.horizontal_wrapped(|ui| {
                        ui.label(tr("Messwerkzeuge"));
                        let now = tr("die jetzigen");
                        let text = match &b.from {
                            Tools::Now => now.to_string(),
                            Tools::Template(n) => n.clone(),
                        };
                        egui::ComboBox::from_id_salt("batch_tools").width(180.0).selected_text(text).show_ui(ui, |ui| {
                            ui.selectable_value(&mut b.from, Tools::Now, now);
                            for n in &templates {
                                ui.selectable_value(&mut b.from, Tools::Template(n.clone()), n);
                            }
                        })
                        .response
                        .on_hover_text(tr("Die jetzigen Messwerkzeuge und Emissionswerte oder die einer Messvorlage"));
                        ui.checkbox(&mut b.own_emission, tr("Emissionswerte jeder Aufnahme verwenden")).on_hover_text(tr("Nimmt die Werte aus der Begleitdatei, wenn es eine gibt. Sonst gelten für alle Aufnahmen dieselben."));
                    });
                });
                ui.horizontal_wrapped(|ui| {
                    if running {
                        stop = ui.button(tr("⏹ Abbrechen")).clicked();
                        let read = b.run.as_ref().map_or(0, |r| r.read.load(Ordering::Relaxed));
                        let part = read as f32 / b.bytes.max(1) as f32;
                        ui.add(egui::ProgressBar::new(part.min(1.0)).desired_width(220.0).text(trf!("{n} von {total}", n = b.rows.len(), total = b.files)));
                    } else {
                        start = ui.add_enabled(!b.dir.trim().is_empty(), egui::Button::new(tr("▶ Auswerten"))).clicked();
                    }
                    save = ui.add_enabled(!running && !b.rows.is_empty(), egui::Button::new(tr("Als CSV speichern"))).on_hover_text(tr("Eine Zeile je Aufnahme, in den Ordner für Aufnahmen")).clicked();
                    let bad = b.rows.iter().filter(|r| r.result.is_err()).count();
                    let state = if let Some(e) = &b.failed {
                        RichText::new(trf!("Der Ordner ist nicht lesbar: {e}", e = e)).color(colors().error)
                    } else if b.stopped {
                        RichText::new(trf!("Abgebrochen: {done} von {all} Aufnahmen fertig", done = b.rows.len(), all = b.files)).color(colors().error)
                    } else if !running && b.began.is_some() && b.files == 0 {
                        RichText::new(tr("In diesem Ordner sind keine Rohdaten (.tcraw).")).color(colors().muted)
                    } else if bad > 0 {
                        RichText::new(trf!("{bad} nicht lesbar", bad = bad)).color(colors().error)
                    } else {
                        RichText::new("")
                    };
                    ui.label(state);
                });
                ui.label(RichText::new(tr("Max und Min sind der höchste und der niedrigste Wert aller Bilder, Mittel ist der Durchschnitt über alle Bilder. Die Alarm-Wartezeit zählt hier nicht.")).small().color(colors().muted));
                ui.separator();
                chosen = b.table_ui(ui, self.unit);
            });
        self.batch.open = open;
        if running {
            ctx.request_repaint_after(Duration::from_millis(200));
        }
        if start {
            self.start_batch();
        }
        if stop {
            self.stop_batch();
        }
        if save {
            self.save_batch();
        }
        if let Some(p) = chosen {
            self.batch.open = false;
            self.open_paths(vec![p]);
        }
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::super::tests::{measuring_app, picture};
    use super::*;

    /// Highest temperature of every recording in the folder of the program.
    pub fn maxima(app: &mut ThermoApp) -> Vec<(PathBuf, f32)> {
        let d = app.out_dir.clone();
        start(app, &d);
        app.batch.rows.iter().map(|r| (r.path.clone(), r.result.as_ref().unwrap().max)).collect()
    }

    fn wait(app: &mut ThermoApp) {
        let t = Instant::now();
        while app.batch.run.is_some() {
            app.batch_tick();
            std::thread::sleep(Duration::from_millis(5));
            assert!(t.elapsed().as_secs() < 60, "wird nicht fertig");
        }
    }

    fn hot(add: u16) -> ThermalFrame {
        let mut f = picture();
        f.raw.iter_mut().for_each(|r| *r += add);
        f
    }

    fn record(p: &std::path::Path, frames: &[ThermalFrame]) {
        let mut w = RawWriter::create(p.to_path_buf(), frames[0].w, frames[0].h, false).unwrap();
        for (i, f) in frames.iter().enumerate() {
            w.push_at(i as f64 * 500.0, f).unwrap();
        }
        w.finish().unwrap();
    }

    fn folder(dir: &std::path::Path) -> PathBuf {
        let d = dir.join("prüfung");
        std::fs::create_dir_all(d.join("serie")).unwrap();
        record(&d.join("a.tcraw"), &[picture(), hot(640), picture()]);
        record(&d.join("serie/c.tcraw"), &[picture()]);
        std::fs::write(d.join("b.TCRAW"), b"TCRAW001 kaputt").unwrap();
        std::fs::write(d.join("text.txt"), b"nichts").unwrap();
        // ends in the middle of its second picture
        record(&d.join("d.tcraw"), &[picture(), picture()]);
        let whole = std::fs::read(d.join("d.tcraw")).unwrap();
        std::fs::write(d.join("d.tcraw"), &whole[..whole.len() - 100]).unwrap();
        d
    }

    fn start(app: &mut ThermoApp, d: &std::path::Path) {
        app.show_batch();
        app.batch.dir = d.display().to_string();
        app.start_batch();
        wait(app);
    }

    /// The numbers are those the window shows when every file is opened by hand.
    #[test]
    fn same_values_as_opened_one_by_one() {
        let (mut app, dir) = measuring_app("mehrfach");
        let d = folder(&dir);
        (app.tools[0].hi_on, app.tools[0].hi) = (true, 60.0);
        app.batch.deep = true;
        start(&mut app, &d);
        let names: Vec<_> = app.batch.rows.iter().map(|r| r.name.replace('\\', "/")).collect();
        assert_eq!(names, ["a.tcraw", "b.TCRAW", "d.tcraw", "serie/c.tcraw"]);
        let rows = app.batch.rows.clone();
        assert_eq!(rows[1].result.as_ref().unwrap_err().table, "Datei zu kurz");
        assert_eq!(rows[2].result.as_ref().unwrap().frames, 1);
        assert!(rows[2].note().contains("unvollständig"));
        assert_eq!(rows[0].result.as_ref().unwrap().beyond, ["Lager"], "nur im mittleren Bild zu heiß");
        assert!(rows[3].result.as_ref().unwrap().beyond.is_empty());

        for r in rows.iter().filter(|r| r.result.is_ok()) {
            app.open_paths(vec![r.path.clone()]);
            let v = r.result.as_ref().unwrap();
            let n = v.frames;
            let mut seen: Vec<[f32; 3]> = Vec::new(); // max, sum of averages, min
            let mut pic = [f32::MIN, 0.0, f32::MAX];
            for i in 0..n {
                app.seek_playback(i);
                app.evaluate(true);
                let take = |s: &mut [f32; 3], max: f32, avg: f32, min: f32| *s = [s[0].max(max), s[1] + avg, s[2].min(min)];
                take(&mut pic, app.stats.max, app.stats.mean, app.stats.min);
                seen.resize(app.tools.len(), [f32::MIN, 0.0, f32::MAX]);
                for (s, t) in seen.iter_mut().zip(&app.tools) {
                    let q = t.reading;
                    take(s, q.max, q.avg, q.min);
                }
            }
            let close = |a: f32, b: f32| assert!((a - b).abs() < 1e-3, "{}: {a} statt {b}", r.name);
            close(v.max, pic[0]);
            close(v.avg, pic[1] / n as f32);
            close(v.min, pic[2]);
            assert_eq!(v.tools.len(), 5);
            for (a, b) in v.tools.iter().zip(&seen) {
                close(a[0], b[0]);
                close(a[1], b[1] / n as f32);
                close(a[2], b[2]);
            }
        }
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn table_names_everything_and_ignores_the_language() {
        let (mut app, dir) = measuring_app("mehrfach_csv");
        let d = folder(&dir);
        app.tools[0].name = "Lager; links".into();
        start(&mut app, &d);
        app.save_batch();
        let file = std::fs::read_dir(&app.out_dir).unwrap().flatten().map(|e| e.path()).find(|p| p.to_string_lossy().contains("auswertung_")).unwrap();
        let text = std::fs::read_to_string(file).unwrap();
        lang::set(lang::Lang::En);
        // evaluated in English on this thread, because tests have a language for each thread
        let plan = Plan { tools: app.tools.clone(), emission: app.emission, own_emission: false };
        for r in &mut app.batch.rows {
            let (began, result) = evaluate_file(&r.path, &plan, &mut LutCache::default(), &AtomicBool::new(false), &AtomicU64::new(0)).unwrap();
            (r.began, r.result) = (began, result);
        }
        assert_eq!(app.batch.rows[1].note(), "file too short");
        let english = table_csv(&app.batch.rows, &app.batch.tools, 0, TempUnit::Celsius, &CsvStyle { german: true });
        lang::set(lang::Lang::De);
        assert_eq!(text, english);
        let lines: Vec<&str> = text.trim_start_matches('\u{feff}').lines().collect();
        assert_eq!(lines.len(), 4, "ohne Unterordner");
        assert!(lines[0].starts_with("Datei;Beginn;Bilder;Dauer [s];Max [°C];Min [°C];Mittel [°C];\"Lager; links Max [°C]\";"), "{}", lines[0]);
        assert!(lines[1].starts_with("a.tcraw;") && lines[1].contains(";3;1,0;") && lines[1].ends_with(";;0,95;"), "{}", lines[1]);
        assert!(lines[2].starts_with("b.TCRAW;") && lines[2].ends_with(";nicht ausgewertet: Datei zu kurz"));
        // every row has the same number of cells
        let cells = |l: &str| l.replace("\"Lager; links", "\"Lager links").matches(';').count();
        assert!(lines.iter().all(|l| cells(l) == cells(lines[0])), "{text}");
        let cut = table_csv(&app.batch.rows, &app.batch.tools, 7, TempUnit::Kelvin, &CsvStyle { german: false });
        assert!(cut.starts_with("Datei,") && cut.contains("Max [K]") && cut.lines().last().unwrap().ends_with("abgebrochen: 7 weitere Aufnahmen fehlen"));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn template_and_emission_of_the_recording() {
        let (mut app, dir) = measuring_app("mehrfach_vorlage");
        let d = folder(&dir);
        app.emission.emissivity = 0.7;
        app.save_template("Prüfung");
        let want = app.tools.len();
        app.tools.truncate(1);
        app.emission.emissivity = 0.9;
        std::fs::write(d.join("a.tcraw.txt"), format!("{}beginn = 2026-01-02T03:04:05+01:00\nemissionsgrad = 0.5\n", Lines::new().text())).unwrap();
        app.batch.from = Tools::Template("Prüfung".into());
        start(&mut app, &d);
        let eps = |app: &ThermoApp, i: usize| app.batch.rows[i].result.as_ref().unwrap().emissivity;
        assert_eq!((app.batch.tools.len(), eps(&app, 0), eps(&app, 2)), (want, 0.7, 0.7));
        assert_eq!(app.batch.rows[0].began.unwrap().to_utc().to_rfc3339(), "2026-01-02T02:04:05+00:00");
        assert!((app.batch.rows[0].result.as_ref().unwrap().tools[3][1]).is_finite(), "Differenz findet ihre Werkzeuge");
        app.batch.own_emission = true;
        app.start_batch();
        wait(&mut app);
        assert_eq!((eps(&app, 0), eps(&app, 2)), (0.5, 0.7));
        assert_eq!((app.tools.len(), app.emission.emissivity), (1, 0.9), "die Messung im Fenster bleibt unberührt");
        app.batch.from = Tools::Template("gibt es nicht".into());
        app.start_batch();
        assert!(app.batch.run.is_none() && app.notice.is_some());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn stopping_keeps_what_is_done() {
        let (mut app, dir) = measuring_app("mehrfach_abbruch");
        let d = dir.join("viele");
        std::fs::create_dir_all(&d).unwrap();
        for i in 0..4 {
            record(&d.join(format!("{i}.tcraw")), &vec![picture(); if i == 0 { 1 } else { 400 }]);
        }
        app.show_batch();
        app.batch.dir = d.display().to_string();
        app.start_batch();
        let t = Instant::now();
        while app.batch.rows.is_empty() && t.elapsed().as_secs() < 30 {
            app.batch_tick();
            std::thread::yield_now();
        }
        let stop = app.batch.run.as_ref().unwrap().stop.clone();
        app.stop_batch();
        assert!(stop.load(Ordering::Relaxed) && app.batch.stopped && app.batch.run.is_none());
        assert!(app.batch.rows.len() < 4 && app.batch.missing() == 4 - app.batch.rows.len());
        let n = app.batch.rows.len();
        std::thread::sleep(Duration::from_millis(100));
        app.batch_tick();
        assert_eq!(app.batch.rows.len(), n);
        // a folder that does not exist, an empty one
        start(&mut app, &dir.join("fehlt"));
        assert!(app.batch.failed.is_some() && app.batch.rows.is_empty());
        std::fs::create_dir_all(dir.join("leer")).unwrap();
        start(&mut app, &dir.join("leer"));
        assert!(app.batch.failed.is_none() && app.batch.files == 0);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_running_recording_is_left_alone() {
        let (mut app, dir) = measuring_app("mehrfach_laufend");
        app.toggle_raw();
        app.incoming(picture());
        let d = app.out_dir.clone();
        start(&mut app, &d);
        assert_eq!(app.batch.rows.len(), 1);
        assert_eq!(app.batch.rows[0].note(), "wird gerade aufgenommen");
        app.stop_raw_recording("");
        app.start_batch();
        wait(&mut app);
        assert!(app.batch.rows[0].result.is_ok());
        let _ = std::fs::remove_dir_all(dir);
    }

    /// The window with a simulated mouse in the smallest size: every button is there, a click
    /// on a name opens the recording.
    #[test]
    fn window_works_in_the_smallest_size() {
        let (mut app, dir) = measuring_app("mehrfach_fenster");
        let d = folder(&dir);
        start(&mut app, &d);
        let ctx = app.egui_ctx.clone();
        let mut time = 0.0;
        let mut draw = |app: &mut ThermoApp, events: Vec<egui::Event>| {
            time += 0.1;
            let input = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(980.0, 600.0))), time: Some(time), events, ..Default::default() };
            let out = ctx.run_ui(input, |_| app.batch_window(&ctx));
            let mut texts = Vec::new();
            fn collect(s: &egui::Shape, clip: Rect, out: &mut Vec<(String, Rect)>) {
                match s {
                    egui::Shape::Text(t) if clip.intersects(t.visual_bounding_rect()) => out.push((t.galley.text().to_string(), t.visual_bounding_rect())),
                    egui::Shape::Vec(v) => v.iter().for_each(|s| collect(s, clip, out)),
                    _ => {}
                }
            }
            out.shapes.iter().for_each(|s| collect(&s.shape, s.clip_rect, &mut texts));
            texts
        };
        for _ in 0..3 {
            draw(&mut app, vec![]);
        }
        let texts = draw(&mut app, vec![]);
        for t in ["Als CSV speichern", "▶ Auswerten", "a.tcraw", "b.TCRAW", "1 nicht lesbar", "Aufnahme", "Datei zu kurz"] {
            let r = texts.iter().find(|x| x.0 == t).unwrap_or_else(|| panic!("{t} fehlt in {texts:?}")).1;
            assert!(r.right() <= 980.0 && r.bottom() <= 600.0, "{t}: {r:?}");
        }
        let at = texts.iter().find(|t| t.0 == "a.tcraw").unwrap().1.center();
        let press = |pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
        for e in [egui::Event::PointerMoved(at), egui::Event::PointerMoved(at), press(true), press(false)] {
            draw(&mut app, vec![e]);
        }
        assert!(matches!(&app.source, Source::Playback(pb) if pb.store.frames() == 3), "Klick öffnet die Aufnahme");
        let _ = std::fs::remove_dir_all(dir);
    }
}

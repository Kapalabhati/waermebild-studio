//! Overview of the raw recordings in the folder for recordings, with a small picture of each.
//!
//! The folder and the pictures are read in the background, pictures only for the rows in view.

use super::*;
use crate::record::io_text;
use std::collections::HashMap;
use std::sync::mpsc::{channel, Receiver, Sender};

/// Pictures kept at a time.
const MAX_SEEN: usize = 200;
const PIC: Vec2 = Vec2::new(104.0, 78.0);
const ROW: f32 = 86.0;

/// A recording or photo, or a folder with the pictures of a series.
#[derive(Clone, Debug, PartialEq)]
struct Entry {
    path: PathBuf,
    name: String,
    /// raw files in the folder; 0 = a single file
    series: usize,
    bytes: u64,
    saved: std::time::SystemTime,
}

/// What a look into the recording shows.
struct Look {
    pic: egui::ColorImage,
    frames: usize,
    secs: f64,
    began: Option<chrono::DateTime<chrono::Local>>,
    max: f32,
    min: f32,
    alarms: usize,
}

struct Seen {
    /// or why it is not readable
    look: Result<(Look, TextureHandle), String>,
    /// calculated with these values, if there are none beside the recording
    emission: EmissionSettings,
    used: u64,
}

impl Look {
    /// Length, temperatures and alarms. Made anew each time: the unit can change.
    fn text(&self, unit: TempUnit) -> String {
        let mut t = vec![lang::pictures(self.frames)];
        if self.secs >= 1.0 {
            t.push(fmt_dur(self.secs.round() as u64));
        }
        t.push(trf!("{min} bis {max}", min = fmt_t(self.min, unit), max = fmt_t(self.max, unit)));
        if self.alarms > 0 {
            t.push(trf!("⚠ Alarme: {n}", n = self.alarms));
        }
        t.join("  ·  ")
    }
}

enum Job {
    List(PathBuf),
    /// the rows in view; replaces what was wanted before
    Look(Vec<Entry>, EmissionSettings),
}

enum Found {
    List(Result<Vec<Entry>, String>),
    Look(PathBuf, EmissionSettings, Result<Look, String>),
}

struct Reader {
    jobs: Sender<Job>,
    found: Receiver<Found>,
}

#[derive(Default)]
pub struct Gallery {
    pub open: bool,
    filter: String,
    reader: Option<Reader>,
    /// `None`: still being read
    list: Option<Result<Vec<Entry>, String>>,
    dir: PathBuf,
    seen: HashMap<PathBuf, Seen>,
    wanted: (Vec<PathBuf>, EmissionSettings),
    clock: u64,
}

fn is_raw(p: &std::path::Path) -> bool {
    p.extension().is_some_and(|x| x.eq_ignore_ascii_case("tcraw"))
}

/// Raw files directly in `dir`, sorted by name, with size and date.
fn raw_files(dir: &std::path::Path) -> std::io::Result<Vec<(PathBuf, std::fs::Metadata)>> {
    let mut v: Vec<_> = std::fs::read_dir(dir)?.flatten().filter(|e| is_raw(&e.path())).filter_map(|e| Some((e.path(), e.metadata().ok().filter(|m| m.is_file())?))).collect();
    v.sort_by(|a, b| a.0.cmp(&b.0));
    Ok(v)
}

/// Newest first.
fn list(dir: &std::path::Path) -> Result<Vec<Entry>, String> {
    let old = std::time::SystemTime::UNIX_EPOCH;
    let name = |p: &std::path::Path| p.file_name().unwrap_or_default().to_string_lossy().to_string();
    let mut out: Vec<Entry> = raw_files(dir)
        .map_err(io_text)?
        .into_iter()
        .map(|(path, m)| Entry { name: name(&path), path, series: 0, bytes: m.len(), saved: m.modified().unwrap_or(old) })
        .collect();
    for d in std::fs::read_dir(dir).map_err(io_text)?.flatten().map(|e| e.path()).filter(|p| p.is_dir()) {
        // a folder that must not be read is simply not a series
        let files = raw_files(&d).unwrap_or_default();
        let Some(saved) = files.iter().map(|f| f.1.modified().unwrap_or(old)).max() else { continue };
        out.push(Entry { name: name(&d), path: d, series: files.len(), bytes: files.iter().map(|f| f.1.len()).sum(), saved });
    }
    out.sort_by(|a, b| b.saved.cmp(&a.saved).then_with(|| b.name.cmp(&a.name)));
    Ok(out)
}

/// Picture from the middle of a recording, first picture of a series that can be read.
fn look(e: &Entry, now: &EmissionSettings, colors: &[Color32]) -> Result<Look, String> {
    let (file, mut r) = if e.series > 0 {
        let mut first = Err(tr("keine Bilder in der Datei").to_string());
        for (p, _) in raw_files(&e.path).map_err(io_text)? {
            first = RawReader::open(&p).map(|r| (p, r));
            if first.is_ok() {
                break;
            }
        }
        first?
    } else {
        (e.path.clone(), RawReader::open(&e.path)?)
    };
    let (_, f) = r.read(r.frames / 2)?;
    let mut emission = *now;
    let (mut began, mut alarms) = (None, 0);
    if let Some(mut v) = session::read_values(&session::sidecar(&file)) {
        read_emission(&mut v, &mut emission);
        read_cal(&mut v, &mut emission);
        began = session::began(&v);
        alarms = v.all("alarm").len();
    }
    let lut = TempLut::build(&emission);
    let temps: Vec<f32> = f.raw.iter().map(|r| lut.c(*r)).collect();
    let s = frame_stats(&temps, f.w, f.h);
    // no larger than on the screen
    let step = (f.w as f32 / (PIC.x * 1.5)).max(f.h as f32 / (PIC.y * 1.5)).ceil().max(1.0) as usize;
    let (w, h) = (f.w.div_ceil(step), f.h.div_ceil(step));
    let span = (s.max - s.min).max(2.0);
    let px = (0..w * h).map(|i| colors[(((temps[i / w * step * f.w + i % w * step] - s.min) / span * 255.0).clamp(0.0, 255.0)) as usize]).collect();
    let single = e.series == 0;
    Ok(Look { pic: egui::ColorImage::new([w, h], px), frames: if single { r.frames } else { e.series }, secs: if single { r.duration_ms / 1000.0 } else { 0.0 }, began, max: s.max, min: s.min, alarms })
}

impl Reader {
    fn start(ctx: egui::Context) -> Option<Self> {
        let (jobs, todo) = channel::<Job>();
        let (tell, found) = channel();
        let run = move || {
            let colors = Palette::Iron.lut();
            let mut rows: VecDeque<Entry> = VecDeque::new();
            let mut emission = EmissionSettings::default();
            loop {
                // waits only when there is nothing to do
                let job = if rows.is_empty() { todo.recv().map_err(|_| std::sync::mpsc::TryRecvError::Disconnected) } else { todo.try_recv() };
                let answer = match job {
                    Ok(Job::List(dir)) => {
                        rows.clear();
                        Found::List(list(&dir))
                    }
                    Ok(Job::Look(r, e)) => {
                        (rows, emission) = (r.into(), e);
                        continue;
                    }
                    Err(std::sync::mpsc::TryRecvError::Disconnected) => return,
                    Err(_) => {
                        let Some(e) = rows.pop_front() else { continue };
                        let l = look(&e, &emission, &colors);
                        Found::Look(e.path, emission, l)
                    }
                };
                if tell.send(answer).is_err() {
                    return;
                }
                ctx.request_repaint();
            }
        };
        std::thread::Builder::new().name("uebersicht".into()).spawn(run).ok()?;
        Some(Self { jobs, found })
    }
}

impl Gallery {
    /// Reads the folder again, and every picture.
    fn read(&mut self, ctx: &egui::Context, dir: &std::path::Path) {
        // a new reader: answers for the old folder go nowhere
        self.reader = Reader::start(ctx.clone());
        self.dir = dir.to_path_buf();
        self.list = None;
        self.seen.clear();
        self.wanted.0.clear();
        if self.reader.as_ref().is_none_or(|r| r.jobs.send(Job::List(self.dir.clone())).is_err()) {
            self.list = Some(Err(tr("Ordner lässt sich gerade nicht lesen").into()));
        }
    }

    fn collect(&mut self, ctx: &egui::Context) {
        let Some(r) = &self.reader else { return };
        while let Ok(f) = r.found.try_recv() {
            match f {
                Found::List(l) => self.list = Some(l),
                Found::Look(path, emission, l) => {
                    let look = l.map(|l| {
                        let tex = ctx.load_texture("uebersicht", l.pic.clone(), egui::TextureOptions::LINEAR);
                        (l, tex)
                    });
                    self.seen.insert(path, Seen { look, emission, used: self.clock });
                }
            }
        }
        // the ones not looked at for the longest time go first
        while self.seen.len() > MAX_SEEN {
            let Some(p) = self.seen.iter().min_by_key(|s| s.1.used).map(|s| s.0.clone()) else { break };
            self.seen.remove(&p);
        }
    }

    /// Asks for the pictures of the rows in view that are still missing or were calculated with
    /// other emission values.
    fn want(&mut self, rows: Vec<Entry>, emission: EmissionSettings) {
        let missing: Vec<Entry> = rows.into_iter().filter(|e| self.seen.get(&e.path).is_none_or(|s| s.emission != emission)).collect();
        let wanted = (missing.iter().map(|e| e.path.clone()).collect(), emission);
        if wanted != self.wanted {
            self.wanted = wanted;
            if let Some(r) = &self.reader {
                let _ = r.jobs.send(Job::Look(missing, emission));
            }
        }
    }

    /// One row; `true`: open it.
    fn row(ui: &mut egui::Ui, e: &Entry, seen: Option<&Seen>, unit: TempUnit, busy: bool) -> bool {
        let c = colors();
        let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), ROW - 6.0), Sense::hover());
        let button = Rect::from_min_size(Pos2::new(r.right() - 88.0, r.center().y - 14.0), Vec2::new(80.0, 28.0));
        ui.painter().rect_filled(r, 6.0, c.card);
        let pic = Rect::from_center_size(r.left_center() + Vec2::new(PIC.x * 0.5 + 4.0, 0.0), PIC);
        ui.painter().rect_filled(pic, 3.0, Color32::BLACK);
        if let Some((l, tex)) = seen.and_then(|s| s.look.as_ref().ok()) {
            let size = Vec2::new(l.pic.size[0] as f32, l.pic.size[1] as f32);
            let size = size * (pic.width() / size.x).min(pic.height() / size.y);
            ui.painter().image(tex.id(), Rect::from_center_size(pic.center(), size), Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), Color32::WHITE);
        }
        let began = seen.and_then(|s| s.look.as_ref().ok()).and_then(|l| l.0.began).unwrap_or_else(|| e.saved.into());
        let mut line2 = format!("{}  ·  {}", date_time(began), fmt_bytes(e.bytes));
        if e.series > 0 {
            line2 = format!("{}  ·  {line2}", tr("Intervall-Serie"));
        }
        let (line3, color) = match seen.map(|s| &s.look) {
            _ if busy => (tr("wird gerade aufgenommen").to_string(), REC),
            Some(Err(e)) => (e.clone(), c.error),
            Some(Ok((l, _))) => (l.text(unit), c.muted),
            None => ("…".to_string(), c.muted),
        };
        let text = Rect::from_min_max(Pos2::new(pic.right() + 10.0, r.top()), Pos2::new(button.left() - 8.0, r.bottom()));
        for (y, t, size, color) in [(8.0, e.name.as_str(), 14.0, c.strong), (31.0, line2.as_str(), 12.0, c.muted), (52.0, line3.as_str(), 12.0, color)] {
            let mut job = egui::text::LayoutJob::simple_singleline(t.to_string(), FontId::proportional(size), color);
            job.wrap = egui::text::TextWrapping::truncate_at_width(text.width());
            let g = ui.painter().layout_job(job);
            ui.painter().galley(text.min + Vec2::new(0.0, y), g, color);
        }
        ui.interact(text, ui.scope_id().with(&e.path), Sense::hover()).on_hover_text(format!("{}\n{line3}", e.name));
        let bad = seen.is_some_and(|s| s.look.is_err());
        ui.add_enabled_ui(!busy && !bad, |ui| ui.put(button, egui::Button::new(tr("Öffnen")))).inner.clicked()
    }
}

impl ThermoApp {
    pub(super) fn show_gallery(&mut self) {
        self.gallery.open = true;
        // always as the folder is now
        let ctx = self.egui_ctx.clone();
        self.gallery.read(&ctx, &self.out_dir);
    }

    pub(super) fn gallery_window(&mut self, ctx: &egui::Context) {
        if !self.gallery.open {
            // the background thread ends with its channel
            self.gallery.reader = None;
            self.gallery.seen.clear();
            return;
        }
        if self.gallery.dir != self.out_dir {
            self.gallery.read(ctx, &self.out_dir);
        }
        self.gallery.clock += 1;
        self.gallery.collect(ctx);
        let (busy, now) = (self.open_recordings(), self.saved_emission());
        let (mut open, mut again, mut chosen) = (true, false, None);
        let most = (ctx.content_rect().height() - 220.0).max(180.0);
        egui::Window::new(tr("🗂 Übersicht der Aufnahmen")).open(&mut open).collapsible(false).default_pos([230.0, 60.0]).default_size([660.0, 500.0]).show(ctx, |ui| {
            let g = &mut self.gallery;
            ui.horizontal(|ui| {
                ui.add(egui::TextEdit::singleline(&mut g.filter).hint_text(tr("Name enthält …")).desired_width(200.0));
                again = ui.button(tr("🔄 Neu einlesen")).clicked();
                if ui.button(tr("Im Explorer öffnen")).clicked() {
                    open_folder(&g.dir);
                }
            });
            let f = g.filter.trim().to_lowercase();
            let rows: Vec<Entry> = match &g.list {
                Some(Ok(l)) => l.iter().filter(|e| f.is_empty() || e.name.to_lowercase().contains(&f)).cloned().collect(),
                _ => Vec::new(),
            };
            let state = match &g.list {
                None => tr("Der Ordner wird gelesen …").to_string(),
                Some(Err(e)) => format!("{}: {e}", g.dir.display()),
                Some(Ok(l)) if l.is_empty() => tr("In diesem Ordner sind noch keine Rohdaten. Fotos und Rohdaten-Aufnahmen erscheinen hier.").to_string(),
                Some(Ok(l)) => trf!("{shown} von {all} Aufnahmen, die neuesten zuerst", shown = rows.len(), all = l.len()),
            };
            ui.label(RichText::new(state).small().color(colors().muted));
            let mut view = Vec::new();
            egui::ScrollArea::vertical().max_height(most).auto_shrink([false, false]).show_rows(ui, ROW - ui.spacing().item_spacing.y, rows.len(), |ui, range| {
                for e in &rows[range] {
                    if let Some(s) = g.seen.get_mut(&e.path) {
                        s.used = g.clock;
                    }
                    let recording = busy.iter().any(|b| b.starts_with(&e.path));
                    if Gallery::row(ui, e, g.seen.get(&e.path), self.unit, recording) {
                        chosen = Some(e.path.clone());
                    }
                    if !recording {
                        view.push(e.clone());
                    }
                }
            });
            g.want(view, now);
        });
        self.gallery.open = open;
        if again {
            self.gallery.read(ctx, &self.out_dir);
        }
        if let Some(p) = chosen {
            self.gallery.open = false;
            self.open_paths(vec![p]);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{picture, test_app};
    use super::*;

    fn record(p: &std::path::Path, n: usize) {
        let mut w = RawWriter::create(p.to_path_buf(), 256, 192, false).unwrap();
        for i in 0..n {
            w.push_at(i as f64 * 1000.0, &picture()).unwrap();
        }
        w.finish().unwrap();
    }

    fn dated(p: &std::path::Path, secs: u64) {
        let t = std::time::SystemTime::UNIX_EPOCH + Duration::from_secs(1_700_000_000 + secs);
        std::fs::File::options().write(true).open(p).unwrap().set_modified(t).unwrap();
    }

    fn folder(dir: &std::path::Path) -> PathBuf {
        let d = dir.join("aufnahmen");
        std::fs::create_dir_all(d.join("intervall_1")).unwrap();
        std::fs::create_dir_all(d.join("leer")).unwrap();
        record(&d.join("alt.tcraw"), 5);
        dated(&d.join("alt.tcraw"), 10);
        for i in 0..3 {
            record(&d.join(format!("intervall_1/{i}.tcraw")), 1);
            dated(&d.join(format!("intervall_1/{i}.tcraw")), 20 + i);
        }
        std::fs::write(d.join("kaputt.TCRAW"), b"TCRAW001 abgeschnitten").unwrap();
        dated(&d.join("kaputt.TCRAW"), 30);
        std::fs::write(d.join("foto.png"), b"x").unwrap();
        d
    }

    #[test]
    fn folder_is_listed_newest_first() {
        let (app, _cmds, dir) = test_app("uebersicht_liste");
        let d = folder(&dir);
        let l = list(&d).unwrap();
        assert_eq!(l.iter().map(|e| (e.name.as_str(), e.series)).collect::<Vec<_>>(), [("kaputt.TCRAW", 0), ("intervall_1", 3), ("alt.tcraw", 0)]);
        assert_eq!(l[1].bytes, 3 * (24 + 8 + 256 * 192 * 2), "Summe der Serie");
        let colors = app.pal_lut.clone();
        assert!(look(&l[0], &app.emission, &colors).is_err());
        assert_eq!(look(&l[1], &app.emission, &colors).unwrap().frames, 3);
        // the emission values beside the recording count, not those of today
        let a = look(&l[2], &app.emission, &colors).unwrap();
        assert_eq!((a.frames, a.secs, a.alarms, a.began), (5, 4.0, 0, None));
        std::fs::write(d.join("alt.tcraw.txt"), format!("{}beginn = 2026-01-02T03:04:05+01:00\nemissionsgrad = 0.5\nalarm = 10 P1\n", Lines::new().text())).unwrap();
        let b = look(&l[2], &app.emission, &colors).unwrap();
        assert!(b.max > a.max + 5.0 && b.alarms == 1 && b.began.is_some());
        assert_eq!((b.pic.size[0] * 192, b.pic.pixels.len()), (b.pic.size[1] * 256, b.pic.size[0] * b.pic.size[1]));
        assert!(b.pic.size[0] < 256);
        assert!(list(&dir.join("fehlt")).is_err());
        let _ = std::fs::remove_dir_all(dir);
    }

    /// The window with a simulated mouse: pictures arrive, the button opens.
    #[test]
    fn window_shows_and_opens_recordings() {
        let (mut app, _cmds, dir) = test_app("uebersicht_fenster");
        app.out_dir = folder(&dir);
        app.show_gallery();
        let ctx = app.egui_ctx.clone();
        let mut time = 0.0;
        let mut draw = |app: &mut ThermoApp, events: Vec<egui::Event>| {
            time += 0.1;
            let input = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(980.0, 600.0))), time: Some(time), events, ..Default::default() };
            let out = ctx.run_ui(input, |_| app.gallery_window(&ctx));
            let mut texts = Vec::new();
            fn collect(s: &egui::Shape, out: &mut Vec<(String, Rect)>) {
                match s {
                    egui::Shape::Text(t) => out.push((t.galley.text().to_string(), t.visual_bounding_rect())),
                    egui::Shape::Vec(v) => v.iter().for_each(|s| collect(s, out)),
                    _ => {}
                }
            }
            out.shapes.iter().for_each(|s| collect(&s.shape, &mut texts));
            texts
        };
        let start = Instant::now();
        while app.gallery.seen.len() < 3 {
            draw(&mut app, vec![]);
            std::thread::sleep(Duration::from_millis(10));
            assert!(start.elapsed().as_secs() < 30, "keine Vorschaubilder");
        }
        let texts = draw(&mut app, vec![]);
        for t in ["3 von 3 Aufnahmen, die neuesten zuerst", "alt.tcraw", "intervall_1", "Datei zu kurz"] {
            assert!(texts.iter().any(|x| x.0 == t), "{t} fehlt in {texts:?}");
        }
        // another unit or emissivity while the window is open: the values follow
        let line = |texts: &[(String, Rect)]| texts.iter().find(|t| t.0.contains(" bis ") && t.0.starts_with("5 ")).unwrap().0.clone();
        let before = line(&texts);
        app.unit = TempUnit::Fahrenheit;
        let fahrenheit = line(&draw(&mut app, vec![]));
        assert!(before.contains("°C") && fahrenheit.contains("°F") && !fahrenheit.contains("°C"), "{fahrenheit}");
        app.unit = TempUnit::Celsius;
        app.emission.emissivity = 0.5;
        let start = Instant::now();
        while line(&draw(&mut app, vec![])) == before {
            std::thread::sleep(Duration::from_millis(10));
            assert!(start.elapsed().as_secs() < 30, "noch die alten Werte: {before}");
        }
        app.gallery.filter = "ALT".into();
        draw(&mut app, vec![]);
        let texts = draw(&mut app, vec![]);
        assert!(!texts.iter().any(|t| t.0 == "intervall_1"));
        let at = texts.iter().find(|t| t.0 == "Öffnen").unwrap().1.center();
        let press = |pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
        for e in [egui::Event::PointerMoved(at), egui::Event::PointerMoved(at), press(true), press(false)] {
            draw(&mut app, vec![e]);
        }
        assert!(!app.gallery.open);
        let Source::Playback(pb) = &app.source else { panic!("nicht geöffnet") };
        assert_eq!(pb.store.frames(), 5);
        draw(&mut app, vec![]);
        assert!(app.gallery.reader.is_none() && app.gallery.seen.is_empty(), "geschlossen braucht sie nichts");
        // a folder of its own opens as a series
        app.open_paths(vec![app.out_dir.join("intervall_1")]);
        assert!(matches!(&app.source, Source::Playback(pb) if pb.store.frames() == 3));
        // missing folder: a text, no crash
        app.out_dir = dir.join("fehlt");
        app.show_gallery();
        let start = Instant::now();
        while app.gallery.list.is_none() && start.elapsed().as_secs() < 30 {
            draw(&mut app, vec![]);
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(matches!(app.gallery.list, Some(Err(_))));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn old_pictures_are_given_up() {
        let (app, _cmds, dir) = test_app("uebersicht_viele");
        let mut g = Gallery::default();
        g.reader = Reader::start(app.egui_ctx.clone());
        for i in 0..MAX_SEEN as u64 + 50 {
            g.seen.insert(PathBuf::from(format!("{i}")), Seen { look: Err(String::new()), emission: EmissionSettings::default(), used: i });
        }
        g.collect(&app.egui_ctx);
        assert!(g.seen.len() == MAX_SEEN && !g.seen.contains_key(std::path::Path::new("49")) && g.seen.contains_key(std::path::Path::new("50")));
        let _ = std::fs::remove_dir_all(dir);
    }
}

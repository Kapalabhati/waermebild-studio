//! Raw recording of an alarm, with the seconds before it.
//!
//! The last pictures are always kept in memory. When an alarm begins, they are the beginning
//! of a recording of its own, which goes on until some time after the last alarm.

use super::*;

/// Longest time kept in memory before an alarm, in s.
const MAX_BEFORE: f32 = 60.0;
/// Never more memory than this, whatever the size and speed of the pictures.
const MAX_BYTES: usize = 160_000_000;
/// Pictures written with each one that arrives: the time before the alarm reaches the drive
/// within about two seconds and the window does not stop meanwhile.
const AT_ONCE: usize = 20;
const MAX_NOTES: usize = 100;

type Kept = (Instant, Arc<ThermalFrame>);

struct Running {
    out: RawWriter,
    /// time of the first picture
    zero: Instant,
    /// not yet written, oldest first
    queue: VecDeque<Kept>,
    began: Instant,
    /// ends then, unless an alarm still lasts
    until: Instant,
    /// emission values and tools as they were at the alarm
    values: String,
    /// alarms in this recording: ms since the first picture, text
    notes: Vec<(u64, String)>,
}

impl Running {
    fn write(&mut self, most: usize) -> Result<(), String> {
        for _ in 0..most {
            let Some((t, f)) = self.queue.pop_front() else { break };
            self.out.push_at((t - self.zero).as_secs_f64() * 1000.0, &f)?;
        }
        Ok(())
    }

    /// Text beside the recording.
    fn sidecar(&self) -> String {
        let notes = self.notes.iter().map(|(ms, text)| format!("alarm = {ms} {}\n", text.replace(['\r', '\n'], " ")));
        self.values.clone() + &notes.collect::<String>()
    }
}

pub struct EventRec {
    pub on: bool,
    /// time before and after an alarm, in s
    pub before: f32,
    pub after: f32,
    /// longest recording, in min
    pub most_min: f32,
    kept: VecDeque<Kept>,
    bytes: usize,
    run: Option<Running>,
}

impl Default for EventRec {
    fn default() -> Self {
        Self { on: false, before: 30.0, after: 10.0, most_min: 10.0, kept: VecDeque::new(), bytes: 0, run: None }
    }
}

fn size_of(f: &ThermalFrame) -> usize {
    f.raw.len() * 2
}

impl EventRec {
    fn forget(&mut self) {
        self.kept.clear();
        self.bytes = 0;
    }

    /// Drops what is older than wanted or does not fit into the memory allowed.
    fn trim(&mut self, now: Instant, limit: usize) {
        // the newest one always stays
        while self.kept.len() > 1 {
            let (t, f) = &self.kept[0];
            if (now - *t).as_secs_f32() <= self.before && self.bytes <= limit {
                break;
            }
            self.bytes -= size_of(f);
            self.kept.pop_front();
        }
    }

    pub fn active(&self) -> bool {
        self.run.is_some()
    }

    pub fn path(&self) -> Option<PathBuf> {
        self.run.as_ref().map(|r| r.out.path.clone())
    }

    /// Pictures recorded, including those not yet written.
    pub fn frames(&self) -> Option<u64> {
        self.run.as_ref().map(|r| r.out.frames + r.queue.len() as u64)
    }

    /// Seconds and bytes in memory.
    fn held(&self) -> (f32, usize) {
        let secs = self.kept.front().zip(self.kept.back()).map_or(0.0, |(a, b)| (b.0 - a.0).as_secs_f32());
        (secs, self.bytes)
    }

    pub fn put(&self, l: &mut Lines) {
        l.put("alarm_rohdaten", yes_no(self.on));
        l.put("alarm_vorlauf", self.before);
        l.put("alarm_nachlauf", self.after);
        l.put("alarm_hoechstens", self.most_min);
    }

    pub fn read(&mut self, v: &mut Values) {
        v.flag("alarm_rohdaten", &mut self.on);
        v.num("alarm_vorlauf", &mut self.before, 0.0, MAX_BEFORE);
        v.num("alarm_nachlauf", &mut self.after, 1.0, 600.0);
        v.num("alarm_hoechstens", &mut self.most_min, 1.0, 240.0);
    }
}

impl ThermoApp {
    /// Every live picture, before the noise filter – the same values as in a raw recording.
    pub(super) fn event_frame(&mut self, f: &ThermalFrame, now: Instant) {
        if self.event.kept.back().is_some_and(|k| (k.1.w, k.1.h) != (f.w, f.h)) {
            self.stop_event(tr("beendet (Bildgröße geändert)"));
            self.event.forget();
        }
        if !self.event.on && !self.event.active() {
            if !self.event.kept.is_empty() {
                self.event.forget();
            }
            return;
        }
        let ev = &mut self.event;
        let pic = (now, Arc::new(f.clone()));
        if let Some(r) = &mut ev.run {
            r.queue.push_back(pic.clone());
        }
        ev.bytes += size_of(f);
        ev.kept.push_back(pic);
        ev.trim(now, MAX_BYTES);
        let failed = ev.run.as_mut().and_then(|r| r.write(AT_ONCE).err());
        if let Some(e) = failed {
            self.event_failed(e);
        }
    }

    fn event_failed(&mut self, e: String) {
        let Some(r) = self.event.run.take() else { return };
        let kept = trf!("{frames} in {path}", frames = lang::pictures(r.out.frames), path = r.out.path.display());
        self.alert(trf!("Alarm-Aufzeichnung abgebrochen: {e} – gespeichert sind {kept}", e = e, kept = kept));
    }

    /// New alarms began. Returns the file name of the recording they are in.
    pub(super) fn event_alarm(&mut self, names: &[String], now: Instant) -> Option<String> {
        if !self.event.on {
            return None;
        }
        if !self.event.active() {
            self.event.trim(now, MAX_BYTES);
            let first = self.event.kept.front()?.clone();
            let made = self.recording_dir().and_then(|dir| {
                let base = free_base(&dir, &timestamp_name("alarm"), &[".tcraw", ".tcraw.txt", ".png"]);
                RawWriter::create(dir.join(format!("{base}.tcraw")), first.1.w, first.1.h, self.raw_pack)
            });
            let out = match made {
                Ok(out) => out,
                Err(e) => {
                    self.alert(trf!("Alarm-Aufzeichnung nicht möglich: {e}", e = e));
                    return None;
                }
            };
            // not counted from `now`: after a busy moment the picture of the alarm is an older one
            let started = clock_at(first.0);
            let secs = (now - first.0).as_secs_f32();
            self.log(trf!("Alarm-Aufzeichnung gestartet, mit {secs} s Vorlauf: {path}", secs = fmt_num(secs, 0), path = out.path.display()));
            let values = self.measurement_file(Some(started));
            let queue = self.event.kept.clone();
            self.event.run = Some(Running { out, zero: first.0, queue, began: now, until: now, values, notes: Vec::new() });
        }
        let after = Duration::from_secs_f32(self.event.after);
        let r = self.event.run.as_mut()?;
        r.until = now + after;
        let ms = (now - r.zero).as_millis() as u64;
        r.notes.extend(names.iter().map(|n| (ms, n.clone())));
        r.notes.truncate(MAX_NOTES);
        let file = r.out.path.file_name().unwrap_or_default().to_string_lossy().to_string();
        self.event_sidecar();
        Some(file)
    }

    fn event_sidecar(&mut self) {
        let Some(r) = &self.event.run else { return };
        if let Err(e) = write_whole(&session::sidecar(&r.out.path), r.sidecar().as_bytes()) {
            self.alert(trf!("Emissionswerte und Messwerkzeuge zur Aufnahme nicht gespeichert: {e}", e = e));
        }
    }

    /// Ends the recording when it is time. `alarm`: a live picture with an alarm was just measured.
    pub(super) fn event_tick(&mut self, now: Instant, alarm: bool) {
        let after = Duration::from_secs_f32(self.event.after);
        let most = Duration::from_secs_f32(self.event.most_min * 60.0);
        let Some(r) = &mut self.event.run else { return };
        if alarm {
            r.until = now + after;
        }
        if now - r.began >= most {
            self.stop_event(tr("nach der eingestellten Höchstdauer beendet"));
        } else if now >= r.until {
            self.stop_event(tr("beendet"));
        }
    }

    pub(super) fn stop_event(&mut self, why: &str) {
        let Some(r) = &mut self.event.run else { return };
        if let Err(e) = r.write(usize::MAX) {
            return self.event_failed(e);
        }
        let Some(r) = self.event.run.take() else { return };
        let msg = trf!("Alarm-Aufzeichnung {why}: {frames}, {path}", why = why, frames = lang::pictures(r.out.frames), path = r.out.path.display());
        match r.out.finish() {
            Ok(()) => self.log(msg),
            Err(e) => self.alert(trf!("{msg} – die letzten Bilder fehlen: {e}", msg = msg, e = e)),
        }
    }

    /// Marks the alarms of an opened recording in its curve.
    pub(super) fn mark_noted_alarms(&mut self, raw: &std::path::Path) {
        let end = self.history.times.last().copied().unwrap_or(0.0);
        for (t, text) in session::read_values(&session::sidecar(raw)).iter().flat_map(noted_alarms).filter(|n| n.0 <= end) {
            self.history.mark(t, &text);
        }
    }

    /// The source ends: nothing of it may get into the next recording.
    pub(super) fn end_event(&mut self) {
        self.stop_event(tr("beendet"));
        self.event.forget();
    }

    /// Highest memory needed with the time chosen, at 25 pictures per second.
    fn event_need(&self) -> usize {
        let (w, h) = self.frame_size();
        ((self.event.before as f64 * 25.0) as usize * w * h * 2).min(MAX_BYTES)
    }

    pub(super) fn event_ui(&mut self, ui: &mut egui::Ui) {
        ui.checkbox(&mut self.event.on, tr("Rohdaten mit Vorlauf")).on_hover_text(tr("Zeichnet jeden Alarm als eigene Datei auf, auch die Sekunden davor. Alarme kurz nacheinander kommen in dieselbe Datei."));
        if !self.event.on {
            return;
        }
        let secs = |v, range| egui::DragValue::new(v).speed(0.5).range(range).suffix(" s").custom_formatter(|n, _| fmt_num(n as f32, 0)).custom_parser(|s| parse_number(s.trim().trim_end_matches('s')));
        ui.horizontal_wrapped(|ui| {
            ui.label(tr("Vorlauf"));
            ui.add(secs(&mut self.event.before, 0.0..=MAX_BEFORE)).on_hover_text(tr("So viele Sekunden vor dem Alarm sind mit in der Datei. Eine Wartezeit am Werkzeug zählt nicht dazu."));
            ui.label(tr("Nachlauf"));
            ui.add(secs(&mut self.event.after, 1.0..=600.0));
            ui.label(tr("höchstens"));
            ui.add(egui::DragValue::new(&mut self.event.most_min).speed(0.2).range(1.0..=240.0).suffix(" min").custom_formatter(|n, _| fmt_num(n as f32, 0)).custom_parser(|s| parse_number(s.trim().trim_end_matches("min"))))
                .on_hover_text(tr("Dauert ein Alarm länger, endet die Datei hier. Der nächste neue Alarm beginnt wieder eine."));
        });
        let (held, bytes) = self.event.held();
        let live = matches!(self.source, Source::Camera(_) | Source::Demo(_));
        let t = if live {
            trf!("Im Arbeitsspeicher: {held} s, {bytes} (höchstens etwa {most})", held = fmt_num(held, 0), bytes = fmt_bytes(bytes as u64), most = fmt_bytes(self.event_need() as u64))
        } else {
            tr("Aufgezeichnet wird nur vom Live-Bild, nicht aus geöffneten Aufnahmen.").to_string()
        };
        ui.label(RichText::new(t).small().color(colors().muted));
    }
}

/// Alarms noted beside a recording: seconds from its beginning, text.
fn noted_alarms(v: &Values) -> Vec<(f64, String)> {
    let one = |l: String| {
        let (ms, text) = l.split_once(' ')?;
        let ms: u64 = ms.parse().ok().filter(|ms| *ms < 1_000_000_000)?;
        Some((ms as f64 / 1000.0, text.chars().take(80).collect()))
    };
    v.all("alarm").into_iter().take(MAX_NOTES).filter_map(one).collect()
}

#[cfg(test)]
mod tests {
    use super::super::tests::{picture, start_app, test_app};
    use super::*;

    fn event_app(name: &str) -> (ThermoApp, PathBuf, Instant) {
        let (mut app, _cmds, dir) = test_app(name);
        app.source = Source::Camera("Testkamera".into());
        app.incoming(picture());
        let ctx = app.egui_ctx.clone();
        app.process(&ctx);
        app.tools.clear();
        app.add_tool(Shape::Spot { x: 10.0, y: 10.0 });
        (app.tools[0].hi_on, app.tools[0].hi) = (true, 50.0);
        app.event.forget();
        app.event.on = true;
        (app.event.before, app.event.after) = (3.0, 2.0);
        (app, dir, Instant::now())
    }

    /// Pictures from `from` to `to` (s), ten each second; every picture tells its number.
    fn run(app: &mut ThermoApp, t0: Instant, from: u32, to: u32, value: f32) {
        for i in from * 10..to * 10 {
            let mut f = picture();
            f.raw[0] = i as u16;
            let now = t0 + Duration::from_millis(i as u64 * 100);
            app.event_frame(&f, now);
            app.tools[0].reading = Reading::one(value);
            app.alarm_tick(now);
        }
    }

    fn numbers(p: &std::path::Path) -> Vec<(u16, f64)> {
        let mut r = RawReader::open(p).unwrap();
        (0..r.frames).map(|i| r.read(i).map(|(t, f)| (f.raw[0], t)).unwrap()).collect()
    }

    fn files(dir: &std::path::Path) -> Vec<PathBuf> {
        let Ok(rd) = std::fs::read_dir(dir.join("aufnahmen")) else { return Vec::new() };
        let mut v: Vec<PathBuf> = rd.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| e == "tcraw")).collect();
        v.sort();
        v
    }

    #[test]
    fn recording_begins_before_the_alarm_and_joins_alarms() {
        let (mut app, dir, t0) = event_app("vorlauf");
        app.alarms.log = true;
        run(&mut app, t0, 0, 10, 20.0);
        assert!(files(&dir).is_empty(), "ohne Alarm keine Datei");
        run(&mut app, t0, 10, 11, 60.0); // alarm at 10 s
        assert!(app.event.active() && app.is_recording() && app.open_recordings().contains(&app.event.path().unwrap()));
        run(&mut app, t0, 11, 13, 20.0);
        run(&mut app, t0, 13, 14, 60.0); // again before the end: the same file
        run(&mut app, t0, 14, 30, 20.0);
        assert!(!app.event.active());
        let f = files(&dir);
        assert_eq!(f.len(), 1);
        let n = numbers(&f[0]);
        assert_eq!((n[0], n[1]), ((70, 0.0), (71, 100.0)), "drei Sekunden davor");
        assert!(n.windows(2).all(|w| w[1].0 == w[0].0 + 1 && (w[1].1 - w[0].1 - 100.0).abs() < 1e-6), "lückenlos und in der Reihenfolge");
        // the alarm is over at 14.9 s, two seconds more
        assert!((168..=170).contains(&n.last().unwrap().0), "{:?}", n.last());
        let table = std::fs::read_dir(dir.join("aufnahmen")).unwrap().flatten().map(|e| e.path()).find(|p| p.to_string_lossy().contains("alarme_")).unwrap();
        let table = std::fs::read_to_string(table).unwrap();
        let name = f[0].file_name().unwrap().to_string_lossy().to_string();
        assert!(table.lines().next().unwrap().ends_with(";Foto;Rohdaten") && table.lines().skip(1).filter(|l| l.ends_with(&name)).count() == 2, "{table}");

        // opened: values and both alarms are there
        let id = app.tools[0].name.clone();
        app.tools.clear();
        app.open_paths(vec![f[0].clone()]);
        assert!(app.offer.is_some());
        let marks: Vec<(f64, String)> = app.history.marks.clone();
        assert_eq!(marks.iter().map(|m| m.0).collect::<Vec<_>>(), [3.0, 6.0]);
        assert!(marks[0].1.starts_with(&format!("{id}: ")) && marks[0].1.contains("50,0"), "{marks:?}");
        app.accept_offer();
        assert_eq!(app.tools.len(), 1);
        let _ = std::fs::remove_dir_all(dir);
    }

    /// The second file has its whole lead time, although the first one ended just before.
    #[test]
    fn next_alarm_gets_its_own_file_with_full_lead_time() {
        let (mut app, dir, t0) = event_app("vorlauf_zwei");
        run(&mut app, t0, 0, 5, 20.0);
        run(&mut app, t0, 5, 6, 60.0);
        run(&mut app, t0, 6, 10, 20.0);
        assert!(!app.event.active());
        // beside a normal raw recording
        app.toggle_raw();
        run(&mut app, t0, 10, 11, 60.0);
        run(&mut app, t0, 11, 20, 20.0);
        assert!(app.raw_rec.is_some() && !app.event.active());
        app.toggle_raw();
        let starts: Vec<u16> = files(&dir).iter().filter(|p| p.to_string_lossy().contains("alarm")).map(|p| numbers(p)[0].0).collect();
        assert_eq!(starts, [20, 70]);
        let _ = std::fs::remove_dir_all(dir);
    }

    /// The window was busy: pictures from half a minute ago are only looked at now.
    #[test]
    fn beginning_is_noted_right_after_a_busy_moment() {
        let (mut app, dir, now) = event_app("vorlauf_spaet");
        let t0 = now - Duration::from_secs(30);
        run(&mut app, t0, 0, 5, 20.0);
        run(&mut app, t0, 5, 6, 60.0);
        let p = app.event.path().unwrap();
        let began = session::began(&session::read_values(&session::sidecar(&p)).unwrap()).unwrap();
        // three seconds before the alarm, which was 25 s ago
        let ago = (chrono::Local::now() - began).num_milliseconds();
        assert!((27_000..32_000).contains(&ago), "{ago}");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn memory_and_length_are_limited() {
        let (mut app, dir, t0) = event_app("vorlauf_grenzen");
        run(&mut app, t0, 0, 20, 20.0);
        assert!(app.event.held().0 <= 3.0 && app.event.bytes == app.event.kept.len() * 256 * 192 * 2);
        // the limit counts before the time does
        app.event.trim(t0 + Duration::from_secs(20), 1_000_000);
        assert!(app.event.bytes <= 1_000_000 && app.event.kept.len() == 10);
        app.event.before = 60.0;
        assert_eq!(app.event_need(), 1500 * 256 * 192 * 2);
        app.event.before = 3.0;
        // a lasting alarm does not fill the drive
        app.event.most_min = 1.0;
        run(&mut app, t0, 20, 100, 60.0);
        assert!(!app.event.active() && app.alarms.open() == 1);
        let n = numbers(&files(&dir)[0]);
        assert!((600..=632).contains(&n.len()), "{}", n.len());
        assert_eq!(files(&dir).len(), 1, "derselbe Alarm beginnt keine neue");
        // no lead time at all: from the alarm on
        app.event.before = 0.0;
        run(&mut app, t0, 100, 105, 20.0);
        run(&mut app, t0, 105, 106, 60.0);
        run(&mut app, t0, 106, 110, 20.0);
        assert_eq!(numbers(&files(&dir)[1])[0].0, 1050);
        // switched off: the memory is given back
        app.event.on = false;
        run(&mut app, t0, 110, 111, 60.0);
        assert_eq!((app.event.bytes, app.event.kept.len(), files(&dir).len()), (0, 0, 2));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn full_drive_failed_folder_and_turned_picture() {
        let (mut app, dir, t0) = event_app("vorlauf_voll");
        run(&mut app, t0, 0, 5, 20.0);
        run(&mut app, t0, 5, 6, 60.0);
        let p = app.event.path().unwrap();
        app.check_disk(Some(DISK_STOP - 1));
        assert!(!app.event.active() && app.notice.take().unwrap().contains("fast voll"));
        assert_eq!(numbers(&p).len(), 30 + 10, "alles bis dahin ist gespeichert");
        run(&mut app, t0, 6, 10, 20.0);
        // turned while recording: that file ends, the next one starts with the new size
        run(&mut app, t0, 10, 11, 60.0);
        let p = app.event.path().unwrap();
        app.event_frame(&picture().transformed(1, false, false), t0 + Duration::from_secs(11));
        assert!(!app.event.active() && app.event.kept.len() == 1);
        assert!(!numbers(&p).is_empty());
        app.event.forget();
        run(&mut app, t0, 12, 16, 20.0);
        // the folder cannot be made: one message, measuring goes on
        std::fs::write(dir.join("sperre"), "x").unwrap();
        app.out_dir = dir.join("sperre");
        run(&mut app, t0, 16, 17, 60.0);
        assert!(!app.event.active() && app.notice.take().unwrap().contains("Alarm-Aufzeichnung nicht möglich"));
        assert_eq!(app.alarms.open(), 1);
        run(&mut app, t0, 17, 18, 60.0);
        assert!(app.notice.is_none(), "nicht bei jedem Bild noch einmal");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn ends_with_the_source_and_without_pictures() {
        let (mut app, dir, t0) = event_app("vorlauf_ende");
        run(&mut app, t0, 0, 5, 20.0);
        run(&mut app, t0, 5, 6, 60.0);
        // the camera is gone, the alarm stays open: the file is closed after its time
        app.event_tick(t0 + Duration::from_secs(7), false);
        assert!(app.event.active());
        app.event_tick(t0 + Duration::from_secs(9), false);
        assert!(!app.event.active());
        run(&mut app, t0, 9, 12, 20.0);
        run(&mut app, t0, 12, 13, 60.0);
        app.stop_source();
        assert!(!app.event.active() && app.event.kept.is_empty());
        assert_eq!(files(&dir).iter().map(|p| numbers(p).len()).collect::<Vec<_>>(), [40, 40]);
        // settings come back; damaged ones are left out
        (app.event.before, app.event.after, app.event.most_min) = (12.0, 7.0, 3.0);
        app.settings_tick(true);
        let (again, _cmds) = start_app(&dir);
        assert_eq!((again.event.on, again.event.before, again.event.after, again.event.most_min), (true, 12.0, 7.0, 3.0));
        let v = Values::parse(&format!("{}alarm = x\nalarm = 99999999999999 y\nalarm = 1500 P1 = heiß\n", Lines::new().text())).unwrap();
        assert_eq!(noted_alarms(&v), [(1.5, "P1 = heiß".to_string())]);
        let _ = std::fs::remove_dir_all(dir);
    }
}

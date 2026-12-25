//! Alarms with start, end and peak: log file, sound and photo.

use super::*;
use std::fmt::Write as _;

/// An alarm is over once the value was back within its limits for this long.
const QUIET: Duration = Duration::from_secs(1);
/// Not more than one alarm photo in this time.
const PHOTO_GAP: Duration = Duration::from_secs(10);
const SOUND_EVERY: Duration = Duration::from_secs(3);
/// The file is written again this often while an alarm lasts (duration and peak).
const SAVE_EVERY: Duration = Duration::from_secs(20);
const MAX_ROWS: usize = 2000;

pub struct Alarm {
    tool: u32,
    name: String,
    /// above the upper limit (else below the lower one)
    over: bool,
    limit: f32,
    pub peak: f32,
    diff: bool,
    began: chrono::DateTime<chrono::Local>,
    began_at: Instant,
    /// last picture outside the limits
    last_out: Instant,
    pub seconds: f64,
    pub ended: Option<chrono::DateTime<chrono::Local>>,
    source: String,
    pub photo: String,
    /// sound switched off for this alarm
    ack: bool,
}

impl Alarm {
    fn fmt(&self, v: f32, u: TempUnit) -> String {
        if self.diff {
            fmt_diff(v, u)
        } else {
            fmt_t(v, u)
        }
    }

    pub fn limit_text(&self, u: TempUnit) -> String {
        format!("{} {}", if self.over { "über" } else { "unter" }, self.fmt(self.limit, u))
    }

    /// Begin, duration, tool, limit, peak – for the list in the window and the report.
    pub fn cells(&self, u: TempUnit) -> [String; 5] {
        let dur = format!("{} s", fmt_num(self.seconds as f32, 1));
        [
            self.began.format("%d.%m.%Y %H:%M:%S").to_string(),
            if self.ended.is_some() { dur } else { format!("{dur} (läuft noch)") },
            self.name.clone(),
            self.limit_text(u),
            self.fmt(self.peak, u),
        ]
    }
}

pub struct Alarms {
    pub sound: bool,
    pub photo: bool,
    pub log: bool,
    /// newest last
    pub list: Vec<Alarm>,
    /// file of the running source, and the entry it starts with
    pub file: Option<PathBuf>,
    first: usize,
    dirty: bool,
    save_at: Option<Instant>,
    failed: bool,
    last_photo: Option<Instant>,
    last_sound: Option<Instant>,
    pub beeps: u32,
}

impl Default for Alarms {
    fn default() -> Self {
        Self {
            sound: true,
            photo: false,
            log: false,
            list: Vec::new(),
            file: None,
            first: 0,
            dirty: false,
            save_at: None,
            failed: false,
            last_photo: None,
            last_sound: None,
            beeps: 0,
        }
    }
}

impl Alarms {
    pub fn open(&self) -> usize {
        self.list.iter().filter(|a| a.ended.is_none()).count()
    }

    fn loud(&self) -> bool {
        self.sound && self.list.iter().any(|a| a.ended.is_none() && !a.ack)
    }

    fn silence(&mut self) {
        for a in &mut self.list {
            a.ack = true;
        }
        play_sound(false);
    }
}

/// The limit a tool exceeds right now: (above, limit).
pub fn violated(t: &Tool) -> Option<(bool, f32)> {
    let v = t.reading.value;
    if !v.is_finite() {
        None
    } else if t.hi_on && v > t.hi {
        Some((true, t.hi))
    } else if t.lo_on && v < t.lo {
        Some((false, t.lo))
    } else {
        None
    }
}

impl ThermoApp {
    /// Called for every new live or played picture, also behind a still picture.
    pub(super) fn alarm_tick(&mut self, now: Instant) {
        // an opened file shows its alarms, but does not write, beep or photograph
        let live = matches!(self.source, Source::Camera(_) | Source::Demo(_));
        let mut msgs = Vec::new();
        let mut started = Vec::new();
        for a in self.alarms.list.iter_mut().filter(|a| a.ended.is_none()) {
            let tool = self.tools.iter().find(|t| t.id == a.tool);
            let still = tool.and_then(|t| Some((violated(t)?, t.reading.value))).filter(|((over, _), _)| *over == a.over);
            if let Some((_, v)) = still {
                a.last_out = now;
                a.seconds = (now - a.began_at).as_secs_f64();
                a.peak = if a.over { a.peak.max(v) } else { a.peak.min(v) };
            }
            // limit switched off, tool deleted or the other limit exceeded: over at once
            let watched = tool.is_some_and(|t| if a.over { t.hi_on } else { t.lo_on } && violated(t).is_none_or(|(o, _)| o == a.over));
            if still.is_none() && (!watched || now - a.last_out >= QUIET) {
                a.ended = Some(a.began + chrono::Duration::milliseconds((a.seconds * 1000.0) as i64));
                self.alarms.dirty = true;
                msgs.push(format!("Alarm {} beendet nach {} s (Spitzenwert {})", a.name, fmt_num(a.seconds as f32, 1), a.fmt(a.peak, self.unit)));
            }
        }
        let source = match &self.source {
            Source::Camera(n) => n.clone(),
            Source::Demo(_) => "Demo".into(),
            Source::Playback(pb) => pb.name.clone(),
            Source::None => String::new(),
        };
        for t in &self.tools {
            let Some((over, limit)) = violated(t) else { continue };
            if self.alarms.list.iter().any(|a| a.ended.is_none() && a.tool == t.id) {
                continue;
            }
            let a = Alarm {
                tool: t.id,
                name: t.name.clone(),
                over,
                limit,
                peak: t.reading.value,
                diff: t.is_diff(),
                began: chrono::Local::now(),
                began_at: now,
                last_out: now,
                seconds: 0.0,
                ended: None,
                source: source.clone(),
                photo: String::new(),
                ack: false,
            };
            msgs.push(format!("⚠ Alarm {}: {} ({})", a.name, a.fmt(a.peak, self.unit), a.limit_text(self.unit)));
            started.push(a);
        }
        let fresh = started.len();
        for m in msgs {
            self.log(m);
        }
        if !live {
            self.alarms.list.extend(started);
            return;
        }
        self.alarms.list.extend(started);
        self.trim_alarms();
        let al = &mut self.alarms;
        if fresh > 0 {
            al.dirty = true;
            if al.photo && al.last_photo.is_none_or(|p| now - p >= PHOTO_GAP) {
                al.last_photo = Some(now);
                self.alarm_photo(fresh);
            }
        }
        if self.alarms.loud() && self.alarms.last_sound.is_none_or(|s| now - s >= SOUND_EVERY) {
            self.alarms.last_sound = Some(now);
            self.alarms.beeps += 1;
            if self.screenshot.is_none() {
                play_sound(true);
            }
        }
        self.save_alarms(now);
    }

    /// Keeps the list short on long runs; the file goes on in a new one.
    fn trim_alarms(&mut self) {
        let al = &mut self.alarms;
        if al.list.len() - al.first < MAX_ROWS || al.open() > 0 {
            return;
        }
        self.finish_alarm_file();
        let al = &mut self.alarms;
        al.list.drain(..al.list.len() - 200);
        al.first = al.list.len();
    }

    fn alarm_photo(&mut self, fresh: usize) {
        let r = self.recording_dir().and_then(|dir| self.save_photo_to(&dir, &timestamp_name("alarm")));
        match r {
            Ok(p) => {
                let name = std::path::Path::new(&p).file_name().unwrap_or_default().to_string_lossy().to_string();
                for a in self.alarms.list.iter_mut().rev().take(fresh) {
                    a.photo = name.clone();
                }
                self.log(format!("Alarm-Foto gespeichert: {p}"));
            }
            Err(e) => self.alert(format!("Alarm-Foto fehlgeschlagen: {e}")),
        }
    }

    fn save_alarms(&mut self, now: Instant) {
        let al = &mut self.alarms;
        if !al.log || al.list.len() == al.first {
            return;
        }
        let due = al.save_at.is_none_or(|t| now >= t);
        // after an error wait before trying again
        if !(al.dirty && !al.failed || due && (al.dirty || al.open() > 0)) {
            return;
        }
        al.save_at = Some(now + SAVE_EVERY);
        let r = self.write_alarm_file();
        let al = &mut self.alarms;
        match r {
            Ok(()) => (al.dirty, al.failed) = (false, false),
            Err(e) if !al.failed => {
                al.failed = true;
                self.alert(format!("Alarmprotokoll nicht gespeichert: {e} – es wird weiter versucht"));
            }
            Err(_) => {}
        }
    }

    /// Writes the whole file, so also a crash leaves a complete table.
    fn write_alarm_file(&mut self) -> Result<(), String> {
        let path = match &self.alarms.file {
            Some(p) => p.clone(),
            None => {
                let dir = self.recording_dir()?;
                let p = dir.join(format!("{}.csv", free_base(&dir, &timestamp_name("alarme"), &[".csv"])));
                self.log(format!("Alarmprotokoll: {}", p.display()));
                self.alarms.file = Some(p.clone());
                p
            }
        };
        let text = self.alarm_csv();
        write_whole(&path, text.as_bytes())
    }

    fn alarm_csv(&self) -> String {
        let (st, u) = (self.csv_style(), self.unit);
        let mut t = String::new();
        if st.german {
            t.push('\u{feff}');
        }
        let head = ["Beginn", "Ende", "Dauer [s]", "Werkzeug", "Grenze", "Grenzwert", "Spitzenwert", "Einheit", "Quelle", "Foto"];
        let _ = writeln!(t, "{}", head.join(st.sep()));
        for a in &self.alarms.list[self.alarms.first..] {
            let conv = |v: f32| st.num(if a.diff { u.from_diff(v) } else { u.from_c(v) }, 2);
            let time = |d: chrono::DateTime<chrono::Local>| d.format(if st.german { "%d.%m.%Y %H:%M:%S" } else { "%Y-%m-%d %H:%M:%S" }).to_string();
            let row = [
                time(a.began),
                a.ended.map(time).unwrap_or_else(|| "läuft noch".into()),
                st.num(a.seconds as f32, 1),
                st.text(&a.name),
                if a.over { "über" } else { "unter" }.into(),
                conv(a.limit),
                conv(a.peak),
                if a.diff { u.diff_label() } else { u.label() }.into(),
                st.text(&a.source),
                a.photo.clone(),
            ];
            let _ = writeln!(t, "{}", row.join(st.sep()));
        }
        t
    }

    fn finish_alarm_file(&mut self) {
        if self.alarms.log && self.alarms.list.len() > self.alarms.first && (self.alarms.dirty || self.alarms.failed) {
            match self.write_alarm_file() {
                Ok(()) => {}
                Err(e) => self.alert(format!("Alarmprotokoll nicht gespeichert: {e}")),
            }
        }
        let al = &mut self.alarms;
        (al.file, al.save_at, al.dirty, al.failed, al.first) = (None, None, false, false, al.list.len());
    }

    /// The source ends: close running alarms and the file.
    pub(super) fn end_alarms(&mut self) {
        if self.alarms.open() > 0 {
            self.alarms.dirty = true;
            self.alarms.silence();
            for a in self.alarms.list.iter_mut().filter(|a| a.ended.is_none()) {
                a.ended = Some(a.began + chrono::Duration::milliseconds((a.seconds * 1000.0) as i64));
            }
        }
        if matches!(self.source, Source::Playback(_)) {
            let first = self.alarms.first;
            self.alarms.list.truncate(first);
            self.alarms.dirty = false;
        }
        self.finish_alarm_file();
        self.alarms.last_photo = None;
        self.alarms.last_sound = None;
    }

    pub(super) fn alarm_ui(&mut self, ui: &mut egui::Ui) {
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            ui.label(RichText::new("Alarme").strong().size(15.0));
            let n = self.alarms.open();
            if n > 0 {
                ui.label(RichText::new(format!("{n} aktiv")).color(REC).strong());
                if self.alarms.loud() && ui.button("🔇 Ton aus").on_hover_text("Bis zum nächsten neuen Alarm").clicked() {
                    self.alarms.silence();
                }
            }
        });
        ui.horizontal_wrapped(|ui| {
            ui.label("Bei Alarm:");
            if ui.checkbox(&mut self.alarms.sound, "Ton").changed() && !self.alarms.sound {
                play_sound(false);
            }
            ui.checkbox(&mut self.alarms.photo, "Foto").on_hover_text("Höchstens alle 10 Sekunden eines, in den Speicherort der Aufnahmen");
            if ui.checkbox(&mut self.alarms.log, "Protokoll (CSV)").on_hover_text("Beginn, Dauer, Grenze und Spitzenwert jedes Alarms").changed() {
                self.alarms.dirty = true;
            }
            if ui.small_button("Ton testen").clicked() {
                play_sound(true);
            }
        });
        ui.label(RichText::new("Grenzen stellen Sie am Messwerkzeug ein. Bei Bereichen und Linien zählt das Maximum. Alarme laufen auch hinter einem Standbild weiter.").color(MUTED).small());
        if self.alarms.list.is_empty() {
            return;
        }
        for a in self.alarms.list.iter().rev().take(6) {
            let [began, dur, name, limit, peak] = a.cells(self.unit);
            let col = if a.ended.is_none() { REC } else { MUTED };
            ui.label(RichText::new(format!("{}  {name}  {limit}  ·  Spitze {peak}  ·  {dur}", &began[11..])).color(col).small());
        }
    }
}

/// Two short tones as a complete WAV file in memory.
fn beep_wav() -> Vec<u8> {
    const RATE: u32 = 22050;
    let mut pcm: Vec<i16> = Vec::new();
    for (freq, ms) in [(880.0f32, 180u32), (0.0, 60), (1175.0, 260)] {
        let n = RATE * ms / 1000;
        for i in 0..n {
            // short fade so it does not click
            let fade = (i.min(n - i) as f32 / 200.0).min(1.0);
            let s = (i as f32 / RATE as f32 * freq * std::f32::consts::TAU).sin();
            pcm.push((s * fade * 14000.0) as i16);
        }
    }
    let len = pcm.len() as u32 * 2;
    let mut v = Vec::with_capacity(44 + len as usize);
    v.extend_from_slice(b"RIFF");
    v.extend_from_slice(&(36 + len).to_le_bytes());
    v.extend_from_slice(b"WAVEfmt ");
    v.extend_from_slice(&16u32.to_le_bytes());
    for x in [1u16, 1] {
        v.extend_from_slice(&x.to_le_bytes());
    }
    v.extend_from_slice(&RATE.to_le_bytes());
    v.extend_from_slice(&(RATE * 2).to_le_bytes());
    for x in [2u16, 16] {
        v.extend_from_slice(&x.to_le_bytes());
    }
    v.extend_from_slice(b"data");
    v.extend_from_slice(&len.to_le_bytes());
    v.extend(pcm.iter().flat_map(|s| s.to_le_bytes()));
    v
}

/// Plays the alarm tone in the background, or stops it.
#[cfg(all(windows, not(test)))]
fn play_sound(on: bool) {
    #[link(name = "winmm")]
    extern "system" {
        fn PlaySoundW(sound: *const u8, module: *mut std::ffi::c_void, flags: u32) -> i32;
    }
    const ASYNC_FROM_MEMORY: u32 = 0x1 | 0x2 | 0x4; // async, no default sound, memory
    static WAV: std::sync::OnceLock<Vec<u8>> = std::sync::OnceLock::new();
    // the data stays in memory for good, as asynchronous playing requires
    let p = if on { WAV.get_or_init(beep_wav).as_ptr() } else { std::ptr::null() };
    unsafe {
        PlaySoundW(p, std::ptr::null_mut(), if on { ASYNC_FROM_MEMORY } else { 0 });
    }
}

#[cfg(not(all(windows, not(test))))]
fn play_sound(on: bool) {
    let _ = on.then(beep_wav);
}

#[cfg(test)]
mod tests {
    use super::super::tests::{picture, test_app};
    use super::*;

    fn step(app: &mut ThermoApp, value: f32, at: Instant) {
        app.tools[0].reading = Reading::one(value);
        app.alarm_tick(at);
    }

    fn alarm_app(name: &str) -> (ThermoApp, PathBuf) {
        let (mut app, _cmds, dir) = test_app(name);
        app.source = Source::Camera("Testkamera".into());
        app.incoming(picture());
        let ctx = app.egui_ctx.clone();
        app.process(&ctx);
        app.tools.clear();
        app.add_tool(Shape::Spot { x: 10.0, y: 10.0 });
        app.tools[0].name = "Lager; links".into();
        (app.tools[0].hi_on, app.tools[0].hi) = (true, 50.0);
        (app, dir)
    }

    #[test]
    fn one_row_per_alarm_with_peak_and_duration() {
        let (mut app, dir) = alarm_app("alarmprotokoll");
        app.alarms.log = true;
        app.alarms.photo = true;
        let t0 = Instant::now();
        let at = |s: f64| t0 + Duration::from_secs_f64(s);
        step(&mut app, 49.0, at(0.0));
        assert_eq!(app.alarms.list.len(), 0);
        step(&mut app, 51.0, at(1.0));
        // written at once, so a crash does not lose it
        let file = app.alarms.file.clone().unwrap();
        assert!(std::fs::read_to_string(&file).unwrap().contains("läuft noch"));
        step(&mut app, 63.5, at(2.0));
        step(&mut app, 49.9, at(2.5)); // short dip: still the same alarm
        step(&mut app, 52.0, at(3.0));
        step(&mut app, 40.0, at(3.5));
        step(&mut app, 40.0, at(4.5));
        assert_eq!((app.alarms.list.len(), app.alarms.open()), (1, 0));
        let text = std::fs::read_to_string(&file).unwrap();
        let rows: Vec<&str> = text.lines().collect();
        assert_eq!(rows.len(), 2, "{text}");
        assert!(rows[1].contains("\"Lager; links\";über;50,00;63,50;°C;Testkamera;alarm_"), "{text}");
        assert!(rows[1].contains(";2,0;"), "Dauer: {text}");
        // one photo with this name
        let photo = dir.join("aufnahmen").join(rows[1].rsplit(';').next().unwrap());
        assert!(photo.is_file());
        // second alarm: new row, no second photo within 10 s
        step(&mut app, 70.0, at(5.0));
        app.stop_source();
        let text = std::fs::read_to_string(&file).unwrap();
        assert_eq!(text.lines().count(), 3);
        assert!(text.lines().last().unwrap().ends_with(';'));
        assert!(!text.contains("läuft noch"));
        assert!(app.alarms.file.is_none());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn sound_repeats_until_acknowledged() {
        let (mut app, dir) = alarm_app("alarmton");
        let t0 = Instant::now();
        let at = |s: u64| t0 + Duration::from_secs(s);
        for s in 0..7 {
            step(&mut app, 60.0, at(s));
        }
        assert_eq!(app.alarms.beeps, 3);
        app.alarms.silence();
        step(&mut app, 60.0, at(10));
        assert_eq!(app.alarms.beeps, 3);
        // the next alarm is heard again
        step(&mut app, 40.0, at(12));
        step(&mut app, 60.0, at(14));
        assert_eq!(app.alarms.beeps, 4);
        app.alarms.sound = false;
        step(&mut app, 60.0, at(30));
        assert_eq!(app.alarms.beeps, 4);
        assert!(app.alarms.file.is_none(), "ohne Protokoll keine Datei");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn failed_log_is_reported_and_retried() {
        let (mut app, dir) = alarm_app("alarmfehler");
        app.alarms.log = true;
        std::fs::create_dir_all(dir.join("aufnahmen")).unwrap();
        // a folder in the place of the file
        let block = dir.join("aufnahmen").join("alarme.csv");
        std::fs::create_dir_all(block.join("x")).unwrap();
        app.alarms.file = Some(block.clone());
        let t0 = Instant::now();
        step(&mut app, 60.0, t0);
        assert!(app.notice.as_ref().unwrap().contains("Alarmprotokoll nicht gespeichert"));
        app.notice = None;
        std::fs::remove_dir_all(&block).unwrap();
        step(&mut app, 60.0, t0 + Duration::from_secs(1));
        assert!(!block.exists());
        step(&mut app, 60.0, t0 + Duration::from_secs(21));
        assert!(block.is_file());
        assert!(app.notice.is_none());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn wav_is_complete() {
        let w = beep_wav();
        assert_eq!(u32::from_le_bytes(w[4..8].try_into().unwrap()) as usize, w.len() - 8);
        assert_eq!(u32::from_le_bytes(w[40..44].try_into().unwrap()) as usize, w.len() - 44);
    }

    /// The window shows the old picture; alarms, curve, log and CAN use the new one.
    #[test]
    fn alarm_behind_a_still_picture() {
        let (mut app, dir) = alarm_app("standbild_alarm");
        let ctx = app.egui_ctx.clone();
        app.range_mode = RangeMode::Auto;
        app.noise_filter = 0;
        app.incoming(picture());
        app.process(&ctx);
        let before = app.tools[0].reading.value;
        app.tools[0].hi = before + 5.0;
        app.set_frozen(true);
        // everything gets much hotter
        let mut hot = picture();
        hot.raw.iter_mut().for_each(|r| *r += 3000);
        app.incoming(hot);
        app.process(&ctx);
        assert!(app.tools[0].reading.value > before + 20.0);
        assert_eq!(app.alarms.open(), 1);
        let live_value = app.tools[0].reading.value;
        let live = app.show_still();
        assert!((app.tools[0].reading.value - before).abs() < 1e-3, "das Standbild zeigt den alten Wert");
        assert!(!app.tools[0].in_alarm);
        app.back_to_live(live);
        assert_eq!(app.tools[0].reading.value, live_value);
        assert!(app.tools[0].in_alarm);
        // continuing shows the live picture again
        app.set_frozen(false);
        assert!(app.show_still().is_none());
        let _ = std::fs::remove_dir_all(dir);
    }
}

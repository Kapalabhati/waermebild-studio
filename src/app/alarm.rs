//! Alarms with start, end and peak: log file, sound and photo.

use super::*;
use std::fmt::Write as _;

/// An alarm is over once the value was back within its limits for this long.
const QUIET: Duration = Duration::from_secs(1);
/// Not more than one alarm photo in this time.
const PHOTO_GAP: Duration = Duration::from_secs(10);
/// So long an alarm about the speed goes on while the speed is not known.
const UNKNOWN: Duration = Duration::from_secs(60);
/// A longer pause without pictures ends the waiting time before an alarm.
const GAP: Duration = Duration::from_secs(5);
const SOUND_EVERY: Duration = Duration::from_secs(3);
/// The file is written again this often while an alarm lasts (duration and peak).
const SAVE_EVERY: Duration = Duration::from_secs(20);
const MAX_ROWS: usize = 2000;

pub struct Alarm {
    tool: u32,
    name: String,
    /// above the upper limit (else below the lower one)
    over: bool,
    /// about the speed of the change: `over` = rising, limit and peak in K/min
    rate: bool,
    /// which value of a line or an area counts; `None` = the tool has only one
    metric: Option<Metric>,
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
    /// raw recording this alarm is in
    raw: String,
    /// sound switched off for this alarm
    ack: bool,
}

impl Alarm {
    fn fmt(&self, v: f32, u: TempUnit) -> String {
        if self.rate {
            rate::fmt_rate(v, u)
        } else if self.diff {
            fmt_diff(v, u)
        } else {
            fmt_t(v, u)
        }
    }

    pub fn limit_text(&self, u: TempUnit) -> String {
        if self.rate {
            return rate::rate_text(self.over, self.limit, u);
        }
        limit_text(self.metric, self.over, &self.fmt(self.limit, u))
    }

    /// Side for the table: „über“, „unter“ or e.g. „Mittel über“. The maximum is not named, as
    /// in tables written before there was a choice.
    fn side(&self) -> String {
        if self.rate {
            return if self.over { "Anstieg" } else { "Abfall" }.into();
        }
        let m = self.metric.filter(|m| *m != Metric::Max).map(|m| format!("{} ", m.name())).unwrap_or_default();
        format!("{m}{}", if self.over { "über" } else { "unter" })
    }

    /// Begin, duration, tool, limit, peak – for the list in the window and the report.
    pub fn cells(&self, u: TempUnit) -> [String; 5] {
        let dur = format!("{} s", fmt_num(self.seconds as f32, 1));
        [
            date_time(self.began),
            if self.ended.is_some() { dur } else { trf!("{dur} (läuft noch)", dur = dur) },
            self.name.clone(),
            self.limit_text(u),
            self.fmt(self.peak, u),
        ]
    }
}

/// A limit is exceeded, but not yet long enough for an alarm.
struct Pending {
    tool: u32,
    over: bool,
    metric: Option<Metric>,
    began: chrono::DateTime<chrono::Local>,
    since: Instant,
    last: Instant,
    peak: f32,
}

pub struct Alarms {
    pub sound: bool,
    pub photo: bool,
    pub log: bool,
    /// newest last
    pub list: Vec<Alarm>,
    pending: Vec<Pending>,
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
            pending: Vec::new(),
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

    pub fn is_open(&self, tool: u32, over: bool) -> bool {
        self.list.iter().any(|a| a.ended.is_none() && !a.rate && a.tool == tool && a.over == over)
    }

    /// Is there an alarm because of the speed, rising or falling?
    pub fn is_fast(&self, tool: u32, up: bool) -> bool {
        self.list.iter().any(|a| a.ended.is_none() && a.rate && a.tool == tool && a.over == up)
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

/// Below the limits of a tool: how long they must be exceeded.
pub fn wait_ui(ui: &mut egui::Ui, t: &mut Tool) {
    if !t.hi_on && !t.lo_on {
        return;
    }
    ui.horizontal(|ui| {
        ui.label(RichText::new(tr("Alarm erst nach:")).small().color(colors().muted)).on_hover_text(tr("So lange muss die Grenze ohne Unterbrechung überschritten sein. Bei 0 s kommt der Alarm sofort."));
        for (on, sign, wait) in [(t.hi_on, "> ", &mut t.hi_wait), (t.lo_on, "< ", &mut t.lo_wait)] {
            if on {
                let dv = egui::DragValue::new(wait).speed(0.5).range(0.0..=MAX_WAIT).prefix(sign).suffix(" s");
                ui.add(dv.custom_formatter(|n, _| fmt_num((n * 10.0).round() as f32 / 10.0, if (n * 10.0).round() % 10.0 == 0.0 { 0 } else { 1 })).custom_parser(|s| parse_number(s.trim().trim_end_matches('s'))));
            }
        }
    });
}

/// The limits a tool exceeds right now, above and below: (limit, value). Both at once are
/// possible when they watch different values, e.g. Max above and Min below.
pub fn violations(t: &Tool) -> [Option<(f32, f32)>; 2] {
    let (hi, lo) = (t.watched(true), t.watched(false));
    let over = (t.hi_on && hi.is_finite() && hi > t.hi).then_some((t.hi, hi));
    // limits set crosswise: one and the same value counts only as above
    let under = (t.lo_on && lo.is_finite() && lo < t.lo && !(over.is_some() && t.one_metric())).then_some((t.lo, lo));
    [over, under]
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
            if let Some(t) = tool.filter(|t| t.name != a.name) {
                a.name = t.name.clone(); // renamed meanwhile
                self.alarms.dirty = true;
            }
            // limit switched off, another value chosen for it, tool deleted, the other limit exceeded
            // instead or gone back in an opened recording: over at once
            let back = !live && now < a.last_out;
            if a.rate {
                let r = tool.filter(|t| !back && t.rate.on(a.over)).map(|t| t.rate);
                let fast = r.and_then(|r| r.alarm(a.over, true));
                if let (Some(true), Some(v)) = (fast, r.and_then(|r| r.now)) {
                    a.last_out = now;
                    a.seconds = (now - a.began_at).as_secs_f64();
                    a.peak = if a.over { a.peak.max(v) } else { a.peak.min(v) };
                }
                // not known for a while after a shutter correction: goes on meanwhile
                let quiet = if fast.is_none() { UNKNOWN } else { QUIET };
                if r.is_none() || fast != Some(true) && now - a.last_out >= quiet {
                    a.ended = Some(a.began + chrono::Duration::milliseconds((a.seconds * 1000.0) as i64));
                    self.alarms.dirty = true;
                    msgs.push(trf!("Alarm {name} beendet nach {secs} s (Spitzenwert {peak})", name = a.name, secs = fmt_num(a.seconds as f32, 1), peak = a.fmt(a.peak, self.unit)));
                }
                continue;
            }
            let watched = !back
                && tool.is_some_and(|t| {
                    let on = if a.over { t.hi_on } else { t.lo_on };
                    on && t.limit_metric(a.over) == a.metric && !(t.one_metric() && violations(t)[a.over as usize].is_some())
                });
            let still = tool.filter(|_| watched).and_then(|t| violations(t)[!a.over as usize]);
            if let Some((_, v)) = still {
                a.last_out = now;
                a.seconds = (now - a.began_at).as_secs_f64();
                a.peak = if a.over { a.peak.max(v) } else { a.peak.min(v) };
            }
            if still.is_none() && (!watched || now - a.last_out >= QUIET) {
                a.ended = Some(a.began + chrono::Duration::milliseconds((a.seconds * 1000.0) as i64));
                self.alarms.dirty = true;
                msgs.push(trf!("Alarm {name} beendet nach {secs} s (Spitzenwert {peak})", name = a.name, secs = fmt_num(a.seconds as f32, 1), peak = a.fmt(a.peak, self.unit)));
            }
        }
        let source = match &self.source {
            Source::Camera(n) => n.clone(),
            Source::Demo(_) => "Demo".into(),
            Source::Playback(pb) => pb.name.to_string(),
            Source::None => String::new(),
        };
        let time = if live { clock_at(now) } else { self.picture_time() };
        let pending = std::mem::take(&mut self.alarms.pending);
        for (t, over) in self.tools.iter().flat_map(|t| [(t, true), (t, false)]) {
            let Some((limit, value)) = violations(t)[!over as usize] else { continue };
            if self.alarms.is_open(t.id, over) {
                continue;
            }
            let (mut began, mut since, mut peak) = (time, now, value);
            if t.wait(over) > 0.0 {
                // goes on only without a gap: a reading within the limits is not noted below, and
                // after a lost camera or a jump back nobody knows what happened in between
                let p = pending.iter().find(|p| p.tool == t.id && p.over == over && p.metric == t.limit_metric(over));
                if let Some(p) = p.filter(|p| now >= p.last && !(live && now - p.last > GAP)) {
                    (began, since) = (p.began, p.since);
                    peak = if over { p.peak.max(value) } else { p.peak.min(value) };
                }
                if (now - since).as_secs_f32() < t.wait(over) {
                    self.alarms.pending.push(Pending { tool: t.id, over, metric: t.limit_metric(over), began, since, last: now, peak });
                    continue;
                }
            }
            let a = Alarm {
                tool: t.id,
                name: t.name.clone(),
                over,
                rate: false,
                metric: t.limit_metric(over),
                limit,
                peak,
                diff: t.is_diff(),
                began,
                began_at: since,
                last_out: now,
                seconds: (now - since).as_secs_f64(),
                ended: None,
                source: source.clone(),
                photo: String::new(),
                raw: String::new(),
                ack: false,
            };
            msgs.push(trf!("⚠ Alarm {name}: {value} ({limit})", name = a.name, value = a.fmt(value, self.unit), limit = a.limit_text(self.unit)));
            started.push(a);
        }
        for (t, up) in self.tools.iter().flat_map(|t| [(t, true), (t, false)]) {
            let Some(v) = t.rate.now.filter(|_| t.rate.alarm(up, false) == Some(true) && !self.alarms.is_fast(t.id, up)) else { continue };
            let a = Alarm {
                tool: t.id,
                name: t.name.clone(),
                over: up,
                rate: true,
                metric: None,
                limit: t.rate.most,
                peak: v,
                diff: true,
                began: time,
                began_at: now,
                last_out: now,
                seconds: 0.0,
                ended: None,
                source: source.clone(),
                photo: String::new(),
                raw: String::new(),
                ack: false,
            };
            msgs.push(trf!("⚠ Alarm {name}: {value} ({limit})", name = a.name, value = a.fmt(v, self.unit), limit = a.limit_text(self.unit)));
            started.push(a);
        }
        let fresh = started.len();
        for m in msgs {
            self.log(m);
        }
        self.alarms.list.extend(started);
        if !live {
            // played again and again: keep the newest
            let al = &mut self.alarms;
            let (first, mut i) = (al.first, 0);
            let mut extra = (al.list.len() - first).saturating_sub(MAX_ROWS);
            al.list.retain(|a| {
                let drop = i >= first && extra > 0 && a.ended.is_some();
                extra -= drop as usize;
                i += 1;
                !drop
            });
            return;
        }
        self.trim_alarms();
        if fresh > 0 {
            let names: Vec<String> = self.alarms.list.iter().rev().take(fresh).rev().map(|a| format!("{}: {}", a.name, a.limit_text(self.unit))).collect();
            if let Some(file) = self.event_alarm(&names, now) {
                for a in self.alarms.list.iter_mut().rev().take(fresh) {
                    a.raw = file.clone();
                }
            }
        }
        self.event_tick(now, self.alarms.open() > 0);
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

    /// Keeps the list short on long runs; the file goes on in a new one. Alarms that still last
    /// are taken along, so they stand in both files.
    fn trim_alarms(&mut self) {
        let al = &mut self.alarms;
        if al.list.len() - al.first < MAX_ROWS {
            return;
        }
        al.dirty = true;
        self.finish_alarm_file();
        let al = &mut self.alarms;
        let (open, mut done): (Vec<Alarm>, Vec<Alarm>) = std::mem::take(&mut al.list).into_iter().partition(|a| a.ended.is_none());
        done.drain(..done.len().saturating_sub(200));
        al.first = done.len();
        al.dirty = !open.is_empty();
        al.list = done;
        al.list.extend(open);
    }

    /// Time for `alarm_tick`: the clock, or the position in an opened recording.
    pub(super) fn alarm_clock(&self) -> Instant {
        match &self.source {
            Source::Playback(pb) => self.t0 + Duration::from_secs_f64(pb.shown_ms.max(0.0) / 1000.0),
            _ => self.measured_at(),
        }
    }

    fn alarm_photo(&mut self, fresh: usize) {
        let r = self.recording_dir().and_then(|dir| self.save_photo_to(&dir, &timestamp_name("alarm")));
        match r {
            Ok(p) => {
                let name = std::path::Path::new(&p).file_name().unwrap_or_default().to_string_lossy().to_string();
                for a in self.alarms.list.iter_mut().rev().take(fresh) {
                    a.photo = name.clone();
                }
                self.log(trf!("Alarm-Foto gespeichert: {p}", p = p));
            }
            Err(e) => self.alert(trf!("Alarm-Foto fehlgeschlagen: {e}", e = e)),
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
                self.alert(trf!("Alarmprotokoll nicht gespeichert: {e} – es wird weiter versucht", e = e));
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
                self.log(trf!("Alarmprotokoll: {path}", path = p.display()));
                self.alarms.file = Some(p.clone());
                p
            }
        };
        let text = lang::neutral(|| self.alarm_csv());
        write_whole(&path, text.as_bytes())
    }

    fn alarm_csv(&self) -> String {
        let (st, u) = (self.csv_style(), self.unit);
        let mut t = String::new();
        if st.german {
            t.push('\u{feff}');
        }
        let head = ["Beginn", "Ende", "Dauer [s]", "Werkzeug", "Grenze", "Grenzwert", "Spitzenwert", "Einheit", "Quelle", "Foto"];
        // only when used, so that tables without recordings look as always
        let list = &self.alarms.list[self.alarms.first..];
        let raw = list.iter().any(|a| !a.raw.is_empty());
        let _ = writeln!(t, "{}{}", head.join(st.sep()), if raw { format!("{}Rohdaten", st.sep()) } else { String::new() });
        for a in list {
            let conv = |v: f32| st.num(if a.diff { u.from_diff(v) } else { u.from_c(v) }, 2);
            let time = |d: chrono::DateTime<chrono::Local>| d.format(if st.german { "%d.%m.%Y %H:%M:%S" } else { "%Y-%m-%d %H:%M:%S" }).to_string();
            let row = [
                time(a.began),
                a.ended.map(time).unwrap_or_else(|| "läuft noch".into()),
                st.num(a.seconds as f32, 1),
                st.text(&a.name),
                a.side(),
                conv(a.limit),
                conv(a.peak),
                if a.rate { format!("{}/min", u.diff_label()) } else { if a.diff { u.diff_label() } else { u.label() }.into() },
                st.text(&a.source),
                a.photo.clone(),
            ];
            let _ = writeln!(t, "{}{}", row.join(st.sep()), if raw { format!("{}{}", st.sep(), a.raw) } else { String::new() });
        }
        t
    }

    fn finish_alarm_file(&mut self) {
        if self.alarms.log && self.alarms.list.len() > self.alarms.first && (self.alarms.dirty || self.alarms.failed) {
            match self.write_alarm_file() {
                Ok(()) => {}
                Err(e) => self.alert(trf!("Alarmprotokoll nicht gespeichert: {e}", e = e)),
            }
        }
        let al = &mut self.alarms;
        (al.file, al.save_at, al.dirty, al.failed, al.first) = (None, None, false, false, al.list.len());
    }

    /// The source ends: close running alarms and the file.
    pub(super) fn end_alarms(&mut self) {
        self.alarms.pending.clear();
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
            ui.label(RichText::new(tr("Alarme")).strong().size(15.0));
            let n = self.alarms.open();
            if n > 0 {
                ui.label(RichText::new(trf!("{n} aktiv", n = n)).color(colors().error).strong());
                if self.alarms.loud() && ui.button(tr("🔇 Ton aus")).on_hover_text(tr("Bis zum nächsten neuen Alarm")).clicked() {
                    self.alarms.silence();
                }
            }
        });
        ui.horizontal_wrapped(|ui| {
            ui.label(tr("Bei Alarm:"));
            if ui.checkbox(&mut self.alarms.sound, tr("Ton")).changed() && !self.alarms.sound {
                play_sound(false);
            }
            ui.checkbox(&mut self.alarms.photo, tr("Foto")).on_hover_text(tr("Höchstens alle 10 Sekunden eines, in den Speicherort der Aufnahmen"));
            if ui.checkbox(&mut self.alarms.log, tr("Protokoll (CSV)")).on_hover_text(tr("Beginn, Dauer, Grenze und Spitzenwert jedes Alarms")).changed() {
                self.alarms.dirty = true;
            }
            if ui.small_button(tr("Ton testen")).clicked() {
                play_sound(true);
            }
        });
        self.event_ui(ui);
        ui.label(RichText::new(tr("Grenzen stellen Sie am Messwerkzeug ein. Bei Bereichen und Linien zählt der dort gewählte Wert: Max, Mittel oder Min. Alarme laufen auch hinter einem Standbild weiter.")).color(colors().muted).small());
        if self.alarms.list.is_empty() {
            return;
        }
        for a in self.alarms.list.iter().rev().take(6) {
            let [began, dur, name, limit, peak] = a.cells(self.unit);
            let col = if a.ended.is_none() { colors().error } else { colors().muted };
            ui.label(RichText::new(trf!("{began}  {name}  {limit}  ·  Spitze {peak}  ·  {dur}", began = &began[11..], name = name, limit = limit, peak = peak, dur = dur)).color(col).small());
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

    #[test]
    fn lasting_alarm_does_not_let_the_list_grow_for_ever() {
        let (mut app, dir) = alarm_app("daueralarm");
        app.alarms.sound = false;
        app.add_tool(Shape::Spot { x: 20.0, y: 20.0 });
        (app.tools[1].hi_on, app.tools[1].hi) = (true, 50.0);
        let t0 = Instant::now();
        app.tools[1].reading = Reading::one(80.0);
        for i in 0..MAX_ROWS as u64 + 50 {
            app.alarms.log = i > MAX_ROWS as u64 - 5;
            step(&mut app, 60.0, t0 + Duration::from_secs(4 * i));
            step(&mut app, 40.0, t0 + Duration::from_secs(4 * i + 2));
        }
        assert!(app.alarms.list.len() < 500, "{}", app.alarms.list.len());
        assert_eq!(app.alarms.open(), 1, "der Daueralarm läuft weiter");
        let file = app.alarms.file.clone().unwrap();
        app.stop_source();
        // the new file has the lasting alarm with its real length
        let text = std::fs::read_to_string(&file).unwrap();
        let row = text.lines().find(|l| l.contains(";P1;")).unwrap();
        assert!(row.contains(&format!(";{},0;", 4 * (MAX_ROWS + 49) + 2)), "{row}");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn running_alarm_follows_a_new_name() {
        let (mut app, dir) = alarm_app("alarm_name");
        app.alarms.log = true;
        app.undo.reset(app.snapshot());
        let t0 = Instant::now();
        step(&mut app, 60.0, t0);
        app.tools[0].name = "Pumpe".into();
        app.undo_mark();
        step(&mut app, 60.0, t0 + Duration::from_secs(1));
        let text = std::fs::read_to_string(app.alarms.file.as_ref().unwrap()).unwrap();
        assert!(text.contains(";Pumpe;") && !text.contains("Lager"), "{text}");
        // deleted while the alarm lasts: over at once, the row stays
        let id = app.tools[0].id;
        app.remove_tool(id);
        app.alarm_tick(t0 + Duration::from_secs(2));
        assert_eq!((app.alarms.open(), app.alarms.list.len()), (0, 1));
        // brought back: a new alarm
        app.undo_step(true);
        step(&mut app, 60.0, t0 + Duration::from_secs(3));
        assert_eq!((app.alarms.open(), app.alarms.list.len()), (1, 2));
        let _ = std::fs::remove_dir_all(dir);
    }

    /// In an opened recording the times are those of the recording, at any playing speed.
    #[test]
    fn alarms_of_an_opened_recording_have_its_time() {
        let (mut app, dir) = alarm_app("alarm_aufnahme");
        let p = dir.join("a.tcraw");
        let mut b = b"TCRAW001".to_vec();
        for x in [64u32, 48, 0, 0] {
            b.extend(x.to_le_bytes());
        }
        // one picture per second, hot from 2 s to 5 s
        for s in 0..10 {
            b.extend((s as f64 * 1000.0).to_le_bytes());
            b.extend([if (2..=5).contains(&s) { 25000u16 } else { 19000 }; 64 * 48].iter().flat_map(|r| r.to_le_bytes()));
        }
        std::fs::write(&p, &b).unwrap();
        app.open_paths(vec![p]);
        app.file_origin = Some(chrono::Local::now() - chrono::Duration::days(3));
        let ctx = app.egui_ctx.clone();
        for i in 0..10 {
            app.seek_playback(i);
            app.process(&ctx);
        }
        assert_eq!((app.alarms.list.len(), app.alarms.open()), (1, 0));
        let a = &app.alarms.list[0];
        assert_eq!(a.seconds.round(), 3.0);
        assert_eq!((a.began - app.file_origin.unwrap()).num_seconds(), 2);
        // going back inside an alarm ends it instead of counting on
        app.seek_playback(5);
        app.process(&ctx);
        assert_eq!(app.alarms.open(), 1);
        app.seek_playback(2);
        app.process(&ctx);
        app.seek_playback(9);
        app.process(&ctx);
        assert!(app.alarms.open() == 0 && app.alarms.list.iter().all(|a| a.seconds <= 3.0));
        let _ = std::fs::remove_dir_all(dir);
    }

    /// Max, Mittel and Min of an area as (max, avg, min).
    fn area_step(app: &mut ThermoApp, v: (f32, f32, f32), at: Instant) {
        app.tools[0].reading = Reading { value: v.0, max: v.0, avg: v.1, min: v.2, ..Default::default() };
        app.alarm_tick(at);
    }

    fn area_app(name: &str) -> (ThermoApp, PathBuf) {
        let (mut app, dir) = alarm_app(name);
        app.tools[0].shape = Shape::Area { x0: 10.0, y0: 10.0, x1: 20.0, y1: 20.0 };
        app.tools[0].name = "Wand".into();
        (app, dir)
    }

    #[test]
    fn each_limit_watches_the_value_chosen_for_it() {
        for (metric, name) in [(Metric::Max, "Max"), (Metric::Avg, "Mittel"), (Metric::Min, "Min")] {
            for over in [true, false] {
                let (mut app, dir) = area_app(&format!("kennwert_{name}_{over}"));
                let t = &mut app.tools[0];
                (t.hi_on, t.lo_on) = (over, !over);
                (t.hi, t.lo) = (50.0, 50.0);
                *if over { &mut t.hi_metric } else { &mut t.lo_metric } = metric;
                let t0 = Instant::now();
                // all values fine, except the ones that do not count
                let (good, bad) = if over { (45.0, 57.0) } else { (57.0, 45.0) };
                let set = |v: f32, others: f32| {
                    let f = |m: Metric| if m == metric { v } else { others };
                    (f(Metric::Max), f(Metric::Avg), f(Metric::Min))
                };
                area_step(&mut app, set(good, bad), t0);
                assert_eq!(app.alarms.list.len(), 0, "{name} {over}");
                area_step(&mut app, set(bad, good), t0 + Duration::from_secs(1));
                assert_eq!(app.alarms.open(), 1, "{name} {over}");
                let a = &app.alarms.list[0];
                assert_eq!((a.over, a.peak), (over, 1.0 * bad));
                assert_eq!(a.limit_text(TempUnit::Celsius), format!("{name} {} 50,0 °C", if over { "über" } else { "unter" }));
                let _ = std::fs::remove_dir_all(dir);
            }
        }
    }

    #[test]
    fn both_limits_can_be_exceeded_at_once() {
        let (mut app, dir) = area_app("beide_grenzen");
        app.alarms.log = true;
        let t = &mut app.tools[0];
        (t.lo_on, t.lo, t.lo_metric) = (true, 10.0, Metric::Min);
        let t0 = Instant::now();
        let at = |s: u64| t0 + Duration::from_secs(s);
        area_step(&mut app, (60.0, 30.0, 5.0), at(0));
        area_step(&mut app, (70.0, 30.0, 2.0), at(1));
        assert_eq!(app.alarms.open(), 2);
        // one ends after its pause, the other goes on
        area_step(&mut app, (40.0, 30.0, 3.0), at(3));
        assert_eq!(app.alarms.open(), 1);
        // another value is chosen while the alarm lasts: a new alarm, no mixed peak
        app.tools[0].lo_metric = Metric::Avg;
        area_step(&mut app, (40.0, 8.0, 3.0), at(4));
        assert_eq!((app.alarms.open(), app.alarms.list.len()), (1, 3));
        let file = app.alarms.file.clone().unwrap();
        app.stop_source();
        let text = std::fs::read_to_string(file).unwrap();
        for part in [";1,0;Wand;über;50,00;70,00;", ";3,0;Wand;Min unter;10,00;2,00;", ";0,0;Wand;Mittel unter;10,00;8,00;"] {
            assert!(text.contains(part), "{part} fehlt: {text}");
        }
        let _ = std::fs::remove_dir_all(dir);
    }

    /// Short spikes are ignored; begin, duration and peak include the waiting time.
    #[test]
    fn alarm_only_after_the_waiting_time() {
        let (mut app, dir) = alarm_app("wartezeit");
        app.alarms.log = true;
        app.tools[0].hi_wait = 3.0;
        let t0 = Instant::now();
        let at = |s: f64| t0 + Duration::from_secs_f64(s);
        for (s, v) in [(0.0, 60.0), (1.0, 60.0), (2.9, 60.0), (3.0, 40.0), (3.1, 60.0), (6.0, 90.0), (6.05, 55.0)] {
            step(&mut app, v, at(s));
            app.read_tools();
            app.tools[0].reading = Reading::one(v);
            assert_eq!(app.alarms.list.len(), 0, "nach {s} s");
            assert!(!app.tools[0].in_alarm);
        }
        assert!(app.alarms.file.is_none() && app.alarms.beeps == 0);
        step(&mut app, 56.0, at(6.2));
        assert_eq!((app.alarms.open(), app.alarms.beeps), (1, 1));
        let a = &app.alarms.list[0];
        assert!((a.seconds - 3.1).abs() < 0.01 && a.peak == 90.0, "{} s, {}", a.seconds, a.peak);
        // running: short dips belong to it as before, and the next alarm waits again
        step(&mut app, 40.0, at(6.7));
        step(&mut app, 57.0, at(7.1));
        step(&mut app, 40.0, at(8.2));
        assert_eq!(app.alarms.open(), 0);
        assert!((app.alarms.list[0].seconds - 4.0).abs() < 0.01);
        step(&mut app, 60.0, at(9.0));
        assert_eq!(app.alarms.list.len(), 1);
        // no pictures for a while: the time starts again
        step(&mut app, 60.0, at(20.0));
        assert_eq!(app.alarms.list.len(), 1);
        step(&mut app, 60.0, at(23.0));
        assert_eq!(app.alarms.list.len(), 2);
        let _ = std::fs::remove_dir_all(dir);
    }

    /// Both limits wait for themselves, and display and web page follow the alarm.
    #[test]
    fn waiting_time_in_the_display() {
        let (mut app, dir) = area_app("wartezeit_anzeige");
        let ctx = app.egui_ctx.clone();
        app.noise_filter = 0;
        let r = { app.incoming(picture()); app.process(&ctx); app.tools[0].reading };
        app.alarms.list.clear();
        let t = &mut app.tools[0];
        (t.hi, t.hi_wait) = (r.max - 1.0, 5.0);
        (t.lo_on, t.lo, t.lo_metric) = (true, r.min + 1.0, Metric::Min);
        app.read_tools();
        assert_eq!(app.tools[0].sides, [false, true], "nur die Grenze ohne Wartezeit");
        let t0 = Instant::now();
        app.alarm_tick(t0);
        assert_eq!((app.alarms.open(), app.alarms.list[0].over), (1, false));
        let text = app.tools[0].alarm_text(TempUnit::Celsius);
        assert!(text.contains("unter") && !text.contains("über"), "{text}");
        app.alarm_tick(t0 + Duration::from_secs(3));
        app.alarm_tick(t0 + Duration::from_secs(5));
        app.read_tools();
        assert_eq!((app.alarms.open(), app.tools[0].sides), (2, [true, true]));
        assert!(app.tools[0].alarm_text(TempUnit::Celsius).contains("über"));
        let _ = std::fs::remove_dir_all(dir);
    }

    /// Limits set crosswise on the same value gave one alarm and still do.
    #[test]
    fn unchanged_settings_alarm_as_before() {
        let (mut app, dir) = area_app("wie_bisher");
        let t = &mut app.tools[0];
        assert!(t.hi_metric == Metric::Max && t.lo_metric == Metric::Max, "Vorgabe");
        (t.hi, t.lo_on, t.lo) = (20.0, true, 40.0);
        let t0 = Instant::now();
        area_step(&mut app, (30.0, 10.0, 5.0), t0);
        assert_eq!((app.alarms.list.len(), app.alarms.list[0].over), (1, true));
        area_step(&mut app, (15.0, 10.0, 5.0), t0 + Duration::from_millis(100));
        assert_eq!((app.alarms.list.len(), app.alarms.open(), app.alarms.list[1].over), (2, 1, false), "die andere Seite beendet sofort");
        // the minimum alone does not count
        (app.tools[0].hi, app.tools[0].lo) = (50.0, 12.0);
        area_step(&mut app, (15.0, 10.0, 5.0), t0 + Duration::from_secs(5));
        assert_eq!(app.alarms.open(), 0);
        let _ = std::fs::remove_dir_all(dir);
    }
}

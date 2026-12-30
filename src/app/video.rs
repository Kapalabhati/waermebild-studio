//! Pictures with everything burnt in, and the video made of them.
//!
//! A picture for the video is only put together here: colours, marks and finished texts. The
//! drawing takes much longer and happens in the threads of `VideoRecorder`, so that the video
//! gets every picture measured, also while the window is busy.

use super::*;
use crate::overlay::annotated_size;
use crate::record::Shot;

/// When a video is stopped, the window waits this long for the rest before it goes on alone.
const CLOSING: Duration = Duration::from_millis(300);

/// Size and lettering of a picture to be saved.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct CapLook {
    pub scale: u32,
    /// measuring tools and marks
    pub marks: bool,
    pub labels: bool,
    pub bar: bool,
    pub info: bool,
}

/// Everything needed to draw a picture later, whatever changes meanwhile.
pub struct Capture {
    w: usize,
    h: usize,
    look: CapLook,
    colors: Vec<Color32>,
    marks: Vec<Mark>,
    labels: Vec<Label>,
    lut: Vec<Color32>,
    lo: f32,
    hi: f32,
    unit: &'static str,
    comma: bool,
    info: Option<[String; 3]>,
}

impl CapLook {
    /// Size of the finished picture.
    pub fn size(&self, (w, h): (usize, usize)) -> (u32, u32) {
        let s = self.scale.max(1);
        annotated_size((w as u32 * s, h as u32 * s), font_px(s), self.bar, self.info)
    }
}

impl Capture {
    /// Memory it needs, roughly.
    fn bytes(&self) -> usize {
        (self.colors.len() + self.lut.len()) * std::mem::size_of::<Color32>() + 8192
    }

    pub fn draw(self) -> image::RgbImage {
        let s = self.look.scale.max(1);
        let base = render_rgb(&self.colors, self.w, self.h, s, &self.marks, None);
        let scale = self.look.bar.then_some(ColorScale { lut: &self.lut, lo: self.lo, hi: self.hi, unit: self.unit, comma: self.comma });
        annotate(base, font_px(s), &Annotations { labels: self.labels, scale, info: self.info })
    }
}

/// Table of values beside a running video. The lines are written together with the pictures.
pub struct VideoTable {
    pub path: PathBuf,
    ids: Columns,
}

/// The video being recorded, and stopped ones whose last pictures are still being written.
#[derive(Default)]
pub struct Videos {
    /// chosen when the recording began
    look: Option<CapLook>,
    /// told that pictures are left out
    told: bool,
    ending: Vec<(VideoRecorder, Option<PathBuf>)>,
}

impl Videos {
    pub fn files(&self) -> Vec<PathBuf> {
        self.ending.iter().flat_map(|(v, table)| v.parts().into_iter().chain(table.clone())).collect()
    }

    /// Pictures of stopped videos that are not written yet; `None` = there are no such videos.
    pub fn left(&self) -> Option<usize> {
        (!self.ending.is_empty()).then(|| self.ending.iter().map(|v| v.0.left()).sum())
    }
}

impl ThermoApp {
    /// Lettering as chosen now.
    pub(super) fn look(&self, scale: u32, marks: bool) -> CapLook {
        CapLook { scale, marks, labels: marks && self.cap_labels, bar: self.cap_scale, info: self.cap_info }
    }

    /// Picture for saving: colours, marks and (if switched on) value labels,
    /// colour scale with temperatures and an info strip with date and time.
    pub(super) fn render_capture(&self, scale: u32, with_marks: bool) -> image::RgbImage {
        self.capture(self.look(scale, with_marks), self.picture_time()).draw()
    }

    pub(super) fn capture(&self, look: CapLook, time: chrono::DateTime<chrono::Local>) -> Capture {
        let (w, h) = self.frame_size();
        let sf = look.scale.max(1) as f32;
        let u = self.unit;
        let at = |x: f32, y: f32| ((x + 0.5) * sf, (y + 0.5) * sf);
        let mut labels = Vec::new();
        if look.labels {
            for t in &self.tools {
                let text = tool_label(t, u);
                let (x, y, anchor) = match t.shape {
                    Shape::Spot { x, y } => {
                        let (a, b) = at(x, y);
                        (a, b, Anchor::Point)
                    }
                    Shape::Line { x0, y0, .. } => {
                        let (a, b) = at(x0, y0);
                        (a, b, Anchor::Point)
                    }
                    Shape::Delta { .. } => {
                        let Some((x, y)) = self.delta_middle(t) else { continue };
                        let (a, b) = at(x, y);
                        (a, b, Anchor::Point)
                    }
                    _ => {
                        let (x0, y0, _, _) = t.shape.bbox();
                        (x0.max(0.0) * sf, y0.max(0.0) * sf, Anchor::Corner)
                    }
                };
                labels.push(Label { x, y, anchor, text, color: t.color });
            }
            if self.show_center {
                let (a, b) = at((w / 2) as f32, (h / 2) as f32);
                labels.push(Label { x: a, y: b, anchor: Anchor::Point, text: trf!("Mitte {t}", t = fmt_t(self.stats.center, u)), color: Color32::WHITE });
            }
            if self.show_max && self.stats.max.is_finite() {
                let (a, b) = at(self.stats.max_pos.0 as f32, self.stats.max_pos.1 as f32);
                labels.push(Label { x: a, y: b, anchor: Anchor::Point, text: trf!("Max {t}", t = fmt_t(self.stats.max, u)), color: HOT });
            }
            if self.show_min && self.stats.min.is_finite() {
                let (a, b) = at(self.stats.min_pos.0 as f32, self.stats.min_pos.1 as f32);
                labels.push(Label { x: a, y: b, anchor: Anchor::Point, text: trf!("Min {t}", t = fmt_t(self.stats.min, u)), color: COLD });
            }
        }
        let info = look.info.then(|| {
            let when = date_time(time).replacen(' ', "  ", 1);
            let mut right = format!("ε {}", fmt_num(self.emission.emissivity, 2));
            if self.iso_on {
                right = trf!("Isotherme {iso}   {eps}", iso = self.iso_text(), eps = right);
            }
            let st = trf!("Max {max}   Min {min}   Mitte {center}   Ø {avg}", max = fmt_t(self.stats.max, u), min = fmt_t(self.stats.min, u), center = fmt_t(self.stats.center, u), avg = fmt_t(self.stats.mean, u));
            [when, right, st]
        });
        Capture {
            w,
            h,
            look,
            colors: self.colors.clone(),
            marks: if look.marks { self.marks() } else { Vec::new() },
            labels,
            lut: self.view_lut.clone(),
            lo: u.from_c(self.cur_lo),
            hi: u.from_c(self.cur_hi),
            unit: u.label(),
            comma: lang::lang() == lang::Lang::De,
            info,
        }
    }

    /// The picture on display, for a video.
    pub(super) fn shot(&self, look: CapLook, at: Instant, time: chrono::DateTime<chrono::Local>, row: Vec<String>) -> Shot {
        let c = self.capture(look, time);
        Shot { at, bytes: c.bytes(), draw: Box::new(move || c.draw()), row }
    }

    /// Hands the picture just measured to the video, with its line of values.
    pub(super) fn video_picture(&mut self) {
        let (Some(v), Some(look)) = (&self.video, self.videos.look) else { return };
        let at = self.measured_at();
        if at < v.started || self.waits_for_live(v.started) {
            return; // was waiting when the recording began, or belongs to an opened file
        }
        if look.size(self.frame_size()) != v.size {
            self.stop_video();
            return self.log(tr("Video beendet: Bildgröße geändert"));
        }
        let time = self.picture_time();
        let row = self.video_csv.as_ref().map(|t| self.csv_row(&t.ids, v.started)).unwrap_or_default();
        let shot = self.shot(look, at, time, row);
        let Some(v) = &mut self.video else { return };
        match v.push(shot) {
            Ok(()) if v.dropped > 0 && !self.videos.told => {
                self.videos.told = true;
                self.alert(tr("Der PC zeichnet das Video zu langsam: Einzelne Bilder werden ausgelassen, dort bleibt das vorige stehen. Zeiten und Messwerte stimmen weiter. Eine kleinere Videogröße hilft."));
            }
            Ok(()) => {}
            Err(e) => {
                self.video = None;
                self.video_csv = None;
                self.alert(trf!("Video-Aufnahme abgebrochen: {e}", e = e));
            }
        }
    }

    pub(super) fn toggle_video(&mut self) {
        if self.video.is_some() {
            self.stop_video();
            return;
        }
        let dir = match self.recording_dir() {
            Ok(d) => d,
            Err(e) => return self.alert(e),
        };
        let look = self.look(self.video_scale, true);
        let size = look.size(self.frame_size());
        let base = free_base(&dir, &timestamp_name("video"), &[".avi", "_messwerte.csv"]);
        let path = dir.join(format!("{base}.avi"));
        match VideoRecorder::start(path.clone(), size.0, size.1) {
            Ok(mut v) => {
                self.log(trf!("Video-Aufnahme gestartet: {path}", path = path.display()));
                if self.video_with_csv {
                    let ids = self.csv_ids();
                    let header = self.csv_header(&ids);
                    let path = dir.join(format!("{base}_messwerte.csv"));
                    match CsvLogger::create(path.clone(), &header, &ids.style) {
                        Ok(l) => {
                            v.add_table(l, ids.style);
                            self.video_csv = Some(VideoTable { path, ids });
                        }
                        Err(e) => self.log(trf!("Messwert-Datei: {e}", e = e)),
                    }
                }
                self.video = Some(v);
                (self.videos.look, self.videos.told) = (Some(look), false);
            }
            Err(e) => self.alert(trf!("Video fehlgeschlagen: {e}", e = e)),
        }
    }

    /// Ends the recording. Pictures still waiting are written in the background if that takes
    /// longer than a moment.
    pub(super) fn stop_video(&mut self) {
        let Some(mut v) = self.video.take() else { return };
        v.close();
        let table = self.video_csv.take().map(|t| t.path);
        let begin = Instant::now();
        while !v.is_finished() && begin.elapsed() < CLOSING {
            std::thread::sleep(Duration::from_millis(2));
        }
        if !v.is_finished() {
            self.log(trf!("Video gestoppt, es wird noch fertig geschrieben ({frames})", frames = lang::pictures(v.left())));
        }
        self.videos.ending.push((v, table));
        self.video_tick();
    }

    /// Tells about stopped videos that are written now, and about a table that failed.
    pub(super) fn video_tick(&mut self) {
        if let Some(e) = self.video.as_ref().and_then(|v| v.table_error()) {
            self.video_csv = None;
            self.alert(trf!("Messwerte zum Video abgebrochen: {e}", e = e));
        }
        while let Some(i) = self.videos.ending.iter().position(|v| v.0.is_finished()) {
            let (v, _) = self.videos.ending.remove(i);
            self.video_done(v);
        }
        if !self.videos.ending.is_empty() {
            self.egui_ctx.request_repaint_after(Duration::from_millis(200));
        }
    }

    /// Waits until all videos are written.
    pub(super) fn finish_videos(&mut self) {
        self.stop_video();
        for (v, _) in std::mem::take(&mut self.videos.ending) {
            self.video_done(v);
        }
    }

    fn video_done(&mut self, mut v: VideoRecorder) {
        let result = v.end();
        let parts = v.parts();
        match result {
            Ok(()) => {
                let first = parts.first().map(|p| p.display().to_string()).unwrap_or_default();
                self.log(if parts.len() > 1 {
                    trf!("Video gespeichert ({frames} in {parts} Teilen): {path}", frames = lang::pictures(v.frames), parts = parts.len(), path = first)
                } else {
                    trf!("Video gespeichert ({frames}): {path}", frames = lang::pictures(v.frames), path = first)
                });
                if v.dropped > 0 {
                    self.log(trf!("{dropped} ausgelassen, weil der PC nicht nachkam", dropped = lang::pictures(v.dropped)));
                }
            }
            Err(e) => self.alert(trf!("Video-Fehler: {e}", e = e)),
        }
        if let Some(e) = v.table_error() {
            self.alert(trf!("Messwerte zum Video unvollständig: {e}", e = e));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{measuring_app, picture};
    use super::*;
    use crate::record::tests::avi_pictures;

    /// Picture `i` of a series in which every one is different.
    fn numbered(i: usize) -> ThermalFrame {
        let mut f = picture();
        let w = f.w;
        for y in 0..20 {
            f.raw[(30 + y) * w + i % 200..][..40].fill(26_000 + 10 * i as u16);
        }
        f
    }

    fn jpeg(img: &image::RgbImage) -> Vec<u8> {
        let mut jpg = Vec::new();
        let enc = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpg, 88);
        img.write_with_encoder(enc).unwrap();
        jpg
    }

    fn table(p: &std::path::Path) -> Vec<Vec<String>> {
        std::fs::read_to_string(p).unwrap().lines().skip(1).map(|l| l.split(';').map(String::from).collect()).collect()
    }

    /// Starts a video whose first picture was taken at `base`.
    fn record_from(app: &mut ThermoApp, base: Instant) -> (PathBuf, PathBuf) {
        app.toggle_video();
        let v = app.video.as_mut().unwrap();
        v.started = base;
        (v.parts()[0].clone(), app.video_csv.as_ref().unwrap().path.clone())
    }

    /// Pictures that arrive while the window is busy are all in the video, drawn exactly like a
    /// photo of that moment, with their own values and at the right speed.
    #[test]
    fn busy_window_loses_no_picture() {
        const N: usize = 40;
        let (mut app, dir) = measuring_app("video_alle");
        let ctx = app.egui_ctx.clone();
        (app.cap_info, app.video_scale) = (false, 2); // the time of day has a test of its own
        // drawn one by one, as the window did it
        let begin = (app.cur_lo, app.cur_hi);
        let want: Vec<Vec<u8>> = (0..N)
            .map(|i| {
                app.incoming(numbered(i));
                app.process(&ctx);
                jpeg(&app.render_capture(2, true))
            })
            .collect();
        (app.cur_lo, app.cur_hi) = begin;
        let base = Instant::now() - Duration::from_millis(40 * N as u64);
        let (avi, csv) = record_from(&mut app, base);
        let (tx, rx) = std::sync::mpsc::channel();
        app.worker.rx = rx;
        // one from before the recording, then all at once
        tx.send(CamMsg::Frame(picture(), base - Duration::from_millis(5))).unwrap();
        for i in 0..N {
            tx.send(CamMsg::Frame(numbered(i), base + Duration::from_millis(40 * i as u64))).unwrap();
        }
        // the picture before it moves the colours a little: start again from the same range
        app.camera_msg(app.worker.rx.recv().unwrap());
        app.process(&ctx);
        assert_eq!(app.video.as_ref().unwrap().frames, 0);
        (app.cur_lo, app.cur_hi) = begin;
        loop {
            app.poll_sources(&ctx);
            app.process(&ctx);
            if !app.behind {
                break;
            }
        }
        app.finish_videos();
        assert!(app.notice.is_none(), "{:?}", app.notice);
        let (fps, got) = avi_pictures(&avi);
        assert_eq!(got.len(), N);
        for (i, (got, want)) in got.iter().zip(&want).enumerate() {
            assert!(got == want, "Bild {i} sieht anders aus");
        }
        assert!((fps - 25.0).abs() < 0.01, "{fps}");
        let rows = table(&csv);
        assert_eq!(rows.iter().map(|r| r[1].parse::<usize>().unwrap()).collect::<Vec<_>>(), (0..N).map(|i| i * 40).collect::<Vec<_>>());
        let max: Vec<f32> = rows.iter().map(|r| r[2].replace(',', ".").parse().unwrap()).collect();
        assert!(max.windows(2).all(|m| m[1] > m[0]), "jede Zeile gehört zu ihrem Bild: {max:?}");
        let _ = std::fs::remove_dir_all(dir);
    }

    /// The time in the picture is the one in its line of the table, not that of the drawing.
    #[test]
    fn time_in_the_picture_is_when_it_was_taken() {
        let (mut app, dir) = measuring_app("video_zeit");
        let at = Instant::now() - Duration::from_secs(30);
        let (avi, csv) = record_from(&mut app, at);
        app.incoming_at(picture(), at);
        app.measure_waiting();
        let row = app.csv_row(&app.csv_ids(), at)[0].clone();
        let time = chrono::NaiveDateTime::parse_from_str(&row, "%Y-%m-%d %H:%M:%S%.f").unwrap().and_local_timezone(chrono::Local).unwrap();
        let want = [-1, 0, 1].map(|ms| jpeg(&app.capture(app.look(3, true), time + chrono::Duration::milliseconds(ms)).draw()));
        app.finish_videos();
        assert!(want.contains(&avi_pictures(&avi).1[0]));
        assert_eq!(table(&csv)[0][0][..18], row[..18]);
        let _ = std::fs::remove_dir_all(dir);
    }

    /// Whatever is switched during a recording: the video goes on in its size and lettering.
    /// Only another shape of the picture ends it, with everything so far.
    #[test]
    fn settings_change_during_the_recording() {
        let (mut app, dir) = measuring_app("video_einstellungen");
        let ctx = app.egui_ctx.clone();
        let base = Instant::now();
        let (avi, csv) = record_from(&mut app, base);
        let feed = |app: &mut ThermoApp, i: usize| {
            app.incoming_at(numbered(i), base + Duration::from_millis(40 * i as u64));
            app.process(&ctx);
        };
        feed(&mut app, 0);
        (app.video_scale, app.cap_info, app.cap_scale, app.cap_labels) = (1, false, false, false);
        feed(&mut app, 1);
        (app.palette, app.unit, app.csv_german) = (Palette::ALL[3], TempUnit::Fahrenheit, false);
        app.lang = LangChoice::En;
        app.use_language();
        feed(&mut app, 2);
        app.remove_tool(app.tools[0].id);
        app.emission.emissivity = 0.5;
        feed(&mut app, 3);
        app.flip_h = true;
        app.set_frozen(true);
        feed(&mut app, 4);
        app.lang = LangChoice::De;
        app.use_language();
        app.reset_settings();
        app.set_frozen(false);
        feed(&mut app, 5);
        assert!(app.video.is_some() && app.notice.is_none(), "{:?}", app.notice);
        app.rotation = 1;
        feed(&mut app, 6);
        assert!(app.video.is_none() && app.video_csv.is_none());
        app.finish_videos();
        assert!(app.events.iter().any(|e| e.contains("Bildgröße geändert")));
        let pictures: Vec<_> = avi_pictures(&avi).1.iter().map(|j| image::load_from_memory(j).unwrap().to_rgb8()).collect();
        assert_eq!(pictures.len(), 6);
        assert!(pictures.iter().all(|p| p.dimensions() == (867, 633)));
        let rows = table(&csv);
        assert_eq!(rows.len(), 6);
        assert!(rows.iter().all(|r| r.len() == rows[0].len()), "auch nach dem Löschen eines Werkzeugs");
        // the next recording takes the new settings
        (app.rotation, app.video_scale) = (0, 1);
        app.incoming(picture());
        app.process(&ctx);
        app.toggle_video();
        assert_eq!(app.video.as_ref().unwrap().size.0, app.look(1, true).size((256, 192)).0);
        app.finish_videos();
        let _ = std::fs::remove_dir_all(dir);
    }

    /// A computer that cannot keep up: the user is told, picture n and line n still belong
    /// together, and stopping does not hold up the window.
    #[test]
    fn too_slow_is_told_and_stopping_does_not_wait() {
        const N: usize = 90;
        let (mut app, dir) = measuring_app("video_langsam");
        app.video_scale = 4;
        let base = Instant::now() - Duration::from_millis(40 * N as u64);
        let (avi, csv) = record_from(&mut app, base);
        app.video.as_mut().unwrap().limit = 40 * 210_000;
        let pictures: Vec<_> = (0..N).map(numbered).collect();
        for (i, f) in pictures.into_iter().enumerate() {
            app.incoming_at(f, base + Duration::from_millis(40 * i as u64));
            app.measure_waiting();
        }
        let dropped = app.video.as_ref().unwrap().dropped;
        assert!((1..=N as u64 - 40).contains(&dropped), "{dropped}");
        assert!(app.notice.take().unwrap().contains("zu langsam"));
        let begin = Instant::now();
        app.stop_video();
        assert!(begin.elapsed() < Duration::from_secs(2));
        if app.videos.left().is_some() {
            assert!(app.open_recordings().contains(&avi) && app.open_recordings().contains(&csv), "noch nicht fertig, also noch geschützt");
        }
        // the next one can begin meanwhile
        app.toggle_video();
        app.incoming(picture());
        app.measure_waiting();
        let second = app.video.as_ref().unwrap().parts()[0].clone();
        app.finish_videos();
        assert!(app.open_recordings().is_empty() && app.notice.is_none(), "{:?}", app.notice);
        let (fps, pictures) = avi_pictures(&avi);
        assert_eq!((pictures.len(), table(&csv).len()), (N, N));
        assert_eq!(pictures.windows(2).filter(|p| p[0] == p[1]).count() as u64, dropped, "dort steht das vorige Bild");
        assert!((fps - 25.0).abs() < 0.01, "{fps}");
        assert_eq!(avi_pictures(&second).1.len(), 1);
        let _ = std::fs::remove_dir_all(dir);
    }
}

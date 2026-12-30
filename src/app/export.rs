//! An opened recording as a video or as single pictures.

use super::video::CapLook;
use super::*;

/// Time spent per window refresh, so the program stays usable meanwhile.
const SLICE: Duration = Duration::from_millis(120);

enum Out {
    Video(VideoRecorder, PathBuf),
    Pictures(PathBuf),
}

pub struct Export {
    out: Out,
    /// size and lettering chosen at the beginning
    look: CapLook,
    next: usize,
    step: usize,
    total: usize,
    written: usize,
    unreadable: usize,
    /// picture shown before
    back: usize,
}

impl Export {
    pub fn percent(&self) -> usize {
        self.next.min(self.total) * 100 / self.total.max(1)
    }
}

pub struct ExportForm {
    /// pictures per second; 0 = as recorded
    fps: f32,
    step: usize,
}

impl Default for ExportForm {
    fn default() -> Self {
        Self { fps: 0.0, step: 1 }
    }
}

/// Pictures per second as recorded, limited to what players can show.
fn natural_fps(frames: usize, duration_ms: f64) -> f64 {
    if frames < 2 || duration_ms <= 0.0 {
        return 25.0;
    }
    ((frames - 1) as f64 * 1000.0 / duration_ms).clamp(1.0, 60.0)
}

impl ThermoApp {
    pub(super) fn export_files(&self) -> Vec<PathBuf> {
        match self.export.as_ref().map(|e| &e.out) {
            Some(Out::Video(v, _)) => v.parts(),
            _ => Vec::new(),
        }
    }

    pub(super) fn start_export(&mut self, video: bool) {
        if self.export.is_some() {
            return;
        }
        let Source::Playback(pb) = &mut self.source else { return };
        pb.playing = false;
        let (total, back, ms) = (pb.store.frames(), pb.index, pb.store.duration_ms());
        let step = self.export_form.step.clamp(1, total.max(1));
        // leaving pictures out must not change the speed
        let fps = if self.export_form.fps > 0.0 { self.export_form.fps as f64 } else { natural_fps(total.div_ceil(step), ms) };
        let dir = match self.recording_dir() {
            Ok(d) => d,
            Err(e) => return self.alert(e),
        };
        self.seek_playback(0);
        self.new_frame = false;
        self.evaluate(true);
        let look = if video { self.look(self.video_scale, true) } else { self.look(self.photo_scale, self.photo_marks) };
        let out = if video {
            let size = look.size(self.frame_size());
            let p = dir.join(format!("{}.avi", free_base(&dir, &timestamp_name("aufnahme"), &[".avi"])));
            VideoRecorder::start_fixed(p.clone(), size.0, size.1, fps).map(|v| Out::Video(v, p))
        } else {
            let p = dir.join(free_base(&dir, &timestamp_name("bilder"), &[""]));
            std::fs::create_dir_all(&p).map_err(|e| e.to_string()).map(|_| Out::Pictures(p))
        };
        match out {
            Ok(out) => {
                self.log(trf!("Ausgabe gestartet: {frames}", frames = lang::pictures(total.div_ceil(step))));
                self.export = Some(Export { out, look, next: 0, step, total, written: 0, unreadable: 0, back });
            }
            Err(e) => {
                self.seek_playback(back);
                self.alert(trf!("Ausgabe nicht möglich: {e}", e = e));
            }
        }
    }

    pub(super) fn export_tick(&mut self, ctx: &egui::Context) {
        let begin = Instant::now();
        while let Some(mut x) = self.export.take() {
            if x.next >= x.total {
                return self.end_export(x, None);
            }
            if let Err(e) = self.export_one(&mut x) {
                return self.end_export(x, Some(e));
            }
            x.next += x.step;
            self.export = Some(x);
            if begin.elapsed() >= SLICE {
                ctx.request_repaint();
                return;
            }
        }
    }

    fn export_one(&mut self, x: &mut Export) -> Result<(), String> {
        let read = match &mut self.source {
            Source::Playback(pb) => pb.store.read(x.next).map(|(t, f)| {
                (pb.index, pb.pos_ms, pb.shown_ms, pb.playing) = (x.next, t, t, false);
                f
            }),
            _ => return Err(tr("die Aufnahme wurde geschlossen").into()),
        };
        let Ok(f) = read else {
            x.unreadable += 1;
            return Ok(());
        };
        self.frozen = false; // a stopped picture would otherwise be written again and again
        self.incoming_from_file(f);
        self.new_frame = false; // no photos or logs from exported pictures
        self.evaluate(true);
        let dir = match &x.out {
            Out::Video(_, p) => p.parent().map(PathBuf::from).unwrap_or_default(),
            Out::Pictures(p) => p.clone(),
        };
        if x.written % 50 == 0 && free_space(&dir).is_some_and(|f| f < DISK_STOP) {
            return Err(tr("Datenträger fast voll").into());
        }
        match &mut x.out {
            Out::Video(v, _) => {
                if x.look.size(self.frame_size()) != v.size {
                    return Err(tr("Bildgröße geändert").into());
                }
                v.push_wait(self.shot(x.look, Instant::now(), self.picture_time(), Vec::new()))?;
            }
            Out::Pictures(p) => save_png(&self.capture(x.look, self.picture_time()).draw(), &p.join(format!("bild_{:06}.png", x.next + 1)))?,
        }
        x.written += 1;
        Ok(())
    }

    fn end_export(&mut self, x: Export, stopped: Option<String>) {
        let (path, closed) = match x.out {
            Out::Video(mut v, p) => (p, v.end()),
            Out::Pictures(p) => (p, Ok(())),
        };
        self.seek_playback(x.back);
        let mut msg = trf!("{frames} ausgegeben: {path}", frames = lang::pictures(x.written), path = path.display());
        if x.unreadable > 0 {
            msg.push_str(&trf!(" ({n} nicht lesbar)", n = x.unreadable));
        }
        match closed.err().or(stopped) {
            None if x.unreadable == 0 => self.log(msg),
            None => self.alert(msg),
            Some(e) => self.alert(trf!("Ausgabe abgebrochen: {e} – {msg}", e = e, msg = msg)),
        }
    }

    /// Ends a running export; what was written stays usable.
    pub(super) fn cancel_export(&mut self, why: &str) {
        if let Some(x) = self.export.take() {
            self.end_export(x, Some(why.to_string()));
        }
    }

    pub(super) fn export_ui(&mut self, ui: &mut egui::Ui) {
        let Source::Playback(pb) = &self.source else { return };
        let (n, ms) = (pb.store.frames(), pb.store.duration_ms());
        section(ui, tr("🎬 Geöffnete Aufnahme ausgeben"));
        if let Some(x) = &self.export {
            ui.add(egui::ProgressBar::new(x.next as f32 / x.total.max(1) as f32).text(trf!("Bild {n} von {total}", n = x.next.min(x.total), total = x.total)));
            if ui.button(tr("Abbrechen")).clicked() {
                self.cancel_export(tr("vom Benutzer"));
            }
            return;
        }
        ui.horizontal(|ui| {
            ui.label(tr("jedes"));
            let unit = lang::nth_picture(self.export_form.step);
            ui.add(egui::DragValue::new(&mut self.export_form.step).speed(0.1).range(1..=n.max(1)).suffix(unit));
            ui.label(tr("Bilder/s"));
            let auto = natural_fps(n.div_ceil(self.export_form.step.max(1)), ms);
            ui.add(egui::DragValue::new(&mut self.export_form.fps).speed(0.2).range(0.0..=60.0).custom_formatter(move |v, _| {
                if v <= 0.0 { trf!("wie aufgenommen ({fps})", fps = fmt_num(auto as f32, 1)) } else { fmt_num(v as f32, 1) }
            }))
            .on_hover_text(tr("0 = so schnell wie aufgenommen (mindestens 1, höchstens 60)"));
        });
        ui.horizontal(|ui| {
            if ui.button(tr("Als Video (.avi)")).clicked() {
                self.start_export(true);
            }
            if ui.button(tr("Als Einzelbilder (.png)")).clicked() {
                self.start_export(false);
            }
        });
        ui.label(RichText::new(tr("Mit den jetzigen Farben, Messwerkzeugen und Emissionswerten. Größe und Beschriftung wie unten bei Video und Foto; die Uhrzeit im Bild ist die der Aufnahme.")).color(colors().muted).small());
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{picture, test_app};
    use super::*;

    #[test]
    fn natural_speed() {
        assert!((natural_fps(26, 1000.0) - 25.0).abs() < 1e-9);
        assert_eq!(natural_fps(10, 600_000.0), 1.0);
        assert_eq!(natural_fps(1, 0.0), 25.0);
    }

    #[test]
    fn whole_recording_as_video_and_pictures() {
        let (mut app, _cmds, dir) = test_app("ausgabe");
        app.source = Source::Camera("Testkamera".into());
        app.incoming(picture());
        app.toggle_raw();
        let raw = app.raw_rec.as_ref().unwrap().path.clone();
        for _ in 0..120 {
            app.incoming(picture()); // more pictures than fit into the queue
        }
        app.toggle_raw();
        app.open_paths(vec![raw]);
        app.offer = None;
        app.seek_playback(7);
        app.export_form.fps = 10.0;
        app.start_export(true);
        let file = app.export_files()[0].clone();
        let ctx = app.egui_ctx.clone();
        while app.export.is_some() {
            app.export_tick(&ctx);
        }
        assert!(app.notice.is_none(), "{:?}", app.notice);
        let avi = std::fs::read(&file).unwrap();
        // main header: microseconds per picture and number of pictures
        let at = avi.windows(4).position(|w| w == b"avih").unwrap() + 8;
        let n = |o: usize| u32::from_le_bytes(avi[at + o..at + o + 4].try_into().unwrap());
        assert_eq!((n(0), n(16)), (100_000, 120), "kein Bild fehlt");
        let Source::Playback(pb) = &app.source else { panic!() };
        assert_eq!(pb.index, 7, "danach steht wieder das alte Bild da");

        app.export_form.step = 50;
        app.start_export(false);
        while app.export.is_some() {
            app.export_tick(&ctx);
        }
        let folder = std::fs::read_dir(dir.join("aufnahmen")).unwrap().flatten().map(|e| e.path()).find(|p| p.is_dir()).unwrap();
        let mut names: Vec<String> = std::fs::read_dir(&folder).unwrap().flatten().map(|e| e.file_name().to_string_lossy().to_string()).collect();
        names.sort();
        assert_eq!(names, ["bild_000001.png", "bild_000051.png", "bild_000101.png"]);
        // closing the recording ends an export cleanly
        app.start_export(true);
        app.stop_source();
        assert!(app.export.is_none() && app.notice.is_some());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn stopped_picture_does_not_stop_the_export() {
        let (mut app, _cmds, dir) = test_app("ausgabe_standbild");
        let raw = dir.join("a.tcraw");
        let mut w = RawWriter::create(raw.clone(), 64, 48, false).unwrap();
        for i in 0..3u16 {
            w.push(&ThermalFrame { w: 64, h: 48, raw: vec![19000 + i * 300; 64 * 48] }).unwrap();
        }
        w.finish().unwrap();
        app.open_paths(vec![raw]);
        let ctx = app.egui_ctx.clone();
        app.process(&ctx);
        (app.range_mode, app.cap_info) = (RangeMode::Manual, false);
        app.set_frozen(true);
        app.start_export(false);
        while app.export.is_some() {
            app.export_tick(&ctx);
        }
        let folder = std::fs::read_dir(dir.join("aufnahmen")).unwrap().flatten().map(|e| e.path()).find(|p| p.is_dir()).unwrap();
        let png = |n: u32| std::fs::read(folder.join(format!("bild_{n:06}.png"))).unwrap();
        assert!(png(1) != png(2) && png(2) != png(3), "jedes Bild der Aufnahme, nicht dreimal dasselbe");
        let _ = std::fs::remove_dir_all(dir);
    }
}

//! Calibration with several points: input in the tab "Emission", and which one counts.
//!
//! A calibration belongs to the camera. A recording keeps the one it was made with; while it is
//! open that one counts, and the camera's own is put aside until the live picture is back.

use super::*;
use crate::calib::{CalError, Calibration, MAX_POINTS, MIN_GAP};

/// Calibration from a settings file or the file beside a recording; without a line there was none.
pub fn read_cal(v: &mut Values, e: &mut EmissionSettings) {
    e.cal = Calibration::NONE;
    v.read("abgleich", &mut e.cal, Calibration::parse);
}

pub fn put_cal(l: &mut Lines, c: &Calibration) {
    // without points files look as always
    if !c.is_empty() {
        l.put("abgleich", c.to_text());
    }
}

/// `20,4 °C → 20,0 °C (-0,4 K)`
pub fn point_text((shown, real): (f32, f32), unit: TempUnit) -> String {
    format!("{} → {} ({})", fmt_t(shown, unit), fmt_t(real, unit), fmt_diff(real - shown, unit))
}

#[derive(Default)]
pub struct CalForm {
    /// calibration of the camera while an opened recording uses its own
    aside: Option<Calibration>,
    /// 0 = that of the camera, otherwise the number of the opened file; undoing never mixes them
    pub turn: u32,
    files: u32,
    shown: f32,
    real: f32,
    /// something was entered
    filled: bool,
}

impl ThermoApp {
    /// The calibration for the live picture; the settings keep this one.
    pub(super) fn camera_cal(&self) -> Calibration {
        self.cal.aside.unwrap_or(self.emission.cal)
    }

    /// For recordings without values of their own beside them.
    pub(super) fn saved_emission(&self) -> EmissionSettings {
        EmissionSettings { cal: self.camera_cal(), ..self.emission }
    }

    pub(super) fn reset_camera_cal(&mut self, c: Calibration) {
        self.cal.aside = self.cal.aside.map(|_| c);
    }

    fn put_in(&mut self, c: Calibration) {
        if c == self.emission.cal {
            return;
        }
        self.undo_mark();
        self.emission.cal = c;
        self.undo_here();
    }

    /// An opened file counts with the calibration it was recorded with; `None`: not known.
    pub(super) fn file_cal(&mut self, c: Option<Calibration>) {
        self.cal.aside = Some(self.emission.cal);
        self.cal.files += 1;
        self.cal.turn = self.cal.files;
        let Some(c) = c else { return };
        if c != self.emission.cal {
            self.log(if c.is_empty() {
                tr("Abgleich: Diese Aufnahme ist ohne Abgleich entstanden und wird so gezeigt").to_string()
            } else {
                trf!("Abgleich der Aufnahme übernommen ({points})", points = lang::points(c.points().len()))
            });
        }
        self.put_in(c);
    }

    /// The opened file is closed.
    pub(super) fn camera_cal_back(&mut self) {
        if let Some(c) = self.cal.aside.take() {
            self.cal.turn = 0;
            self.put_in(c);
        }
    }

    fn cal_error(&self, e: CalError) -> String {
        let t = |p: (f32, f32)| point_text(p, self.unit);
        match e {
            CalError::Full => trf!("Mehr als {n} Punkte sind nicht möglich.", n = MAX_POINTS),
            CalError::Range => tr("Das ist keine mögliche Temperatur.").into(),
            CalError::Same(s, r) => trf!("Zu nah am Punkt {p}: Angezeigte Werte müssen mindestens {gap} auseinander liegen. Zum Ändern den alten Punkt löschen.", p = t((s, r)), gap = fmt_diff(MIN_GAP, self.unit).trim_start_matches('+')),
            CalError::Reversed(s, r) => trf!("Widerspruch zum Punkt {p}: Wo mehr angezeigt wird, muss es auch wärmer sein.", p = t((s, r))),
            CalError::Steep(s, r) => trf!("Passt nicht zum Punkt {p}: Dazwischen würde sich die Abweichung zu stark ändern. Bitte beide Werte prüfen.", p = t((s, r))),
        }
    }

    pub(super) fn cal_ui(&mut self, ui: &mut egui::Ui) {
        section(ui, tr("Abgleich mit Messpunkten"));
        let u = self.unit;
        let small = |t: String| RichText::new(t).small().color(colors().muted);
        ui.label(small(tr("Mit einem Vergleichsthermometer bei verschiedenen Temperaturen messen und die Paare eintragen. Dazwischen ändert sich die Abweichung gleichmäßig, außerhalb gilt die des äußersten Punkts.").into()));
        if self.cal.aside.is_some() {
            ui.label(small(tr("Gilt für die geöffnete Aufnahme. Das Live-Bild behält seinen eigenen Abgleich.").into()));
        }
        let mut gone = None;
        for (i, p) in self.emission.cal.points().iter().enumerate() {
            ui.horizontal(|ui| {
                if ui.small_button("🗑").on_hover_text(tr("Punkt löschen")).clicked() {
                    gone = Some(i);
                }
                ui.label(point_text(*p, u));
            });
        }
        if let Some(i) = gone {
            self.undo_mark();
            self.emission.cal = self.emission.cal.without(i);
        }
        let place = self.known_place().map(|p| (p.before_cal(&self.emission), p.name));
        egui::Grid::new("cal").num_columns(2).spacing([10.0, 8.0]).show(ui, |ui| {
            ui.label(tr("Angezeigt")).on_hover_text(tr("Was das Programm ohne Abgleich zeigt, mit Emissionsgrad und Offset"));
            self.cal.filled |= ui.add(temp_dv(&mut self.cal.shown, u)).changed();
            ui.end_row();
            ui.label(tr("Wahr"));
            self.cal.filled |= ui.add(temp_dv(&mut self.cal.real, u)).on_hover_text(tr("Dort mit einem Kontaktthermometer gemessen")).changed();
            ui.end_row();
        });
        if let Some((t, name)) = place {
            let text = trf!("⌖ {name}: {t} einsetzen", name = name, t = fmt_t(t, u));
            if ui.button(text).on_hover_text(tr("Trägt den Wert der Messstelle ohne Abgleich unter „Angezeigt“ ein. Ein angeklicktes Messwerkzeug gilt statt der Bildmitte.")).clicked() {
                // as fine as it can be read
                self.cal.shown = (t * 10.0).round() / 10.0;
                self.cal.filled = true;
            }
        }
        let new = self.cal.filled.then(|| self.emission.cal.with(self.cal.shown, self.cal.real));
        ui.horizontal(|ui| {
            if ui.add_enabled(matches!(new, Some(Ok(_))), egui::Button::new(tr("Punkt hinzufügen"))).clicked() {
                if let Some(Ok(c)) = new {
                    self.undo_mark();
                    self.emission.cal = c;
                    self.log(trf!("Abgleichpunkt: {p}", p = point_text((self.cal.shown, self.cal.real), u)));
                    (self.cal.shown, self.cal.real, self.cal.filled) = (0.0, 0.0, false);
                }
            }
            if self.emission.cal.points().len() > 1 && ui.button(tr("Alle löschen")).clicked() {
                self.undo_mark();
                self.emission.cal = Calibration::NONE;
            }
        });
        if let Some(Err(e)) = new {
            ui.label(RichText::new(format!("⚠ {}", self.cal_error(e))).small().color(colors().error));
        }
        if self.cal.aside.is_some_and(|c| c != self.emission.cal) && ui.button(tr("Auch für das Live-Bild verwenden")).clicked() {
            self.cal.aside = Some(self.emission.cal);
            self.log(tr("Abgleich für das Live-Bild übernommen"));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{measuring_app, picture, start_app};
    use super::*;

    fn cal(p: &[(f32, f32)]) -> Calibration {
        p.iter().fold(Calibration::NONE, |c, p| c.with(p.0, p.1).unwrap())
    }

    /// Fixed numbers of everything that leaves the program for the picture shown.
    fn outputs(app: &mut ThermoApp) -> (Vec<f32>, Vec<f32>, Vec<String>, String, String, Vec<f32>) {
        let ctx = app.egui_ctx.clone();
        app.process(&ctx);
        let ids = app.csv_ids();
        let mut row = app.csv_row(&ids, Instant::now());
        row.drain(..2); // times
        let values = |j: String| j[j.find("\"max\"").unwrap()..].to_string();
        let remote = app.remote_state_json();
        let remote = remote[remote.find("\"werte\"").unwrap()..remote.find("\"paletten\"").unwrap()].to_string();
        let tools = app.tools.iter().map(tool_value).collect();
        (app.temps.clone(), tools, row, values(app.stream_json()), remote, app.can_signals().1)
    }

    /// Picture, tools, alarms, curve, log, stream, remote control and CAN all show the same.
    #[test]
    fn counts_everywhere() {
        let (mut app, dir) = measuring_app("abgleich");
        let raw = app.frame.as_ref().unwrap().raw.clone();
        let plain = outputs(&mut app);
        let c = cal(&[(10.0, 12.0), (40.0, 41.0), (60.0, 57.0)]);
        // limit between the reading without and with calibration
        (app.tools[0].lo_on, app.tools[0].lo) = (true, (plain.1[0] + c.apply(plain.1[0])) / 2.0);
        assert!(alarm::violations(&app.tools[0]).iter().all(Option::is_none));
        app.emission.cal = c;
        let with = outputs(&mut app);
        assert!(alarm::violations(&app.tools[0])[1].is_some() || alarm::violations(&app.tools[0])[0].is_some());
        assert!(plain.0.iter().zip(&with.0).all(|(a, b)| c.apply(*a) == *b));
        // all measuring tools see the calibrated picture, that with its own emissivity too
        let f = app.frame.clone().unwrap();
        for t in app.tools.iter().filter(|t| !t.is_diff()) {
            let lut = TempLut::build(&EmissionSettings { emissivity: t.emissivity.unwrap_or(app.emission.emissivity), ..app.emission });
            let temps: Vec<f32> = f.raw.iter().map(|r| lut.c(*r)).collect();
            assert_eq!(tool_value(t), main_value(t, &measure(&t.shape, &temps, f.w, f.h)), "{}", t.name);
        }
        assert_eq!(with.1[3], with.1[0] - with.1[1], "Differenz der abgeglichenen Werte");
        // every way out has other numbers than before, and those of the display
        let (max, lager) = (app.stats.max, with.1[0]);
        let de = |v: f32| format!("{v:.2}").replace('.', ",");
        assert_eq!(with.2[0], de(max));
        assert!(with.2.contains(&de(lager)) && !plain.2.contains(&de(lager)), "{:?}", with.2);
        assert!(with.3.contains(&json_num(app.unit.from_c(max))) || with.3 != plain.3);
        assert!(with.4.contains(&json_num(app.unit.from_c(max))), "{}", with.4);
        assert!(with.5.iter().any(|v| (v - max).abs() < 1e-3) && with.5.iter().any(|v| (v - lager).abs() < 1e-3), "{:?}", with.5);
        assert!(app.report_html().unwrap().contains("Abgleich mit Messpunkten (angezeigt → wahr): 10,0 °C → 12,0 °C (+2,0 K)"));
        // the raw values stay
        assert!(app.frame.as_ref().unwrap().raw == raw);
        // and without it everything is as before
        app.emission.cal = Calibration::NONE;
        (app.tools[0].lo_on, app.tools[0].lo) = (false, 0.0);
        assert!(outputs(&mut app) == plain);
        let _ = std::fs::remove_dir_all(dir);
    }

    /// What the recording showed when it was made is shown again, whatever is set by then.
    #[test]
    fn recordings_keep_their_calibration() {
        for packed in [false, true] {
            let (mut app, dir) = measuring_app(&format!("abgleich_datei{packed}"));
            app.raw_pack = packed;
            let ctx = app.egui_ctx.clone();
            let mine = cal(&[(20.0, 21.5), (57.3, 55.1)]);
            let mut record = |c: Calibration| {
                app.source = Source::Camera("Testkamera".into());
                app.emission.cal = c;
                app.toggle_raw();
                let p = app.raw_rec.as_ref().unwrap().path.clone();
                app.incoming(picture());
                app.incoming(picture());
                app.process(&ctx);
                let shown = (app.temps.clone(), app.tools.iter().map(tool_value).collect::<Vec<_>>());
                app.toggle_raw();
                (p, shown)
            };
            let (with, seen_with) = record(mine);
            let (without, seen_without) = record(Calibration::NONE);
            assert!(!std::fs::read_to_string(session::sidecar(&without)).unwrap().contains("abgleich"), "ohne Abgleich wie bisher");
            let live = cal(&[(0.0, 4.0)]);
            app.emission.cal = live;
            let now = |app: &ThermoApp| (app.temps.clone(), app.tools.iter().map(tool_value).collect::<Vec<_>>());
            for (p, seen) in [(&with, &seen_with), (&without, &seen_without), (&with, &seen_with)] {
                app.open_paths(vec![p.clone()]);
                assert!(app.offer.is_none(), "sonst ist nichts anders");
                assert!(now(&app) == *seen, "sofort nach dem Öffnen");
                assert_eq!(app.history.series.iter().find(|s| s.key == KEY_MAX).unwrap().values.last().copied(), Some(app.stats.max));
                assert_eq!(app.camera_cal(), live, "die Einstellungen behalten den der Kamera");
                assert!(app.settings_text().contains("abgleich = 0>4\n"));
            }
            // the evaluation of a whole folder uses the same
            let got = super::super::batch::tests::maxima(&mut app);
            let max = |t: &[f32]| t.iter().copied().fold(f32::MIN, f32::max);
            for (p, seen) in [(&with, &seen_with), (&without, &seen_without)] {
                assert_eq!(got.iter().find(|g| g.0 == *p).unwrap().1, max(&seen.0));
            }
            // back to the live picture: the camera's own one, also after undoing
            app.stop_source();
            assert_eq!(app.emission.cal, live);
            while app.undo.can_undo() {
                app.undo_step(true);
            }
            assert_ne!(app.emission.cal, mine);
            let _ = std::fs::remove_dir_all(dir);
        }
    }

    #[test]
    fn unusable_or_missing_values() {
        let (mut app, dir) = measuring_app("abgleich_kaputt");
        app.toggle_raw();
        let p = app.raw_rec.as_ref().unwrap().path.clone();
        app.incoming(picture());
        app.toggle_raw();
        let live = cal(&[(0.0, 4.0)]);
        app.emission.cal = live;
        let side = session::sidecar(&p);
        let text = std::fs::read_to_string(&side).unwrap();
        std::fs::write(&side, format!("{text}abgleich = 20>21 60>5\n")).unwrap();
        app.open_paths(vec![p.clone()]);
        assert!(app.notice.take().is_some_and(|n| n.contains("Abgleich")));
        assert!(app.emission.cal.is_empty());
        // nothing known about the recording: what is set counts, as with the emissivity
        std::fs::remove_file(&side).unwrap();
        app.open_paths(vec![p.clone()]);
        assert_eq!((app.emission.cal, app.notice.take()), (live, None));
        // points changed for the file do not reach the camera unless asked for
        app.emission.cal = cal(&[(50.0, 51.0)]);
        app.stop_source();
        assert_eq!(app.emission.cal, live);
        // a template neither brings one nor takes it away; resetting ε leaves it too
        assert!(app.save_template("A"));
        app.load_template("A");
        app.apply_command(Command { action: "emission_zuruecksetzen".into(), params: Default::default() });
        assert_eq!(app.emission.cal, live);
        // the next start has it again, damaged lines are named, and a full reset removes it
        app.data_dir = Some(dir.join("daten"));
        app.settings_tick(true);
        let (mut again, _c) = start_app(&dir);
        assert_eq!(again.emission.cal, live);
        again.reset_settings();
        assert!(again.emission.cal.is_empty());
        let v = Values::parse(&again.settings_text().replace("rohdaten_packen", "abgleich = 1>2 3>1\nrohdaten_packen")).unwrap();
        assert_eq!(again.apply_settings(v), ["abgleich"]);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn deleted_points_can_be_undone() {
        let (mut app, dir) = measuring_app("abgleich_zurueck");
        let two = cal(&[(10.0, 12.0), (60.0, 57.0)]);
        app.emission.cal = two;
        app.undo_mark();
        app.emission.cal = two.without(0);
        app.undo_mark();
        app.undo_step(true);
        assert_eq!(app.emission.cal, two);
        app.undo_step(false);
        assert_eq!(app.emission.cal, two.without(0));
        let _ = std::fs::remove_dir_all(dir);
    }

    /// One damaged picture in the middle is named; all others can be reached and are right.
    #[test]
    fn damaged_picture_in_a_packed_recording() {
        let (mut app, dir) = measuring_app("gepackt_kaputt");
        app.raw_pack = true;
        app.toggle_raw();
        let p = app.raw_rec.as_ref().unwrap().path.clone();
        for _ in 0..4 {
            app.incoming(picture());
        }
        app.toggle_raw();
        let mut b = std::fs::read(&p).unwrap();
        let (at, whole) = (b.len() * 3 / 8, picture());
        b[at] ^= 1;
        std::fs::write(&p, b).unwrap();
        app.open_paths(vec![p]);
        assert!(app.notice.take().is_some_and(|n| n.contains("1 Bild") && n.contains("Bild 2 ist beschädigt")));
        for i in [0, 1, 2, 3] {
            app.frame = None;
            app.seek_playback(i);
            assert_eq!(app.frame.as_ref().is_some_and(|f| f.raw == whole.raw), i != 1, "Bild {i}");
            assert_eq!(app.notice.take().is_some(), i == 1);
        }
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn tables_and_comparison() {
        let (mut app, dir) = measuring_app("abgleich_tabelle");
        app.emission.cal = cal(&[(10.0, 12.0), (60.0, 57.0)]);
        let ctx = app.egui_ctx.clone();
        app.process(&ctx);
        app.photo_csv = true;
        app.take_photo();
        let find = |app: &ThermoApp, end: &str| std::fs::read_dir(&app.out_dir).unwrap().flatten().map(|e| e.path()).find(|p| p.to_string_lossy().ends_with(end)).unwrap();
        let (table, raw) = (find(&app, ".csv"), find(&app, ".tcraw"));
        let seen = app.temps.clone();
        app.open_paths(vec![table]);
        let imp = app.csv_import.take().unwrap();
        app.finish_csv_import(imp);
        assert!(app.temps.iter().zip(&seen).all(|(a, b)| (a - b).abs() < 0.03), "die Werte der Tabelle");
        // a reference is measured with its own calibration, not with that of the picture shown
        app.stop_source();
        app.emission.cal = Calibration::NONE;
        app.incoming(picture());
        app.process(&ctx);
        app.open_reference(&raw);
        let d = app.difference().unwrap();
        let want: Vec<f32> = app.temps.iter().zip(&seen).map(|(a, b)| a - b).collect();
        assert!(d.d == want);
        let _ = std::fs::remove_dir_all(dir);
    }
}

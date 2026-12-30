//! Emissivity from a known temperature: a contact thermometer or tape beside the spot is enough.

use super::*;

/// Where the known temperature belongs to.
pub(super) struct Place {
    tool: Option<u32>,
    pub(super) name: String,
    shown: f32,
    /// apparent temperatures in Kelvin, whose mean belongs to the reading
    apparent: Vec<f32>,
    /// own emissivity of the tool
    eps: Option<f32>,
}

impl Place {
    /// Reading without the calibration.
    pub(super) fn before_cal(&self, e: &EmissionSettings) -> f32 {
        let e = EmissionSettings { emissivity: self.eps.unwrap_or(e.emissivity), ..*e };
        mean(self.apparent.iter().map(|k| e.before_cal_c(*k)))
    }
}

/// Mean of those that have a value.
fn mean(v: impl Iterator<Item = f32>) -> f32 {
    let (sum, n) = v.filter(|x| !x.is_nan()).fold((0.0f64, 0usize), |(s, n), x| (s + x as f64, n + 1));
    if n == 0 { f32::NAN } else { (sum / n as f64) as f32 }
}

impl ThermoApp {
    /// The selected tool, otherwise the centre of the picture.
    pub(super) fn known_place(&self) -> Option<Place> {
        let f = self.frame.as_ref()?;
        let kelvin: Vec<f32> = f.raw.iter().map(|r| *r as f32 / 64.0).collect();
        match self.tools.iter().find(|t| Some(t.id) == self.selected_tool && !t.is_diff()) {
            Some(t) => {
                let r = measure(&t.shape, &kelvin, f.w, f.h);
                let v = main_value(t, &r);
                // a mean value consists of all pixels; the other values belong to one place
                let mean = !t.shape.single() && t.metrics[1] && !t.metrics[0];
                let apparent = if mean { region_values(&t.shape, &kelvin, f.w, f.h) } else { vec![v] };
                Some(Place { tool: Some(t.id), name: t.name.clone(), shown: tool_value(t), apparent, eps: t.emissivity })
            }
            None => {
                let v = spot_value(&kelvin, f.w, f.h, f.w / 2, f.h / 2);
                Some(Place { tool: None, name: tr("Bildmitte").into(), shown: self.stats.center, apparent: vec![v], eps: None })
            }
        }
    }

    fn known_eps(&self, p: &Place, true_c: f32) -> Result<KnownEps, EpsError> {
        let app = mean(p.apparent.iter().copied());
        let mut r = self.emission.solve_emissivity(app, true_c)?;
        // the mean of corrected values is not exactly the corrected mean
        let mut aim = true_c;
        for _ in 0..if p.apparent.len() > 1 { 4 } else { 0 } {
            let s = EmissionSettings { emissivity: r.eps, ..self.emission };
            let now = mean(p.apparent.iter().map(|k| s.object_c(*k)));
            if now.is_nan() {
                return Err(EpsError::NothingOwn);
            }
            aim += true_c - now;
            r = self.emission.solve_emissivity(app, aim)?;
        }
        Ok(r)
    }

    /// Takes over ε for the whole picture or only for the tool.
    fn use_known_eps(&mut self, tool: Option<u32>, eps: f32, whole: bool) {
        // as fine as the sliders
        let eps = ((eps * 100.0).round() / 100.0).clamp(0.01, 1.0);
        let t = self.tools.iter_mut().find(|t| Some(t.id) == tool);
        if whole {
            self.emission.emissivity = eps;
            self.material = None;
            // otherwise the place measured would not follow
            if let Some(t) = t {
                t.emissivity = None;
            }
            self.log(trf!("ε {eps} aus bekannter Temperatur übernommen", eps = fmt_num(eps, 2)));
        } else if let Some(t) = t {
            t.emissivity = Some(eps);
            let name = t.name.clone();
            self.log(trf!("{name}: ε {eps} aus bekannter Temperatur übernommen", name = name, eps = fmt_num(eps, 2)));
        }
    }

    pub(super) fn known_ui(&mut self, ui: &mut egui::Ui) {
        section(ui, tr("ε aus bekannter Temperatur"));
        let Some(p) = self.known_place() else { return };
        let small = |t: String| RichText::new(t).small().color(colors().muted);
        ui.label(small(trf!("Messstelle: {name}, zeigt {t}. Ein angeklicktes Messwerkzeug gilt statt der Bildmitte.", name = p.name, t = fmt_t(p.shown, self.unit))));
        ui.horizontal(|ui| {
            ui.label(tr("Wahre Temperatur"));
            ui.add(temp_dv(&mut self.known_c, self.unit)).on_hover_text(tr("Dort mit einem Kontaktthermometer gemessen"));
            if let Ok(r) = self.known_eps(&p, self.known_c) {
                ui.label(RichText::new(format!("→ ε {}", fmt_num(r.eps, 2))).strong().color(colors().accent));
            }
        });
        let r = self.known_eps(&p, self.known_c);
        let bad = |ui: &mut egui::Ui, t: &str| ui.label(RichText::new(format!("⚠ {t}")).small().color(colors().error));
        match r {
            Ok(r) => {
                ui.label(small(trf!("1 K Messfehler ändert ε um {d}.", d = fmt_num(r.per_kelvin, 2))));
                if r.rough {
                    bad(ui, tr("Ungenau: Das Objekt sollte mindestens 20 K wärmer oder kälter sein als die reflektierte Temperatur, bei blankem Metall noch mehr."));
                }
                ui.horizontal(|ui| {
                    if ui.button(tr("Für das ganze Bild")).clicked() {
                        self.use_known_eps(p.tool, r.eps, true);
                    }
                    if p.tool.is_some() && ui.button(trf!("Nur für {name}", name = p.name)).clicked() {
                        self.use_known_eps(p.tool, r.eps, false);
                    }
                });
            }
            Err(EpsError::TooClose) => {
                bad(ui, tr("Nicht bestimmbar: Das Objekt ist fast so warm wie die reflektierte Temperatur, dann passt jeder Emissionsgrad. Bitte erwärmen oder abkühlen."));
            }
            Err(EpsError::AboveOne) => {
                bad(ui, tr("Nicht möglich: Die Stelle strahlt stärker, als es bei dieser Temperatur geht. Bitte wahre und reflektierte Temperatur prüfen."));
            }
            Err(EpsError::NothingOwn) => {
                bad(ui, tr("Nicht möglich: Die Kamera sieht hier fast nur Spiegelung. Bitte reflektierte Temperatur prüfen oder matten Messfleck aufbringen."));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::measuring_app;
    use super::*;

    #[test]
    fn reading_is_the_known_temperature_afterwards() {
        let (mut app, dir) = measuring_app("bekannt");
        let ctx = app.egui_ctx.clone();
        // a point, a mean value and a tool with its own emissivity
        for (i, true_c) in [(0, 62.0), (1, 45.0), (2, 70.0)] {
            for whole in [false, true] {
                app.selected_tool = Some(app.tools[i].id);
                let p = app.known_place().unwrap();
                assert_eq!(p.name, app.tools[i].name);
                let r = app.known_eps(&p, true_c).unwrap();
                app.use_known_eps(p.tool, r.eps, whole);
                app.process(&ctx);
                let got = tool_value(&app.tools[i]);
                // ε is rounded to two places
                assert!((got - true_c).abs() < 0.35, "{}: {got} statt {true_c}", app.tools[i].name);
                assert_eq!(app.tools[i].emissivity.is_none(), whole);
            }
        }
        // without a tool, and with a difference, the centre of the picture counts
        for id in [None, Some(app.tools[3].id)] {
            app.selected_tool = id;
            let p = app.known_place().unwrap();
            assert!(p.tool.is_none() && (p.shown - app.stats.center).abs() < 1e-6);
        }
        // as warm as the surroundings: nothing can be said
        app.emission.reflected_c = 62.0;
        app.selected_tool = Some(app.tools[0].id);
        let p = app.known_place().unwrap();
        assert_eq!(app.known_eps(&p, 62.0), Err(EpsError::TooClose));
        let _ = std::fs::remove_dir_all(dir);
    }
}

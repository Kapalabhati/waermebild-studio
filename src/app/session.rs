//! Emission values and tools stored beside a recording, named templates and own materials.

use super::*;

const TEMPLATE_DIR: &str = "vorlagen";

/// Settings that came with an opened recording and differ from the current ones.
pub struct Offer {
    values: Values,
    tools: usize,
}

/// `aufnahme.tcraw` → `aufnahme.tcraw.txt`
pub fn sidecar(raw: &std::path::Path) -> PathBuf {
    let mut n = raw.file_name().unwrap_or_default().to_os_string();
    n.push(".txt");
    raw.with_file_name(n)
}

/// File name for a template; `None` if nothing usable is left.
fn template_file(name: &str) -> Option<String> {
    let n: String = name.trim().chars().map(|c| if c.is_control() || "<>:\"/\\|?*".contains(c) { '_' } else { c }).take(60).collect();
    let n = n.trim_matches(['.', ' ']).to_string();
    let stem = n.split('.').next().unwrap_or("").trim().to_ascii_uppercase();
    let device = ["CON", "PRN", "AUX", "NUL"].contains(&stem.as_str())
        || stem.len() == 4 && (stem.starts_with("COM") || stem.starts_with("LPT")) && stem.ends_with(|c: char| c.is_ascii_digit());
    (!n.is_empty() && !device).then(|| format!("{n}.txt"))
}

/// Reads a file written by `measurement_file`, without touching it.
/// When the recording began.
pub fn began(v: &Values) -> Option<chrono::DateTime<chrono::Local>> {
    v.text("beginn").and_then(|t| chrono::DateTime::parse_from_rfc3339(t).ok()).map(|t| t.with_timezone(&chrono::Local))
}

pub fn read_values(path: &std::path::Path) -> Option<Values> {
    let len = std::fs::metadata(path).ok()?.len();
    if len > 1_000_000 {
        return None;
    }
    Values::parse(&String::from_utf8_lossy(&std::fs::read(path).ok()?))
}

impl ThermoApp {
    pub(super) fn measurement_file(&self, began: Option<chrono::DateTime<chrono::Local>>) -> String {
        let mut l = Lines::new();
        if let Some(t) = began {
            l.put("beginn", t.to_rfc3339());
        }
        self.measurement_lines(&mut l);
        // only for recordings: a template says how to measure, not with which camera
        if began.is_some() {
            put_cal(&mut l, &self.emission.cal);
        }
        l.text()
    }

    /// Stores the current emission values and tools beside a raw file.
    pub(super) fn write_sidecar(&mut self, raw: &std::path::Path, began: chrono::DateTime<chrono::Local>) {
        let text = self.measurement_file(Some(began));
        if let Err(e) = write_whole(&sidecar(raw), text.as_bytes()) {
            self.alert(trf!("Emissionswerte und Messwerkzeuge zur Aufnahme nicht gespeichert: {e}", e = e));
        }
    }

    /// Another file is opened while a raw recording is still open: what belongs to the
    /// recording is stored now, before the file changes tools and emission values.
    pub(super) fn settle_sidecar(&mut self) {
        if let (Some(p), false) = (self.raw_rec.as_ref().map(|r| r.path.clone()), self.raw_settled) {
            self.write_sidecar(&p, self.raw_began);
            self.raw_settled = true;
        }
    }

    /// Start time from the file beside a recording, an offer to use its values, and the
    /// calibration it was made with.
    /// Recordings without such a file work as before.
    pub(super) fn read_sidecar(&mut self, raw: &std::path::Path) -> (Option<chrono::DateTime<chrono::Local>>, Option<Offer>, Option<crate::calib::Calibration>) {
        let Some(mut values) = read_values(&sidecar(raw)) else { return (None, None, None) };
        let mut e = self.emission;
        read_cal(&mut values, &mut e);
        if values.bad.pop_if(|b| b == "abgleich").is_some() {
            self.alert(tr("Der Abgleich dieser Aufnahme ist nicht lesbar. Sie wird ohne Abgleich gezeigt."));
        }
        let began = began(&values);
        // the same file written now, line by line without the start time
        let mut old = Lines::new();
        for key in ["emissionsgrad", "material", "reflektiert", "luft", "entfernung", "feuchte", "offset", "werkzeuge"] {
            old.put(key, values.text(key).unwrap_or("?"));
        }
        let tools = values.all("werkzeug");
        for t in &tools {
            old.put("werkzeug", t);
        }
        let differs = old.text() != self.measurement_file(None);
        (began, differs.then_some(Offer { values, tools: tools.len() }), Some(e.cal))
    }

    /// Applies emission values and tools and names what could not be used.
    fn use_values(&mut self, mut v: Values, what: &str) {
        self.undo_mark();
        self.apply_measurement(&mut v);
        self.log(what.to_string());
        if self.logger.is_some() || self.video_csv.is_some() {
            self.log(tr("Hinweis: Die laufende Tabelle behält ihre Spalten – neue Messwerkzeuge stehen erst in der nächsten"));
        }
        if !v.bad.is_empty() {
            self.alert(trf!("{what}, aber nicht lesbar: {list}", what = what, list = v.bad.join(", ")));
        }
    }

    pub(super) fn accept_offer(&mut self) {
        if let Some(o) = self.offer.take() {
            self.use_values(o.values, tr("Emissionswerte und Messwerkzeuge der Aufnahme übernommen"));
        }
    }

    pub(super) fn offer_ui(&mut self, ui: &mut egui::Ui) {
        let Some(o) = &self.offer else { return };
        let n = o.tools;
        let mut answer = None;
        egui::Panel::top("offer").frame(egui::Frame::new().fill(colors().offer).inner_margin(egui::Margin::symmetric(12, 6))).show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                let tools = lang::tools(n);
                ui.label(RichText::new(trf!("Mit dieser Aufnahme sind andere Emissionswerte oder Messwerkzeuge gespeichert ({tools}).", tools = tools)).color(Color32::WHITE).strong());
                if ui.button(tr("Übernehmen")).clicked() {
                    answer = Some(true);
                }
                if ui.button(tr("Aktuelle behalten")).clicked() {
                    answer = Some(false);
                }
            });
        });
        match answer {
            Some(true) => self.accept_offer(),
            Some(false) => self.offer = None,
            None => {}
        }
    }

    // ------------------------------------------------------------ templates

    fn template_dir(&self) -> Option<PathBuf> {
        self.data_dir.as_ref().map(|d| d.join(TEMPLATE_DIR))
    }

    pub(super) fn list_templates(&mut self) {
        let mut v: Vec<String> = self
            .template_dir()
            .and_then(|d| std::fs::read_dir(d).ok())
            .map(|rd| rd.flatten().filter_map(|e| e.file_name().to_string_lossy().strip_suffix(".txt").map(str::to_string)).collect())
            .unwrap_or_default();
        v.sort_by_key(|n| n.to_lowercase());
        self.templates = Some(v);
    }

    pub(super) fn save_template(&mut self, name: &str) -> bool {
        let Some(dir) = self.template_dir() else {
            self.alert(tr("Vorlagen können hier nicht gespeichert werden"));
            return false;
        };
        let Some(file) = template_file(name) else {
            self.alert(tr("Bitte einen anderen Namen für die Vorlage wählen"));
            return false;
        };
        let r = std::fs::create_dir_all(&dir).map_err(|e| e.to_string()).and_then(|_| write_whole(&dir.join(&file), self.measurement_file(None).as_bytes()));
        self.list_templates();
        match r {
            Ok(()) => self.log(trf!("Vorlage gespeichert: {name}", name = file.trim_end_matches(".txt"))),
            Err(e) => {
                self.alert(trf!("Vorlage nicht gespeichert: {e}", e = e));
                return false;
            }
        }
        true
    }

    pub(super) fn template_values(&self, name: &str) -> Option<Values> {
        self.template_dir().and_then(|d| read_values(&d.join(format!("{name}.txt"))))
    }

    pub(super) fn load_template(&mut self, name: &str) {
        match self.template_values(name) {
            Some(v) => self.use_values(v, &trf!("Vorlage „{name}“ geladen", name = name)),
            None => self.alert(trf!("Die Vorlage „{name}“ ist nicht lesbar", name = name)),
        }
    }

    fn delete_template(&mut self, name: &str) {
        if let Some(d) = self.template_dir() {
            match std::fs::remove_file(d.join(format!("{name}.txt"))) {
                Ok(()) => self.log(trf!("Vorlage gelöscht: {name}", name = name)),
                Err(e) => self.alert(trf!("Vorlage nicht gelöscht: {e}", e = e)),
            }
        }
        self.list_templates();
    }

    pub(super) fn templates_ui(&mut self, ui: &mut egui::Ui) {
        if self.templates.is_none() {
            self.list_templates();
        }
        let list = self.templates.clone().unwrap_or_default();
        ui.add_space(8.0);
        ui.label(RichText::new(tr("Messvorlagen")).strong().size(15.0)).on_hover_text(tr("Messwerkzeuge, Alarmgrenzen und Emissionswerte unter einem Namen"));
        let mut todo: Option<(char, String)> = None;
        for n in &list {
            ui.horizontal(|ui| {
                if ui.button(tr("Laden")).on_hover_text(tr("Ersetzt die jetzigen Messwerkzeuge und Emissionswerte (Strg+Z macht das rückgängig)")).clicked() {
                    todo = Some(('l', n.clone()));
                }
                // deleting a file cannot be undone: ask once
                let sure = self.template_delete.as_deref() == Some(n);
                if ui.button(if sure { tr("Wirklich löschen?") } else { "🗑" }).clicked() {
                    todo = Some((if sure { 'd' } else { '?' }, n.clone()));
                }
                ui.label(n);
            });
        }
        ui.horizontal(|ui| {
            ui.add(egui::TextEdit::singleline(&mut self.template_name).hint_text(tr("Name")).desired_width(170.0));
            let exists = template_file(&self.template_name).is_some_and(|f| list.iter().any(|n| f.to_lowercase() == format!("{n}.txt").to_lowercase()));
            let ok = !self.template_name.trim().is_empty();
            if ui.add_enabled(ok, egui::Button::new(if exists { tr("Überschreiben") } else { tr("Speichern") })).clicked() {
                todo = Some(('s', self.template_name.clone()));
            }
        });
        let Some((what, name)) = todo else { return };
        self.template_delete = None;
        match what {
            'l' => self.load_template(&name),
            'd' => self.delete_template(&name),
            '?' => self.template_delete = Some(name),
            _ => {
                if self.save_template(&name) {
                    self.template_name.clear();
                }
            }
        }
    }

    // ------------------------------------------------------------ own materials

    /// Built-in and own materials.
    pub(super) fn materials(&self) -> Vec<(String, f32)> {
        MATERIALS.iter().map(|m| (m.0.to_string(), m.1)).chain(self.own_materials.iter().cloned()).collect()
    }

    pub(super) fn add_material(&mut self, name: &str) {
        let name: String = name.trim().chars().take(50).collect();
        if name.is_empty() {
            return;
        }
        if MATERIALS.iter().any(|m| m.0 == name || lang::english(m.0) == Some(&name)) {
            return self.alert(trf!("„{name}“ gehört zur eingebauten Liste – bitte einen anderen Namen wählen", name = name));
        }
        let e = self.emission.emissivity;
        self.own_materials.retain(|m| m.0 != name);
        self.own_materials.push((name.clone(), e));
        self.log(trf!("Eigenes Material gespeichert: {name} (ε {eps})", name = name, eps = fmt_num(e, 2)));
        self.material = Some(name);
    }

    pub(super) fn own_materials_ui(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.add(egui::TextEdit::singleline(&mut self.material_name).hint_text(tr("Name")).desired_width(150.0));
            let ok = !self.material_name.trim().is_empty();
            let t = trf!("ε {eps} merken", eps = fmt_num(self.emission.emissivity, 2));
            if ui.add_enabled(ok, egui::Button::new(t)).on_hover_text(tr("Den eingestellten Emissionsgrad als eigenes Material speichern")).clicked() {
                let n = std::mem::take(&mut self.material_name);
                self.add_material(&n);
            }
        });
        let mut del = None;
        for (i, (n, e)) in self.own_materials.iter().enumerate() {
            ui.horizontal(|ui| {
                if ui.small_button("🗑").on_hover_text(tr("Aus der Liste nehmen")).clicked() {
                    del = Some(i);
                }
                ui.label(RichText::new(format!("{n}  ({})", fmt_num(*e, 2))).small());
            });
        }
        if let Some(i) = del {
            self.own_materials.remove(i);
        }
    }

    pub(super) fn material_lines(&self, l: &mut Lines) {
        for (n, e) in &self.own_materials {
            l.put("eigenes_material", format!("{e} {n}"));
        }
    }

    /// Only replaces the list if the file has one, so a reset keeps it.
    pub(super) fn apply_materials(&mut self, v: &mut Values) {
        let mut list = Vec::new();
        for line in v.all("eigenes_material") {
            let m = line.split_once(' ').and_then(|(e, n)| Some((n.trim().to_string(), e.parse::<f32>().ok().filter(|e| (0.01..=1.0).contains(e))?)));
            match m {
                Some(m) => list.push(m),
                None => v.bad.push("eigenes_material".into()),
            }
        }
        if !list.is_empty() {
            self.own_materials = list;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{picture, start_app, test_app};
    use super::*;

    /// Records two pictures with special tools and emission values.
    fn record(app: &mut ThermoApp) -> PathBuf {
        app.source = Source::Camera("Testkamera".into());
        app.incoming(picture());
        app.tools.clear();
        app.emission = EmissionSettings { emissivity: 0.7, reflected_c: 31.0, ..Default::default() };
        let a = app.add_tool(Shape::Area { x0: 10.0, y0: 20.0, x1: 60.0, y1: 70.0 });
        let b = app.add_tool(Shape::Spot { x: 100.0, y: 90.0 });
        app.tools[0].name = "Gehäuse = oben".into();
        app.tools[0].emissivity = Some(0.33);
        (app.tools[0].hi_on, app.tools[0].hi) = (true, 71.5);
        (app.tools[0].hi_metric, app.tools[0].lo_metric) = (Metric::Avg, Metric::Min);
        app.add_delta(a, b).unwrap();
        app.toggle_raw();
        let p = app.raw_rec.as_ref().unwrap().path.clone();
        assert!(sidecar(&p).is_file(), "schon beim Start gespeichert");
        app.incoming(picture());
        app.incoming(picture());
        app.toggle_raw();
        p
    }

    #[test]
    fn recording_brings_its_tools_and_emission_back() {
        let (mut app, _cmds, dir) = test_app("beiwerk");
        let p = record(&mut app);
        let want = app.measurement_file(None);
        let ctx = app.egui_ctx.clone();
        app.process(&ctx);
        let v: Vec<f32> = app.tools.iter().map(tool_value).collect();
        // the same settings: nothing to ask
        app.open_paths(vec![p.clone()]);
        assert!(app.offer.is_none());
        assert!(app.picture_time() <= chrono::Local::now() && chrono::Local::now() - app.picture_time() < chrono::Duration::seconds(60));
        // other settings: the user decides
        app.emission = EmissionSettings::default();
        app.tools.clear();
        app.open_paths(vec![p.clone()]);
        assert!(app.offer.is_some());
        assert!(app.tools.is_empty(), "nichts wird ungefragt geändert");
        app.accept_offer();
        assert_eq!(app.measurement_file(None), want);
        app.process(&ctx);
        for (t, v) in app.tools.iter().zip(v) {
            assert_eq!(tool_value(t), v, "{}", t.name);
        }
        // and back
        app.undo_step(true);
        assert!(app.tools.is_empty());
        // an old recording has no such file and still opens
        std::fs::remove_file(sidecar(&p)).unwrap();
        app.open_paths(vec![p.clone()]);
        assert!(app.offer.is_none() && matches!(app.source, Source::Playback(_)));
        // nor does a damaged one get in the way
        std::fs::write(sidecar(&p), [0u8; 50]).unwrap();
        app.open_paths(vec![p]);
        assert!(app.offer.is_none() && matches!(app.source, Source::Playback(_)));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn templates_and_own_materials() {
        let (mut app, _cmds, dir) = test_app("vorlagen");
        record(&mut app);
        let want = app.measurement_file(None);
        assert!(app.save_template("Motor 1: links/rechts"));
        assert_eq!(app.templates.as_deref(), Some(&["Motor 1_ links_rechts".to_string()][..]));
        assert!(!app.save_template("NUL"));
        assert!(!app.save_template(" .. "));
        app.notice = None;
        app.tools.clear();
        app.emission = EmissionSettings::default();
        app.load_template("Motor 1_ links_rechts");
        assert_eq!(app.measurement_file(None), want);
        assert!(app.notice.is_none());
        app.emission.emissivity = 0.42;
        app.add_material("Guss, rostig");
        app.add_material("Klebeband 7 mm");
        app.settings_tick(true);
        let (mut again, _cmds) = start_app(&dir);
        assert_eq!(again.own_materials, vec![("Guss, rostig".to_string(), 0.42), ("Klebeband 7 mm".to_string(), 0.42)]);
        assert_eq!(again.material.as_deref(), Some("Klebeband 7 mm"));
        again.reset_settings();
        assert_eq!(again.own_materials.len(), 2, "Zurücksetzen löscht keine eigenen Materialien");
        again.delete_template("Motor 1_ links_rechts");
        assert_eq!(again.templates.as_deref(), Some(&[][..]));
        let _ = std::fs::remove_dir_all(dir);
    }

    /// A second file is opened and its values accepted while a recording is still open.
    #[test]
    fn opened_file_does_not_change_the_values_of_a_running_recording() {
        let (mut app, _cmds, dir) = test_app("beiwerk_fremd");
        let other = record(&mut app);
        app.tools.clear();
        app.emission = EmissionSettings { emissivity: 0.9, ..Default::default() };
        app.toggle_raw();
        let mine = app.raw_rec.as_ref().unwrap().path.clone();
        app.incoming(picture());
        app.emission.emissivity = 0.8; // changed while recording: counts
        app.open_paths(vec![other]);
        app.accept_offer();
        assert_eq!(app.emission.emissivity, 0.7);
        app.toggle_raw();
        let v = read_values(&sidecar(&mine)).unwrap();
        assert_eq!((v.text("emissionsgrad"), v.text("werkzeuge")), (Some("0.8"), Some("0")));
        let _ = std::fs::remove_dir_all(dir);
    }
}

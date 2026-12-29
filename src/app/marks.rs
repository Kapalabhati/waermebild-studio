//! Marks in the temperature curve: a note at the moment something happened.

use super::*;

const MAX_MARKS: usize = 200;

/// The mark being named, found by its time.
#[derive(Default)]
pub struct MarkEdit {
    at: Option<f64>,
    /// the field gets the keyboard with the next picture
    focus: bool,
}

impl ThermoApp {
    /// Marks this moment, in an opened recording the picture shown.
    pub(super) fn add_mark(&mut self) {
        if self.history.times.is_empty() {
            return;
        }
        if self.history.marks.len() >= MAX_MARKS {
            self.notice = Some(trf!("Es sind höchstens {MAX_MARKS} Marken möglich. Bitte zuerst eine löschen.", MAX_MARKS = MAX_MARKS));
            return;
        }
        let t = match &self.source {
            Source::Playback(pb) if pb.store.frames() > 1 => pb.shown_ms / 1000.0,
            _ => self.now_s(),
        };
        // a second mark at the same picture: go on with the first one
        if !self.history.marks.iter().any(|m| m.0 == t) {
            let name = (1..).map(|n| trf!("Marke {n}", n = n)).find(|n| !self.history.marks.iter().any(|m| m.1 == *n)).unwrap();
            self.history.mark(t, &name);
            self.log(trf!("{name} im Verlauf gesetzt", name = name));
        }
        self.edit_mark(t);
    }

    pub(super) fn edit_mark(&mut self, t: f64) {
        self.mark_edit = MarkEdit { at: Some(t), focus: true };
    }

    /// Row for naming or deleting the mark chosen.
    pub(super) fn mark_ui(&mut self, ui: &mut egui::Ui) {
        let start = self.history.times.first().copied().unwrap_or(0.0);
        let Some(i) = self.mark_edit.at.and_then(|t| self.history.marks.iter().position(|m| m.0 == t)) else {
            self.mark_edit.at = None;
            return;
        };
        let (mut done, mut delete) = (false, false);
        ui.horizontal(|ui| {
            let m = &mut self.history.marks[i];
            ui.label(trf!("📌 Marke bei {time}:", time = crate::chart::fmt_time(m.0 - start, 1000.0)));
            let r = ui.add(egui::TextEdit::singleline(&mut m.1).char_limit(80).desired_width(260.0));
            if std::mem::take(&mut self.mark_edit.focus) {
                r.request_focus();
            }
            done = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter) || i.key_pressed(egui::Key::Escape));
            done |= ui.button(tr("Fertig")).clicked();
            delete = ui.button("🗑").on_hover_text(tr("Marke löschen")).clicked();
        });
        if delete || done && self.history.marks[i].1.trim().is_empty() {
            self.history.marks.remove(i);
        }
        if delete || done {
            self.mark_edit.at = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::measuring_app;
    use super::*;

    fn exported(dir: &std::path::Path) -> Vec<String> {
        let d = dir.join("aufnahmen");
        let p = std::fs::read_dir(&d).unwrap().flatten().map(|e| e.path()).find(|p| p.to_string_lossy().contains("verlauf_export")).unwrap();
        let text = std::fs::read_to_string(&p).unwrap();
        std::fs::remove_file(p).unwrap();
        text.lines().map(str::to_string).collect()
    }

    #[test]
    fn marks_in_table_and_report() {
        let (mut app, dir) = measuring_app("marken");
        app.history.clear();
        app.add_mark();
        assert!(app.history.marks.is_empty(), "ohne Kurve keine Marke");
        for t in 0..4 {
            app.history.push(t as f64, &[(KEY_MAX, 50.0)]);
        }
        app.export_history();
        let plain = exported(&dir);
        assert!(!plain[0].contains("Marke"), "ohne Marken wie bisher");
        let report = app.report_html().unwrap();
        assert!(!report.contains("stroke-dasharray"));

        app.history.mark(1.5, "Heizung; <ein>");
        app.export_history();
        let with = exported(&dir);
        assert!(with[0].ends_with(";Marke"));
        for (i, (a, b)) in plain.iter().zip(&with).enumerate().skip(1) {
            // the clock time may differ by the last millisecond between two exports
            let (a, b) = (a.split_once(';').unwrap().1, b.split_once(';').unwrap().1);
            assert_eq!(b, format!("{a};{}", if i == 3 { "\"Heizung; <ein>\"" } else { "" }));
        }
        app.chart_now = 4.0;
        let report = app.report_html().unwrap();
        assert_eq!(report.matches("Heizung; &lt;ein&gt;").count(), 2, "Zeichnung und Tabelle");
        assert!(report.contains("stroke-dasharray") && report.contains("0:01"));
        // outside the time shown
        app.chart_zoom = Some((2.0, 3.0));
        assert!(!app.report_html().unwrap().contains("Heizung"));
        let _ = std::fs::remove_dir_all(dir);
    }

    /// The table says which rows are thinned out, before the column of the marks.
    #[test]
    fn exported_table_names_what_is_thinned_out() {
        let (mut app, dir) = measuring_app("verdichtet");
        app.history.clear();
        let n = crate::chart::MAX_SAMPLES + 1;
        for i in 0..n {
            app.history.push(i as f64, &[(KEY_MAX, if i == 4321 { 99.0 } else { 50.0 })]);
        }
        app.history.mark(4000.2, "Start");
        app.export_history();
        let t = exported(&dir);
        assert!(t[0].ends_with(";Verdichtet auf [s];Marke"), "{}", t[0]);
        let (end, step) = app.history.thinned.unwrap();
        assert_eq!(t.len(), app.history.times.len() + 1);
        for (i, l) in t.iter().enumerate().skip(1) {
            let c: Vec<&str> = l.split(';').collect();
            let ms: f64 = c[1].parse().unwrap();
            let want = if ms < end * 1000.0 { format!("{step:.2}").replace('.', ",") } else { "0,00".into() };
            assert_eq!(c[c.len() - 2], want, "Zeile {i}");
        }
        assert_eq!(t.iter().filter(|l| l.contains(";99,00;")).count(), 1, "die Spitze steht darin");
        assert_eq!(t.iter().filter(|l| l.ends_with(";Start")).count(), 1);
        assert!(app.events.iter().any(|e| e.contains("verdichtet")));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn setting_naming_and_keeping_marks() {
        let (mut app, dir) = measuring_app("marken_setzen");
        app.add_mark();
        std::thread::sleep(Duration::from_millis(5));
        app.add_mark();
        assert_eq!(app.history.marks.iter().map(|m| m.1.as_str()).collect::<Vec<_>>(), ["Marke 1", "Marke 2"]);
        assert_eq!(app.mark_edit.at, Some(app.history.marks[1].0));
        // typing goes into the field, not to the shortcuts
        let ctx = app.egui_ctx.clone();
        for events in [vec![], vec![egui::Event::Text("v".into()), egui::Event::Key { key: egui::Key::V, physical_key: None, pressed: true, repeat: false, modifiers: Default::default() }]] {
            let _ = ctx.run_ui(egui::RawInput { events, ..Default::default() }, |ui| {
                app.shortcuts(&ctx);
                app.mark_ui(ui);
            });
        }
        assert!(app.video.is_none() && app.history.marks[1].1.contains('v'), "{:?}", app.history.marks);

        // an opened recording: at the picture shown, and kept when the curve is calculated again
        let p = dir.join("a.tcraw");
        let mut b = b"TCRAW001".to_vec();
        for x in [64u32, 48, 0, 0] {
            b.extend(x.to_le_bytes());
        }
        for s in 0..5 {
            b.extend((s as f64 * 1000.0).to_le_bytes());
            b.extend([19000u16; 64 * 48].iter().flat_map(|r| r.to_le_bytes()));
        }
        std::fs::write(&p, &b).unwrap();
        app.open_paths(vec![p]);
        assert!(app.history.marks.is_empty(), "die Marken gehörten zum alten Verlauf");
        app.seek_playback(3);
        app.add_mark();
        app.add_mark();
        assert_eq!(app.history.marks, [(3.0, "Marke 1".to_string())]);
        app.emission.emissivity = 0.7;
        app.compute_curve();
        assert_eq!(app.history.marks.len(), 1);
        while app.history.marks.len() < MAX_MARKS {
            app.history.mark(app.history.marks.len() as f64 * 0.001, "x");
        }
        app.seek_playback(4);
        app.add_mark();
        assert!(app.history.marks.len() == MAX_MARKS && app.notice.is_some());
        let _ = std::fs::remove_dir_all(dir);
    }
}

//! Measurement report: one printable HTML file with everything inside.

use super::*;
use std::fmt::Write as _;

#[derive(Default)]
pub struct ReportForm {
    pub open: bool,
    title: String,
    object: String,
    person: String,
    notes: String,
}

fn esc(t: &str) -> String {
    t.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;").replace('\'', "&#39;")
}

fn base64(d: &[u8]) -> String {
    const A: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut s = String::with_capacity(d.len() * 4 / 3 + 4);
    for c in d.chunks(3) {
        let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        for i in 0..4 {
            s.push(if i <= c.len() { A[(n >> (18 - 6 * i)) as usize & 63] as char } else { '=' });
        }
    }
    s
}

const STYLE: &str = "body{font:14px/1.45 'Segoe UI',Arial,sans-serif;color:#1a1a1a;max-width:190mm;margin:12mm auto;padding:0 6mm}\
h1{font-size:24px;margin:0 0 4px}h2{font-size:17px;margin:22px 0 6px;border-bottom:1px solid #bbb}\
table{border-collapse:collapse;width:100%}td,th{border:1px solid #ccc;padding:4px 7px;text-align:left;vertical-align:top}\
th{background:#f0f0f0}td.n{text-align:right;white-space:nowrap}img{max-width:100%;display:block;margin:10px 0}\
.alarm{color:#b00000;font-weight:bold}.notes{white-space:pre-wrap}.small{color:#666;font-size:12px}\
tr,img,svg{break-inside:avoid}h2{break-after:avoid}@page{margin:14mm}@media print{body{margin:0;padding:0;max-width:none}}";

fn table(out: &mut String, head: &[&str], rows: &[Vec<String>]) {
    out.push_str("<table><tr>");
    for h in head {
        let _ = write!(out, "<th>{}</th>", esc(h));
    }
    out.push_str("</tr>\n");
    for r in rows {
        out.push_str("<tr>");
        for c in r {
            // marks set by the caller: right-aligned number, alarm
            let (class, c) = match c.chars().next() {
                Some('\u{1}') => (" class=\"n\"", &c[1..]),
                Some('\u{2}') => (" class=\"alarm\"", &c[1..]),
                _ => ("", c.as_str()),
            };
            let _ = write!(out, "<td{class}>{}</td>", esc(c));
        }
        out.push_str("</tr>\n");
    }
    out.push_str("</table>\n");
}

fn num(t: impl std::fmt::Display) -> String {
    format!("\u{1}{t}")
}

impl ThermoApp {
    pub(super) fn report_html(&self) -> Result<String, String> {
        if self.frame.is_none() || self.temps.is_empty() {
            return Err("noch kein Bild".into());
        }
        let (u, f) = (self.unit, &self.report);
        let title = if f.title.trim().is_empty() { "Messbericht Wärmebild" } else { f.title.trim() };
        let mut o = format!("<!DOCTYPE html>\n<html lang=\"de\"><head><meta charset=\"utf-8\"><title>{0}</title><style>{STYLE}</style></head><body>\n<h1>{0}</h1>\n", esc(title));
        let source = match &self.source {
            Source::Camera(n) => n.clone(),
            Source::Demo(_) => "Demo (berechnetes Bild, keine Messung)".into(),
            Source::Playback(pb) if pb.store.frames() > 1 => format!("{} · Bild {} von {}", pb.name, pb.index + 1, pb.store.frames()),
            Source::Playback(pb) => pb.name.clone(),
            Source::None => "Kamera getrennt – letztes Bild".into(),
        };
        let mut rows = vec![vec!["Aufgenommen".to_string(), self.picture_time().format("%d.%m.%Y %H:%M:%S").to_string()], vec!["Quelle".into(), source]];
        for (n, v) in [("Messobjekt / Ort", &f.object), ("Bearbeitet von", &f.person)] {
            if !v.trim().is_empty() {
                rows.push(vec![n.into(), v.trim().to_string()]);
            }
        }
        rows.push(vec!["Bericht erstellt".into(), format!("{} mit Wärmebild-Studio {}", chrono::Local::now().format("%d.%m.%Y %H:%M"), env!("CARGO_PKG_VERSION"))]);
        table(&mut o, &["Angabe", "Inhalt"], &rows);

        let mut png = std::io::Cursor::new(Vec::new());
        self.render_capture(4, true).write_to(&mut png, image::ImageFormat::Png).map_err(|e| e.to_string())?;
        let _ = writeln!(o, "<h2>Wärmebild</h2>\n<img alt=\"Wärmebild\" src=\"data:image/png;base64,{}\">", base64(png.get_ref()));
        table(
            &mut o,
            &["", "Maximum", "Minimum", "Mittelwert", "Bildmitte"],
            &[vec!["Ganzes Bild".into(), num(fmt_t(self.stats.max, u)), num(fmt_t(self.stats.min, u)), num(fmt_t(self.stats.mean, u)), num(fmt_t(self.stats.center, u))]],
        );

        if !self.tools.is_empty() {
            o.push_str("<h2>Messwerkzeuge</h2>\n");
            let rows: Vec<Vec<String>> = self
                .tools
                .iter()
                .map(|t| {
                    let kind = match t.shape {
                        Shape::Delta { a, b } => format!("Differenz {} minus {}", self.tool_name(a), self.tool_name(b)),
                        _ => t.kind_name().to_string(),
                    };
                    let r = &t.reading;
                    let v = |v: f32| num(t.fmt(v, u));
                    let vals = if t.shape.single() { [v(r.value), String::new(), String::new()] } else { [v(r.max), v(r.avg), v(r.min)] };
                    let eps = if t.is_diff() { String::new() } else { num(fmt_num(t.emissivity.unwrap_or(self.emission.emissivity), 2)) };
                    let mut limits = Vec::new();
                    if t.hi_on {
                        limits.push(format!("höchstens {}", t.fmt(t.hi, u)));
                    }
                    if t.lo_on {
                        limits.push(format!("mindestens {}", t.fmt(t.lo, u)));
                    }
                    let state = match (limits.is_empty(), alarm::violated(t).is_some()) {
                        (true, _) => "",
                        (_, true) => "\u{2}überschritten",
                        _ if !t.reading.value.is_finite() => "kein Wert",
                        _ => "eingehalten",
                    };
                    let [a, b, c] = vals;
                    vec![t.name.clone(), kind, a, b, c, eps, limits.join(", "), state.replace("über", if t.lo_on && r.value < t.lo { "unter" } else { "über" })]
                })
                .collect();
            table(&mut o, &["Name", "Art", "Wert / Max", "Mittel", "Min", "ε", "Grenze", "Ergebnis"], &rows);
            o.push_str("<p class=\"small\">Punkt: Mittel aus 3×3 Pixeln. Bei Bereichen und Linien wird das Maximum mit der Grenze verglichen.</p>\n");
        }

        let e = &self.emission;
        o.push_str("<h2>Einstellungen der Messung</h2>\n");
        // only a material the user has chosen, not one that happens to fit
        let mat = self.current_material().filter(|m| Some(m) == self.material.as_ref());
        table(
            &mut o,
            &["Emissionsgrad", "Reflektierte Temperatur", "Luft", "Entfernung", "Luftfeuchte", "Korrektur"],
            &[vec![
                format!("{}{}", fmt_num(e.emissivity, 2), mat.map(|m| format!(" ({m})")).unwrap_or_default()),
                num(fmt_t(e.reflected_c, u)),
                num(fmt_t(e.ambient_c, u)),
                num(format!("{} m", fmt_num(e.distance_m, 2))),
                num(format!("{} %", fmt_num(e.humidity * 100.0, 0))),
                num(fmt_diff(e.offset_c, u)),
            ]],
        );

        if self.history.times.len() > 1 && self.history.series.iter().any(|s| s.shown()) {
            let (from, to) = self.chart_range();
            let from = from.max(self.history.times[0]).min(to - 0.5);
            let _ = write!(o, "<h2>Temperaturverlauf</h2>\n{}", chart_svg(&self.history, from, to, u));
        }

        if !self.alarms.list.is_empty() && !matches!(self.source, Source::Playback(_)) {
            const MAX: usize = 100;
            o.push_str("<h2>Alarme</h2>\n");
            let rows: Vec<Vec<String>> = self.alarms.list.iter().rev().take(MAX).map(|a| a.cells(u).to_vec()).collect();
            table(&mut o, &["Beginn", "Dauer", "Werkzeug", "Grenze", "Spitzenwert"], &rows);
            if self.alarms.list.len() > MAX {
                let _ = writeln!(o, "<p class=\"small\">Die neuesten {MAX} von {} Alarmen.</p>", self.alarms.list.len());
            }
        }
        if !f.notes.trim().is_empty() {
            let _ = writeln!(o, "<h2>Bemerkungen</h2>\n<div class=\"notes\">{}</div>", esc(f.notes.trim()));
        }
        o.push_str("</body></html>\n");
        Ok(o)
    }

    pub(super) fn save_report(&mut self) -> Option<PathBuf> {
        let r = self.report_html().and_then(|html| {
            let dir = self.recording_dir()?;
            let p = dir.join(format!("{}.html", free_base(&dir, &timestamp_name("bericht"), &[".html"])));
            write_whole(&p, html.as_bytes()).map(|_| p)
        });
        match r {
            Ok(p) => {
                self.log(format!("Messbericht gespeichert: {}", p.display()));
                Some(p)
            }
            Err(e) => {
                self.alert(format!("Messbericht nicht gespeichert: {e}"));
                None
            }
        }
    }

    pub(super) fn report_window(&mut self, ctx: &egui::Context) {
        let mut open = self.report.open;
        let mut save = None;
        egui::Window::new("📄 Messbericht").open(&mut open).collapsible(false).default_pos([420.0, 140.0]).default_width(420.0).show(ctx, |ui| {
            let f = &mut self.report;
            egui::Grid::new("report").num_columns(2).spacing([10.0, 8.0]).show(ui, |ui| {
                for (label, text, hint) in [("Titel", &mut f.title, "Messbericht Wärmebild"), ("Messobjekt / Ort", &mut f.object, ""), ("Bearbeitet von", &mut f.person, "")] {
                    ui.label(label);
                    ui.add(egui::TextEdit::singleline(text).hint_text(hint).desired_width(270.0));
                    ui.end_row();
                }
                ui.label("Bemerkungen");
                ui.add(egui::TextEdit::multiline(&mut f.notes).desired_rows(4).desired_width(270.0));
                ui.end_row();
            });
            ui.label(RichText::new("Der Bericht enthält das gezeigte Bild, alle Messwerkzeuge, die Einstellungen, den Verlauf und die Alarme – in einer einzigen Datei, die jeder Browser ohne Internet öffnet und druckt. Diese Angaben stehen nur im Bericht und werden sonst nirgends gespeichert.").color(MUTED).small());
            ui.horizontal(|ui| {
                if ui.button("Speichern und öffnen").clicked() {
                    save = Some(true);
                }
                if ui.button("Nur speichern").clicked() {
                    save = Some(false);
                }
            });
        });
        self.report.open = open;
        if let Some(show) = save {
            if let Some(p) = self.save_report() {
                if show {
                    open_folder(&p); // a file opens in the program set for it
                }
                self.report.open = false;
            }
        }
    }
}

/// The visible curves as a drawing for the report.
fn chart_svg(hist: &History, from: f64, to: f64, unit: TempUnit) -> String {
    const W: f64 = 700.0;
    const H: f64 = 260.0;
    let (l, t, r, b) = (48.0, 8.0, W - 8.0, H - 26.0);
    let Some((y0, y1)) = crate::chart::value_range(hist, from, to, unit) else { return String::new() };
    let sx = |x: f64| l + (x - from) / (to - from).max(1e-6) * (r - l);
    let sy = |v: f64| b - (v - y0) / (y1 - y0).max(1e-6) * (b - t);
    let start = hist.times.first().copied().unwrap_or(0.0);
    let mut o = format!("<svg viewBox=\"0 0 {W} {H}\" width=\"100%\" font-family=\"Arial\" font-size=\"11\"><rect x=\"{l}\" y=\"{t}\" width=\"{}\" height=\"{}\" fill=\"none\" stroke=\"#888\"/>\n", r - l, b - t);
    let step = crate::chart::nice_step(y1 - y0, 6.0);
    let mut y = (y0 / step).ceil() * step;
    while y <= y1 {
        let p = sy(y);
        let _ = write!(o, "<line x1=\"{l}\" x2=\"{r}\" y1=\"{p:.1}\" y2=\"{p:.1}\" stroke=\"#ddd\"/><text x=\"{}\" y=\"{:.1}\" text-anchor=\"end\">{}</text>", l - 5.0, p + 4.0, fmt_num(y as f32, if step < 1.0 { 1 } else { 0 }));
        y += step;
    }
    for i in 0..=5 {
        let x = from + (to - from) * i as f64 / 5.0;
        if x >= start - 1e-6 {
            let anchor = if i == 5 { "end" } else { "middle" };
            let _ = write!(o, "<text x=\"{:.1}\" y=\"{}\" text-anchor=\"{anchor}\">{}</text>", sx(x), H - 10.0, crate::chart::fmt_time(x - start, to - from));
        }
    }
    let _ = write!(o, "<text x=\"4\" y=\"14\">{}</text>\n", unit.label());
    let mut legend = String::from("<p class=\"small\">");
    for s in hist.series.iter().filter(|s| s.shown()) {
        // very light screen colours are hardly visible on paper
        let c = s.color;
        let k = if c.r() as u32 * 3 + c.g() as u32 * 6 + c.b() as u32 > 1500 { 0.6 } else { 0.9 };
        let col = format!("#{:02x}{:02x}{:02x}", (c.r() as f32 * k) as u8, (c.g() as f32 * k) as u8, (c.b() as f32 * k) as u8);
        let mut part: Vec<String> = Vec::new();
        let mut flush = |part: &mut Vec<String>| {
            if part.len() > 1 {
                let _ = writeln!(o, "<polyline fill=\"none\" stroke=\"{col}\" stroke-width=\"1.4\" points=\"{}\"/>", part.join(" "));
            }
            part.clear();
        };
        for i in crate::chart::visible_points(&hist.times, &s.values, from, to, 700) {
            let v = s.values[i];
            if v.is_finite() {
                part.push(format!("{:.1},{:.1}", sx(hist.times[i]), sy(s.conv(unit, v) as f64)));
            } else {
                flush(&mut part);
            }
        }
        flush(&mut part);
        let _ = write!(legend, "<span style=\"color:{col}\">■</span> {}{} &nbsp; ", esc(&s.name), if s.diff { format!(" [{}]", s.unit(unit)) } else { String::new() });
    }
    format!("{o}</svg>\n{legend}</p>\n")
}

#[cfg(test)]
mod tests {
    use super::super::tests::measuring_app;
    use super::*;

    #[test]
    fn base64_known_values() {
        for (a, b) in [("", ""), ("f", "Zg=="), ("fo", "Zm8="), ("foo", "Zm9v"), ("foobar", "Zm9vYmFy")] {
            assert_eq!(base64(a.as_bytes()), b);
        }
    }

    #[test]
    fn report_is_complete_and_self_contained() {
        let (mut app, dir) = measuring_app("bericht");
        app.tools[0].name = "<b>Lager & Co</b>".into();
        (app.tools[0].hi_on, app.tools[0].hi) = (true, 50.0);
        (app.tools[1].lo_on, app.tools[1].lo) = (true, 60.0);
        app.report.title = "Pumpe \"3\"".into();
        app.report.notes = "Zeile 1\n<script>alert(1)</script>".into();
        for _ in 0..3 {
            app.last_sample = -1e9;
            std::thread::sleep(Duration::from_millis(5));
            app.sample_history();
        }
        for unit in [TempUnit::Celsius, TempUnit::Fahrenheit] {
            app.unit = unit;
            let h = app.report_html().unwrap();
            for t in &app.tools {
                let v = if t.shape.single() { t.reading.value } else { t.reading.avg };
                assert!(h.contains(&format!("<td class=\"n\">{}</td>", t.fmt(v, unit))), "{} fehlt", t.fmt(v, unit));
            }
            assert!(h.contains("&lt;b&gt;Lager &amp; Co&lt;/b&gt;") && h.contains("Pumpe &quot;3&quot;"));
            assert!(!h.contains("<script") && !h.contains("http") && !h.contains("src=\"//"), "nichts von außen");
            assert!(h.contains("class=\"alarm\">überschritten") && h.contains("class=\"alarm\">unterschritten"));
            assert!(h.contains("<polyline"));
            assert_eq!(h.matches("<table>").count(), h.matches("</table>").count());
            // the picture is a complete PNG
            let img = h.split("base64,").nth(1).unwrap().split('"').next().unwrap();
            assert!(img.starts_with("iVBORw0KGgo") && img.len() % 4 == 0);
        }
        let p = app.save_report().unwrap();
        assert!(p.is_file() && app.save_report().unwrap() != p, "kein Bericht wird überschrieben");
        let _ = std::fs::remove_dir_all(dir);
    }
}

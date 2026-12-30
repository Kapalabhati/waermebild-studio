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
    pages: Vec<Page>,
    /// curve and alarms at the end of a report with several pictures
    course: bool,
    next: u32,
}

const MAX_PAGES: usize = 40;

/// One collected picture: everything as it was when it was added.
struct Page {
    id: u32,
    title: String,
    notes: String,
    /// picture, values, tools, settings
    html: String,
    /// row in the overview: time, maximum, minimum, result
    cells: Vec<String>,
    thumb: TextureHandle,
}

impl Page {
    fn heading(&self, i: usize) -> String {
        match self.title.trim() {
            "" => trf!("Bild {n}", n = i + 1),
            t => t.to_string(),
        }
    }
}

fn heading(o: &mut String, tag: &str, t: &str) {
    let _ = writeln!(o, "<{tag}>{}</{tag}>", esc(t));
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

/// Only in reports with several pictures: each one begins a new sheet.
const PAGES_STYLE: &str = "h3{font-size:14px;margin:14px 0 4px;break-after:avoid}section{break-before:page}section img{max-width:76%}";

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
    fn source_text(&self) -> String {
        match &self.source {
            Source::Camera(n) => lang::camera(n),
            Source::Demo(_) => tr("Demo (berechnetes Bild, keine Messung)").into(),
            Source::Playback(pb) if pb.store.frames() > 1 => trf!("{name} · Bild {n} von {total}", name = pb.name, n = pb.index + 1, total = pb.store.frames()),
            Source::Playback(pb) => pb.name.to_string(),
            Source::None => tr("Kamera getrennt – letztes Bild").into(),
        }
    }

    /// The picture on display with its values and the settings behind them.
    fn picture_part(&self, o: &mut String, tag: &str) -> Result<(), String> {
        let u = self.unit;
        let mut png = std::io::Cursor::new(Vec::new());
        self.render_capture(4, true).write_to(&mut png, image::ImageFormat::Png).map_err(|e| e.to_string())?;
        if tag == "h2" {
            heading(o, tag, tr("Wärmebild"));
        }
        let _ = writeln!(o, "<img alt=\"{}\" src=\"data:image/png;base64,{}\">", tr("Wärmebild"), base64(png.get_ref()));
        table(
            o,
            &["", tr("Maximum"), tr("Minimum"), tr("Mittelwert"), tr("Bildmitte")],
            &[vec![tr("Ganzes Bild").into(), num(fmt_t(self.stats.max, u)), num(fmt_t(self.stats.min, u)), num(fmt_t(self.stats.mean, u)), num(fmt_t(self.stats.center, u))]],
        );

        if !self.tools.is_empty() {
            heading(o, tag, tr("Messwerkzeuge"));
            let rows: Vec<Vec<String>> = self
                .tools
                .iter()
                .map(|t| {
                    let kind = match t.shape {
                        Shape::Delta { a, b } => trf!("Differenz {a} minus {b}", a = self.tool_name(a), b = self.tool_name(b)),
                        _ => t.kind_name().to_string(),
                    };
                    let r = &t.reading;
                    let v = |v: f32| num(t.fmt(v, u));
                    let vals = if t.shape.single() { [v(r.value), String::new(), String::new()] } else { [v(r.max), v(r.avg), v(r.min)] };
                    let eps = if t.is_diff() { String::new() } else { num(fmt_num(t.emissivity.unwrap_or(self.emission.emissivity), 2)) };
                    let mut limits = Vec::new();
                    if t.hi_on {
                        limits.push(trf!("{what}höchstens {limit}", what = t.watched_text(true), limit = t.fmt(t.hi, u)));
                    }
                    if t.lo_on {
                        limits.push(trf!("{what}mindestens {limit}", what = t.watched_text(false), limit = t.fmt(t.lo, u)));
                    }
                    for (l, over) in limits.iter_mut().zip([true, false].into_iter().filter(|o| if *o { t.hi_on } else { t.lo_on })) {
                        if t.wait(over) > 0.0 {
                            *l = trf!("{limit} (Alarm nach {secs} s)", limit = l, secs = fmt_num(t.wait(over), 1));
                        }
                    }
                    limits.extend([true, false].into_iter().filter(|up| t.rate.on(*up)).map(|up| trf!("Alarm, wenn: {what}", what = rate::rate_text(up, t.rate.most, u))));
                    let state = match alarm::violations(t) {
                        _ if limits.is_empty() => String::new(),
                        [None, None] if t.fast.contains(&true) => format!("\u{2}{}", tr("zu schnelle Änderung")),
                        [Some(_), Some(_)] => format!("\u{2}{}", tr("über- und unterschritten")),
                        [Some(_), None] => format!("\u{2}{}", tr("überschritten")),
                        [None, Some(_)] => format!("\u{2}{}", tr("unterschritten")),
                        _ if !t.reading.value.is_finite() => tr("kein Wert").to_string(),
                        _ => tr("eingehalten").to_string(),
                    };
                    let [a, b, c] = vals;
                    vec![t.name.clone(), kind, a, b, c, eps, limits.join(", "), state]
                })
                .collect();
            table(o, &[tr("Name"), tr("Art"), tr("Wert / Max"), tr("Mittel"), tr("Min"), "ε", tr("Grenze"), tr("Ergebnis")], &rows);
            let _ = writeln!(o, "<p class=\"small\">{}</p>", tr("Punkt: Mittel aus 3×3 Pixeln. Bei Bereichen und Linien steht vor der Grenze, welcher Wert mit ihr verglichen wird."));
        }

        let e = &self.emission;
        heading(o, tag, tr("Einstellungen der Messung"));
        // only a material the user has chosen, not one that happens to fit
        let mat = self.current_material().filter(|m| Some(m) == self.material.as_ref());
        table(
            o,
            &[tr("Emissionsgrad"), tr("Reflektierte Temperatur"), tr("Luft"), tr("Entfernung"), tr("Luftfeuchte"), tr("Korrektur")],
            &[vec![
                format!("{}{}", fmt_num(e.emissivity, 2), mat.map(|m| format!(" ({})", lang::material(&m))).unwrap_or_default()),
                num(fmt_t(e.reflected_c, u)),
                num(fmt_t(e.ambient_c, u)),
                num(format!("{} m", fmt_num(e.distance_m, 2))),
                num(format!("{} %", fmt_num(e.humidity * 100.0, 0))),
                num(fmt_diff(e.offset_c, u)),
            ]],
        );
        if !e.cal.is_empty() {
            let list: Vec<String> = e.cal.points().iter().map(|p| super::calib::point_text(*p, u)).collect();
            let _ = writeln!(o, "<p class=\"small\">{}</p>", esc(&trf!("Abgleich mit Messpunkten (angezeigt → wahr): {list}", list = list.join("; "))));
        }
        Ok(())
    }

    /// Curve, marks and alarms.
    fn course_part(&self, o: &mut String) {
        let (u, tag) = (self.unit, "h2");
        if self.history.times.len() > 1 && self.history.series.iter().any(|s| s.shown()) {
            let (from, to) = self.chart_range();
            let from = from.max(self.history.times[0]).min(to - 0.5);
            heading(o, tag, tr("Temperaturverlauf"));
            o.push_str(&chart_svg(&self.history, from, to, u));
            let origin = self.history_origin();
            let marks: Vec<Vec<String>> = self
                .history
                .marks_in(from, to)
                .map(|(t, text)| vec![date_time(origin + chrono::Duration::milliseconds((t * 1000.0).round() as i64)), crate::chart::fmt_time(t - self.history.times[0], to - from), text.clone()])
                .collect();
            if !marks.is_empty() {
                table(o, &[tr("Uhrzeit"), tr("Zeit im Verlauf"), tr("Marke")], &marks);
            }
        }

        if !self.alarms.list.is_empty() && !matches!(self.source, Source::Playback(_)) {
            const MAX: usize = 100;
            heading(o, tag, tr("Alarme"));
            let rows: Vec<Vec<String>> = self.alarms.list.iter().rev().take(MAX).map(|a| a.cells(u).to_vec()).collect();
            table(o, &[tr("Beginn"), tr("Dauer"), tr("Werkzeug"), tr("Grenze"), tr("Spitzenwert")], &rows);
            if self.alarms.list.len() > MAX {
                let _ = writeln!(o, "<p class=\"small\">{}</p>", trf!("Die neuesten {MAX} von {n} Alarmen.", MAX = MAX, n = self.alarms.list.len()));
            }
        }
    }

    /// Beginning of the file up to the title.
    fn report_head(&self, style: &str) -> String {
        let f = &self.report;
        let title = if f.title.trim().is_empty() { tr("Messbericht Wärmebild") } else { f.title.trim() };
        format!("<!DOCTYPE html>\n<html lang=\"{1}\"><head><meta charset=\"utf-8\"><title>{0}</title><style>{style}</style></head><body>\n<h1>{0}</h1>\n", esc(title), tr("de|Sprachkürzel"))
    }

    /// Table with what the user wrote and the date of the report.
    fn details(&self, o: &mut String, mut rows: Vec<Vec<String>>) {
        let f = &self.report;
        for (n, v) in [(tr("Messobjekt / Ort"), &f.object), (tr("Bearbeitet von"), &f.person)] {
            if !v.trim().is_empty() {
                rows.push(vec![n.into(), v.trim().to_string()]);
            }
        }
        rows.push(vec![tr("Bericht erstellt").into(), trf!("{time} mit Wärmebild-Studio {version}", time = &date_time(chrono::Local::now())[..16], version = env!("CARGO_PKG_VERSION"))]);
        table(o, &[tr("Angabe"), tr("Inhalt")], &rows);
    }

    fn report_end(&self, o: &mut String) {
        let notes = self.report.notes.trim();
        if !notes.is_empty() {
            heading(o, "h2", tr("Bemerkungen"));
            let _ = writeln!(o, "<div class=\"notes\">{}</div>", esc(notes));
        }
        o.push_str("</body></html>\n");
    }

    pub(super) fn report_html(&self) -> Result<String, String> {
        if !self.report.pages.is_empty() {
            return Ok(self.pages_html());
        }
        if self.frame.is_none() || self.temps.is_empty() {
            return Err(tr("noch kein Bild").into());
        }
        let mut o = self.report_head(STYLE);
        self.details(&mut o, vec![vec![tr("Aufgenommen").to_string(), date_time(self.picture_time())], vec![tr("Quelle").into(), self.source_text()]]);
        self.picture_part(&mut o, "h2")?;
        self.course_part(&mut o);
        self.report_end(&mut o);
        Ok(o)
    }

    /// Report with the collected pictures.
    fn pages_html(&self) -> String {
        let f = &self.report;
        let mut o = self.report_head(&format!("{STYLE}{PAGES_STYLE}"));
        self.details(&mut o, vec![vec![tr("Anzahl der Bilder").to_string(), f.pages.len().to_string()]]);
        heading(&mut o, "h2", tr("Übersicht"));
        let rows: Vec<Vec<String>> = f.pages.iter().enumerate().map(|(i, p)| [vec![num(i + 1), p.heading(i)], p.cells.clone()].concat()).collect();
        table(&mut o, &[tr("Nr."), tr("Bild|Bericht"), tr("Aufgenommen"), tr("Maximum"), tr("Minimum"), tr("Ergebnis")], &rows);
        for (i, p) in f.pages.iter().enumerate() {
            o.push_str("<section>\n");
            heading(&mut o, "h2", &format!("{}. {}", i + 1, p.heading(i)));
            if !p.notes.trim().is_empty() {
                let _ = writeln!(o, "<div class=\"notes\">{}</div>", esc(p.notes.trim()));
            }
            o.push_str(&p.html);
            o.push_str("</section>\n");
        }
        if f.course {
            self.course_part(&mut o);
        }
        self.report_end(&mut o);
        o
    }

    /// Keeps the picture on display, as it is now, for the report.
    pub(super) fn add_page(&mut self) -> Result<(), String> {
        if self.frame.is_none() || self.temps.is_empty() {
            return Err(tr("noch kein Bild").into());
        }
        if self.report.pages.len() >= MAX_PAGES {
            return Err(trf!("höchstens {MAX} Bilder in einem Bericht", MAX = MAX_PAGES));
        }
        let (u, time) = (self.unit, date_time(self.picture_time()));
        let mut html = format!("<p class=\"small\">{} · {}</p>\n", esc(&time), esc(&self.source_text()));
        self.picture_part(&mut html, "h3")?;
        let watched = self.tools.iter().any(|t| t.hi_on || t.lo_on || t.rate.used());
        let bad: Vec<&str> = self.tools.iter().filter(|t| alarm::violations(t).iter().any(|v| v.is_some()) || t.fast.contains(&true)).map(|t| t.name.as_str()).collect();
        // an unmeasured tool must not be reported as within its limit
        let unknown = self.tools.iter().any(|t| (t.hi_on || t.lo_on) && !t.reading.value.is_finite());
        let result = match () {
            _ if !bad.is_empty() => format!("\u{2}{}", trf!("Grenze verletzt: {names}", names = bad.join(", "))),
            _ if unknown => tr("kein Wert").into(),
            _ if watched => tr("eingehalten").into(),
            _ => String::new(),
        };
        let cells = vec![time, num(fmt_t(self.stats.max, u)), num(fmt_t(self.stats.min, u)), result];
        let small = self.render_capture(1, false);
        let small = image::imageops::thumbnail(&small, 96, (96 * small.height() / small.width().max(1)).clamp(1, 128));
        let pic = egui::ColorImage::from_rgb([small.width() as usize, small.height() as usize], small.as_raw());
        self.report.next += 1;
        let thumb = self.egui_ctx.load_texture(format!("bericht{}", self.report.next), pic, egui::TextureOptions::LINEAR);
        self.report.pages.push(Page { id: self.report.next, title: String::new(), notes: String::new(), html, cells, thumb });
        Ok(())
    }

    fn pages_ui(ui: &mut egui::Ui, f: &mut ReportForm) {
        let (mut del, mut swap) = (None, None);
        let n = f.pages.len();
        for (i, p) in f.pages.iter_mut().enumerate() {
            ui.push_id(p.id, |ui| {
                ui.horizontal(|ui| {
                    ui.add(egui::Image::new(&p.thumb).max_size(Vec2::new(84.0, 84.0))).on_hover_text(&p.cells[0]);
                    ui.vertical(|ui| {
                        ui.horizontal(|ui| {
                            let hint = p.heading(i);
                            ui.add(egui::TextEdit::singleline(&mut p.title).hint_text(hint).desired_width(170.0)).on_hover_text(tr("Überschrift dieses Bildes"));
                            if ui.add_enabled(i > 0, egui::Button::new("⬆")).on_hover_text(tr("nach oben")).clicked() {
                                swap = Some((i, i - 1));
                            }
                            if ui.add_enabled(i + 1 < n, egui::Button::new("⬇")).on_hover_text(tr("nach unten")).clicked() {
                                swap = Some((i, i + 1));
                            }
                            if ui.button("🗑").on_hover_text(tr("Bild aus dem Bericht nehmen")).clicked() {
                                del = Some(i);
                            }
                        });
                        ui.add(egui::TextEdit::multiline(&mut p.notes).hint_text(tr("Bemerkung zu diesem Bild")).desired_rows(2).desired_width(290.0));
                    });
                });
            });
        }
        if let Some((a, b)) = swap {
            f.pages.swap(a, b);
        }
        if let Some(i) = del {
            f.pages.remove(i);
        }
    }

    pub(super) fn save_report(&mut self) -> Option<PathBuf> {
        let r = self.report_html().and_then(|html| {
            let dir = self.recording_dir()?;
            let p = dir.join(format!("{}.html", free_base(&dir, &timestamp_name("bericht"), &[".html"])));
            write_whole(&p, html.as_bytes()).map(|_| p)
        });
        match r {
            Ok(p) => {
                self.log(trf!("Messbericht gespeichert: {path}", path = p.display()));
                Some(p)
            }
            Err(e) => {
                self.alert(trf!("Messbericht nicht gespeichert: {e}", e = e));
                None
            }
        }
    }

    pub(super) fn report_window(&mut self, ctx: &egui::Context) {
        let mut open = self.report.open;
        let (mut save, mut add) = (None, false);
        egui::Window::new(tr("📄 Messbericht")).open(&mut open).collapsible(false).default_pos([420.0, 140.0]).default_width(420.0).show(ctx, |ui| {
            let most = (ctx.content_rect().height() - 190.0).max(200.0);
            egui::ScrollArea::vertical().max_height(most).show(ui, |ui| {
                let f = &mut self.report;
                egui::Grid::new("report").num_columns(2).spacing([10.0, 8.0]).show(ui, |ui| {
                    for (label, text, hint) in [(tr("Titel"), &mut f.title, tr("Messbericht Wärmebild")), (tr("Messobjekt / Ort"), &mut f.object, ""), (tr("Bearbeitet von"), &mut f.person, "")] {
                        ui.label(label);
                        ui.add(egui::TextEdit::singleline(text).hint_text(hint).desired_width(270.0));
                        ui.end_row();
                    }
                    ui.label(tr("Bemerkungen"));
                    ui.add(egui::TextEdit::multiline(&mut f.notes).desired_rows(3).desired_width(270.0));
                    ui.end_row();
                });
                ui.horizontal_wrapped(|ui| {
                    add = ui.add_enabled(f.pages.len() < MAX_PAGES, egui::Button::new(tr("➕ Gezeigtes Bild aufnehmen"))).on_hover_text(tr("Mehrere Bilder in einem Bericht: jedes mit seinen Messwerten und Einstellungen von jetzt. Dazwischen können Sie weitermessen oder andere Aufnahmen öffnen.")).clicked();
                    if !f.pages.is_empty() {
                        ui.label(trf!("Im Bericht: {n}", n = f.pages.len()));
                        if ui.button(tr("Alle entfernen")).clicked() {
                            f.pages.clear();
                        }
                    }
                });
                Self::pages_ui(ui, f);
                if f.pages.is_empty() {
                    ui.label(RichText::new(tr("Der Bericht enthält das gezeigte Bild, alle Messwerkzeuge, die Einstellungen, den Verlauf und die Alarme – in einer einzigen Datei, die jeder Browser ohne Internet öffnet und druckt. Diese Angaben stehen nur im Bericht und werden sonst nirgends gespeichert.")).color(colors().muted).small());
                } else {
                    ui.checkbox(&mut f.course, tr("Verlauf und Alarme anfügen")).on_hover_text(tr("Der Verlauf und die Alarme, wie sie beim Speichern zu sehen sind."));
                    ui.label(RichText::new(tr("In den Bericht kommen nur die aufgenommenen Bilder. Die Sammlung bleibt bis zum Beenden des Programms erhalten; Sprache und Einheit gelten wie beim Aufnehmen.")).color(colors().muted).small());
                }
            });
            ui.horizontal(|ui| {
                if ui.button(tr("Speichern und öffnen")).clicked() {
                    save = Some(true);
                }
                if ui.button(tr("Nur speichern")).clicked() {
                    save = Some(false);
                }
            });
        });
        self.report.open = open;
        if add {
            if let Err(e) = self.add_page() {
                self.alert(trf!("Bild nicht in den Bericht aufgenommen: {e}", e = e));
            }
        }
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
    let temps = crate::chart::value_range(hist, from, to, unit);
    let diffs = crate::chart::diff_range(hist, from, to, unit);
    if temps.is_none() && diffs.is_none() {
        return String::new();
    }
    let (l, t, r, b) = (48.0, 8.0, if diffs.is_some() { W - 44.0 } else { W - 8.0 }, H - 26.0);
    let sx = |x: f64| l + (x - from) / (to - from).max(1e-6) * (r - l);
    let sy = |v: f64, y: (f64, f64)| b - (v - y.0) / (y.1 - y.0).max(1e-6) * (b - t);
    let start = hist.times.first().copied().unwrap_or(0.0);
    let mut o = format!("<svg viewBox=\"0 0 {W} {H}\" width=\"100%\" font-family=\"Arial\" font-size=\"11\"><rect x=\"{l}\" y=\"{t}\" width=\"{}\" height=\"{}\" fill=\"none\" stroke=\"#888\"/>\n", r - l, b - t);
    let line = |p: f64| format!("<line x1=\"{l}\" x2=\"{r}\" y1=\"{p:.1}\" y2=\"{p:.1}\" stroke=\"#ddd\"/>");
    if let Some(range) = temps {
        for (v, text) in crate::chart::ticks(range, 6.0, false) {
            let p = sy(v, range);
            let _ = write!(o, "{}<text x=\"{}\" y=\"{:.1}\" text-anchor=\"end\">{text}</text>", line(p), l - 5.0, p + 4.0);
        }
        let _ = writeln!(o, "<text x=\"4\" y=\"14\">{}</text>", unit.label());
    }
    // differences: own scale at the right
    if let Some(range) = diffs {
        for (v, text) in crate::chart::ticks(range, 6.0, true) {
            let p = sy(v, range);
            if temps.is_none() {
                o.push_str(&line(p));
            }
            let _ = write!(o, "<line x1=\"{r}\" x2=\"{}\" y1=\"{p:.1}\" y2=\"{p:.1}\" stroke=\"#888\"/><text x=\"{}\" y=\"{:.1}\">{text}</text>", r + 4.0, r + 7.0, p + 4.0);
        }
        let _ = writeln!(o, "<text x=\"{}\" y=\"{}\" text-anchor=\"end\">ΔT {}</text>", W - 2.0, H - 10.0, unit.diff_label());
    }
    for i in 0..=5 {
        let x = from + (to - from) * i as f64 / 5.0;
        if x >= start - 1e-6 {
            let anchor = if i == 5 { "end" } else { "middle" };
            let _ = write!(o, "<text x=\"{:.1}\" y=\"{}\" text-anchor=\"{anchor}\">{}</text>", sx(x), H - 10.0, crate::chart::fmt_time(x - start, to - from));
        }
    }
    let mut legend = String::from("<p class=\"small\">");
    for s in hist.series.iter().filter(|s| s.shown()) {
        // very light screen colours are hardly visible on paper
        let c = s.color;
        let k = if c.r() as u32 * 3 + c.g() as u32 * 6 + c.b() as u32 > 1500 { 0.6 } else { 0.9 };
        let col = format!("#{:02x}{:02x}{:02x}", (c.r() as f32 * k) as u8, (c.g() as f32 * k) as u8, (c.b() as f32 * k) as u8);
        let Some(range) = (if s.diff { diffs } else { temps }) else { continue };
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
                part.push(format!("{:.1},{:.1}", sx(hist.times[i]), sy(s.conv(unit, v) as f64, range)));
            } else {
                flush(&mut part);
            }
        }
        flush(&mut part);
        let _ = write!(legend, "<span style=\"color:{col}\">■</span> {}{} &nbsp; ", esc(&s.name), if s.diff { format!(" [{}, {}]", s.unit(unit), tr("rechte Skala")) } else { String::new() });
    }
    let marks: Vec<(f64, String)> = hist.marks_in(from, to).map(|m| (sx(m.0), crate::chart::short_mark(&m.1))).collect();
    // about 6 points for a letter
    let rows = crate::chart::label_rows(marks.iter().map(|m| (m.0 as f32, m.1.chars().count() as f32 * 6.0 + 6.0)));
    for ((x, text), row) in marks.iter().zip(rows) {
        let right = x + text.chars().count() as f64 * 6.0 > r;
        let (dx, anchor) = if right { (-3.0, "end") } else { (3.0, "start") };
        let _ = writeln!(o, "<line x1=\"{x:.1}\" x2=\"{x:.1}\" y1=\"{t}\" y2=\"{b}\" stroke=\"#333\" stroke-dasharray=\"4 3\"/><text x=\"{:.1}\" y=\"{}\" text-anchor=\"{anchor}\">{}</text>", x + dx, t + 11.0 + row as f64 * 12.0, esc(text));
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

    /// Without a difference the drawing has one scale, with one a second scale at the right.
    #[test]
    fn drawing_with_and_without_differences() {
        let mut h = History::new();
        h.ensure(1, "P1 <x>", HOT, false);
        for i in 0..20 {
            h.push(i as f64, &[(1, 300.0 + i as f32)]);
        }
        let plain = chart_svg(&h, 0.0, 19.0, TempUnit::Celsius);
        assert!(plain.contains("width=\"644\"") && !plain.contains("ΔT") && !plain.contains("rechte Skala"));
        h.ensure(2, "D1", COLD, true);
        h.series[1].values = (0..20).map(|i| i as f32 * 0.1).collect();
        let both = chart_svg(&h, 0.0, 19.0, TempUnit::Fahrenheit);
        assert!(both.contains("ΔT °F") && both.contains("D1 [°F, rechte Skala]") && both.contains(">+1,0</text>"), "{both}");
        // both curves use the height
        for part in both.split("points=\"").skip(1) {
            let y: Vec<f64> = part.split('"').next().unwrap().split(' ').map(|p| p.split(',').nth(1).unwrap().parse().unwrap()).collect();
            assert!(y[0] - y[19] > 100.0, "{y:?}");
        }
        h.series[0].visible = false;
        let only = chart_svg(&h, 0.0, 19.0, TempUnit::Celsius);
        assert!(only.contains("ΔT K") && !only.contains(">°C<") && only.matches("<polyline").count() == 1);
    }

    #[test]
    fn report_names_the_value_that_counts() {
        let (mut app, dir) = measuring_app("bericht_kennwert");
        let t = &mut app.tools[1]; // 26,5 … 39,0 … 52,7
        (t.hi_on, t.hi, t.hi_metric) = (true, 38.0, Metric::Avg);
        (t.lo_on, t.lo, t.lo_metric) = (true, 27.0, Metric::Min);
        let h = app.report_html().unwrap();
        assert!(h.contains("<td>Mittel höchstens 38,0 °C, Min mindestens 27,0 °C</td>"));
        assert!(h.contains("class=\"alarm\">über- und unterschritten"));
        (app.tools[1].hi, app.tools[1].lo) = (40.0, 26.0);
        assert!(app.report_html().unwrap().contains("<td>eingehalten</td>"));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn report_in_english() {
        let (mut app, dir) = measuring_app("bericht_englisch");
        let t = &mut app.tools[1];
        (t.hi_on, t.hi, t.hi_metric) = (true, 38.0, Metric::Avg);
        lang::set(lang::Lang::En);
        let h = app.report_html().unwrap();
        lang::set(lang::Lang::De);
        assert!(h.starts_with("<!DOCTYPE html>\n<html lang=\"en\">") && h.contains("38.0 °C") && !h.contains("38,0"));
        let visible: String = h.split('<').filter(|p| !p.starts_with("img") && !p.starts_with("style")).filter_map(|p| p.split_once('>')).map(|p| format!("{}\n", p.1)).collect();
        // names given by the user stay
        let visible = visible.replace("Wärmebild-Studio", "");
        for word in ["Mittel", "Bereich", "Punkt", "Einstellungen", "höchstens", "ä", "ö", "ü"] {
            assert!(!visible.contains(word), "{word} in:\n{visible}");
        }
        assert!(app.report_html().unwrap().contains("<html lang=\"de\">"));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn report_with_several_pictures() {
        let (mut app, dir) = measuring_app("bericht_mehrere");
        assert!(app.report.pages.is_empty());
        app.add_page().unwrap();
        // measuring goes on: the first picture keeps its values
        let first = app.tools[0].fmt(app.tools[0].reading.value, app.unit);
        (app.tools[0].hi_on, app.tools[0].hi) = (true, -50.0);
        app.emission.emissivity = 0.5;
        app.process(&app.egui_ctx.clone());
        let second = app.tools[0].fmt(app.tools[0].reading.value, app.unit);
        assert_ne!(first, second);
        app.add_page().unwrap();
        app.report.pages[0].title = "Lager <links>".into();
        app.report.pages[1].notes = "zu heiß & laut".into();
        let h = app.report_html().unwrap();
        assert_eq!((h.matches("<section>").count(), h.matches("</section>").count(), h.matches("base64,").count()), (2, 2, 2));
        let parts: Vec<&str> = h.split("<section>").collect();
        assert!(parts[1].contains("<h2>1. Lager &lt;links&gt;</h2>") && parts[1].contains(&first) && !parts[1].contains(&second));
        assert!(parts[2].contains("<h2>2. Bild 2</h2>") && parts[2].contains(&second) && parts[2].contains("zu heiß &amp; laut") && parts[2].contains(">0,50"));
        assert!(parts[0].contains(&format!("class=\"alarm\">Grenze verletzt: {}", app.tools[0].name)), "{}", parts[0]);
        assert_eq!(h.matches("<table>").count(), h.matches("</table>").count());
        assert!(!h.contains("http") && !h.contains("<h2>Alarme") && !h.contains("<h2>Temperaturverlauf"));
        // other order; the curve only when wanted
        app.report.pages.swap(0, 1);
        app.report.course = true;
        for _ in 0..3 {
            app.last_sample = -1e9;
            std::thread::sleep(Duration::from_millis(5));
            app.sample_history();
        }
        let h = app.report_html().unwrap();
        assert!(h.contains("<h2>2. Lager &lt;links&gt;</h2>") && h.contains("<h2>Temperaturverlauf"));
        // it can be saved without any picture on display
        app.stop_source();
        (app.frame, app.temps) = (None, Vec::new());
        assert!(app.add_page().is_err());
        assert!(std::fs::read_to_string(app.save_report().unwrap()).unwrap().contains("<h2>1. Bild 1</h2>"));
        app.report.pages.clear();
        assert!(app.report_html().is_err(), "ohne Sammlung wie immer");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn number_of_pictures_is_limited() {
        let (mut app, dir) = measuring_app("bericht_viele");
        for _ in 0..MAX_PAGES {
            app.add_page().unwrap();
        }
        assert!(app.add_page().unwrap_err().contains("40") && app.report.pages.len() == MAX_PAGES);
        let _ = std::fs::remove_dir_all(dir);
    }
}

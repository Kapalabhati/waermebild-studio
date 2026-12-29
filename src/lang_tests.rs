//! Finds texts that were forgotten: reads the source code and the table of translations.

use crate::lang::{self, english, tr, Lang, LangChoice};
use std::collections::{BTreeSet, HashSet};
use std::path::Path;

const TABLE: &str = include_str!("lang/en.rs");

/// One string of the source code.
struct Literal {
    file: String,
    line: usize,
    /// code right before it
    before: String,
    text: String,
}

/// Program code without tests: (file, text).
fn sources() -> Vec<(String, String)> {
    fn walk(dir: &Path, root: &Path, out: &mut Vec<(String, String)>) {
        for e in std::fs::read_dir(dir).unwrap() {
            let p = e.unwrap().path();
            let name = p.strip_prefix(root).unwrap().to_string_lossy().replace('\\', "/");
            if p.is_dir() {
                walk(&p, root, out);
            } else if name.ends_with(".rs") && name != "lang_tests.rs" && name != "lang/en.rs" {
                let s = std::fs::read_to_string(&p).unwrap().replace("\r\n", "\n");
                let end = s.find("#[cfg(test)]\nmod tests {").or_else(|| s.find("#[cfg(test)]\npub(super) mod tests {")).unwrap_or(s.len());
                out.push((name, s[..end].to_string()));
            }
        }
    }
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut out = Vec::new();
    walk(&root, &root, &mut out);
    assert!(out.len() > 15);
    out
}

/// Strings of Rust code; comments and single characters are skipped.
fn literals(file: &str, code: &str) -> Vec<Literal> {
    let c: Vec<char> = code.chars().collect();
    let (mut i, mut line, mut out) = (0, 1, Vec::new());
    let starts = |i: usize, s: &str| s.chars().enumerate().all(|(k, x)| c.get(i + k) == Some(&x));
    while i < c.len() {
        if c[i] == '\n' {
            line += 1;
            i += 1;
        } else if starts(i, "//") {
            while i < c.len() && c[i] != '\n' {
                i += 1;
            }
        } else if c[i] == '\'' && (c.get(i + 2) == Some(&'\'') || c.get(i + 1) == Some(&'\\')) {
            i += 2;
            while c[i] != '\'' {
                i += 1;
            }
            i += 1;
        } else if c[i] == '"' || starts(i, "r##\"") {
            let raw = c[i] == 'r';
            let before: String = c[i.saturating_sub(40)..i].iter().collect();
            let begun = line;
            i += if raw { 4 } else { 1 };
            let mut text = String::new();
            while !(if raw { starts(i, "\"##") } else { c[i] == '"' }) {
                line += (c[i] == '\n') as usize;
                if c[i] == '\\' && !raw {
                    i += 1;
                    match c[i] {
                        'n' => text.push('\n'),
                        't' => text.push('\t'),
                        'r' => text.push('\r'),
                        '0' => text.push('\0'),
                        'u' => {
                            let end = (i..).find(|k| c[*k] == '}').unwrap();
                            let hex: String = c[i + 2..end].iter().collect();
                            text.push(char::from_u32(u32::from_str_radix(&hex, 16).unwrap()).unwrap());
                            i = end;
                        }
                        '\n' => {
                            line += 1;
                            while c[i + 1].is_whitespace() {
                                line += (c[i + 1] == '\n') as usize;
                                i += 1;
                            }
                        }
                        x => text.push(x),
                    }
                } else {
                    text.push(c[i]);
                }
                i += 1;
            }
            i += if raw { 3 } else { 1 };
            out.push(Literal { file: file.into(), line: begun, before, text });
        } else {
            i += 1;
        }
    }
    out
}

fn all_literals() -> Vec<Literal> {
    sources().iter().flat_map(|(f, s)| literals(f, s)).collect()
}

/// Given to `tr`, `trf!` or `txt`?
fn is_key(l: &Literal) -> bool {
    let b = l.before.trim_end();
    ["tr(", "txt(", "trf!("].iter().any(|f| b.strip_suffix(f).is_some_and(|r| !r.ends_with(|c: char| c.is_alphanumeric() || c == '_')))
}

fn table() -> Vec<(String, String)> {
    let l: Vec<Literal> = literals("en.rs", TABLE);
    assert!(l.len() % 2 == 0);
    l.chunks(2).map(|p| (p[0].text.clone(), p[1].text.clone())).collect()
}

fn placeholders(s: &str) -> BTreeSet<&str> {
    s.split('{').skip(1).filter_map(|p| p.split_once('}')).map(|p| p.0).collect()
}

#[test]
fn every_text_has_a_translation() {
    let keys: Vec<Literal> = all_literals().into_iter().filter(is_key).collect();
    assert!(keys.len() > 500, "nur {} Texte gefunden", keys.len());
    let missing: Vec<String> = keys.iter().filter(|l| english(&l.text).is_none()).map(|l| format!("{}:{} „{}“", l.file, l.line, l.text)).collect();
    assert!(missing.is_empty(), "ohne englischen Text:\n{}", missing.join("\n"));
}

#[test]
fn table_is_clean() {
    let used: HashSet<String> = all_literals().into_iter().map(|l| l.text).collect();
    let mut seen = HashSet::new();
    let mut bad = Vec::new();
    for (de, en) in table() {
        if en.trim().is_empty() {
            bad.push(format!("leer: {de}"));
        }
        if placeholders(&de) != placeholders(&en) {
            bad.push(format!("Platzhalter: {de} / {en}"));
        }
        if en.replace("Wärmebild-Studio", "").contains(['ä', 'ö', 'ü', 'ß', 'Ä', 'Ö', 'Ü', '„']) {
            bad.push(format!("noch deutsch: {en}"));
        }
        if !used.contains(&de) {
            bad.push(format!("unbenutzt: {de}"));
        }
        if !seen.insert(de.clone()) {
            bad.push(format!("doppelt: {de}"));
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

/// Placeholders of a text are exactly the values given behind it.
#[test]
fn templates_get_their_values() {
    let mut bad = Vec::new();
    for (file, code) in sources() {
        for l in literals(&file, &code).iter().filter(|l| l.before.trim_end().ends_with("trf!(")) {
            let at = code.find(&format!("trf!(\"{}\"", l.text.replace('\\', "\\\\").replace('"', "\\\"").replace('\n', "\\n")));
            let Some(at) = at else { continue };
            // up to the closing bracket of the macro
            let (mut depth, mut end) = (0, at);
            for (i, c) in code[at..].char_indices() {
                depth += (c == '(') as i32 - (c == ')') as i32;
                if c == ')' && depth == 0 {
                    end = at + i;
                    break;
                }
            }
            for p in placeholders(&l.text) {
                if !code[at..end].contains(&format!("{p} = ")) {
                    bad.push(format!("{file}: {{{p}}} fehlt in „{}“", l.text));
                }
            }
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

/// Strings that look like texts and are none: why, where, which.
const NOT_TRANSLATED: &[(&str, &str, &[&str])] = &[
    ("tables and CAN signals, the same in every language", "app/alarm.rs", &["über", "Demo", "Beginn", "Ende", "Dauer [s]", "Werkzeug", "Grenze", "Grenzwert", "Spitzenwert", "Einheit", "Quelle", "Foto", "läuft noch", "{}Rohdaten", "Anstieg", "Abfall"]),
    ("tables, the same in every language", "app/batch.rs", &["Datei", "Beginn", "Bilder", "Dauer [s]", "Max [{u}]", "Min [{u}]", "Mittel [{u}]", "Max", "Mittel", "Min", "Grenze überschritten", "Emissionsgrad", "Hinweis", "nicht ausgewertet: {}", "abgebrochen: {missing} weitere Aufnahmen fehlen"]),
    ("the same in every language", "app/report.rs", &["h3{font-size:14px;margin:14px 0 4px;break-after:avoid}section{break-before:page}section img{max-width:76%}", " class=\"alarm\"", "<text x=\"{}\" y=\"{}\" text-anchor=\"end\">ΔT {}</text>", "<span style=\"color:{col}\">■</span> {}{} &nbsp; ", "body{font:14px/1.45 'Segoe UI',Arial,sans-serif;color:#1a1a1a;max-width:190mm;margin:12mm auto;padding:0 6mm}h1{font-size:24px;margin:0 0 4px}h2{font-size:17px;margin:22px 0 6px;border-bottom:1px solid #bbb}table{border-collapse:collapse;width:100%}td,th{border:1px solid #ccc;padding:4px 7px;text-align:left;vertical-align:top}th{background:#f0f0f0}td.n{text-align:right;white-space:nowrap}img{max-width:100%;display:block;margin:10px 0}.alarm{color:#b00000;font-weight:bold}.notes{white-space:pre-wrap}.small{color:#666;font-size:12px}tr,img,svg{break-inside:avoid}h2{break-after:avoid}@page{margin:14mm}@media print{body{margin:0;padding:0;max-width:none}}"]),
    ("folders and settings, read again by the program", "app.rs", &["über", "Documents", "Wärmebild-Studio"]),
    ("tables and CAN signals, the same in every language", "app.rs", &["Zeit", "Millisekunden", "Verdichtet auf [s]", "Marke", "Max [{u}]", "Min [{u}]", "Mittel [{u}]", "Mitte [{u}]", "Max", "Mittel", "Min", "Emissionsgrad", "Bild_Max", "Hoechste Temperatur im Bild", "Bild_Min", "Niedrigste Temperatur im Bild", "Bild_Mitte", "Temperatur in der Bildmitte", "Bild_Mittel", "Mittelwert des ganzen Bildes", "Messpunkt {} (x {}, y {})", "Differenz {} minus {} in K", "{}_Max", "{pos}: Maximum", "{}_Mittel", "{pos}: Mittelwert", "{}_Min", "{pos}: Minimum"]),
    ("the same in every language", "app.rs", &["PCAN-USB {}", "PCAN-USB {c}"]),
    ("values for other programs and the web pages", "app.rs", &["\"Wert\":{}", "Live: {name}", "Demo", "Datei: {}", "keine Quelle", "Position {} / {}", "Max {} · Ø {} · Min {}"]),
    ("names of the languages, names of cameras", "app.rs", &["Sprache / Language", "Language / Sprache"]),
    ("file and driver of the CAN bus", "can.rs", &["Ae", "Oe", "Ue", "Mittel", "VERSION \"\"\n\n\nNS_ :\n\tCM_\n\tBA_DEF_\n\tBA_\n\tVAL_\n\tBA_DEF_DEF_\n\nBS_:\n\nBU_: WBS\n\n", "BO_ {} {}: 8 WBS\n", " SG_ {} : {}|16@1- (0.1,0) [-3276.8|3276.7] \"degC\" Vector__XXX\n", "\nCM_ BU_ WBS \"Waermebild-Studio (Waermebildkamera)\";\n", "CM_ BO_ {} \"Messwerte der Waermebildkamera\";\n", "CM_ SG_ {} {} \"{}\";\n", "BA_DEF_ BO_ \"GenMsgCycleTime\" INT 0 65535;\n", "BA_DEF_ BO_ \"GenMsgSendType\" ENUM \"Cyclic\",\"NotUsed\";\n", "BA_DEF_ \"BusType\" STRING ;\n", "BA_DEF_DEF_ \"GenMsgCycleTime\" 0;\n", "BA_DEF_DEF_ \"GenMsgSendType\" \"Cyclic\";\n", "BA_DEF_DEF_ \"BusType\" \"CAN\";\n", "BA_ \"GenMsgCycleTime\" BO_ {} {};\n", "VAL_ {} {} -32768 \"kein Wert\" ;\n", "CAN_Initialize\0", "CAN_Uninitialize\0", "CAN_Write\0", "CAN_GetErrorText\0"]),
    ("the same in every language", "chart.rs", &["ΔT {}"]),
    ("names of the languages, names of cameras", "lang.rs", &["Deutsch", "English", " (USB direkt)", "Wärmebildkamera", "USB-Kamera"]),
    ("the same in every language", "main.rs", &["Wärmebild-Studio"]),
    ("folders and settings, read again by the program", "settings.rs", &["# Wärmebild-Studio – Einstellungen (Format 1)", "Waermebild-Studio"]),
    ("protocol of the web server and pages, which translate themselves", "stream.rs", &["413 Payload Too Large", "text/plain; charset=utf-8", "zu gross", "application/json; charset=utf-8", "text/html; charset=utf-8", "503 Service Unavailable", "noch kein Bild", "zu viele Verbindungen", "403 Forbidden", "wbs={token}; HttpOnly; SameSite=Strict; Path=/", "Set-Cookie", "401 Unauthorized", "wbs=; Max-Age=0; Path=/", "400 Bad Request", "404 Not Found", "nicht gefunden", "405 Method Not Allowed", "nicht erlaubt", "HTTP/1.1 {status}\r\nContent-Type: {ctype}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\nConnection: close\r\n", "HTTP/1.1 200 OK\r\nContent-Type: multipart/x-mixed-replace; boundary=frame\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n", "--frame\r\nContent-Type: image/jpeg\r\nContent-Length: {}\r\n\r\n"]),
    ("names of cameras, translated when shown", "usbcam.rs", &["USB-Kamera", "Wärmebildkamera (USB direkt)", "{product} (USB direkt)"]),
];

/// Could somebody read this string in the program?
fn looks_like_text(s: &str) -> bool {
    // without placeholders and HTML
    let mut plain = String::new();
    let mut depth = 0;
    for c in s.chars() {
        depth += (c == '{' || c == '<') as i32;
        if depth == 0 {
            plain.push(c);
        }
        depth = (depth - (c == '}' || c == '>') as i32).max(0);
    }
    let words = plain.split(|c: char| !c.is_alphabetic()).filter(|w| w.chars().count() >= 2).count();
    let capital = plain.split(|c: char| !c.is_alphabetic()).any(|w| {
        let mut c = w.chars();
        c.next().is_some_and(char::is_uppercase) && c.next().is_some_and(char::is_lowercase)
    });
    capital || !plain.is_ascii() && words > 0 || words >= 2 && plain.contains(' ')
}

#[test]
fn no_text_was_forgotten() {
    let mut unused: HashSet<(&str, &str)> = NOT_TRANSLATED.iter().flat_map(|g| g.2.iter().map(|t| (g.1, *t))).collect();
    let mut bad = Vec::new();
    for l in all_literals() {
        let known = unused.iter().any(|u| u.0 == l.file && u.1 == l.text) || NOT_TRANSLATED.iter().any(|g| g.1 == l.file && g.2.contains(&l.text.as_str()));
        unused.retain(|u| u.0 != l.file || u.1 != l.text);
        let before = l.before.trim_end();
        // names of variables for tests, output on the console, reasons for a crash
        let internal = l.text.starts_with("<!doctype") || l.text.starts_with("const EN") || l.text.starts_with("WBS_") || ["println!(", ".expect("].iter().any(|f| before.ends_with(f));
        if !is_key(&l) && !known && !internal && looks_like_text(&l.text) {
            bad.push(format!("{}:{}|{:?}", l.file, l.line, l.text));
        }
    }
    assert!(bad.is_empty(), "Text ohne tr():\n{}", bad.join("\n"));
    assert!(unused.is_empty(), "Ausnahmen, die es nicht mehr gibt: {unused:?}");
}

/// Texts of both web pages, which are translated in the browser.
#[test]
fn web_pages_are_translated() {
    const SAME: &[&str] = &["Wärmebild-Studio", "Wärmebild-Studio Live", "Max", "Min", "°C", "°F", "K", "ε", "Live", "▶ Live", "Alarm", "Material", "Wärmebild-Studio · Live"];
    let stream = sources().into_iter().find(|s| s.0 == "stream.rs").unwrap().1;
    let strings = literals("stream.rs", &stream);
    let served: HashSet<&str> = strings.iter().filter(|l| is_key(l)).map(|l| l.text.as_str()).collect();
    let pages = [include_str!("control.html").replace("\r\n", "\n"), strings.iter().find(|l| l.text.starts_with("<!doctype")).unwrap().text.clone()];
    let script = &strings.iter().find(|l| l.text.starts_with("const EN")).unwrap().text;
    let mut texts: Vec<String> = Vec::new();
    for page in &pages {
        assert_eq!(page.matches("/*WEB*/").count(), 1);
        assert!(page.contains("prefers-color-scheme: light"));
        let mut rest = page.as_str();
        while let Some((_, tail)) = rest.split_once('<') {
            let (tag, tail) = tail.split_once('>').unwrap();
            for a in ["title=\"", "placeholder=\"", "alt=\""] {
                if let Some(v) = tag.split(a).nth(1) {
                    texts.push(v.split('"').next().unwrap().to_string());
                }
            }
            let name = tag.split(' ').next().unwrap();
            if name == "script" || name == "style" {
                rest = tail.split_once(&format!("</{name}>")).unwrap().1;
                continue;
            }
            texts.push(tail.split('<').next().unwrap().trim().to_string());
            rest = tail;
        }
    }
    let code = pages.iter().map(|p| p.split_once("<script>").unwrap().1).chain([script.as_str()]);
    for js in code {
        for (at, _) in js.match_indices("t(\"") {
            // not the end of another name, as in createElement("div")
            if !js[..at].ends_with(|c: char| c.is_alphanumeric()) {
                texts.push(js[at + 3..].split('"').next().unwrap().to_string());
            }
        }
    }
    assert!(texts.len() > 80, "nur {} Texte", texts.len());
    let bad: Vec<&String> = texts.iter().filter(|t| t.chars().filter(|c| c.is_alphabetic()).count() > 1 && !SAME.contains(&t.as_str())).filter(|t| english(t) != Some(t.as_str()) && !served.contains(t.as_str())).collect();
    assert!(bad.is_empty(), "{bad:?}");
}

#[test]
fn words_with_numbers() {
    assert_eq!((lang::pictures(1), lang::pictures(2), lang::nth_picture(3)), ("1 Bild".into(), "2 Bilder".into(), ". Bild".into()));
    assert_eq!((tr("Mittel|Stärke"), lang::decimal("1.5".into())), ("Mittel", "1,5".into()));
    assert_eq!(lang::camera("Testkamera (USB direkt)"), "Testkamera (USB direkt)");
    lang::set(Lang::En);
    assert_eq!((lang::pictures(1), lang::pictures(2)), ("1 frame".into(), "2 frames".into()));
    let nth: Vec<String> = [1, 2, 3, 4, 11, 12, 13, 21, 112].iter().map(|n| lang::nth_picture(*n).split(' ').next().unwrap().to_string()).collect();
    assert_eq!(nth, ["st", "nd", "rd", "th", "th", "th", "th", "st", "th"]);
    assert_eq!((tr("Mittel|Stärke"), tr("Mittel"), lang::decimal("1.5".into())), ("Medium", "Avg", "1.5".into()));
    assert_eq!(lang::neutral(|| (tr("Mittel"), lang::decimal("1.5".into()))), ("Mittel", "1,5".into()));
    assert_eq!(lang::camera("Testkamera (USB direkt)"), "Testkamera (direct USB)");
    // a value with brackets is not taken for a placeholder
    let name = "{n}";
    assert_eq!(crate::lang::trf!("Datei: {name}", name = name), "File: {n}");
    lang::set(Lang::De);
}

#[test]
fn choice_is_kept_by_its_key() {
    for c in LangChoice::ALL {
        assert_eq!(LangChoice::from_key(c.key()), Some(c));
    }
    assert_eq!((LangChoice::De.lang(), LangChoice::En.lang()), (Lang::De, Lang::En));
    assert_eq!(LangChoice::from_key("xx"), None);
}

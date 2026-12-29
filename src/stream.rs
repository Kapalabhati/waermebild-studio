//! Network stream: a small built-in web server.
//!
//! - `/`            web page with the live picture and the current measured values
//! - `/stream.mjpg` live picture as MJPEG (browser, VLC, OBS, …)
//! - `/bild.jpg`    the current picture as one JPEG
//! - `/werte.json`  the current measured values
//! - `/steuerung`   remote control page (only with a password set in the app):
//!   `/api/login`, `/api/logout`, `/api/zustand` (settings), `/api/befehl` (commands)
//!
//! Uses only the standard library: one thread accepts connections, every client gets
//! its own thread that waits for new pictures.

use crate::lang::{self, trf, txt};
use std::collections::{HashMap, HashSet};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpListener, TcpStream, UdpSocket};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

/// Connections served at the same time.
const MAX_CLIENTS: usize = 64;
/// A request has to be complete within this time and size.
const REQUEST_TIME: Duration = Duration::from_secs(10);
const REQUEST_SIZE: usize = 64 * 1024;

#[derive(Default)]
struct Latest {
    seq: u64,
    jpeg: Arc<Vec<u8>>,
    json: Arc<String>,
    /// settings for the control page
    state: Arc<String>,
}

/// A command from the control page, e.g. `aktion=set&key=emissivity&value=0.9`.
pub struct Command {
    pub action: String,
    pub params: HashMap<String, String>,
}

impl Command {
    pub fn get(&self, k: &str) -> Option<&str> {
        self.params.get(k).map(|s| s.as_str())
    }
    pub fn num(&self, k: &str) -> Option<f32> {
        self.get(k).and_then(|v| v.replace(',', ".").parse::<f32>().ok()).filter(|v| v.is_finite())
    }
    pub fn flag(&self, k: &str) -> Option<bool> {
        self.get(k).map(|v| v == "1" || v == "true")
    }
}

struct Shared {
    latest: Mutex<Latest>,
    cond: Condvar,
    stop: AtomicBool,
    /// clients currently receiving the MJPEG stream
    viewers: AtomicUsize,
    /// remote control is only possible while a password is set
    password: Mutex<Option<String>>,
    sessions: Mutex<HashSet<String>>,
    failed_logins: AtomicUsize,
    /// held while a password is checked: one after the other, also from many connections
    checking: Mutex<()>,
    /// connections being served
    clients: AtomicUsize,
    commands: Mutex<Vec<Command>>,
    ctx: eframe::egui::Context,
}

pub struct StreamServer {
    shared: Arc<Shared>,
    thread: Option<JoinHandle<()>>,
    pub port: u16,
    pub network: bool,
}

impl StreamServer {
    /// `network = false` listens on this computer only (127.0.0.1).
    pub fn start(port: u16, network: bool, ctx: eframe::egui::Context) -> Result<Self, String> {
        let ip = if network { IpAddr::V4(Ipv4Addr::UNSPECIFIED) } else { IpAddr::V4(Ipv4Addr::LOCALHOST) };
        let listener = TcpListener::bind(SocketAddr::new(ip, port)).map_err(|e| {
            if e.kind() == std::io::ErrorKind::AddrInUse {
                trf!("Port {port} ist schon belegt – bitte einen anderen wählen", port = port)
            } else {
                e.to_string()
            }
        })?;
        listener.set_nonblocking(true).map_err(|e| e.to_string())?;
        let shared = Arc::new(Shared {
            latest: Mutex::new(Latest::default()),
            cond: Condvar::new(),
            stop: AtomicBool::new(false),
            viewers: AtomicUsize::new(0),
            password: Mutex::new(None),
            sessions: Mutex::new(HashSet::new()),
            failed_logins: AtomicUsize::new(0),
            checking: Mutex::new(()),
            clients: AtomicUsize::new(0),
            commands: Mutex::new(Vec::new()),
            ctx,
        });
        let sh = shared.clone();
        let thread = std::thread::Builder::new()
            .name("stream-server".into())
            .spawn(move || {
                while !sh.stop.load(Ordering::Relaxed) {
                    match listener.accept() {
                        Ok((mut sock, _)) => {
                            if sh.clients.load(Ordering::Relaxed) >= MAX_CLIENTS {
                                let _ = respond(&mut sock, "503 Service Unavailable", "text/plain; charset=utf-8", b"zu viele Verbindungen");
                                continue;
                            }
                            let client = Client::new(&sh);
                            let _ = std::thread::Builder::new().name("stream-client".into()).spawn(move || {
                                let _ = handle(sock, &client.0);
                            });
                        }
                        Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => std::thread::sleep(Duration::from_millis(50)),
                        Err(_) => std::thread::sleep(Duration::from_millis(200)),
                    }
                }
            })
            .map_err(|e| e.to_string())?;
        Ok(Self { shared, thread: Some(thread), port, network })
    }

    /// Number of clients watching the live stream right now.
    pub fn viewers(&self) -> usize {
        self.shared.viewers.load(Ordering::Relaxed)
    }

    /// Hands a new picture and the matching values to all clients.
    pub fn publish(&self, jpeg: Vec<u8>, json: String) {
        let mut l = self.shared.latest.lock().unwrap();
        l.seq += 1;
        l.jpeg = Arc::new(jpeg);
        l.json = Arc::new(json);
        drop(l);
        self.shared.cond.notify_all();
    }

    /// Sets or removes the control password; a changed password logs everybody out.
    pub fn set_password(&self, pw: Option<String>) {
        let mut cur = self.shared.password.lock().unwrap();
        if *cur != pw {
            *cur = pw;
            self.shared.sessions.lock().unwrap().clear();
            self.shared.failed_logins.store(0, Ordering::Relaxed);
        }
    }

    /// Number of logged-in control pages.
    pub fn sessions(&self) -> usize {
        self.shared.sessions.lock().unwrap().len()
    }

    pub fn publish_state(&self, json: String) {
        self.shared.latest.lock().unwrap().state = Arc::new(json);
    }

    pub fn take_commands(&self) -> Vec<Command> {
        std::mem::take(&mut *self.shared.commands.lock().unwrap())
    }

    /// Only the values (when nobody watches the picture, it need not be encoded).
    pub fn publish_values(&self, json: String) {
        self.shared.latest.lock().unwrap().json = Arc::new(json);
    }

    /// Addresses under which the page can be opened.
    pub fn urls(&self) -> Vec<String> {
        let mut v = Vec::new();
        if self.network {
            if let Some(ip) = local_ip() {
                v.push(format!("http://{ip}:{}/", self.port));
            }
        }
        v.push(format!("http://localhost:{}/", self.port));
        v
    }
}

impl Drop for StreamServer {
    fn drop(&mut self) {
        self.shared.stop.store(true, Ordering::Relaxed);
        self.shared.cond.notify_all();
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

/// The address of this computer in the local network (no data is sent).
pub fn local_ip() -> Option<IpAddr> {
    let s = UdpSocket::bind("0.0.0.0:0").ok()?;
    s.connect("192.0.2.1:9").ok()?;
    let ip = s.local_addr().ok()?.ip();
    (!ip.is_unspecified() && !ip.is_loopback()).then_some(ip)
}

/// Counts a connection as long as it is served.
struct Client(Arc<Shared>);

impl Client {
    fn new(sh: &Arc<Shared>) -> Self {
        sh.clients.fetch_add(1, Ordering::Relaxed);
        Self(sh.clone())
    }
}

impl Drop for Client {
    fn drop(&mut self) {
        self.0.clients.fetch_sub(1, Ordering::Relaxed);
    }
}

/// Reads a request, but not without end.
struct Request {
    sock: TcpStream,
    left: usize,
    until: Instant,
}

impl Read for Request {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        let time = self.until.saturating_duration_since(Instant::now());
        if self.left == 0 || time.is_zero() {
            return Err(std::io::ErrorKind::TimedOut.into());
        }
        self.sock.set_read_timeout(Some(time.max(Duration::from_millis(1))))?;
        let n = buf.len().min(self.left);
        let n = self.sock.read(&mut buf[..n])?;
        self.left -= n;
        Ok(n)
    }
}

fn handle(mut sock: TcpStream, sh: &Shared) -> std::io::Result<()> {
    sock.set_nonblocking(false)?; // on Windows it takes this over from the listener
    sock.set_write_timeout(Some(Duration::from_secs(5)))?;
    sock.set_nodelay(true)?;
    let mut reader = BufReader::new(Request { sock: sock.try_clone()?, left: REQUEST_SIZE, until: Instant::now() + REQUEST_TIME });
    let mut first = String::new();
    reader.read_line(&mut first)?;
    let mut headers: HashMap<String, String> = HashMap::new();
    loop {
        let mut l = String::new();
        if reader.read_line(&mut l)? == 0 || l == "\r\n" || l == "\n" {
            break;
        }
        if let Some((k, v)) = l.split_once(':') {
            headers.insert(k.trim().to_ascii_lowercase(), v.trim().to_string());
        }
        if headers.len() > 64 {
            break;
        }
    }
    let mut parts = first.split_whitespace();
    let method = parts.next().unwrap_or("");
    let path = parts.next().unwrap_or("/").split('?').next().unwrap_or("/").to_string();
    let len: usize = headers.get("content-length").and_then(|v| v.parse().ok()).unwrap_or(0);
    if len > 8192 {
        return respond(&mut sock, "413 Payload Too Large", "text/plain; charset=utf-8", b"zu gross");
    }
    let mut body = vec![0u8; len];
    if len > 0 {
        reader.read_exact(&mut body)?;
    }
    let text = "text/plain; charset=utf-8";
    let json = "application/json; charset=utf-8";
    match (method, path.as_str()) {
        ("GET", "/") | ("GET", "/index.html") => respond(&mut sock, "200 OK", "text/html; charset=utf-8", web_page(PAGE).as_bytes()),
        ("GET", "/steuerung") => respond(&mut sock, "200 OK", "text/html; charset=utf-8", web_page(CONTROL_PAGE).as_bytes()),
        ("GET", "/werte.json") => {
            let j = sh.latest.lock().unwrap().json.clone();
            let body: &[u8] = if j.is_empty() { b"{}" } else { j.as_bytes() };
            respond(&mut sock, "200 OK", json, body)
        }
        ("GET", "/bild.jpg") => match wait_first(sh) {
            Some(j) => respond(&mut sock, "200 OK", "image/jpeg", &j),
            None => respond(&mut sock, "503 Service Unavailable", text, b"noch kein Bild"),
        },
        ("GET", "/stream.mjpg") => {
            sh.viewers.fetch_add(1, Ordering::Relaxed);
            let r = mjpeg(&mut sock, sh);
            sh.viewers.fetch_sub(1, Ordering::Relaxed);
            r
        }
        ("POST", "/api/login") => {
            if sh.password.lock().unwrap().is_none() {
                return respond(&mut sock, "403 Forbidden", json, br#"{"fehler":"Fernsteuerung ist im Programm nicht freigegeben"}"#);
            }
            let turn = sh.checking.lock().unwrap();
            // slow down guessing after a few wrong tries
            let fails = sh.failed_logins.load(Ordering::Relaxed);
            if fails >= 5 {
                std::thread::sleep(Duration::from_secs(2));
            }
            let form = parse_form(&body);
            let given = form.get("passwort").cloned().unwrap_or_default();
            let token = new_token();
            let ok = {
                // it can have been changed while waiting; that logs out who is in by then
                let pw = sh.password.lock().unwrap();
                let ok = pw.as_ref().is_some_and(|pw| same(given.as_bytes(), pw.as_bytes()));
                if ok {
                    sh.failed_logins.store(0, Ordering::Relaxed);
                    sh.sessions.lock().unwrap().insert(token.clone());
                } else {
                    sh.failed_logins.fetch_add(1, Ordering::Relaxed);
                }
                ok
            };
            drop(turn);
            if ok {
                let hdr = format!("wbs={token}; HttpOnly; SameSite=Strict; Path=/");
                respond_with(&mut sock, "200 OK", json, &[("Set-Cookie", &hdr)], br#"{"ok":true}"#)
            } else {
                respond(&mut sock, "401 Unauthorized", json, br#"{"fehler":"Passwort falsch"}"#)
            }
        }
        ("POST", "/api/logout") => {
            if let Some(t) = session_of(&headers) {
                sh.sessions.lock().unwrap().remove(&t);
            }
            respond_with(&mut sock, "200 OK", json, &[("Set-Cookie", "wbs=; Max-Age=0; Path=/")], br#"{"ok":true}"#)
        }
        ("GET", "/api/zustand") | ("POST", "/api/befehl") => {
            if sh.password.lock().unwrap().is_none() {
                return respond(&mut sock, "403 Forbidden", json, br#"{"fehler":"Fernsteuerung ist im Programm nicht freigegeben"}"#);
            }
            let ok = session_of(&headers).map(|t| sh.sessions.lock().unwrap().contains(&t)).unwrap_or(false);
            if !ok {
                return respond(&mut sock, "401 Unauthorized", json, br#"{"fehler":"bitte anmelden"}"#);
            }
            if method == "GET" {
                let st = sh.latest.lock().unwrap().state.clone();
                let body: &[u8] = if st.is_empty() { b"{}" } else { st.as_bytes() };
                return respond(&mut sock, "200 OK", json, body);
            }
            // a custom header cannot be sent by other web sites (no CORS), so this blocks forged requests
            if headers.get("x-wbs").map(|v| v.as_str()) != Some("1") {
                return respond(&mut sock, "403 Forbidden", json, br#"{"fehler":"ungueltige Anfrage"}"#);
            }
            let mut form = parse_form(&body);
            let action = form.remove("aktion").unwrap_or_default();
            if action.is_empty() {
                return respond(&mut sock, "400 Bad Request", json, br#"{"fehler":"aktion fehlt"}"#);
            }
            sh.commands.lock().unwrap().push(Command { action, params: form });
            sh.ctx.request_repaint();
            respond(&mut sock, "200 OK", json, br#"{"ok":true}"#)
        }
        ("GET", _) | ("HEAD", _) => respond(&mut sock, "404 Not Found", text, b"nicht gefunden"),
        _ => respond(&mut sock, "405 Method Not Allowed", text, b"nicht erlaubt"),
    }
}

fn session_of(headers: &HashMap<String, String>) -> Option<String> {
    headers.get("cookie")?.split(';').find_map(|c| c.trim().strip_prefix("wbs=").map(|v| v.to_string())).filter(|v| !v.is_empty())
}

/// Compares without leaking where the first difference is.
fn same(a: &[u8], b: &[u8]) -> bool {
    let mut d = (a.len() ^ b.len()) as u8 | ((a.len() ^ b.len()) >> 8) as u8;
    for i in 0..a.len().max(b.len()) {
        d |= a.get(i).copied().unwrap_or(0) ^ b.get(i).copied().unwrap_or(0);
    }
    d == 0
}

fn new_token() -> String {
    let mut b = [0u8; 24];
    getrandom::getrandom(&mut b).expect("Zufallszahlen");
    b.iter().map(|x| format!("{x:02x}")).collect()
}

/// `a=1&b=x%20y` → map (URL decoding with `+` as space).
fn parse_form(body: &[u8]) -> HashMap<String, String> {
    let dec = |s: &str| {
        let b = s.as_bytes();
        let mut out = Vec::with_capacity(b.len());
        let mut i = 0;
        while i < b.len() {
            match b[i] {
                b'+' => out.push(b' '),
                b'%' if i + 2 < b.len() => {
                    match u8::from_str_radix(std::str::from_utf8(&b[i + 1..i + 3]).unwrap_or("zz"), 16) {
                        Ok(v) => {
                            out.push(v);
                            i += 2;
                        }
                        Err(_) => out.push(b'%'),
                    }
                }
                c => out.push(c),
            }
            i += 1;
        }
        String::from_utf8_lossy(&out).to_string()
    };
    String::from_utf8_lossy(body)
        .split('&')
        .filter(|p| !p.is_empty())
        .map(|p| match p.split_once('=') {
            Some((k, v)) => (dec(k), dec(v)),
            None => (dec(p), String::new()),
        })
        .collect()
}

/// The current picture; waits up to 3 s for the first one (the app only encodes
/// pictures while someone asks for them).
fn wait_first(sh: &Shared) -> Option<Arc<Vec<u8>>> {
    sh.viewers.fetch_add(1, Ordering::Relaxed);
    let mut l = sh.latest.lock().unwrap();
    let start = l.seq;
    let deadline = std::time::Instant::now() + Duration::from_secs(3);
    while l.seq == start && std::time::Instant::now() < deadline && !sh.stop.load(Ordering::Relaxed) {
        l = sh.cond.wait_timeout(l, Duration::from_millis(200)).unwrap().0;
    }
    let j = l.jpeg.clone();
    drop(l);
    sh.viewers.fetch_sub(1, Ordering::Relaxed);
    (!j.is_empty()).then_some(j)
}

fn respond(sock: &mut TcpStream, status: &str, ctype: &str, body: &[u8]) -> std::io::Result<()> {
    respond_with(sock, status, ctype, &[], body)
}

fn respond_with(sock: &mut TcpStream, status: &str, ctype: &str, extra: &[(&str, &str)], body: &[u8]) -> std::io::Result<()> {
    let mut hdr = format!(
        "HTTP/1.1 {status}\r\nContent-Type: {ctype}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\nConnection: close\r\n",
        body.len()
    );
    for (k, v) in extra {
        hdr.push_str(&format!("{k}: {v}\r\n"));
    }
    hdr.push_str("\r\n");
    sock.write_all(hdr.as_bytes())?;
    sock.write_all(body)?;
    sock.flush()
}

fn mjpeg(sock: &mut TcpStream, sh: &Shared) -> std::io::Result<()> {
    write!(
        sock,
        "HTTP/1.1 200 OK\r\nContent-Type: multipart/x-mixed-replace; boundary=frame\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n"
    )?;
    let mut last = 0u64;
    loop {
        let jpeg = {
            let mut l = sh.latest.lock().unwrap();
            while l.seq == last && !sh.stop.load(Ordering::Relaxed) {
                l = sh.cond.wait_timeout(l, Duration::from_millis(500)).unwrap().0;
            }
            if sh.stop.load(Ordering::Relaxed) {
                return Ok(());
            }
            last = l.seq;
            l.jpeg.clone()
        };
        if jpeg.is_empty() {
            continue;
        }
        write!(sock, "--frame\r\nContent-Type: image/jpeg\r\nContent-Length: {}\r\n\r\n", jpeg.len())?;
        sock.write_all(&jpeg)?;
        sock.write_all(b"\r\n")?;
        sock.flush()?;
    }
}

/// JSON string with quotes and escapes.
pub fn json_str(s: &str) -> String {
    let mut o = String::with_capacity(s.len() + 2);
    o.push('"');
    for c in s.chars() {
        match c {
            '"' => o.push_str("\\\""),
            '\\' => o.push_str("\\\\"),
            c if (c as u32) < 0x20 => o.push_str(&format!("\\u{:04x}", c as u32)),
            c => o.push(c),
        }
    }
    o.push('"');
    o
}

/// JSON number (null for missing values).
pub fn json_num(v: f32) -> String {
    if v.is_finite() {
        format!("{:.2}", v)
    } else {
        "null".into()
    }
}

const CONTROL_PAGE: &str = include_str!("control.html");

/// Fills in what both pages have in common: the script that follows the language of the
/// browser, with the English texts. The pages themselves and all values stay German.
fn web_page(page: &str) -> String {
    let kinds = [txt("Punkt"), txt("Bereich"), txt("Linie"), txt("Kreis"), txt("Polygon"), txt("Differenz")];
    let palettes = lang::neutral(|| crate::thermal::Palette::ALL.map(|p| p.name()));
    let materials = crate::thermal::MATERIALS.iter().map(|m| m.0);
    let keys = WEB_TEXTS.iter().copied().chain(kinds).chain(palettes).chain(materials);
    let texts: Vec<String> = keys.filter_map(|k| Some(format!("{}:{}", json_str(k), json_str(lang::english(k)?)))).collect();
    page.replacen("/*WEB*/", &WEB_SCRIPT.replacen("/*EN*/", &texts.join(","), 1), 1)
}

/// German texts of the two pages that differ in English.
const WEB_TEXTS: &[&str] = &[
    txt("Mittel|Stärke"),
    txt("Ø"),
    txt("Wärmebild-Studio Steuerung"),
    txt("Wärmebild-Studio · Steuerung"),
    txt("verbinde …"),
    txt("Nur ansehen"),
    txt("Abmelden"),
    txt("Anmelden"),
    txt("Für die Steuerung bitte das Passwort eingeben, das im Programm unter „Aufnahme → Netzwerk-Stream“ festgelegt ist."),
    txt("👆 Ansehen"),
    txt("+ Punkt"),
    txt("⬜ Bereich"),
    txt("◯ Kreis"),
    txt("╱ Linie"),
    txt("📷 Foto"),
    txt("⏱ Intervall"),
    txt("⏸ Standbild"),
    txt("Messwerte"),
    txt("Bild"),
    txt("Emission"),
    txt("Aufnahme"),
    txt("Bildmitte"),
    txt("Mittelwert"),
    txt("Messwerkzeuge"),
    txt("🗑 alle"),
    txt("Ereignisse"),
    txt("Farbpalette"),
    txt("Temperaturbereich"),
    txt("Automatisch"),
    txt("Fest"),
    txt("von"),
    txt("bis"),
    txt("Aktuellen Bereich übernehmen"),
    txt("Isotherme"),
    txt("alles über"),
    txt("alles unter"),
    txt("zwischen"),
    txt("Taupunkt"),
    txt("ab"),
    txt("Markierungen"),
    txt("Mitte"),
    txt("Darstellung"),
    txt("weich zeichnen"),
    txt("Rauschfilter"),
    txt("Aus"),
    txt("Leicht"),
    txt("Mittel"),
    txt("Stark"),
    txt("Drehung"),
    txt("horizontal spiegeln"),
    txt("vertikal spiegeln"),
    txt("Einheit"),
    txt("Emissionsgrad ε"),
    txt("Umgebung"),
    txt("Reflektierte Temperatur (°C)"),
    txt("Lufttemperatur (°C)"),
    txt("Entfernung (m)"),
    txt("Luftfeuchte (%)"),
    txt("Korrektur (°C)"),
    txt("Zurücksetzen (ε 0,95 · 22 °C · 1 m)"),
    txt("Aufnahmen werden im Programm auf dem PC gespeichert."),
    txt("Größe"),
    txt("Foto aufnehmen"),
    txt("⏱ Intervall-Fotos"),
    txt("alle"),
    txt("s · Anzahl"),
    txt("Intervall starten"),
    txt("Video starten"),
    txt("💾 Rohdaten"),
    txt("Rohdaten aufzeichnen"),
    txt("📝 Temperatur-Protokoll"),
    txt("Protokoll starten"),
    txt("Passwort"),
    txt("Klick ins Bild setzt einen Messpunkt"),
    txt("Im Bild ziehen"),
    txt("Vom Mittelpunkt aus ziehen"),
    txt("Foto im Programm speichern"),
    txt("Bild anhalten"),
    txt("Live-Wärmebild"),
    txt("Alle Messwerkzeuge löschen"),
    txt("Ins Bild klicken"),
    txt("Alle Messwerkzeuge löschen?"),
    txt("Pixel"),
    txt("Material wählen …"),
    txt("Video beenden"),
    txt("⏹ Intervall ({n})"),
    txt("Intervall stoppen (Fotos: {n})"),
    txt("Rohdaten-Aufzeichnung beenden"),
    txt("Protokoll beenden"),
    txt("Anzeige/Verlauf:"),
    txt("Löschen"),
    txt("im Verlauf"),
    txt("über"),
    txt("unter"),
    txt("Die Fernsteuerung ist im Programm nicht freigegeben. Dort unter „Aufnahme → Netzwerk-Stream“ ein Passwort setzen."),
    txt("verbunden"),
    txt("keine Verbindung"),
    txt("Einzelbild speichern"),
    txt("Werte (JSON)"),
    txt("Stream für VLC/OBS:"),
    txt("Steuerung (mit Passwort)"),
    txt("Serie aus {n} Dateien"),
    txt("{n} CSV-Tabellen"),
    txt("Datei: {name}"),
    txt("{product} (USB direkt)"),
    txt("Fernsteuerung ist im Programm nicht freigegeben"),
    txt("Passwort falsch"),
    txt("bitte anmelden"),
    txt("keine Quelle"),
    txt("Anmeldung fehlgeschlagen"),
    txt("Wert"),
    txt("Wärmebildkamera (USB direkt)"),
    txt("USB-Kamera (USB direkt)"),
];

const WEB_SCRIPT: &str = r##"const EN = {/*EN*/};
const english = !(navigator.language || "en").toLowerCase().startsWith("de");
const t = s => english ? EN[s] || s : s;
const num = (v, d) => english ? v.toFixed(d) : v.toFixed(d).replace(".", ",");
const numbers = s => english ? s.replace(/(\d),(\d)/g, "$1.$2") : s;
const when = s => english ? s.replace(/^(\d\d)\.(\d\d)\.(\d{4})/, "$3-$2-$1") : s;
const alarm = s => numbers(["Mittel", "über", "unter"].reduce((a, w) => a.replaceAll(w + " ", t(w) + " "), s));
function source(s) {
  if (!english) return s;
  s = s.replace(/^Datei: Serie aus (\d+) Dateien$/, (_, n) => "Datei: " + t("Serie aus {n} Dateien").replace("{n}", n));
  s = s.replace(/^Datei: (\d+) CSV-Tabellen$/, (_, n) => "Datei: " + t("{n} CSV-Tabellen").replace("{n}", n));
  s = s.replace(/^Datei: (.*)$/, (_, n) => t("Datei: {name}").replace("{name}", () => n));
  s = s.replace(/^Live: (.*) \(USB direkt\)$/, (m, p) => "Live: " + (EN[p + " (USB direkt)"] || t("{product} (USB direkt)").replace("{product}", () => p)));
  return t(s);
}
if (english) {
  document.documentElement.lang = "en";
  const walk = document.createTreeWalker(document.documentElement, NodeFilter.SHOW_ELEMENT | NodeFilter.SHOW_TEXT);
  for (let n = walk.nextNode(); n; n = walk.nextNode()) {
    if (n.nodeType === 3) {
      if (!["SCRIPT", "STYLE"].includes(n.parentNode.nodeName)) n.data = n.data.replace(/\S(.*\S)?/s, x => t(n.parentNode.dataset.t || x));
    } else for (const a of ["title", "placeholder", "alt"]) if (n.hasAttribute(a)) n.setAttribute(a, t(n.getAttribute(a)));
  }
}
"##;

const PAGE: &str = r##"<!doctype html>
<html lang="de">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>Wärmebild-Studio Live</title>
<style>
  :root { color-scheme: dark light; --bg:#15171c; --panel:#1c1f26; --card:#24282f; --line:#4a505e; --bar:#111318; --field:#24282f; --fg:#eee; --muted:#a0a6b4; --hot:#ff7462; --cold:#60acff; --ok:#50dc78; --accent:#ff8a1f; --fill:#ff8a1f; --rec:#d62828; }
  @media (prefers-color-scheme: light) { :root { --bg:#e0e3e9; --panel:#f6f7f9; --card:#e7eaef; --line:#a8aeba; --bar:#e9ebf0; --field:#fff; --fg:#2d313a; --muted:#545a68; --hot:#b2200e; --cold:#0854b0; --ok:#0e682e; --accent:#964400; } }
  * { box-sizing: border-box; }
  body { margin: 0; background: var(--bg); color: var(--fg); font: 15px/1.4 system-ui, "Segoe UI", sans-serif; }
  header { display: flex; align-items: center; gap: 12px; padding: 10px 16px; background: var(--bar); }
  header h1 { font-size: 18px; margin: 0; font-weight: 600; }
  #state { margin-left: auto; color: var(--muted); font-size: 13px; }
  #state.ok::before { content: "● "; color: var(--ok); }
  main { display: grid; grid-template-columns: minmax(0, 1fr) 300px; gap: 16px; padding: 16px; }
  @media (max-width: 860px) { main { grid-template-columns: 1fr; } }
  .view { background: #0c0d10; border-radius: 8px; overflow: hidden; display: flex; justify-content: center; }
  .view img { max-width: 100%; height: auto; display: block; }
  .card { background: var(--card); border-radius: 8px; padding: 12px 14px; margin-bottom: 12px; }
  .grid { display: grid; grid-template-columns: 1fr 1fr; gap: 10px; }
  .lbl { color: var(--muted); font-size: 12px; }
  .big { font-size: 22px; font-weight: 600; }
  table { width: 100%; border-collapse: collapse; }
  td { padding: 4px 0; border-bottom: 1px solid var(--line); }
  td:last-child { text-align: right; font-variant-numeric: tabular-nums; }
  .sw { display: inline-block; width: 10px; height: 10px; border-radius: 2px; margin-right: 6px; }
  a { color: var(--accent); }
  .small { color: var(--muted); font-size: 12px; }
</style>
</head>
<body>
<header><h1>Wärmebild-Studio · Live</h1><span id="state">verbinde …</span></header>
<main>
  <div class="view"><img id="live" src="stream.mjpg" alt="Live-Wärmebild"></div>
  <div>
    <div class="card grid">
      <div><div class="lbl">Maximum</div><div class="big" id="max" style="color:var(--hot)">–</div></div>
      <div><div class="lbl">Minimum</div><div class="big" id="min" style="color:var(--cold)">–</div></div>
      <div><div class="lbl">Bildmitte</div><div class="big" id="mitte">–</div></div>
      <div><div class="lbl">Mittelwert</div><div class="big" id="mittel">–</div></div>
    </div>
    <div class="card"><div class="lbl" style="margin-bottom:4px">Messwerkzeuge</div><table id="tools"></table></div>
    <div class="card small">
      <div id="info">–</div>
      <div style="margin-top:6px"><a href="bild.jpg" download>Einzelbild speichern</a> · <a href="werte.json">Werte (JSON)</a></div>
      <div style="margin-top:6px">Stream für VLC/OBS: <code id="surl"></code></div>
      <div style="margin-top:6px"><a href="steuerung">Steuerung (mit Passwort)</a></div>
    </div>
  </div>
</main>
<script>
/*WEB*/
  const $ = id => document.getElementById(id);
  $("surl").textContent = location.origin + "/stream.mjpg";
  const fmt = (v, u) => v === null || v === undefined ? "–" : num(v, 1) + " " + u;
  async function tick() {
    try {
      const r = await fetch("werte.json", { cache: "no-store" });
      const d = await r.json();
      if (!d.zeit) throw 0;
      const u = d.einheit;
      $("max").textContent = fmt(d.max, u); $("min").textContent = fmt(d.min, u);
      $("mitte").textContent = fmt(d.mitte, u); $("mittel").textContent = fmt(d.mittel, u);
      $("tools").innerHTML = "";
      for (const w of d.werkzeuge) {
        const tr = document.createElement("tr");
        const a = document.createElement("td"), b = document.createElement("td");
        const sw = document.createElement("span"); sw.className = "sw"; sw.style.background = w.farbe;
        a.append(sw, document.createTextNode(w.name));
        b.textContent = Object.entries(w.werte).map(([k, v]) => (Object.keys(w.werte).length > 1 ? t(k) + " " : "") + (w.art === "Differenz" && v > 0 ? "+" : "") + fmt(v, w.einheit || u)).join(" · ");
        if (w.alarm) { b.style.color = "var(--hot)"; b.append(document.createElement("br"), document.createTextNode("⚠ " + alarm(w.alarm_text))); }
        tr.append(a, b); $("tools").append(tr);
      }
      $("info").textContent = when(d.zeit) + " · ε " + num(d.emission, 2) + " · " + source(d.quelle);
      $("state").textContent = t("verbunden"); $("state").className = "ok";
    } catch (e) { $("state").textContent = t("keine Verbindung"); $("state").className = ""; }
  }
  tick(); setInterval(tick, 1000);
  $("live").addEventListener("error", () => setTimeout(() => { $("live").src = "stream.mjpg?" + Date.now(); }, 2000));
</script>
</body>
</html>
"##;

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Read;

    #[test]
    fn serves_page_values_and_stream() {
        let port = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
        let srv = StreamServer::start(port, false, eframe::egui::Context::default()).unwrap();
        srv.publish(vec![0xFF, 0xD8, 1, 2, 3, 0xFF, 0xD9], "{\"zeit\":\"x\"}".into());
        let get = |p: &str| {
            let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
            write!(s, "GET {p} HTTP/1.1\r\nHost: x\r\n\r\n").unwrap();
            let mut out = Vec::new();
            s.read_to_end(&mut out).unwrap();
            String::from_utf8_lossy(&out).to_string()
        };
        assert!(get("/").contains("Wärmebild-Studio"));
        assert!(get("/werte.json").ends_with("{\"zeit\":\"x\"}"));
        assert!(get("/nix").starts_with("HTTP/1.1 404"));
        // stream: read the header and one frame
        let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
        write!(s, "GET /stream.mjpg HTTP/1.1\r\n\r\n").unwrap();
        s.set_read_timeout(Some(Duration::from_secs(3))).unwrap();
        std::thread::sleep(Duration::from_millis(100));
        srv.publish(vec![0xFF, 0xD8, 9, 0xFF, 0xD9], "{}".into());
        let mut buf = [0u8; 512];
        let mut got = Vec::new();
        while !String::from_utf8_lossy(&got).contains("image/jpeg") {
            let n = s.read(&mut buf).unwrap();
            assert!(n > 0);
            got.extend_from_slice(&buf[..n]);
        }
        assert!(String::from_utf8_lossy(&got).contains("multipart/x-mixed-replace"));
        assert_eq!(srv.viewers(), 1);
    }

    #[test]
    fn control_needs_password_and_session() {
        let port = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
        let srv = StreamServer::start(port, false, eframe::egui::Context::default()).unwrap();
        let req = |raw: String| {
            let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
            s.write_all(raw.as_bytes()).unwrap();
            let mut out = Vec::new();
            s.read_to_end(&mut out).unwrap();
            String::from_utf8_lossy(&out).to_string()
        };
        let post = |path: &str, body: &str, cookie: &str| {
            req(format!(
                "POST {path} HTTP/1.1\r\nContent-Length: {}\r\nX-WBS: 1\r\nCookie: {cookie}\r\n\r\n{body}",
                body.len()
            ))
        };
        // no password set: control is off
        assert!(post("/api/login", "passwort=x", "").starts_with("HTTP/1.1 403"));
        srv.set_password(Some("geheim 1".into()));
        assert!(post("/api/login", "passwort=falsch", "").starts_with("HTTP/1.1 401"));
        assert!(req("GET /api/zustand HTTP/1.1\r\n\r\n".into()).starts_with("HTTP/1.1 401"));
        let ok = post("/api/login", "passwort=geheim+1", "");
        assert!(ok.starts_with("HTTP/1.1 200"), "{ok}");
        let tok = ok.split("wbs=").nth(1).unwrap().split(';').next().unwrap().to_string();
        let cookie = format!("wbs={tok}");
        srv.publish_state("{\"a\":1}".into());
        assert!(req(format!("GET /api/zustand HTTP/1.1\r\nCookie: {cookie}\r\n\r\n")).ends_with("{\"a\":1}"));
        // command without the custom header is refused
        let no_hdr = req(format!("POST /api/befehl HTTP/1.1\r\nContent-Length: 9\r\nCookie: {cookie}\r\n\r\naktion=xy"));
        assert!(no_hdr.starts_with("HTTP/1.1 403"));
        assert!(post("/api/befehl", "aktion=set&key=emissivity&value=0%2C9", &cookie).starts_with("HTTP/1.1 200"));
        let cmds = srv.take_commands();
        assert_eq!(cmds.len(), 1);
        assert_eq!(cmds[0].action, "set");
        assert_eq!(cmds[0].num("value"), Some(0.9));
        // a new password logs everybody out
        srv.set_password(Some("anders".into()));
        assert!(req(format!("GET /api/zustand HTTP/1.1\r\nCookie: {cookie}\r\n\r\n")).starts_with("HTTP/1.1 401"));
    }

    fn control_server(pw: &str) -> StreamServer {
        // another test can take the free port in between
        let free = || TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
        let srv = (0..20).find_map(|_| StreamServer::start(free(), false, eframe::egui::Context::default()).ok()).unwrap();
        srv.set_password(Some(pw.into()));
        srv
    }

    fn login(port: u16, pw: &str) -> String {
        let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
        let body = format!("passwort={pw}");
        write!(s, "POST /api/login HTTP/1.1\r\nContent-Length: {}\r\n\r\n{body}", body.len()).unwrap();
        let mut out = String::new();
        s.read_to_string(&mut out).unwrap();
        out
    }

    /// Browsers open connections in advance and slow networks deliver a request in pieces.
    #[test]
    fn request_in_pieces_is_answered() {
        let srv = control_server("geheim");
        let mut s = TcpStream::connect(("127.0.0.1", srv.port)).unwrap();
        for part in ["POST /api/lo", "gin HTTP/1.1\r\nContent-Length: 15\r\n", "\r\npasswort", "=geheim"] {
            std::thread::sleep(Duration::from_millis(200));
            s.write_all(part.as_bytes()).unwrap();
        }
        let mut out = String::new();
        s.read_to_string(&mut out).unwrap();
        assert!(out.starts_with("HTTP/1.1 200"), "{out}");
    }

    /// A viewer that reads slower than the pictures arrive stays connected.
    #[test]
    fn slow_viewer_keeps_the_stream() {
        let srv = control_server("geheim");
        let mut s = TcpStream::connect(("127.0.0.1", srv.port)).unwrap();
        write!(s, "GET /stream.mjpg HTTP/1.1\r\n\r\n").unwrap();
        while srv.viewers() == 0 {
            std::thread::sleep(Duration::from_millis(5));
        }
        for i in 0..3 {
            srv.publish(vec![i; 5_000_000], "{}".into());
            std::thread::sleep(Duration::from_millis(200));
        }
        s.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
        let mut out = Vec::new();
        let _ = s.read_to_end(&mut out); // ends with the time limit: the stream stays open
        assert!(out.len() > 10_000_000 && srv.viewers() == 1, "nur {} Bytes", out.len());
    }

    /// Header lines without end must not fill the memory or keep the connection for ever.
    #[test]
    fn endless_request_is_cut_off() {
        let srv = control_server("geheim");
        for line in [&b"unsinn ohne Doppelpunkt\r\n"[..], &b"xxxxxxxxxxxxxxxx"[..]] {
            let mut s = TcpStream::connect(("127.0.0.1", srv.port)).unwrap();
            s.set_write_timeout(Some(Duration::from_secs(5))).unwrap();
            s.write_all(b"GET / HTTP/1.1\r\n").unwrap();
            let block = line.repeat(1000);
            let sent = (0..3000).take_while(|_| s.write_all(&block).is_ok()).count();
            assert!(sent < 3000, "alles angenommen");
        }
        assert!(login(srv.port, "geheim").starts_with("HTTP/1.1 200"));
    }

    /// The pause after wrong passwords counts for all connections together.
    #[test]
    fn guessing_in_parallel_is_not_faster() {
        let srv = control_server("geheim");
        for _ in 0..5 {
            assert!(login(srv.port, "falsch").starts_with("HTTP/1.1 401"));
        }
        let begin = Instant::now();
        let port = srv.port;
        let tries: Vec<_> = (0..3).map(|_| std::thread::spawn(move || login(port, "falsch"))).collect();
        tries.into_iter().for_each(|t| assert!(t.join().unwrap().starts_with("HTTP/1.1 401")));
        assert!(begin.elapsed() >= Duration::from_secs(6), "drei Versuche in {:?}", begin.elapsed());
    }

    /// Who waits with the old password while it is changed does not get in.
    #[test]
    fn old_password_ends_while_waiting() {
        let srv = control_server("geheim");
        for _ in 0..5 {
            login(srv.port, "falsch");
        }
        let port = srv.port;
        let t = std::thread::spawn(move || login(port, "geheim"));
        std::thread::sleep(Duration::from_millis(700));
        srv.set_password(Some("anders".into()));
        assert!(t.join().unwrap().starts_with("HTTP/1.1 401"));
        assert_eq!(srv.sessions(), 0);
    }

    #[test]
    fn number_of_connections_is_limited() {
        let srv = control_server("geheim");
        let idle: Vec<TcpStream> = (0..MAX_CLIENTS).map(|_| TcpStream::connect(("127.0.0.1", srv.port)).unwrap()).collect();
        std::thread::sleep(Duration::from_millis(300));
        let mut s = TcpStream::connect(("127.0.0.1", srv.port)).unwrap();
        s.set_read_timeout(Some(Duration::from_secs(3))).unwrap();
        let mut out = String::new();
        let _ = s.read_to_string(&mut out);
        assert!(out.starts_with("HTTP/1.1 503"), "{out}");
        drop(idle);
        std::thread::sleep(Duration::from_millis(300));
        assert!(login(srv.port, "geheim").starts_with("HTTP/1.1 200"));
    }

    #[test]
    fn json_escaping() {
        assert_eq!(json_str("a\"b\\c"), "\"a\\\"b\\\\c\"");
        assert_eq!(json_num(f32::NAN), "null");
    }
}

//! Saving: colour pictures (PNG), video (MJPEG-AVI), raw temperature recordings and CSV files.

use crate::lang::{tr, trf};
use crate::pack::{crc32, pack, unpack};
use crate::thermal::ThermalFrame;
use eframe::egui::Color32;
use image::{ImageBuffer, Rgb, RgbImage};
use std::fs::{File, OpenOptions};
use std::io::{BufWriter, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

/// Recordings reach the disk at least this often, so a crash costs only the last moment.
const FLUSH_EVERY: Duration = Duration::from_secs(1);

pub fn timestamp_name(prefix: &str) -> String {
    format!("{}_{}", prefix, chrono::Local::now().format("%Y-%m-%d_%H-%M-%S"))
}

/// `base`, or `base_2`, `base_3` … if one of the files `base` + ending already exists.
/// Names only carry whole seconds, so two pictures in one second would share a name.
pub fn free_base(dir: &Path, base: &str, endings: &[&str]) -> String {
    let taken = |b: &str| endings.iter().any(|e| dir.join(format!("{b}{e}")).exists());
    if !taken(base) {
        return base.to_string();
    }
    (2..).map(|n| format!("{base}_{n}")).find(|b| !taken(b)).unwrap()
}

/// New file for a recording; never replaces an existing one.
fn create_new(path: &Path) -> Result<File, String> {
    OpenOptions::new().write(true).create_new(true).open(path).map_err(io_text)
}

/// Error text for the user; a full disk gets a clear message.
pub fn io_text(e: std::io::Error) -> String {
    if e.kind() == std::io::ErrorKind::StorageFull {
        tr("Der Datenträger ist voll").into()
    } else {
        e.to_string()
    }
}

/// Writes a whole file so that the old content survives until the new one is complete.
pub fn write_whole(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let mut name = path.file_name().unwrap_or_default().to_os_string();
    name.push(".neu");
    let tmp = path.with_file_name(name);
    let r = std::fs::write(&tmp, bytes).and_then(|_| std::fs::rename(&tmp, path)).map_err(io_text);
    if r.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    r
}

/// Free space for the user on the drive that holds `path`.
#[cfg(windows)]
pub fn free_space(path: &Path) -> Option<u64> {
    use std::os::windows::ffi::OsStrExt;
    #[link(name = "kernel32")]
    extern "system" {
        fn GetDiskFreeSpaceExW(dir: *const u16, free: *mut u64, total: *mut u64, total_free: *mut u64) -> i32;
    }
    // the folder may not exist yet: ask for the nearest one that does
    let dir = path.ancestors().find(|p| p.is_dir())?;
    let wide: Vec<u16> = dir.as_os_str().encode_wide().chain(Some(0)).collect();
    let mut free = 0u64;
    let ok = unsafe { GetDiskFreeSpaceExW(wide.as_ptr(), &mut free, std::ptr::null_mut(), std::ptr::null_mut()) };
    (ok != 0).then_some(free)
}

#[cfg(not(windows))]
pub fn free_space(_path: &Path) -> Option<u64> {
    None
}

/// Shapes burnt into pictures and videos.
pub enum Mark {
    Cross { x: f32, y: f32, color: Color32 },
    Rect { x0: f32, y0: f32, x1: f32, y1: f32, color: Color32 },
    Line { x0: f32, y0: f32, x1: f32, y1: f32, color: Color32 },
    /// closed outline through the given points (circles are passed as many points)
    Poly { pts: Vec<(f32, f32)>, color: Color32 },
}

/// Colour picture of a frame, scaled up, with marks and an optional colour bar.
pub fn render_rgb(
    colors: &[Color32],
    w: usize,
    h: usize,
    scale: u32,
    marks: &[Mark],
    bar: Option<&[Color32]>,
) -> RgbImage {
    let small: RgbImage = ImageBuffer::from_fn(w as u32, h as u32, |x, y| {
        let c = colors[y as usize * w + x as usize];
        Rgb([c.r(), c.g(), c.b()])
    });
    let s = scale.max(1);
    let mut img = if s > 1 {
        image::imageops::resize(&small, w as u32 * s, h as u32 * s, image::imageops::FilterType::Triangle)
    } else {
        small
    };
    let sf = s as f32;
    for m in marks {
        if let Mark::Poly { pts, color } = m {
            for i in 0..pts.len() {
                let (a, b) = (pts[i], pts[(i + 1) % pts.len()]);
                draw_line(&mut img, (a.0 + 0.5) * sf, (a.1 + 0.5) * sf, (b.0 + 0.5) * sf, (b.1 + 0.5) * sf, *color);
            }
            continue;
        }
        match *m {
            Mark::Cross { x, y, color } => {
                let (cx, cy) = ((x + 0.5) * sf, (y + 0.5) * sf);
                let r = 5.0 * sf.max(2.0) / 2.0;
                draw_line(&mut img, cx - r, cy, cx + r, cy, color);
                draw_line(&mut img, cx, cy - r, cx, cy + r, color);
            }
            Mark::Rect { x0, y0, x1, y1, color } => {
                let (a, b, c, d) = (x0 * sf, y0 * sf, (x1 + 1.0) * sf - 1.0, (y1 + 1.0) * sf - 1.0);
                draw_line(&mut img, a, b, c, b, color);
                draw_line(&mut img, c, b, c, d, color);
                draw_line(&mut img, c, d, a, d, color);
                draw_line(&mut img, a, d, a, b, color);
            }
            Mark::Poly { .. } => {}
            Mark::Line { x0, y0, x1, y1, color } => {
                draw_line(&mut img, (x0 + 0.5) * sf, (y0 + 0.5) * sf, (x1 + 0.5) * sf, (y1 + 0.5) * sf, color);
            }
        }
    }
    if let Some(lut) = bar {
        let (iw, ih) = img.dimensions();
        let bw = (6 * s).max(10);
        let mut out = RgbImage::from_pixel(iw + bw + 4, ih, Rgb([16, 16, 20]));
        image::imageops::overlay(&mut out, &img, 0, 0);
        for y in 0..ih {
            let idx = 255 - ((y as f32 / (ih - 1).max(1) as f32) * 255.0).round() as usize;
            let c = lut[idx.min(255)];
            for x in 0..bw {
                out.put_pixel(iw + 4 + x, y, Rgb([c.r(), c.g(), c.b()]));
            }
        }
        out
    } else {
        img
    }
}

fn draw_line(img: &mut RgbImage, x0: f32, y0: f32, x1: f32, y1: f32, color: Color32) {
    let (w, h) = img.dimensions();
    let n = ((x1 - x0).abs().max((y1 - y0).abs()).ceil() as usize).max(1);
    for i in 0..=n {
        let f = i as f32 / n as f32;
        let x = x0 + (x1 - x0) * f;
        let y = y0 + (y1 - y0) * f;
        for (dx, dy) in [(0.0, 0.0), (1.0, 0.0), (0.0, 1.0)] {
            let (px, py) = ((x + dx) as i64, (y + dy) as i64);
            if px >= 0 && py >= 0 && (px as u32) < w && (py as u32) < h {
                img.put_pixel(px as u32, py as u32, Rgb([color.r(), color.g(), color.b()]));
            }
        }
    }
}

pub fn save_png(img: &RgbImage, path: &Path) -> Result<(), String> {
    let mut png = std::io::Cursor::new(Vec::new());
    img.write_to(&mut png, image::ImageFormat::Png).map_err(|e| e.to_string())?;
    write_whole(path, png.get_ref())
}

// ---------------------------------------------------------------- CSV

#[derive(Clone, Copy)]
pub struct CsvStyle {
    /// German Excel: `;` between columns and a decimal comma.
    pub german: bool,
}

impl CsvStyle {
    pub fn sep(&self) -> &'static str {
        if self.german {
            ";"
        } else {
            ","
        }
    }
    /// Free text; in quotes when it would otherwise shift the columns.
    pub fn text(&self, t: &str) -> String {
        if t.contains(self.sep()) || t.contains(['"', '\n', '\r']) {
            format!("\"{}\"", t.replace('"', "\"\"").replace(['\r', '\n'], " "))
        } else {
            t.to_string()
        }
    }
    pub fn num(&self, v: f32, d: usize) -> String {
        if !v.is_finite() {
            return String::new();
        }
        if self.german {
            format!("{:.*}", d, v).replace('.', ",")
        } else {
            format!("{:.*}", d, v)
        }
    }
}

/// Temperature matrix of one frame (°C) as CSV.
pub fn save_matrix_csv(temps: &[f32], w: usize, h: usize, style: &CsvStyle, path: &Path) -> Result<(), String> {
    let mut out = String::with_capacity(w * h * 6);
    for y in 0..h {
        let row: Vec<String> = (0..w).map(|x| style.num(temps[y * w + x], 2)).collect();
        out.push_str(&row.join(style.sep()));
        out.push('\n');
    }
    write_whole(path, out.as_bytes())
}

/// A CSV file that gets one row per sample.
pub struct CsvLogger {
    out: BufWriter<File>,
    pub path: PathBuf,
    pub rows: u64,
    pub started: Instant,
    flushed: Instant,
}

impl CsvLogger {
    pub fn create(path: PathBuf, header: &[String], style: &CsvStyle) -> Result<Self, String> {
        let mut out = BufWriter::new(create_new(&path)?);
        if style.german {
            // BOM so Excel shows umlauts and °C correctly
            out.write_all(&[0xEF, 0xBB, 0xBF]).map_err(io_text)?;
        }
        writeln!(out, "{}", header.join(style.sep())).map_err(io_text)?;
        out.flush().map_err(io_text)?;
        Ok(Self { out, path, rows: 0, started: Instant::now(), flushed: Instant::now() })
    }

    /// An error means the row (and maybe the last second) is not on the disk.
    pub fn row(&mut self, cells: &[String], style: &CsvStyle) -> Result<(), String> {
        writeln!(self.out, "{}", cells.join(style.sep())).map_err(io_text)?;
        // the first one at once: the next can be an hour away
        if self.rows == 0 || self.flushed.elapsed() >= FLUSH_EVERY {
            self.out.flush().map_err(io_text)?;
            self.flushed = Instant::now();
        }
        self.rows += 1;
        Ok(())
    }

    pub fn finish(mut self) -> Result<(), String> {
        self.out.flush().map_err(io_text)
    }
}

// ---------------------------------------------------------------- raw recordings

const RAW_MAGIC: &[u8; 8] = b"TCRAW001";
const RAW_HEADER: u64 = 24;

/// The same with every picture packed (see `pack.rs`). A picture is a head of `PACK_HEAD` bytes
/// – length of the data u32, kind u8 (0 = plain values, 1 = packed), "WBF", time in ms f64,
/// CRC-32 u32 over the head before it and the data – and the data. After the last picture comes
/// where each one is (position u64, time f64), then position of this list u64, number u32,
/// CRC-32 over all of it u32 and `INDEX_MAGIC`. Without this end the pictures are looked up one by one.
const PACK_MAGIC: &[u8; 8] = b"TCRAW002";
const PACK_HEAD: usize = 20;
const PICTURE_MARK: &[u8; 3] = b"WBF";
const INDEX_MAGIC: &[u8; 8] = b"WBSINDEX";
const INDEX_TAIL: usize = 24;

/// One picture as it stands in a packed file.
fn packed_picture(t_ms: f64, f: &ThermalFrame) -> Vec<u8> {
    let plain = f.raw.len() * 2;
    let mut buf = Vec::with_capacity(PACK_HEAD + plain);
    buf.extend_from_slice(&[0; PACK_HEAD]);
    pack(&f.raw, f.w, &mut buf);
    let packed = buf.len() < PACK_HEAD + plain;
    if !packed {
        // pure noise: never larger than without packing
        buf.truncate(PACK_HEAD);
        buf.extend(f.raw.iter().flat_map(|v| v.to_le_bytes()));
    }
    let len = (buf.len() - PACK_HEAD) as u32;
    buf[0..4].copy_from_slice(&len.to_le_bytes());
    buf[4] = packed as u8;
    buf[5..8].copy_from_slice(PICTURE_MARK);
    buf[8..16].copy_from_slice(&t_ms.to_le_bytes());
    let crc = crc32(crc32(0, &buf[..16]), &buf[PACK_HEAD..]);
    buf[16..20].copy_from_slice(&crc.to_le_bytes());
    buf
}

/// List of all pictures for the end of a packed file; `at` = where it begins.
fn packed_index(at: u64, index: &[(u64, f64)]) -> Vec<u8> {
    let mut b = Vec::with_capacity(index.len() * 16 + INDEX_TAIL);
    for (pos, t) in index {
        b.extend_from_slice(&pos.to_le_bytes());
        b.extend_from_slice(&t.to_le_bytes());
    }
    b.extend_from_slice(&at.to_le_bytes());
    b.extend_from_slice(&(index.len() as u32).to_le_bytes());
    b.extend_from_slice(&crc32(0, &b).to_le_bytes());
    b.extend_from_slice(INDEX_MAGIC);
    b
}

/// Raw radiometric recording: every frame keeps its 16-bit sensor values, so it can be
/// evaluated again later with other emissivity settings.
pub struct RawWriter {
    out: BufWriter<File>,
    pub path: PathBuf,
    pub frames: u64,
    pub started: Instant,
    flushed: Instant,
    /// time between two pictures and when the next one is due, in ms; 0 = every picture
    every_ms: f64,
    next_ms: f64,
    w: usize,
    h: usize,
    /// packed: where each picture is, and its time
    index: Option<Vec<(u64, f64)>>,
    pos: u64,
}

impl RawWriter {
    pub fn create(path: PathBuf, w: usize, h: usize, packed: bool) -> Result<Self, String> {
        let mut out = BufWriter::with_capacity(1 << 20, create_new(&path)?);
        let mut hdr = Vec::with_capacity(RAW_HEADER as usize);
        hdr.extend_from_slice(if packed { PACK_MAGIC } else { RAW_MAGIC });
        hdr.extend_from_slice(&(w as u32).to_le_bytes());
        hdr.extend_from_slice(&(h as u32).to_le_bytes());
        hdr.extend_from_slice(&[0u8; 8]);
        out.write_all(&hdr).map_err(io_text)?;
        out.flush().map_err(io_text)?;
        Ok(Self { out, path, frames: 0, started: Instant::now(), flushed: Instant::now(), every_ms: 0.0, next_ms: 0.0, w, h, index: packed.then(Vec::new), pos: RAW_HEADER })
    }

    /// Time lapse: keep only one picture every `s` seconds, beginning with the first.
    pub fn every(mut self, s: f32) -> Self {
        self.every_ms = s as f64 * 1000.0;
        self
    }

    /// `Ok(false)` when the frame size changed (e.g. after rotating); an error when the
    /// disk did not take the frame. Only frames that were accepted are counted.
    pub fn push(&mut self, f: &ThermalFrame) -> Result<bool, String> {
        if f.w != self.w || f.h != self.h {
            return Ok(false);
        }
        let t_ms = self.started.elapsed().as_secs_f64() * 1000.0;
        self.push_at(t_ms, f)
    }

    /// Like `push`, with the time of the picture given in ms since the first one.
    pub fn push_at(&mut self, t_ms: f64, f: &ThermalFrame) -> Result<bool, String> {
        if self.every_ms > 0.0 {
            if t_ms < self.next_ms {
                return Ok(true);
            }
            // in step with the beginning, also after a pause
            self.next_ms = ((t_ms / self.every_ms).floor() + 1.0) * self.every_ms;
        }
        let buf = if self.index.is_some() {
            packed_picture(t_ms, f)
        } else {
            let mut buf = Vec::with_capacity(8 + f.raw.len() * 2);
            buf.extend_from_slice(&t_ms.to_le_bytes());
            for v in &f.raw {
                buf.extend_from_slice(&v.to_le_bytes());
            }
            buf
        };
        self.out.write_all(&buf).map_err(io_text)?;
        if let Some(i) = &mut self.index {
            i.push((self.pos, t_ms));
        }
        self.pos += buf.len() as u64;
        // the first one at once: with a time lapse the next can be an hour away
        if self.frames == 0 || self.flushed.elapsed() >= FLUSH_EVERY {
            self.out.flush().map_err(io_text)?;
            self.flushed = Instant::now();
        }
        self.frames += 1;
        Ok(true)
    }

    pub fn packed(&self) -> bool {
        self.index.is_some()
    }

    /// Size of the finished file.
    pub fn bytes(&self) -> u64 {
        self.pos + self.index.as_ref().map_or(0, |i| i.len() * 16 + INDEX_TAIL) as u64
    }

    pub fn finish(mut self) -> Result<(), String> {
        if let Some(i) = &self.index {
            self.out.write_all(&packed_index(self.pos, i)).map_err(io_text)?;
        }
        self.out.flush().map_err(io_text)
    }
}

pub fn save_raw_single(f: &ThermalFrame, path: PathBuf, packed: bool) -> Result<(), String> {
    let mut w = RawWriter::create(path.clone(), f.w, f.h, packed)?;
    let r = w.push(f).and_then(|_| w.finish());
    if r.is_err() {
        let _ = std::fs::remove_file(path);
    }
    r
}

pub struct RawReader {
    file: File,
    #[allow(dead_code)]
    pub path: PathBuf,
    pub w: usize,
    pub h: usize,
    pub frames: usize,
    pub duration_ms: f64,
    /// The file ends in the middle of a picture (recording was cut off). A packed one can also
    /// be damaged from there on.
    pub cut_off: bool,
    /// packed: where each picture is, and its time
    index: Option<Vec<(u64, f64)>>,
    /// packed: the list of pictures at the end is missing; what comes here is no picture
    open_end: Option<u64>,
}

/// Longest time stamp taken seriously (about 115 days); anything else is file damage.
const MAX_TIME_MS: f64 = 1e10;
/// Largest picture side that is opened.
const MAX_SIDE: usize = 4096;

/// Stored time of picture `index`, or a guess at 25 pictures per second if it is damaged.
fn sane_time(t: f64, index: u64) -> f64 {
    if t.is_finite() && (0.0..=MAX_TIME_MS).contains(&t) {
        t
    } else {
        index as f64 * 40.0
    }
}

impl RawReader {
    pub fn open(path: &Path) -> Result<Self, String> {
        let mut r = Self::open_quick(path)?;
        if r.index.is_some() {
            r.duration_ms = r.time_of(r.frames - 1);
        } else if let Ok((t, _)) = r.read(r.frames - 1) {
            r.duration_ms = t;
        }
        Ok(r)
    }

    /// Without the duration, which needs a look at the last picture.
    fn open_quick(path: &Path) -> Result<Self, String> {
        let mut file = File::open(path).map_err(|e| e.to_string())?;
        let mut hdr = [0u8; RAW_HEADER as usize];
        file.read_exact(&mut hdr).map_err(|_| tr("Datei zu kurz").to_string())?;
        let packed = &hdr[0..8] == PACK_MAGIC;
        if !packed && &hdr[0..8] != RAW_MAGIC {
            return Err(tr("keine Rohdaten-Aufnahme dieser App (.tcraw)").into());
        }
        let w = u32::from_le_bytes(hdr[8..12].try_into().unwrap()) as usize;
        let h = u32::from_le_bytes(hdr[12..16].try_into().unwrap()) as usize;
        if w < 2 || h < 2 || w > MAX_SIDE || h > MAX_SIDE {
            return Err(tr("ungültige Bildgröße").into());
        }
        let len = file.metadata().map_err(|e| e.to_string())?.len();
        if packed {
            return Self::open_packed(file, path, w, h, len);
        }
        let fsz = 8 + (w * h * 2) as u64;
        let frames = ((len.saturating_sub(RAW_HEADER)) / fsz) as usize;
        if frames == 0 {
            return Err(tr("keine Bilder in der Datei").into());
        }
        let cut_off = (len - RAW_HEADER) % fsz != 0;
        Ok(Self { file, path: path.to_path_buf(), w, h, frames, duration_ms: 0.0, cut_off, index: None, open_end: None })
    }

    fn open_packed(mut file: File, path: &Path, w: usize, h: usize, len: u64) -> Result<Self, String> {
        let mut r = match read_index(&mut file, len) {
            Some(index) => Self { file, path: path.to_path_buf(), w, h, frames: index.len(), duration_ms: 0.0, cut_off: false, index: Some(index), open_end: None },
            None => {
                let (index, end) = find_pictures(&mut file, w, h, len);
                Self { file, path: path.to_path_buf(), w, h, frames: index.len(), duration_ms: 0.0, cut_off: end != len, index: Some(index), open_end: Some(end) }
            }
        };
        // without the list the last picture can be one whose data only look complete
        while r.open_end.is_some() && r.frames > 0 && r.read(r.frames - 1).is_err() {
            let last = r.index.as_mut().and_then(Vec::pop);
            (r.frames, r.cut_off, r.open_end) = (r.frames - 1, true, last.map(|l| l.0));
        }
        if r.frames == 0 {
            return Err(tr("keine Bilder in der Datei").into());
        }
        Ok(r)
    }

    pub fn packed(&self) -> bool {
        self.index.is_some()
    }

    /// Bytes picture `index` takes up in the file.
    pub fn bytes_of(&self, index: usize) -> u64 {
        let Some(l) = &self.index else { return 8 + (self.w * self.h * 2) as u64 };
        match (l.get(index), l.get(index + 1)) {
            (Some(a), Some(b)) => b.0 - a.0,
            _ => 0, // not worth another look into the file
        }
    }

    fn read_packed(&mut self, pos: u64, i: u64) -> Result<(f64, ThermalFrame), String> {
        let broken = || trf!("Bild {n} ist beschädigt", n = i + 1);
        let mut head = [0u8; PACK_HEAD];
        self.file.seek(SeekFrom::Start(pos)).map_err(|e| e.to_string())?;
        self.file.read_exact(&mut head).map_err(|_| broken())?;
        let len = picture_len(&head, self.w, self.h).ok_or_else(broken)?;
        let mut data = vec![0u8; len];
        self.file.read_exact(&mut data).map_err(|_| broken())?;
        if crc32(crc32(0, &head[..16]), &data).to_le_bytes() != head[16..20] {
            return Err(broken());
        }
        let raw = if head[4] == 0 {
            (len == self.w * self.h * 2).then(|| data.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect())
        } else {
            unpack(&data, self.w, self.h)
        };
        let t = sane_time(f64::from_le_bytes(head[8..16].try_into().unwrap()), i);
        Ok((t, ThermalFrame { w: self.w, h: self.h, raw: raw.ok_or_else(broken)? }))
    }

    pub fn read(&mut self, index: usize) -> Result<(f64, ThermalFrame), String> {
        let fsz = 8 + (self.w * self.h * 2) as u64;
        let i = index.min(self.frames - 1) as u64;
        if let Some(l) = &self.index {
            let pos = l[i as usize].0;
            return self.read_packed(pos, i);
        }
        self.file.seek(SeekFrom::Start(RAW_HEADER + i * fsz)).map_err(|e| e.to_string())?;
        let mut buf = vec![0u8; fsz as usize];
        self.file.read_exact(&mut buf).map_err(|e| e.to_string())?;
        let t = sane_time(f64::from_le_bytes(buf[0..8].try_into().unwrap()), i);
        let raw = buf[8..].chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
        Ok((t, ThermalFrame { w: self.w, h: self.h, raw }))
    }

    /// Index of the frame shown at time `t_ms` (binary search over the stored times).
    pub fn index_at(&mut self, t_ms: f64) -> usize {
        let (mut lo, mut hi) = (0usize, self.frames - 1);
        while lo < hi {
            let mid = (lo + hi + 1) / 2;
            let tm = self.time_of(mid);
            if tm <= t_ms {
                lo = mid;
            } else {
                hi = mid - 1;
            }
        }
        lo
    }

    fn time_of(&mut self, index: usize) -> f64 {
        if let Some(l) = &self.index {
            return l.get(index).map_or(0.0, |p| sane_time(p.1, index as u64));
        }
        let fsz = 8 + (self.w * self.h * 2) as u64;
        let mut b = [0u8; 8];
        if self.file.seek(SeekFrom::Start(RAW_HEADER + index as u64 * fsz)).is_ok() && self.file.read_exact(&mut b).is_ok() {
            sane_time(f64::from_le_bytes(b), index as u64)
        } else {
            0.0
        }
    }
}

/// Length of the data behind the head of a packed picture; `None` if it is none.
fn picture_len(head: &[u8; PACK_HEAD], w: usize, h: usize) -> Option<usize> {
    let len = u32::from_le_bytes(head[0..4].try_into().unwrap()) as usize;
    (&head[5..8] == PICTURE_MARK && head[4] <= 1 && len <= w * h * 2).then_some(len)
}

/// The list at the end of a packed file, if it is there and undamaged.
fn read_index(file: &mut File, len: u64) -> Option<Vec<(u64, f64)>> {
    let tail_at = len.checked_sub(INDEX_TAIL as u64).filter(|p| *p >= RAW_HEADER)?;
    let mut tail = [0u8; INDEX_TAIL];
    file.seek(SeekFrom::Start(tail_at)).ok()?;
    file.read_exact(&mut tail).ok()?;
    let at = u64::from_le_bytes(tail[0..8].try_into().unwrap());
    let n = u32::from_le_bytes(tail[8..12].try_into().unwrap()) as u64;
    if &tail[16..] != INDEX_MAGIC || at < RAW_HEADER || at.checked_add(n * 16) != Some(tail_at) {
        return None;
    }
    let mut b = vec![0u8; (n * 16) as usize];
    file.seek(SeekFrom::Start(at)).ok()?;
    file.read_exact(&mut b).ok()?;
    if crc32(crc32(0, &b), &tail[..12]).to_le_bytes() != tail[12..16] {
        return None;
    }
    let list: Vec<(u64, f64)> = b.chunks_exact(16).map(|c| (u64::from_le_bytes(c[..8].try_into().unwrap()), f64::from_le_bytes(c[8..].try_into().unwrap()))).collect();
    let rising = list.windows(2).all(|p| p[0].0 < p[1].0) && list.iter().all(|p| p.0 >= RAW_HEADER && p.0 < at);
    rising.then_some(list)
}

/// Goes from picture to picture until the end or the first damage; also returns where that is.
fn find_pictures(file: &mut File, w: usize, h: usize, len: u64) -> (Vec<(u64, f64)>, u64) {
    let (mut list, mut pos) = (Vec::new(), RAW_HEADER);
    let mut head = [0u8; PACK_HEAD];
    while file.seek(SeekFrom::Start(pos)).is_ok() && file.read_exact(&mut head).is_ok() {
        let Some(n) = picture_len(&head, w, h) else { break };
        let next = pos + (PACK_HEAD + n) as u64;
        if next > len {
            break;
        }
        list.push((pos, f64::from_le_bytes(head[8..16].try_into().unwrap())));
        pos = next;
    }
    (list, pos)
}

/// Completes a packed recording that was never closed, so that it opens quickly from now on.
/// Returns the number of pictures.
pub fn repair_raw(path: &Path) -> Result<usize, String> {
    let r = RawReader::open(path)?;
    let (frames, end) = (r.frames, r.open_end);
    let (Some(end), Some(index)) = (end, r.index) else { return Ok(frames) };
    drop(r.file);
    let mut f = OpenOptions::new().read(true).write(true).open(path).map_err(io_text)?;
    let list = packed_index(end, &index);
    // only half a picture or half a list may be dropped: behind damage in the middle others can follow
    let rest = f.metadata().map_err(io_text)?.len() - end;
    let mut half = Vec::new();
    if rest >= (PACK_HEAD + r.w * r.h * 2) as u64 && rest <= list.len() as u64 {
        f.seek(SeekFrom::Start(end)).and_then(|_| f.read_to_end(&mut half)).map_err(io_text)?;
    }
    if rest < (PACK_HEAD + r.w * r.h * 2) as u64 || !half.is_empty() && list.starts_with(&half) {
        f.set_len(end).map_err(io_text)?;
        f.seek(SeekFrom::Start(end)).map_err(io_text)?;
        f.write_all(&list).map_err(io_text)?;
    }
    Ok(frames)
}

// ---------------------------------------------------------------- opening files for analysis

/// Frames to look at again: one streamed recording, pictures loaded into memory
/// (single photos, interval series, CSV tables), or a large series read bit by bit.
pub enum FrameStore {
    File(RawReader),
    Memory { frames: Vec<(f64, ThermalFrame)>, names: Vec<String> },
    /// a series too large for the memory
    Series(FileSeries),
}

/// One file of a series.
struct Part {
    path: PathBuf,
    /// number of its first picture in the series, and how many it has
    first: usize,
    frames: usize,
    /// time of its beginning in the series
    base_ms: f64,
    duration_ms: f64,
}

/// Files shown one after the other; pictures are read when they are needed.
pub struct FileSeries {
    parts: Vec<Part>,
    size: (usize, usize),
    /// the file read last stays open
    open: Option<(usize, RawReader)>,
}

impl FileSeries {
    fn frames(&self) -> usize {
        self.parts.last().map_or(0, |p| p.first + p.frames)
    }

    /// The file of picture `index`, and its number there.
    fn locate(&self, index: usize) -> (usize, usize) {
        let k = self.parts.partition_point(|p| p.first <= index) - 1;
        (k, index - self.parts[k].first)
    }

    fn reader(&mut self, k: usize) -> Result<&mut RawReader, String> {
        if self.open.as_ref().is_none_or(|o| o.0 != k) {
            let p = &self.parts[k];
            let r = RawReader::open_quick(&p.path)?;
            if (r.w, r.h) != self.size || r.frames < p.frames {
                return Err(trf!("{file} wurde inzwischen geändert", file = p.path.file_name().unwrap_or_default().to_string_lossy()));
            }
            self.open = Some((k, r));
        }
        Ok(&mut self.open.as_mut().unwrap().1)
    }

    fn read(&mut self, index: usize) -> Result<(f64, ThermalFrame), String> {
        let (k, i) = self.locate(index.min(self.frames() - 1));
        let (t, f) = self.reader(k)?.read(i)?;
        Ok((self.parts[k].base_ms + t, f))
    }

    fn index_at(&mut self, t_ms: f64) -> usize {
        let k = self.parts.partition_point(|p| p.base_ms <= t_ms).saturating_sub(1);
        let (first, base, last) = (self.parts[k].first, self.parts[k].base_ms, self.parts[k].frames - 1);
        if t_ms - base >= self.parts[k].duration_ms {
            return first + last;
        }
        let Ok(r) = self.reader(k) else { return first };
        let i = r.index_at(t_ms - base).min(last);
        // the first picture of a file can come some time after its beginning
        if i == 0 && first > 0 && r.time_of(0) > t_ms - base {
            first - 1
        } else {
            first + i
        }
    }

    fn name_of(&self, index: usize) -> String {
        if index >= self.frames() {
            return String::new();
        }
        let (k, i) = self.locate(index);
        part_name(&self.parts[k].path, self.parts[k].frames, i)
    }
}

/// Name of a picture of a series, with its number if the file has several.
fn part_name(path: &Path, frames: usize, i: usize) -> String {
    let name = path.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
    if frames > 1 {
        format!("{name} [{}]", i + 1)
    } else {
        name
    }
}

impl FrameStore {
    pub fn frames(&self) -> usize {
        match self {
            FrameStore::File(r) => r.frames,
            FrameStore::Memory { frames, .. } => frames.len(),
            FrameStore::Series(s) => s.frames(),
        }
    }

    pub fn duration_ms(&self) -> f64 {
        match self {
            FrameStore::File(r) => r.duration_ms,
            FrameStore::Memory { frames, .. } => frames.last().map(|f| f.0).unwrap_or(0.0),
            FrameStore::Series(s) => s.parts.last().map_or(0.0, |p| p.base_ms + p.duration_ms),
        }
    }

    pub fn read(&mut self, index: usize) -> Result<(f64, ThermalFrame), String> {
        match self {
            FrameStore::File(r) => r.read(index),
            FrameStore::Memory { frames, .. } => {
                frames.get(index.min(frames.len().saturating_sub(1))).cloned().ok_or_else(|| tr("leer").to_string())
            }
            FrameStore::Series(s) => s.read(index),
        }
    }

    pub fn index_at(&mut self, t_ms: f64) -> usize {
        match self {
            FrameStore::File(r) => r.index_at(t_ms),
            FrameStore::Memory { frames, .. } => frames.partition_point(|f| f.0 <= t_ms).saturating_sub(1),
            FrameStore::Series(s) => s.index_at(t_ms),
        }
    }

    /// File name of a picture of a series (empty for a single recording).
    pub fn name_of(&self, index: usize) -> String {
        match self {
            FrameStore::File(_) => String::new(),
            FrameStore::Memory { names, .. } => names.get(index).cloned().unwrap_or_default(),
            FrameStore::Series(s) => s.name_of(index),
        }
    }
}

const MAX_CSV_BYTES: u64 = 200_000_000;

/// Temperature table (°C) as saved by "Temperatur-Tabelle mitspeichern".
/// Accepts ";" with decimal comma, "," with decimal point and tabs; skips text rows.
pub fn load_matrix_csv(path: &Path) -> Result<(usize, usize, Vec<f32>), String> {
    if std::fs::metadata(path).map_err(|e| e.to_string())?.len() > MAX_CSV_BYTES {
        return Err(tr("Datei zu groß für eine Temperatur-Tabelle").into());
    }
    // tables saved again by a spreadsheet are often not UTF-8; the numbers are readable anyway
    let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
    let text = String::from_utf8_lossy(&bytes);
    let text = text.trim_start_matches('\u{feff}');
    let mut rows: Vec<Vec<f32>> = Vec::new();
    let empty = |rows: &[Vec<f32>]| rows.iter().all(|r| r.iter().all(|v| v.is_nan()));
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let (sep, comma_decimal) = if line.contains(';') {
            (';', true)
        } else if line.contains('\t') {
            ('\t', true)
        } else {
            (',', false)
        };
        let vals: Option<Vec<f32>> = line
            .split(sep)
            .map(|c| {
                let c = c.trim().trim_matches('"');
                let c = if comma_decimal { c.replace(',', ".") } else { c.to_string() };
                // an empty cell: this pixel had no value
                if c.is_empty() { Some(f32::NAN) } else { c.parse::<f32>().ok().filter(|v| v.is_finite()) }
            })
            .collect();
        match vals {
            // empty cells alone are a table only in the width of the others
            Some(v) if v.iter().any(|v| v.is_finite()) => {
                if empty(&rows) {
                    rows.retain(|r| r.len() == v.len());
                }
                rows.push(v)
            }
            Some(v) if v.len() > 1 => rows.push(v),
            _ if empty(&rows) => rows.clear(), // header lines
            _ => return Err(trf!("Zeile {n} ist keine Zahlenreihe", n = rows.len() + 1)),
        }
    }
    if empty(&rows) {
        rows.clear();
    }
    let h = rows.len();
    let w = rows.first().map(|r| r.len()).unwrap_or(0);
    if w < 2 || h < 2 {
        return Err(tr("keine Temperatur-Tabelle gefunden").into());
    }
    if w > MAX_SIDE || h > MAX_SIDE {
        return Err(tr("ungültige Bildgröße").into());
    }
    if rows.iter().any(|r| r.len() != w) {
        return Err(tr("Zeilen sind unterschiedlich lang").into());
    }
    Ok((w, h, rows.into_iter().flatten().collect()))
}

/// Turns object temperatures back into raw sensor values, given the table
/// raw → °C that was used when the temperatures were calculated.
pub fn temps_to_raw(temps: &[f32], table: &[f32]) -> Vec<u16> {
    temps
        .iter()
        .map(|&t| {
            if t.is_nan() {
                return 0; // no table has a temperature there
            }
            // the table begins with raw values that have no temperature
            let i = table.partition_point(|&v| v.is_nan() || v < t).min(table.len() - 1);
            if i > 0 && (t - table[i - 1]).abs() < (table[i] - t).abs() {
                (i - 1) as u16
            } else {
                i as u16
            }
        })
        .collect()
}

/// Opens every given .tcraw file as one series, ordered by file name.
/// Times come from the stored frame times, or from the file dates for single photos.
/// Damaged files and files of another picture size are left out; the second value says which.
pub fn load_raw_series(paths: &[PathBuf]) -> Result<(FrameStore, Vec<String>), String> {
    load_series_limited(paths, MAX_SERIES_BYTES)
}

/// A series up to this size is held in memory, a larger one is read when it is needed.
const MAX_SERIES_BYTES: u64 = 2_000_000_000;

fn load_series_limited(paths: &[PathBuf], max_bytes: u64) -> Result<(FrameStore, Vec<String>), String> {
    let mut paths = paths.to_vec();
    paths.sort();
    let mut parts: Vec<Part> = Vec::new();
    let mut first_mtime: Option<std::time::SystemTime> = None;
    let mut size: Option<(usize, usize)> = None;
    let mut skipped = Vec::new();
    let mut bytes = 0u64;
    for p in &paths {
        let name = p.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
        let r = match RawReader::open(p) {
            Ok(r) => r,
            Err(e) => {
                skipped.push(trf!("{name} übersprungen: {e}", name = name, e = e));
                continue;
            }
        };
        if size.is_some_and(|s| s != (r.w, r.h)) {
            skipped.push(trf!("{name} übersprungen: andere Bildgröße als die übrigen Dateien", name = name));
            continue;
        }
        size = Some((r.w, r.h));
        bytes += (r.w * r.h * 2 * r.frames) as u64;
        let mtime = std::fs::metadata(p).and_then(|m| m.modified()).ok();
        let base_ms = match (mtime, first_mtime) {
            (Some(m), Some(f)) => m.duration_since(f).map(|d| d.as_secs_f64() * 1000.0).unwrap_or(0.0),
            (Some(m), None) => {
                first_mtime = Some(m);
                0.0
            }
            _ => 0.0,
        };
        let (first, after) = parts.last().map_or((0, 0.0), |p| (p.first + p.frames, p.base_ms + p.duration_ms + 1.0));
        parts.push(Part { path: p.clone(), first, frames: r.frames, base_ms: base_ms.max(after), duration_ms: r.duration_ms });
    }
    let Some(size) = size else {
        return Err(skipped.into_iter().next().unwrap_or_else(|| tr("keine Bilder gefunden").into()));
    };
    if bytes > max_bytes {
        return Ok((FrameStore::Series(FileSeries { parts, size, open: None }), skipped));
    }
    let mut frames = Vec::new();
    let mut names = Vec::new();
    for p in &parts {
        let mut r = RawReader::open_quick(&p.path);
        for i in 0..p.frames {
            let Ok((t, f)) = r.as_mut().map_err(|e| e.clone()).and_then(|r| r.read(i)) else {
                skipped.push(trf!("{name}: ab Bild {n} nicht lesbar", name = part_name(&p.path, 1, 0), n = i + 1));
                break;
            };
            frames.push((p.base_ms + t, f));
            names.push(part_name(&p.path, p.frames, i));
        }
    }
    if frames.is_empty() {
        return Err(skipped.into_iter().next().unwrap_or_else(|| tr("keine Bilder gefunden").into()));
    }
    Ok((FrameStore::Memory { frames, names }, skipped))
}

// ---------------------------------------------------------------- video (MJPEG AVI)

struct AviWriter {
    out: BufWriter<File>,
    index: Vec<(u32, u32)>,
    pos: u64,
    max_size: u32,
}

const MOVI_FOURCC_POS: u64 = 220;
const AVI_HEADER: u64 = 224;
/// AVI sizes are 32 bit and many players stop at 2 GB: longer videos go on in a new file.
const AVI_MAX_PART: u64 = 1_900_000_000;
/// The header of a running video is brought up to date this often.
const AVI_CHECKPOINT: Duration = Duration::from_secs(2);

/// Fills in the sizes and counts of an AVI whose picture data ends at `movi_end`.
fn patch_avi<W: Write + Seek>(out: &mut W, file_end: u64, movi_end: u64, frames: u32, max_size: u32, fps: Option<f64>) -> std::io::Result<()> {
    let mut patch = |pos: u64, v: u32| -> std::io::Result<()> {
        out.seek(SeekFrom::Start(pos))?;
        out.write_all(&v.to_le_bytes())
    };
    patch(4, (file_end - 8) as u32)?;
    patch(48, frames)?;
    patch(60, max_size)?;
    patch(140, frames)?;
    patch(144, max_size)?;
    patch(216, (movi_end - 216 - 4) as u32)?;
    if let Some(fps) = fps {
        let fps = if fps.is_finite() && fps > 0.5 { fps } else { 25.0 };
        patch(32, (1_000_000.0 / fps) as u32)?;
        patch(128, 1000)?;
        patch(132, (fps * 1000.0).round() as u32)?;
    }
    out.flush()
}

fn write_avi_index<W: Write>(out: &mut W, index: &[(u32, u32)]) -> std::io::Result<()> {
    let mut b = Vec::with_capacity(8 + index.len() * 16);
    b.extend_from_slice(b"idx1");
    b.extend_from_slice(&((index.len() * 16) as u32).to_le_bytes());
    for (off, len) in index {
        b.extend_from_slice(b"00dc");
        b.extend_from_slice(&0x10u32.to_le_bytes());
        b.extend_from_slice(&off.to_le_bytes());
        b.extend_from_slice(&len.to_le_bytes());
    }
    out.write_all(&b)
}

/// Completes a video of this app that was cut off (crash, full disk): keeps every whole
/// picture, drops a half one at the end and writes the index. Returns the picture count.
pub fn repair_avi(path: &Path) -> Result<usize, String> {
    let mut f = OpenOptions::new().read(true).write(true).open(path).map_err(io_text)?;
    let len = f.metadata().map_err(io_text)?.len();
    let mut hdr = [0u8; AVI_HEADER as usize];
    f.read_exact(&mut hdr).map_err(|_| tr("Datei zu kurz").to_string())?;
    if &hdr[0..4] != b"RIFF" || &hdr[8..12] != b"AVI " || &hdr[220..224] != b"movi" {
        return Err(tr("kein Video dieser App").into());
    }
    let mut pos = AVI_HEADER;
    let mut index: Vec<(u32, u32)> = Vec::new();
    let mut max_size = 0u32;
    let mut b = [0u8; 10];
    while pos + 10 <= len {
        f.seek(SeekFrom::Start(pos)).and_then(|_| f.read_exact(&mut b)).map_err(io_text)?;
        let size = u32::from_le_bytes(b[4..8].try_into().unwrap());
        // whole picture chunk that starts like a JPEG?
        if &b[0..4] != b"00dc" || b[8..10] != [0xFF, 0xD8] || pos + 8 + size as u64 > len {
            break;
        }
        index.push(((pos - MOVI_FOURCC_POS) as u32, size));
        max_size = max_size.max(size);
        pos += 8 + size as u64 + (size % 2) as u64;
    }
    if index.is_empty() {
        return Err(tr("keine vollständigen Bilder enthalten").into());
    }
    f.set_len(pos).map_err(io_text)?;
    f.seek(SeekFrom::Start(pos)).map_err(io_text)?;
    let mut end = pos + 8 + index.len() as u64 * 16;
    if write_avi_index(&mut f, &index).is_err() {
        // no room for the index: most players manage without one
        f.set_len(pos).map_err(io_text)?;
        end = pos;
    }
    patch_avi(&mut f, end, pos, index.len() as u32, max_size, None).map_err(io_text)?;
    Ok(index.len())
}

impl AviWriter {
    fn create(path: &Path, w: u32, h: u32) -> Result<Self, String> {
        let f = create_new(path)?;
        let mut out = BufWriter::with_capacity(1 << 20, f);
        let mut hd: Vec<u8> = Vec::with_capacity(224);
        let u32le = |v: &mut Vec<u8>, x: u32| v.extend_from_slice(&x.to_le_bytes());
        hd.extend_from_slice(b"RIFF");
        u32le(&mut hd, 0);
        hd.extend_from_slice(b"AVI ");
        hd.extend_from_slice(b"LIST");
        u32le(&mut hd, 192);
        hd.extend_from_slice(b"hdrl");
        hd.extend_from_slice(b"avih");
        u32le(&mut hd, 56);
        u32le(&mut hd, 40_000); // µs per frame (patched)
        u32le(&mut hd, 0);
        u32le(&mut hd, 0);
        u32le(&mut hd, 0x10); // AVIF_HASINDEX
        u32le(&mut hd, 0); // total frames (patched)
        u32le(&mut hd, 0);
        u32le(&mut hd, 1);
        u32le(&mut hd, 0);
        u32le(&mut hd, w);
        u32le(&mut hd, h);
        hd.extend_from_slice(&[0u8; 16]);
        hd.extend_from_slice(b"LIST");
        u32le(&mut hd, 116);
        hd.extend_from_slice(b"strl");
        hd.extend_from_slice(b"strh");
        u32le(&mut hd, 56);
        hd.extend_from_slice(b"vids");
        hd.extend_from_slice(b"MJPG");
        u32le(&mut hd, 0);
        u32le(&mut hd, 0);
        u32le(&mut hd, 0);
        u32le(&mut hd, 1000); // scale (patched)
        u32le(&mut hd, 25_000); // rate (patched)
        u32le(&mut hd, 0);
        u32le(&mut hd, 0); // length (patched)
        u32le(&mut hd, 0);
        u32le(&mut hd, 0xFFFF_FFFF);
        u32le(&mut hd, 0);
        hd.extend_from_slice(&0u16.to_le_bytes());
        hd.extend_from_slice(&0u16.to_le_bytes());
        hd.extend_from_slice(&(w as u16).to_le_bytes());
        hd.extend_from_slice(&(h as u16).to_le_bytes());
        hd.extend_from_slice(b"strf");
        u32le(&mut hd, 40);
        u32le(&mut hd, 40);
        u32le(&mut hd, w);
        u32le(&mut hd, h);
        hd.extend_from_slice(&1u16.to_le_bytes());
        hd.extend_from_slice(&24u16.to_le_bytes());
        hd.extend_from_slice(b"MJPG");
        u32le(&mut hd, w * h * 3);
        hd.extend_from_slice(&[0u8; 16]);
        hd.extend_from_slice(b"LIST");
        u32le(&mut hd, 0); // movi size (patched)
        hd.extend_from_slice(b"movi");
        debug_assert_eq!(hd.len(), 224);
        out.write_all(&hd).and_then(|_| out.flush()).map_err(io_text)?;
        Ok(Self { out, index: Vec::new(), pos: AVI_HEADER, max_size: 0 })
    }

    fn push_jpeg(&mut self, jpg: &[u8]) -> std::io::Result<()> {
        let len = jpg.len() as u32;
        let offset = (self.pos - MOVI_FOURCC_POS) as u32;
        self.out.write_all(b"00dc")?;
        self.out.write_all(&len.to_le_bytes())?;
        self.out.write_all(jpg)?;
        let mut written = 8 + len as u64;
        if len % 2 == 1 {
            self.out.write_all(&[0])?;
            written += 1;
        }
        self.pos += written;
        self.index.push((offset, len));
        self.max_size = self.max_size.max(len);
        Ok(())
    }

    /// Bytes of the finished file, index included.
    fn total(&self) -> u64 {
        self.pos + 8 + self.index.len() as u64 * 16
    }

    /// Makes everything written so far playable, in case the program never gets to `finish`.
    fn checkpoint(&mut self, fps: f64) -> std::io::Result<()> {
        patch_avi(&mut self.out, self.pos, self.pos, self.index.len() as u32, self.max_size, Some(fps))?;
        self.out.seek(SeekFrom::Start(self.pos)).map(|_| ())
    }

    fn finish(mut self, fps: f64) -> std::io::Result<()> {
        write_avi_index(&mut self.out, &self.index)?;
        let (end, n) = (self.total(), self.index.len() as u32);
        patch_avi(&mut self.out, end, self.pos, n, self.max_size, Some(fps))
    }

    /// Closes the file without writing what is still buffered (after a write error).
    fn abandon(self) {
        let _ = self.out.into_parts();
    }
}

/// File name of part `n` of a video: `video.avi`, `video_teil2.avi` …
fn part_path(first: &Path, n: u32) -> PathBuf {
    if n <= 1 {
        return first.to_path_buf();
    }
    let stem = first.file_stem().unwrap_or_default().to_string_lossy();
    first.with_file_name(format!("{stem}_teil{n}.avi"))
}

/// Pictures waiting to be drawn and written never need more memory than this: more than ten
/// seconds at 25 pictures per second. After that pictures are left out.
const VIDEO_WAITING: usize = 64_000_000;
/// The same for writing an opened recording, which waits instead.
const EXPORT_WAITING: usize = 8_000_000;

/// One picture for a video. It is drawn on another thread, so it brings everything it needs.
pub struct Shot {
    /// when the picture was taken
    pub at: Instant,
    /// memory it needs until it is drawn
    pub bytes: usize,
    pub draw: Box<dyn FnOnce() -> RgbImage + Send>,
    /// its line in the table of values
    pub row: Vec<String>,
}

type Jpeg = Result<Vec<u8>, String>;

struct Job {
    bytes: usize,
    draw: Box<dyn FnOnce() -> RgbImage + Send>,
    done: Sender<Jpeg>,
}

enum Item {
    /// from now on the lines of the pictures go into this table
    Table(CsvLogger, CsvStyle),
    /// `jpg`: the picture once it is drawn; `None` = left out, the one before is shown again
    Picture { at: Instant, jpg: Option<Receiver<Jpeg>>, row: Vec<String> },
}

fn row_bytes(row: &[String]) -> usize {
    128 + row.iter().map(|c| c.len() + std::mem::size_of::<String>()).sum::<usize>()
}

/// What is waiting right now.
#[derive(Default)]
struct Waiting {
    bytes: AtomicUsize,
    pictures: AtomicUsize,
}

/// Why a video ends early.
enum Broken {
    /// no more pictures, but the file is in order
    Picture(String),
    /// the file could not be written
    File(std::io::Error),
    /// the file is finished, and there is no new one to go on with
    Closed(String),
}

/// Starts the threads that draw; they end when no more pictures can come.
fn start_drawing(size: (u32, u32), waiting: &Arc<Waiting>) -> Result<Sender<Job>, String> {
    let (tx, rx) = channel::<Job>();
    let rx = Arc::new(Mutex::new(rx));
    let threads = std::thread::available_parallelism().map_or(1, |n| n.get() / 2).clamp(1, 3);
    for _ in 0..threads {
        let (rx, waiting) = (rx.clone(), waiting.clone());
        let work = move || loop {
            let Ok(Ok(job)) = rx.lock().map(|r| r.recv()) else { return };
            let img = (job.draw)();
            let jpg = if img.dimensions() == size {
                let mut jpg = Vec::with_capacity(64 * 1024);
                let mut enc = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpg, 88);
                enc.encode(img.as_raw(), size.0, size.1, image::ExtendedColorType::Rgb8).map(|_| jpg).map_err(|e| e.to_string())
            } else {
                Err(tr("Bildgröße geändert").into())
            };
            waiting.bytes.fetch_add(jpg.as_ref().map_or(0, |j| j.len()), Ordering::Relaxed);
            waiting.bytes.fetch_sub(job.bytes, Ordering::Relaxed);
            let _ = job.done.send(jpg);
        };
        std::thread::Builder::new().name("videobild".into()).spawn(work).map_err(|e| e.to_string())?;
    }
    Ok(tx)
}

/// Writes the pictures and their lines of values one after the other.
struct VideoWriter {
    avi: AviWriter,
    /// file of the first part, and the one being written
    first: PathBuf,
    current: PathBuf,
    size: (u32, u32),
    max_part: u64,
    fixed_fps: Option<f64>,
    parts: Arc<Mutex<Vec<PathBuf>>>,
    /// times of the first and the last picture in this file
    span: Option<(Instant, Instant)>,
    saved: Instant,
    /// the picture written last
    jpg: Vec<u8>,
    table: Option<(CsvLogger, CsvStyle)>,
    table_error: Arc<Mutex<Option<String>>>,
}

/// Completes a file after a write error, as far as possible; returns the text for the user.
fn rescued(file: &Path, e: std::io::Error) -> String {
    match repair_avi(file) {
        Ok(n) => trf!("{e} – die ersten {n} Bilder von {file} sind erhalten", e = io_text(e), n = n, file = file.display()),
        Err(_) => io_text(e),
    }
}

impl VideoWriter {
    /// Pictures per second from the times the pictures were taken, not from the time they are
    /// written. `next` = time of the picture after the last one of this file.
    fn fps(&self, next: Option<Instant>) -> f64 {
        if let Some(f) = self.fixed_fps {
            return f;
        }
        let n = self.avi.index.len();
        let Some((begin, last)) = self.span else { return 25.0 };
        let steps = if next.is_some() { n } else { n.saturating_sub(1) };
        let secs = next.unwrap_or(last).saturating_duration_since(begin).as_secs_f64();
        if steps > 0 && secs > 0.2 {
            steps as f64 / secs
        } else {
            25.0
        }
    }

    fn table_failed(&mut self, e: String) {
        self.table = None;
        if let Ok(mut t) = self.table_error.lock() {
            *t = Some(e);
        }
    }

    fn run(mut self, rx: Receiver<Item>, waiting: &Waiting) -> Result<(), String> {
        let r = self.write_all(rx, waiting);
        if let Some(Err(e)) = self.table.take().map(|t| t.0.finish()) {
            self.table_failed(e);
        }
        let fps = self.fps(None);
        let close = |avi: AviWriter| avi.finish(fps).map_err(|e| rescued(&self.current, e));
        match r {
            Ok(()) => close(self.avi),
            Err(Broken::Picture(e)) => close(self.avi).and(Err(e)),
            Err(Broken::File(e)) => {
                self.avi.abandon();
                Err(rescued(&self.current, e))
            }
            Err(Broken::Closed(e)) => Err(e),
        }
    }

    fn write_all(&mut self, rx: Receiver<Item>, waiting: &Waiting) -> Result<(), Broken> {
        for item in rx {
            let (at, jpg, row) = match item {
                Item::Table(log, style) => {
                    self.table = Some((log, style));
                    continue;
                }
                Item::Picture { at, jpg, row } => (at, jpg, row),
            };
            let mut bytes = row_bytes(&row);
            if let Some(jpg) = jpg {
                self.jpg = jpg.recv().unwrap_or_else(|_| Err(tr("Video-Thread abgestürzt").into())).map_err(Broken::Picture)?;
                bytes += self.jpg.len();
            }
            if !self.avi.index.is_empty() && self.avi.total() + self.jpg.len() as u64 + 32 > self.max_part {
                self.next_part(at)?;
            }
            self.avi.push_jpeg(&self.jpg).map_err(Broken::File)?;
            self.span = Some((self.span.map_or(at, |s| s.0), at));
            if self.saved.elapsed() >= AVI_CHECKPOINT {
                self.saved = Instant::now();
                let fps = self.fps(None);
                self.avi.checkpoint(fps).map_err(Broken::File)?;
            }
            if let Some(Err(e)) = self.table.as_mut().map(|(log, style)| log.row(&row, style)) {
                self.table_failed(e);
            }
            waiting.bytes.fetch_sub(bytes, Ordering::Relaxed);
            waiting.pictures.fetch_sub(1, Ordering::Relaxed);
        }
        Ok(())
    }

    /// Finishes the file and goes on in a new one, whose first picture was taken at `at`.
    fn next_part(&mut self, at: Instant) -> Result<(), Broken> {
        let name = part_path(&self.first, self.parts.lock().map_or(1, |p| p.len() as u32) + 1);
        // without a new file the old one is closed as usual
        let new = AviWriter::create(&name, self.size.0, self.size.1).map_err(Broken::Picture)?;
        let fps = self.fps(Some(at));
        if let Err(e) = std::mem::replace(&mut self.avi, new).finish(fps) {
            let _ = std::fs::remove_file(&name); // nothing in it
            return Err(Broken::Closed(rescued(&self.current, e)));
        }
        if let Ok(mut p) = self.parts.lock() {
            p.push(name.clone());
        }
        (self.current, self.span, self.saved) = (name, None, Instant::now());
        Ok(())
    }
}

/// Video recording in the background. A few threads draw the pictures and pack them as JPEG,
/// one more writes them in the right order, each together with its line of values.
pub struct VideoRecorder {
    /// `None` once the recording was closed
    tx: Option<(Sender<Job>, Sender<Item>)>,
    handle: Option<JoinHandle<Result<(), String>>>,
    waiting: Arc<Waiting>,
    /// memory for waiting pictures
    pub limit: usize,
    /// All files of this video, the one being written last.
    parts: Arc<Mutex<Vec<PathBuf>>>,
    table_error: Arc<Mutex<Option<String>>>,
    /// Pictures of the video, also those that show the one before again.
    pub frames: u64,
    /// Pictures left out because the computer was too slow.
    pub dropped: u64,
    pub started: Instant,
    pub size: (u32, u32),
}

impl VideoRecorder {
    pub fn start(path: PathBuf, w: u32, h: u32) -> Result<Self, String> {
        Self::start_with(path, w, h, AVI_MAX_PART, None)
    }

    /// Video with a given speed instead of the times of the pictures.
    pub fn start_fixed(path: PathBuf, w: u32, h: u32, fps: f64) -> Result<Self, String> {
        Self::start_with(path, w, h, AVI_MAX_PART, Some(fps))
    }

    fn start_with(path: PathBuf, w: u32, h: u32, max_part: u64, fixed_fps: Option<f64>) -> Result<Self, String> {
        let waiting = Arc::new(Waiting::default());
        let parts = Arc::new(Mutex::new(vec![path.clone()]));
        let table_error = Arc::new(Mutex::new(None));
        let writer = VideoWriter {
            avi: AviWriter::create(&path, w, h)?,
            first: path.clone(),
            current: path,
            size: (w, h),
            max_part,
            fixed_fps,
            parts: parts.clone(),
            span: None,
            saved: Instant::now(),
            jpg: Vec::new(),
            table: None,
            table_error: table_error.clone(),
        };
        let jobs = start_drawing((w, h), &waiting)?;
        let (items, rx) = channel();
        let w2 = waiting.clone();
        let handle = std::thread::Builder::new().name("video".into()).spawn(move || writer.run(rx, &w2)).map_err(|e| e.to_string())?;
        Ok(Self {
            tx: Some((jobs, items)),
            handle: Some(handle),
            waiting,
            limit: VIDEO_WAITING,
            parts,
            table_error,
            frames: 0,
            dropped: 0,
            started: Instant::now(),
            size: (w, h),
        })
    }

    pub fn parts(&self) -> Vec<PathBuf> {
        self.parts.lock().map(|p| p.clone()).unwrap_or_default()
    }

    /// Pictures not written yet.
    pub fn left(&self) -> usize {
        self.waiting.pictures.load(Ordering::Relaxed)
    }

    /// From now on the table gets one line for each picture of the video.
    pub fn add_table(&mut self, log: CsvLogger, style: CsvStyle) {
        if let Some((_, items)) = &self.tx {
            let _ = items.send(Item::Table(log, style));
        }
    }

    /// Why the table of values ended early (told once). The video goes on without it.
    pub fn table_error(&self) -> Option<String> {
        self.table_error.lock().ok()?.take()
    }

    /// Takes a picture without waiting. If too much is waiting already it is left out: the
    /// video shows the one before again, and its line of values stays, so that both keep the
    /// right time. An error means the recording has ended (its reason is the text).
    pub fn push(&mut self, s: Shot) -> Result<(), String> {
        let bytes = self.waiting.bytes.load(Ordering::Relaxed);
        if bytes > 2 * self.limit && !self.is_finished() {
            // the drive has not taken anything for many minutes: not even room for the lines
            self.dropped += 1;
            return Ok(());
        }
        let draw = self.frames == 0 || bytes + s.bytes <= self.limit;
        self.send(s, draw)?;
        self.dropped += !draw as u64;
        Ok(())
    }

    /// Like `push`, but waits instead of leaving a picture out.
    pub fn push_wait(&mut self, s: Shot) -> Result<(), String> {
        while self.waiting.bytes.load(Ordering::Relaxed) > EXPORT_WAITING && !self.is_finished() {
            std::thread::sleep(Duration::from_millis(1));
        }
        self.send(s, true)
    }

    fn send(&mut self, s: Shot, draw: bool) -> Result<(), String> {
        let Some((jobs, items)) = &self.tx else { return Err(tr("Video ist beendet").into()) };
        let (done, jpg) = channel();
        self.waiting.bytes.fetch_add(row_bytes(&s.row) + if draw { s.bytes } else { 0 }, Ordering::Relaxed);
        self.waiting.pictures.fetch_add(1, Ordering::Relaxed);
        if items.send(Item::Picture { at: s.at, jpg: draw.then_some(jpg), row: s.row }).is_err() {
            self.end()?;
            return Err(tr("Video-Thread beendet").into());
        }
        if draw {
            let _ = jobs.send(Job { bytes: s.bytes, draw: s.draw, done });
        }
        self.frames += 1;
        Ok(())
    }

    /// No more pictures; those waiting are still written.
    pub fn close(&mut self) {
        self.tx = None;
    }

    /// Is everything written, or has the recording failed?
    pub fn is_finished(&self) -> bool {
        self.handle.as_ref().is_none_or(|h| h.is_finished())
    }

    /// Closes the video and waits until everything is written.
    pub fn end(&mut self) -> Result<(), String> {
        self.close();
        match self.handle.take() {
            Some(h) => h.join().map_err(|_| tr("Video-Thread abgestürzt").to_string())?,
            None => Ok(()),
        }
    }
}

pub fn open_folder(path: &Path) {
    #[cfg(windows)]
    {
        let _ = std::process::Command::new("explorer").arg(path).spawn();
    }
    #[cfg(not(windows))]
    {
        let _ = std::process::Command::new("xdg-open").arg(path).spawn();
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;

    #[test]
    fn time_lapse_keeps_one_picture_per_step() {
        let dir = std::env::temp_dir().join(format!("wbs_zeitraffer_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let pic = |v: u16| ThermalFrame { w: 64, h: 48, raw: vec![v; 64 * 48] };
        let times = [3.0, 40.0, 1990.0, 2010.0, 2050.0, 3999.0, 4040.0, 9100.0, 9140.0, 10001.0];
        for (every, packed, want) in [(0.0, times.to_vec()), (2.0, vec![3.0, 2010.0, 4040.0, 9100.0, 10001.0])].into_iter().flat_map(|(e, w)| [(e, false, w.clone()), (e, true, w)]) {
            let p = dir.join(format!("a{every}{packed}.tcraw"));
            let mut w = RawWriter::create(p.clone(), 64, 48, packed).unwrap().every(every);
            for (i, t) in times.iter().enumerate() {
                assert_eq!(w.push_at(*t, &pic(19000 + i as u16)), Ok(true));
            }
            assert_eq!(w.push(&ThermalFrame { w: 48, h: 64, raw: vec![0; 64 * 48] }), Ok(false), "gedreht, auch zwischen zwei Bildern");
            assert_eq!(w.frames as usize, want.len());
            let bytes = w.bytes();
            w.finish().unwrap();
            assert_eq!(bytes, std::fs::metadata(&p).unwrap().len());
            let mut r = RawReader::open(&p).unwrap();
            let got: Vec<f64> = (0..r.frames).map(|i| { let (t, f) = r.read(i).unwrap(); assert_eq!(times[(f.raw[0] - 19000) as usize], t); t }).collect();
            assert_eq!(got, want);
        }
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn csv_back_to_raw() {
        let lut = crate::thermal::TempLut::build(&crate::thermal::EmissionSettings::default());
        let raw: Vec<u16> = vec![18000, 19000, 20000, 21000];
        let temps: Vec<f32> = raw.iter().map(|r| lut.c(*r)).collect();
        let dir = std::env::temp_dir().join("wbs_csv_test.csv");
        let style = CsvStyle { german: true };
        save_matrix_csv(&temps, 2, 2, &style, &dir).unwrap();
        let (w, h, t2) = load_matrix_csv(&dir).unwrap();
        assert_eq!((w, h), (2, 2));
        let back = temps_to_raw(&t2, &lut.table);
        for (a, b) in raw.iter().zip(&back) {
            assert!((*a as i32 - *b as i32).abs() <= 2, "{a} vs {b}");
        }
        let _ = std::fs::remove_file(dir);
    }

    /// Empty folder for one test (used again by the next run).
    fn test_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("wbs_test_{name}"));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn frame(base: u16) -> ThermalFrame {
        ThermalFrame { w: 4, h: 3, raw: (0..12).map(|i| base + i).collect() }
    }

    fn write_raw(p: &Path, frames: usize) {
        let mut w = RawWriter::create(p.to_path_buf(), 4, 3, false).unwrap();
        for i in 0..frames {
            assert!(w.push(&frame(18000 + i as u16 * 100)).unwrap());
        }
        w.finish().unwrap();
    }

    #[test]
    fn raw_roundtrip() {
        let p = test_dir("raw").join("a.tcraw");
        write_raw(&p, 5);
        let mut r = RawReader::open(&p).unwrap();
        assert_eq!((r.w, r.h, r.frames, r.cut_off), (4, 3, 5, false));
        let (_, g) = r.read(3).unwrap();
        assert_eq!(g.raw, frame(18300).raw);
    }

    #[test]
    fn existing_recordings_are_never_replaced() {
        let dir = test_dir("names");
        assert_eq!(free_base(&dir, "foto", &[".png", ".tcraw"]), "foto");
        write_raw(&dir.join("foto.tcraw"), 1);
        assert_eq!(free_base(&dir, "foto", &[".png", ".tcraw"]), "foto_2");
        std::fs::write(dir.join("foto_2.png"), b"x").unwrap();
        assert_eq!(free_base(&dir, "foto", &[".png", ".tcraw"]), "foto_3");
        assert!(RawWriter::create(dir.join("foto.tcraw"), 4, 3, false).is_err());
        assert_eq!(RawReader::open(&dir.join("foto.tcraw")).unwrap().frames, 1);
    }

    #[test]
    fn running_raw_recording_is_readable() {
        let p = test_dir("raw_live").join("a.tcraw");
        let mut w = RawWriter::create(p.clone(), 4, 3, false).unwrap();
        w.push(&frame(18000)).unwrap();
        w.flushed = Instant::now() - FLUSH_EVERY; // a second has passed
        w.push(&frame(18100)).unwrap();
        // as after a crash: the writer never gets to finish()
        assert_eq!(RawReader::open(&p).unwrap().frames, 2);
        std::mem::forget(w);
    }

    /// With a time lapse the next picture can be an hour away; the first one is safe at once.
    #[test]
    fn first_picture_and_row_reach_the_disk_at_once() {
        let dir = test_dir("raw_first");
        let mut w = RawWriter::create(dir.join("a.tcraw"), 4, 3, false).unwrap().every(3600.0);
        w.push(&frame(18000)).unwrap();
        assert_eq!(RawReader::open(&dir.join("a.tcraw")).unwrap().frames, 1);
        let mut c = CsvLogger::create(dir.join("a.csv"), &["Zeit".into()], &CsvStyle { german: true }).unwrap();
        c.row(&["12:00".into()], &CsvStyle { german: true }).unwrap();
        assert!(std::fs::read_to_string(dir.join("a.csv")).unwrap().contains("12:00"));
        std::mem::forget((w, c)); // as after a crash
    }

    #[test]
    fn write_errors_are_reported() {
        let p = test_dir("raw_err").join("a.tcraw");
        write_raw(&p, 1);
        // a file opened for reading only refuses every write, like a full disk
        let mut w = RawWriter {
            out: BufWriter::with_capacity(16, File::open(&p).unwrap()),
            path: p.clone(),
            frames: 0,
            started: Instant::now(),
            flushed: Instant::now(),
            every_ms: 0.0,
            next_ms: 0.0,
            w: 4,
            h: 3,
            index: None,
            pos: RAW_HEADER,
        };
        assert!(w.push(&frame(1)).is_err());
        assert_eq!(w.frames, 0);
        let mut c = CsvLogger { out: BufWriter::with_capacity(4, File::open(&p).unwrap()), path: p, rows: 0, started: Instant::now(), flushed: Instant::now() };
        assert!(c.row(&["lange Zeile".to_string()], &CsvStyle { german: true }).is_err());
        assert_eq!(c.rows, 0);
    }

    #[test]
    fn damaged_raw_files() {
        let dir = test_dir("raw_bad");
        let p = dir.join("a.tcraw");
        write_raw(&p, 3);
        let good = std::fs::read(&p).unwrap();
        let open = |b: &[u8]| {
            let q = dir.join("b.tcraw");
            std::fs::write(&q, b).unwrap();
            RawReader::open(&q)
        };
        // every possible cut: never a panic, only whole pictures
        for n in 0..good.len() {
            match open(&good[..n]) {
                Ok(mut r) => {
                    assert_eq!(r.frames, (n - 24) / 32);
                    assert_eq!(r.cut_off, (n - 24) % 32 != 0);
                    r.read(r.frames - 1).unwrap();
                }
                Err(_) => assert!(n < 24 + 32),
            }
        }
        // nonsense in the header
        for (at, v) in [(0usize, 0u8), (8, 0), (9, 0xFF), (12, 0), (15, 0xFF)] {
            let mut b = good.clone();
            b[at] = v;
            assert!(open(&b).is_err(), "Byte {at}");
        }
        // nonsense times
        for t in [f64::NAN, f64::INFINITY, -5.0, 1e300] {
            let mut b = good.clone();
            b[24 + 64..24 + 72].copy_from_slice(&t.to_le_bytes());
            let r = open(&b).unwrap();
            assert_eq!(r.duration_ms, 80.0);
        }
    }

    // ------------------------------------------------------------ packed files

    /// Pictures of a moving scene, every one different.
    fn scene(n: usize) -> Vec<ThermalFrame> {
        let mut s = crate::sim::DemoScene::new();
        (0..n).map(|i| s.frame(i as f64 * 0.2)).collect()
    }

    fn write_packed(p: &Path, frames: &[ThermalFrame], finish: bool) -> u64 {
        let _ = std::fs::remove_file(p);
        let mut w = RawWriter::create(p.to_path_buf(), frames[0].w, frames[0].h, true).unwrap();
        for (i, f) in frames.iter().enumerate() {
            assert!(w.push_at(i as f64 * 40.0 + 0.125, f).unwrap());
        }
        let bytes = w.bytes();
        if finish {
            w.finish().unwrap();
        } else {
            w.out.flush().unwrap(); // as after a crash
        }
        bytes
    }

    #[test]
    fn packed_recording_is_the_same_bit_by_bit() {
        let dir = test_dir("pack");
        let (a, b) = (dir.join("a.tcraw"), dir.join("b.tcraw"));
        let mut frames = scene(6);
        // nothing to gain here: stored as it is
        let mut z = 1u32;
        frames[3].raw.iter_mut().for_each(|v| {
            z = z.wrapping_mul(1664525).wrapping_add(1013904223);
            *v = (z >> 16) as u16;
        });
        let bytes = write_packed(&a, &frames, true);
        assert_eq!(bytes, std::fs::metadata(&a).unwrap().len());
        let mut plain = RawWriter::create(b.clone(), 256, 192, false).unwrap();
        for (i, f) in frames.iter().enumerate() {
            plain.push_at(i as f64 * 40.0 + 0.125, f).unwrap();
        }
        assert!(bytes < plain.bytes() * 6 / 10, "{bytes} von {}", plain.bytes());
        plain.finish().unwrap();
        let (mut a, mut b) = (RawReader::open(&a).unwrap(), RawReader::open(&b).unwrap());
        assert!(a.packed() && !b.packed() && !a.cut_off);
        assert_eq!((a.w, a.h, a.frames, a.duration_ms), (b.w, b.h, b.frames, b.duration_ms));
        assert!(a.bytes_of(3) <= (PACK_HEAD + 256 * 192 * 2) as u64);
        // in any order
        for i in [5, 0, 3, 2, 4, 1, 1, 99] {
            let ((ta, fa), (tb, fb)) = (a.read(i).unwrap(), b.read(i).unwrap());
            assert!(ta == tb && fa.raw == fb.raw && fa.raw == frames[i.min(5)].raw, "Bild {i}");
        }
        for t in [-1.0, 0.0, 0.125, 40.0, 41.0, 160.2, 1e6] {
            assert_eq!(a.index_at(t), b.index_at(t), "Zeit {t}");
        }
    }

    /// Every cut in the last pictures and in the list: whole pictures stay, and it is said.
    #[test]
    fn packed_recording_cut_anywhere() {
        let dir = test_dir("pack_cut");
        let p = dir.join("a.tcraw");
        let frames: Vec<ThermalFrame> = (0..4).map(|i| frame(18000 + i * 100)).collect();
        write_packed(&p, &frames, true);
        let good = std::fs::read(&p).unwrap();
        let ends: Vec<u64> = {
            let l = RawReader::open(&p).unwrap().index.unwrap();
            l.iter().skip(1).map(|e| e.0).chain([good.len() as u64 - 4 * 16 - INDEX_TAIL as u64]).collect()
        };
        for n in 0..good.len() {
            std::fs::write(&p, &good[..n]).unwrap();
            let whole = ends.iter().filter(|e| **e <= n as u64).count();
            match RawReader::open(&p) {
                Ok(mut r) => {
                    assert_eq!(r.frames, whole, "{n} Byte");
                    assert_eq!(r.cut_off, !ends.contains(&(n as u64)));
                    for (i, f) in frames.iter().enumerate().take(whole) {
                        assert!(r.read(i).unwrap().1.raw == f.raw);
                    }
                    assert_eq!(r.duration_ms, (whole - 1) as f64 * 40.0 + 0.125);
                }
                Err(_) => assert_eq!(whole, 0, "{n} Byte"),
            }
            // completing it keeps the pictures and is needed only once
            if whole > 0 {
                assert_eq!(repair_raw(&p).unwrap(), whole);
                let mut r = RawReader::open(&p).unwrap();
                assert_eq!((r.frames, r.cut_off, r.open_end), (whole, false, None));
                assert!(r.read(whole - 1).unwrap().1.raw == frames[whole - 1].raw);
            }
        }
    }

    /// A changed byte anywhere is noticed; it never costs more than the picture it is in.
    #[test]
    fn packed_recording_with_a_changed_byte() {
        let dir = test_dir("pack_bit");
        let p = dir.join("a.tcraw");
        let frames: Vec<ThermalFrame> = (0..4).map(|i| frame(18000 + i * 100)).collect();
        write_packed(&p, &frames, true);
        let good = std::fs::read(&p).unwrap();
        let starts: Vec<u64> = RawReader::open(&p).unwrap().index.unwrap().iter().map(|e| e.0).collect();
        let end = good.len() - 4 * 16 - INDEX_TAIL;
        for at in 0..good.len() {
            let mut b = good.clone();
            b[at] ^= 0x10;
            std::fs::write(&p, &b).unwrap();
            let Ok(mut r) = RawReader::open(&p) else {
                assert!(at < 16, "Byte {at}");
                continue;
            };
            if at < 16 {
                continue; // another size: no picture fits, or it is not this format
            }
            assert_eq!(r.frames, 4, "Byte {at}");
            for (i, f) in frames.iter().enumerate() {
                let hit = at < end && at >= starts[i] as usize && starts.get(i + 1).is_none_or(|n| at < *n as usize);
                match r.read(i) {
                    Ok((_, g)) => assert!(!hit && g.raw == f.raw, "Byte {at}, Bild {i}"),
                    Err(e) => assert!(hit && e.contains(&format!("Bild {}", i + 1)), "Byte {at}, Bild {i}: {e}"),
                }
            }
            // the same without the list: readable up to the damage
            if (24..end).contains(&at) {
                std::fs::write(&p, &b[..end]).unwrap();
                let hit = starts.iter().filter(|s| **s <= at as u64).count() - 1;
                match RawReader::open(&p) {
                    Ok(mut r) => {
                        assert!(r.frames >= hit.max(1));
                        assert!((0..hit).all(|i| r.read(i).unwrap().1.raw == frames[i].raw));
                        assert!(r.frames == 4 || r.cut_off);
                    }
                    Err(_) => assert_eq!(hit, 0),
                }
            }
        }
    }

    #[test]
    fn packed_recording_survives_a_crash() {
        let dir = test_dir("pack_crash");
        let p = dir.join("a.tcraw");
        let frames = scene(5);
        write_packed(&p, &frames, false);
        // while it is running, and after a crash in the middle of the next picture
        assert_eq!(RawReader::open(&p).unwrap().frames, 5);
        let half = packed_picture(200.0, &frames[0]);
        OpenOptions::new().append(true).open(&p).unwrap().write_all(&half[..half.len() / 2]).unwrap();
        let mut r = RawReader::open(&p).unwrap();
        assert!(r.cut_off && r.frames == 5 && r.read(4).unwrap().1.raw == frames[4].raw);
        drop(r);
        assert_eq!(repair_raw(&p), Ok(5));
        let r = RawReader::open(&p).unwrap();
        assert!(!r.cut_off && r.open_end.is_none() && r.frames == 5);
        drop(r);
        // damage in the middle without a list: nothing behind it is thrown away
        write_packed(&p, &frames, false);
        let mut b = std::fs::read(&p).unwrap();
        b[30_000..30_100].fill(0);
        let second = RawReader::open(&p).unwrap().index.unwrap()[1].0 as usize;
        b[second..second + 8].fill(0);
        std::fs::write(&p, &b).unwrap();
        let _ = repair_raw(&p);
        assert!(std::fs::read(&p).unwrap() == b);
        // an old recording is never touched
        write_raw(&dir.join("alt.tcraw"), 3);
        let old = std::fs::read(dir.join("alt.tcraw")).unwrap();
        assert_eq!(repair_raw(&dir.join("alt.tcraw")), Ok(3));
        assert_eq!(std::fs::read(dir.join("alt.tcraw")).unwrap(), old);
    }

    #[test]
    fn plain_files_look_as_always() {
        let p = test_dir("raw_bytes").join("a.tcraw");
        let mut w = RawWriter::create(p.clone(), 4, 3, false).unwrap();
        w.push_at(1.5, &frame(18000)).unwrap();
        w.finish().unwrap();
        let mut want = b"TCRAW001\x04\0\0\0\x03\0\0\0\0\0\0\0\0\0\0\0".to_vec();
        want.extend(1.5f64.to_le_bytes());
        want.extend((0..12u16).flat_map(|i| (18000 + i).to_le_bytes()));
        assert_eq!(std::fs::read(p).unwrap(), want);
    }

    #[test]
    fn series_skips_damaged_files() {
        let dir = test_dir("series");
        let paths: Vec<PathBuf> = ["1", "2", "3"].iter().map(|n| dir.join(format!("{n}.tcraw"))).collect();
        write_raw(&paths[0], 1);
        std::fs::write(&paths[1], b"kaputt").unwrap();
        write_raw(&paths[2], 2);
        let (store, skipped) = load_raw_series(&paths).unwrap();
        assert_eq!(store.frames(), 3);
        assert_eq!(skipped.len(), 1);
        assert!(skipped[0].starts_with("2.tcraw"));
        assert!(load_raw_series(&paths[1..2]).is_err());
    }

    /// A series read bit by bit shows the same pictures, times and names as one in memory.
    #[test]
    fn large_series_is_the_same_as_in_memory() {
        let dir = test_dir("series_gross");
        let paths: Vec<PathBuf> = (0..5).map(|n| dir.join(format!("{n}.tcraw"))).collect();
        for (n, count) in [3usize, 1, 7, 1, 2].into_iter().enumerate() {
            let mut w = RawWriter::create(paths[n].clone(), 4, 3, n % 2 == 0).unwrap();
            for i in 0..count {
                w.push_at(i as f64 * 40.0 + if n == 2 { 5.0 } else { 0.0 }, &frame(18000 + (n * 100 + i) as u16)).unwrap();
            }
            w.finish().unwrap();
            // the third file is older than the second: goes on right after it
            let secs = [0, 10, 5, 20, 20][n];
            let t = std::time::SystemTime::UNIX_EPOCH + Duration::from_secs(1_700_000_000 + secs);
            File::options().write(true).open(&paths[n]).unwrap().set_modified(t).unwrap();
        }
        std::fs::write(&paths[3], b"kaputt").unwrap();
        let (mut a, na) = load_raw_series(&paths).unwrap();
        let (mut b, nb) = load_series_limited(&paths, 40).unwrap();
        assert!(matches!(a, FrameStore::Memory { .. }) && matches!(b, FrameStore::Series(_)));
        assert_eq!((a.frames(), a.duration_ms(), &na), (13, b.duration_ms(), &nb));
        assert_eq!(b.frames(), 13);
        let mut times = Vec::new();
        // forwards, backwards and beyond the end
        for i in (0..15).chain((0..13).rev()) {
            let ((ta, fa), (tb, fb)) = (a.read(i).unwrap(), b.read(i).unwrap());
            assert_eq!((ta, fa.raw, a.name_of(i)), (tb, fb.raw, b.name_of(i)), "Bild {i}");
            times.push(ta);
        }
        for t in times.iter().flat_map(|t| [t - 0.5, *t, t + 0.5, t + 39.0]).chain([-1.0, 1e9]) {
            assert_eq!(a.index_at(t), b.index_at(t), "Zeit {t}");
        }
        // a file that vanishes or shrinks meanwhile is an error, not a crash
        b.read(0).unwrap();
        std::fs::remove_file(&paths[4]).unwrap();
        assert!(b.read(12).is_err());
        write_raw(&dir.join("kurz.tcraw"), 1);
        std::fs::copy(dir.join("kurz.tcraw"), &paths[2]).unwrap();
        assert!(b.read(6).err().unwrap().contains("geändert"));
        assert!(b.index_at(1e4 + 100.0) < 13);
        b.read(1).unwrap();
    }

    /// Makes a file take up space only where something is written.
    #[cfg(windows)]
    fn make_sparse(f: &File) -> bool {
        use std::os::windows::io::AsRawHandle;
        #[link(name = "kernel32")]
        extern "system" {
            fn DeviceIoControl(h: *mut std::ffi::c_void, code: u32, i: *const u8, il: u32, o: *mut u8, ol: u32, got: *mut u32, ov: *mut u8) -> i32;
        }
        const FSCTL_SET_SPARSE: u32 = 0x900C4;
        let mut got = 0;
        unsafe { DeviceIoControl(f.as_raw_handle() as _, FSCTL_SET_SPARSE, std::ptr::null(), 0, std::ptr::null_mut(), 0, &mut got, std::ptr::null_mut()) != 0 }
    }

    /// Files of 3 GB, one picture and 9 GB: far more than is ever held in memory.
    #[cfg(windows)]
    #[test]
    fn series_beyond_the_memory_limit() {
        let dir = test_dir("series_riesig");
        const SIDE: usize = 4096;
        let one = 8 + (SIDE * SIDE * 2) as u64;
        let mut paths = Vec::new();
        for (n, count) in [90u64, 1, 270].into_iter().enumerate() {
            let p = dir.join(format!("{n}.tcraw"));
            let mut f = File::create(&p).unwrap();
            if !make_sparse(&f) {
                let _ = std::fs::remove_dir_all(&dir);
                return; // the drive cannot do it, and nobody wants 12 GB of zeros
            }
            f.write_all(RAW_MAGIC).unwrap();
            f.write_all(&[(SIDE as u32).to_le_bytes(), (SIDE as u32).to_le_bytes(), [0; 4], [0; 4]].concat()).unwrap();
            f.set_len(RAW_HEADER + count * one).unwrap();
            for i in 0..count {
                f.seek(SeekFrom::Start(RAW_HEADER + i * one)).unwrap();
                f.write_all(&(i as f64 * 100.0).to_le_bytes()).unwrap();
                f.write_all(&(n as u16 * 1000 + i as u16).to_le_bytes()).unwrap();
            }
            paths.push(p);
        }
        let (mut s, skipped) = load_raw_series(&paths).unwrap();
        assert!(matches!(s, FrameStore::Series(_)) && skipped.is_empty());
        assert_eq!(s.frames(), 361);
        for (i, want) in [(0, 0), (89, 89), (90, 1000), (91, 2000), (360, 2269), (45, 45)] {
            let (t, f) = s.read(i).unwrap();
            assert_eq!(f.raw[0], want);
            assert_eq!(s.index_at(t), i);
        }
        assert_eq!(s.name_of(360), "2.tcraw [270]");
        drop(s);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn damaged_tables() {
        let p = test_dir("csv_bad").join("a.csv");
        let load = |b: &[u8]| {
            std::fs::write(&p, b).unwrap();
            load_matrix_csv(&p)
        };
        // Windows-1252 heading (°C as a single byte)
        assert_eq!(load(b"Werte in \xB0C\n1,5;2,5\n3,5;4,5\n").unwrap().2, vec![1.5, 2.5, 3.5, 4.5]);
        assert!(load(b"").is_err());
        assert!(load(b"1;2\n3\n").is_err());
        assert!(load(b"1;2\nNaN;inf\n").is_err());
        // empty cells are pixels without a value, but not a line above the table
        let (w, h, t) = load(b";;\nx;y\n;\n;1,5\n2,5;\n").unwrap();
        assert_eq!((w, h), (2, 3));
        assert_eq!(t.iter().map(|t| t.is_nan()).collect::<Vec<_>>(), [true, true, true, false, false, true]);
        assert!(load(b";\n;\n").is_err());
        let mut lut = vec![f32::NAN; 3];
        lut.extend([1.0, 2.0, 3.0]);
        assert_eq!(temps_to_raw(&[f32::NAN, 0.5, 2.4, 9.0], &lut), [0, 3, 4, 5]);
        assert!(load(&[0xFF; 100]).is_err());
    }

    /// A picture that is ready.
    pub fn shot(img: RgbImage) -> Shot {
        Shot { at: Instant::now(), bytes: img.as_raw().len(), draw: Box::new(move || img), row: Vec::new() }
    }

    fn check_avi(p: &Path, frames: u32) {
        let data = std::fs::read(p).unwrap();
        let at = |i: usize| u32::from_le_bytes(data[i..i + 4].try_into().unwrap()) as usize;
        assert_eq!(&data[0..4], b"RIFF");
        assert_eq!(at(4), data.len() - 8);
        assert_eq!(&data[220..224], b"movi");
        assert_eq!(at(48), frames as usize);
        let idx = 220 + at(216);
        assert_eq!(&data[idx..idx + 4], b"idx1");
        assert_eq!(at(idx + 4), frames as usize * 16);
        // every index entry points to a JPEG
        for i in 0..frames as usize {
            let chunk = 220 + at(idx + 8 + i * 16 + 8);
            assert_eq!(&data[chunk..chunk + 4], b"00dc");
            assert_eq!(&data[chunk + 8..chunk + 10], &[0xFF, 0xD8]);
        }
    }

    fn record_video(p: &Path, frames: u8, max_part: u64) -> Vec<PathBuf> {
        let mut v = VideoRecorder::start_with(p.to_path_buf(), 64, 48, max_part, None).unwrap();
        for i in 0..frames {
            v.push(shot(RgbImage::from_pixel(64, 48, Rgb([i * 20, 100, 200])))).unwrap();
        }
        v.end().unwrap();
        v.parts()
    }

    /// Speed and pictures (JPEG) of a finished video.
    pub fn avi_pictures(p: &Path) -> (f64, Vec<Vec<u8>>) {
        let data = std::fs::read(p).unwrap();
        let at = |i: usize| u32::from_le_bytes(data[i..i + 4].try_into().unwrap()) as usize;
        let n = at(48);
        check_avi(p, n as u32);
        let idx = 220 + at(216);
        let pictures = (0..n).map(|i| {
            let chunk = 220 + at(idx + 8 + i * 16 + 8);
            data[chunk + 8..chunk + 8 + at(chunk + 4)].to_vec()
        });
        (at(132) as f64 / at(128) as f64, pictures.collect())
    }

    fn line(i: usize) -> Vec<String> {
        vec![i.to_string()]
    }

    fn logger(p: &Path) -> (CsvLogger, CsvStyle) {
        let style = CsvStyle { german: false };
        (CsvLogger::create(p.to_path_buf(), &["n".to_string()], &style).unwrap(), style)
    }

    /// The table has the lines 0 to n - 1.
    fn check_lines(p: &Path, n: usize) {
        let text = std::fs::read_to_string(p).unwrap();
        assert_eq!(text.lines().skip(1).map(|l| l.parse().unwrap()).collect::<Vec<usize>>(), (0..n).collect::<Vec<_>>());
    }

    fn grey(v: u8) -> RgbImage {
        RgbImage::from_pixel(64, 48, Rgb([v, v, v]))
    }

    fn grey_of(jpg: &[u8]) -> u8 {
        image::load_from_memory(jpg).unwrap().to_rgb8().get_pixel(5, 5)[0]
    }

    /// Drawing takes longer than the pictures take to arrive: the memory stays limited, and
    /// where one is left out the one before stays, so that picture, line and time still agree.
    #[test]
    fn slow_drawing_leaves_pictures_out() {
        let dir = test_dir("video_langsam");
        let (p, csv) = (dir.join("a.avi"), dir.join("a.csv"));
        let mut v = VideoRecorder::start(p.clone(), 64, 48).unwrap();
        v.limit = 20_000;
        let (log, style) = logger(&csv);
        v.add_table(log, style);
        let base = Instant::now();
        // drawing stands still during the pictures 0 to 39 and 60 to 99, and keeps up in between
        let drawn = Arc::new(AtomicUsize::new(0));
        for i in 0..100u64 {
            let open = drawn.clone();
            let draw = Box::new(move || {
                while open.load(Ordering::Relaxed) <= i as usize {
                    std::thread::sleep(Duration::from_millis(1));
                }
                grey(i as u8 * 2)
            });
            if i == 40 {
                assert!((25..40).contains(&v.dropped), "{}", v.dropped);
            }
            if (40..=60).contains(&i) {
                drawn.store(60, Ordering::Relaxed);
                while v.left() > 0 {
                    std::thread::sleep(Duration::from_millis(1));
                }
            }
            v.push(Shot { at: base + Duration::from_millis(i * 100), bytes: 2000, draw, row: line(i as usize) }).unwrap();
            assert!(v.waiting.bytes.load(Ordering::Relaxed) <= 40_000);
        }
        assert!((50..80).contains(&v.dropped) && v.frames == 100, "{} {}", v.dropped, v.frames);
        let dropped = v.dropped as usize;
        drawn.store(100, Ordering::Relaxed);
        v.end().unwrap();
        assert_eq!((v.left(), v.waiting.bytes.load(Ordering::Relaxed)), (0, 0));
        let (fps, pictures) = avi_pictures(&p);
        assert_eq!((fps, pictures.len()), (10.0, 100));
        check_lines(&csv, 100);
        let values: Vec<usize> = pictures.iter().map(|j| (grey_of(j) as usize + 1) / 2).collect();
        assert!(values.iter().enumerate().all(|(i, v)| *v <= i + 1), "nie ein späteres Bild: {values:?}");
        assert!(values.is_sorted());
        assert_eq!(pictures.windows(2).filter(|p| p[0] == p[1]).count(), dropped);
    }

    /// Parts of a long video have the speed of their own pictures.
    #[test]
    fn speed_comes_from_the_times_of_the_pictures() {
        let dir = test_dir("video_tempo");
        record_video(&dir.join("eins.avi"), 5, AVI_MAX_PART);
        let five = std::fs::metadata(dir.join("eins.avi")).unwrap().len();
        let mut v = VideoRecorder::start_with(dir.join("a.avi"), 64, 48, five + 40, None).unwrap();
        let base = Instant::now();
        let mut t = 0;
        for i in 0..10u8 {
            v.push(Shot { at: base + Duration::from_millis(t), ..shot(RgbImage::from_pixel(64, 48, Rgb([i * 20, 100, 200]))) }).unwrap();
            t += if i < 5 { 100 } else { 200 };
        }
        v.end().unwrap();
        let fps: Vec<f64> = v.parts().iter().map(|p| avi_pictures(p).0).collect();
        assert_eq!(fps, [10.0, 5.0]);
    }

    fn broken_writer(p: &Path, avi: File) -> VideoWriter {
        VideoWriter {
            avi: AviWriter { out: BufWriter::with_capacity(16, avi), index: Vec::new(), pos: AVI_HEADER, max_size: 0 },
            first: p.to_path_buf(),
            current: p.to_path_buf(),
            size: (64, 48),
            max_part: AVI_MAX_PART,
            fixed_fps: None,
            parts: Arc::new(Mutex::new(vec![p.to_path_buf()])),
            span: None,
            saved: Instant::now(),
            jpg: Vec::new(),
            table: None,
            table_error: Arc::default(),
        }
    }

    /// A drive that takes nothing more ends the video with a reason; a table that cannot be
    /// written does not disturb the pictures.
    #[test]
    fn write_errors_of_a_video() {
        let dir = test_dir("video_fehler");
        let p = dir.join("a.avi");
        record_video(&p, 3, AVI_MAX_PART);
        let good = std::fs::read(&p).unwrap();
        // opened for reading only: refuses every write, like a full drive
        let writer = broken_writer(&p, File::open(&p).unwrap());
        let (tx, rx) = channel();
        let mut v = VideoRecorder::start(dir.join("b.avi"), 64, 48).unwrap();
        v.tx.as_mut().unwrap().1 = tx;
        v.handle = Some(std::thread::spawn(move || writer.run(rx, &Waiting::default())));
        let mut failed = None;
        for i in 0..500 {
            if let Err(e) = v.push(shot(grey(i as u8))) {
                failed = Some(e);
                break;
            }
            std::thread::sleep(Duration::from_millis(2));
        }
        assert!(failed.unwrap().contains("die ersten 3 Bilder"));
        assert!(v.push(shot(grey(0))).is_err() && v.is_finished());
        assert_eq!(std::fs::read(&p).unwrap(), good, "was da ist, bleibt lesbar");

        let mut v = VideoRecorder::start(dir.join("c.avi"), 64, 48).unwrap();
        let log = CsvLogger { out: BufWriter::with_capacity(4, File::open(&p).unwrap()), path: p, rows: 0, started: Instant::now(), flushed: Instant::now() };
        v.add_table(log, CsvStyle { german: true });
        for i in 0..5 {
            v.push(Shot { row: vec!["lange Zeile".into()], ..shot(grey(i)) }).unwrap();
        }
        v.end().unwrap();
        assert!(v.table_error().is_some() && v.table_error().is_none(), "einmal melden");
        check_avi(&dir.join("c.avi"), 5);
    }

    /// If drawing itself fails, everything before it is kept.
    #[test]
    fn crash_while_drawing_keeps_the_rest() {
        let dir = test_dir("video_absturz");
        let (p, csv) = (dir.join("a.avi"), dir.join("a.csv"));
        let mut v = VideoRecorder::start(p.clone(), 64, 48).unwrap();
        let (log, style) = logger(&csv);
        v.add_table(log, style);
        for i in 0..3 {
            v.push(Shot { row: line(i), ..shot(grey(9)) }).unwrap();
        }
        let _ = v.push(Shot { draw: Box::new(|| panic!("Absicht")), ..shot(grey(9)) });
        assert!(v.end().unwrap_err().contains("abgestürzt"));
        check_avi(&p, 3);
        check_lines(&csv, 3);
        // the same for a picture of another size
        let mut v = VideoRecorder::start(dir.join("b.avi"), 64, 48).unwrap();
        v.push(shot(grey(1))).unwrap();
        let _ = v.push(shot(RgbImage::new(48, 64)));
        assert!(v.end().is_err());
        check_avi(&dir.join("b.avi"), 1);
    }

    #[test]
    fn avi_structure() {
        let p = test_dir("avi").join("a.avi");
        assert_eq!(record_video(&p, 10, AVI_MAX_PART), vec![p.clone()]);
        check_avi(&p, 10);
    }

    #[test]
    fn long_videos_are_split() {
        let dir = test_dir("avi_split");
        let p = dir.join("a.avi");
        record_video(&dir.join("eins.avi"), 4, AVI_MAX_PART);
        let four = std::fs::metadata(dir.join("eins.avi")).unwrap().len();
        let parts = record_video(&p, 10, four + 40);
        assert_eq!(parts, vec![p.clone(), dir.join("a_teil2.avi"), dir.join("a_teil3.avi")]);
        for (part, n) in parts.iter().zip([4, 4, 2]) {
            check_avi(part, n);
        }
    }

    #[test]
    fn cut_off_video_is_repaired() {
        let dir = test_dir("avi_repair");
        let p = dir.join("a.avi");
        record_video(&p, 6, AVI_MAX_PART);
        let whole = std::fs::read(&p).unwrap();
        let movi_end = 220 + u32::from_le_bytes(whole[216..220].try_into().unwrap()) as usize;
        // as after a crash: no index, sizes never filled in, last picture incomplete
        let mut cut = whole[..movi_end - 100].to_vec();
        for i in [4usize, 48, 216] {
            cut[i..i + 4].fill(0);
        }
        std::fs::write(&p, &cut).unwrap();
        assert_eq!(repair_avi(&p).unwrap(), 5);
        check_avi(&p, 5);
        // a finished video stays as it is
        std::fs::write(&p, &whole).unwrap();
        assert_eq!(repair_avi(&p).unwrap(), 6);
        assert_eq!(std::fs::read(&p).unwrap(), whole);
        std::fs::write(&p, b"kein Video").unwrap();
        assert!(repair_avi(&p).is_err());
    }

    #[test]
    fn checkpoint_keeps_video_usable() {
        let p = test_dir("avi_check").join("a.avi");
        let jpg = [0xFFu8, 0xD8, 1, 2, 3];
        let mut a = AviWriter::create(&p, 64, 48).unwrap();
        a.push_jpeg(&jpg).unwrap();
        a.checkpoint(10.0).unwrap();
        a.push_jpeg(&jpg).unwrap();
        a.checkpoint(10.0).unwrap();
        a.abandon();
        let d = std::fs::read(&p).unwrap();
        assert_eq!(u32::from_le_bytes(d[48..52].try_into().unwrap()), 2);
        assert_eq!(u32::from_le_bytes(d[4..8].try_into().unwrap()) as usize, d.len() - 8);
        assert_eq!(u32::from_le_bytes(d[132..136].try_into().unwrap()), 10_000);
        assert_eq!(repair_avi(&p).unwrap(), 2);
        check_avi(&p, 2);
    }

    #[test]
    fn whole_files_or_nothing() {
        let dir = test_dir("whole");
        let p = dir.join("a.txt");
        write_whole(&p, b"alt").unwrap();
        write_whole(&p, b"neu").unwrap();
        assert_eq!(std::fs::read(&p).unwrap(), b"neu");
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1);
        assert!(write_whole(&dir.join("fehlt").join("a.txt"), b"x").is_err());
    }

    #[cfg(windows)]
    #[test]
    fn free_space_is_known() {
        let dir = std::env::temp_dir();
        assert!(free_space(&dir).unwrap() > 0);
        assert!(free_space(&dir.join("gibt es").join("noch nicht")).is_some());
    }
}

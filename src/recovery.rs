//! Recordings that were still running when the program ended without closing them (crash,
//! power cut): a small note next to the settings names them, the next start completes them.

use crate::lang::{self, tr, trf};
use crate::record::{repair_avi, write_whole, RawReader};
use std::fs::{File, OpenOptions};
use std::path::{Path, PathBuf};

const PREFIX: &str = "aufnahme_";

/// The note of this program instance. It exists only while something is being recorded.
pub struct Marker {
    path: PathBuf,
    listed: Vec<PathBuf>,
    /// Open without sharing: tells a second program window that this recording is alive.
    lock: Option<File>,
}

impl Marker {
    pub fn new(dir: &Path) -> Self {
        let name = format!("{PREFIX}{}_{}.txt", std::process::id(), chrono::Local::now().timestamp_millis());
        Self { path: dir.join(name), listed: Vec::new(), lock: None }
    }

    /// Brings the note in line with the files being recorded now.
    pub fn update(&mut self, files: Vec<PathBuf>) {
        if files == self.listed {
            return;
        }
        self.lock = None;
        if files.is_empty() {
            let _ = std::fs::remove_file(&self.path);
        } else {
            let text: String = files.iter().map(|f| format!("{}\n", f.display())).collect();
            if write_whole(&self.path, text.as_bytes()).is_ok() {
                self.lock = open_alone(&self.path);
            }
        }
        self.listed = files;
    }
}

/// Opens a file only if no other program has it open.
fn open_alone(p: &Path) -> Option<File> {
    let mut o = OpenOptions::new();
    o.read(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        o.share_mode(0);
    }
    o.open(p).ok()
}

/// Completes recordings left behind by a crash; returns a message for each of them.
pub fn recover(dir: &Path) -> Vec<String> {
    let Ok(rd) = std::fs::read_dir(dir) else { return Vec::new() };
    let mut out = Vec::new();
    for note in rd.flatten().map(|e| e.path()) {
        let name = note.file_name().unwrap_or_default().to_string_lossy().to_string();
        if !name.starts_with(PREFIX) || !name.ends_with(".txt") {
            continue;
        }
        // in use: another program window is recording right now
        let Some(lock) = open_alone(&note) else { continue };
        let files = std::io::read_to_string(&lock).unwrap_or_default();
        out.extend(files.lines().map(Path::new).filter(|p| p.is_file()).map(complete));
        drop(lock);
        let _ = std::fs::remove_file(&note);
    }
    out
}

fn complete(p: &Path) -> String {
    let ext = p.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    let result = match ext.as_str() {
        "avi" => repair_avi(p).map(|n| lang::pictures(n)),
        "tcraw" => RawReader::open(p).map(|r| lang::pictures(r.frames)),
        _ => Ok(tr("Werte bis zum Abbruch").into()),
    };
    match result {
        Ok(what) => trf!("Nach unerwartetem Programmende gerettet ({what}): {path}", what = what, path = p.display()),
        Err(e) => trf!("Aufnahme nach unerwartetem Programmende nicht lesbar ({e}): {path}", e = e, path = p.display()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::record::VideoRecorder;
    use image::{Rgb, RgbImage};

    #[test]
    fn interrupted_recordings_are_completed_once() {
        let dir = std::env::temp_dir().join(format!("wbs_test_recovery_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let avi = dir.join("video ä.avi");
        let mut v = VideoRecorder::start(avi.clone(), 64, 48).unwrap();
        for _ in 0..5 {
            v.push(crate::record::tests::shot(RgbImage::from_pixel(64, 48, Rgb([1, 2, 3])))).unwrap();
        }
        v.end().unwrap();
        // cut the end off, as if the program had stopped in the middle
        let len = std::fs::metadata(&avi).unwrap().len();
        OpenOptions::new().write(true).open(&avi).unwrap().set_len(len - 50).unwrap();
        let csv = dir.join("a.csv");
        std::fs::write(&csv, "Zeit;P1\n").unwrap();

        let mut m = Marker::new(&dir);
        m.update(vec![avi.clone(), csv.clone(), dir.join("geloescht.tcraw")]);
        assert!(m.path.exists());
        // while the recording program runs, others keep their hands off
        #[cfg(windows)]
        assert!(recover(&dir).is_empty());
        m.lock = None; // the program is gone, the note stays
        let msgs = recover(&dir);
        assert_eq!(msgs.len(), 2, "{msgs:?}");
        assert!(msgs[0].contains("gerettet (5 Bilder)"), "{msgs:?}");
        assert!(!m.path.exists());
        assert!(recover(&dir).is_empty());
        let data = std::fs::read(&avi).unwrap();
        assert_eq!(u32::from_le_bytes(data[4..8].try_into().unwrap()) as usize, data.len() - 8);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn normal_end_leaves_no_note() {
        let dir = std::env::temp_dir().join(format!("wbs_test_marker_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut m = Marker::new(&dir);
        m.update(vec![dir.join("a.avi")]);
        m.update(Vec::new());
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 0);
        let _ = std::fs::remove_dir_all(dir);
    }
}

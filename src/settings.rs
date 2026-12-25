//! The settings file: readable text, one `name = value` per line, kept on this PC only.
//! Missing or damaged lines fall back to what the program already has.

use std::path::{Path, PathBuf};

const HEADER: &str = "# Wärmebild-Studio – Einstellungen (Format 1)";

/// `%APPDATA%\Waermebild-Studio`
pub fn data_dir() -> Option<PathBuf> {
    std::env::var_os("APPDATA").map(|d| PathBuf::from(d).join("Waermebild-Studio"))
}

/// Collects lines for the file.
pub struct Lines(String);

impl Lines {
    pub fn new() -> Self {
        Self(format!("{HEADER}\n"))
    }

    pub fn put(&mut self, key: &str, value: impl std::fmt::Display) {
        let v = value.to_string().replace(['\r', '\n'], " ");
        self.0.push_str(&format!("{key} = {v}\n"));
    }

    pub fn text(self) -> String {
        self.0
    }
}

/// Values read from the file, plus the names of lines that could not be used.
pub struct Values {
    lines: Vec<(String, String)>,
    pub bad: Vec<String>,
}

impl Values {
    /// `None` if this is not a settings file at all.
    pub fn parse(text: &str) -> Option<Self> {
        let text = text.trim_start_matches('\u{feff}');
        if text.lines().next().map(str::trim) != Some(HEADER) {
            return None;
        }
        let mut v = Self { lines: Vec::new(), bad: Vec::new() };
        for l in text.lines().skip(1).map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')) {
            match l.split_once('=') {
                Some((k, val)) => v.lines.push((k.trim().to_string(), val.trim().to_string())),
                None => v.bad.push(l.chars().take(30).collect()),
            }
        }
        Some(v)
    }

    pub fn text(&self, key: &str) -> Option<&str> {
        self.lines.iter().find(|(k, _)| k == key).map(|(_, v)| v.as_str())
    }

    pub fn all(&self, key: &str) -> Vec<String> {
        self.lines.iter().filter(|(k, _)| k == key).map(|(_, v)| v.clone()).collect()
    }

    /// Takes the value over if the line exists and `read` accepts it.
    pub fn read<T>(&mut self, key: &str, target: &mut T, read: impl Fn(&str) -> Option<T>) {
        let Some(v) = self.text(key) else { return };
        match read(v) {
            Some(x) => *target = x,
            None => self.bad.push(key.to_string()),
        }
    }

    pub fn flag(&mut self, key: &str, target: &mut bool) {
        self.read(key, target, flag);
    }

    /// A number inside `lo..=hi`.
    pub fn num<T: std::str::FromStr + PartialOrd + Copy>(&mut self, key: &str, target: &mut T, lo: T, hi: T) {
        self.read(key, target, |v| v.parse::<T>().ok().filter(|x| *x >= lo && *x <= hi));
    }

    /// A number that has to be one of `allowed`.
    pub fn one_of<T: std::str::FromStr + PartialEq + Copy>(&mut self, key: &str, target: &mut T, allowed: &[T]) {
        self.read(key, target, |v| v.parse::<T>().ok().filter(|x| allowed.contains(x)));
    }
}

pub fn flag(v: &str) -> Option<bool> {
    match v {
        "ja" => Some(true),
        "nein" => Some(false),
        _ => None,
    }
}

pub fn yes_no(v: bool) -> &'static str {
    if v {
        "ja"
    } else {
        "nein"
    }
}

/// What the start found in the settings file.
pub enum Loaded {
    /// first start
    Missing,
    Values(Values),
    /// not readable; the file was put aside under this name
    Damaged(PathBuf),
}

pub fn load(path: &Path) -> Loaded {
    let Ok(bytes) = std::fs::read(path) else { return Loaded::Missing };
    if let Some(v) = Values::parse(&String::from_utf8_lossy(&bytes)) {
        return Loaded::Values(v);
    }
    let aside = path.with_file_name("einstellungen_defekt.txt");
    let _ = std::fs::rename(path, &aside);
    Loaded::Damaged(aside)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_what_it_wrote_and_survives_nonsense() {
        let mut l = Lines::new();
        l.put("a", 1.5f32);
        l.put("ordner", "D:\\Bilder = neu\nx");
        let mut text = l.text();
        text.push_str("b = NaN\nc = 99\nkaputt\n\n");
        let mut v = Values::parse(&text).unwrap();
        let (mut a, mut b, mut c) = (0.0f32, 7.0f32, 3u8);
        v.num("a", &mut a, 0.0, 2.0);
        v.num("b", &mut b, 0.0, 10.0);
        v.num("c", &mut c, 0, 10);
        assert_eq!((a, b, c), (1.5, 7.0, 3));
        assert_eq!(v.text("ordner"), Some("D:\\Bilder = neu x"));
        assert_eq!(v.bad, vec!["kaputt", "b", "c"]);
        assert!(Values::parse("").is_none());
        assert!(Values::parse("\0\0\0\0").is_none());
    }

    #[test]
    fn damaged_file_is_put_aside() {
        let dir = std::env::temp_dir().join(format!("wbs_test_settings_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("einstellungen.txt");
        assert!(matches!(load(&p), Loaded::Missing));
        std::fs::write(&p, [0u8; 200]).unwrap();
        let Loaded::Damaged(aside) = load(&p) else { panic!() };
        assert!(aside.exists() && !p.exists());
        let _ = std::fs::remove_dir_all(dir);
    }
}

//! Language of everything the user reads: German or English.
//!
//! The German text in the code is the key; `tr` and `trf!` look the English version up in
//! `lang/en.rs`. Files the program reads again, tables (CSV), the CAN description and the
//! values for other programs never depend on the language.

use std::collections::HashMap;
use std::fmt::Display;
use std::sync::OnceLock;

mod en;

/// Translated template with named values: `trf!("Bild {n} von {total}", n = i, total = all)`.
macro_rules! trf {
    ($de:literal $(, $name:ident = $value:expr)* $(,)?) => {
        $crate::lang::fill($crate::lang::tr($de), &[$((stringify!($name), &$value as &dyn std::fmt::Display)),*])
    };
}
pub(crate) use trf;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Lang {
    De,
    En,
}

/// What the user chose.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum LangChoice {
    Auto,
    De,
    En,
}

impl LangChoice {
    pub const ALL: [LangChoice; 3] = [LangChoice::Auto, LangChoice::De, LangChoice::En];

    /// Name in the list. The languages are called by their own names.
    pub fn name(&self) -> &'static str {
        match self {
            LangChoice::Auto => tr("Automatisch"),
            LangChoice::De => "Deutsch",
            LangChoice::En => "English",
        }
    }

    /// Word in the settings file.
    pub fn key(&self) -> &'static str {
        match self {
            LangChoice::Auto => "auto",
            LangChoice::De => "de",
            LangChoice::En => "en",
        }
    }

    pub fn from_key(t: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|c| c.key() == t)
    }

    pub fn lang(&self) -> Lang {
        match self {
            LangChoice::Auto => system(),
            LangChoice::De => Lang::De,
            LangChoice::En => Lang::En,
        }
    }
}

/// German on a German Windows, otherwise English.
#[cfg(all(windows, not(test)))]
fn system() -> Lang {
    #[link(name = "kernel32")]
    extern "system" {
        fn GetUserDefaultUILanguage() -> u16;
    }
    // the lower ten bits name the language, the rest the country
    if unsafe { GetUserDefaultUILanguage() } & 0x3FF == 0x07 {
        Lang::De
    } else {
        Lang::En
    }
}

#[cfg(all(not(windows), not(test)))]
fn system() -> Lang {
    if std::env::var("LANG").is_ok_and(|l| l.starts_with("de")) {
        Lang::De
    } else {
        Lang::En
    }
}

/// Tests do not depend on the computer they run on.
#[cfg(test)]
fn system() -> Lang {
    Lang::De
}

// The program has one language for all threads. Tests run side by side, so there every
// thread has its own.
#[cfg(not(test))]
mod current {
    use super::Lang;
    use std::sync::atomic::{AtomicBool, Ordering};
    static ENGLISH: AtomicBool = AtomicBool::new(false);
    pub fn set(l: Lang) {
        ENGLISH.store(l == Lang::En, Ordering::Relaxed);
    }
    pub fn get() -> Lang {
        if ENGLISH.load(Ordering::Relaxed) {
            Lang::En
        } else {
            Lang::De
        }
    }
}

#[cfg(test)]
mod current {
    use super::Lang;
    use std::cell::Cell;
    thread_local!(static LANG: Cell<Lang> = const { Cell::new(Lang::De) });
    pub fn set(l: Lang) {
        LANG.set(l);
    }
    pub fn get() -> Lang {
        LANG.get()
    }
}

thread_local!(static FIXED: std::cell::Cell<Option<Lang>> = const { std::cell::Cell::new(None) });

pub fn set(l: Lang) {
    current::set(l);
}

pub fn lang() -> Lang {
    FIXED.get().unwrap_or_else(current::get)
}

/// For files and interfaces that stay the same in every language: the German texts and numbers.
pub fn neutral<T>(f: impl FnOnce() -> T) -> T {
    struct Back(Option<Lang>);
    impl Drop for Back {
        fn drop(&mut self) {
            FIXED.set(self.0);
        }
    }
    let _back = Back(FIXED.replace(Some(Lang::De)));
    f()
}

fn table() -> &'static HashMap<&'static str, &'static str> {
    static T: OnceLock<HashMap<&'static str, &'static str>> = OnceLock::new();
    T.get_or_init(|| en::TEXTS.iter().copied().collect())
}

/// The English text belonging to a German one.
pub fn english(de: &str) -> Option<&'static str> {
    table().get(de).copied()
}

/// The text in the chosen language. Where one German word has several meanings, the key says
/// which one behind a `|`: „Mittel|Stärke“.
pub fn tr(de: &'static str) -> &'static str {
    let shown = de.split('|').next().unwrap_or(de);
    match lang() {
        Lang::De => shown,
        Lang::En => english(de).unwrap_or(shown),
    }
}

/// Name of a material: the built-in ones are stored in German, own ones as they were typed.
pub fn material(name: &str) -> &str {
    let built_in = lang() == Lang::En && crate::thermal::MATERIALS.iter().any(|m| m.0 == name);
    if built_in { english(name).unwrap_or(name) } else { name }
}

/// Name of a camera. Inside the program it stays the same in every language, because a lost
/// camera is found again by its name.
pub fn camera(name: &str) -> String {
    match (lang(), name.strip_suffix(" (USB direkt)")) {
        (Lang::De, _) => name.to_string(),
        (_, Some("Wärmebildkamera")) => tr("Wärmebildkamera (USB direkt)").to_string(),
        (_, Some("USB-Kamera")) => tr("USB-Kamera (USB direkt)").to_string(),
        (_, Some(product)) => trf!("{product} (USB direkt)", product = product),
        _ => name.to_string(),
    }
}

/// Marks a text in a constant table; it is translated with `tr` where it is shown.
pub const fn txt(de: &'static str) -> &'static str {
    de
}

/// Puts values into the `{name}` places of a template. Values are taken as they are, also
/// when they contain braces themselves.
pub fn fill(template: &str, args: &[(&str, &dyn Display)]) -> String {
    let mut out = String::with_capacity(template.len() + 32);
    let mut rest = template;
    while let Some(i) = rest.find('{') {
        out.push_str(&rest[..i]);
        rest = &rest[i..];
        let arg = rest.find('}').and_then(|e| Some((e, args.iter().find(|a| a.0 == &rest[1..e])?)));
        match arg {
            Some((e, a)) => {
                out.push_str(&a.1.to_string());
                rest = &rest[e + 1..];
            }
            None => {
                out.push('{');
                rest = &rest[1..];
            }
        }
    }
    out + rest
}

/// „1 Bild“, „2 Bilder“ …
fn counted(n: impl Display, one: &'static str, many: &'static str) -> String {
    let n = n.to_string();
    fill(tr(if n == "1" { one } else { many }), &[("n", &n)])
}

pub fn pictures(n: impl Display) -> String {
    counted(n, txt("{n} Bild"), txt("{n} Bilder"))
}

pub fn photos(n: impl Display) -> String {
    counted(n, txt("{n} Foto"), txt("{n} Fotos"))
}

pub fn rows(n: impl Display) -> String {
    counted(n, txt("{n} Zeile"), txt("{n} Zeilen"))
}

pub fn viewers(n: impl Display) -> String {
    counted(n, txt("1 Zuschauer"), txt("{n} Zuschauer"))
}

pub fn tools(n: impl Display) -> String {
    counted(n, txt("{n} Messwerkzeug"), txt("{n} Messwerkzeuge"))
}

pub fn points(n: impl Display) -> String {
    counted(n, txt("{n} Messpunkt"), txt("{n} Messpunkte"))
}

/// Ending of the number in „jedes 3. Bild“.
pub fn nth_picture(n: usize) -> String {
    let nth = match (lang(), n % 10, n % 100) {
        (Lang::De, ..) => ".",
        (_, _, 11..=13) => "th",
        (_, 1, _) => "st",
        (_, 2, _) => "nd",
        (_, 3, _) => "rd",
        _ => "th",
    };
    trf!("{nth} Bild", nth = nth)
}

/// Decimal sign.
pub fn decimal(number: String) -> String {
    match lang() {
        Lang::De => number.replace('.', ","),
        Lang::En => number,
    }
}

/// Date and time; the date always takes the first ten characters.
pub fn date_time(t: chrono::DateTime<chrono::Local>) -> String {
    t.format(match lang() {
        Lang::De => "%d.%m.%Y %H:%M:%S",
        Lang::En => "%Y-%m-%d %H:%M:%S",
    })
    .to_string()
}

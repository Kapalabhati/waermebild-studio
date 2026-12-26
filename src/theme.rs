//! Colours of the interface for the light and the dark design.
//!
//! The thermal picture and everything drawn on it (values, marks, chips) looks the same in
//! both; it has its own dark boxes. Everything else takes its colours from `colors()`.

use crate::lang::tr;
use eframe::egui::{self, Color32, CornerRadius, Stroke, Vec2};
use std::cell::Cell;

/// What the user chose.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Design {
    System,
    Light,
    Dark,
}

impl Design {
    pub const ALL: [Design; 3] = [Design::System, Design::Light, Design::Dark];

    pub fn name(&self) -> &'static str {
        match self {
            Design::System => tr("System"),
            Design::Light => tr("Hell"),
            Design::Dark => tr("Dunkel"),
        }
    }

    /// Word in the settings file.
    pub fn key(&self) -> &'static str {
        match self {
            Design::System => "system",
            Design::Light => "hell",
            Design::Dark => "dunkel",
        }
    }

    pub fn from_key(t: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|d| d.key() == t)
    }

    pub fn apply(&self, ctx: &egui::Context) {
        ctx.set_theme(match self {
            Design::System => egui::ThemePreference::System,
            Design::Light => egui::ThemePreference::Light,
            Design::Dark => egui::ThemePreference::Dark,
        });
        ctx.send_viewport_cmd(egui::ViewportCommand::SetTheme(match self {
            Design::System => egui::SystemTheme::SystemDefault,
            Design::Light => egui::SystemTheme::Light,
            Design::Dark => egui::SystemTheme::Dark,
        }));
    }
}

/// Orange of the program, for areas with dark text and for marks in the picture.
pub const ACCENT: Color32 = Color32::from_rgb(255, 138, 31);
/// Recording, alarm: areas with white text.
pub const REC: Color32 = Color32::from_rgb(214, 40, 40);
/// Values of a tool in alarm, on the dark box in the picture.
pub const ALARM_TEXT: Color32 = Color32::from_rgb(255, 118, 104);
/// Hottest and coldest point in the picture and in the curves.
pub const HOT: Color32 = Color32::from_rgb(255, 84, 64);
pub const COLD: Color32 = Color32::from_rgb(70, 160, 255);

pub struct Colors {
    /// around the picture
    pub bg: Color32,
    pub panel: Color32,
    pub card: Color32,
    /// chosen measuring tool
    pub card_chosen: Color32,
    /// measuring tool in alarm
    pub card_alarm: Color32,
    /// strip with the tools
    pub strip: Color32,
    /// top and status bar
    pub bar: Color32,
    /// emphasized button
    pub button: Color32,
    pub hovered: Color32,
    pub pressed: Color32,
    /// text fields
    pub field: Color32,
    pub faint: Color32,
    /// background of chart, histogram and list of events
    pub plot: Color32,
    pub grid: Color32,
    pub border: Color32,
    pub text: Color32,
    pub strong: Color32,
    pub muted: Color32,
    pub accent: Color32,
    pub error: Color32,
    pub ok: Color32,
    pub hot: Color32,
    pub cold: Color32,
    /// strips that need attention, with white text in both designs
    pub notice: Color32,
    pub offer: Color32,
}

const fn rgb(r: u8, g: u8, b: u8) -> Color32 {
    Color32::from_rgb(r, g, b)
}

static DARK: Colors = Colors {
    bg: rgb(21, 23, 28),
    panel: rgb(28, 31, 38),
    card: rgb(36, 40, 49),
    card_chosen: rgb(44, 49, 60),
    card_alarm: rgb(80, 28, 28),
    strip: rgb(24, 26, 32),
    bar: rgb(17, 19, 24),
    button: rgb(60, 66, 80),
    hovered: rgb(52, 57, 70),
    pressed: rgb(64, 70, 86),
    field: rgb(16, 18, 22),
    faint: rgb(32, 35, 43),
    plot: rgb(18, 20, 26),
    grid: rgb(40, 44, 54),
    border: rgb(70, 74, 86),
    text: rgb(205, 208, 215),
    strong: rgb(255, 255, 255),
    muted: rgb(158, 164, 178),
    accent: ACCENT,
    error: rgb(255, 128, 118),
    ok: rgb(80, 220, 120),
    hot: rgb(255, 116, 98),
    cold: rgb(96, 172, 255),
    notice: rgb(110, 34, 30),
    offer: rgb(28, 64, 92),
};

static LIGHT: Colors = Colors {
    bg: rgb(224, 227, 233),
    panel: rgb(246, 247, 249),
    card: rgb(231, 234, 239),
    card_chosen: rgb(255, 255, 255),
    card_alarm: rgb(255, 222, 218),
    strip: rgb(238, 240, 244),
    bar: rgb(233, 235, 240),
    button: rgb(207, 212, 222),
    hovered: rgb(214, 219, 228),
    pressed: rgb(198, 204, 216),
    field: rgb(255, 255, 255),
    faint: rgb(236, 238, 243),
    plot: rgb(255, 255, 255),
    grid: rgb(224, 227, 233),
    border: rgb(168, 174, 186),
    text: rgb(45, 49, 58),
    strong: rgb(10, 12, 16),
    muted: rgb(84, 90, 104),
    accent: rgb(150, 68, 0),
    error: rgb(178, 20, 20),
    ok: rgb(14, 104, 46),
    hot: rgb(178, 32, 14),
    cold: rgb(8, 84, 176),
    notice: rgb(150, 38, 32),
    offer: rgb(30, 84, 124),
};

thread_local!(static IS_DARK: Cell<bool> = const { Cell::new(true) });

/// Colours of the design in use. Only the window thread draws, so the choice belongs to it.
pub fn colors() -> &'static Colors {
    if IS_DARK.get() {
        &DARK
    } else {
        &LIGHT
    }
}

/// Called at the start of every window refresh.
pub fn follow(ctx: &egui::Context) {
    IS_DARK.set(ctx.theme() == egui::Theme::Dark);
}

/// Brightness as perceived, 0 … 1.
fn luminance(c: Color32) -> f32 {
    let f = |v: u8| {
        let v = v as f32 / 255.0;
        if v <= 0.04045 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * f(c.r()) + 0.7152 * f(c.g()) + 0.0722 * f(c.b())
}

/// Contrast of two colours, 1 … 21.
pub fn contrast(a: Color32, b: Color32) -> f32 {
    let (a, b) = (luminance(a), luminance(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

/// Contrast needed by text.
pub const TEXT: f32 = 4.5;
/// Contrast needed by lines.
pub const LINE: f32 = 3.0;

/// Chosen buttons, dark and light.
const CHOSEN: [Color32; 2] = [rgb(112, 62, 18), rgb(255, 205, 158)];

/// Colour of a tool or curve, which are made for a dark picture: darker in the light design
/// until it stands out from the panels; as text also on a chosen button, for which the dark
/// design makes it brighter. Lines stay as they are in the dark design.
pub fn readable(c: Color32, needed: f32) -> Color32 {
    let dark = IS_DARK.get();
    let against = match (dark, needed < TEXT) {
        (true, true) => return c,
        (_, false) => CHOSEN[!dark as usize],
        (false, true) => LIGHT.card,
    };
    let end = if dark { 255.0 } else { 0.0 };
    let (mut k, mut out) = (0.0f32, c);
    while contrast(out, against) < needed && k < 0.98 {
        k += 0.02;
        let mix = |v: u8| (v as f32 + (end - v as f32) * k) as u8;
        out = rgb(mix(c.r()), mix(c.g()), mix(c.b()));
    }
    out
}

/// Sets up both designs once.
pub fn setup(ctx: &egui::Context) {
    for (theme, c, mut v) in [(egui::Theme::Dark, &DARK, egui::Visuals::dark()), (egui::Theme::Light, &LIGHT, egui::Visuals::light())] {
        v.panel_fill = c.panel;
        v.window_fill = c.panel;
        v.extreme_bg_color = c.field;
        v.faint_bg_color = c.faint;
        v.hyperlink_color = c.accent;
        v.selection.bg_fill = CHOSEN[!v.dark_mode as usize];
        v.selection.stroke = Stroke::new(1.0, if v.dark_mode { rgb(255, 222, 190) } else { rgb(94, 40, 0) });
        v.widgets.noninteractive.fg_stroke.color = c.text;
        v.widgets.inactive.fg_stroke.color = c.text;
        v.widgets.hovered.fg_stroke.color = c.strong;
        v.widgets.active.fg_stroke.color = c.strong;
        v.widgets.open.fg_stroke.color = c.text;
        v.widgets.inactive.weak_bg_fill = c.card;
        v.widgets.inactive.bg_fill = c.card;
        v.widgets.hovered.weak_bg_fill = c.hovered;
        v.widgets.active.weak_bg_fill = c.pressed;
        if v.dark_mode {
            // an empty check box would not be seen on the cards of the tools
            v.widgets.inactive.bg_fill = c.button;
        } else {
            // sliders and check boxes have to stand out from the light panels
            v.widgets.inactive.bg_fill = rgb(196, 202, 213);
            v.widgets.inactive.bg_stroke = Stroke::new(1.0, rgb(190, 196, 207));
        }
        for w in [&mut v.widgets.inactive, &mut v.widgets.hovered, &mut v.widgets.active] {
            w.corner_radius = CornerRadius::same(5);
        }
        v.window_corner_radius = CornerRadius::same(8);
        ctx.set_visuals_of(theme, v);
        ctx.style_mut_of(theme, |s| {
            s.spacing.item_spacing = Vec2::new(7.0, 6.0);
            s.spacing.button_padding = Vec2::new(9.0, 4.0);
            s.spacing.interact_size.y = 24.0;
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn texts_are_readable_in_both_designs() {
        for (name, c) in [("dunkel", &DARK), ("hell", &LIGHT)] {
            let grounds = [("bg", c.bg), ("panel", c.panel), ("card", c.card), ("chosen", c.card_chosen), ("alarm", c.card_alarm), ("strip", c.strip), ("bar", c.bar), ("field", c.field), ("faint", c.faint), ("plot", c.plot)];
            let texts = [("text", c.text), ("strong", c.strong), ("muted", c.muted), ("accent", c.accent), ("error", c.error), ("ok", c.ok), ("hot", c.hot), ("cold", c.cold)];
            for (g, ground) in grounds {
                for (t, text) in texts {
                    let k = contrast(text, ground);
                    assert!(k >= TEXT, "{name}: {t} auf {g} hat nur {k:.2}");
                }
            }
            for (b, button) in [("card", c.card), ("button", c.button), ("hovered", c.hovered), ("pressed", c.pressed)] {
                assert!(contrast(c.strong, button) >= TEXT && contrast(c.text, button) >= TEXT, "{name}: Schrift auf {b}");
            }
            for strip in [c.notice, c.offer] {
                assert!(contrast(Color32::WHITE, strip) >= TEXT, "{name}: Hinweisstreifen");
            }
        }
        assert!(contrast(Color32::BLACK, ACCENT) >= TEXT);
        assert!(contrast(Color32::WHITE, REC) >= TEXT);
    }

    #[test]
    fn selected_buttons_are_readable() {
        let ctx = egui::Context::default();
        setup(&ctx);
        for theme in [egui::Theme::Dark, egui::Theme::Light] {
            let v = ctx.style_of(theme).visuals.clone();
            let k = contrast(v.selection.stroke.color, v.selection.bg_fill);
            assert!(k >= TEXT, "{theme:?}: {k:.2}");
        }
    }

    #[test]
    fn colours_made_for_the_picture_become_readable() {
        assert!((contrast(Color32::BLACK, Color32::WHITE) - 21.0).abs() < 0.01);
        IS_DARK.set(false);
        for c in [Color32::WHITE, HOT, COLD, rgb(255, 220, 60), rgb(170, 255, 90), rgb(240, 240, 240), Color32::BLACK] {
            for need in [LINE, TEXT] {
                let r = readable(c, need);
                for ground in [LIGHT.card, LIGHT.panel, LIGHT.plot] {
                    assert!(contrast(r, ground) >= need, "{c:?} → {r:?}");
                }
            }
            assert!(contrast(readable(c, TEXT), CHOSEN[1]) >= TEXT);
        }
        IS_DARK.set(true);
        assert_eq!(readable(rgb(255, 220, 60), TEXT), rgb(255, 220, 60));
        for c in [HOT, COLD, Color32::BLACK] {
            assert_eq!(readable(c, LINE), c);
            let r = readable(c, TEXT);
            assert!(contrast(r, CHOSEN[0]) >= TEXT && contrast(r, DARK.card) >= TEXT, "{c:?} → {r:?}");
        }
    }

    #[test]
    fn design_reaches_the_window() {
        let ctx = egui::Context::default();
        setup(&ctx);
        for (d, dark) in [(Design::Light, false), (Design::Dark, true)] {
            d.apply(&ctx);
            follow(&ctx);
            assert_eq!(IS_DARK.get(), dark);
            assert_eq!(Design::from_key(d.key()), Some(d));
        }
        assert_eq!(Design::from_key("bunt"), None);
    }
}

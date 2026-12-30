//! Temperature maths: raw sensor values, emissivity correction, palettes and statistics.

use crate::calib::Calibration;
use crate::lang::{decimal, tr, txt};

use eframe::egui::Color32;

/// Sensor size of the supported cameras (thermal part of the 256x384 USB frame).
pub const SENSOR_W: usize = 256;
pub const SENSOR_H: usize = 192;

/// One thermal frame with raw 16-bit values (Kelvin * 64).
#[derive(Clone)]
pub struct ThermalFrame {
    pub w: usize,
    pub h: usize,
    pub raw: Vec<u16>,
}

impl ThermalFrame {
    pub fn get(&self, x: usize, y: usize) -> u16 {
        self.raw[y.min(self.h - 1) * self.w + x.min(self.w - 1)]
    }

    /// Rotate (in quarter turns clockwise) and mirror the frame.
    pub fn transformed(&self, quarter_turns: u8, flip_h: bool, flip_v: bool) -> ThermalFrame {
        let q = quarter_turns % 4;
        if q == 0 && !flip_h && !flip_v {
            return self.clone();
        }
        let (ow, oh) = if q % 2 == 1 { (self.h, self.w) } else { (self.w, self.h) };
        let mut out = vec![0u16; ow * oh];
        for oy in 0..oh {
            for ox in 0..ow {
                let mut x = ox;
                let mut y = oy;
                if flip_h {
                    x = ow - 1 - x;
                }
                if flip_v {
                    y = oh - 1 - y;
                }
                // map output (x,y) back to source coordinates
                let (sx, sy) = match q {
                    0 => (x, y),
                    1 => (y, self.h - 1 - x),
                    2 => (self.w - 1 - x, self.h - 1 - y),
                    _ => (self.w - 1 - y, x),
                };
                out[oy * ow + ox] = self.raw[sy * self.w + sx];
            }
        }
        ThermalFrame { w: ow, h: oh, raw: out }
    }
}

/// Quarter turns clockwise, then mirrored horizontally and vertically.
pub type Turn = (u8, bool, bool);

/// Point (centres of pixels are whole numbers) of a picture turned by `from` → the same point when
/// it is turned by `to`. `w`, `h`: size of the picture as the camera delivers it.
pub fn turn_point((mut x, mut y): (f32, f32), (w, h): (usize, usize), from: Turn, to: Turn) -> (f32, f32) {
    let (mx, my) = (w as f32 - 1.0, h as f32 - 1.0);
    let ends = |q: u8| if q % 2 == 1 { (my, mx) } else { (mx, my) };
    let mirror = |x: &mut f32, y: &mut f32, t: Turn| {
        let (ex, ey) = ends(t.0);
        if t.1 {
            *x = ex - *x;
        }
        if t.2 {
            *y = ey - *y;
        }
    };
    mirror(&mut x, &mut y, from);
    let (x, y) = match from.0 % 4 {
        0 => (x, y),
        1 => (y, my - x),
        2 => (mx - x, my - y),
        _ => (mx - y, x),
    };
    let (mut x, mut y) = match to.0 % 4 {
        0 => (x, y),
        1 => (my - y, x),
        2 => (mx - x, my - y),
        _ => (y, mx - x),
    };
    mirror(&mut x, &mut y, to);
    (x, y)
}

pub fn c_to_raw(c: f32) -> u16 {
    ((c + 273.15) * 64.0).round().clamp(0.0, 65535.0) as u16
}

/// Settings that turn the camera's apparent temperature into the object temperature.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct EmissionSettings {
    pub emissivity: f32,
    pub reflected_c: f32,
    pub ambient_c: f32,
    pub distance_m: f32,
    pub humidity: f32,
    pub offset_c: f32,
    /// comes last, after the offset
    pub cal: Calibration,
}

impl Default for EmissionSettings {
    fn default() -> Self {
        Self {
            emissivity: 0.95,
            reflected_c: 22.0,
            ambient_c: 22.0,
            distance_m: 1.0,
            humidity: 0.5,
            offset_c: 0.0,
            cal: Calibration::NONE,
        }
    }
}

impl EmissionSettings {
    /// Object temperature in °C for an apparent one in Kelvin, with everything that is set.
    #[inline]
    pub fn object_c(&self, t_app: f32) -> f32 {
        self.cal.apply(self.before_cal_c(t_app))
    }

    /// The same without the calibration: what its points call the shown temperature.
    #[inline]
    pub fn before_cal_c(&self, t_app: f32) -> f32 {
        self.correct_kelvin(t_app) - 273.15 + self.offset_c
    }

    /// Simple estimate of atmospheric transmission for the 8-14 µm band.
    pub fn transmission(&self) -> f32 {
        let alpha = 0.002 + 0.006 * self.humidity.clamp(0.0, 1.0);
        (-alpha * self.distance_m.max(0.0)).exp().clamp(0.3, 1.0)
    }

    /// Temperature in °C at which this air begins to give off water. Magnus formula over water with
    /// the constants of the WMO guide, which hold from −45 to +60 °C; `None` outside or without humidity.
    pub fn dew_point(&self) -> Option<f32> {
        const B: f32 = 17.62;
        const C: f32 = 243.12;
        if !(-45.0..=60.0).contains(&self.ambient_c) || !(0.01..=1.0).contains(&self.humidity) {
            return None;
        }
        let g = self.humidity.ln() + B * self.ambient_c / (C + self.ambient_c);
        Some(C * g / (B - g))
    }

    /// Colder than this (in K, −150 °C) no thermal camera measures; there the result only says
    /// that the settings do not fit the object.
    const COLDEST: f32 = 123.15;

    /// Correct an apparent (black body) temperature in Kelvin. NaN when less radiation arrives than
    /// the reflection and the air alone would give: then no temperature of the object fits.
    pub fn correct_kelvin(&self, t_app: f32) -> f32 {
        let t = self.corrected(t_app);
        if t >= Self::COLDEST { t } else { f32::NAN }
    }

    fn corrected(&self, t_app: f32) -> f32 {
        let e = self.emissivity.clamp(0.01, 1.0);
        let tau = self.transmission();
        if (e - 1.0).abs() < 1e-4 && (tau - 1.0).abs() < 1e-4 {
            return t_app;
        }
        let tr = self.reflected_c + 273.15;
        let ta = self.ambient_c + 273.15;
        let w = t_app.powi(4);
        let wr = tr.powi(4);
        let wa = ta.powi(4);
        let wobj = (w - (1.0 - e) * tau * wr - (1.0 - tau) * wa) / (e * tau);
        wobj.max(0.0).powf(0.25)
    }

    /// The emissivity with which an apparent temperature (black body, in Kelvin) becomes the known
    /// true temperature. The emissivity set at the moment does not matter.
    pub fn solve_emissivity(&self, t_app: f32, true_c: f32) -> Result<KnownEps, EpsError> {
        let p4 = |k: f64| k.max(0.0).powi(4);
        let tau = self.transmission() as f64;
        let (wr, wa) = (p4(self.reflected_c as f64 + 273.15), p4(self.ambient_c as f64 + 273.15));
        // radiation of the surface, without the air in between
        let surface = (p4(t_app as f64) - (1.0 - tau) * wa) / tau;
        let object = (self.cal.invert(true_c) - self.offset_c) as f64 + 273.15;
        let solve = |k: f64| (surface - wr) / (p4(k) - wr);
        // the same if the camera were wrong by one kelvin
        let camera = ((p4(t_app as f64 + 1.0) - p4(t_app as f64)) / tau / (p4(object) - wr)).abs();
        let e = solve(object);
        if !e.is_finite() {
            return Err(EpsError::TooClose);
        }
        // what one kelvin of error changes, in the known temperature or in the one seen
        let kelvin = ((solve(object + 1.0) - e).abs()).max((solve(object - 1.0) - e).abs()).max(camera);
        let contrast = (object - self.reflected_c as f64 - 273.15).abs();
        if contrast < Self::MIN_CONTRAST || !kelvin.is_finite() {
            return Err(EpsError::TooClose);
        }
        // a little above 1 is measuring error
        if e > 1.0 + kelvin.clamp(0.02, 0.1) {
            return Err(EpsError::AboveOne);
        }
        if e < 0.01 || e < kelvin / 2.0 {
            return Err(EpsError::NothingOwn);
        }
        let eps = e.min(1.0) as f32;
        Ok(KnownEps { eps, per_kelvin: kelvin as f32, rough: kelvin / e > 0.06 })
    }

    /// Below this distance (in K) between object and reflected temperature ε is a guess.
    const MIN_CONTRAST: f64 = 4.0;
}

/// Emissivity found with a known temperature.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct KnownEps {
    pub eps: f32,
    /// how much ε changes when one of the two temperatures is wrong by 1 K
    pub per_kelvin: f32,
    /// one kelvin already matters a lot
    pub rough: bool,
}

/// Why no emissivity can be found.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum EpsError {
    /// object about as warm as what it reflects: ε has no effect on the reading
    TooClose,
    /// more radiation than a perfect radiator of this temperature has
    AboveOne,
    /// nothing but reflection, or the reading lies on the other side of the reflected temperature
    NothingOwn,
}

/// Lookup table raw value -> object temperature in °C; NaN = no temperature fits.
pub struct TempLut {
    pub table: Vec<f32>,
    pub settings: EmissionSettings,
}

impl TempLut {
    pub fn build(s: &EmissionSettings) -> Self {
        let mut table = Vec::with_capacity(65536);
        for r in 0..65536u32 {
            let k = r as f32 / 64.0;
            table.push(s.object_c(k));
        }
        Self { table, settings: *s }
    }

    #[inline]
    pub fn c(&self, raw: u16) -> f32 {
        self.table[raw as usize]
    }
}

/// Tables for tools with their own emissivity, so they are not rebuilt for every picture.
#[derive(Default)]
pub struct LutCache(Vec<TempLut>);

impl LutCache {
    const MAX: usize = 24;

    pub fn get(&mut self, s: &EmissionSettings) -> &TempLut {
        let i = self.0.iter().position(|l| l.settings == *s).unwrap_or_else(|| {
            if self.0.len() >= Self::MAX {
                self.0.remove(0);
            }
            self.0.push(TempLut::build(s));
            self.0.len() - 1
        });
        &self.0[i]
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum TempUnit {
    Celsius,
    Fahrenheit,
    Kelvin,
}

impl TempUnit {
    pub fn label(&self) -> &'static str {
        match self {
            TempUnit::Celsius => "°C",
            TempUnit::Fahrenheit => "°F",
            TempUnit::Kelvin => "K",
        }
    }
    pub fn from_c(&self, c: f32) -> f32 {
        match self {
            TempUnit::Celsius => c,
            TempUnit::Fahrenheit => c * 9.0 / 5.0 + 32.0,
            TempUnit::Kelvin => c + 273.15,
        }
    }
    pub fn to_c(&self, v: f32) -> f32 {
        match self {
            TempUnit::Celsius => v,
            TempUnit::Fahrenheit => (v - 32.0) * 5.0 / 9.0,
            TempUnit::Kelvin => v - 273.15,
        }
    }
    /// A temperature difference (in K) has no zero point to shift.
    pub fn from_diff(&self, k: f32) -> f32 {
        if *self == TempUnit::Fahrenheit {
            k * 9.0 / 5.0
        } else {
            k
        }
    }
    pub fn diff_to_c(&self, v: f32) -> f32 {
        if *self == TempUnit::Fahrenheit {
            v * 5.0 / 9.0
        } else {
            v
        }
    }
    pub fn diff_label(&self) -> &'static str {
        if *self == TempUnit::Fahrenheit {
            "°F"
        } else {
            "K"
        }
    }
}

/// German number formatting with a decimal comma.
pub fn fmt_num(v: f32, decimals: usize) -> String {
    if !v.is_finite() {
        return "–".into();
    }
    decimal(format!("{:.*}", decimals, v))
}

pub fn fmt_t(c: f32, unit: TempUnit) -> String {
    if !c.is_finite() {
        return "–".into();
    }
    format!("{} {}", fmt_num(unit.from_c(c), 1), unit.label())
}

/// A temperature difference with its sign, e.g. "+2,1 K".
pub fn fmt_diff(k: f32, unit: TempUnit) -> String {
    let v = unit.from_diff(k);
    if !v.is_finite() {
        return "–".into();
    }
    let v = (v * 10.0).round() / 10.0;
    let sign = if v > 0.0 { "+" } else { "" };
    format!("{sign}{} {}", fmt_num(if v == 0.0 { 0.0 } else { v }, 1), unit.diff_label())
}

// ---------------------------------------------------------------- palettes

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Palette {
    Iron,
    Rainbow,
    WhiteHot,
    BlackHot,
    Lava,
    Arctic,
    HighContrast,
    Medical,
}

impl Palette {
    pub const ALL: [Palette; 8] = [
        Palette::Iron,
        Palette::Rainbow,
        Palette::WhiteHot,
        Palette::BlackHot,
        Palette::Lava,
        Palette::Arctic,
        Palette::HighContrast,
        Palette::Medical,
    ];

    pub fn name(&self) -> &'static str {
        match self {
            Palette::Iron => tr("Eisen"),
            Palette::Rainbow => tr("Regenbogen"),
            Palette::WhiteHot => tr("Weiß = heiß"),
            Palette::BlackHot => tr("Schwarz = heiß"),
            Palette::Lava => tr("Lava"),
            Palette::Arctic => tr("Arktis"),
            Palette::HighContrast => tr("Hoher Kontrast"),
            Palette::Medical => tr("Medizin"),
        }
    }

    fn stops(&self) -> &'static [(f32, [u8; 3])] {
        match self {
            Palette::Iron => &[
                (0.00, [0, 0, 0]),
                (0.12, [28, 4, 92]),
                (0.30, [112, 8, 150]),
                (0.47, [196, 30, 98]),
                (0.62, [234, 88, 22]),
                (0.79, [250, 168, 0]),
                (0.92, [255, 230, 84]),
                (1.00, [255, 255, 238]),
            ],
            Palette::Rainbow => &[
                (0.00, [8, 0, 120]),
                (0.15, [0, 30, 255]),
                (0.33, [0, 200, 255]),
                (0.50, [0, 220, 80]),
                (0.66, [235, 235, 0]),
                (0.83, [255, 120, 0]),
                (0.95, [255, 0, 0]),
                (1.00, [255, 200, 200]),
            ],
            Palette::WhiteHot => &[(0.0, [0, 0, 0]), (1.0, [255, 255, 255])],
            Palette::BlackHot => &[(0.0, [255, 255, 255]), (1.0, [0, 0, 0])],
            Palette::Lava => &[
                (0.00, [0, 0, 0]),
                (0.25, [70, 6, 6]),
                (0.50, [180, 20, 0]),
                (0.72, [245, 100, 0]),
                (0.88, [255, 200, 40]),
                (1.00, [255, 255, 220]),
            ],
            Palette::Arctic => &[
                (0.00, [6, 10, 60]),
                (0.35, [24, 80, 190]),
                (0.62, [110, 190, 240]),
                (0.78, [235, 235, 245]),
                (0.90, [250, 190, 70]),
                (1.00, [255, 120, 0]),
            ],
            Palette::HighContrast => &[
                (0.00, [0, 0, 0]),
                (0.14, [0, 0, 255]),
                (0.28, [0, 255, 255]),
                (0.42, [0, 255, 0]),
                (0.56, [255, 255, 0]),
                (0.70, [255, 0, 0]),
                (0.84, [255, 0, 255]),
                (1.00, [255, 255, 255]),
            ],
            Palette::Medical => &[
                (0.00, [10, 20, 80]),
                (0.30, [20, 110, 200]),
                (0.50, [30, 190, 90]),
                (0.70, [240, 230, 30]),
                (0.85, [240, 110, 20]),
                (1.00, [210, 0, 0]),
            ],
        }
    }

    pub fn lut(&self) -> Vec<Color32> {
        let stops = self.stops();
        (0..256)
            .map(|i| {
                let t = i as f32 / 255.0;
                let mut k = 0;
                while k + 1 < stops.len() - 1 && t > stops[k + 1].0 {
                    k += 1;
                }
                let (t0, c0) = stops[k];
                let (t1, c1) = stops[(k + 1).min(stops.len() - 1)];
                let f = if t1 > t0 { ((t - t0) / (t1 - t0)).clamp(0.0, 1.0) } else { 0.0 };
                let mix = |a: u8, b: u8| (a as f32 + (b as f32 - a as f32) * f).round() as u8;
                Color32::from_rgb(mix(c0[0], c1[0]), mix(c0[1], c1[1]), mix(c0[2], c1[2]))
            })
            .collect()
    }
}

// ---------------------------------------------------------------- statistics

#[derive(Clone, Copy, Default, Debug)]
pub struct FrameStats {
    pub min: f32,
    pub max: f32,
    pub mean: f32,
    pub center: f32,
    /// pixels without a value; they count nowhere else
    pub none: usize,
    pub min_pos: (usize, usize),
    pub max_pos: (usize, usize),
}

pub fn frame_stats(temps: &[f32], w: usize, h: usize) -> FrameStats {
    let mut s = FrameStats { min: f32::MAX, max: f32::MIN, ..Default::default() };
    let mut sum = 0.0f64;
    for (i, &t) in temps.iter().enumerate() {
        if t.is_nan() {
            s.none += 1;
            continue;
        }
        sum += t as f64;
        if t < s.min {
            s.min = t;
            s.min_pos = (i % w, i / w);
        }
        if t > s.max {
            s.max = t;
            s.max_pos = (i % w, i / w);
        }
    }
    s.mean = (sum / temps.len().saturating_sub(s.none).max(1) as f64) as f32;
    if s.none > 0 && s.none == temps.len() {
        (s.min, s.max, s.mean) = (f32::NAN, f32::NAN, f32::NAN);
    }
    s.center = spot_value(temps, w, h, w / 2, h / 2);
    s
}

/// 3x3 mean around a pixel, of those with a value.
pub fn spot_value(temps: &[f32], w: usize, h: usize, x: usize, y: usize) -> f32 {
    let mut sum = 0.0;
    let mut n = 0.0;
    for dy in -1i32..=1 {
        for dx in -1i32..=1 {
            let xx = x as i32 + dx;
            let yy = y as i32 + dy;
            if xx >= 0 && yy >= 0 && (xx as usize) < w && (yy as usize) < h {
                let t = temps[yy as usize * w + xx as usize];
                if !t.is_nan() {
                    sum += t;
                    n += 1.0;
                }
            }
        }
    }
    if n > 0.0 {
        sum / n
    } else {
        f32::NAN
    }
}

#[derive(Clone, Copy, Debug)]
pub struct RegionStats {
    pub min: f32,
    pub max: f32,
    pub mean: f32,
    pub median: f32,
    pub std: f32,
    pub count: usize,
}

/// `None` when no pixel has a value.
pub fn region_stats(values: &mut Vec<f32>) -> Option<RegionStats> {
    values.retain(|v| !v.is_nan());
    if values.is_empty() {
        return None;
    }
    let n = values.len();
    let mean = values.iter().map(|v| *v as f64).sum::<f64>() / n as f64;
    let var = values.iter().map(|v| (*v as f64 - mean).powi(2)).sum::<f64>() / n as f64;
    values.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    Some(RegionStats {
        min: values[0],
        max: values[n - 1],
        mean: mean as f32,
        median: values[n / 2],
        std: var.sqrt() as f32,
        count: n,
    })
}

/// Pixels along a line (Bresenham-style sampling).
pub fn line_pixels(x0: f32, y0: f32, x1: f32, y1: f32, w: usize, h: usize) -> Vec<(usize, usize)> {
    let len = ((x1 - x0).powi(2) + (y1 - y0).powi(2)).sqrt().max(1.0);
    let n = len.ceil() as usize + 1;
    (0..n)
        .map(|i| {
            let f = i as f32 / (n - 1).max(1) as f32;
            let x = (x0 + (x1 - x0) * f).round().clamp(0.0, (w - 1) as f32) as usize;
            let y = (y0 + (y1 - y0) * f).round().clamp(0.0, (h - 1) as f32) as usize;
            (x, y)
        })
        .collect()
}

/// Material presets for the emissivity setting.
pub const MATERIALS: &[(&str, f32)] = &[
    (txt("Menschliche Haut"), 0.98),
    (txt("Wasser"), 0.96),
    (txt("Lack, matt schwarz"), 0.97),
    (txt("Lack, hell"), 0.90),
    (txt("Holz"), 0.90),
    (txt("Beton"), 0.92),
    (txt("Ziegel"), 0.93),
    (txt("Putz"), 0.91),
    (txt("Papier"), 0.93),
    (txt("Kunststoff"), 0.91),
    (txt("Gummi"), 0.95),
    (txt("Glas"), 0.92),
    (txt("Keramik / Fliese"), 0.92),
    (txt("Textil"), 0.90),
    (txt("Erde / Boden"), 0.93),
    (txt("Isolierband"), 0.95),
    (txt("Kreide"), 0.95),
    (txt("Kreidespray"), 0.95),
    (txt("Stahl, oxidiert"), 0.79),
    (txt("Gusseisen, oxidiert"), 0.64),
    (txt("Kupfer, oxidiert"), 0.65),
    (txt("Aluminium, eloxiert"), 0.77),
    (txt("Aluminium, oxidiert"), 0.30),
    (txt("Edelstahl"), 0.16),
    (txt("Aluminium, poliert"), 0.05),
];

/// Colours for `lo`–`hi` handed out by how often the temperatures occur in the picture: many
/// colours where there are many pixels, few in between. No step gets more than `MOST` times its
/// usual share, so that noise on an even surface does not become a pattern.
pub fn spread_colors(lut: &[Color32], temps: &[f32], lo: f32, hi: f32) -> Vec<Color32> {
    const MOST: f32 = 6.0;
    let n = lut.len();
    let scale = (n - 1) as f32 / (hi - lo).max(0.01);
    let mut hist = vec![0u32; n];
    for t in temps.iter().filter(|t| **t >= lo && **t <= hi) {
        hist[((t - lo) * scale) as usize] += 1;
    }
    let sum = hist.iter().sum::<u32>() as f32;
    if sum == 0.0 {
        return lut.to_vec();
    }
    // share of each step, 1 = as without spreading; what is cut off goes to all of them
    let share: Vec<f32> = hist.iter().map(|c| (*c as f32 / sum * n as f32).min(MOST)).collect();
    let rest = 1.0 - share.iter().sum::<f32>() / n as f32;
    let total = n as f32 - (share[0] + share[n - 1]) / 2.0 - rest;
    let mut at = 0.0;
    (0..n)
        .map(|i| {
            if i > 0 {
                at += (share[i - 1] + share[i]) / 2.0 + rest;
            }
            lut[((at / total * (n - 1) as f32).round() as usize).min(n - 1)]
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colors_by_frequency() {
        let gray: Vec<Color32> = (0..=255).map(|i| Color32::from_gray(i)).collect();
        let level = |l: &[Color32], t: f32, lo: f32, hi: f32| l[((t - lo) * 255.0 / (hi - lo)) as usize].r() as i32;
        // a room from 20 to 24 °C and a small very hot spot
        let mut t: Vec<f32> = (0..10_000).map(|i| 20.0 + i as f32 / 2500.0).collect();
        t.extend([300.0; 50]);
        let l = spread_colors(&gray, &t, 20.0, 300.0);
        let (before, after) = (level(&gray, 24.0, 20.0, 300.0) - level(&gray, 20.0, 20.0, 300.0), level(&l, 24.0, 20.0, 300.0) - level(&l, 20.0, 20.0, 300.0));
        assert!(before <= 4 && after >= 3 * before, "{before} {after}");
        // hotter never becomes a lower colour, and both ends stay
        assert!(l.windows(2).all(|w| w[0].r() <= w[1].r()));
        assert_eq!((l[0], l[255]), (gray[0], gray[255]));
        // evenly spread temperatures: nearly as before
        let even: Vec<f32> = (0..51_200).map(|i| i as f32 / 512.0).collect();
        assert!(spread_colors(&gray, &even, 0.0, 100.0).iter().zip(&gray).all(|(a, b)| a.r().abs_diff(b.r()) <= 2));
        // one single temperature, nothing in the range, no numbers
        let one = spread_colors(&gray, &[50.0; 99], 0.0, 100.0);
        assert!(one.iter().zip(&gray).all(|(a, b)| a.r().abs_diff(b.r()) <= 8), "{one:?}");
        for t in [vec![], vec![-5.0, 200.0], vec![f32::NAN; 9]] {
            assert_eq!(spread_colors(&gray, &t, 0.0, 100.0), gray);
        }
        assert_eq!(spread_colors(&gray, &[50.0; 9], 50.0, 50.0).len(), 256);
    }

    fn settings(emissivity: f32, reflected_c: f32, ambient_c: f32, distance_m: f32, humidity: f32) -> EmissionSettings {
        EmissionSettings { emissivity, reflected_c, ambient_c, distance_m, humidity, ..Default::default() }
    }

    /// What a camera sees of an object (radiation model written down independently, in f64):
    /// own radiation and reflection, both damped by the air, plus the air's own radiation.
    fn apparent_k(obj_c: f32, s: &EmissionSettings) -> f32 {
        let p4 = |c: f32| (c as f64 + 273.15).powi(4);
        let (e, tau) = (s.emissivity as f64, s.transmission() as f64);
        let w = tau * (e * p4(obj_c) + (1.0 - e) * p4(s.reflected_c)) + (1.0 - tau) * p4(s.ambient_c);
        w.powf(0.25) as f32
    }

    #[test]
    fn correction_inverts_the_radiation_model() {
        for e in [1.0, 0.95, 0.8, 0.5, 0.3] {
            for (refl, air, dist, hum) in [(22.0, 22.0, 1.0, 0.5), (60.0, 5.0, 10.0, 0.9), (-10.0, 30.0, 0.0, 0.0)] {
                let s = settings(e, refl, air, dist, hum);
                for obj in [-20.0f32, 0.0, 36.6, 100.0, 400.0] {
                    let back = s.correct_kelvin(apparent_k(obj, &s)) - 273.15;
                    assert!((back - obj).abs() < 0.05, "ε {e}, reflektiert {refl}: {obj} °C wurde {back} °C");
                }
            }
        }
    }

    #[test]
    fn known_values() {
        // ε 0,5 at reflected 20 °C without air: T⁴ = 2·373,15⁴ − 293,15⁴ → 147,8 °C
        let s = settings(0.5, 20.0, 20.0, 0.0, 0.0);
        let want = (2.0 * 373.15f64.powi(4) - 293.15f64.powi(4)).powf(0.25) - 273.15;
        assert!((want - 147.77).abs() < 0.1, "{want}");
        assert!((s.correct_kelvin(373.15) as f64 - 273.15 - want).abs() < 0.02);
        // an ideal black body needs no correction
        assert_eq!(settings(1.0, 80.0, 5.0, 0.0, 0.5).correct_kelvin(300.0), 300.0);
        // everything at one temperature: ε cannot change the reading
        for e in [0.05, 0.5, 0.95] {
            assert!((settings(e, 22.0, 22.0, 3.0, 0.5).correct_kelvin(295.15) - 295.15).abs() < 0.02);
        }
    }

    /// Printed table of dew points in °C (guideline for the repair of concrete, part 3), which
    /// was not calculated with this formula.
    #[test]
    fn dew_point_as_in_the_literature() {
        let dew = |t, h| settings(0.95, 22.0, t, 1.0, h).dew_point();
        for (t, h, want) in [
            (10.0, 0.5, 0.02), (10.0, 0.6, 2.53), (10.0, 0.7, 4.79), (10.0, 0.8, 6.79), (10.0, 0.95, 9.31),
            (20.0, 0.5, 9.30), (20.0, 0.6, 12.00), (20.0, 0.7, 14.40), (20.0, 0.8, 16.46), (20.0, 0.95, 19.18f32),
        ] {
            let got = dew(t, h).unwrap();
            assert!((got - want).abs() < 0.1, "{t} °C, {h}: {got} statt {want}");
        }
        // saturated air is at its dew point
        for t in [-20.0, 0.0, 25.0, 60.0] {
            assert!((dew(t, 1.0).unwrap() - t).abs() < 0.001);
        }
        assert_eq!((dew(20.0, 0.0), dew(80.0, 0.5), dew(-60.0, 0.5), dew(f32::NAN, 0.5), dew(20.0, f32::NAN)), (None, None, None, None, None));
    }

    #[test]
    fn emissivity_from_a_known_temperature() {
        for e in [1.0, 0.95, 0.8, 0.5, 0.1] {
            for (refl, air, dist, hum) in [(22.0, 22.0, 1.0, 0.5), (60.0, 5.0, 10.0, 0.9), (-10.0, 30.0, 0.0, 0.0)] {
                let s = settings(e, refl, air, dist, hum);
                for obj in [-20.0f32, 36.6, 100.0, 400.0] {
                    let app = apparent_k(obj, &s);
                    // whatever is set as ε, the answer is the same
                    let other = EmissionSettings { emissivity: 0.33, ..s };
                    let r = other.solve_emissivity(app, obj).unwrap();
                    assert!((r.eps - e).abs() < 0.005, "ε {e}, reflektiert {refl}, {obj} °C: {r:?}");
                    // the offset is a part of the reading
                    let shifted = EmissionSettings { offset_c: 3.0, ..s };
                    assert!((shifted.solve_emissivity(app, obj + 3.0).unwrap().eps - e).abs() < 0.005);
                }
            }
        }
    }

    #[test]
    fn emissivity_that_cannot_be_found() {
        let s = settings(0.8, 22.0, 22.0, 1.0, 0.5);
        // as warm as the surroundings: every ε fits
        for obj in [18.5, 21.0, 22.0, 25.5] {
            assert_eq!(s.solve_emissivity(apparent_k(obj, &s), obj), Err(EpsError::TooClose), "{obj}");
        }
        // somewhat warmer: works, with a warning; 100 °C is fine
        let at = |obj: f32| s.solve_emissivity(apparent_k(obj, &s), obj).unwrap();
        assert!(at(30.0).rough && at(14.0).rough);
        assert!(!at(60.0).rough && !at(100.0).rough);
        assert!(at(30.0).per_kelvin > at(60.0).per_kelvin && at(60.0).per_kelvin > at(100.0).per_kelvin);
        // the error given is the error that really occurs
        let k = s.solve_emissivity(apparent_k(60.0, &s), 59.0).unwrap().eps - 0.8;
        let seen = (s.solve_emissivity(apparent_k(60.0, &s) + 1.0, 60.0).unwrap().eps - 0.8).abs();
        assert!((k.max(seen) - at(60.0).per_kelvin).abs() < 0.002, "{k} {seen}");
        // bare metal: hardly any radiation of its own, so the camera's error counts
        let metal = settings(0.1, 22.0, 22.0, 0.0, 0.0);
        assert!(metal.solve_emissivity(apparent_k(80.0, &metal), 80.0).unwrap().rough);
        assert!(!metal.solve_emissivity(apparent_k(400.0, &metal), 400.0).unwrap().rough);
        // brighter than possible, and warmer than the surroundings but seen colder
        assert_eq!(s.solve_emissivity(273.15 + 80.0, 60.0), Err(EpsError::AboveOne));
        assert_eq!(s.solve_emissivity(273.15 + 15.0, 60.0), Err(EpsError::NothingOwn));
        assert_eq!(s.solve_emissivity(273.15 + 22.0, 60.0), Err(EpsError::NothingOwn));
        // slightly too bright is measuring error
        let black = settings(1.0, 22.0, 22.0, 0.0, 0.0);
        assert_eq!(black.solve_emissivity(273.15 + 60.5, 60.0).unwrap().eps, 1.0);
        for (t, c) in [(f32::NAN, 60.0), (300.0, f32::NAN)] {
            assert!(s.solve_emissivity(t, c).is_err());
        }
    }

    #[test]
    fn table_matches_formula_and_is_monotonic() {
        let s = EmissionSettings { emissivity: 0.7, offset_c: 1.5, ..Default::default() };
        let lut = TempLut::build(&s);
        assert_eq!(lut.table.len(), 65536);
        whole(&lut);
        let raw = c_to_raw(50.0);
        assert_eq!(raw, 20682); // 323,15 K × 64, rounded
        assert!((lut.c(raw) - (s.correct_kelvin(raw as f32 / 64.0) - 273.15 + 1.5)).abs() < 1e-4);
        for e in [0.01, 0.05, 0.5, 1.0] {
            whole(&TempLut::build(&settings(e, 600.0, -50.0, 100.0, 1.0)));
            whole(&TempLut::build(&settings(e, 22.0, 22.0, 0.0, 0.0)));
        }
    }

    /// First no values, from one raw value on only rising temperatures.
    fn whole(lut: &TempLut) {
        let first = lut.table.partition_point(|t| t.is_nan());
        assert!(first > 0 && first < 65536, "{first}");
        assert!(lut.table[first..].iter().all(|t| t.is_finite()));
        assert!(lut.table[first..].windows(2).all(|w| w[1] >= w[0]));
        assert!(lut.table[first] > -151.0 + lut.settings.offset_c);
    }

    /// Polished metal that reflects 40 °C, while only the radiation of 20 °C arrives: no
    /// temperature fits. What the camera can have seen always gets its value back.
    #[test]
    fn impossible_temperatures_have_no_value() {
        let s = settings(0.05, 40.0, 22.0, 0.0, 0.0);
        assert!(s.object_c(293.15).is_nan() && s.before_cal_c(293.15).is_nan());
        for obj in [-40.0f32, 0.0, 25.0, 300.0] {
            assert!((s.object_c(apparent_k(obj, &s)) - obj).abs() < 0.5, "{obj}");
        }
        // also with a calibration
        let cal = Calibration::NONE.with(20.0, 25.0).unwrap();
        assert!(EmissionSettings { cal, ..s }.object_c(293.15).is_nan());
        // usual settings lose nothing a camera shows
        for e in [0.8, 0.95, 1.0] {
            assert!(settings(e, 22.0, 22.0, 1.0, 0.5).object_c(273.15 - 40.0).is_finite());
        }
    }

    /// All 256 ways from one orientation to another: every pixel keeps its raw value.
    #[test]
    fn points_turn_with_the_picture() {
        let f = ThermalFrame { w: 5, h: 3, raw: (0..15).collect() };
        let turn = |k: u8| (k % 4, k & 4 != 0, k & 8 != 0);
        for (from, to) in (0..256u16).map(|k| (turn(k as u8 % 16), turn((k / 16) as u8))) {
            let (a, b) = (f.transformed(from.0, from.1, from.2), f.transformed(to.0, to.1, to.2));
            for (x, y) in (0..a.w * a.h).map(|i| (i % a.w, i / a.w)) {
                let p = turn_point((x as f32, y as f32), (5, 3), from, to);
                assert!(p.0 >= 0.0 && p.1 >= 0.0 && (p.0 as usize) < b.w && (p.1 as usize) < b.h, "{from:?} {to:?} {p:?}");
                assert_eq!(b.get(p.0 as usize, p.1 as usize), a.get(x, y), "{from:?} {to:?}");
            }
        }
    }

    #[test]
    fn pixels_without_a_value_do_not_count() {
        const N: f32 = f32::NAN;
        let t = [N, 10.0, 20.0, N, N, 60.0, N, N, N];
        let s = frame_stats(&t, 3, 3);
        assert_eq!((s.min, s.max, s.mean, s.center, s.none), (10.0, 60.0, 30.0, 30.0, 6));
        assert_eq!((s.min_pos, s.max_pos), ((1, 0), (2, 1)));
        let r = region_stats(&mut t.to_vec()).unwrap();
        assert_eq!((r.min, r.max, r.mean, r.median, r.count), (10.0, 60.0, 30.0, 20.0, 3));
        let s = frame_stats(&[N; 9], 3, 3);
        assert!(s.min.is_nan() && s.max.is_nan() && s.mean.is_nan() && s.center.is_nan());
        assert!(region_stats(&mut vec![N; 4]).is_none());
    }

    #[test]
    fn units() {
        assert_eq!(TempUnit::Fahrenheit.from_c(100.0), 212.0);
        assert_eq!(TempUnit::Fahrenheit.from_c(-40.0), -40.0);
        assert_eq!(TempUnit::Kelvin.from_c(0.0), 273.15);
        assert_eq!(fmt_t(36.64, TempUnit::Celsius), "36,6 °C");
        assert_eq!(fmt_t(f32::NAN, TempUnit::Celsius), "–");
    }

    #[test]
    fn turning_keeps_every_value() {
        let f = ThermalFrame { w: 3, h: 2, raw: vec![1, 2, 3, 4, 5, 6] };
        let q = f.transformed(1, false, false);
        assert_eq!((q.w, q.h), (2, 3));
        assert_eq!(q.raw, vec![4, 1, 5, 2, 6, 3]); // clockwise
        assert_eq!(q.transformed(3, false, false).raw, f.raw);
        assert_eq!(f.transformed(2, true, true).raw, f.raw);
        assert_eq!(f.transformed(0, true, false).raw, vec![3, 2, 1, 6, 5, 4]);
    }

    #[test]
    fn statistics() {
        let t = [1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0, 18.0];
        let s = frame_stats(&t, 3, 3);
        assert_eq!((s.min, s.max, s.mean, s.center), (1.0, 18.0, 6.0, 6.0));
        assert_eq!((s.min_pos, s.max_pos), ((0, 0), (2, 2)));
        // a point in the corner averages only the pixels that exist
        assert_eq!(spot_value(&t, 3, 3, 0, 0), 3.0);
        let r = region_stats(&mut vec![4.0, 2.0, 6.0]).unwrap();
        assert_eq!((r.min, r.max, r.mean, r.median, r.count), (2.0, 6.0, 4.0, 4.0, 3));
        assert!((r.std - 1.632_993).abs() < 1e-4);
        assert!(region_stats(&mut Vec::new()).is_none());
    }

    /// Results of version 0.6.0: with unchanged settings a reading must never change. Only where it
    /// said -272.15 °C is there no value today.
    #[test]
    fn same_temperatures_as_before() {
        let s = |emissivity, reflected_c, ambient_c, distance_m, humidity, offset_c| EmissionSettings { emissivity, reflected_c, ambient_c, distance_m, humidity, offset_c, ..Default::default() };
        for (s, want) in [
            (EmissionSettings::default(), [-26.63411, 7.2294006, 23.823975, 51.41983, 105.1517, 360.2762]),
            (s(0.79, 35.0, 10.0, 5.0, 0.8, -1.5), [-52.456787, -2.125183, 19.578003, 53.55838, 115.70862, 391.6959]),
            (s(0.30, 20.0, 25.0, 0.5, 0.2, 0.0), [f32::NAN, -27.928467, 31.903381, 98.78165, 196.7356, 564.43335f32]),
        ] {
            let lut = TempLut::build(&s);
            for (raw, want) in [16000u16, 18000, 19000, 20682, 24000, 40000].into_iter().zip(want) {
                assert!((lut.c(raw) - want).abs() < 1e-3 || (want.is_nan() && lut.c(raw).is_nan()), "{s:?} {raw}: {} statt {want}", lut.c(raw));
            }
        }
    }

    /// The calibration comes after everything else, for every raw value and every emissivity.
    #[test]
    fn calibration_comes_last() {
        let cal = Calibration::NONE.with(20.0, 21.0).unwrap().with(80.0, 77.0).unwrap();
        for e in [0.95, 0.4] {
            let plain = EmissionSettings { emissivity: e, offset_c: 1.5, ..Default::default() };
            let with = EmissionSettings { cal, ..plain };
            let (a, b) = (TempLut::build(&plain), TempLut::build(&with));
            assert!(a.table.iter().zip(&b.table).all(|(a, b)| cal.apply(*a) == *b || (a.is_nan() && b.is_nan())));
            whole(&b);
            // one point works like an offset
            let one = TempLut::build(&EmissionSettings { cal: Calibration::NONE.with(50.0, 52.0).unwrap(), ..plain });
            let offset = TempLut::build(&EmissionSettings { offset_c: 3.5, ..plain });
            assert!(one.table.iter().zip(&offset.table).all(|(a, b)| (a - b).abs() < 1e-3 || (a.is_nan() && b.is_nan())));
        }
        // the emissivity found makes the reading true, calibration included
        let s = EmissionSettings { cal, offset_c: 1.5, ..Default::default() };
        let r = s.solve_emissivity(273.15 + 60.0, 70.0).unwrap();
        assert!((EmissionSettings { emissivity: r.eps, ..s }.object_c(273.15 + 60.0) - 70.0).abs() < 0.02);
    }

    #[test]
    fn units_there_and_back() {
        for u in [TempUnit::Celsius, TempUnit::Fahrenheit, TempUnit::Kelvin] {
            for c in [-40.0f32, 0.0, 36.6, 550.0] {
                assert!((u.to_c(u.from_c(c)) - c).abs() < 1e-3);
                assert!((u.diff_to_c(u.from_diff(c)) - c).abs() < 1e-3);
                // a difference is the difference of two displayed temperatures
                assert!((u.from_diff(c) - (u.from_c(20.0 + c) - u.from_c(20.0))).abs() < 1e-3);
            }
        }
        assert_eq!(fmt_diff(10.0, TempUnit::Fahrenheit), "+18,0 °F");
        assert_eq!(fmt_diff(-2.04, TempUnit::Celsius), "-2,0 K");
        assert_eq!(fmt_diff(-0.01, TempUnit::Celsius), "0,0 K");
    }

    #[test]
    fn tables_are_kept_per_setting() {
        let mut c = LutCache::default();
        for i in 1..=60 {
            let s = EmissionSettings { emissivity: i as f32 / 100.0, ..Default::default() };
            assert_eq!(c.get(&s).c(20000), TempLut::build(&s).c(20000));
        }
        assert!(c.0.len() <= LutCache::MAX);
    }
}

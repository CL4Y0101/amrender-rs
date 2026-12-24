//! Mode blending elemen preset dan rumus blend per pikselnya.
//!
//! Daftar mode dan semantik pass-nya dari bedah APK Alight Motion
//! (docs/rea-alight-motion-apk.md tahap 2): ada 29 mode, normal,
//! screen, mask, clipping-mask, dan exclude tidak memakai backing
//! store, 24 mode lain dijalankan sebagai pass efek blend internal
//! melawan komposisi di bawahnya (comp). Rumus per piksel aslinya ada
//! di shader mereka dan tidak disalin; di sini dipakai rumus blend
//! baku industri (keluarga W3C Compositing and Blending) yang ditulis
//! sendiri. Mode subtract, divide, dan soft-overlay memakai rumus
//! sederhana yang dikenal umum tetapi belum terverifikasi terhadap
//! shader aslinya, jadi ketiganya pendekatan. Exclude belum
//! ditafsirkan semantiknya dan mode tak dikenal dipertahankan apa
//! adanya supaya bisa dilaporkan, bukan diam-diam jadi normal.

/// Satu mode blending elemen, dari atribut `blending` XML preset.
/// `Unknown` menyimpan id mentahnya untuk pelaporan.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BlendingMode {
    Normal,
    Multiply,
    Screen,
    Mask,
    ClippingMask,
    Exclude,
    Diff,
    Exclusion,
    Lighten,
    Darken,
    LighterColor,
    DarkerColor,
    ColorBurn,
    LinearBurn,
    ColorDodge,
    LinearDodge,
    Overlay,
    SoftLight,
    HardLight,
    SoftOverlay,
    VividLight,
    LinearLight,
    PinLight,
    Hue,
    Saturation,
    Color,
    Luminance,
    Subtract,
    Divide,
    Unknown(String),
}

impl BlendingMode {
    /// Baca id XML mode blending. Id di luar 29 mode resmi menjadi
    /// `Unknown` dengan id mentahnya, bukan normal.
    pub fn from_xml_id(raw: &str) -> Self {
        match raw {
            "normal" => Self::Normal,
            "multiply" => Self::Multiply,
            "screen" => Self::Screen,
            "mask" => Self::Mask,
            "clipping-mask" => Self::ClippingMask,
            "exclude" => Self::Exclude,
            "diff" => Self::Diff,
            "exclusion" => Self::Exclusion,
            "lighten" => Self::Lighten,
            "darken" => Self::Darken,
            "lighter-color" => Self::LighterColor,
            "darker-color" => Self::DarkerColor,
            "color-burn" => Self::ColorBurn,
            "linear-burn" => Self::LinearBurn,
            "color-dodge" => Self::ColorDodge,
            "linear-dodge" => Self::LinearDodge,
            "overlay" => Self::Overlay,
            "soft-light" => Self::SoftLight,
            "hard-light" => Self::HardLight,
            "soft-overlay" => Self::SoftOverlay,
            "vivid-light" => Self::VividLight,
            "linear-light" => Self::LinearLight,
            "pin-light" => Self::PinLight,
            "hue" => Self::Hue,
            "saturation" => Self::Saturation,
            "color" => Self::Color,
            "luminance" => Self::Luminance,
            "subtract" => Self::Subtract,
            "divide" => Self::Divide,
            other => Self::Unknown(other.to_string()),
        }
    }

    /// Id XML mode ini, persis seperti tertulis di preset.
    pub fn xml_id(&self) -> &str {
        match self {
            Self::Normal => "normal",
            Self::Multiply => "multiply",
            Self::Screen => "screen",
            Self::Mask => "mask",
            Self::ClippingMask => "clipping-mask",
            Self::Exclude => "exclude",
            Self::Diff => "diff",
            Self::Exclusion => "exclusion",
            Self::Lighten => "lighten",
            Self::Darken => "darken",
            Self::LighterColor => "lighter-color",
            Self::DarkerColor => "darker-color",
            Self::ColorBurn => "color-burn",
            Self::LinearBurn => "linear-burn",
            Self::ColorDodge => "color-dodge",
            Self::LinearDodge => "linear-dodge",
            Self::Overlay => "overlay",
            Self::SoftLight => "soft-light",
            Self::HardLight => "hard-light",
            Self::SoftOverlay => "soft-overlay",
            Self::VividLight => "vivid-light",
            Self::LinearLight => "linear-light",
            Self::PinLight => "pin-light",
            Self::Hue => "hue",
            Self::Saturation => "saturation",
            Self::Color => "color",
            Self::Luminance => "luminance",
            Self::Subtract => "subtract",
            Self::Divide => "divide",
            Self::Unknown(raw) => raw,
        }
    }

    /// Apakah mode ini membuka lapisan backing store dan berjalan
    /// sebagai pass efek blend melawan komposisi di bawah, menurut
    /// bedah APK. Normal, screen, mask, clipping-mask, dan exclude
    /// tidak; 24 mode lain ya. Mode tak dikenal tidak, karena
    /// semantiknya tidak diketahui.
    pub fn uses_backing_store(&self) -> bool {
        !matches!(
            self,
            Self::Normal
                | Self::Screen
                | Self::Mask
                | Self::ClippingMask
                | Self::Exclude
                | Self::Unknown(_)
        )
    }

    /// Apakah renderer menafsirkan mode ini. Exclude belum
    /// ditafsirkan semantiknya (digambar normal dan dilaporkan),
    /// mode tak dikenal juga belum. Mask ditafsirkan sebagai clip
    /// dari pengamatan preset nyata, clipping-mask sebagai mask
    /// layer berikutnya sesuai urutan pass bedah APK.
    pub fn is_interpreted(&self) -> bool {
        !matches!(self, Self::Exclude | Self::Unknown(_))
    }
}

/// Warna hasil blend satu piksel: `backdrop` komposisi di bawah,
/// `source` konten elemen, keduanya rgb 0..1. None untuk mode yang
/// tidak punya rumus blend per piksel (normal, mask, clipping-mask,
/// exclude, tak dikenal); screen punya rumus tetapi di aplikasi
/// aslinya berjalan tanpa backing store.
pub fn blend_rgb(mode: &BlendingMode, backdrop: [f64; 3], source: [f64; 3]) -> Option<[f64; 3]> {
    let per_channel = |f: fn(f64, f64) -> f64| {
        Some([
            f(backdrop[0], source[0]).clamp(0.0, 1.0),
            f(backdrop[1], source[1]).clamp(0.0, 1.0),
            f(backdrop[2], source[2]).clamp(0.0, 1.0),
        ])
    };
    match mode {
        BlendingMode::Multiply => per_channel(|b, s| b * s),
        BlendingMode::Screen => per_channel(|b, s| 1.0 - (1.0 - b) * (1.0 - s)),
        BlendingMode::Diff => per_channel(|b, s| (b - s).abs()),
        BlendingMode::Exclusion => per_channel(|b, s| b + s - 2.0 * b * s),
        BlendingMode::Lighten => per_channel(f64::max),
        BlendingMode::Darken => per_channel(f64::min),
        BlendingMode::ColorBurn => per_channel(color_burn),
        BlendingMode::LinearBurn => per_channel(|b, s| b + s - 1.0),
        BlendingMode::ColorDodge => per_channel(color_dodge),
        BlendingMode::LinearDodge => per_channel(|b, s| b + s),
        BlendingMode::Overlay => per_channel(|b, s| hard_light(s, b)),
        BlendingMode::SoftLight => per_channel(soft_light),
        BlendingMode::HardLight => per_channel(hard_light),
        // PENDEKATAN: soft-overlay ditafsirkan kurva soft-light gaya
        // pegtop, belum terverifikasi terhadap shader aslinya.
        BlendingMode::SoftOverlay => per_channel(|b, s| (1.0 - 2.0 * s) * b * b + 2.0 * s * b),
        BlendingMode::VividLight => per_channel(|b, s| {
            if s <= 0.5 {
                color_burn(b, 2.0 * s)
            } else {
                color_dodge(b, 2.0 * (s - 0.5))
            }
        }),
        BlendingMode::LinearLight => per_channel(|b, s| {
            if s <= 0.5 {
                b + 2.0 * s - 1.0
            } else {
                b + 2.0 * (s - 0.5)
            }
        }),
        BlendingMode::PinLight => per_channel(|b, s| {
            if s <= 0.5 {
                b.min(2.0 * s)
            } else {
                b.max(2.0 * (s - 0.5))
            }
        }),
        // PENDEKATAN: subtract dan divide rumus sederhana yang
        // dikenal umum, belum terverifikasi terhadap shader aslinya.
        BlendingMode::Subtract => per_channel(|b, s| b - s),
        BlendingMode::Divide => per_channel(|b, s| if s <= 0.0 { 1.0 } else { b / s }),
        BlendingMode::LighterColor => Some(if channel_sum(source) > channel_sum(backdrop) {
            source
        } else {
            backdrop
        }),
        BlendingMode::DarkerColor => Some(if channel_sum(source) < channel_sum(backdrop) {
            source
        } else {
            backdrop
        }),
        BlendingMode::Hue => Some(set_lum(set_sat(source, sat(backdrop)), lum(backdrop))),
        BlendingMode::Saturation => Some(set_lum(set_sat(backdrop, sat(source)), lum(backdrop))),
        BlendingMode::Color => Some(set_lum(source, lum(backdrop))),
        BlendingMode::Luminance => Some(set_lum(backdrop, lum(source))),
        BlendingMode::Normal
        | BlendingMode::Mask
        | BlendingMode::ClippingMask
        | BlendingMode::Exclude
        | BlendingMode::Unknown(_) => None,
    }
}

fn color_burn(backdrop: f64, source: f64) -> f64 {
    if backdrop >= 1.0 {
        1.0
    } else if source <= 0.0 {
        0.0
    } else {
        1.0 - ((1.0 - backdrop) / source).min(1.0)
    }
}

fn color_dodge(backdrop: f64, source: f64) -> f64 {
    if backdrop <= 0.0 {
        0.0
    } else if source >= 1.0 {
        1.0
    } else {
        (backdrop / (1.0 - source)).min(1.0)
    }
}

fn hard_light(backdrop: f64, source: f64) -> f64 {
    if source <= 0.5 {
        2.0 * backdrop * source
    } else {
        1.0 - 2.0 * (1.0 - backdrop) * (1.0 - source)
    }
}

/// Soft-light rumus baku W3C.
fn soft_light(backdrop: f64, source: f64) -> f64 {
    if source <= 0.5 {
        backdrop - (1.0 - 2.0 * source) * backdrop * (1.0 - backdrop)
    } else {
        let d = if backdrop <= 0.25 {
            ((16.0 * backdrop - 12.0) * backdrop + 4.0) * backdrop
        } else {
            backdrop.sqrt()
        };
        backdrop + (2.0 * source - 1.0) * (d - backdrop)
    }
}

fn channel_sum(color: [f64; 3]) -> f64 {
    color[0] + color[1] + color[2]
}

/// Luminansi baku W3C untuk mode nonseparable.
fn lum(color: [f64; 3]) -> f64 {
    0.3 * color[0] + 0.59 * color[1] + 0.11 * color[2]
}

fn sat(color: [f64; 3]) -> f64 {
    let max = color[0].max(color[1]).max(color[2]);
    let min = color[0].min(color[1]).min(color[2]);
    max - min
}

fn clip_color(mut color: [f64; 3]) -> [f64; 3] {
    let l = lum(color);
    let min = color[0].min(color[1]).min(color[2]);
    let max = color[0].max(color[1]).max(color[2]);
    if min < 0.0 {
        for channel in &mut color {
            *channel = l + (*channel - l) * l / (l - min);
        }
    }
    if max > 1.0 {
        for channel in &mut color {
            *channel = l + (*channel - l) * (1.0 - l) / (max - l);
        }
    }
    color
}

fn set_lum(color: [f64; 3], target: f64) -> [f64; 3] {
    let delta = target - lum(color);
    clip_color(color.map(|channel| channel + delta))
}

fn set_sat(color: [f64; 3], target: f64) -> [f64; 3] {
    let max = color[0].max(color[1]).max(color[2]);
    let min = color[0].min(color[1]).min(color[2]);
    if max <= min {
        return [0.0; 3];
    }
    color.map(|channel| (channel - min) * target / (max - min))
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL_IDS: [&str; 29] = [
        "normal",
        "multiply",
        "screen",
        "mask",
        "clipping-mask",
        "exclude",
        "diff",
        "exclusion",
        "lighten",
        "darken",
        "lighter-color",
        "darker-color",
        "color-burn",
        "linear-burn",
        "color-dodge",
        "linear-dodge",
        "overlay",
        "soft-light",
        "hard-light",
        "soft-overlay",
        "vivid-light",
        "linear-light",
        "pin-light",
        "hue",
        "saturation",
        "color",
        "luminance",
        "subtract",
        "divide",
    ];

    #[test]
    fn parses_all_29_official_modes() {
        for id in ALL_IDS {
            let mode = BlendingMode::from_xml_id(id);
            assert_eq!(mode.xml_id(), id);
            assert!(!matches!(mode, BlendingMode::Unknown(_)), "{id}");
        }
        let backing = ALL_IDS
            .iter()
            .filter(|id| BlendingMode::from_xml_id(id).uses_backing_store())
            .count();
        assert_eq!(backing, 24);
        for id in ["normal", "screen", "mask", "clipping-mask", "exclude"] {
            assert!(!BlendingMode::from_xml_id(id).uses_backing_store(), "{id}");
        }
    }

    #[test]
    fn unknown_mode_is_kept_and_reported_not_normal() {
        let mode = BlendingMode::from_xml_id("mode-aneh");
        assert_eq!(mode, BlendingMode::Unknown("mode-aneh".to_string()));
        assert_eq!(mode.xml_id(), "mode-aneh");
        assert!(!mode.is_interpreted());
        assert!(!mode.uses_backing_store());
        assert_eq!(blend_rgb(&mode, [0.5; 3], [0.5; 3]), None);
        assert!(!BlendingMode::Exclude.is_interpreted());
    }

    fn close(actual: [f64; 3], expected: [f64; 3]) {
        for c in 0..3 {
            assert!(
                (actual[c] - expected[c]).abs() < 1e-9,
                "kanal {c}: {} lawan {}",
                actual[c],
                expected[c]
            );
        }
    }

    #[test]
    fn separable_formulas_on_sample_pixels() {
        let b = [0.8, 0.4, 0.2];
        let s = [0.5, 0.25, 0.75];
        let cases: [(&str, [f64; 3]); 19] = [
            ("multiply", [0.4, 0.1, 0.15]),
            ("screen", [0.9, 0.55, 0.8]),
            ("diff", [0.3, 0.15, 0.55]),
            ("exclusion", [0.5, 0.45, 0.65]),
            ("lighten", [0.8, 0.4, 0.75]),
            ("darken", [0.5, 0.25, 0.2]),
            ("color-burn", [0.6, 0.0, 0.0]),
            ("linear-burn", [0.3, 0.0, 0.0]),
            ("color-dodge", [1.0, 0.4 / 0.75, 0.8]),
            ("linear-dodge", [1.0, 0.65, 0.95]),
            ("overlay", [0.8, 0.2, 0.3]),
            ("hard-light", [0.8, 0.2, 0.6]),
            ("vivid-light", [0.8, 0.0, 0.4]),
            ("linear-light", [0.8, 0.0, 0.7]),
            ("pin-light", [0.8, 0.4, 0.5]),
            ("subtract", [0.3, 0.15, 0.0]),
            ("divide", [1.0, 1.0, 0.2 / 0.75]),
            ("lighter-color", s),
            ("darker-color", b),
        ];
        for (id, expected) in cases {
            let mode = BlendingMode::from_xml_id(id);
            close(blend_rgb(&mode, b, s).expect(id), expected);
        }
        // Soft-light dan soft-overlay dicek sifatnya: sumber 0,5
        // netral, sumber hitam menggelapkan, putih mencerahkan.
        for id in ["soft-light", "soft-overlay"] {
            let mode = BlendingMode::from_xml_id(id);
            close(blend_rgb(&mode, b, [0.5; 3]).unwrap(), b);
            let dark = blend_rgb(&mode, b, [0.0; 3]).unwrap();
            let light = blend_rgb(&mode, b, [1.0; 3]).unwrap();
            for c in 0..3 {
                assert!(dark[c] < b[c] && light[c] > b[c], "{id} kanal {c}");
            }
        }
    }

    #[test]
    fn nonseparable_modes_keep_expected_luminance() {
        let b = [0.8, 0.4, 0.2];
        let s = [0.1, 0.3, 0.9];
        for id in ["hue", "saturation", "color"] {
            let mode = BlendingMode::from_xml_id(id);
            let out = blend_rgb(&mode, b, s).unwrap();
            assert!((lum(out) - lum(b)).abs() < 1e-9, "{id}");
        }
        let out = blend_rgb(&BlendingMode::Luminance, b, s).unwrap();
        assert!((lum(out) - lum(s)).abs() < 1e-9);
        // Color dengan sumber abu-abu menghasilkan abu-abu seluminansi
        // backdrop.
        let gray = blend_rgb(&BlendingMode::Color, b, [0.5; 3]).unwrap();
        close(gray, [lum(b); 3]);
    }
}

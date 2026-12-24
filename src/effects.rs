//! Penafsiran efek Alight Motion yang paling sering dipakai.
//!
//! Inventaris preset nyata Vynz Lugu v3 (24 Desember 2026) memuat 163
//! elemen efek: tile 39, oscillate3 38, exposure 38, motionblur4 38, dan
//! sisanya masing-masing 1 sampai 2. Renderer CPU menafsirkan kedua belas
//! jenis itu sebagai pendekatan: tile, oscillate3, exposure, fade,
//! motionblur4 (sampel subframe temporal di crate::render), lift,
//! wavewarp2, flip3, shake2, spin, swirl4, dan warpblur. Semantik parameternya
//! adalah pendekatan yang dicatat di docs/format-notes.md, bukan kesamaan
//! hasil dengan Alight Motion. Efek lain dilaporkan jelas di output
//! render, bukan diam-diam diabaikan.

use crate::model::Effect;

/// ID efek yang ditafsirkan renderer tahap ini.
pub const INTERPRETED_EFFECT_IDS: [&str; 12] = [
    "com.alightcreative.effects.tile",
    "com.alightcreative.effects.oscillate3",
    "com.alightcreative.effects.exposure",
    "com.alightcreative.effects.fade",
    "com.alightcreative.effects.motionblur4",
    "com.alightcreative.effects.lift",
    "com.alightcreative.effects.wavewarp2",
    "com.alightcreative.effects.flip3",
    "com.alightcreative.effects.shake2",
    "com.alightcreative.effects.spin",
    "com.alightcreative.effects.swirl4",
    "com.alightcreative.effects.warpblur",
];

pub fn is_interpreted(id: &str) -> bool {
    INTERPRETED_EFFECT_IDS.contains(&id)
}

/// Nama pendek efek untuk tampilan: segmen terakhir ID-nya.
pub fn short_name(id: &str) -> &str {
    id.rsplit('.').next().unwrap_or(id)
}

/// Parameter tile terhitung pada satu progres layer.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TileParams {
    pub scale: f64,
    pub phase: f64,
    pub mirror: bool,
    pub angle_degrees: f64,
}

impl TileParams {
    pub fn from_effect(effect: &Effect, progress: f64) -> Self {
        Self {
            scale: effect.value_at("scale", progress, 1.0),
            phase: effect.value_at("phase", progress, 0.0),
            mirror: effect.bool_at("mirror", false),
            angle_degrees: effect.value_at("angle", progress, 0.0),
        }
    }

    /// Petakan koordinat sumber ke dalam rentang gambar dasar. Koordinat
    /// diputar mengelilingi tengah gambar sebesar -angle, diskalakan
    /// 1/scale, digeser phase selebar gambar, lalu dibungkus berulang:
    /// mirror memantulkan ubin tetangga, tanpa mirror ubin diulang apa
    /// adanya. Ini pendekatan; geometri persis tile Alight Motion belum
    /// terverifikasi.
    #[inline]
    pub fn wrap(&self, x: f64, y: f64, width: f64, height: f64) -> (f64, f64) {
        let (cx, cy) = (width / 2.0, height / 2.0);
        let (mut dx, mut dy) = (x - cx, y - cy);
        if self.angle_degrees != 0.0 {
            let radians = (-self.angle_degrees).to_radians();
            let (sin, cos) = radians.sin_cos();
            let rotated_x = cos * dx - sin * dy;
            let rotated_y = sin * dx + cos * dy;
            dx = rotated_x;
            dy = rotated_y;
        }
        let scale = if self.scale.abs() < 1e-9 {
            1.0
        } else {
            self.scale
        };
        let wrapped_x = wrap_axis(cx + dx / scale + self.phase * width, width, self.mirror);
        let wrapped_y = wrap_axis(cy + dy / scale, height, self.mirror);
        (wrapped_x, wrapped_y)
    }
}

/// Bungkus satu sumbu ke rentang 0..len. Mirror memantulkan setiap ubin
/// kedua, tanpa mirror mengulang ubin yang sama.
#[inline]
pub fn wrap_axis(value: f64, len: f64, mirror: bool) -> f64 {
    if len <= 0.0 {
        return 0.0;
    }
    if mirror {
        let period = 2.0 * len;
        let mut folded = value % period;
        if folded < 0.0 {
            folded += period;
        }
        if folded <= len {
            folded.min(len)
        } else {
            period - folded
        }
    } else {
        let mut wrapped = value % len;
        if wrapped < 0.0 {
            wrapped += len;
        }
        wrapped
    }
}

/// Terapkan exposure, gamma, dan offset ke satu warna RGB 0..255.
/// Asumsi yang dicatat di docs: exposure adalah stop EV sehingga pengali
/// cahayanya 2^exposure, gamma adalah pangkat 1/gamma pada nilai
/// ternormalisasi, dan offset ditambahkan sesudahnya.
pub fn apply_exposure(color: [f64; 3], exposure: f64, gamma: f64, offset: f64) -> [f64; 3] {
    let lut = exposure_lut(exposure, gamma, offset);
    color.map(|channel| lut[channel.round().clamp(0.0, 255.0) as usize])
}

/// Tabel lookup exposure untuk 256 nilai kanal, supaya renderer tidak
/// menghitung pangkat per piksel. Rumusnya sama seperti apply_exposure.
pub fn exposure_lut(exposure: f64, gamma: f64, offset: f64) -> [f64; 256] {
    let gain = 2.0_f64.powf(exposure);
    let exponent = if gamma.abs() < 1e-9 { 1.0 } else { 1.0 / gamma };
    let mut lut = [0.0; 256];
    for (value, entry) in lut.iter_mut().enumerate() {
        let normalized = (value as f64 / 255.0 * gain).max(0.0);
        *entry = (normalized.powf(exponent) + offset).clamp(0.0, 1.0) * 255.0;
    }
    lut
}

/// Geseran oscillate3 dalam piksel preset pada satu waktu layer.
/// Asumsi yang dicatat di docs: layer digeser sinusoidal sepanjang arah
/// angle, amplitudonya mag, frekuensinya freq siklus per detik sejak
/// layer mulai, dan phase adalah fase awal dalam siklus. Properti type
/// dan direction belum ditafsirkan.
pub fn oscillate_offset(effect: &Effect, progress: f64, elapsed_seconds: f64) -> (f64, f64) {
    let angle = effect.value_at("angle", progress, 0.0);
    let freq = effect.value_at("freq", progress, 0.0);
    let mag = effect.value_at("mag", progress, 0.0);
    let phase = effect.value_at("phase", progress, 0.0);
    let wave = (std::f64::consts::TAU * (freq * elapsed_seconds + phase)).sin();
    let radians = angle.to_radians();
    (mag * wave * radians.cos(), mag * wave * radians.sin())
}

/// Alpha fade dari inTime dan outTime dalam detik: naik linear selama
/// inTime sejak layer mulai dan turun linear selama outTime sebelum
/// layer selesai. Nilai 0 berarti tanpa fade pada sisi itu.
pub fn fade_alpha(
    effect: &Effect,
    progress: f64,
    elapsed_seconds: f64,
    remaining_seconds: f64,
) -> f64 {
    let in_time = effect.value_at("inTime", progress, 0.0);
    let out_time = effect.value_at("outTime", progress, 0.0);
    let mut alpha: f64 = 1.0;
    if in_time > 0.0 {
        alpha = alpha.min(elapsed_seconds / in_time);
    }
    if out_time > 0.0 {
        alpha = alpha.min(remaining_seconds / out_time);
    }
    alpha.clamp(0.0, 1.0)
}

/// Parameter motionblur4 terhitung: `tune` dianggap fraksi interval frame
/// yang menjadi jendela shutter (1 berarti satu frame penuh), dan
/// usePos/useScale/useAngle menentukan channel transformasi mana yang
/// ikut bergerak antar sampel subframe. Semantik persisnya belum
/// terverifikasi, dicatat di docs.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MotionBlurParams {
    pub tune: f64,
    pub use_pos: bool,
    pub use_scale: bool,
    pub use_angle: bool,
}

impl MotionBlurParams {
    pub fn from_effect(effect: &Effect, progress: f64) -> Self {
        Self {
            tune: effect.value_at("tune", progress, 1.0).clamp(0.0, 4.0),
            use_pos: effect.bool_at("usePos", true),
            use_scale: effect.bool_at("useScale", true),
            use_angle: effect.bool_at("useAngle", true),
        }
    }
}

/// Jumlah sampel subframe motion blur dari besar gerak antar ujung
/// jendela shutter dalam piksel output: gerak kecil cukup satu sampel,
/// gerak besar dibatasi lima sampel supaya render CPU tetap wajar.
pub fn motion_blur_samples(motion_pixels: f64) -> usize {
    if !motion_pixels.is_finite() || motion_pixels < 2.0 {
        1
    } else {
        ((motion_pixels / 8.0).ceil() as usize).clamp(2, 5)
    }
}

/// Tabel lookup lift: `fill` 0..1 mengangkat titik hitam ke arah putih,
/// out = in * (1 - fill) + 255 * fill. Asumsi pendekatan color grading
/// lift, dicatat di docs.
pub fn lift_lut(fill: f64) -> [f64; 256] {
    let fill = fill.clamp(0.0, 1.0);
    let mut lut = [0.0; 256];
    for (value, entry) in lut.iter_mut().enumerate() {
        *entry = value as f64 * (1.0 - fill) + 255.0 * fill;
    }
    lut
}

/// Geseran shake2 dalam piksel preset: derau deterministik dari gabungan
/// sinus berfrekuensi `freq` siklus per detik, amplitudo `mag`, arah
/// utama `angle` derajat, komponen tegak lurus diskalakan `slack`, dan
/// `seed` menggeser fase. `evolution` dan `zshake` belum ditafsirkan.
pub fn shake_offset(effect: &Effect, progress: f64, elapsed_seconds: f64) -> (f64, f64) {
    let mag = effect.value_at("mag", progress, 0.0);
    let freq = effect.value_at("freq", progress, 0.0);
    let seed = effect.value_at("seed", progress, 0.0);
    let angle = effect.value_at("angle", progress, 0.0).to_radians();
    let slack = effect.value_at("slack", progress, 0.0).clamp(0.0, 1.0);
    if mag == 0.0 || freq == 0.0 {
        return (0.0, 0.0);
    }
    let phase = std::f64::consts::TAU * (freq * elapsed_seconds + seed);
    let main = (phase.sin() + 0.5 * (2.17 * phase + 1.3).sin()) / 1.5;
    let side = ((1.71 * phase + 4.1).sin() + 0.5 * (3.03 * phase).sin()) / 1.5;
    let (sin, cos) = angle.sin_cos();
    (
        mag * (main * cos - slack * side * sin),
        mag * (main * sin + slack * side * cos),
    )
}

/// Sudut spin terakumulasi dalam derajat: `rpm` dianggap putaran per
/// menit, jadi derajat per detiknya rpm * 6, dikali waktu sejak layer
/// mulai. Keyframe rpm didekati nilai saat ini, bukan integral persis.
pub fn spin_degrees(effect: &Effect, progress: f64, elapsed_seconds: f64) -> f64 {
    effect.value_at("rpm", progress, 0.0) * 6.0 * elapsed_seconds.max(0.0)
}

/// Skala flip3 sepanjang sumbu tegak lurus arah `axis`: layer dianggap
/// diputar 3D sebesar `angle` derajat mengelilingi sumbu `axis`, jadi
/// komponen tegak lurus menyusut sebesar cos(angle). Properti crop,
/// zdist, solid, dan pencahayaan belum ditafsirkan.
pub fn flip_axis_scale(effect: &Effect, progress: f64) -> (f64, f64) {
    let angle = effect.value_at("angle", progress, 0.0);
    let axis = effect.value_at("axis", progress, 0.0);
    (axis, angle.to_radians().cos())
}

/// Geseran wavewarp2 dalam piksel preset pada titik ternormalisasi
/// (x, y) 0..1 mengelilingi tengah: dua gelombang sinusoidal, gelombang
/// pertama arah rambat `a1d` derajat amplitudo `m1`, gelombang kedua
/// `a2d` amplitudo `m2`, keduanya berfase `phase` siklus dan berperiode
/// satu bentang kanvas. Damping dan screenSpace belum ditafsirkan.
pub fn wavewarp_offset(effect: &Effect, progress: f64, x: f64, y: f64) -> (f64, f64) {
    WavewarpParams::from_effect(effect, progress).offset(x, y)
}

/// Parameter wavewarp2 terhitung sekali per layer dan frame, supaya
/// jalur per piksel tidak membaca properti efek berulang kali.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WavewarpParams {
    pub phase: f64,
    /// (sin, cos, mag) dua gelombang; mag 0 berarti gelombang mati.
    pub waves: [(f64, f64, f64); 2],
}

impl WavewarpParams {
    pub fn from_effect(effect: &Effect, progress: f64) -> Self {
        let wave = |angle_name: &str, mag_name: &str| {
            let mag = effect.value_at(mag_name, progress, 0.0);
            let angle = effect.value_at(angle_name, progress, 0.0).to_radians();
            let (sin, cos) = angle.sin_cos();
            (sin, cos, mag)
        };
        Self {
            phase: effect.value_at("phase", progress, 0.0),
            waves: [wave("a1d", "m1"), wave("a2d", "m2")],
        }
    }

    pub fn offset(&self, x: f64, y: f64) -> (f64, f64) {
        let mut dx = 0.0;
        let mut dy = 0.0;
        for (sin, cos, mag) in self.waves {
            if mag == 0.0 {
                continue;
            }
            let along = (x - 0.5) * cos + (y - 0.5) * sin;
            let wave = (std::f64::consts::TAU * (along + self.phase)).sin();
            // Geseran tegak lurus arah rambat gelombang.
            dx += -sin * mag * wave;
            dy += cos * mag * wave;
        }
        (dx, dy)
    }
}

/// Putaran swirl4 pada titik ternormalisasi (x, y) 0..1 mengelilingi
/// tengah: sudut putar `strength` putaran penuh di tengah, meluruh
/// linear sampai nol pada jarak `radius` dari tengah. Mengembalikan
/// titik sumber sesudah diputar balik untuk sampling.
pub fn swirl_point(effect: &Effect, progress: f64, x: f64, y: f64) -> (f64, f64) {
    SwirlParams::from_effect(effect, progress).point(x, y)
}

/// Parameter swirl4 terhitung sekali per layer dan frame.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SwirlParams {
    pub radius: f64,
    pub strength: f64,
}

impl SwirlParams {
    pub fn from_effect(effect: &Effect, progress: f64) -> Self {
        Self {
            radius: effect.value_at("radius", progress, 0.0),
            strength: effect.value_at("strength", progress, 0.0),
        }
    }

    pub fn point(&self, x: f64, y: f64) -> (f64, f64) {
        if self.radius <= 0.0 || self.strength == 0.0 {
            return (x, y);
        }
        let (dx, dy) = (x - 0.5, y - 0.5);
        let dist = (dx * dx + dy * dy).sqrt();
        let falloff = (1.0 - dist / self.radius).clamp(0.0, 1.0);
        if falloff <= 0.0 {
            return (x, y);
        }
        let angle = -self.strength * std::f64::consts::TAU * falloff;
        let (sin, cos) = angle.sin_cos();
        (0.5 + cos * dx - sin * dy, 0.5 + sin * dx + cos * dy)
    }
}

/// Parameter warpblur terhitung. `parr` dianggap vektor arah dan jarak
/// warp dalam piksel preset, `intensity` kekuatan blur 0..1, `scale`
/// skala pola, `stretch` regangan pola per sumbu, `evolution` dan
/// `seed` menggeser fase pola. Octaves, direction, offs, dan
/// screenSpace belum ditafsirkan.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WarpBlurParams {
    pub parr: [f64; 2],
    pub intensity: f64,
    pub scale: f64,
    pub stretch: [f64; 2],
    pub evolution: f64,
    pub seed: f64,
    pub single_axis: bool,
}

impl WarpBlurParams {
    pub fn from_effect(effect: &Effect, progress: f64) -> Self {
        Self {
            parr: effect.values_at("parr", progress, [0.0, 0.0]),
            intensity: effect.value_at("intensity", progress, 0.0).clamp(0.0, 1.0),
            scale: effect.value_at("scale", progress, 1.0),
            stretch: effect.values_at("stretch", progress, [1.0, 1.0]),
            evolution: effect.value_at("evolution", progress, 0.0),
            seed: effect.value_at("seed", progress, 0.0),
            single_axis: effect.bool_at("singleAxis", false),
        }
    }

    /// Geseran warp dalam piksel preset pada titik ternormalisasi
    /// (x, y) 0..1: pola sinusoidal mengikuti parr, diskalakan
    /// intensity. Tanpa intensity tidak ada geseran.
    pub fn offset(&self, x: f64, y: f64) -> (f64, f64) {
        if self.intensity <= 0.0 {
            return (0.0, 0.0);
        }
        let sx = if self.stretch[0].abs() < 1e-9 {
            1.0
        } else {
            self.stretch[0]
        };
        let sy = if self.stretch[1].abs() < 1e-9 {
            1.0
        } else {
            self.stretch[1]
        };
        let phase = std::f64::consts::TAU
            * (self.scale * ((x - 0.5) / sx + (y - 0.5) / sy) + self.evolution + self.seed);
        let wave = phase.sin();
        let dx = self.parr[0] * self.intensity * wave;
        let dy = self.parr[1] * self.intensity * wave;
        if self.single_axis {
            if self.parr[0].abs() >= self.parr[1].abs() {
                (dx, 0.0)
            } else {
                (0.0, dy)
            }
        } else {
            (dx, dy)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parser::parse_preset_xml;

    fn effect_from(xml_effect: &str) -> Effect {
        let xml = format!(
            r#"<scene title="Uji" width="100" height="100" totalTime="2000" fps="30">
                 <shape id="1" startTime="0" endTime="2000" fillType="media" fillImage="amproj:a.webp">
                   {xml_effect}
                 </shape>
               </scene>"#
        );
        let preset = parse_preset_xml(&xml).expect("preset valid");
        preset.layers[0].effects[0].clone()
    }

    #[test]
    fn tile_wrap_mirrors_and_repeats() {
        assert_eq!(wrap_axis(5.0, 10.0, true), 5.0);
        assert_eq!(wrap_axis(12.0, 10.0, true), 8.0);
        assert_eq!(wrap_axis(-3.0, 10.0, true), 3.0);
        assert_eq!(wrap_axis(12.0, 10.0, false), 2.0);
        assert_eq!(wrap_axis(-3.0, 10.0, false), 7.0);
        let tile = TileParams {
            scale: 1.0,
            phase: 0.0,
            mirror: true,
            angle_degrees: 0.0,
        };
        assert_eq!(tile.wrap(12.0, 5.0, 10.0, 10.0), (8.0, 5.0));
        // Scale 2 membuat ubin dua kali lebih besar: titik di luar rentang
        // ditarik masuk sebelum dibungkus.
        let big = TileParams { scale: 2.0, ..tile };
        assert_eq!(big.wrap(15.0, 5.0, 10.0, 10.0), (10.0, 5.0));
    }

    #[test]
    fn exposure_brightens_by_stops() {
        let neutral = apply_exposure([128.0, 64.0, 0.0], 0.0, 1.0, 0.0);
        assert!((neutral[0] - 128.0).abs() < 1e-9);
        // Satu stop menggandakan cahaya, 64 menjadi 128.
        let brighter = apply_exposure([64.0, 64.0, 64.0], 1.0, 1.0, 0.0);
        assert!((brighter[0] - 128.0).abs() < 1e-9);
        // Nilai besar dipotong ke 255, offset mengangkat hitam.
        let clipped = apply_exposure([200.0, 0.0, 0.0], 1.0, 1.0, 0.1);
        assert_eq!(clipped[0], 255.0);
        assert!((clipped[1] - 25.5).abs() < 1e-9);
    }

    #[test]
    fn oscillate_offset_follows_keyframes() {
        let effect = effect_from(
            r#"<effect id="com.alightcreative.effects.oscillate3" locallyApplied="false">
                 <property name="angle" type="float" value="90" />
                 <property name="freq" type="float" value="0.25" />
                 <property name="mag" type="float">
                   <kf t="0" v="65" /><kf t="1" v="0" />
                 </property>
                 <property name="phase" type="float" value="0" />
               </effect>"#,
        );
        // Seperempat siklus pada 1 detik: gelombang di puncak, arah 90
        // derajat berarti geseran vertikal penuh sebesar mag terinterpolasi.
        let (dx, dy) = oscillate_offset(&effect, 0.5, 1.0);
        assert!(dx.abs() < 1e-9, "dx {dx}");
        assert!((dy - 32.5).abs() < 1e-9, "dy {dy}");
        // Di awal layer gelombang nol, tidak ada geseran.
        let (dx, dy) = oscillate_offset(&effect, 0.0, 0.0);
        assert!(dx.abs() < 1e-9 && dy.abs() < 1e-9);
    }

    #[test]
    fn fade_alpha_ramps_in_and_out() {
        let effect = effect_from(
            r#"<effect id="com.alightcreative.effects.fade" locallyApplied="true">
                 <property name="inTime" type="float" value="1.4" />
                 <property name="outTime" type="float" value="0.5" />
               </effect>"#,
        );
        assert_eq!(fade_alpha(&effect, 0.0, 0.0, 2.0), 0.0);
        assert!((fade_alpha(&effect, 0.35, 0.7, 1.3) - 0.5).abs() < 1e-9);
        assert_eq!(fade_alpha(&effect, 0.7, 1.4, 0.6), 1.0);
        assert!((fade_alpha(&effect, 0.9, 1.8, 0.25) - 0.5).abs() < 1e-9);
    }

    #[test]
    fn interpreted_ids_cover_the_lugu_inventory() {
        for id in INTERPRETED_EFFECT_IDS {
            assert!(is_interpreted(id), "{id}");
        }
        assert_eq!(INTERPRETED_EFFECT_IDS.len(), 12);
        assert!(!is_interpreted("com.alightcreative.effects.unknown"));
        assert_eq!(short_name("com.alightcreative.effects.tile"), "tile");
    }

    #[test]
    fn motion_blur_params_and_sample_count() {
        let effect = effect_from(
            r#"<effect id="com.alightcreative.effects.motionblur4" locallyApplied="false">
                 <property name="tune" type="float" value="1" />
                 <property name="usePos" type="bool" value="true" />
                 <property name="useScale" type="bool" value="false" />
                 <property name="useAngle" type="bool" value="true" />
               </effect>"#,
        );
        let params = MotionBlurParams::from_effect(&effect, 0.0);
        assert_eq!(params.tune, 1.0);
        assert!(params.use_pos && !params.use_scale && params.use_angle);
        assert_eq!(motion_blur_samples(0.0), 1);
        assert_eq!(motion_blur_samples(1.9), 1);
        assert_eq!(motion_blur_samples(16.0), 2);
        assert_eq!(motion_blur_samples(500.0), 5);
    }

    #[test]
    fn lift_raises_black_point() {
        let lut = lift_lut(0.0);
        assert_eq!(lut[0], 0.0);
        assert_eq!(lut[255], 255.0);
        let lut = lift_lut(0.2);
        assert!((lut[0] - 51.0).abs() < 1e-9);
        assert!((lut[255] - 255.0).abs() < 1e-9);
    }

    #[test]
    fn shake_is_deterministic_and_bounded() {
        let effect = effect_from(
            r#"<effect id="com.alightcreative.effects.shake2" locallyApplied="false">
                 <property name="mag" type="float"><kf t="0" v="300" /><kf t="1" v="0" /></property>
                 <property name="freq" type="float" value="8.8" />
                 <property name="seed" type="float" value="0.25" />
                 <property name="angle" type="float" value="90" />
                 <property name="slack" type="float" value="0.25" />
               </effect>"#,
        );
        let first = shake_offset(&effect, 0.0, 0.1);
        assert_eq!(first, shake_offset(&effect, 0.0, 0.1));
        assert!(first.0.abs() <= 300.0 && first.1.abs() <= 300.0);
        assert!(first.0 != 0.0 || first.1 != 0.0);
        // Di akhir layer mag nol, tidak ada geseran.
        assert_eq!(shake_offset(&effect, 1.0, 0.5), (0.0, 0.0));
    }

    #[test]
    fn spin_and_flip_follow_parameters() {
        let spin = effect_from(
            r#"<effect id="com.alightcreative.effects.spin" locallyApplied="false">
                 <property name="rpm" type="float" value="10" />
               </effect>"#,
        );
        // 10 rpm berarti 60 derajat per detik.
        assert_eq!(spin_degrees(&spin, 0.0, 0.5), 30.0);
        let flip = effect_from(
            r#"<effect id="com.alightcreative.effects.flip3" locallyApplied="false">
                 <property name="angle" type="float" value="60" />
                 <property name="axis" type="float" value="287" />
               </effect>"#,
        );
        let (axis, scale) = flip_axis_scale(&flip, 0.0);
        assert_eq!(axis, 287.0);
        assert!((scale - 0.5).abs() < 1e-9);
    }

    #[test]
    fn wavewarp_and_swirl_displace_points() {
        let wave = effect_from(
            r#"<effect id="com.alightcreative.effects.wavewarp2" locallyApplied="false">
                 <property name="phase" type="float" value="0" />
                 <property name="a1d" type="float" value="0" />
                 <property name="m1" type="float" value="10" />
                 <property name="a2d" type="float" value="90" />
                 <property name="m2" type="float" value="0" />
               </effect>"#,
        );
        // Di tengah gelombang nol; seperempat bentang ke kanan puncaknya.
        assert_eq!(wavewarp_offset(&wave, 0.0, 0.5, 0.5), (0.0, 0.0));
        let (dx, dy) = wavewarp_offset(&wave, 0.0, 0.75, 0.5);
        assert!(dx.abs() < 1e-9 && (dy - 10.0).abs() < 1e-9, "{dx} {dy}");

        let swirl = effect_from(
            r#"<effect id="com.alightcreative.effects.swirl4" locallyApplied="false">
                 <property name="radius" type="float" value="0.8" />
                 <property name="strength" type="float" value="0.25" />
               </effect>"#,
        );
        // Tengah tidak bergerak, titik jauh di luar radius tidak berubah,
        // titik dekat tengah berputar seperempat putaran balik.
        assert_eq!(swirl_point(&swirl, 0.0, 0.5, 0.5), (0.5, 0.5));
        assert_eq!(swirl_point(&swirl, 0.0, 0.5, 1.5), (0.5, 1.5));
        let (x, y) = swirl_point(&swirl, 0.0, 0.5, 0.5);
        assert_eq!((x, y), (0.5, 0.5));
        let (x, y) = swirl_point(&swirl, 0.0, 0.6, 0.5);
        assert!((x - 0.5).abs() > 0.01 || (y - 0.5).abs() > 0.01);
    }

    #[test]
    fn warpblur_offset_follows_parr_and_intensity() {
        let effect = effect_from(
            r#"<effect id="com.alightcreative.effects.warpblur" locallyApplied="false">
                 <property name="parr" type="vec2"><kf t="0" v="0,0" /><kf t="1" v="0,380" /></property>
                 <property name="intensity" type="float" value="0.15" />
                 <property name="scale" type="float" value="0.6" />
                 <property name="stretch" type="vec2" value="1.5,1" />
                 <property name="singleAxis" type="bool" value="true" />
               </effect>"#,
        );
        let params = WarpBlurParams::from_effect(&effect, 1.0);
        assert_eq!(params.parr, [0.0, 380.0]);
        assert_eq!(params.stretch, [1.5, 1.0]);
        let (dx, dy) = params.offset(0.5, 0.75);
        assert_eq!(dx, 0.0, "singleAxis menahan sumbu x");
        assert!(dy.abs() <= 380.0 * 0.15);
        let zero = WarpBlurParams {
            intensity: 0.0,
            ..params
        };
        assert_eq!(zero.offset(0.5, 0.75), (0.0, 0.0));
    }
}

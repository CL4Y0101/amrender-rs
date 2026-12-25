//! Penafsiran efek Alight Motion yang paling sering dipakai.
//!
//! Inventaris preset nyata Vynz Lugu v3 (24 Desember 2026) memuat 163
//! elemen efek: tile 39, oscillate3 38, exposure 38, motionblur4 38, dan
//! sisanya masing-masing 1 sampai 2. Renderer CPU menafsirkan kedua belas
//! jenis itu sebagai pendekatan: tile, oscillate3, exposure, fade,
//! motionblur4 (sampel subframe temporal di crate::render), lift,
//! wavewarp2, flip3, shake2, spin, swirl4, dan warpblur. Preset uji
//! Pak Ko Di (24 Desember 2026) menambah motionblur versi lama (1, 2, 3),
//! gaussianblur, circularripple2, fourcolorgradient, wipe2,
//! pixelate2, transform, lumakey versi 1 sampai 3, dan swing
//! versi 1 dan 2, sehingga seluruh efek preset itu tertafsirkan. Semantik
//! parameternya adalah pendekatan yang dicatat di docs/format-notes.md,
//! bukan kesamaan hasil dengan Alight Motion. Efek lain dilaporkan jelas
//! di output render, bukan diam-diam diabaikan.

use crate::model::Effect;

/// ID efek yang ditafsirkan renderer tahap ini.
pub const INTERPRETED_EFFECT_IDS: [&str; 70] = [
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
    "com.alightcreative.effects.motionblur",
    "com.alightcreative.effects.motionblur2",
    "com.alightcreative.effects.motionblur3",
    "com.alightcreative.effects.gaussianblur",
    "com.alightcreative.effects.circularripple2",
    "com.alightcreative.fourcolorgradient",
    "com.alightcreative.effects.wipe2",
    "com.alightcreative.effects.pixelate2",
    "com.alightcreative.effects.transform",
    "com.alightcreative.effects.lumakey",
    "com.alightcreative.effects.lumakey2",
    "com.alightcreative.effects.lumakey3",
    "com.alightcreative.effects.swing",
    "com.alightcreative.effects.swing2",
    "com.alightcreative.effects.oscillate",
    "com.alightcreative.effects.randomdisplace",
    "com.alightcreative.effects.hueshift",
    "com.alightcreative.effects.satvib",
    "com.alightcreative.solidcolor",
    "com.alightcreative.effects.zoomblur3",
    "com.alightcreative.effects.lensblur2",
    "com.alightcreative.effects.sharpen",
    "com.alightcreative.effects.mirror",
    "com.alightcreative.effects.dblur",
    "com.alightcreative.glow",
    "com.alightcreative.inner-glow",
    "com.alightcreative.effects.darkglow",
    "com.alightcreative.effects.chromaticzoomblur",
    "com.alightcreative.effects.chromaticvortexblur",
    "com.alightcreative.effects.vortexblur",
    "com.alightcreative.effects.zoomblur",
    "com.alightcreative.effects.zoomblur2",
    "com.alightcreative.effects.lensblur",
    "com.alightcreative.effects.boxblur",
    "com.alightcreative.effects.boxblur2",
    "com.alightcreative.effects.boxblur3",
    "com.alightcreative.effects.fastboxblur",
    "com.alightcreative.effects.rgbsep",
    "com.alightcreative.effects.vignette",
    "com.alightcreative.effects.brightcont",
    "com.alightcreative.effects.brightcont2",
    "com.alightcreative.effects.coloradj",
    "com.alightcreative.effects.invert",
    "com.alightcreative.effects.posterize",
    "com.alightcreative.effects.blink",
    "com.alightcreative.effects.blink2",
    "com.alightcreative.effects.flicker",
    "com.alightcreative.effects.flicker2",
    "com.alightcreative.effects.oscillate2",
    "com.alightcreative.effects.shake",
    "com.alightcreative.effects.swirl",
    "com.alightcreative.effects.swirl2",
    "com.alightcreative.effects.swirl3",
    "com.alightcreative.effects.wavewarp",
    "com.alightcreative.effects.wipe",
    "com.alightcreative.effects.turbulentdisplace",
    "com.alightcreative.effects.turbulentdisplace2",
    "com.alightcreative.effects.turbulentdisplace3",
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
    let cycle = (freq * elapsed_seconds + phase).rem_euclid(1.0);
    let wave = if effect.value_at("type", progress, 0.0).round() == 1.0 {
        1.0 - 4.0 * (cycle - 0.5).abs()
    } else {
        (std::f64::consts::TAU * cycle).sin()
    };
    let radians = angle.to_radians();
    (mag * wave * radians.cos(), mag * wave * radians.sin())
}

/// Random Displacement sebagai translasi derau deterministik. Metadata APK
/// membuktikan mag/evolution/seed/scatter, tetapi rumus native tidak terbuka.
/// PENDEKATAN: dua sinus tak sefrekuensi memberi gerak halus dan stabil.
pub fn random_displace_offset(effect: &Effect, progress: f64, elapsed_seconds: f64) -> (f64, f64) {
    let mag = effect.value_at("mag", progress, 50.0);
    let evolution = effect.value_at("evolution", progress, 0.0);
    let seed = effect.value_at("seed", progress, 0.0);
    let scatter = effect.value_at("scatter", progress, 0.5).clamp(0.0, 1.0);
    let t = elapsed_seconds + evolution + seed * 17.371;
    let x = (t * 1.731).sin() * 0.65 + (t * 3.117 + 1.7).sin() * 0.35;
    let y = (t * 1.379 + 2.3).sin() * 0.65 + (t * 2.719).sin() * 0.35;
    (mag * x, mag * y * scatter)
}

/// Rotasi hue matriks YIQ umum, hue dalam derajat. Nilai RGB 0..255.
pub fn hue_shift(color: [f64; 3], degrees: f64) -> [f64; 3] {
    let [r, g, b] = color.map(|v| v / 255.0);
    let y = 0.299 * r + 0.587 * g + 0.114 * b;
    let i = 0.596 * r - 0.274 * g - 0.322 * b;
    let q = 0.211 * r - 0.523 * g + 0.312 * b;
    let (sin, cos) = degrees.to_radians().sin_cos();
    // Tanda dipilih supaya hue positif bergerak merah -> hijau -> biru
    // seperti roda warna HSL biasa.
    let (i2, q2) = (i * cos + q * sin, -i * sin + q * cos);
    [
        y + 0.956 * i2 + 0.621 * q2,
        y - 0.272 * i2 - 0.647 * q2,
        y - 1.106 * i2 + 1.703 * q2,
    ]
    .map(|v| (v * 255.0).clamp(0.0, 255.0))
}

/// PENDEKATAN saturation/vibrance: saturation menggeser semua warna dari
/// luminansi, vibrance lebih kuat pada warna yang belum jenuh.
pub fn saturation_vibrance(color: [f64; 3], saturation: f64, vibrance: f64) -> [f64; 3] {
    let lum = 0.299 * color[0] + 0.587 * color[1] + 0.114 * color[2];
    let max = color[0].max(color[1]).max(color[2]);
    let min = color[0].min(color[1]).min(color[2]);
    let chroma = (max - min) / 255.0;
    let factor = (1.0 + saturation + (vibrance - 1.0) * (1.0 - chroma)).max(0.0);
    color.map(|channel| (lum + (channel - lum) * factor).clamp(0.0, 255.0))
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
    let freq = effect.value_at("freq", progress, effect.value_at("speed", progress, 0.0));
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

/// Zoom blur radial. Parameter center/strength/adaptive terkonfirmasi dari
/// metadata APK; kernel shader persis belum terbukti, jadi ini pendekatan.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ZoomBlurParams {
    pub center: [f64; 2],
    pub strength: f64,
    pub adaptive: bool,
}

impl ZoomBlurParams {
    pub fn from_effect(effect: &Effect, progress: f64) -> Self {
        Self {
            center: effect.values_at("centerPoint", progress, [0.5, 0.5]),
            strength: effect.value_at("strength", progress, 0.15),
            adaptive: effect.bool_at("adaptive", true),
        }
    }
}

/// Parameter wavewarp2 terhitung. Definisi resmi (bedah APK,
/// berkas definisi efek di assets, dibaca sebagai deskripsi
/// perilaku tanpa menyalin shader): m1 adalah spacing alias
/// frekuensi ruang gelombang (bawaan 20), m2 magnitude alias
/// amplitudo geseran dalam persen koordinat ternormalisasi
/// (bawaan 4), a1d arah rambat gelombang, a2d sudut warp relatif
/// terhadap a1d jadi arah geseran mutlaknya a1d+a2d, phase fase
/// siklus. Koordinat st adalah layerNorm (0..1 di dalam layer)
/// atau screenNorm bila screenSpace, dengan sumbu y ke atas.
/// Proyeksi st ke arah rambat dikali m1 menjadi argumen sinus,
/// dan titik sampel digeser sepanjang arah warp sebesar
/// m2/100 kali sinus itu, dilemahkan damping dan dampingSpace
/// terhadap dampingOrigin. Tafsiran lama (m1 amplitudo piksel,
/// m2 gelombang kedua, periode satu bentang) terbukti salah dari
/// pengukuran preset Pak Ko Di: mematikan wavewarp justru
/// menurunkan MAE lawan hasil web.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WavewarpParams {
    pub phase: f64,
    pub a1_degrees: f64,
    pub a2_degrees: f64,
    pub spacing: f64,
    pub magnitude: f64,
    pub damping: f64,
    pub damping_space: f64,
    pub damping_origin: f64,
    pub screen_space: bool,
}

impl WavewarpParams {
    pub fn from_effect(effect: &Effect, progress: f64) -> Self {
        let a1 = effect.value_at("a1d", progress, 0.0);
        Self {
            phase: effect.value_at("phase", progress, 0.0),
            a1_degrees: a1,
            a2_degrees: a1 + effect.value_at("a2d", progress, 90.0),
            spacing: effect.value_at("m1", progress, 20.0),
            magnitude: effect.value_at("m2", progress, 4.0),
            damping: effect.value_at("damping", progress, 0.0),
            damping_space: effect.value_at("dampingSpace", progress, 0.0),
            damping_origin: effect.value_at("dampingOrigin", progress, 0.5),
            screen_space: effect.bool_at("screenSpace", false),
        }
    }

    /// Geseran titik sampel dalam koordinat ternormalisasi layar
    /// (x kanan, y ke atas) untuk titik st layerNorm/screenNorm
    /// 0..1 sumbu y ke atas. Titik sampel adalah posisi layar
    /// ternormalisasi ditambah geseran ini.
    pub fn offset(&self, st_x: f64, st_y: f64) -> (f64, f64) {
        if self.magnitude == 0.0 {
            return (0.0, 0.0);
        }
        let damp_factor = |amount: f64, distance: f64| -> f64 {
            let clamped = (distance - self.damping_origin).abs().clamp(0.0, 1.0);
            if amount < 0.0 {
                1.0 - clamped * (-amount)
            } else if amount > 0.0 {
                1.0 - (1.0 - clamped) * amount
            } else {
                1.0
            }
        };
        let a1 = self.a1_degrees.to_radians();
        let (sin1, cos1) = a1.sin_cos();
        // Arah rambat dalam koordinat y ke atas.
        let raw_p = st_x * cos1 - st_y * sin1;
        let space = self.spacing * damp_factor(self.damping_space, raw_p);
        let p = raw_p * space;
        let damp = damp_factor(self.damping, raw_p.abs());
        let a2 = self.a2_degrees.to_radians();
        let (sin2, cos2) = a2.sin_cos();
        let amount = self.magnitude * damp / 100.0 * (p + self.phase * std::f64::consts::TAU).sin();
        (cos2 * amount, -sin2 * amount)
    }
}

/// Geseran wavewarp2 ternormalisasi pada titik st 0..1 sumbu y ke
/// atas, untuk pengujian dan pemakai sederhana.
pub fn wavewarp_offset(effect: &Effect, progress: f64, x: f64, y: f64) -> (f64, f64) {
    WavewarpParams::from_effect(effect, progress).offset(x, y)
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

/// Parameter gaussianblur terhitung. Definisi resmi (bedah APK,
/// deskripsi perilaku): strength bawaan 0,15 rentang 0..2, pass
/// horizontal dan vertikal pada buffer downsample 2. Ukuran
/// kernel per sisi adalah strength/2 * 1,14/12 * panjang diagonal
/// ukuran preview dalam piksel buffer downsample, dan sigma
/// kernel itu adalah kernel dibagi 2,146. Di output sigma-nya
/// dua kali sigma buffer. Blur-nya sendiri pendekatan Gaussian
/// baku tiga box blur di crate::render. PENDEKATAN: ukuran
/// preview dianggap ukuran output.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GaussianBlurParams {
    pub strength: f64,
}

impl GaussianBlurParams {
    pub fn from_effect(effect: &Effect, progress: f64) -> Self {
        Self {
            strength: effect.value_at("strength", progress, 0.15).clamp(0.0, 2.0),
        }
    }

    /// Sigma blur dalam piksel output untuk output width x height,
    /// mengikuti rumus kernel definisi resmi di atas.
    pub fn sigma(&self, width: f64, height: f64) -> f64 {
        let diagonal = (width * width + height * height).sqrt();
        let kernel = self.strength / 2.0 * 1.14 / 12.0 * diagonal;
        kernel / 2.14596602 * 2.0
    }
}

/// Parameter circularripple2 terhitung. Definisi resmi (bedah
/// APK, deskripsi perilaku): centerPoint bawaan titik asal,
/// frequency bawaan 20, strength bawaan 0,025, phase 0, radius
/// bawaan 0,3, feather bawaan 0,1. Koordinat layar ternormalisasi
/// digeser relatif tengah layer dikurangi centerPoint per seribu
/// dengan x terbalik, sumbu y diskalakan rasio aspek layar,
/// jarak radialnya menentukan redaman smoothstep antara radius
/// dalam dan luar selebar radius*feather/2 di kedua sisi radius.
/// Geseran sampel radial sebesar setengah strength kali sinus
/// jarak kali frequency siklus ditambah phase siklus, dikali
/// redaman, lalu sumbu y dikembalikan dari skala aspek.
/// PENDEKATAN: tengah layer dianggap tengah kanvas, dan sumbu y
/// ternormalisasi dianggap ke atas seperti koordinat GL.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CircularRippleParams {
    pub center: [f64; 2],
    pub frequency: f64,
    pub radius: f64,
    pub strength: f64,
    pub phase: f64,
    pub feather: f64,
}

impl CircularRippleParams {
    pub fn from_effect(effect: &Effect, progress: f64) -> Self {
        Self {
            center: effect.values_at("centerPoint", progress, [0.0, 0.0]),
            frequency: effect.value_at("frequency", progress, 20.0),
            radius: effect.value_at("radius", progress, 0.3).max(0.0),
            strength: effect.value_at("strength", progress, 0.025),
            phase: effect.value_at("phase", progress, 0.0),
            feather: effect.value_at("feather", progress, 0.1).max(1e-6),
        }
    }

    /// Geseran titik sampel dalam piksel output (x kanan, y ke
    /// bawah) untuk piksel tujuan (x, y): titik sampel adalah
    /// piksel tujuan ditambah geseran ini. Nol di pusat persis
    /// dan di luar radius luar.
    pub fn displacement(&self, x: f64, y: f64, width: f64, height: f64) -> (f64, f64) {
        if self.strength == 0.0 || width <= 0.0 || height <= 0.0 {
            return (0.0, 0.0);
        }
        let aspect = height / width;
        // Koordinat ternormalisasi sumbu y ke atas relatif tengah
        // layer, digeser centerPoint per seribu x terbalik.
        let qx = x / width - 0.5 - self.center[0] / 1000.0;
        let qy = ((1.0 - y / height) - 0.5 + self.center[1] / 1000.0) * aspect;
        let dist = (qx * qx + qy * qy).sqrt();
        let feather_size = self.radius * 0.5 * self.feather;
        let inner = (self.radius - feather_size).max(0.0);
        let outer = (self.radius + feather_size).max(inner + 0.00001);
        if dist < 1e-9 || dist >= outer {
            return (0.0, 0.0);
        }
        let t = ((outer - dist) / (outer - inner)).clamp(0.0, 1.0);
        let damping = t * t * (3.0 - 2.0 * t);
        let wave = (std::f64::consts::TAU * (dist * self.frequency + self.phase)).sin();
        let magnitude = wave * self.strength / 2.0 * damping;
        let offset_x = magnitude * qx / dist;
        let offset_y = magnitude * qy / dist;
        // Kembali ke piksel output y ke bawah: x kali lebar, y
        // ternormalisasi dibagi aspek lalu kali tinggi dan dibalik
        // tandanya, yang menyederhanakan jadi kali lebar.
        (offset_x * width, -offset_y * width)
    }
}

/// Warna properti efek format #aarrggbb atau #rrggbb menjadi
/// (alpha 0..1, RGB 0..255). None bila formatnya tidak dikenal.
fn parse_effect_color(raw: &str) -> Option<(f64, [f64; 3])> {
    let hex = raw.trim().strip_prefix('#')?;
    let value = u32::from_str_radix(hex, 16).ok()?;
    match hex.len() {
        8 => Some((
            ((value >> 24) & 0xff) as f64 / 255.0,
            [
                ((value >> 16) & 0xff) as f64,
                ((value >> 8) & 0xff) as f64,
                (value & 0xff) as f64,
            ],
        )),
        6 => Some((
            1.0,
            [
                ((value >> 16) & 0xff) as f64,
                ((value >> 8) & 0xff) as f64,
                (value & 0xff) as f64,
            ],
        )),
        _ => None,
    }
}

/// Parameter fourcolorgradient terhitung. Definisi resmi (bedah APK):
/// empat warna dengan posisi offset1 (0,-500), offset2 (500,-500),
/// offset3 (500,0), offset4 (0,0) sebagai bawaan, blend bawaan 1
/// rentang 0,25..2, alpha bawaan 0,75, blendMode 0 normal, 1 multiply,
/// 2 screen. Perilaku definisi resminya: posisi warna dipetakan ke
/// koordinat layerNorm dengan x dibagi 500 dan y dibalik lalu dibagi
/// 500, jadi offset bawaan adalah empat sudut layer. Tiap warna
/// berbobot smoothstep dari satu dikurangi jarak layerNorm ke posisinya,
/// pembilang memakai bobot berpangkat 1/blend sedangkan penyebut jumlah
/// bobot tanpa pangkat. Hasilnya dicampur ke warna dasar sebesar alpha
/// mengikuti blendMode. Dither sub-level definisi resmi tidak ditiru.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FourColorGradientParams {
    pub colors: [(f64, [f64; 3]); 4],
    pub offsets: [[f64; 2]; 4],
    pub blend: f64,
    pub alpha: f64,
    pub blend_mode: i32,
}

impl FourColorGradientParams {
    pub fn from_effect(effect: &Effect, progress: f64) -> Self {
        let color = |name: &str, default: &str| {
            effect
                .property(name)
                .and_then(|p| p.raw_value.as_deref())
                .and_then(parse_effect_color)
                .unwrap_or_else(|| parse_effect_color(default).expect("warna bawaan valid"))
        };
        Self {
            colors: [
                color("color1", "#ffff0000"),
                color("color2", "#ff00ff00"),
                color("color3", "#ff0000ff"),
                color("color4", "#ffff00ff"),
            ],
            offsets: [
                effect.values_at("offset1", progress, [0.0, -500.0]),
                effect.values_at("offset2", progress, [500.0, -500.0]),
                effect.values_at("offset3", progress, [500.0, 0.0]),
                effect.values_at("offset4", progress, [0.0, 0.0]),
            ],
            blend: effect.value_at("blend", progress, 1.0).clamp(0.25, 2.0),
            alpha: effect.value_at("alpha", progress, 0.75).clamp(0.0, 1.0),
            blend_mode: effect.value_at("blendMode", progress, 0.0).round() as i32,
        }
    }

    /// Warna gradien murni pada titik layerNorm (u, v), dengan (0,0)
    /// dan (1,1) sudut berlawanan layer dan sumbu v ke atas, sebelum
    /// dicampur ke warna dasar. Titik di luar 0..1 tetap dihitung apa
    /// adanya karena pass tile dapat menggambar melewati batas layer.
    pub fn gradient_at(&self, u: f64, v: f64) -> [f64; 3] {
        let mut sum = [0.0; 3];
        let mut weight_sum = 0.0;
        for (index, (color_alpha, color)) in self.colors.iter().enumerate() {
            let pos_x = self.offsets[index][0] / 500.0;
            let pos_y = -self.offsets[index][1] / 500.0;
            let distance = ((u - pos_x).powi(2) + (v - pos_y).powi(2)).sqrt();
            let falloff = (1.0 - distance).clamp(0.0, 1.0);
            let weight = falloff * falloff * (3.0 - 2.0 * falloff);
            let powered = weight.powf(1.0 / self.blend);
            for c in 0..3 {
                sum[c] += color[c] * color_alpha * powered;
            }
            weight_sum += weight;
        }
        if weight_sum <= 0.0 {
            return [0.0; 3];
        }
        sum.map(|channel| channel / weight_sum)
    }

    /// Terapkan gradien ke warna dasar layer pada titik layerNorm:
    /// blendMode menentukan campuran gradien melawan dasar (normal
    /// mengganti, multiply mengalikan, screen mencerahkan), lalu
    /// hasilnya dicampur ke dasar sebesar alpha.
    pub fn apply(&self, base: [f64; 3], u: f64, v: f64) -> [f64; 3] {
        let gradient = self.gradient_at(u, v);
        let blended = match self.blend_mode {
            1 => [
                base[0] * gradient[0] / 255.0,
                base[1] * gradient[1] / 255.0,
                base[2] * gradient[2] / 255.0,
            ],
            2 => [
                255.0 - (255.0 - base[0]) * (255.0 - gradient[0]) / 255.0,
                255.0 - (255.0 - base[1]) * (255.0 - gradient[1]) / 255.0,
                255.0 - (255.0 - base[2]) * (255.0 - gradient[2]) / 255.0,
            ],
            _ => gradient,
        };
        [
            base[0] * (1.0 - self.alpha) + blended[0] * self.alpha,
            base[1] * (1.0 - self.alpha) + blended[1] * self.alpha,
            base[2] * (1.0 - self.alpha) + blended[2] * self.alpha,
        ]
    }
}

/// Parameter wipe2 terhitung. Definisi resmi (bedah APK): kategori
/// matte, parameter start, end, angle, feather. Preset Pak Ko Di
/// memakai lima layer media yang sama, masing-masing wipe2 angle 90,
/// feather 0, dan pita start/end berurutan 0..0,2 sampai 0,8..1 yang
/// mulai bergantian, jadi wipe ditafsirkan sebagai mask alpha pita:
/// titik kanvas ternormalisasi diproyeksikan ke arah angle (0 derajat
/// sumbu x, 90 derajat sumbu y ke bawah), dan alpha penuh hanya di
/// antara start dan end, dengan feather melembutkan kedua tepi
/// selebar feather memakai smoothstep. PENDEKATAN: tanda arah angle
/// dan ruang koordinat persisnya (kanvas lawan layer) belum
/// terverifikasi terhadap shader aslinya.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WipeParams {
    pub start: f64,
    pub end: f64,
    pub angle_degrees: f64,
    pub feather: f64,
}

impl WipeParams {
    pub fn from_effect(effect: &Effect, progress: f64) -> Self {
        Self {
            start: effect.value_at("start", progress, 0.0),
            end: effect.value_at("end", progress, 1.0),
            angle_degrees: effect.value_at("angle", progress, 0.0),
            feather: effect.value_at("feather", progress, 0.0).max(0.0),
        }
    }

    /// Pengali alpha wipe pada titik output (x, y) dari kanvas
    /// width x height: 1 di dalam pita start..end sepanjang arah
    /// angle, 0 di luarnya, bertransisi smoothstep selebar feather.
    pub fn alpha_at(&self, x: f64, y: f64, width: f64, height: f64) -> f64 {
        if width <= 0.0 || height <= 0.0 {
            return 0.0;
        }
        let radians = self.angle_degrees.to_radians();
        let (sin, cos) = radians.sin_cos();
        // Proyeksi titik ternormalisasi mengelilingi tengah ke arah
        // angle, digeser supaya bentang kanvas kira-kira 0..1.
        let u = 0.5 + (x / width - 0.5) * cos + (y / height - 0.5) * sin;
        let edge = |value: f64, at: f64, rising: bool| -> f64 {
            if self.feather <= 1e-9 {
                let inside = if rising { value >= at } else { value <= at };
                return if inside { 1.0 } else { 0.0 };
            }
            let t = if rising {
                (value - (at - self.feather)) / (2.0 * self.feather)
            } else {
                ((at + self.feather) - value) / (2.0 * self.feather)
            }
            .clamp(0.0, 1.0);
            t * t * (3.0 - 2.0 * t)
        };
        edge(u, self.start, true) * edge(u, self.end, false)
    }
}

/// Parameter pixelate2 terhitung. Definisi resmi (bedah APK,
/// berkas definisi efek di assets, dibaca sebagai deskripsi
/// perilaku tanpa menyalin shader): kategori distort, parameter
/// size, stretch, offset, angle, vignette, screenSpace, threshold,
/// saturation, input konten elemen. Perilaku per pikselnya:
/// - Sel sebesar size kali stretch dalam piksel preset, jadi di
///   output selnya size kali rasio output kali stretch. Kisi sel
///   berpusat di tengah layer bila screenSpace false, di asal
///   layar bila true, diputar angle, digeser offset per seribu
///   koordinat ternormalisasi. Titik yang disampel adalah titik
///   kisi hasil rumus definisinya, bergeser setengah sel dari
///   tengah sel geometris.
/// - vignette bukan kekuatan campuran: hasil dicampur ke arah
///   warna pangkat tiga (menggelap, dijepit 0,9) dan alpha pangkat
///   tiga, sebesar vignette kali jarak ternormalisasi dari sudut
///   sel, hanya bila size di atas 1,5. Inilah grid gelap halus
///   pada hasil web preset Pak Ko Di.
/// - threshold adalah ambang alpha hasil sampel: alpha di bawah
///   threshold membuat piksel transparan, bukan ambang luminansi.
/// - saturation di atas nol menskalakan warna premultiplied dan
///   alpha sebesar max(alpha, saturation)/alpha.
/// PENDEKATAN: tengah layer dianggap tengah kanvas, tanda putaran
/// angle mengikuti konvensi koordinat output.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PixelateParams {
    pub size: f64,
    pub stretch: [f64; 2],
    pub offset: [f64; 2],
    pub angle_degrees: f64,
    pub vignette: f64,
    pub screen_space: bool,
    pub threshold: f64,
    pub saturation: f64,
}

impl PixelateParams {
    pub fn from_effect(effect: &Effect, progress: f64) -> Self {
        Self {
            size: effect.value_at("size", progress, 10.0).max(0.0),
            stretch: effect.values_at("stretch", progress, [1.0, 1.0]),
            offset: effect.values_at("offset", progress, [0.0, 0.0]),
            angle_degrees: effect.value_at("angle", progress, 0.0),
            vignette: effect.value_at("vignette", progress, 0.0).clamp(0.0, 1.0),
            screen_space: effect.bool_at("screenSpace", false),
            threshold: effect.value_at("threshold", progress, 0.0).clamp(0.0, 1.0),
            saturation: effect.value_at("saturation", progress, 0.0).clamp(0.0, 1.0),
        }
    }

    /// Titik sumber yang disampel untuk piksel tujuan (x, y) dan
    /// faktor jarak vignette-nya, mengikuti rumus definisi resmi:
    /// koordinat relatif tengah layer (atau asal layar), diputar
    /// angle, digeser offset, posisi dalam sel dihitung modulo
    /// ukuran sel, lalu titik sampel digeser balik dari posisi
    /// dalam sel itu. Faktor vignette adalah smoothstep jarak
    /// posisi dalam sel ternormalisasi dari sudut sel.
    pub fn sample_point(
        &self,
        x: f64,
        y: f64,
        width: f64,
        height: f64,
        ratio_x: f64,
        ratio_y: f64,
    ) -> ((f64, f64), f64) {
        let cell_x = (self.size * ratio_x * self.stretch[0].abs()).max(1.0);
        let cell_y = (self.size * ratio_y * self.stretch[1].abs()).max(1.0);
        let (cx, cy) = if self.screen_space {
            (0.0, 0.0)
        } else {
            (width / 2.0, height / 2.0)
        };
        let radians = self.angle_degrees.to_radians();
        let (sin, cos) = radians.sin_cos();
        // Putaran matriks definisi: (c*x + s*y, -s*x + c*y).
        let rotate = |px: f64, py: f64, s: f64| (cos * px + s * sin * py, -s * sin * px + cos * py);
        let (dx, dy) = (x - cx, y - cy);
        let (mut st_x, mut st_y) = rotate(dx, dy, 1.0);
        st_x -= self.offset[0] / 1000.0 * width;
        st_y -= self.offset[1] / 1000.0 * height;
        let mut pos_x = st_x.rem_euclid(cell_x) - cell_x / 2.0;
        let mut pos_y = st_y.rem_euclid(cell_y) - cell_y / 2.0;
        let (rx, ry) = rotate(pos_x, pos_y, -1.0);
        pos_x = rx + cell_x / 2.0;
        pos_y = ry + cell_y / 2.0;
        let sample = (x - pos_x + cell_x / 2.0, y - pos_y + cell_y / 2.0);
        let dist_x = pos_x / cell_x - 0.5;
        let dist_y = pos_y / cell_y - 0.5;
        let dist = (dist_x * dist_x + dist_y * dist_y).sqrt().clamp(0.0, 1.0);
        let vignette_factor = dist * dist * (3.0 - 2.0 * dist);
        (sample, vignette_factor)
    }
}

/// Parameter transform terhitung. Definisi resmi (bedah APK):
/// kategori transform, parameter scale, angle, offset, maskToLayer,
/// alpha, fill, sample. Preset Pak Ko Di memakai scale berkeyframe
/// 1 ke 1,7, angle 0, maskToLayer false, alpha 1, fill 0, sample 1
/// pada shape penyesuaian comp, jadi efek ini men-zoom komposisi di
/// bawahnya. Definisi resmi (bedah APK, deskripsi perilaku):
/// koordinat layer dinormalisasi, digeser offset per lima ratus
/// dengan sumbu y terbalik, dipusatkan, aspek layer diterapkan,
/// diputar -angle, dibagi scale. Hasilnya warna sampel kali alpha;
/// bila fill di atas nol, warna asal kali fill dikompositkan di
/// bawah hasil itu; maskToLayer mengalikan hasil dengan alpha
/// asal sebelum komposit fill. sample 0 tetangga terdekat, 1
/// bilinear. PENDEKATAN: tengah layer dianggap tengah kanvas dan
/// offset diskalakan ke dimensi output.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TransformEffectParams {
    pub scale: f64,
    pub angle_degrees: f64,
    pub offset: [f64; 2],
    pub mask_to_layer: bool,
    pub alpha: f64,
    pub fill: f64,
    pub sample: i32,
}

impl TransformEffectParams {
    pub fn from_effect(effect: &Effect, progress: f64) -> Self {
        Self {
            scale: effect.value_at("scale", progress, 1.0),
            angle_degrees: effect.value_at("angle", progress, 0.0),
            offset: effect.values_at("offset", progress, [0.0, 0.0]),
            mask_to_layer: effect.bool_at("maskToLayer", false),
            alpha: effect.value_at("alpha", progress, 1.0).clamp(0.0, 1.0),
            fill: effect.value_at("fill", progress, 0.0).clamp(0.0, 1.0),
            sample: effect.value_at("sample", progress, 1.0).round() as i32,
        }
    }

    /// Titik sumber untuk piksel tujuan (x, y): geser balik offset,
    /// putar balik -angle mengelilingi tengah, lalu bagi scale,
    /// supaya scale di atas 1 memperbesar gambar.
    pub fn source_point(
        &self,
        x: f64,
        y: f64,
        width: f64,
        height: f64,
        ratio_x: f64,
        ratio_y: f64,
    ) -> (f64, f64) {
        let (cx, cy) = (width / 2.0, height / 2.0);
        let _ = (ratio_x, ratio_y);
        let dx = x - cx - self.offset[0] / 500.0 * width;
        let dy = y - cy + self.offset[1] / 500.0 * height;
        let radians = (-self.angle_degrees).to_radians();
        let (sin, cos) = radians.sin_cos();
        let scale = if self.scale.abs() < 1e-9 {
            1.0
        } else {
            self.scale
        };
        (
            cx + (cos * dx - sin * dy) / scale,
            cy + (sin * dx + cos * dy) / scale,
        )
    }
}

/// Parameter lumakey terhitung. Definisi resmi (bedah APK, berkas
/// definisi efek di assets): kategori matte; lumakey3 dan lumakey2
/// berparameter lowThreshold, highThreshold, feather, invert,
/// weighted, sedangkan lumakey versi pertama berparameter threshold,
/// feather, invert. Rumus alpha per versi dibaca dari definisi
/// resminya sebagai deskripsi perilaku (shader tidak disalin):
/// - lumakey3: luminansi adalah dot warna dengan bobot Rec.709 bila
///   weighted, atau bobot seragam sepertiga bila tidak. Transisi
///   bawah adalah smoothstep selebar feather yang ujung atasnya
///   lowThreshold*(1+feather)-0,001, jadi seluruh pita transisi
///   bergeser naik sebesar lowThreshold*feather dari tafsiran lama
///   [low-feather, low]. Transisi atas cerminannya: smoothstep
///   terbalik selebar feather yang ujung bawahnya
///   highThreshold*(1+feather)-feather+0,001. Pergeseran ini yang
///   menjelaskan sisa selisih detik 0,5 preset Pak Ko Di: ambang
///   efektif web sekitar 0,03 di atas tafsiran lama.
/// - lumakey2: luminansi adalah panjang vektor warna berbobot
///   (Rec.709 atau seragam), transisi smoothstep selebar feather
///   berpusat di tiap ambang dan dijepit ke 0..1.
/// - lumakey versi pertama: alpha smoothstep selebar feather
///   berpusat di threshold atas panjang vektor warna mentah.
/// Invert membalik alpha hasil di semua versi.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LumakeyParams {
    pub version: u8,
    pub low_threshold: f64,
    pub high_threshold: f64,
    pub feather: f64,
    pub invert: bool,
    pub weighted: bool,
}

impl LumakeyParams {
    pub fn from_effect(effect: &Effect, progress: f64) -> Self {
        let version = if effect.id.ends_with("lumakey3") {
            3
        } else if effect.id.ends_with("lumakey2") {
            2
        } else {
            1
        };
        // Versi pertama hanya punya satu threshold: dianggap ambang
        // bawah dengan ambang atas penuh.
        let low = effect.value_at(
            "lowThreshold",
            progress,
            effect.value_at("threshold", progress, 0.0),
        );
        Self {
            version,
            low_threshold: low,
            high_threshold: effect.value_at("highThreshold", progress, 1.0),
            feather: effect.value_at("feather", progress, 0.0).max(0.0),
            invert: effect.bool_at("invert", false),
            weighted: effect.bool_at("weighted", true),
        }
    }

    /// Luminansi ternormalisasi satu warna RGB 0..255 menurut versi
    /// efeknya. Versi 3 memakai dot bobot Rec.709 atau seragam,
    /// versi 2 panjang vektor berbobot yang sama, versi 1 panjang
    /// vektor warna mentah.
    pub fn luma(&self, color: [f64; 3]) -> f64 {
        let rgb = color.map(|channel| (channel / 255.0).clamp(0.0, 1.0));
        let weights = if self.weighted {
            [0.2126, 0.7152, 0.0722]
        } else {
            [0.3333, 0.3334, 0.3333]
        };
        match self.version {
            3 => rgb[0] * weights[0] + rgb[1] * weights[1] + rgb[2] * weights[2],
            2 => (0..3)
                .map(|c| (rgb[c] * weights[c]).powi(2))
                .sum::<f64>()
                .sqrt(),
            _ => rgb
                .iter()
                .map(|channel| channel.powi(2))
                .sum::<f64>()
                .sqrt(),
        }
    }

    /// Pengali alpha lumakey untuk satu warna menurut rumus versi
    /// efeknya, lihat catatan struct.
    pub fn alpha_factor(&self, color: [f64; 3]) -> f64 {
        let luma = self.luma(color);
        let feather = self.feather;
        let smoothstep = |edge0: f64, edge1: f64, x: f64| -> f64 {
            if (edge1 - edge0).abs() < 1e-12 {
                return if x >= edge1 { 1.0 } else { 0.0 };
            }
            let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
            t * t * (3.0 - 2.0 * t)
        };
        let keep = match self.version {
            3 => {
                let width = feather.max(0.00001);
                let low_top = self.low_threshold * (1.0 + feather) - 0.001;
                let high_bottom = self.high_threshold * (1.0 + feather) - feather + 0.001;
                let low_blend = smoothstep(low_top - width, low_top, luma);
                let high_blend = 1.0 - smoothstep(high_bottom, high_bottom + width, luma);
                low_blend.min(high_blend)
            }
            2 => {
                let low_bottom = (self.low_threshold - feather / 2.0).clamp(0.0, 1.0);
                let low_top = (low_bottom + feather).clamp(0.0, 1.0);
                let high_bottom = (self.high_threshold - feather / 2.0).clamp(0.0, 1.0);
                let high_top = (high_bottom + feather).clamp(0.0, 1.0);
                let low_blend = smoothstep(low_bottom, low_top, luma);
                let high_blend = 1.0 - smoothstep(high_bottom, high_top, luma);
                low_blend.min(high_blend)
            }
            _ => smoothstep(
                self.low_threshold - feather / 2.0,
                self.low_threshold + feather / 2.0,
                luma,
            ),
        };
        if self.invert {
            1.0 - keep
        } else {
            keep
        }
    }
}

/// Sudut swing dalam derajat pada satu waktu layer. Definisi resmi
/// (bedah APK): kategori transform, swing dan swing2 berparameter
/// freq, a1, a2, phase, type. Preset Pak Ko Di memakai swing2 dengan
/// a1 -0,2, a2 0,2, freq 2, phase 0, type 0 pada layer pembuka.
/// PENDEKATAN: a1 dan a2 dianggap batas bawah dan atas sudut ayunan
/// rotasi dalam derajat, sudut bergerak sinusoidal di antara keduanya
/// sebesar freq siklus per detik sejak layer mulai, phase fase awal
/// dalam siklus, type 0 sinus, 1 segitiga, 2 kotak. Satuan sudut dan
/// pemetaan type belum terverifikasi; amplitudo 0,2 derajat pada
/// preset uji memang nyaris tak terlihat di hasil web, konsisten
/// dengan selisih kecil sesudah detik 1,875 pada pengukuran v4.
pub fn swing_degrees(effect: &Effect, progress: f64, elapsed_seconds: f64) -> f64 {
    let a1 = effect.value_at("a1", progress, 0.0);
    let a2 = effect.value_at("a2", progress, 0.0);
    let freq = effect.value_at("freq", progress, 0.0);
    let phase = effect.value_at("phase", progress, 0.0);
    let kind = effect.value_at("type", progress, 0.0).round() as i32;
    let cycles = freq * elapsed_seconds.max(0.0) + phase;
    let wave = match kind {
        1 => {
            // Gelombang segitiga -1..1, nol di awal siklus.
            let frac = cycles.rem_euclid(1.0);
            if frac < 0.25 {
                frac * 4.0
            } else if frac < 0.75 {
                2.0 - frac * 4.0
            } else {
                frac * 4.0 - 4.0
            }
        }
        2 => {
            if cycles.rem_euclid(1.0) < 0.5 {
                1.0
            } else {
                -1.0
            }
        }
        _ => (std::f64::consts::TAU * cycles).sin(),
    };
    let mid = (a1 + a2) / 2.0;
    let amp = (a2 - a1) / 2.0;
    mid + amp * wave
}

/// Gelombang efek 25 Desember 2026: keluarga yang paling sering
/// muncul di preset JJ dan edit foto di luar inventaris dua preset
/// nyata yang sudah tertafsirkan penuh, yaitu glow, chromatic,
/// box blur, vignette, penyesuaian warna, blink/flicker, plus alias
/// versi lama yang parameternya sama dengan versi yang sudah ada
/// (zoomblur, lensblur, wipe, swirl, oscillate2, shake,
/// turbulentdisplace). Semantiknya pendekatan orisinal dari nama
/// dan parameter definisi resmi di lampiran laporan APK, bukan
/// salinan shader; skala parameter yang belum terverifikasi
/// dicatat per struct di docs/format-notes.md.

/// Penyesuaian warna brightcont, brightcont2, dan coloradj.
/// Parameter definisi resmi: brightness, contrast, dan untuk
/// coloradj juga saturation, vib, hue. PENDEKATAN: brightness
/// geseran aditif ternormalisasi, contrast pengali jarak dari
/// abu tengah sebesar 1+contrast, lalu saturation/vibrance dan
/// hue memakai rumus yang sama dengan satvib dan hueshift.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ColorAdjustParams {
    pub brightness: f64,
    pub contrast: f64,
    pub saturation: f64,
    pub vibrance: f64,
    pub hue: f64,
}

impl ColorAdjustParams {
    pub fn from_effect(effect: &Effect, progress: f64) -> Self {
        Self {
            brightness: effect.value_at("brightness", progress, 0.0),
            contrast: effect.value_at("contrast", progress, 0.0),
            saturation: effect.value_at("saturation", progress, 0.0),
            vibrance: effect.value_at("vib", progress, 1.0),
            hue: effect.value_at("hue", progress, 0.0),
        }
    }

    pub fn apply(&self, color: [f64; 3]) -> [f64; 3] {
        let adjusted = color.map(|channel| {
            (((channel / 255.0 - 0.5) * (1.0 + self.contrast) + 0.5 + self.brightness)
                .clamp(0.0, 1.0))
                * 255.0
        });
        let saturated = saturation_vibrance(adjusted, self.saturation, self.vibrance);
        if self.hue == 0.0 {
            saturated
        } else {
            hue_shift(saturated, self.hue)
        }
    }
}

/// Invert per kanal dari parameter invertRed, invertGreen,
/// invertBlue definisi resmi.
pub fn invert_color(effect: &Effect, color: [f64; 3]) -> [f64; 3] {
    let flags = [
        effect.bool_at("invertRed", true),
        effect.bool_at("invertGreen", true),
        effect.bool_at("invertBlue", true),
    ];
    std::array::from_fn(|c| if flags[c] { 255.0 - color[c] } else { color[c] })
}

/// Posterize: kuantisasi tiap kanal ke stepCount tingkat,
/// offset menggeser fase kuantisasi. PENDEKATAN skala offset.
pub fn posterize_color(effect: &Effect, progress: f64, color: [f64; 3]) -> [f64; 3] {
    let steps = effect
        .value_at("stepCount", progress, 4.0)
        .round()
        .clamp(2.0, 64.0);
    let offset = effect.value_at("offset", progress, 0.0);
    color.map(|channel| {
        let normalized = (channel / 255.0 + offset).clamp(0.0, 1.0);
        ((normalized * (steps - 1.0)).round() / (steps - 1.0) * 255.0).clamp(0.0, 255.0)
    })
}

/// Alpha blink dan blink2: gelombang kotak freq siklus per detik,
/// menyala paruh pertama tiap siklus. PENDEKATAN duty cycle dan
/// fase awal belum terverifikasi.
pub fn blink_alpha(effect: &Effect, progress: f64, elapsed_seconds: f64) -> f64 {
    let freq = effect.value_at("freq", progress, 1.0);
    if freq <= 0.0 {
        return 1.0;
    }
    if (elapsed_seconds.max(0.0) * freq).rem_euclid(1.0) < 0.5 {
        1.0
    } else {
        0.0
    }
}

/// Alpha flicker dan flicker2: derau deterministik per langkah
/// freq dari seed, kedalaman mag. Parameter basis belum
/// ditafsirkan. PENDEKATAN bentuk derau.
pub fn flicker_alpha(effect: &Effect, progress: f64, elapsed_seconds: f64) -> f64 {
    let freq = effect.value_at("freq", progress, 10.0);
    let mag = effect.value_at("mag", progress, 0.5).clamp(0.0, 1.0);
    let seed = effect.value_at("seed", progress, 0.0);
    if freq <= 0.0 || mag <= 0.0 {
        return 1.0;
    }
    let step = (elapsed_seconds.max(0.0) * freq).floor() + seed * 101.0;
    // Hash integer deterministik ke 0..1, orisinal.
    let mut hash = (step as i64).wrapping_mul(2_654_435_761) as u64;
    hash ^= hash >> 13;
    hash = hash.wrapping_mul(0x5bd1_e995);
    hash ^= hash >> 15;
    let noise = (hash % 10_000) as f64 / 10_000.0;
    (1.0 - mag * noise).clamp(0.0, 1.0)
}

/// Parameter glow dan inner-glow definisi resmi: radius, alpha,
/// hardness, color, blendMode, quality. PENDEKATAN: radius
/// dianggap fraksi diagonal output bila di bawah 2, selain itu
/// piksel preset; hardness mempertajam kurva alpha blur.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GlowParams {
    pub radius: f64,
    pub alpha: f64,
    pub hardness: f64,
    pub color: [f64; 3],
    pub blend_mode: i32,
}

impl GlowParams {
    pub fn from_effect(effect: &Effect, progress: f64) -> Self {
        let color = effect
            .property("color")
            .and_then(|p| p.raw_value.as_deref())
            .and_then(parse_effect_color)
            .map(|(_, rgb)| rgb)
            .unwrap_or([255.0, 255.0, 255.0]);
        Self {
            radius: effect.value_at("radius", progress, 0.1).max(0.0),
            alpha: effect.value_at("alpha", progress, 1.0).clamp(0.0, 1.0),
            hardness: effect.value_at("hardness", progress, 0.0).clamp(0.0, 1.0),
            color,
            blend_mode: effect.value_at("blendMode", progress, 0.0).round() as i32,
        }
    }

    /// Sigma blur glow dalam piksel output.
    pub fn sigma(&self, width: f64, height: f64, ratio: f64) -> f64 {
        if self.radius < 2.0 {
            self.radius * (width * width + height * height).sqrt() * 0.25
        } else {
            self.radius * ratio
        }
    }
}

/// Parameter darkglow definisi resmi: strength, threshold, color,
/// blend, alpha, hblur, vblur. PENDEKATAN: wilayah gelap di bawah
/// threshold memancarkan warna glow terblur sebesar strength.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DarkGlowParams {
    pub strength: f64,
    pub threshold: f64,
    pub color: [f64; 3],
    pub alpha: f64,
}

impl DarkGlowParams {
    pub fn from_effect(effect: &Effect, progress: f64) -> Self {
        let color = effect
            .property("color")
            .and_then(|p| p.raw_value.as_deref())
            .and_then(parse_effect_color)
            .map(|(_, rgb)| rgb)
            .unwrap_or([0.0, 0.0, 0.0]);
        Self {
            strength: effect.value_at("strength", progress, 0.5).max(0.0),
            threshold: effect.value_at("threshold", progress, 0.5).clamp(0.0, 1.0),
            color,
            alpha: effect.value_at("alpha", progress, 1.0).clamp(0.0, 1.0),
        }
    }
}

/// Parameter rgbsep definisi resmi: strength, angle,
/// centerChannel, mode. PENDEKATAN: strength dianggap piksel
/// preset bila di atas 1, fraksi lebar output bila di bawahnya;
/// kanal merah dan biru digeser berlawanan sepanjang angle,
/// hijau tetap di tengah.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RgbSepParams {
    pub strength: f64,
    pub angle_degrees: f64,
}

impl RgbSepParams {
    pub fn from_effect(effect: &Effect, progress: f64) -> Self {
        Self {
            strength: effect.value_at("strength", progress, 0.0),
            angle_degrees: effect.value_at("angle", progress, 0.0),
        }
    }

    /// Geseran kanal dalam piksel output.
    pub fn offset(&self, width: f64, ratio_x: f64) -> (f64, f64) {
        let distance = if self.strength.abs() > 1.0 {
            self.strength * ratio_x
        } else {
            self.strength * width
        }
        .clamp(-64.0, 64.0);
        let radians = self.angle_degrees.to_radians();
        (distance * radians.cos(), distance * radians.sin())
    }
}

/// Parameter vignette definisi resmi: scale, roundness, feather,
/// strength, tint, overlaycolor, punchout. PENDEKATAN geometri:
/// jarak elips ternormalisasi dari tengah, faktor smoothstep
/// antara scale dan scale+feather, roundness mencampur jarak
/// elips dengan jarak kotak.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct VignetteParams {
    pub scale: f64,
    pub roundness: f64,
    pub feather: f64,
    pub strength: f64,
    pub color: [f64; 3],
    pub punchout: bool,
}

impl VignetteParams {
    pub fn from_effect(effect: &Effect, progress: f64) -> Self {
        let color = ["overlaycolor", "tint", "color"]
            .iter()
            .find_map(|name| {
                effect
                    .property(name)
                    .and_then(|p| p.raw_value.as_deref())
                    .and_then(parse_effect_color)
                    .map(|(_, rgb)| rgb)
            })
            .unwrap_or([0.0, 0.0, 0.0]);
        Self {
            scale: effect.value_at("scale", progress, 0.7).max(0.0),
            roundness: effect.value_at("roundness", progress, 1.0).clamp(0.0, 1.0),
            feather: effect.value_at("feather", progress, 0.4).max(0.01),
            strength: effect.value_at("strength", progress, 1.0).clamp(0.0, 1.0),
            color,
            punchout: effect.bool_at("punchout", false),
        }
    }

    /// Faktor vignette 0 di tengah sampai strength di tepi untuk
    /// titik ternormalisasi (u, v) 0..1.
    pub fn factor(&self, u: f64, v: f64) -> f64 {
        let dx = (u - 0.5) * 2.0;
        let dy = (v - 0.5) * 2.0;
        let ellipse = (dx * dx + dy * dy).sqrt() / std::f64::consts::SQRT_2;
        let box_dist = dx.abs().max(dy.abs());
        let dist = ellipse * self.roundness + box_dist * (1.0 - self.roundness);
        let t = ((dist - self.scale) / self.feather).clamp(0.0, 1.0);
        self.strength * t * t * (3.0 - 2.0 * t)
    }
}

/// Parameter boxblur keluarga definisi resmi: hblur, strength,
/// iter. PENDEKATAN: strength fraksi diagonal output bila di
/// bawah 2, selain itu piksel preset; hblur membatasi blur ke
/// sumbu horizontal.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BoxBlurParams {
    pub horizontal_only: bool,
    pub strength: f64,
    pub iterations: usize,
}

impl BoxBlurParams {
    pub fn from_effect(effect: &Effect, progress: f64) -> Self {
        Self {
            horizontal_only: effect.bool_at("hblur", false),
            strength: effect.value_at("strength", progress, 0.1).max(0.0),
            iterations: effect
                .value_at("iter", progress, 1.0)
                .round()
                .clamp(1.0, 8.0) as usize,
        }
    }

    pub fn radius(&self, width: f64, height: f64, ratio: f64) -> usize {
        let px = if self.strength < 2.0 {
            self.strength * (width * width + height * height).sqrt() * 0.25
        } else {
            self.strength * ratio
        };
        (px.round() as usize).clamp(0, 64)
    }
}

/// Parameter vortexblur dan chromaticvortexblur definisi resmi:
/// centerPoint, strength, radius, dan untuk chromatic juga
/// colorAberration, centerChannel, mode. PENDEKATAN: putaran
/// sampel mengelilingi tengah sebesar strength putaran di
/// tengah, meluruh ke nol pada radius ternormalisasi.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct VortexBlurParams {
    pub center: [f64; 2],
    pub strength: f64,
    pub radius: f64,
    pub aberration: f64,
}

impl VortexBlurParams {
    pub fn from_effect(effect: &Effect, progress: f64) -> Self {
        Self {
            center: effect.values_at("centerPoint", progress, [0.5, 0.5]),
            strength: effect.value_at("strength", progress, 0.1),
            radius: effect.value_at("radius", progress, 0.5).max(0.01),
            aberration: effect.value_at("colorAberration", progress, 0.0),
        }
    }
}

/// Wavewarp versi lama (xspace, xamp, yspace, yamp, phase)
/// dipetakan ke gelombang tunggal wavewarp2 memakai sumbu
/// dominan. PENDEKATAN pemetaan sumbu.
pub fn legacy_wavewarp_params(effect: &Effect, progress: f64) -> WavewarpParams {
    let xamp = effect.value_at("xamp", progress, 0.0);
    let yamp = effect.value_at("yamp", progress, 0.0);
    let (spacing, magnitude, a1) = if xamp.abs() >= yamp.abs() {
        (effect.value_at("xspace", progress, 20.0), xamp, 0.0)
    } else {
        (effect.value_at("yspace", progress, 20.0), yamp, 90.0)
    };
    WavewarpParams {
        phase: effect.value_at("phase", progress, 0.0),
        a1_degrees: a1,
        a2_degrees: a1 + 90.0,
        spacing,
        magnitude,
        damping: 0.0,
        damping_space: 0.0,
        damping_origin: 0.5,
        screen_space: false,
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
        assert_eq!(INTERPRETED_EFFECT_IDS.len(), 70);
        assert!(!is_interpreted("com.alightcreative.effects.unknown"));
        assert_eq!(short_name("com.alightcreative.effects.tile"), "tile");
    }

    #[test]
    fn legacy_oscillate_supports_triangle_wave() {
        let effect = effect_from(
            r#"<effect id="com.alightcreative.effects.oscillate" locallyApplied="false">
                 <property name="angle" type="float" value="0" />
                 <property name="freq" type="float" value="1" />
                 <property name="mag" type="float" value="100" />
                 <property name="type" type="int" value="1" />
               </effect>"#,
        );
        let (x0, y0) = oscillate_offset(&effect, 0.0, 0.0);
        let (x_quarter, _) = oscillate_offset(&effect, 0.0, 0.25);
        let (x_half, _) = oscillate_offset(&effect, 0.0, 0.5);
        assert!(
            (x0 + 100.0).abs() < 1e-9,
            "awal siklus segitiga di -mag: {x0}"
        );
        assert!(x_quarter.abs() < 1e-9);
        assert!((x_half - 100.0).abs() < 1e-9);
        assert_eq!(y0, 0.0);
    }

    #[test]
    fn random_displace_is_deterministic_and_seeded() {
        let effect = effect_from(
            r#"<effect id="com.alightcreative.effects.randomdisplace" locallyApplied="false">
                 <property name="mag" type="float" value="50" />
                 <property name="seed" type="float" value="3" />
                 <property name="scatter" type="float" value="0.5" />
               </effect>"#,
        );
        let first = random_displace_offset(&effect, 0.0, 1.25);
        assert_eq!(first, random_displace_offset(&effect, 0.0, 1.25));
        assert_ne!(first, random_displace_offset(&effect, 0.0, 1.75));
        assert!(first.0.abs() <= 50.0 && first.1.abs() <= 25.0);
    }

    #[test]
    fn hue_shift_rotates_and_preserves_gray() {
        let red = hue_shift([255.0, 0.0, 0.0], 120.0);
        assert!(red[1] > red[0] && red[1] > red[2], "merah ~ hijau: {red:?}");
        let gray = hue_shift([128.0, 128.0, 128.0], 97.0);
        for channel in gray {
            assert!((channel - 128.0).abs() < 1.0);
        }
    }

    #[test]
    fn saturation_vibrance_boosts_low_chroma_more() {
        let muted = saturation_vibrance([140.0, 120.0, 120.0], 0.0, 2.0);
        let vivid = saturation_vibrance([255.0, 0.0, 0.0], 0.0, 2.0);
        assert!(muted[0] - muted[2] > 20.0 - 1e-6);
        assert!((vivid[0] - 255.0).abs() < 1e-6 && vivid[1].abs() < 1e-6);
        let gray = saturation_vibrance([90.0, 90.0, 90.0], 1.0, 1.0);
        for channel in gray {
            assert!((channel - 90.0).abs() < 1e-6);
        }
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
        // m2 nol berarti tidak ada geseran walau spacing besar.
        assert_eq!(wavewarp_offset(&wave, 0.0, 0.5, 0.5), (0.0, 0.0));
        // m1 spacing 10: argumen sinus 10*x, a2d 90 relatif a1d 0
        // jadi arah geseran mutlak 90 derajat, yaitu (0,-1) dalam
        // koordinat y ke atas, amplitudo m2/100 ternormalisasi.
        let wave = effect_from(
            r#"<effect id="com.alightcreative.effects.wavewarp2" locallyApplied="false">
                 <property name="phase" type="float" value="0" />
                 <property name="a1d" type="float" value="0" />
                 <property name="m1" type="float" value="10" />
                 <property name="a2d" type="float" value="90" />
                 <property name="m2" type="float" value="4" />
               </effect>"#,
        );
        let (dx, dy) = wavewarp_offset(&wave, 0.0, std::f64::consts::FRAC_PI_2 / 10.0, 0.5);
        assert!(dx.abs() < 1e-9 && (dy + 0.04).abs() < 1e-9, "{dx} {dy}");
        // Di asal argumen sinus nol.
        assert_eq!(wavewarp_offset(&wave, 0.0, 0.0, 0.5), (0.0, 0.0));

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

    #[test]
    fn gaussian_blur_strength_follows_keyframes() {
        let effect = effect_from(
            r#"<effect id="com.alightcreative.effects.gaussianblur" locallyApplied="false">
                 <property name="strength" type="float">
                   <kf t="0" v="0.3" /><kf t="1" v="0" />
                 </property>
               </effect>"#,
        );
        assert_eq!(GaussianBlurParams::from_effect(&effect, 0.0).strength, 0.3);
        assert_eq!(GaussianBlurParams::from_effect(&effect, 1.0).strength, 0.0);
        // Sigma mengikuti rumus kernel resmi: strength 0,3 pada
        // output 406x720 memberi sigma sekitar 11 piksel.
        let params = GaussianBlurParams { strength: 0.3 };
        assert!((params.sigma(406.0, 720.0) - 10.97).abs() < 0.05);
        assert_eq!(
            GaussianBlurParams { strength: 0.0 }.sigma(406.0, 720.0),
            0.0
        );
    }

    #[test]
    fn circular_ripple_displaces_radially_inside_radius() {
        let effect = effect_from(
            r#"<effect id="com.alightcreative.effects.circularripple2" locallyApplied="false">
                 <property name="frequency" type="float" value="8.5" />
                 <property name="radius" type="float" value="0.8" />
                 <property name="strength" type="float" value="0.025" />
                 <property name="phase" type="float" value="0" />
                 <property name="feather" type="float" value="0.1" />
               </effect>"#,
        );
        let params = CircularRippleParams::from_effect(&effect, 0.0);
        assert_eq!(params.center, [0.0, 0.0]);
        // Pusat persis dan jauh di luar radius plus feather tidak bergeser.
        assert_eq!(params.displacement(203.0, 360.0, 406.0, 720.0), (0.0, 0.0));
        assert_eq!(params.displacement(0.0, 0.0, 406.0, 720.0), (0.0, 0.0));
        // Titik di dalam radius bergeser radial, besarnya tidak
        // melebihi setengah strength kali lebar output.
        let (dx, dy) = params.displacement(203.0, 260.0, 406.0, 720.0);
        assert_eq!(dx, 0.0, "di sumbu vertikal pusat geseran horizontal nol");
        assert!(dy != 0.0 && dy.abs() <= 0.0125 * 406.0, "dy {dy}");
        // Strength nol mematikan riak.
        let off = CircularRippleParams {
            strength: 0.0,
            ..params
        };
        assert_eq!(off.displacement(203.0, 260.0, 406.0, 720.0), (0.0, 0.0));
    }

    #[test]
    fn four_color_gradient_mixes_corner_colors() {
        // Nilai persis preset Pak Ko Di: hitam, putih, hitam, putih,
        // offset bawaan, blend 0,496, alpha 0,95, blendMode normal.
        let effect = effect_from(
            r##"<effect id="com.alightcreative.fourcolorgradient" locallyApplied="false">
                 <property name="color1" type="color" value="#ff000000" />
                 <property name="offset1" type="vec2" value="0,-500" />
                 <property name="color2" type="color" value="#ffffffff" />
                 <property name="offset2" type="vec2" value="500,-500" />
                 <property name="color3" type="color" value="#ff000000" />
                 <property name="offset3" type="vec2" value="500,0" />
                 <property name="color4" type="color" value="#ffffffff" />
                 <property name="blend" type="float" value="0.496" />
                 <property name="alpha" type="float" value="0.95" />
                 <property name="blendMode" type="int" value="0" />
               </effect>"##,
        );
        let params = FourColorGradientParams::from_effect(&effect, 0.0);
        // offset4 tidak tertulis memakai bawaan resmi (0,0).
        assert_eq!(params.offsets[3], [0.0, 0.0]);
        // Di posisi warna4, sudut layerNorm (0,0), gradien murni putih,
        // dicampur alpha 0,95 ke dasar hitam menghasilkan hampir putih.
        let corner = params.apply([0.0, 0.0, 0.0], 0.0, 0.0);
        assert!((corner[0] - 242.25).abs() < 1e-9, "{corner:?}");
        // Di posisi warna1, sudut layerNorm (0,1), gradien murni hitam.
        assert_eq!(params.gradient_at(0.0, 1.0), [0.0, 0.0, 0.0]);
        // Di tengah layer keempat jarak sama. Bobot smoothstep-nya
        // sekitar 0,216, pembilang berpangkat 1/blend dan penyebut
        // tanpa pangkat, jadi gradien hitam-putih jauh lebih gelap
        // daripada rata-rata warna: sekitar 26, bukan 127.
        let center = params.gradient_at(0.5, 0.5);
        assert!(center[0] > 20.0 && center[0] < 32.0, "{center:?}");
        // Multiply dengan gradien putih mempertahankan dasar.
        let multiply = FourColorGradientParams {
            blend_mode: 1,
            alpha: 1.0,
            ..params
        };
        assert_eq!(
            multiply.apply([100.0, 50.0, 0.0], 0.0, 0.0),
            [100.0, 50.0, 0.0]
        );
    }
    #[test]
    fn wipe_band_masks_along_angle() {
        // Pita pertama preset Pak Ko Di: angle 90, start 0, end 0,2,
        // feather 0, jadi seperlima atas kanvas terlihat, sisanya tidak.
        let effect = effect_from(
            r#"<effect id="com.alightcreative.effects.wipe2" locallyApplied="false">
                 <property name="angle" type="float" value="90" />
                 <property name="start" type="float" value="0" />
                 <property name="end" type="float" value="0.2" />
                 <property name="feather" type="float" value="0" />
               </effect>"#,
        );
        let params = WipeParams::from_effect(&effect, 0.0);
        assert_eq!(params.alpha_at(203.0, 36.0, 406.0, 720.0), 1.0);
        assert_eq!(params.alpha_at(203.0, 360.0, 406.0, 720.0), 0.0);
        // Pita tengah 0,4..0,6 hanya terlihat di tengah vertikal.
        let middle = WipeParams {
            start: 0.4,
            end: 0.6,
            ..params
        };
        assert_eq!(middle.alpha_at(203.0, 360.0, 406.0, 720.0), 1.0);
        assert_eq!(middle.alpha_at(203.0, 36.0, 406.0, 720.0), 0.0);
        // Feather melembutkan tepi: di batas pita alpha sekitar setengah.
        let soft = WipeParams {
            feather: 0.1,
            ..params
        };
        let at_edge = soft.alpha_at(203.0, 144.0, 406.0, 720.0);
        assert!((at_edge - 0.5).abs() < 0.02, "{at_edge}");
        // Angle 0 membuat pita vertikal sepanjang sumbu x.
        let horizontal = WipeParams {
            angle_degrees: 0.0,
            ..params
        };
        assert_eq!(horizontal.alpha_at(20.0, 360.0, 406.0, 720.0), 1.0);
        assert_eq!(horizontal.alpha_at(203.0, 360.0, 406.0, 720.0), 0.0);
    }

    #[test]
    fn pixelate_quantizes_to_cell_sample_points() {
        // Nilai preset Pak Ko Di: size 25 piksel preset, vignette 1,
        // stretch 1,1, sisanya netral.
        let effect = effect_from(
            r#"<effect id="com.alightcreative.effects.pixelate2" locallyApplied="false">
                 <property name="size" type="float" value="25" />
                 <property name="vignette" type="float" value="1" />
                 <property name="stretch" type="vec2" value="1,1" />
                 <property name="angle" type="float" value="0" />
                 <property name="screenSpace" type="bool" value="false" />
                 <property name="threshold" type="float" value="0" />
                 <property name="saturation" type="float" value="0" />
               </effect>"#,
        );
        let params = PixelateParams::from_effect(&effect, 0.0);
        // Rasio output 406/720: sel sekitar 14,1 piksel. Dua piksel
        // berdekatan dalam sel yang sama menyampel titik yang sama.
        let ratio = 406.0 / 720.0;
        let (a, dist_a) = params.sample_point(100.0, 100.0, 406.0, 720.0, ratio, ratio);
        let (b, _) = params.sample_point(104.0, 103.0, 406.0, 720.0, ratio, ratio);
        assert_eq!(a, b);
        assert!((0.0..=1.0).contains(&dist_a));
        // Piksel jauh menyampel sel lain. Titik sampel rumus resmi
        // bergeser sampai satu sel dari piksel tujuan.
        let (c, _) = params.sample_point(200.0, 100.0, 406.0, 720.0, ratio, ratio);
        assert_ne!(a, c);
        assert!((a.0 - 100.0).abs() <= 25.0 * ratio + 1e-9);
        // Stretch 2 menggandakan lebar sel.
        let wide = PixelateParams {
            stretch: [2.0, 1.0],
            ..params
        };
        let (d, _) = wide.sample_point(100.0, 100.0, 406.0, 720.0, ratio, ratio);
        let (e, _) = wide.sample_point(115.0, 100.0, 406.0, 720.0, ratio, ratio);
        assert_eq!(d.0, e.0);
    }

    #[test]
    fn transform_effect_scales_around_center() {
        // Scale berkeyframe preset Pak Ko Di: 1 ke 1,7.
        let effect = effect_from(
            r#"<effect id="com.alightcreative.effects.transform" locallyApplied="false">
                 <property name="scale" type="float">
                   <kf t="0" v="1" /><kf t="1" v="1.7" />
                 </property>
                 <property name="angle" type="float" value="0" />
                 <property name="maskToLayer" type="bool" value="false" />
                 <property name="alpha" type="float" value="1" />
                 <property name="fill" type="float" value="0" />
                 <property name="sample" type="int" value="1" />
               </effect>"#,
        );
        assert_eq!(TransformEffectParams::from_effect(&effect, 0.0).scale, 1.0);
        let params = TransformEffectParams::from_effect(&effect, 1.0);
        assert!((params.scale - 1.7).abs() < 1e-9);
        // Tengah tetap, titik 170 piksel dari tengah menyampel 100
        // piksel dari tengah: gambar membesar 1,7 kali.
        assert_eq!(
            params.source_point(203.0, 360.0, 406.0, 720.0, 0.5, 0.5),
            (203.0, 360.0)
        );
        let (sx, sy) = params.source_point(373.0, 360.0, 406.0, 720.0, 0.5, 0.5);
        assert!(
            (sx - 303.0).abs() < 1e-9 && (sy - 360.0).abs() < 1e-9,
            "{sx} {sy}"
        );
        // Offset menggeser gambar sebesar offset/500 lebar output:
        // titik tujuan di tengah menyampel berlawanan arah offset.
        let shifted = TransformEffectParams {
            scale: 1.0,
            offset: [20.0, 0.0],
            ..params
        };
        let (sx, _) = shifted.source_point(203.0, 360.0, 406.0, 720.0, 0.5, 0.5);
        assert!((sx - (203.0 - 20.0 / 500.0 * 406.0)).abs() < 1e-9, "{sx}");
    }
    #[test]
    fn lumakey_keys_dark_pixels_out() {
        // Nilai preset Pak Ko Di di awal layer: lowThreshold 1,
        // highThreshold 1, feather 0,05, invert false, weighted true.
        let effect = effect_from(
            r#"<effect id="com.alightcreative.effects.lumakey3" locallyApplied="true">
                 <property name="lowThreshold" type="float">
                   <kf t="0" v="1" /><kf t="0.215814" v="0" />
                 </property>
                 <property name="highThreshold" type="float" value="1" />
                 <property name="feather" type="float" value="0.05" />
                 <property name="invert" type="bool" value="false" />
                 <property name="weighted" type="bool" value="true" />
               </effect>"#,
        );
        let start = LumakeyParams::from_effect(&effect, 0.0);
        assert_eq!(start.low_threshold, 1.0);
        // Hitam dan abu tengah terbuang. Putih pun nyaris terbuang
        // pada lowThreshold 1: pita transisi lumakey3 berakhir di
        // low*(1+feather)-0,001 = 1,049, di atas luminansi putih.
        assert_eq!(start.alpha_factor([0.0, 0.0, 0.0]), 0.0);
        assert_eq!(start.alpha_factor([128.0, 128.0, 128.0]), 0.0);
        assert!(start.alpha_factor([255.0, 255.0, 255.0]) < 0.01);
        // Sesudah keyframe selesai lowThreshold 0: gambar muncul
        // penuh, termasuk piksel hitam.
        let done = LumakeyParams::from_effect(&effect, 0.5);
        assert_eq!(done.low_threshold, 0.0);
        assert_eq!(done.alpha_factor([200.0, 180.0, 160.0]), 1.0);
        assert_eq!(done.alpha_factor([0.0, 0.0, 0.0]), 1.0);
        // Invert membalik: gelap lolos, terang terbuang.
        let inverted = LumakeyParams {
            low_threshold: 0.5,
            feather: 0.0,
            invert: true,
            ..done
        };
        assert_eq!(inverted.alpha_factor([0.0, 0.0, 0.0]), 1.0);
        assert_eq!(inverted.alpha_factor([255.0, 255.0, 255.0]), 0.0);
        // Weighted memakai bobot Rec.709: hijau murni lebih terang
        // daripada biru murni, bobot seragam menyamakan keduanya.
        assert!(done.luma([0.0, 255.0, 0.0]) > done.luma([0.0, 0.0, 255.0]));
        let unweighted = LumakeyParams {
            weighted: false,
            ..done
        };
        assert!(
            (unweighted.luma([0.0, 255.0, 0.0]) - unweighted.luma([0.0, 0.0, 255.0])).abs() < 0.001
        );
        // Versi pertama: threshold tunggal jadi ambang bawah.
        let v1 = effect_from(
            r#"<effect id="com.alightcreative.effects.lumakey">
                 <property name="threshold" type="float" value="0.5" />
                 <property name="feather" type="float" value="0" />
                 <property name="invert" type="bool" value="false" />
               </effect>"#,
        );
        let v1 = LumakeyParams::from_effect(&v1, 0.0);
        assert_eq!(v1.low_threshold, 0.5);
        assert_eq!(v1.high_threshold, 1.0);
        assert_eq!(v1.version, 1);
        // Pita transisi lumakey3 bergeser naik sebesar
        // lowThreshold*feather: pada low 0,688 dan feather 0,05,
        // luminansi tepat di low belum lolos penuh, baru penuh di
        // sekitar 0,721. Ini kalibrasi detik 0,5 Pak Ko Di.
        let shifted = LumakeyParams {
            low_threshold: 0.688,
            feather: 0.05,
            ..done
        };
        let at_low = shifted.alpha_factor([175.44, 175.44, 175.44]);
        assert!(at_low > 0.1 && at_low < 0.5, "{at_low}");
        assert_eq!(shifted.alpha_factor([200.0, 200.0, 200.0]), 1.0);
        // Lumakey2: transisi berpusat di ambang, luminansi panjang
        // vektor berbobot, abu 0,5 di ambang 0,5 lolos separuh.
        let v2 = LumakeyParams {
            version: 2,
            low_threshold: 0.5,
            feather: 0.1,
            ..done
        };
        let mid = v2.alpha_factor([255.0, 255.0, 255.0]);
        assert!(mid > 0.9, "{mid}");
    }

    #[test]
    fn swing_oscillates_between_a1_and_a2() {
        // Nilai preset Pak Ko Di: a1 -0,2, a2 0,2, freq 2, phase 0,
        // type 0. Periode 0,5 detik, sudut nol di awal siklus.
        let effect = effect_from(
            r#"<effect id="com.alightcreative.effects.swing2" locallyApplied="false">
                 <property name="a1" type="float" value="-0.2" />
                 <property name="a2" type="float" value="0.2" />
                 <property name="freq" type="float" value="2" />
                 <property name="phase" type="float" value="0" />
                 <property name="type" type="int" value="0" />
               </effect>"#,
        );
        assert!(swing_degrees(&effect, 0.0, 0.0).abs() < 1e-9);
        // Seperempat periode mencapai a2, tiga perempat mencapai a1.
        assert!((swing_degrees(&effect, 0.0, 0.125) - 0.2).abs() < 1e-9);
        assert!((swing_degrees(&effect, 0.0, 0.375) + 0.2).abs() < 1e-9);
        assert!(swing_degrees(&effect, 0.0, 0.5).abs() < 1e-9);
        // Batas tak simetris: tengah ayunan bergeser ke titik tengah.
        let shifted = effect_from(
            r#"<effect id="com.alightcreative.effects.swing">
                 <property name="a1" type="float" value="10" />
                 <property name="a2" type="float" value="30" />
                 <property name="freq" type="float" value="1" />
                 <property name="phase" type="float" value="0.25" />
                 <property name="type" type="int" value="1" />
               </effect>"#,
        );
        // Phase seperempat siklus segitiga mulai di puncak a2.
        assert!((swing_degrees(&shifted, 0.0, 0.0) - 30.0).abs() < 1e-9);
        assert!((swing_degrees(&shifted, 0.0, 0.5) - 10.0).abs() < 1e-9);
    }
    #[test]
    fn color_adjust_invert_posterize_follow_parameters() {
        let effect = effect_from(
            r#"<effect id="com.alightcreative.effects.coloradj" locallyApplied="false">
                 <property name="brightness" type="float" value="0.1" />
                 <property name="contrast" type="float" value="0" />
                 <property name="saturation" type="float" value="0" />
                 <property name="vib" type="float" value="1" />
                 <property name="hue" type="float" value="0" />
               </effect>"#,
        );
        let params = ColorAdjustParams::from_effect(&effect, 0.0);
        let brighter = params.apply([100.0, 100.0, 100.0]);
        assert!((brighter[0] - 125.5).abs() < 1.0, "{brighter:?}");
        let invert = effect_from(
            r#"<effect id="com.alightcreative.effects.invert" locallyApplied="false">
                 <property name="invertRed" type="bool" value="true" />
                 <property name="invertGreen" type="bool" value="false" />
                 <property name="invertBlue" type="bool" value="true" />
               </effect>"#,
        );
        assert_eq!(
            invert_color(&invert, [10.0, 20.0, 30.0]),
            [245.0, 20.0, 225.0]
        );
        let posterize = effect_from(
            r#"<effect id="com.alightcreative.effects.posterize" locallyApplied="false">
                 <property name="stepCount" type="float" value="2" />
                 <property name="offset" type="float" value="0" />
               </effect>"#,
        );
        assert_eq!(
            posterize_color(&posterize, 0.0, [40.0, 200.0, 128.0]),
            [0.0, 255.0, 255.0]
        );
    }

    #[test]
    fn blink_and_flicker_alpha_are_deterministic() {
        let blink = effect_from(
            r#"<effect id="com.alightcreative.effects.blink2" locallyApplied="false">
                 <property name="freq" type="float" value="2" />
               </effect>"#,
        );
        assert_eq!(blink_alpha(&blink, 0.0, 0.1), 1.0);
        assert_eq!(blink_alpha(&blink, 0.0, 0.3), 0.0);
        assert_eq!(blink_alpha(&blink, 0.0, 0.6), 1.0);
        let flicker = effect_from(
            r#"<effect id="com.alightcreative.effects.flicker2" locallyApplied="false">
                 <property name="freq" type="float" value="10" />
                 <property name="mag" type="float" value="0.8" />
                 <property name="seed" type="float" value="3" />
               </effect>"#,
        );
        let first = flicker_alpha(&flicker, 0.0, 0.55);
        assert_eq!(first, flicker_alpha(&flicker, 0.0, 0.59));
        assert!((0.2..=1.0).contains(&first), "{first}");
    }

    #[test]
    fn glow_rgbsep_vignette_boxblur_params_parse() {
        let glow = effect_from(
            r##"<effect id="com.alightcreative.glow" locallyApplied="false">
                 <property name="radius" type="float" value="0.2" />
                 <property name="alpha" type="float" value="0.8" />
                 <property name="color" type="color" value="#ffff0000" />
               </effect>"##,
        );
        let params = GlowParams::from_effect(&glow, 0.0);
        assert_eq!(params.color, [255.0, 0.0, 0.0]);
        assert!(params.sigma(720.0, 1280.0, 1.0) > 1.0);
        let sep = RgbSepParams {
            strength: 10.0,
            angle_degrees: 0.0,
        };
        assert_eq!(sep.offset(720.0, 0.5), (5.0, 0.0));
        let vignette = VignetteParams {
            scale: 0.5,
            roundness: 1.0,
            feather: 0.5,
            strength: 1.0,
            color: [0.0; 3],
            punchout: false,
        };
        assert_eq!(vignette.factor(0.5, 0.5), 0.0);
        assert!(vignette.factor(0.0, 0.0) > 0.5);
        let boxblur = BoxBlurParams {
            horizontal_only: false,
            strength: 0.1,
            iterations: 2,
        };
        assert!(boxblur.radius(720.0, 1280.0, 1.0) > 0);
    }
}

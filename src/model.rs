use crate::blend::BlendingMode;
use std::collections::BTreeMap;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MediaAsset {
    pub uri: String,
    pub mime_type: Option<String>,
    pub filename: Option<String>,
    pub title: Option<String>,
}

impl MediaAsset {
    pub fn is_audio(&self) -> bool {
        self.mime_type
            .as_deref()
            .map(|value| value.starts_with("audio/"))
            .unwrap_or(false)
    }

    pub fn is_visual(&self) -> bool {
        self.mime_type
            .as_deref()
            .map(|value| value.starts_with("image/") || value.starts_with("video/"))
            .unwrap_or(false)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MediaSlot {
    pub uri: String,
    pub mime_type: Option<String>,
    pub reference_count: usize,
    pub labels: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AudioTrack {
    pub source: Option<String>,
    pub start_ms: Option<i64>,
    pub end_ms: Option<i64>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Preset {
    pub title: String,
    pub width: u32,
    pub height: u32,
    pub export_width: Option<u32>,
    pub export_height: Option<u32>,
    pub duration_ms: u64,
    pub fps: u32,
    pub scene_count: usize,
    pub media_assets: Vec<MediaAsset>,
    pub media_slots: Vec<MediaSlot>,
    pub audio_tracks: Vec<AudioTrack>,
    pub layers: Vec<Layer>,
    pub element_counts: BTreeMap<String, usize>,
}

impl Preset {
    pub fn duration_seconds(&self) -> f64 {
        self.duration_ms as f64 / 1000.0
    }

    /// Total keyframe transformasi (location, scale, rotation, opacity)
    /// pada semua layer. Keyframe properti efek tidak dihitung di sini.
    pub fn transform_keyframe_count(&self) -> usize {
        self.layers
            .iter()
            .map(|l| l.transform.keyframe_count())
            .sum()
    }

    pub fn has_audio(&self) -> bool {
        !self.audio_tracks.is_empty() || self.media_assets.iter().any(MediaAsset::is_audio)
    }

    /// Inventaris efek semua layer, terurut dari yang paling sering muncul
    /// (seri diurutkan menurut ID supaya keluarannya stabil).
    pub fn effect_summaries(&self) -> Vec<EffectSummary> {
        let mut summaries: Vec<EffectSummary> = Vec::new();
        for layer in &self.layers {
            for effect in &layer.effects {
                match summaries.iter_mut().find(|s| s.id == effect.id) {
                    Some(summary) => {
                        summary.count += 1;
                        summary.keyframe_count += effect.keyframe_count();
                        if !summary.layer_kinds.contains(&layer.kind) {
                            summary.layer_kinds.push(layer.kind.clone());
                        }
                        for property in &effect.properties {
                            if !summary.property_names.contains(&property.name) {
                                summary.property_names.push(property.name.clone());
                            }
                        }
                    }
                    None => summaries.push(EffectSummary {
                        id: effect.id.clone(),
                        count: 1,
                        keyframe_count: effect.keyframe_count(),
                        layer_kinds: vec![layer.kind.clone()],
                        property_names: effect
                            .properties
                            .iter()
                            .map(|property| property.name.clone())
                            .collect(),
                    }),
                }
            }
        }
        summaries.sort_by(|a, b| b.count.cmp(&a.count).then_with(|| a.id.cmp(&b.id)));
        summaries
    }

    /// Inventaris mode blending semua layer: (mode, jumlah), terurut
    /// dari yang paling sering muncul. Layer tanpa atribut blending
    /// tidak dihitung; mode tak dikenal ikut dengan id mentahnya
    /// supaya bisa dilaporkan, bukan hilang diam-diam.
    pub fn blending_summaries(&self) -> Vec<(BlendingMode, usize)> {
        let mut summaries: Vec<(BlendingMode, usize)> = Vec::new();
        for layer in &self.layers {
            let Some(mode) = &layer.blending else {
                continue;
            };
            match summaries.iter_mut().find(|(known, _)| known == mode) {
                Some((_, count)) => *count += 1,
                None => summaries.push((mode.clone(), 1)),
            }
        }
        summaries.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.xml_id().cmp(b.0.xml_id())));
        summaries
    }
}

/// Ringkasan satu ID efek pada preset: jumlah kemunculan, total keyframe
/// propertinya, jenis layer pemakai, dan nama properti yang teramati.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EffectSummary {
    pub id: String,
    pub count: usize,
    pub keyframe_count: usize,
    pub layer_kinds: Vec<String>,
    pub property_names: Vec<String>,
}

/// Satu properti efek dari XML. `kind` adalah atribut `type` (float, bool,
/// int, vec2, color, dan sejenisnya), `raw_value` nilai statis mentah bila
/// ada, dan `channel` nilai numerik statis atau keyframe-nya dengan
/// interpolasi yang sama seperti channel transformasi.
#[derive(Debug, Clone, PartialEq)]
pub struct EffectProperty {
    pub name: String,
    pub kind: Option<String>,
    pub raw_value: Option<String>,
    pub channel: TransformChannel,
}

/// Satu elemen `effect` pada layer. `locally_applied` adalah atribut
/// `locallyApplied` sebagaimana tertulis. Bedah APK tahap 3
/// membuktikan atribut ini warisan format: aplikasi versi 5
/// mem-parsing, menyimpan, dan menuliskannya kembali, tetapi tidak
/// pernah membacanya di jalur render, jadi renderer mengabaikannya
/// sama seperti aplikasi. Lihat docs/rea-alight-motion-apk.md.
#[derive(Debug, Clone, PartialEq)]
pub struct Effect {
    pub id: String,
    pub locally_applied: bool,
    /// Atribut `hidden` sebagaimana tertulis. Bedah APK tahap 2:
    /// jalur render hanya menjalankan efek tidak hidden yang punya
    /// shader group, jadi efek hidden dilewati renderer. Preset Pak
    /// Ko Di membawa fade hidden pada layer pembuka yang sebelumnya
    /// ikut diterapkan dan menggelapkan awal reveal lumakey.
    pub hidden: bool,
    pub properties: Vec<EffectProperty>,
}

impl Effect {
    pub fn property(&self, name: &str) -> Option<&EffectProperty> {
        self.properties.iter().find(|p| p.name == name)
    }

    pub fn keyframe_count(&self) -> usize {
        self.properties
            .iter()
            .map(|p| p.channel.keyframes.len())
            .sum()
    }

    /// Nilai numerik properti pada progres layer, atau `default` bila
    /// properti tidak ada atau tidak membawa nilai numerik.
    pub fn value_at(&self, name: &str, progress: f64, default: f64) -> f64 {
        self.property(name)
            .and_then(|p| p.channel.sample_components(progress, [default, 0.0, 0.0]))
            .map(|values| values[0])
            .unwrap_or(default)
    }

    /// Nilai numerik properti vec2 pada progres layer, komponen yang
    /// tidak ada memakai `default`.
    pub fn values_at(&self, name: &str, progress: f64, default: [f64; 2]) -> [f64; 2] {
        let sampled = self
            .property(name)
            .and_then(|p| {
                p.channel
                    .sample_components(progress, [default[0], default[1], 0.0])
            })
            .unwrap_or([default[0], default[1], 0.0]);
        [sampled[0], sampled[1]]
    }

    /// Nilai bool properti dari nilai statis mentahnya.
    pub fn bool_at(&self, name: &str, default: bool) -> bool {
        match self.property(name).and_then(|p| p.raw_value.as_deref()) {
            Some("true") => true,
            Some("false") => false,
            _ => default,
        }
    }
}

/// Satu keyframe pada channel transformasi. `t` adalah posisi ternormalisasi
/// terhadap durasi layer sebagaimana tertulis di XML (umumnya 0..1, tetapi
/// preset nyata juga memuat nilai di luar rentang itu), `values` komponen
/// nilainya (misalnya x,y,z untuk location), dan `easing` teks mentah
/// atribut `e` bila ada.
#[derive(Debug, Clone, PartialEq)]
pub struct Keyframe {
    pub t: f64,
    pub values: Vec<f64>,
    pub easing: Option<String>,
}

/// Channel transformasi: nilai statis, daftar keyframe, atau keduanya kosong
/// bila channel tidak ditulis di XML.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct TransformChannel {
    pub static_values: Option<Vec<f64>>,
    pub keyframes: Vec<Keyframe>,
}

impl TransformChannel {
    pub fn is_empty(&self) -> bool {
        self.static_values.is_none() && self.keyframes.is_empty()
    }

    /// Nilai channel pada progres layer 0..1. Di luar keyframe pertama atau
    /// terakhir nilainya ditahan (clamp). Di antara dua keyframe nilainya
    /// diinterpolasi mengikuti easing keyframe akhir segmen (linear,
    /// cubicBezier, elastic, elasticStep, bounce, cyclic, step, random,
    /// reverse, dan varian nama lama), atau linear bila easing tidak ada
    /// atau tidak dikenal. Rumus easing dan arah pelekatannya dari bedah
    /// APK, lihat docs/rea-alight-motion-apk.md tahap 2 dan 4: nilai pada
    /// suatu waktu memakai easing keyframe sesudah segmen, bukan
    /// sebelumnya.
    pub fn sample(&self, progress: f64) -> Option<Vec<f64>> {
        if self.keyframes.is_empty() {
            return self.static_values.clone();
        }
        // Keyframe diurutkan parser; channel buatan manual yang tidak
        // urut tetap ditangani dengan mencari ujung dan segmennya.
        let frames = &self.keyframes;
        let first = frames
            .iter()
            .min_by(|a, b| a.t.partial_cmp(&b.t).unwrap_or(std::cmp::Ordering::Equal))
            .expect("keyframe tidak kosong");
        let last = frames
            .iter()
            .max_by(|a, b| a.t.partial_cmp(&b.t).unwrap_or(std::cmp::Ordering::Equal))
            .expect("keyframe tidak kosong");
        if progress <= first.t {
            return Some(first.values.clone());
        }
        if progress >= last.t {
            return Some(last.values.clone());
        }
        for pair in frames.windows(2) {
            let (a, b) = (&pair[0], &pair[1]);
            if a.t > b.t {
                continue;
            }
            if progress >= a.t && progress <= b.t {
                let span = b.t - a.t;
                let raw = if span > 0.0 {
                    (progress - a.t) / span
                } else {
                    0.0
                };
                let weight = b
                    .easing
                    .as_deref()
                    .and_then(|easing| easing_weight(easing, raw))
                    .unwrap_or(raw);
                let len = a.values.len().max(b.values.len());
                return Some(
                    (0..len)
                        .map(|i| {
                            let va = a.values.get(i).copied().unwrap_or(0.0);
                            let vb = b.values.get(i).copied().unwrap_or(va);
                            va + (vb - va) * weight
                        })
                        .collect(),
                );
            }
        }
        Some(last.values.clone())
    }

    /// Sama seperti `sample`, tetapi tanpa alokasi Vec: tiga komponen
    /// pertama ditulis ke array, komponen yang tidak ada memakai
    /// `default`. Dipakai jalur panas renderer.
    pub fn sample_components(&self, progress: f64, default: [f64; 3]) -> Option<[f64; 3]> {
        if self.keyframes.is_empty() {
            return self.static_values.as_ref().map(|values| {
                [
                    values.first().copied().unwrap_or(default[0]),
                    values.get(1).copied().unwrap_or(default[1]),
                    values.get(2).copied().unwrap_or(default[2]),
                ]
            });
        }
        let frames = &self.keyframes;
        let first = frames
            .iter()
            .min_by(|a, b| a.t.partial_cmp(&b.t).unwrap_or(std::cmp::Ordering::Equal))
            .expect("keyframe tidak kosong");
        let last = frames
            .iter()
            .max_by(|a, b| a.t.partial_cmp(&b.t).unwrap_or(std::cmp::Ordering::Equal))
            .expect("keyframe tidak kosong");
        let pick = |values: &[f64]| {
            [
                values.first().copied().unwrap_or(default[0]),
                values.get(1).copied().unwrap_or(default[1]),
                values.get(2).copied().unwrap_or(default[2]),
            ]
        };
        if progress <= first.t {
            return Some(pick(&first.values));
        }
        if progress >= last.t {
            return Some(pick(&last.values));
        }
        for pair in frames.windows(2) {
            let (a, b) = (&pair[0], &pair[1]);
            if a.t > b.t {
                continue;
            }
            if progress >= a.t && progress <= b.t {
                let span = b.t - a.t;
                let raw = if span > 0.0 {
                    (progress - a.t) / span
                } else {
                    0.0
                };
                let weight = b
                    .easing
                    .as_deref()
                    .and_then(|easing| easing_weight(easing, raw))
                    .unwrap_or(raw);
                let mut out = default;
                for (i, slot) in out.iter_mut().enumerate() {
                    if a.values.get(i).is_some() || b.values.get(i).is_some() {
                        let va = a.values.get(i).copied().unwrap_or(0.0);
                        let vb = b.values.get(i).copied().unwrap_or(va);
                        *slot = va + (vb - va) * weight;
                    }
                }
                return Some(out);
            }
        }
        Some(pick(&last.values))
    }
}

/// Bobot easing pada progres segmen x dari teks atribut `e` keyframe.
///
/// Nama XML dan urutan parameter terkonfirmasi dari bedah APK
/// (docs/rea-alight-motion-apk.md tahap 2): linear; cubicBezier p1x p1y
/// p2x p2y; elastic stepLength attack decay magnitude; elasticStep
/// stepLength magnitude; bounce firstStepLength bounciness; cyclic
/// stepLength sharpness skew decay reserved; step stepLength smoothing;
/// random frequency magnitude seed attenuation warp tilt; reverse diikuti
/// easing dasar. Varian nama lama elastic_steps, steps, dan reversed juga
/// diterima. Parameter yang hilang memakai default aplikasi. Easing tidak
/// dikenal mengembalikan None dan pemakai jatuh ke linear.
///
/// Bagian yang laporan bedah tandai belum terbaca memakai pendekatan
/// standar dan ditandai PENDEKATAN di fungsi masing-masing: badan
/// smoothstep Step, simplex persis Random, faktor attenuation Random,
/// remap skew Cyclic, dan pemaksaan ujung Cyclic.
fn easing_weight(easing: &str, x: f64) -> Option<f64> {
    let mut parts = easing.split_whitespace();
    let name = parts.next()?;
    let rest: Vec<&str> = parts.collect();
    let params: Vec<f64> = rest.iter().filter_map(|p| p.parse().ok()).collect();
    let param = |index: usize, default: f64| params.get(index).copied().unwrap_or(default);
    match name {
        "linear" => Some(x),
        "cubicBezier" => {
            if params.len() < 4 {
                return None;
            }
            Some(cubic_bezier(params[0], params[1], params[2], params[3], x))
        }
        "elastic" => Some(elastic(
            param(0, 0.25),
            param(1, 1.0),
            param(2, 0.5),
            param(3, 1.0),
            x,
        )),
        "elasticStep" | "elastic_steps" => Some(elastic_step(param(0, 0.2), param(1, 0.5), x)),
        "bounce" => Some(bounce(param(0, 0.3), param(1, 0.8), x)),
        "cyclic" => Some(cyclic(
            param(0, 2.0 / 7.0),
            param(1, 0.0),
            param(2, 0.5),
            param(3, 0.0),
            x,
        )),
        "step" | "steps" => Some(step_easing(param(0, 0.25), param(1, 0.0), x)),
        "random" => Some(random_easing(
            param(0, 0.5),
            param(1, 0.5),
            param(2, 0.5),
            param(3, 0.5),
            param(4, 0.5),
            param(5, 0.0),
            x,
        )),
        "reverse" | "reversed" => {
            let inner = rest.join(" ");
            if inner.is_empty() {
                return None;
            }
            easing_weight(&inner, 1.0 - x).map(|value| 1.0 - value)
        }
        _ => None,
    }
}

/// CubicBezier baku ujung (0,0) dan (1,1). Penyelesaian x memakai
/// Newton-Raphson 8 iterasi, 24 di dekat ujung. Bedah APK membuktikan
/// aplikasi membatasi p1x maks 0,95 dan p2x min 0,05 saat penyelesaian,
/// tetapi pengukuran lawan hasil web preset Pak Ko Di (24 Desember
/// 2026) menunjukkan mesin web tidak menerapkan batas itu: skala
/// layer pembuka cubicBezier 0,42 0 0 1 di web sekitar 2 persen lebih
/// kecil pada detik 0,5 sampai 0,6, persis selisih kurva tanpa batas,
/// dan menyatu lagi di detik 1. Renderer mengikuti kurva baku tanpa
/// batas itu supaya cocok dengan referensi terukur; ini penyimpangan
/// sadar dari aplikasi, dicatat di docs/rea-alight-motion-apk.md
/// tahap 5. t negatif diekstrapolasi linear memakai kemiringan awal
/// kurva; t di atas 1 diekstrapolasi simetris memakai kemiringan akhir
/// (laporan hanya menyebut t negatif). Bila p1x=p1y dan p2x=p2y hasilnya t.
fn cubic_bezier(p1x: f64, p1y: f64, p2x: f64, p2y: f64, t: f64) -> f64 {
    if (p1x - p1y).abs() < f64::EPSILON && (p2x - p2y).abs() < f64::EPSILON {
        return t;
    }
    let x1 = p1x.clamp(0.0, 1.0);
    let x2 = p2x.clamp(0.0, 1.0);
    let curve = |u: f64, a: f64, b: f64| {
        let v = 1.0 - u;
        3.0 * v * v * u * a + 3.0 * v * u * u * b + u * u * u
    };
    let slope = |u: f64| {
        // dy/dx pada parameter u, dengan pengaman turunan x nol.
        let v = 1.0 - u;
        let dx = 3.0 * v * v * x1 + 6.0 * v * u * (x2 - x1) + 3.0 * u * u * (1.0 - x2);
        let dy = 3.0 * v * v * p1y + 6.0 * v * u * (p2y - p1y) + 3.0 * u * u * (1.0 - p2y);
        if dx.abs() < 1e-9 {
            if dy.abs() < 1e-9 {
                1.0
            } else {
                dy.signum() * 1e9
            }
        } else {
            dy / dx
        }
    };
    if t < 0.0 {
        return t * slope(0.0);
    }
    if t > 1.0 {
        return 1.0 + (t - 1.0) * slope(1.0);
    }
    let iterations = if t < 0.05 || t > 0.95 { 24 } else { 8 };
    let mut u = t;
    for _ in 0..iterations {
        let v = 1.0 - u;
        let error = curve(u, x1, x2) - t;
        if error.abs() < 1e-9 {
            break;
        }
        let dx = 3.0 * v * v * x1 + 6.0 * v * u * (x2 - x1) + 3.0 * u * u * (1.0 - x2);
        if dx.abs() < 1e-9 {
            break;
        }
        u = (u - error / dx).clamp(0.0, 1.0);
    }
    curve(u, p1y, p2y)
}

/// Elastic: osilasi kosinus meluruh. Parameter attack tidak dipakai
/// interpolate versi aplikasi ini menurut laporan bedah, hanya handle
/// editor, jadi diabaikan di sini.
fn elastic(step_length: f64, _attack: f64, decay: f64, magnitude: f64, t: f64) -> f64 {
    let step = step_length.max(0.01);
    let oscillation = |time: f64| {
        (std::f64::consts::PI * time / step).cos()
            * (1.0 - time.max(0.005))
                .abs()
                .powf(15.0 * decay * decay + 1.0)
    };
    let settled = 1.0 - magnitude * oscillation(t);
    if t >= step {
        return settled;
    }
    let enter = (1.0 - (std::f64::consts::PI * t / step).cos()) / 2.0
        * (1.0 - magnitude * oscillation(step));
    let weight = (t / step).powi(3);
    enter * (1.0 - weight) + settled * weight
}

/// ElasticStep: tangga diskret selebar stepLength. Di bawah satu langkah
/// pertama hasilnya 0. Langkah ke-k (k mulai 1) bernilai
/// k*stepLength + stepLength*(Elastic(u)-1) dengan u posisi relatif dalam
/// langkah dan Elastic turunan dari magnitude. Penafsiran indeks k sebagai
/// langkah yang sedang berjalan membuat nilai kontinu di batas langkah
/// sesudah langkah pertama dan mencapai 1 tepat di t=1 bila stepLength
/// membagi 1.
fn elastic_step(step_length: f64, magnitude: f64, t: f64) -> f64 {
    let step = step_length.max(0.01);
    if t < step {
        return 0.0;
    }
    if t >= 1.0 {
        return 1.0;
    }
    let k = (t / step).ceil();
    let u = (t - (k - 1.0) * step) / step;
    let derived = elastic(
        0.5 - 0.45 * magnitude,
        1.0,
        1.0 - 0.5 * magnitude,
        0.5 + 0.5 * (1.0 - magnitude),
        u,
    );
    k * step + step * (derived - 1.0)
}

/// Bounce: rangkaian parabola. Waktu digeser setengah langkah pertama,
/// langkah ke-k berlebar firstStepLength*bounciness^k dan tinggi
/// bounciness^k, menyentuh 1-tinggi di tengah langkah dan 1 di tepinya.
/// Berhenti jadi 1 bila tinggi di bawah 0,005. firstStepLength 0 berarti 1.
fn bounce(first_step_length: f64, bounciness: f64, t: f64) -> f64 {
    if t >= 1.0 {
        return 1.0;
    }
    if t <= 0.0 {
        return 0.0;
    }
    let first = if first_step_length == 0.0 {
        1.0
    } else {
        first_step_length.abs().max(0.01)
    };
    let bounce_factor = bounciness.clamp(0.0, 0.999);
    let shifted = t + first / 2.0;
    let mut start = 0.0;
    let mut width = first;
    let mut height = 1.0;
    for _ in 0..1000 {
        if height < 0.005 {
            return 1.0;
        }
        if shifted < start + width {
            let u = (shifted - start) / width;
            return 1.0 - height + height * (2.0 * u - 1.0).powi(2);
        }
        start += width;
        width *= bounce_factor;
        height *= bounce_factor;
        if width < 1e-12 {
            return 1.0;
        }
    }
    1.0
}

/// Cyclic: gelombang berulang tiap stepLength, campuran kosinus dan
/// segitiga berbobot sharpness, decay menarik hasil menuju garis t.
/// PENDEKATAN: remap skew ditafsirkan memetakan paruh pertama gelombang ke
/// rentang 0..skew dan paruh kedua ke skew..1; pemaksaan ujung ditafsirkan
/// hanya di t>=1, membulatkan gelombang ke 0 atau 1. Laporan bedah belum
/// membaca rincian keduanya.
fn cyclic(step_length: f64, sharpness: f64, skew: f64, decay: f64, t: f64) -> f64 {
    let step = step_length.max(0.01);
    let u = (t / step).rem_euclid(1.0);
    let skew = skew.clamp(0.01, 0.99);
    let remapped = if u < 0.5 {
        u * 2.0 * skew
    } else {
        skew + (u - 0.5) * 2.0 * (1.0 - skew)
    };
    let cosine = (1.0 - (2.0 * std::f64::consts::PI * remapped).cos()) / 2.0;
    let triangle = 1.0 - (2.0 * remapped - 1.0).abs();
    let sharpness = sharpness.clamp(0.0, 1.0);
    let wave = cosine * (1.0 - sharpness) + triangle * sharpness;
    if t >= 1.0 {
        let snapped = if wave >= 0.5 { 1.0 } else { 0.0 };
        return snapped * (1.0 - decay) + decay;
    }
    wave * (1.0 - t * decay) + t * decay
}

/// Step: tangga selebar stepLength, transisi di akhir tiap langkah selebar
/// smoothing*stepLength. PENDEKATAN: smoothstep baku 3x^2-2x^3, badan
/// fungsi aslinya belum dibaca laporan bedah.
fn step_easing(step_length: f64, smoothing: f64, t: f64) -> f64 {
    if t >= 1.0 {
        return 1.0;
    }
    if t <= 0.0 {
        return 0.0;
    }
    let step = step_length.max(0.01);
    let base = (t / step).floor() * step;
    let smoothing = smoothing.clamp(0.0, 1.0);
    if smoothing <= 0.0 {
        return base.min(1.0);
    }
    let u = (t / step).rem_euclid(1.0);
    let transition_start = 1.0 - smoothing;
    if u <= transition_start {
        return base.min(1.0);
    }
    let progress = (u - transition_start) / smoothing;
    let smooth = progress * progress * (3.0 - 2.0 * progress);
    (base + step * smooth).min(1.0)
}

/// Random: t di-warp pangkat (eksponen maks 6, warp 0,5 netral), dicampur
/// menuju 1-t sebesar tilt, ditambah derau simplex 2 oktaf berbenih seed
/// dengan amplitudo memudar di kedua ujung. PENDEKATAN: simplex baku
/// tulisan sendiri dan faktor attenuation ditafsirkan mencampur pemudaran
/// ujung awal dan akhir; hasil mirip tetapi tidak identik bit demi bit
/// dengan aplikasi.
fn random_easing(
    frequency: f64,
    magnitude: f64,
    seed: f64,
    attenuation: f64,
    warp: f64,
    tilt: f64,
    t: f64,
) -> f64 {
    let exponent = 6.0_f64.powf(1.0 - 2.0 * warp.clamp(0.0, 1.0));
    let warped = t.clamp(0.0, 1.0).powf(exponent);
    let base = warped * (1.0 - tilt) + (1.0 - t) * tilt;
    let envelope = 1.0 - (2.0 * t - 1.0).abs().powi(3);
    let attenuation_factor = {
        let a = attenuation.clamp(0.0, 1.0);
        (1.0 - a) * t + a * (1.0 - t)
    };
    let noise = simplex_noise_2d(30.0 * frequency * t, 10.0 * seed)
        + 0.5 * simplex_noise_2d(60.0 * frequency * t, 10.0 * seed + 23453.234534);
    base + envelope
        * (1.0 - (1.0 - magnitude).abs())
        * noise
        * attenuation_factor
        * attenuation_factor
}

/// Simplex noise 2D baku, implementasi sendiri dari algoritma umum.
/// Mengembalikan nilai kira-kira -1..1.
fn simplex_noise_2d(x: f64, y: f64) -> f64 {
    const GRADIENTS: [(f64, f64); 8] = [
        (1.0, 1.0),
        (-1.0, 1.0),
        (1.0, -1.0),
        (-1.0, -1.0),
        (1.0, 0.0),
        (-1.0, 0.0),
        (0.0, 1.0),
        (0.0, -1.0),
    ];
    // Permutasi tetap hasil acakan deterministik sederhana.
    let perm = |index: i64| -> usize {
        let mut value = (index as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15);
        value ^= value >> 29;
        value = value.wrapping_mul(0xBF58_476D_1CE4_E5B9);
        value ^= value >> 32;
        (value % 256) as usize
    };
    let skew_factor = 0.5 * (3.0_f64.sqrt() - 1.0);
    let unskew_factor = (3.0 - 3.0_f64.sqrt()) / 6.0;
    let skewed = (x + y) * skew_factor;
    let cell_x = (x + skewed).floor();
    let cell_y = (y + skewed).floor();
    let unskewed = (cell_x + cell_y) * unskew_factor;
    let x0 = x - (cell_x - unskewed);
    let y0 = y - (cell_y - unskewed);
    let (step_x, step_y) = if x0 > y0 { (1.0, 0.0) } else { (0.0, 1.0) };
    let corners = [
        (x0, y0, cell_x as i64, cell_y as i64),
        (
            x0 - step_x + unskew_factor,
            y0 - step_y + unskew_factor,
            cell_x as i64 + step_x as i64,
            cell_y as i64 + step_y as i64,
        ),
        (
            x0 - 1.0 + 2.0 * unskew_factor,
            y0 - 1.0 + 2.0 * unskew_factor,
            cell_x as i64 + 1,
            cell_y as i64 + 1,
        ),
    ];
    let mut total = 0.0;
    for (dx, dy, cell_i, cell_j) in corners {
        let falloff = 0.5 - dx * dx - dy * dy;
        if falloff <= 0.0 {
            continue;
        }
        let gradient = GRADIENTS[perm(cell_i + perm(cell_j) as i64) % 8];
        let falloff2 = falloff * falloff;
        total += falloff2 * falloff2 * (gradient.0 * dx + gradient.1 * dy);
    }
    // Skala baku simplex 2D agar rentangnya kira-kira -1..1.
    70.0 * total
}

#[cfg(test)]
mod easing_tests {
    use super::{easing_weight, Keyframe, TransformChannel};

    #[test]
    fn easing_belongs_to_the_keyframe_after_the_segment() {
        // Bedah APK tahap 4: nilai di antara dua keyframe memakai easing
        // keyframe sesudah segmen. Easing yang tertulis pada keyframe awal
        // tidak mengatur segmen sesudahnya.
        let kf = |t: f64, v: f64, easing: Option<&str>| Keyframe {
            t,
            values: vec![v],
            easing: easing.map(str::to_string),
        };
        let ease_in_out = Some("cubicBezier 0.42 0 0.58 1");
        let on_end = TransformChannel {
            static_values: None,
            keyframes: vec![kf(0.0, 0.0, None), kf(1.0, 1.0, ease_in_out)],
        };
        let quarter = on_end.sample(0.25).expect("nilai")[0];
        assert!(
            quarter < 0.25,
            "easing di keyframe akhir membengkokkan segmen: {quarter}"
        );
        let on_start = TransformChannel {
            static_values: None,
            keyframes: vec![kf(0.0, 0.0, ease_in_out), kf(1.0, 1.0, None)],
        };
        let quarter = on_start.sample(0.25).expect("nilai")[0];
        assert!(
            (quarter - 0.25).abs() < 1e-9,
            "easing di keyframe awal tidak mengatur segmen ini: {quarter}"
        );
        // Jalur tanpa alokasi renderer memakai arah yang sama.
        let quarter = on_end.sample_components(0.25, [0.0; 3]).expect("nilai")[0];
        assert!(quarter < 0.25);
    }

    fn weight(easing: &str, t: f64) -> f64 {
        easing_weight(easing, t).expect("easing dikenal")
    }

    #[test]
    fn linear_and_unknown() {
        assert_eq!(weight("linear", 0.3), 0.3);
        assert!(easing_weight("tidakdikenal 1 2", 0.5).is_none());
    }

    #[test]
    fn cubic_bezier_endpoints_clamps_and_extrapolation() {
        let ease = "cubicBezier 0.42 0 0.58 1";
        assert!(weight(ease, 0.0).abs() < 1e-9);
        assert!((weight(ease, 1.0) - 1.0).abs() < 1e-9);
        assert!((weight(ease, 0.5) - 0.5).abs() < 1e-6);
        // p2x=0 tidak dibatasi 0,05 seperti aplikasi, mengikuti
        // pengukuran hasil web: kurva 0,42 0 0 1 pada t 0,258 memberi
        // sekitar 0,405, bukan 0,344 versi berbatas.
        let unclamped = "cubicBezier 0.42 0 0 1";
        assert!((weight(unclamped, 0.258) - 0.405).abs() < 0.005);
        assert!(weight(unclamped, 0.25) < weight(unclamped, 0.5));
        assert!(weight(unclamped, 0.5) < weight(unclamped, 0.75));
        // t negatif ekstrapolasi linear kemiringan awal, bukan clamp ke 0.
        assert!(weight("cubicBezier 0.42 0 0.58 1", -0.1) <= 0.0);
        assert!(weight("cubicBezier 0.1 0.9 0.2 1", -0.1) < -0.5);
        // Diagonal berarti linear.
        assert_eq!(weight("cubicBezier 0.3 0.3 0.7 0.7", 0.4), 0.4);
    }

    #[test]
    fn elastic_oscillates_past_one_and_settles() {
        let elastic = "elastic 0.25 1 0.5 1";
        assert!(weight(elastic, 0.0).abs() < 1e-9);
        assert!((weight(elastic, 1.0) - 1.0).abs() < 1e-9);
        // Osilasi melewati 1 sesudah langkah pertama.
        let peak = (0..=100)
            .map(|i| weight(elastic, i as f64 / 100.0))
            .fold(f64::MIN, f64::max);
        assert!(peak > 1.05, "elastic melewati 1: {peak}");
        // Preset nyata Lugu v3: decay 0, magnitude 1.
        assert!((weight("elastic 0.5 1 0 1", 1.0) - 1.0).abs() < 1e-9);
    }

    #[test]
    fn elastic_step_is_a_staircase() {
        let easing = "elasticStep 0.2 0.5";
        assert_eq!(weight(easing, 0.0), 0.0);
        assert_eq!(weight(easing, 0.1), 0.0, "di bawah langkah pertama 0");
        assert!((weight(easing, 1.0) - 1.0).abs() < 1e-9);
        // Varian nama lama sama.
        assert_eq!(weight("elastic_steps 0.2 0.5", 0.6), weight(easing, 0.6));
        // Nilai di batas langkah mencapai tinggi tangganya.
        assert!((weight(easing, 0.4) - 0.4).abs() < 0.05);
    }

    #[test]
    fn bounce_touches_one_and_dips_back() {
        let easing = "bounce 0.3 0.8";
        assert_eq!(weight(easing, 0.0), 0.0);
        assert_eq!(weight(easing, 1.0), 1.0);
        // Tepi langkah pertama menyentuh 1 di t = firstStepLength/2.
        assert!((weight(easing, 0.15) - 1.0).abs() < 1e-9);
        // Tengah langkah kedua turun kembali ke 1-bounciness.
        let dip = weight(easing, 0.15 + 0.3 * 0.8 / 2.0);
        assert!((dip - 0.2).abs() < 1e-9, "bounce turun kembali: {dip}");
    }

    #[test]
    fn cyclic_repeats_and_ends_clean() {
        let easing = "cyclic 0.5 0 0.5 0 0";
        assert!(weight(easing, 0.0).abs() < 1e-9);
        // Puncak gelombang di tengah langkah.
        assert!((weight(easing, 0.25) - 1.0).abs() < 1e-9);
        assert!(weight(easing, 0.5).abs() < 1e-9, "gelombang berulang");
        assert!((weight(easing, 0.75) - 1.0).abs() < 1e-9);
        // Preset nyata Lugu v3 berakhir bersih di 0.
        assert_eq!(weight("cyclic 0.5005903 0 0.5 0 0", 1.0), 0.0);
        // Sharpness 1 berarti segitiga: seperempat langkah bernilai 0,5.
        assert!((weight("cyclic 0.5 1 0.5 0 0", 0.125) - 0.5).abs() < 1e-9);
        // Decay penuh menarik ujung ke 1.
        assert!((weight("cyclic 0.5 0 0.5 1 0", 1.0) - 1.0).abs() < 1e-9);
    }

    #[test]
    fn step_is_a_hard_staircase_with_optional_smoothing() {
        let hard = "step 0.25 0";
        assert_eq!(weight(hard, 0.0), 0.0);
        assert_eq!(weight(hard, 0.24), 0.0);
        assert_eq!(weight(hard, 0.25), 0.25);
        assert_eq!(weight(hard, 0.99), 0.75);
        assert_eq!(weight(hard, 1.0), 1.0);
        assert_eq!(weight("steps 0.25 0", 0.3), 0.25, "varian nama lama");
        // Smoothing membuat transisi di akhir langkah, bukan lompatan.
        let smooth = "step 0.25 0.5";
        let mid_transition = weight(smooth, 0.25 * 0.75);
        assert!(
            mid_transition > 0.0 && mid_transition < 0.25,
            "transisi smoothstep: {mid_transition}"
        );
        assert_eq!(weight(smooth, 0.1), 0.0, "sebelum transisi tetap tangga");
    }

    #[test]
    fn random_is_seeded_bounded_and_ends_clean() {
        let easing = "random 0.5 0.5 0.5 0.5 0.5 0";
        assert!(weight(easing, 0.0).abs() < 1e-9);
        assert!((weight(easing, 1.0) - 1.0).abs() < 1e-9);
        // Deterministik untuk benih yang sama, berbeda untuk benih lain.
        assert_eq!(weight(easing, 0.37), weight(easing, 0.37));
        assert_ne!(
            weight(easing, 0.37),
            weight("random 0.5 0.5 0.9 0.5 0.5 0", 0.37)
        );
        // Derau menggeser nilai dari garis linear di tengah.
        let deviates = (1..20).any(|i| {
            let t = i as f64 / 20.0;
            (weight(easing, t) - t).abs() > 0.01
        });
        assert!(deviates, "random menyimpang dari linear");
        // Warp di bawah 0,5 memperlambat awal.
        assert!(weight("random 0.5 0 0.5 0.5 0 0", 0.5) < 0.1);
    }

    #[test]
    fn reverse_wraps_the_base_easing() {
        // Reverse elastic preset nyata Lugu v3: mulai 0, selesai 1.
        let easing = "reverse elastic 0.5 1 0 1";
        assert!(weight(easing, 0.0).abs() < 1e-9);
        assert!((weight(easing, 1.0) - 1.0).abs() < 1e-9);
        // Reverse linear tetap linear, varian reversed sama.
        assert!((weight("reverse linear", 0.3) - 0.3).abs() < 1e-9);
        assert_eq!(
            weight("reversed bounce 0.3 0.8", 0.4),
            weight("reverse bounce 0.3 0.8", 0.4)
        );
        // Reverse bounce mulai dengan pantulan di awal, bukan di akhir.
        assert!(weight("reverse bounce 0.3 0.8", 0.85) < 0.9);
    }
}

/// Transformasi dasar satu layer. Channel yang kosong berarti tidak ditulis
/// di XML; pemakai memakai nilai bawaan (location tengah kanvas, scale 1,
/// rotation 0, opacity 1) sebagai pendekatan yang dicatat di docs.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct LayerTransform {
    pub location: TransformChannel,
    pub scale: TransformChannel,
    pub rotation: TransformChannel,
    pub opacity: TransformChannel,
}

impl LayerTransform {
    pub fn keyframe_count(&self) -> usize {
        self.location.keyframes.len()
            + self.scale.keyframes.len()
            + self.rotation.keyframes.len()
            + self.opacity.keyframes.len()
    }
}

/// Isi dan gaya satu layer teks dari XML preset. `content` adalah teks
/// elemen `content`, `font` atribut font mentah (contoh nyata berbentuk
/// `imported?name=HeadingNowTrial-47Extrabold.ttf`), `font_size` atribut
/// size, `wrap_width` dan `align` atribut pembungkus dan perataan,
/// `border_color` dan `border_size` dari elemen border, dan
/// `shadow_offset` dari elemen shadow. Warna isi teks memakai
/// `fill_color` layer bila ada; preset nyata juga memuat teks tanpa
/// fillColor yang tampil putih, jadi renderer memakai putih sebagai
/// bawaan pendekatan.
#[derive(Debug, Clone, PartialEq)]
pub struct TextLayer {
    pub content: String,
    pub font: Option<String>,
    pub font_size: Option<f64>,
    pub wrap_width: Option<f64>,
    pub align: Option<String>,
    pub border_color: Option<String>,
    pub border_size: Option<f64>,
    pub shadow_offset: Option<(f64, f64)>,
}

/// Satu layer dari XML preset. `order` adalah urutan dokumen (tumpukan),
/// `depth` kedalaman scene bersarang (0 untuk scene utama), `parent_id`
/// atribut `parent` bila layer menempel pada null object,
/// `embed_parent_id` id embedScene pemilik scene bersarang tempat layer
/// ini tinggal (None untuk scene utama), `shape_type` atribut `s`
/// (contohnya .rect dan .roundrect), `blending` atribut blending
/// yang sudah dibaca jadi BlendingMode (contoh nyata mask, id tak
/// dikenal dipertahankan sebagai Unknown), `corner_radius` properti
/// cornerRadius, dan
/// `size` properti size vec2 bila ada. Pada preset nyata size shape
/// media 540x960 adalah setengah kanvas, jadi size ditafsirkan sebagai
/// setengah bentang shape dari tengahnya.
#[derive(Debug, Clone, PartialEq)]
pub struct Layer {
    pub id: Option<String>,
    pub kind: String,
    pub label: Option<String>,
    pub start_ms: Option<i64>,
    pub end_ms: Option<i64>,
    pub order: usize,
    pub depth: usize,
    pub parent_id: Option<String>,
    pub embed_parent_id: Option<String>,
    pub hidden: bool,
    pub fill_type: Option<String>,
    pub media_uri: Option<String>,
    pub fill_color: Option<String>,
    pub shape_type: Option<String>,
    pub blending: Option<BlendingMode>,
    pub corner_radius: Option<f64>,
    pub text: Option<TextLayer>,
    pub size: Option<(f64, f64)>,
    pub transform: LayerTransform,
    pub effects: Vec<Effect>,
}

impl Layer {
    pub fn is_media(&self) -> bool {
        self.fill_type.as_deref() == Some("media") && self.media_uri.is_some()
    }

    /// Progres ternormalisasi layer pada waktu absolut scene utama.
    pub fn progress_at(&self, time_ms: f64) -> Option<f64> {
        let (start, end) = (self.start_ms? as f64, self.end_ms? as f64);
        if end <= start {
            return None;
        }
        Some(((time_ms - start) / (end - start)).clamp(0.0, 1.0))
    }

    pub fn active_at(&self, time_ms: f64) -> bool {
        match (self.start_ms, self.end_ms) {
            (Some(start), Some(end)) => time_ms >= start as f64 && time_ms < end as f64,
            _ => false,
        }
    }
}

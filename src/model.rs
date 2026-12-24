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
    pub start_ms: Option<u64>,
    pub end_ms: Option<u64>,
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
/// `locallyApplied` sebagaimana tertulis; semantik persisnya belum
/// terverifikasi dan dicatat di docs/format-notes.md.
#[derive(Debug, Clone, PartialEq)]
pub struct Effect {
    pub id: String,
    pub locally_applied: bool,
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
    /// diinterpolasi linear, atau mengikuti cubicBezier bila keyframe awal
    /// segmen membawa easing `cubicBezier x1 y1 x2 y2`. Easing lain
    /// (elastic, cyclic, dan sejenisnya) belum ditafsirkan dan jatuh ke
    /// linear; arah easing (melekat pada keyframe awal segmen) adalah
    /// asumsi yang dicatat di docs/format-notes.md.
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
                let weight = a
                    .easing
                    .as_deref()
                    .and_then(|easing| cubic_bezier_weight(easing, raw))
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
                let weight = a
                    .easing
                    .as_deref()
                    .and_then(|easing| cubic_bezier_weight(easing, raw))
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

/// Bobot easing cubicBezier pada progres x: selesaikan kurva Bezier kubik
/// dengan titik kontrol (x1,y1) dan (x2,y2) secara numerik (bisection).
fn cubic_bezier_weight(easing: &str, x: f64) -> Option<f64> {
    let mut parts = easing.split_whitespace();
    if parts.next()? != "cubicBezier" {
        return None;
    }
    let coords: Vec<f64> = parts.filter_map(|p| p.parse().ok()).collect();
    if coords.len() != 4 {
        return None;
    }
    let (x1, y1, x2, y2) = (coords[0], coords[1], coords[2], coords[3]);
    let bezier = |t: f64, a: f64, b: f64| {
        let u = 1.0 - t;
        3.0 * u * u * t * a + 3.0 * u * t * t * b + t * t * t
    };
    let x = x.clamp(0.0, 1.0);
    let (mut lo, mut hi) = (0.0_f64, 1.0_f64);
    for _ in 0..40 {
        let mid = (lo + hi) / 2.0;
        if bezier(mid, x1, x2) < x {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    Some(bezier((lo + hi) / 2.0, y1, y2))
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
/// (contoh nyata mask), `corner_radius` properti cornerRadius, dan
/// `size` properti size vec2 bila ada. Pada preset nyata size shape
/// media 540x960 adalah setengah kanvas, jadi size ditafsirkan sebagai
/// setengah bentang shape dari tengahnya.
#[derive(Debug, Clone, PartialEq)]
pub struct Layer {
    pub id: Option<String>,
    pub kind: String,
    pub label: Option<String>,
    pub start_ms: Option<u64>,
    pub end_ms: Option<u64>,
    pub order: usize,
    pub depth: usize,
    pub parent_id: Option<String>,
    pub embed_parent_id: Option<String>,
    pub hidden: bool,
    pub fill_type: Option<String>,
    pub media_uri: Option<String>,
    pub fill_color: Option<String>,
    pub shape_type: Option<String>,
    pub blending: Option<String>,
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

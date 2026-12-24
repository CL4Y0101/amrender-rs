//! Render MP4 dasar dari folder kerja hasil `prepare`.
//!
//! Bila project.xml di folder kerja memuat layer media dengan timing,
//! render memakai rentang waktu layer nyata dan transformasi dasar
//! (location, scale, rotation, opacity) yang diinterpolasi dari keyframe,
//! termasuk transformasi parent null object. Bila timing tidak tersedia,
//! render jatuh kembali ke pembagian rata antar slot dengan zoom perlahan
//! dan crossfade, dan mode itu dicatat di laporan. Ini tetap BUKAN render
//! scene Alight Motion: kedua belas jenis efek inventaris Lugu v3
//! ditafsirkan sebagai pendekatan di crate::effects, termasuk motion
//! blur subframe temporal, sedangkan teks, mask, blending, efek di luar
//! inventaris itu, dan geometri persis layer belum ditiru dan
//! dilaporkan di laporan render. Gambar slot diperlakukan menutupi penuh
//! kanvas pada scale 1 sebagai pendekatan yang dicatat di
//! docs/format-notes.md.

use crate::effects::{
    exposure_lut, fade_alpha, flip_axis_scale, is_interpreted, lift_lut, motion_blur_samples,
    oscillate_offset, shake_offset, spin_degrees, MotionBlurParams, SwirlParams, TileParams,
    WarpBlurParams, WavewarpParams,
};
use crate::model::{Layer, Preset};
use crate::parser::parse_preset_file;
use crate::workspace::read_manifest;
use serde_json::Value;
use std::fmt;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Instant;

/// Penghitung profil render per kategori, aktif bila AMRENDER_PROFILE
/// diatur. Nilainya akumulasi waktu thread penggambar dalam nanodetik,
/// jadi pada render paralel totalnya bisa melebihi waktu dinding.
pub mod profile {
    use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
    use std::time::Instant;

    pub static ENABLED: AtomicBool = AtomicBool::new(false);
    pub static MEDIA_NS: AtomicU64 = AtomicU64::new(0);
    pub static ADJUSTMENT_NS: AtomicU64 = AtomicU64::new(0);
    pub static SHAPE_NS: AtomicU64 = AtomicU64::new(0);
    pub static TEXT_NS: AtomicU64 = AtomicU64::new(0);
    pub static WRITE_NS: AtomicU64 = AtomicU64::new(0);

    pub fn init_from_env() {
        ENABLED.store(
            std::env::var_os("AMRENDER_PROFILE").is_some(),
            Ordering::Relaxed,
        );
    }

    pub fn enabled() -> bool {
        ENABLED.load(Ordering::Relaxed)
    }

    /// Penjaga waktu satu kategori; catat saat dibuang.
    pub struct Guard {
        counter: &'static AtomicU64,
        started: Option<Instant>,
    }

    pub fn guard(counter: &'static AtomicU64) -> Guard {
        Guard {
            counter,
            started: enabled().then(Instant::now),
        }
    }

    impl Drop for Guard {
        fn drop(&mut self) {
            if let Some(started) = self.started {
                self.counter
                    .fetch_add(started.elapsed().as_nanos() as u64, Ordering::Relaxed);
            }
        }
    }

    pub fn report() -> Option<String> {
        if !enabled() {
            return None;
        }
        let seconds = |counter: &AtomicU64| counter.load(Ordering::Relaxed) as f64 / 1e9;
        Some(format!(
            "profil render (akumulasi thread): media {:.2} dtk, lapisan penyesuaian {:.2} dtk, shape {:.2} dtk, teks {:.2} dtk, tulis ffmpeg {:.2} dtk",
            seconds(&MEDIA_NS),
            seconds(&ADJUSTMENT_NS),
            seconds(&SHAPE_NS),
            seconds(&TEXT_NS),
            seconds(&WRITE_NS),
        ))
    }
}

/// Zoom maksimum di akhir segmen slot (1,0 berarti tanpa zoom).
pub const MAX_ZOOM: f64 = 1.08;
/// Durasi crossfade antar slot dalam detik.
pub const CROSSFADE_SECONDS: f64 = 0.5;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RenderPlan {
    pub preset_title: String,
    pub width: u32,
    pub height: u32,
    pub fps: u32,
    pub duration_ms: u64,
    pub media_inputs: Vec<PathBuf>,
    pub output: PathBuf,
    pub include_audio: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RenderError {
    InvalidDimensions { width: u32, height: u32 },
    Message(String),
}

impl fmt::Display for RenderError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidDimensions { width, height } => {
                write!(
                    f,
                    "dimensi render harus genap untuk H.264: {width}x{height}"
                )
            }
            Self::Message(message) => write!(f, "{message}"),
        }
    }
}

impl std::error::Error for RenderError {}

fn msg(message: impl Into<String>) -> RenderError {
    RenderError::Message(message.into())
}

impl RenderPlan {
    pub fn from_preset(
        preset: &Preset,
        media_inputs: Vec<PathBuf>,
        output: PathBuf,
        target_height: Option<u32>,
        fps: Option<u32>,
    ) -> Result<Self, RenderError> {
        let (width, height) = scaled_dimensions(preset.width, preset.height, target_height);
        if width % 2 != 0 || height % 2 != 0 {
            return Err(RenderError::InvalidDimensions { width, height });
        }
        Ok(Self {
            preset_title: preset.title.clone(),
            width,
            height,
            fps: fps.unwrap_or(preset.fps),
            duration_ms: preset.duration_ms,
            media_inputs,
            output,
            include_audio: preset.has_audio(),
        })
    }

    pub fn ffmpeg_args(&self) -> Vec<String> {
        ffmpeg_render_args(
            self.width,
            self.height,
            self.fps,
            None,
            self.duration_ms as f64 / 1000.0,
            &self.output,
        )
    }
}

/// Argumen ffmpeg: frame RGB24 mentah dari stdin, audio opsional sebagai
/// input kedua, encode libx264 yuv420p dan AAC, dipotong ke durasi preset.
pub fn ffmpeg_render_args(
    width: u32,
    height: u32,
    fps: u32,
    audio: Option<&Path>,
    duration_seconds: f64,
    output: &Path,
) -> Vec<String> {
    let mut args = vec![
        "-y".to_string(),
        "-f".to_string(),
        "rawvideo".to_string(),
        "-pix_fmt".to_string(),
        "rgb24".to_string(),
        "-s".to_string(),
        format!("{width}x{height}"),
        "-r".to_string(),
        fps.to_string(),
        "-i".to_string(),
        "pipe:0".to_string(),
    ];
    if let Some(audio) = audio {
        args.push("-i".to_string());
        args.push(audio.to_string_lossy().into_owned());
    }
    args.extend([
        "-t".to_string(),
        format!("{duration_seconds:.3}"),
        "-c:v".to_string(),
        "libx264".to_string(),
        "-pix_fmt".to_string(),
        "yuv420p".to_string(),
        "-preset".to_string(),
        "veryfast".to_string(),
        "-crf".to_string(),
        "20".to_string(),
    ]);
    if audio.is_some() {
        args.extend([
            "-map".to_string(),
            "0:v:0".to_string(),
            "-map".to_string(),
            "1:a:0".to_string(),
            "-c:a".to_string(),
            "aac".to_string(),
            "-b:a".to_string(),
            "160k".to_string(),
        ]);
    } else {
        args.push("-an".to_string());
    }
    args.push("-movflags".to_string());
    args.push("+faststart".to_string());
    args.push(output.to_string_lossy().into_owned());
    args
}

/// Jumlah frame untuk durasi dan FPS tertentu, dibulatkan ke atas supaya
/// durasi output mendekati durasi preset.
pub fn frame_count(duration_ms: u64, fps: u32) -> u64 {
    if fps == 0 {
        return 0;
    }
    (duration_ms * fps as u64).div_ceil(1000)
}

/// Pembagian waktu slot: segmen sama rata. Mengembalikan (indeks slot,
/// progres 0..1 di dalam segmen, slot berikutnya dan bobot crossfade bila
/// sedang di jendela crossfade akhir segmen).
pub fn slot_at_time(
    time_seconds: f64,
    duration_seconds: f64,
    slot_count: usize,
) -> (usize, f64, Option<(usize, f64)>) {
    if slot_count == 0 || duration_seconds <= 0.0 {
        return (0, 0.0, None);
    }
    let segment = duration_seconds / slot_count as f64;
    let clamped = time_seconds.clamp(0.0, duration_seconds);
    let index = ((clamped / segment) as usize).min(slot_count - 1);
    let progress = ((clamped - index as f64 * segment) / segment).clamp(0.0, 1.0);
    let fade = if index + 1 < slot_count {
        let fade_start = segment - CROSSFADE_SECONDS.min(segment / 2.0);
        let local = clamped - index as f64 * segment;
        if local > fade_start {
            let weight = ((local - fade_start) / (segment - fade_start)).clamp(0.0, 1.0);
            Some((index + 1, weight))
        } else {
            None
        }
    } else {
        None
    };
    (index, progress, fade)
}

fn scaled_dimensions(width: u32, height: u32, target_height: Option<u32>) -> (u32, u32) {
    let Some(target_height) = target_height else {
        return (make_even(width), make_even(height));
    };
    if height == 0 {
        return (make_even(width), make_even(target_height));
    }
    let scaled_width = ((width as f64 * target_height as f64) / height as f64).round() as u32;
    (make_even(scaled_width), make_even(target_height))
}

fn make_even(value: u32) -> u32 {
    if value % 2 == 0 {
        value
    } else {
        value + 1
    }
}

#[derive(Debug, Clone)]
pub struct WorkdirRenderReport {
    pub output: PathBuf,
    pub width: u32,
    pub height: u32,
    pub fps: u32,
    pub frames: u64,
    pub duration_seconds: f64,
    pub slot_count: usize,
    pub timing_mode: String,
    /// Efek yang ditafsirkan renderer pada render ini: (ID, jumlah).
    pub interpreted_effects: Vec<(String, usize)>,
    /// Efek yang ada di preset tetapi belum ditafsirkan: (ID, jumlah).
    /// Dilaporkan jelas, bukan diam-diam diabaikan.
    pub uninterpreted_effects: Vec<(String, usize)>,
    pub replaced_slots: Vec<usize>,
    /// Catatan render, misalnya font sistem pengganti untuk teks preset.
    pub notes: Vec<String>,
    pub audio_file: Option<PathBuf>,
    pub size_bytes: u64,
    pub elapsed_seconds: f64,
}

fn ffmpeg_program() -> String {
    std::env::var("AMRENDER_FFMPEG").unwrap_or_else(|_| "ffmpeg".to_string())
}

fn ensure_ffmpeg() -> Result<String, RenderError> {
    let program = ffmpeg_program();
    match Command::new(&program).arg("-version").output() {
        Ok(out) if out.status.success() => Ok(program),
        Ok(out) => Err(msg(format!(
            "ffmpeg ({program}) gagal dijalankan: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        ))),
        Err(e) => Err(msg(format!(
            "ffmpeg tidak ditemukan ({program}): {e}. Pasang ffmpeg lalu coba lagi, atau atur AMRENDER_FFMPEG ke path ffmpeg."
        ))),
    }
}

/// Gambar slot dari manifest: pengganti didahulukan, selain itu aset slot.
fn slot_images(
    workdir: &Path,
    manifest: &Value,
) -> Result<Vec<(usize, PathBuf, bool)>, RenderError> {
    let slots = manifest
        .get("slots")
        .and_then(Value::as_array)
        .ok_or_else(|| msg("manifest tidak memuat daftar slot, folder kerja tidak valid"))?;
    let mut images = Vec::new();
    for slot in slots {
        let index = slot.get("index").and_then(Value::as_u64).unwrap_or(0) as usize;
        let replacement = slot
            .get("replacement")
            .and_then(|r| r.get("file"))
            .and_then(Value::as_str);
        let relative = replacement.or_else(|| slot.get("asset_file").and_then(Value::as_str));
        let Some(relative) = relative else {
            return Err(msg(format!(
                "slot {index} tidak punya aset terunduh atau pengganti di folder kerja"
            )));
        };
        let path = workdir.join(relative);
        if !path.exists() {
            return Err(msg(format!(
                "berkas gambar slot {index} hilang: {}",
                path.display()
            )));
        }
        images.push((index, path, replacement.is_some()));
    }
    if images.is_empty() {
        return Err(msg("preset tidak punya slot gambar untuk dirender"));
    }
    Ok(images)
}

/// Berkas audio pertama dari daftar aset manifest yang terunduh.
fn audio_file(workdir: &Path, manifest: &Value) -> Option<PathBuf> {
    manifest
        .get("assets")
        .and_then(Value::as_array)?
        .iter()
        .find(|asset| {
            asset.get("ok").and_then(Value::as_bool) == Some(true)
                && asset
                    .get("mime_type")
                    .and_then(Value::as_str)
                    .map(|mime| mime.starts_with("audio/"))
                    .unwrap_or(false)
        })
        .and_then(|asset| asset.get("file").and_then(Value::as_str))
        .map(|relative| workdir.join(relative))
        .filter(|path| path.exists())
}

/// Siapkan gambar dasar slot: crop tengah rasio output, diskalakan ke
/// ukuran zoom maksimum supaya zoom perlahan tinggal crop menyempit.
fn base_image(path: &Path, out_w: u32, out_h: u32) -> Result<image::RgbImage, RenderError> {
    let img = image::open(path)
        .map_err(|e| {
            msg(format!(
                "gambar slot tidak terbaca ({}): {e}",
                path.display()
            ))
        })?
        .to_rgb8();
    let base_w = ((out_w as f64 * MAX_ZOOM).round() as u32).max(out_w);
    let base_h = ((out_h as f64 * MAX_ZOOM).round() as u32).max(out_h);
    let (iw, ih) = (img.width(), img.height());
    let ratio = base_w as f64 / base_h as f64;
    let (crop_w, crop_h) = if iw as f64 / ih as f64 > ratio {
        (((ih as f64 * ratio) as u32).max(1), ih)
    } else {
        (iw, ((iw as f64 / ratio) as u32).max(1))
    };
    let cropped =
        image::imageops::crop_imm(&img, (iw - crop_w) / 2, (ih - crop_h) / 2, crop_w, crop_h)
            .to_image();
    Ok(image::imageops::resize(
        &cropped,
        base_w,
        base_h,
        image::imageops::FilterType::CatmullRom,
    ))
}

/// Satu frame slot pada progres segmen: crop menyempit dari ukuran dasar
/// ke ukuran output mengikuti zoom, lalu resize ke output.
fn slot_frame(base: &image::RgbImage, progress: f64, out_w: u32, out_h: u32) -> image::RgbImage {
    let zoom = 1.0 + (MAX_ZOOM - 1.0) * progress.clamp(0.0, 1.0);
    let crop_w = ((base.width() as f64 / zoom).round() as u32).clamp(1, base.width());
    let crop_h = ((base.height() as f64 / zoom).round() as u32).clamp(1, base.height());
    let cropped = image::imageops::crop_imm(
        base,
        (base.width() - crop_w) / 2,
        (base.height() - crop_h) / 2,
        crop_w,
        crop_h,
    )
    .to_image();
    if crop_w == out_w && crop_h == out_h {
        cropped
    } else {
        image::imageops::resize(
            &cropped,
            out_w,
            out_h,
            image::imageops::FilterType::Triangle,
        )
    }
}

fn blend(a: &image::RgbImage, b: &image::RgbImage, weight_b: f64) -> image::RgbImage {
    let w = weight_b.clamp(0.0, 1.0) as f32;
    let mut out = a.clone();
    for (pa, pb) in out.pixels_mut().zip(b.pixels()) {
        for c in 0..3 {
            pa[c] = (pa[c] as f32 * (1.0 - w) + pb[c] as f32 * w).round() as u8;
        }
    }
    out
}

/// Transformasi terhitung satu layer pada satu waktu, dalam koordinat output.
#[derive(Debug, Clone, Copy)]
struct Affine {
    // Matriks 2x2 dan translasi: out = center + M * (src - center) + t.
    a: f64,
    b: f64,
    c: f64,
    d: f64,
    tx: f64,
    ty: f64,
    opacity: f64,
}

impl Affine {
    fn compose(self, inner: Self) -> Self {
        Self {
            a: self.a * inner.a + self.b * inner.c,
            b: self.a * inner.b + self.b * inner.d,
            c: self.c * inner.a + self.d * inner.c,
            d: self.c * inner.b + self.d * inner.d,
            tx: self.a * inner.tx + self.b * inner.ty + self.tx,
            ty: self.c * inner.tx + self.d * inner.ty + self.ty,
            opacity: self.opacity * inner.opacity,
        }
    }
}

/// Nilai channel dengan bawaan: komponen yang tidak ada memakai `default`.
fn channel_values(
    channel: &crate::model::TransformChannel,
    progress: f64,
    default: [f64; 3],
) -> [f64; 3] {
    channel
        .sample_components(progress, default)
        .unwrap_or(default)
}

/// Affine satu layer pada waktu absolut, diskalakan dari koordinat preset
/// ke koordinat output. Location bawaan adalah tengah kanvas preset.
/// Bila `freeze` diberikan (waktu tengah frame dan parameter motion
/// blur), channel yang tidak dipakai motion blur dibaca pada waktu
/// tengah, channel lain pada `time_ms` sampel subframe.
#[allow(clippy::too_many_arguments)]
fn layer_affine(
    layer: &Layer,
    time_ms: f64,
    preset_w: u32,
    preset_h: u32,
    out_w: u32,
    out_h: u32,
    freeze: Option<(f64, MotionBlurParams)>,
) -> Affine {
    let progress = layer.progress_at(time_ms).unwrap_or(0.0);
    let frozen = freeze
        .map(|(center_ms, params)| (layer.progress_at(center_ms).unwrap_or(progress), params));
    let pick = |use_channel: fn(&MotionBlurParams) -> bool| match frozen {
        Some((frozen_progress, params)) if !use_channel(&params) => frozen_progress,
        _ => progress,
    };
    let center = [preset_w as f64 / 2.0, preset_h as f64 / 2.0];
    let location = channel_values(
        &layer.transform.location,
        pick(|p| p.use_pos),
        [center[0], center[1], 0.0],
    );
    let scale = channel_values(
        &layer.transform.scale,
        pick(|p| p.use_scale),
        [1.0, 1.0, 0.0],
    );
    let rotation = channel_values(
        &layer.transform.rotation,
        pick(|p| p.use_angle),
        [0.0, 0.0, 0.0],
    )[0];
    let opacity = channel_values(&layer.transform.opacity, progress, [1.0, 0.0, 0.0])[0];
    let ratio_x = out_w as f64 / preset_w.max(1) as f64;
    let ratio_y = out_h as f64 / preset_h.max(1) as f64;
    let radians = rotation.to_radians();
    let (sin, cos) = radians.sin_cos();
    Affine {
        a: cos * scale[0],
        b: -sin * scale[1],
        c: sin * scale[0],
        d: cos * scale[1],
        tx: (location[0] - center[0]) * ratio_x,
        ty: (location[1] - center[1]) * ratio_y,
        opacity: opacity.clamp(0.0, 1.0),
    }
}

/// Gambar dasar slot untuk jalur timing: crop tengah rasio output lalu
/// diskalakan ke ukuran output dengan filter Triangle. Sampling
/// bilinear titik dari resolusi asli menimbulkan moire pada gambar detail,
/// jadi gambar dasar sengaja didekatkan ke resolusi output.
fn timing_base_image(path: &Path, out_w: u32, out_h: u32) -> Result<image::RgbImage, RenderError> {
    let img = image::open(path)
        .map_err(|e| {
            msg(format!(
                "gambar slot tidak terbaca ({}): {e}",
                path.display()
            ))
        })?
        .to_rgb8();
    let (base_w, base_h) = (out_w, out_h);
    let (iw, ih) = (img.width(), img.height());
    let ratio = base_w as f64 / base_h as f64;
    let (crop_w, crop_h) = if iw as f64 / ih as f64 > ratio {
        (((ih as f64 * ratio) as u32).max(1), ih)
    } else {
        (iw, ((iw as f64 / ratio) as u32).max(1))
    };
    let cropped =
        image::imageops::crop_imm(&img, (iw - crop_w) / 2, (ih - crop_h) / 2, crop_w, crop_h)
            .to_image();
    Ok(image::imageops::resize(
        &cropped,
        base_w,
        base_h,
        image::imageops::FilterType::Triangle,
    ))
}

#[inline]
fn sample_bilinear(img: &image::RgbImage, x: f64, y: f64) -> Option<[f64; 3]> {
    let (width, height) = (img.width(), img.height());
    if x < 0.0 || y < 0.0 || x > (width - 1) as f64 || y > (height - 1) as f64 {
        return None;
    }
    let x0 = x.floor() as u32;
    let y0 = y.floor() as u32;
    let x1 = (x0 + 1).min(width - 1);
    let y1 = (y0 + 1).min(height - 1);
    let fx = x - x0 as f64;
    let fy = y - y0 as f64;
    let raw = img.as_raw();
    let stride = width as usize * 3;
    let at = |px: u32, py: u32, c: usize| raw[py as usize * stride + px as usize * 3 + c] as f64;
    let mut out = [0.0; 3];
    for (c, slot) in out.iter_mut().enumerate() {
        let top = at(x0, y0, c) * (1.0 - fx) + at(x1, y0, c) * fx;
        let bottom = at(x0, y1, c) * (1.0 - fx) + at(x1, y1, c) * fx;
        *slot = top * (1.0 - fy) + bottom * fy;
    }
    Some(out)
}

#[cfg(test)]
fn parse_hex_color(raw: &str) -> Option<[u8; 3]> {
    let hex = raw.strip_prefix('#')?;
    // Format teramati #aarrggbb; alpha diabaikan, opacity layer yang dipakai.
    let rgb = if hex.len() == 8 { &hex[2..] } else { hex };
    if rgb.len() != 6 {
        return None;
    }
    Some([
        u8::from_str_radix(&rgb[0..2], 16).ok()?,
        u8::from_str_radix(&rgb[2..4], 16).ok()?,
        u8::from_str_radix(&rgb[4..6], 16).ok()?,
    ])
}

/// Affine layer lengkap pada satu waktu: transformasi layer, parent null
/// object, dan efek yang mengubah affine (oscillate3, shake2, spin,
/// flip3, fade). Efek koordinat dan warna ditangani saat sampling.
#[allow(clippy::too_many_arguments)]
fn prepared_affine(
    preset: &Preset,
    parents: &std::collections::HashMap<String, usize>,
    layer: &Layer,
    time_ms: f64,
    out_w: u32,
    out_h: u32,
    freeze: Option<(f64, MotionBlurParams)>,
) -> Affine {
    let mut affine = layer_affine(
        layer,
        time_ms,
        preset.width,
        preset.height,
        out_w,
        out_h,
        freeze,
    );
    if let Some(parent) = layer
        .parent_id
        .as_ref()
        .and_then(|parent_id| parents.get(parent_id))
        .map(|index| &preset.layers[*index])
    {
        let parent_affine = layer_affine(
            parent,
            time_ms,
            preset.width,
            preset.height,
            out_w,
            out_h,
            freeze,
        );
        affine = parent_affine.compose(affine);
    }
    let progress = layer.progress_at(time_ms).unwrap_or(0.0);
    let elapsed_seconds = layer
        .start_ms
        .map(|start| ((time_ms - start as f64) / 1000.0).max(0.0))
        .unwrap_or(0.0);
    let remaining_seconds = layer
        .end_ms
        .map(|end| ((end as f64 - time_ms) / 1000.0).max(0.0))
        .unwrap_or(0.0);
    let ratio_x = out_w as f64 / preset.width.max(1) as f64;
    let ratio_y = out_h as f64 / preset.height.max(1) as f64;
    for effect in &layer.effects {
        match effect.id.as_str() {
            "com.alightcreative.effects.oscillate3" => {
                let (dx, dy) = oscillate_offset(effect, progress, elapsed_seconds);
                affine.tx += dx * ratio_x;
                affine.ty += dy * ratio_y;
            }
            "com.alightcreative.effects.shake2" => {
                let (dx, dy) = shake_offset(effect, progress, elapsed_seconds);
                affine.tx += dx * ratio_x;
                affine.ty += dy * ratio_y;
            }
            "com.alightcreative.effects.spin" => {
                let radians = spin_degrees(effect, progress, elapsed_seconds).to_radians();
                let (sin, cos) = radians.sin_cos();
                let spin = Affine {
                    a: cos,
                    b: -sin,
                    c: sin,
                    d: cos,
                    tx: 0.0,
                    ty: 0.0,
                    opacity: 1.0,
                };
                affine = spin.compose(affine);
            }
            "com.alightcreative.effects.flip3" => {
                let (axis_degrees, axis_scale) = flip_axis_scale(effect, progress);
                let radians = axis_degrees.to_radians();
                let (sin, cos) = radians.sin_cos();
                // R(axis) * diag(1, axis_scale) * R(-axis): komponen
                // sepanjang sumbu tetap, tegak lurus menyusut.
                let flip = Affine {
                    a: cos * cos + axis_scale * sin * sin,
                    b: (1.0 - axis_scale) * sin * cos,
                    c: (1.0 - axis_scale) * sin * cos,
                    d: sin * sin + axis_scale * cos * cos,
                    tx: 0.0,
                    ty: 0.0,
                    opacity: 1.0,
                };
                affine = flip.compose(affine);
            }
            "com.alightcreative.effects.fade" => {
                affine.opacity *= fade_alpha(effect, progress, elapsed_seconds, remaining_seconds);
            }
            _ => {}
        }
    }
    affine
}

/// Keadaan sampling satu layer pada satu waktu: affine, tile, LUT warna
/// (exposure lalu lift), dan efek koordinat wavewarp2, swirl4, warpblur.
struct LayerSample {
    affine: Affine,
    tile: Option<TileParams>,
    exposure: Option<std::sync::Arc<[f64; 256]>>,
    lift: Option<std::sync::Arc<[f64; 256]>>,
    wavewarp: Option<WavewarpParams>,
    swirl: Option<SwirlParams>,
    warpblur: Option<WarpBlurParams>,
}

/// LUT exposure di-cache menurut parameternya: banyak layer dan sampel
/// subframe memakai nilai yang sama, sedangkan menghitungnya berarti
/// 256 pangkat per sampel.
fn cached_exposure_lut(exposure: f64, gamma: f64, offset: f64) -> std::sync::Arc<[f64; 256]> {
    use std::collections::HashMap;
    use std::sync::{Arc, Mutex, OnceLock};
    static CACHE: OnceLock<Mutex<HashMap<(u64, u64, u64), Arc<[f64; 256]>>>> = OnceLock::new();
    let cache = CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    let key = (exposure.to_bits(), gamma.to_bits(), offset.to_bits());
    if let Ok(guard) = cache.lock() {
        if let Some(hit) = guard.get(&key) {
            return Arc::clone(hit);
        }
    }
    let lut = Arc::new(exposure_lut(exposure, gamma, offset));
    if let Ok(mut guard) = cache.lock() {
        guard.insert(key, Arc::clone(&lut));
    }
    lut
}

fn cached_lift_lut(fill: f64) -> std::sync::Arc<[f64; 256]> {
    use std::collections::HashMap;
    use std::sync::{Arc, Mutex, OnceLock};
    static CACHE: OnceLock<Mutex<HashMap<u64, Arc<[f64; 256]>>>> = OnceLock::new();
    let cache = CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    if let Ok(guard) = cache.lock() {
        if let Some(hit) = guard.get(&fill.to_bits()) {
            return Arc::clone(hit);
        }
    }
    let lut = Arc::new(lift_lut(fill));
    if let Ok(mut guard) = cache.lock() {
        guard.insert(fill.to_bits(), Arc::clone(&lut));
    }
    lut
}

fn layer_sample(
    preset: &Preset,
    parents: &std::collections::HashMap<String, usize>,
    layer: &Layer,
    time_ms: f64,
    out_w: u32,
    out_h: u32,
    freeze: Option<(f64, MotionBlurParams)>,
) -> LayerSample {
    let progress = layer.progress_at(time_ms).unwrap_or(0.0);
    let mut sample = LayerSample {
        affine: prepared_affine(preset, parents, layer, time_ms, out_w, out_h, freeze),
        tile: None,
        exposure: None,
        lift: None,
        wavewarp: None,
        swirl: None,
        warpblur: None,
    };
    for effect in &layer.effects {
        match effect.id.as_str() {
            "com.alightcreative.effects.tile" => {
                sample.tile = Some(TileParams::from_effect(effect, progress));
            }
            "com.alightcreative.effects.exposure" => {
                sample.exposure = Some(cached_exposure_lut(
                    effect.value_at("exposure", progress, 0.0),
                    effect.value_at("gamma", progress, 1.0),
                    effect.value_at("offset", progress, 0.0),
                ));
            }
            "com.alightcreative.effects.lift" => {
                sample.lift = Some(cached_lift_lut(effect.value_at("fill", progress, 0.0)));
            }
            "com.alightcreative.effects.wavewarp2" => {
                sample.wavewarp = Some(WavewarpParams::from_effect(effect, progress))
            }
            "com.alightcreative.effects.swirl4" => {
                sample.swirl = Some(SwirlParams::from_effect(effect, progress))
            }
            "com.alightcreative.effects.warpblur" => {
                sample.warpblur = Some(WarpBlurParams::from_effect(effect, progress));
            }
            _ => {}
        }
    }
    sample
}

/// Warna satu piksel output dari layer pada keadaan sampling tertentu.
/// None berarti piksel di luar gambar layer (transparan). Warpblur
/// merata-rata tiga tap sepanjang arah parr sebagai pendekatan blur.
#[allow(clippy::too_many_arguments)]
#[inline]
fn sample_layer_pixel(
    preset: &Preset,
    sample: &LayerSample,
    base: &image::RgbImage,
    x: u32,
    y: u32,
    out_w: u32,
    out_h: u32,
) -> Option<[f64; 3]> {
    let affine = sample.affine;
    let det = affine.a * affine.d - affine.b * affine.c;
    if det.abs() < 1e-9 || affine.opacity <= 0.0 {
        return None;
    }
    let center = (out_w as f64 / 2.0, out_h as f64 / 2.0);
    let dx = x as f64 + 0.5 - center.0 - affine.tx;
    let dy = y as f64 + 0.5 - center.1 - affine.ty;
    let mut src_x = center.0 + (affine.d * dx - affine.b * dy) / det;
    let mut src_y = center.1 + (-affine.c * dx + affine.a * dy) / det;
    let ratio_x = out_w as f64 / preset.width.max(1) as f64;
    let ratio_y = out_h as f64 / preset.height.max(1) as f64;
    // Efek koordinat bekerja pada titik ternormalisasi kanvas.
    if sample.swirl.is_some() || sample.wavewarp.is_some() || sample.warpblur.is_some() {
        let (mut nx, mut ny) = (src_x / out_w as f64, src_y / out_h as f64);
        if let Some(swirl) = sample.swirl {
            (nx, ny) = swirl.point(nx, ny);
        }
        src_x = nx * out_w as f64;
        src_y = ny * out_h as f64;
        if let Some(wavewarp) = sample.wavewarp {
            let (ox, oy) = wavewarp.offset(nx, ny);
            src_x -= ox * ratio_x;
            src_y -= oy * ratio_y;
        }
    }
    let base_ratio_x = base.width() as f64 / out_w as f64;
    let base_ratio_y = base.height() as f64 / out_h as f64;
    let sample_at = |sx: f64, sy: f64| -> Option<[f64; 3]> {
        let (mut px, mut py) = (sx * base_ratio_x, sy * base_ratio_y);
        if let Some(tile) = sample.tile {
            (px, py) = tile.wrap(px, py, base.width() as f64, base.height() as f64);
            px = px.min((base.width() - 1) as f64);
            py = py.min((base.height() - 1) as f64);
        }
        sample_bilinear(base, px, py)
    };
    let mut color = match sample.warpblur {
        Some(warp) if warp.intensity > 0.0 => {
            let (nx, ny) = (src_x / out_w as f64, src_y / out_h as f64);
            let (ox, oy) = warp.offset(nx, ny);
            let (cx, cy) = (src_x - ox * ratio_x, src_y - oy * ratio_y);
            // Tiga tap sepanjang parr: tengah dan dua sisi sejauh
            // setengah jarak warp, dirata-rata sebagai blur pendekatan.
            let (tx, ty) = (
                warp.parr[0] * warp.intensity * 0.5 * ratio_x,
                warp.parr[1] * warp.intensity * 0.5 * ratio_y,
            );
            let mut sum = [0.0; 3];
            let mut taps = 0.0;
            for (sx, sy) in [(cx - tx, cy - ty), (cx, cy), (cx + tx, cy + ty)] {
                if let Some(tap) = sample_at(sx, sy) {
                    for c in 0..3 {
                        sum[c] += tap[c];
                    }
                    taps += 1.0;
                }
            }
            if taps == 0.0 {
                return None;
            }
            sum.map(|channel| channel / taps)
        }
        _ => sample_at(src_x, src_y)?,
    };
    if let Some(lut) = &sample.exposure {
        color = color.map(|channel| lut[channel.round().clamp(0.0, 255.0) as usize]);
    }
    if let Some(lut) = &sample.lift {
        color = color.map(|channel| lut[channel.round().clamp(0.0, 255.0) as usize]);
    }
    Some(color)
}

/// Besar gerak layer antara dua waktu dalam piksel output, dari selisih
/// translasi dan matriks affine. Dipakai memilih jumlah sampel subframe
/// motion blur secara adaptif.
fn affine_motion(a: &Affine, b: &Affine, out_w: u32, out_h: u32) -> f64 {
    let translation = ((a.tx - b.tx).powi(2) + (a.ty - b.ty).powi(2)).sqrt();
    let matrix = [a.a - b.a, a.b - b.b, a.c - b.c, a.d - b.d]
        .iter()
        .map(|value| value.abs())
        .fold(0.0, f64::max);
    translation + matrix * (out_w.min(out_h) as f64 / 2.0)
}

/// Satu frame jalur timing: layer media aktif digambar berurutan tumpukan
/// di atas latar hitam. Layer dengan motionblur4 digambar sebagai
/// rata-rata sampel subframe sepanjang jendela shutter tune kali
/// interval frame, jumlah sampel adaptif mengikuti besar gerak. Bila
/// tidak ada layer media aktif, shape warna atau gradien aktif terakhir
/// digambar sebagai warna solid pendekatan.
#[allow(clippy::too_many_arguments)]
/// Affine identitas untuk prefix scene utama.
fn identity_affine() -> Affine {
    Affine {
        a: 1.0,
        b: 0.0,
        c: 0.0,
        d: 1.0,
        tx: 0.0,
        ty: 0.0,
        opacity: 1.0,
    }
}

/// Warna #aarrggbb menjadi (alpha 0..1, rgb). Format tanpa alpha
/// dianggap opak.
fn parse_argb_color(raw: &str) -> Option<(f64, [f64; 3])> {
    let hex = raw.strip_prefix('#')?;
    let (alpha, rgb) = if hex.len() == 8 {
        (
            u8::from_str_radix(&hex[0..2], 16).ok()? as f64 / 255.0,
            &hex[2..],
        )
    } else {
        (1.0, hex)
    };
    if rgb.len() != 6 {
        return None;
    }
    Some((
        alpha,
        [
            u8::from_str_radix(&rgb[0..2], 16).ok()? as f64,
            u8::from_str_radix(&rgb[2..4], 16).ok()? as f64,
            u8::from_str_radix(&rgb[4..6], 16).ok()? as f64,
        ],
    ))
}

#[inline]
fn composite_pixel(canvas: &mut image::RgbImage, x: u32, y: u32, color: [f64; 3], alpha: f64) {
    let alpha = alpha.clamp(0.0, 1.0);
    if alpha <= 0.0 {
        return;
    }
    let stride = canvas.width() as usize * 3;
    let raw = canvas.as_mut();
    let base = y as usize * stride + x as usize * 3;
    for c in 0..3 {
        raw[base + c] = (raw[base + c] as f64 * (1.0 - alpha) + color[c] * alpha).round() as u8;
    }
}

/// Konteks gambar satu frame scene.
struct SceneContext<'a> {
    preset: &'a Preset,
    parents: &'a std::collections::HashMap<String, usize>,
    slot_position: &'a std::collections::HashMap<String, usize>,
    bases: &'a [image::RgbImage],
    frame_interval_ms: f64,
    out_w: u32,
    out_h: u32,
    media_drawn: bool,
}

/// Gambar satu layer media aktif, termasuk motion blur subframe.
fn draw_media_layer(
    ctx: &mut SceneContext,
    canvas: &mut image::RgbImage,
    layer: &Layer,
    local_time_ms: f64,
    prefix: Affine,
) {
    let _profile = profile::guard(&profile::MEDIA_NS);
    let Some(&position) = layer
        .media_uri
        .as_ref()
        .and_then(|uri| ctx.slot_position.get(uri))
    else {
        return;
    };
    let base = &ctx.bases[position];
    let (preset, out_w, out_h) = (ctx.preset, ctx.out_w, ctx.out_h);
    let progress = layer.progress_at(local_time_ms).unwrap_or(0.0);
    let motion_blur = layer
        .effects
        .iter()
        .find(|effect| effect.id == "com.alightcreative.effects.motionblur4")
        .map(|effect| MotionBlurParams::from_effect(effect, progress));
    let shutter_ms = motion_blur
        .map(|params| params.tune * ctx.frame_interval_ms)
        .unwrap_or(0.0);
    let samples = match motion_blur {
        Some(params) if shutter_ms > 0.0 => {
            let freeze = Some((local_time_ms, params));
            let start = prepared_affine(
                preset,
                ctx.parents,
                layer,
                local_time_ms - shutter_ms / 2.0,
                out_w,
                out_h,
                freeze,
            );
            let end = prepared_affine(
                preset,
                ctx.parents,
                layer,
                local_time_ms + shutter_ms / 2.0,
                out_w,
                out_h,
                freeze,
            );
            motion_blur_samples(affine_motion(&start, &end, out_w, out_h))
        }
        _ => 1,
    };
    if samples <= 1 {
        let mut sample = layer_sample(
            preset,
            ctx.parents,
            layer,
            local_time_ms,
            out_w,
            out_h,
            None,
        );
        sample.affine = prefix.compose(sample.affine);
        let coverage = sample.affine.opacity;
        if coverage <= 0.0 {
            return;
        }
        for y in 0..out_h {
            for x in 0..out_w {
                if let Some(color) = sample_layer_pixel(preset, &sample, base, x, y, out_w, out_h) {
                    composite_pixel(canvas, x, y, color, coverage);
                }
            }
        }
        ctx.media_drawn = true;
        return;
    }
    let params = motion_blur.expect("motion blur ada bila sampel lebih dari satu");
    let mut accumulation = vec![[0.0_f32; 4]; (out_w * out_h) as usize];
    let weight = 1.0 / samples as f64;
    for index in 0..samples {
        let offset = ((index as f64 + 0.5) / samples as f64 - 0.5) * shutter_ms;
        let mut sample = layer_sample(
            preset,
            ctx.parents,
            layer,
            local_time_ms + offset,
            out_w,
            out_h,
            Some((local_time_ms, params)),
        );
        sample.affine = prefix.compose(sample.affine);
        let alpha = sample.affine.opacity * weight;
        if alpha <= 0.0 {
            continue;
        }
        for y in 0..out_h {
            for x in 0..out_w {
                if let Some(color) = sample_layer_pixel(preset, &sample, base, x, y, out_w, out_h) {
                    let entry = &mut accumulation[(y * out_w + x) as usize];
                    for c in 0..3 {
                        entry[c] += (color[c] * alpha) as f32;
                    }
                    entry[3] += alpha as f32;
                }
            }
        }
    }
    for y in 0..out_h {
        for x in 0..out_w {
            let entry = accumulation[(y * out_w + x) as usize];
            let alpha = (entry[3] as f64).clamp(0.0, 1.0);
            if alpha <= 0.0 {
                continue;
            }
            let pixel = canvas.get_pixel_mut(x, y);
            for c in 0..3 {
                pixel[c] = (pixel[c] as f64 * (1.0 - alpha) + entry[c] as f64).round() as u8;
            }
        }
    }
    ctx.media_drawn = true;
}

/// Shape warna ber-efek penyesuaian (lift, wavewarp2, warpblur) di atas
/// media yang sudah digambar diperlakukan sebagai lapisan penyesuaian:
/// efeknya diterapkan ke kanvas di bawahnya dan fill-nya tidak digambar
/// solid. Ini pendekatan dari pengamatan preset nyata, shape seperti
/// itu berlabel efek dan tidak tampil sebagai blok warna solid pada
/// hasil render referensi; dicatat di docs/format-notes.md.
fn apply_adjustment_shape(
    ctx: &SceneContext,
    canvas: &mut image::RgbImage,
    layer: &Layer,
    local_time_ms: f64,
) {
    let _profile = profile::guard(&profile::ADJUSTMENT_NS);
    let progress = layer.progress_at(local_time_ms).unwrap_or(0.0);
    let ratio_x = ctx.out_w as f64 / ctx.preset.width.max(1) as f64;
    let ratio_y = ctx.out_h as f64 / ctx.preset.height.max(1) as f64;
    let affine = prepared_affine(
        ctx.preset,
        ctx.parents,
        layer,
        local_time_ms,
        ctx.out_w,
        ctx.out_h,
        None,
    );
    let (bbox_x0, bbox_y0, bbox_x1, bbox_y1) = shape_bbox(ctx, layer, affine);
    for effect in &layer.effects {
        match effect.id.as_str() {
            "com.alightcreative.effects.lift" => {
                let lut = lift_lut(effect.value_at("fill", progress, 0.0));
                for y in bbox_y0..bbox_y1 {
                    for x in bbox_x0..bbox_x1 {
                        let pixel = canvas.get_pixel_mut(x, y);
                        for c in 0..3 {
                            pixel[c] = lut[pixel[c] as usize].round() as u8;
                        }
                    }
                }
            }
            "com.alightcreative.effects.wavewarp2" => {
                let wavewarp = WavewarpParams::from_effect(effect, progress);
                let source = canvas.clone();
                for y in bbox_y0..bbox_y1 {
                    for x in bbox_x0..bbox_x1 {
                        let (nx, ny) = (x as f64 / ctx.out_w as f64, y as f64 / ctx.out_h as f64);
                        let (ox, oy) = wavewarp.offset(nx, ny);
                        if let Some(color) = sample_bilinear(
                            &source,
                            x as f64 - ox * ratio_x,
                            y as f64 - oy * ratio_y,
                        ) {
                            let pixel = canvas.get_pixel_mut(x, y);
                            for c in 0..3 {
                                pixel[c] = color[c].round() as u8;
                            }
                        }
                    }
                }
            }
            "com.alightcreative.effects.warpblur" => {
                let warp = WarpBlurParams::from_effect(effect, progress);
                if warp.intensity <= 0.0 {
                    continue;
                }
                let source = canvas.clone();
                for y in bbox_y0..bbox_y1 {
                    for x in bbox_x0..bbox_x1 {
                        let (nx, ny) = (x as f64 / ctx.out_w as f64, y as f64 / ctx.out_h as f64);
                        let (ox, oy) = warp.offset(nx, ny);
                        let (cx, cy) = (x as f64 - ox * ratio_x, y as f64 - oy * ratio_y);
                        let (tx, ty) = (
                            warp.parr[0] * warp.intensity * 0.5 * ratio_x,
                            warp.parr[1] * warp.intensity * 0.5 * ratio_y,
                        );
                        let mut sum = [0.0; 3];
                        let mut taps = 0.0;
                        for (sx, sy) in [(cx - tx, cy - ty), (cx, cy), (cx + tx, cy + ty)] {
                            if let Some(tap) = sample_bilinear(&source, sx, sy) {
                                for c in 0..3 {
                                    sum[c] += tap[c];
                                }
                                taps += 1.0;
                            }
                        }
                        if taps > 0.0 {
                            let pixel = canvas.get_pixel_mut(x, y);
                            for c in 0..3 {
                                pixel[c] = (sum[c] / taps).round() as u8;
                            }
                        }
                    }
                }
            }
            _ => {}
        }
    }
}

/// Kotak pembatas output shape dari geometri dan affine-nya, supaya
/// penggambaran shape dan lapisan penyesuaian tidak memindai seluruh
/// kanvas.
fn shape_bbox(ctx: &SceneContext, layer: &Layer, affine: Affine) -> (u32, u32, u32, u32) {
    let (half_w, half_h) = layer.size.unwrap_or((
        ctx.preset.width as f64 / 2.0,
        ctx.preset.height as f64 / 2.0,
    ));
    let ratio_x = ctx.out_w as f64 / ctx.preset.width.max(1) as f64;
    let ratio_y = ctx.out_h as f64 / ctx.preset.height.max(1) as f64;
    let center = (ctx.out_w as f64 / 2.0, ctx.out_h as f64 / 2.0);
    let mut min_x = f64::MAX;
    let mut min_y = f64::MAX;
    let mut max_x = f64::MIN;
    let mut max_y = f64::MIN;
    for (lx, ly) in [
        (-half_w, -half_h),
        (half_w, -half_h),
        (-half_w, half_h),
        (half_w, half_h),
    ] {
        let (px, py) = (lx * ratio_x, ly * ratio_y);
        let x = center.0 + affine.tx + affine.a * px + affine.b * py;
        let y = center.1 + affine.ty + affine.c * px + affine.d * py;
        min_x = min_x.min(x);
        min_y = min_y.min(y);
        max_x = max_x.max(x);
        max_y = max_y.max(y);
    }
    // Margin untuk efek koordinat dan rotasi gradien.
    let margin = 32.0;
    (
        (min_x - margin).floor().clamp(0.0, ctx.out_w as f64) as u32,
        (min_y - margin).floor().clamp(0.0, ctx.out_h as f64) as u32,
        (max_x + margin).ceil().clamp(0.0, ctx.out_w as f64) as u32,
        (max_y + margin).ceil().clamp(0.0, ctx.out_h as f64) as u32,
    )
}

/// Gambar shape warna atau gradien sebagai konten scene. Geometri size
/// ditafsirkan setengah bentang dari tengah shape. Gradien preset nyata
/// hanya membawa satu fillColor tanpa stop, jadi gradien digambar dari
/// fillColor di atas ke hitam di bawah sebagai pendekatan. Efek spin,
/// flip, shake, oscillate, dan fade masuk lewat affine; swirl dan
/// wavewarp mengubah koordinat; exposure dan lift lewat LUT.
fn draw_shape_layer(
    ctx: &mut SceneContext,
    canvas: &mut image::RgbImage,
    layer: &Layer,
    local_time_ms: f64,
    prefix: Affine,
) {
    let _profile = profile::guard(&profile::SHAPE_NS);
    let is_adjustment = layer.fill_type.as_deref() == Some("color")
        && ctx.media_drawn
        && layer.effects.iter().any(|effect| {
            matches!(
                effect.id.as_str(),
                "com.alightcreative.effects.lift"
                    | "com.alightcreative.effects.wavewarp2"
                    | "com.alightcreative.effects.warpblur"
            )
        });
    if is_adjustment {
        apply_adjustment_shape(ctx, canvas, layer, local_time_ms);
        return;
    }
    let Some((fill_alpha, fill)) = layer.fill_color.as_deref().and_then(parse_argb_color) else {
        return;
    };
    let (preset, out_w, out_h) = (ctx.preset, ctx.out_w, ctx.out_h);
    let mut sample = layer_sample(
        preset,
        ctx.parents,
        layer,
        local_time_ms,
        out_w,
        out_h,
        None,
    );
    sample.affine = prefix.compose(sample.affine);
    let affine = sample.affine;
    let det = affine.a * affine.d - affine.b * affine.c;
    if det.abs() < 1e-9 || affine.opacity <= 0.0 {
        return;
    }
    let (half_w, half_h) = layer
        .size
        .unwrap_or((preset.width as f64 / 2.0, preset.height as f64 / 2.0));
    let corner = if layer.shape_type.as_deref() == Some(".roundrect") {
        layer.corner_radius.unwrap_or(0.0)
    } else {
        0.0
    };
    let gradient = layer.fill_type.as_deref() == Some("gradient");
    let center = (out_w as f64 / 2.0, out_h as f64 / 2.0);
    let ratio_x = out_w as f64 / preset.width.max(1) as f64;
    let ratio_y = out_h as f64 / preset.height.max(1) as f64;
    let (bbox_x0, bbox_y0, bbox_x1, bbox_y1) = shape_bbox(ctx, layer, affine);
    for y in bbox_y0..bbox_y1 {
        for x in bbox_x0..bbox_x1 {
            let dx = x as f64 + 0.5 - center.0 - affine.tx;
            let dy = y as f64 + 0.5 - center.1 - affine.ty;
            let mut src_x = center.0 + (affine.d * dx - affine.b * dy) / det;
            let mut src_y = center.1 + (-affine.c * dx + affine.a * dy) / det;
            if let Some(swirl) = sample.swirl {
                let (nx, ny) = swirl.point(src_x / out_w as f64, src_y / out_h as f64);
                src_x = nx * out_w as f64;
                src_y = ny * out_h as f64;
            }
            if let Some(wavewarp) = sample.wavewarp {
                let (ox, oy) = wavewarp.offset(src_x / out_w as f64, src_y / out_h as f64);
                src_x -= ox * ratio_x;
                src_y -= oy * ratio_y;
            }
            // Koordinat lokal shape dalam piksel preset dari tengahnya.
            let lx = (src_x - center.0) / ratio_x;
            let ly = (src_y - center.1) / ratio_y;
            if lx.abs() > half_w || ly.abs() > half_h {
                continue;
            }
            if corner > 0.0 {
                let qx = lx.abs() - (half_w - corner);
                let qy = ly.abs() - (half_h - corner);
                if qx > 0.0 && qy > 0.0 && qx * qx + qy * qy > corner * corner {
                    continue;
                }
            }
            let mut color = fill;
            if gradient {
                let t = ((ly / half_h.max(1.0)) + 1.0) / 2.0;
                color = fill.map(|channel| channel * (1.0 - t.clamp(0.0, 1.0)));
            }
            if let Some(lut) = &sample.exposure {
                color = color.map(|channel| lut[channel.round().clamp(0.0, 255.0) as usize]);
            }
            if let Some(lut) = &sample.lift {
                color = color.map(|channel| lut[channel.round().clamp(0.0, 255.0) as usize]);
            }
            composite_pixel(canvas, x, y, color, affine.opacity * fill_alpha);
        }
    }
}

/// Platform untuk daftar kandidat font sistem. Dipisah dari `cfg`
/// supaya daftar Windows dan macOS bisa diuji dari Linux.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FontPlatform {
    Windows,
    MacOs,
    Linux,
    Other,
}

impl FontPlatform {
    pub fn current() -> Self {
        match std::env::consts::OS {
            "windows" => Self::Windows,
            "macos" => Self::MacOs,
            "linux" => Self::Linux,
            _ => Self::Other,
        }
    }
}

fn env_nonempty(env: &impl Fn(&str) -> Option<String>, name: &str) -> Option<String> {
    env(name).filter(|value| !value.trim().is_empty())
}

/// Daftar kandidat font sistem pengganti, urutan deterministik dengan
/// varian bold sans didahulukan. AMRENDER_FONT selalu pertama bila
/// diatur; bila berkasnya tidak ada atau tidak bisa diparse, pencarian
/// lanjut ke kandidat sistem. Daftar Windows dan macOS baru teruji
/// sebagai daftar kandidat, belum teruji di mesin aslinya.
pub fn font_candidates(
    platform: FontPlatform,
    env: impl Fn(&str) -> Option<String>,
) -> Vec<String> {
    let mut candidates: Vec<String> = Vec::new();
    if let Some(path) = env_nonempty(&env, "AMRENDER_FONT") {
        candidates.push(path);
    }
    match platform {
        FontPlatform::Windows => {
            let windir = env_nonempty(&env, "WINDIR")
                .or_else(|| env_nonempty(&env, "SystemRoot"))
                .unwrap_or_else(|| "C:\\Windows".to_string());
            let system_dir = format!("{}\\Fonts", windir.trim_end_matches(['\\', '/']));
            let mut dirs = vec![system_dir];
            if let Some(local_app_data) = env_nonempty(&env, "LOCALAPPDATA") {
                dirs.push(format!(
                    "{}\\Microsoft\\Windows\\Fonts",
                    local_app_data.trim_end_matches(['\\', '/'])
                ));
            }
            // Semua bold dulu, baru regular, supaya bold di folder
            // pengguna tetap menang atas regular sistem.
            for names in [
                [
                    "arialbd.ttf",
                    "segoeuib.ttf",
                    "calibrib.ttf",
                    "tahomabd.ttf",
                    "verdanab.ttf",
                ],
                [
                    "arial.ttf",
                    "segoeui.ttf",
                    "calibri.ttf",
                    "tahoma.ttf",
                    "verdana.ttf",
                ],
            ] {
                for dir in &dirs {
                    for name in names {
                        candidates.push(format!("{dir}\\{name}"));
                    }
                }
            }
        }
        FontPlatform::MacOs => {
            let mut dirs = vec![
                "/System/Library/Fonts/Supplemental".to_string(),
                "/Library/Fonts".to_string(),
            ];
            if let Some(home) = env_nonempty(&env, "HOME") {
                dirs.push(format!("{}/Library/Fonts", home.trim_end_matches('/')));
            }
            for dir in &dirs {
                for name in ["Arial Bold.ttf", "Verdana Bold.ttf", "Tahoma Bold.ttf"] {
                    candidates.push(format!("{dir}/{name}"));
                }
            }
            candidates.push("/System/Library/Fonts/SFNS.ttf".to_string());
            for dir in &dirs {
                for name in ["Arial.ttf", "Verdana.ttf", "Tahoma.ttf"] {
                    candidates.push(format!("{dir}/{name}"));
                }
            }
        }
        FontPlatform::Linux => {
            candidates.extend(
                [
                    "/usr/share/fonts/truetype/noto/NotoSans-Bold.ttf",
                    "/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf",
                    "/usr/share/fonts/truetype/liberation/LiberationSans-Bold.ttf",
                    "/usr/share/fonts/truetype/noto/NotoSans-Regular.ttf",
                    "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
                ]
                .iter()
                .map(|path| path.to_string()),
            );
        }
        FontPlatform::Other => {}
    }
    candidates
}

/// Ekstensi font yang diterima. Parser ab_glyph membaca font OpenType,
/// jadi .ttf dan .otf diterima dan tetap diverifikasi dengan parse
/// sungguhan sebelum dipilih. Koleksi .ttc tidak dipilih.
fn font_extension_supported(path: &str) -> bool {
    let lower = path.to_ascii_lowercase();
    lower.ends_with(".ttf") || lower.ends_with(".otf")
}

/// Pilih kandidat pertama yang ada, ekstensinya didukung, dan bisa
/// diparse sebagai font. Kandidat rusak dilewati ke berikutnya.
fn pick_system_font(candidates: &[String]) -> Option<(ab_glyph::FontVec, String)> {
    for path in candidates {
        if !font_extension_supported(path) {
            continue;
        }
        if let Ok(bytes) = std::fs::read(path) {
            if let Ok(font) = ab_glyph::FontVec::try_from_vec(bytes) {
                return Some((font, path.clone()));
            }
        }
    }
    None
}

/// Font sistem pengganti untuk teks preset. Font bawaan preset tidak
/// ikut dalam paket, jadi renderer memakai font sans bold sistem yang
/// ditemukan dan melaporkannya di catatan render. Urutan pencarian
/// per platform ada di `font_candidates`.
pub fn system_font() -> Option<&'static (ab_glyph::FontVec, String)> {
    use std::sync::OnceLock;
    static FONT: OnceLock<Option<(ab_glyph::FontVec, String)>> = OnceLock::new();
    FONT.get_or_init(|| {
        pick_system_font(&font_candidates(FontPlatform::current(), |name| {
            std::env::var(name).ok()
        }))
    })
    .as_ref()
}

/// Raster satu baris teks menjadi mask alpha dan lebarnya dalam piksel.
type TextMask = (std::sync::Arc<Vec<f32>>, usize, usize);

fn text_line_mask(font: &ab_glyph::FontVec, line: &str, px: f32) -> Option<TextMask> {
    use std::collections::HashMap;
    use std::sync::{Arc, Mutex, OnceLock};
    static CACHE: OnceLock<Mutex<HashMap<(String, u32), TextMask>>> = OnceLock::new();
    let cache = CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    let key = (line.to_string(), px.to_bits());
    if let Ok(guard) = cache.lock() {
        if let Some(hit) = guard.get(&key) {
            return Some(hit.clone());
        }
    }
    let (mask, mask_w, mask_h) = text_line_mask_uncached(font, line, px)?;
    let result = (Arc::new(mask), mask_w, mask_h);
    if let Ok(mut guard) = cache.lock() {
        guard.insert(key, result.clone());
    }
    Some(result)
}

fn text_line_mask_uncached(
    font: &ab_glyph::FontVec,
    line: &str,
    px: f32,
) -> Option<(Vec<f32>, usize, usize)> {
    use ab_glyph::{point, Font, PxScale, ScaleFont};
    let scaled = font.as_scaled(PxScale::from(px));
    let width: f32 = line
        .chars()
        .map(|ch| scaled.h_advance(font.glyph_id(ch)))
        .sum();
    let height = (px * 1.4).ceil() as usize;
    let mask_w = width.ceil().max(1.0) as usize;
    let mut mask = vec![0.0_f32; mask_w * height];
    let mut caret = 0.0_f32;
    let baseline = px;
    for ch in line.chars() {
        let glyph_id = font.glyph_id(ch);
        let glyph = glyph_id.with_scale_and_position(PxScale::from(px), point(caret, baseline));
        caret += scaled.h_advance(glyph_id);
        if let Some(outlined) = font.outline_glyph(glyph) {
            let bounds = outlined.px_bounds();
            outlined.draw(|gx, gy, coverage| {
                let x = bounds.min.x as i32 + gx as i32;
                let y = bounds.min.y as i32 + gy as i32;
                if x >= 0 && y >= 0 && (x as usize) < mask_w && (y as usize) < height {
                    let entry = &mut mask[y as usize * mask_w + x as usize];
                    *entry = (*entry + coverage).min(1.0);
                }
            });
        }
    }
    Some((mask, mask_w, height))
}

/// Mask teks yang didilasi sejauh radius piksel, di-cache per baris,
/// ukuran font, dan radius supaya border dan bayangan tidak dihitung
/// ulang tiap frame.
fn dilated_text_mask(
    font: &ab_glyph::FontVec,
    line: &str,
    px: f32,
    radius: f64,
) -> Option<(std::sync::Arc<Vec<f32>>, usize, usize, i32)> {
    use std::collections::HashMap;
    use std::sync::{Arc, Mutex, OnceLock};
    static CACHE: OnceLock<Mutex<HashMap<(String, u32, u64), (Arc<Vec<f32>>, usize, usize, i32)>>> =
        OnceLock::new();
    let cache = CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    let key = (line.to_string(), px.to_bits(), radius.to_bits());
    if let Ok(guard) = cache.lock() {
        if let Some(hit) = guard.get(&key) {
            return Some(hit.clone());
        }
    }
    let (mask, mask_w, mask_h) = text_line_mask(font, line, px)?;
    let r = radius.ceil() as i32;
    let out_w = mask_w + (2 * r) as usize;
    let out_h = mask_h + (2 * r) as usize;
    let mut out = vec![0.0_f32; out_w * out_h];
    for my in 0..mask_h as i32 {
        for mx in 0..mask_w as i32 {
            let coverage = mask[my as usize * mask_w + mx as usize];
            if coverage <= 0.0 {
                continue;
            }
            for dy in -r..=r {
                for dx in -r..=r {
                    if (dx * dx + dy * dy) as f64 > radius * radius + 0.5 {
                        continue;
                    }
                    let x = (mx + dx + r) as usize;
                    let y = (my + dy + r) as usize;
                    let entry = &mut out[y * out_w + x];
                    *entry = entry.max(coverage);
                }
            }
        }
    }
    let result = (std::sync::Arc::new(out), out_w, out_h, r);
    if let Ok(mut guard) = cache.lock() {
        guard.insert(key, result.clone());
    }
    Some(result)
}

/// Gambar layer teks: bayangan, border, lalu isi. Ukuran font efektif
/// ditafsirkan size kali 4,0 piksel preset sebelum skala layer, faktor
/// pendekatan dari pengamatan hasil render referensi preset nyata.
/// Rotasi glyph tidak ditiru, hanya posisi, skala, dan opacity.
#[allow(clippy::too_many_arguments)]
fn draw_text_layer(
    ctx: &SceneContext,
    canvas: &mut image::RgbImage,
    layer: &Layer,
    local_time_ms: f64,
    prefix: Affine,
    clip: Option<(f64, f64, f64, f64)>,
) {
    let _profile = profile::guard(&profile::TEXT_NS);
    let Some(text) = &layer.text else { return };
    if text.content.trim().is_empty() {
        return;
    }
    let Some((font, _path)) = system_font() else {
        return;
    };
    let (preset, out_w, out_h) = (ctx.preset, ctx.out_w, ctx.out_h);
    let mut sample = layer_sample(
        preset,
        ctx.parents,
        layer,
        local_time_ms,
        out_w,
        out_h,
        None,
    );
    sample.affine = prefix.compose(sample.affine);
    let affine = sample.affine;
    if affine.opacity <= 0.0 {
        return;
    }
    let ratio_y = out_h as f64 / preset.height.max(1) as f64;
    let scale_y = (affine.b * affine.b + affine.d * affine.d).sqrt();
    let font_px = (text.font_size.unwrap_or(18.0) * 4.0 * ratio_y * scale_y).max(4.0) as f32;
    let center_x = out_w as f64 / 2.0 + affine.tx;
    let center_y = out_h as f64 / 2.0 + affine.ty;
    let fill = layer
        .fill_color
        .as_deref()
        .and_then(parse_argb_color)
        .map(|(_, rgb)| rgb)
        .unwrap_or([255.0, 255.0, 255.0]);
    let border = text
        .border_color
        .as_deref()
        .and_then(parse_argb_color)
        .map(|(_, rgb)| rgb)
        .unwrap_or([0.0, 0.0, 0.0]);
    let border_px = text.border_size.unwrap_or(0.0) * ratio_y;
    let shadow = text.shadow_offset.map(|(x, y)| (x * ratio_y, y * ratio_y));
    let lines: Vec<&str> = text.content.lines().collect();
    let line_height = font_px as f64 * 1.15;
    let total_height = line_height * lines.len() as f64;
    for (index, line) in lines.iter().enumerate() {
        let Some((mask, mask_w, mask_h)) = text_line_mask(font, line, font_px) else {
            continue;
        };
        let origin_x = match text.align.as_deref() {
            Some("left") => center_x - mask_w as f64 / 2.0,
            Some("right") => center_x - mask_w as f64 / 2.0,
            _ => center_x - mask_w as f64 / 2.0,
        };
        let origin_y = center_y - total_height / 2.0 + index as f64 * line_height;
        let mut passes: Vec<([f64; 3], f64, f64, f64)> = Vec::new();
        if let Some((sx, sy)) = shadow {
            passes.push(([0.0, 0.0, 0.0], sx, sy, border_px.max(1.0)));
        }
        if border_px > 0.0 {
            passes.push((border, 0.0, 0.0, border_px));
        }
        passes.push((fill, 0.0, 0.0, 0.0));
        for (color, offset_x, offset_y, dilate) in passes {
            let (pass_mask, pass_w, pass_h, pad) = if dilate > 0.0 {
                match dilated_text_mask(font, line, font_px, dilate) {
                    Some(dilated) => dilated,
                    None => continue,
                }
            } else {
                (std::sync::Arc::clone(&mask), mask_w, mask_h, 0)
            };
            for my in 0..pass_h as i32 {
                for mx in 0..pass_w as i32 {
                    let coverage = pass_mask[my as usize * pass_w + mx as usize];
                    if coverage <= 0.0 {
                        continue;
                    }
                    let x = (origin_x + offset_x + (mx - pad) as f64).round() as i32;
                    let y = (origin_y + offset_y + (my - pad) as f64).round() as i32;
                    if x < 0 || y < 0 || x >= out_w as i32 || y >= out_h as i32 {
                        continue;
                    }
                    if let Some((cx0, cy0, cx1, cy1)) = clip {
                        if (x as f64) < cx0
                            || (x as f64) > cx1
                            || (y as f64) < cy0
                            || (y as f64) > cy1
                        {
                            continue;
                        }
                    }
                    composite_pixel(
                        canvas,
                        x as u32,
                        y as u32,
                        color,
                        coverage as f64 * affine.opacity,
                    );
                }
            }
        }
    }
}

/// Kotak clip dari shape blending mask aktif di scene yang sama, dalam
/// koordinat output. Shape mask sendiri tidak digambar.
fn mask_clip(
    ctx: &SceneContext,
    embed_parent_id: Option<&str>,
    local_time_ms: f64,
    prefix: Affine,
) -> Option<(f64, f64, f64, f64)> {
    let mask = ctx.preset.layers.iter().find(|layer| {
        layer.embed_parent_id.as_deref() == embed_parent_id
            && layer.blending.as_deref() == Some("mask")
            && !layer.hidden
            && layer.active_at(local_time_ms)
    })?;
    let (preset, out_w, out_h) = (ctx.preset, ctx.out_w, ctx.out_h);
    let mut sample = layer_sample(preset, ctx.parents, mask, local_time_ms, out_w, out_h, None);
    sample.affine = prefix.compose(sample.affine);
    let affine = sample.affine;
    let (half_w, half_h) = mask
        .size
        .unwrap_or((preset.width as f64 / 2.0, preset.height as f64 / 2.0));
    let ratio_x = out_w as f64 / preset.width.max(1) as f64;
    let ratio_y = out_h as f64 / preset.height.max(1) as f64;
    let scale_x = (affine.a * affine.a + affine.c * affine.c).sqrt();
    let scale_y = (affine.b * affine.b + affine.d * affine.d).sqrt();
    let center_x = out_w as f64 / 2.0 + affine.tx;
    let center_y = out_h as f64 / 2.0 + affine.ty;
    Some((
        center_x - half_w * ratio_x * scale_x,
        center_y - half_h * ratio_y * scale_y,
        center_x + half_w * ratio_x * scale_x,
        center_y + half_h * ratio_y * scale_y,
    ))
}

/// Gambar layer satu scene pada waktu lokal scene itu, berurutan
/// tumpukan dokumen. embedScene digambar rekursif dengan waktu lokal
/// scene bersarangnya (waktu absolut dikurangi startTime embed, rasio
/// 1:1 terverifikasi pada preset nyata) dan affine embed sebagai prefix.
fn draw_scene(
    ctx: &mut SceneContext,
    canvas: &mut image::RgbImage,
    embed_parent_id: Option<&str>,
    local_time_ms: f64,
    prefix: Affine,
) {
    let layers = &ctx.preset.layers;
    for layer in layers
        .iter()
        .filter(|layer| layer.embed_parent_id.as_deref() == embed_parent_id)
    {
        if layer.hidden || !layer.active_at(local_time_ms) {
            continue;
        }
        match layer.kind.as_str() {
            "shape" if layer.is_media() => {
                draw_media_layer(ctx, canvas, layer, local_time_ms, prefix)
            }
            "shape" if layer.blending.as_deref() == Some("mask") => {}
            "shape" if matches!(layer.fill_type.as_deref(), Some("color" | "gradient")) => {
                draw_shape_layer(ctx, canvas, layer, local_time_ms, prefix)
            }
            "text" => {
                let clip = mask_clip(ctx, embed_parent_id, local_time_ms, prefix);
                draw_text_layer(ctx, canvas, layer, local_time_ms, prefix, clip);
            }
            "embedScene" => {
                let mut sample = layer_sample(
                    ctx.preset,
                    ctx.parents,
                    layer,
                    local_time_ms,
                    ctx.out_w,
                    ctx.out_h,
                    None,
                );
                sample.affine = prefix.compose(sample.affine);
                let nested_time = local_time_ms - layer.start_ms.unwrap_or(0) as f64;
                draw_scene(ctx, canvas, layer.id.as_deref(), nested_time, sample.affine);
            }
            _ => {}
        }
    }
}

/// Satu frame jalur timing: seluruh scene digambar berurutan tumpukan di
/// atas latar hitam, layer media dengan efek dan motion blur, shape
/// warna dan gradien sebagai konten, teks dari embedScene bersarang
/// dengan pemetaan waktunya.
fn parent_index(preset: &Preset) -> std::collections::HashMap<String, usize> {
    preset
        .layers
        .iter()
        .enumerate()
        .filter_map(|(index, layer)| layer.id.clone().map(|id| (id, index)))
        .collect()
}

#[cfg(test)]
fn timing_frame(
    preset: &Preset,
    slot_position: &std::collections::HashMap<String, usize>,
    bases: &[image::RgbImage],
    time_ms: f64,
    frame_interval_ms: f64,
    out_w: u32,
    out_h: u32,
) -> image::RgbImage {
    let parents = parent_index(preset);
    timing_frame_with_parents(
        preset,
        &parents,
        slot_position,
        bases,
        time_ms,
        frame_interval_ms,
        out_w,
        out_h,
    )
}

#[allow(clippy::too_many_arguments)]
fn timing_frame_with_parents(
    preset: &Preset,
    parents: &std::collections::HashMap<String, usize>,
    slot_position: &std::collections::HashMap<String, usize>,
    bases: &[image::RgbImage],
    time_ms: f64,
    frame_interval_ms: f64,
    out_w: u32,
    out_h: u32,
) -> image::RgbImage {
    let mut canvas = image::RgbImage::new(out_w, out_h);
    let mut ctx = SceneContext {
        preset,
        parents,
        slot_position,
        bases,
        frame_interval_ms,
        out_w,
        out_h,
        media_drawn: false,
    };
    draw_scene(&mut ctx, &mut canvas, None, time_ms, identity_affine());
    canvas
}
/// Jumlah thread penggambar frame: AMRENDER_THREADS bila diatur
/// (dibatasi 1 sampai 16), selain itu paralelisme mesin dibatasi 8.
pub fn render_threads() -> usize {
    parse_render_threads(std::env::var("AMRENDER_THREADS").ok().as_deref())
}

fn parse_render_threads(value: Option<&str>) -> usize {
    if let Some(parsed) = value.and_then(|raw| raw.trim().parse::<usize>().ok()) {
        return parsed.clamp(1, 16);
    }
    std::thread::available_parallelism()
        .map(|count| count.get())
        .unwrap_or(1)
        .clamp(1, 8)
}

/// Render MP4 dasar dari folder kerja hasil prepare.
pub fn render_workdir(
    workdir: &Path,
    output: &Path,
    target_height: Option<u32>,
    fps_override: Option<u32>,
) -> Result<WorkdirRenderReport, RenderError> {
    let started = Instant::now();
    profile::init_from_env();
    if !workdir.is_dir() {
        return Err(msg(format!(
            "folder kerja tidak ditemukan: {}. Jalankan prepare dulu.",
            workdir.display()
        )));
    }
    let manifest = read_manifest(workdir).map_err(msg)?;
    let preset_w = manifest["width"].as_u64().unwrap_or(0) as u32;
    let preset_h = manifest["height"].as_u64().unwrap_or(0) as u32;
    let duration_ms = manifest["duration_ms"].as_u64().unwrap_or(0);
    if preset_w == 0 || preset_h == 0 || duration_ms == 0 {
        return Err(msg(
            "manifest tidak memuat dimensi atau durasi preset, folder kerja tidak valid",
        ));
    }
    let fps = fps_override
        .or_else(|| manifest["fps"].as_u64().map(|v| v as u32))
        .filter(|v| *v > 0)
        .unwrap_or(30);
    let (out_w, out_h) = scaled_dimensions(preset_w, preset_h, target_height);
    if out_w % 2 != 0 || out_h % 2 != 0 {
        return Err(RenderError::InvalidDimensions {
            width: out_w,
            height: out_h,
        });
    }

    let slots = slot_images(workdir, &manifest)?;
    let replaced_slots: Vec<usize> = slots
        .iter()
        .filter(|(_, _, replaced)| *replaced)
        .map(|(index, _, _)| *index)
        .collect();
    // Jalur timing nyata bila project.xml ada dan memuat layer media
    // scene utama dengan rentang waktu. Selain itu pembagian rata lama.
    let preset = parse_preset_file(workdir.join("project.xml")).ok();
    let timed_media_layers = preset
        .as_ref()
        .map(|preset| {
            preset
                .layers
                .iter()
                .filter(|layer| {
                    layer.depth == 0
                        && layer.is_media()
                        && !layer.hidden
                        && layer.start_ms.is_some()
                        && layer.end_ms.is_some()
                })
                .count()
        })
        .unwrap_or(0);
    let use_timing = timed_media_layers > 0;
    let timing_mode = if use_timing {
        format!("timing layer nyata ({timed_media_layers} layer media)")
    } else {
        "pembagian rata antar slot (timing layer tidak tersedia)".to_string()
    };
    let slot_position: std::collections::HashMap<String, usize> = manifest
        .get("slots")
        .and_then(Value::as_array)
        .map(|manifest_slots| {
            manifest_slots
                .iter()
                .enumerate()
                .filter_map(|(position, slot)| {
                    slot.get("uri")
                        .and_then(Value::as_str)
                        .map(|uri| (uri.to_string(), position))
                })
                .collect()
        })
        .unwrap_or_default();
    let bases: Vec<image::RgbImage> = slots
        .iter()
        .map(|(_, path, _)| {
            if use_timing {
                timing_base_image(path, out_w, out_h)
            } else {
                base_image(path, out_w, out_h)
            }
        })
        .collect::<Result<_, _>>()?;
    let audio = audio_file(workdir, &manifest);
    let duration_seconds = duration_ms as f64 / 1000.0;
    let frames = frame_count(duration_ms, fps);

    let program = ensure_ffmpeg()?;
    if let Some(parent) = output.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent)
                .map_err(|e| msg(format!("gagal membuat folder output: {e}")))?;
        }
    }
    let args = ffmpeg_render_args(
        out_w,
        out_h,
        fps,
        audio.as_deref(),
        duration_seconds,
        output,
    );
    let mut child = Command::new(&program)
        .args(&args)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| msg(format!("gagal menjalankan ffmpeg ({program}): {e}")))?;

    let mut stdin = child.stdin.take().expect("stdin ffmpeg");
    let slot_count = bases.len();
    let parents = preset.as_ref().map(parent_index).unwrap_or_default();
    let threads = render_threads();
    let draw_frame = |frame: u64| -> image::RgbImage {
        let time = frame as f64 / fps as f64;
        if use_timing {
            timing_frame_with_parents(
                preset.as_ref().expect("preset ada pada jalur timing"),
                &parents,
                &slot_position,
                &bases,
                time * 1000.0,
                1000.0 / fps as f64,
                out_w,
                out_h,
            )
        } else {
            let (index, progress, fade) = slot_at_time(time, duration_seconds, slot_count);
            let mut image = slot_frame(&bases[index], progress, out_w, out_h);
            if let Some((next, weight)) = fade {
                let next_frame = slot_frame(&bases[next], 0.0, out_w, out_h);
                image = blend(&image, &next_frame, weight);
            }
            image
        }
    };
    let write_result = (|| -> Result<(), RenderError> {
        // Frame digambar paralel per batch, ditulis berurutan ke ffmpeg.
        // Hasil tiap frame tidak bergantung frame lain, jadi keluaran
        // sama seperti render satu thread.
        let batch = (threads * 4).max(1) as u64;
        let mut frame = 0_u64;
        while frame < frames {
            let end = (frame + batch).min(frames);
            let images: Vec<image::RgbImage> = if threads <= 1 || end - frame <= 1 {
                (frame..end).map(&draw_frame).collect()
            } else {
                let chunk = ((end - frame) as usize).div_ceil(threads);
                std::thread::scope(|scope| {
                    let mut handles = Vec::new();
                    let mut start = frame;
                    while start < end {
                        let stop = (start + chunk as u64).min(end);
                        let draw = &draw_frame;
                        handles
                            .push(scope.spawn(move || (start..stop).map(draw).collect::<Vec<_>>()));
                        start = stop;
                    }
                    handles
                        .into_iter()
                        .flat_map(|handle| handle.join().expect("thread render frame"))
                        .collect()
                })
            };
            for image in &images {
                let _profile = profile::guard(&profile::WRITE_NS);
                stdin
                    .write_all(image.as_raw())
                    .map_err(|e| msg(format!("gagal menulis frame ke ffmpeg: {e}")))?;
            }
            frame = end;
        }
        Ok(())
    })();
    drop(stdin);
    let output_status = child
        .wait_with_output()
        .map_err(|e| msg(format!("ffmpeg tidak selesai: {e}")))?;
    write_result?;
    if !output_status.status.success() {
        let stderr = String::from_utf8_lossy(&output_status.stderr);
        let tail: Vec<&str> = stderr.lines().rev().take(5).collect();
        return Err(msg(format!(
            "ffmpeg gagal ({}): {}",
            output_status.status,
            tail.into_iter().rev().collect::<Vec<_>>().join(" | ")
        )));
    }
    let size_bytes = std::fs::metadata(output)
        .map(|meta| meta.len())
        .map_err(|e| msg(format!("output MP4 tidak ditemukan setelah render: {e}")))?;

    // Efek hanya benar-benar diterapkan pada jalur timing; pada
    // pembagian rata semua efek dilaporkan belum ditafsirkan.
    let (interpreted_effects, uninterpreted_effects) = match &preset {
        Some(preset) => {
            let mut interpreted = Vec::new();
            let mut uninterpreted = Vec::new();
            for summary in preset.effect_summaries() {
                if use_timing && is_interpreted(&summary.id) {
                    interpreted.push((summary.id, summary.count));
                } else {
                    uninterpreted.push((summary.id, summary.count));
                }
            }
            (interpreted, uninterpreted)
        }
        None => (Vec::new(), Vec::new()),
    };

    let mut notes = Vec::new();
    if use_timing {
        if let Some(preset) = &preset {
            let text_layers: Vec<&Layer> = preset
                .layers
                .iter()
                .filter(|layer| layer.kind == "text")
                .collect();
            if !text_layers.is_empty() {
                let mut fonts: Vec<String> = Vec::new();
                for layer in &text_layers {
                    if let Some(font) = layer.text.as_ref().and_then(|text| text.font.clone()) {
                        if !fonts.contains(&font) {
                            fonts.push(font);
                        }
                    }
                }
                match system_font() {
                    Some((_, path)) => notes.push(format!(
                        "teks {} layer digambar dengan font sistem pengganti {} (font preset: {}), bukan font asli preset",
                        text_layers.len(),
                        path,
                        if fonts.is_empty() { "tidak tertulis".to_string() } else { fonts.join(", ") }
                    )),
                    None => notes.push(format!(
                        "teks {} layer tidak digambar: font sistem tidak ditemukan, atur AMRENDER_FONT ke berkas font",
                        text_layers.len()
                    )),
                }
            }
        }
    }
    if let Some(line) = profile::report() {
        notes.push(line);
    }
    Ok(WorkdirRenderReport {
        output: output.to_path_buf(),
        width: out_w,
        height: out_h,
        fps,
        frames,
        duration_seconds,
        slot_count,
        timing_mode,
        interpreted_effects,
        uninterpreted_effects,
        replaced_slots,
        notes,
        audio_file: audio,
        size_bytes,
        elapsed_seconds: started.elapsed().as_secs_f64(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parser::parse_preset_xml;

    #[test]
    fn builds_ffmpeg_plan_with_even_dimensions() {
        let preset = parse_preset_xml(
            r#"<scene title="Uji" width="1080" height="1920" totalTime="1000" fps="60" />"#,
        )
        .expect("preset valid");
        let plan = RenderPlan::from_preset(
            &preset,
            vec![PathBuf::from("foto.jpg")],
            PathBuf::from("hasil.mp4"),
            Some(720),
            None,
        )
        .expect("rencana valid");
        assert_eq!((plan.width, plan.height), (406, 720));
        assert!(plan.ffmpeg_args().contains(&"libx264".to_string()));
    }

    #[test]
    fn frame_count_rounds_up() {
        assert_eq!(frame_count(20599, 30), 618);
        assert_eq!(frame_count(20599, 60), 1236);
        assert_eq!(frame_count(1000, 30), 30);
        assert_eq!(frame_count(1000, 0), 0);
    }

    #[test]
    fn slot_time_splits_evenly_with_crossfade() {
        // 3 slot, 20,599 detik: segmen sekitar 6,866 detik.
        let (index, progress, fade) = slot_at_time(0.0, 20.599, 3);
        assert_eq!(index, 0);
        assert_eq!(progress, 0.0);
        assert!(fade.is_none());
        let (index, _, fade) = slot_at_time(6.6, 20.599, 3);
        assert_eq!(index, 0);
        let (next, weight) = fade.expect("crossfade di akhir segmen pertama");
        assert_eq!(next, 1);
        assert!(weight > 0.0 && weight < 1.0);
        let (index, progress, fade) = slot_at_time(20.599, 20.599, 3);
        assert_eq!(index, 2);
        assert!(progress > 0.99);
        assert!(fade.is_none(), "slot terakhir tanpa crossfade keluar");
    }

    #[test]
    fn ffmpeg_args_with_and_without_audio() {
        let with = ffmpeg_render_args(
            406,
            720,
            30,
            Some(Path::new("assets/lagu.mp3")),
            20.599,
            Path::new("hasil.mp4"),
        );
        assert!(with.windows(2).any(|p| p == ["-c:a", "aac"]));
        assert!(with.contains(&"assets/lagu.mp3".to_string()));
        assert!(with.windows(2).any(|p| p == ["-t", "20.599"]));
        let without = ffmpeg_render_args(406, 720, 30, None, 20.599, Path::new("hasil.mp4"));
        assert!(without.contains(&"-an".to_string()));
        assert!(!without.contains(&"aac".to_string()));
    }

    #[test]
    fn timing_frame_uses_layer_window_and_opacity() {
        let preset = parse_preset_xml(
            r#"<scene title="Uji" width="100" height="100" totalTime="2000" fps="30">
                 <shape id="1" startTime="0" endTime="1000" fillType="media" fillImage="amproj:a.webp">
                   <transform><opacity><kf t="0" v="1" /><kf t="1" v="0" /></opacity></transform>
                 </shape>
                 <shape id="2" startTime="1000" endTime="2000" fillType="media" fillImage="amproj:b.webp" />
               </scene>"#,
        )
        .expect("preset valid");
        let positions: std::collections::HashMap<String, usize> = [
            ("amproj:a.webp".to_string(), 0),
            ("amproj:b.webp".to_string(), 1),
        ]
        .into_iter()
        .collect();
        let bases = vec![
            image::RgbImage::from_pixel(20, 20, image::Rgb([200, 0, 0])),
            image::RgbImage::from_pixel(20, 20, image::Rgb([0, 0, 200])),
        ];
        let first = timing_frame(&preset, &positions, &bases, 0.0, 1000.0 / 30.0, 10, 10);
        assert_eq!(first.get_pixel(5, 5).0, [200, 0, 0]);
        let faded = timing_frame(&preset, &positions, &bases, 500.0, 1000.0 / 30.0, 10, 10);
        assert_eq!(faded.get_pixel(5, 5).0, [100, 0, 0]);
        let second = timing_frame(&preset, &positions, &bases, 1500.0, 1000.0 / 30.0, 10, 10);
        assert_eq!(second.get_pixel(5, 5).0, [0, 0, 200]);
        assert_eq!(parse_hex_color("#ff9dd4d8"), Some([0x9d, 0xd4, 0xd8]));
    }

    #[test]
    fn timing_frame_applies_exposure_fade_and_tile() {
        // Exposure 1 stop menggandakan warna, fade inTime 1 detik pada
        // 500 ms memberi alpha 0,5: 64 -> 128 -> 64 di atas hitam.
        let preset = parse_preset_xml(
            r#"<scene title="Uji" width="100" height="100" totalTime="2000" fps="30">
                 <shape id="1" startTime="0" endTime="2000" fillType="media" fillImage="amproj:a.webp">
                   <effect id="com.alightcreative.effects.exposure" locallyApplied="false">
                     <property name="exposure" type="float" value="1" />
                     <property name="gamma" type="float" value="1" />
                     <property name="offset" type="float" value="0" />
                   </effect>
                   <effect id="com.alightcreative.effects.fade" locallyApplied="true">
                     <property name="inTime" type="float" value="1" />
                     <property name="outTime" type="float" value="0" />
                   </effect>
                 </shape>
               </scene>"#,
        )
        .expect("preset valid");
        let positions: std::collections::HashMap<String, usize> =
            [("amproj:a.webp".to_string(), 0)].into_iter().collect();
        let bases = vec![image::RgbImage::from_pixel(20, 20, image::Rgb([64, 32, 0]))];
        let frame = timing_frame(&preset, &positions, &bases, 500.0, 1000.0 / 30.0, 10, 10);
        assert_eq!(frame.get_pixel(5, 5).0, [64, 32, 0]);
        let full = timing_frame(&preset, &positions, &bases, 1500.0, 1000.0 / 30.0, 10, 10);
        assert_eq!(full.get_pixel(5, 5).0, [128, 64, 0]);

        // Scale transformasi 0,5 tanpa tile menyisakan tepi hitam; dengan
        // tile mirror tepi terisi pantulan gambar.
        let make = |tile: bool| {
            let tile_xml = if tile {
                r#"<effect id="com.alightcreative.effects.tile" locallyApplied="false">
                     <property name="scale" type="float" value="1" />
                     <property name="mirror" type="bool" value="true" />
                   </effect>"#
            } else {
                ""
            };
            parse_preset_xml(&format!(
                r#"<scene title="Uji" width="100" height="100" totalTime="2000" fps="30">
                     <shape id="1" startTime="0" endTime="2000" fillType="media" fillImage="amproj:a.webp">
                       <transform><scale value="0.5,0.5" /></transform>
                       {tile_xml}
                     </shape>
                   </scene>"#
            ))
            .expect("preset valid")
        };
        let bases = vec![image::RgbImage::from_pixel(20, 20, image::Rgb([200, 0, 0]))];
        let plain = timing_frame(&make(false), &positions, &bases, 0.0, 1000.0 / 30.0, 10, 10);
        assert_eq!(plain.get_pixel(0, 0).0, [0, 0, 0]);
        let tiled = timing_frame(&make(true), &positions, &bases, 0.0, 1000.0 / 30.0, 10, 10);
        assert_eq!(tiled.get_pixel(0, 0).0, [200, 0, 0]);
    }

    #[test]
    fn timing_frame_motion_blur_averages_subframes() {
        // Layer bergerak cepat melintasi kanvas dengan motionblur4:
        // piksel tengah frame harus campuran, bukan warna penuh atau
        // hitam penuh seperti tanpa blur.
        let make = |blur: bool| {
            let effect = if blur {
                r#"<effect id="com.alightcreative.effects.motionblur4" locallyApplied="false">
                     <property name="tune" type="float" value="1" />
                     <property name="usePos" type="bool" value="true" />
                     <property name="useScale" type="bool" value="true" />
                     <property name="useAngle" type="bool" value="true" />
                   </effect>"#
            } else {
                ""
            };
            parse_preset_xml(&format!(
                r#"<scene title="Uji" width="100" height="100" totalTime="1000" fps="30">
                     <shape id="1" startTime="0" endTime="1000" fillType="media" fillImage="amproj:a.webp">
                       <transform>
                         <location><kf t="0" v="0,50,0" /><kf t="1" v="100,50,0" /></location>
                         <scale value="0.5,1" />
                       </transform>
                       {effect}
                     </shape>
                   </scene>"#
            ))
            .expect("preset valid")
        };
        let positions: std::collections::HashMap<String, usize> =
            [("amproj:a.webp".to_string(), 0)].into_iter().collect();
        let bases = vec![image::RgbImage::from_pixel(20, 20, image::Rgb([200, 0, 0]))];
        // Interval frame besar supaya gerak antar ujung shutter jelas.
        let blurred = timing_frame(&make(true), &positions, &bases, 500.0, 800.0, 20, 20);
        let sharp = timing_frame(&make(false), &positions, &bases, 500.0, 800.0, 20, 20);
        let blurred_red = blurred.get_pixel(2, 10)[0];
        let sharp_red = sharp.get_pixel(2, 10)[0];
        assert_eq!(sharp_red, 0, "tanpa blur tepi kiri hitam");
        assert!(
            blurred_red > 0 && blurred_red < 200,
            "dengan blur tepi kiri campuran, dapat {blurred_red}"
        );
    }

    #[test]
    fn timing_frame_applies_remaining_effects() {
        // Lift mengangkat hitam, shake/spin/flip/wavewarp/swirl/warpblur
        // masing-masing mengubah atau mempertahankan frame tanpa error.
        let positions: std::collections::HashMap<String, usize> =
            [("amproj:a.webp".to_string(), 0)].into_iter().collect();
        let gradient = image::RgbImage::from_fn(20, 20, |x, y| {
            image::Rgb([(x * 12) as u8, (y * 12) as u8, 0])
        });
        let bases = vec![gradient];
        let frame_with = |effect: &str, time_ms: f64| {
            let preset = parse_preset_xml(&format!(
                r#"<scene title="Uji" width="100" height="100" totalTime="2000" fps="30">
                     <shape id="1" startTime="0" endTime="2000" fillType="media" fillImage="amproj:a.webp">
                       {effect}
                     </shape>
                   </scene>"#
            ))
            .expect("preset valid");
            timing_frame(&preset, &positions, &bases, time_ms, 1000.0 / 30.0, 20, 20)
        };
        let plain = frame_with("", 500.0);
        let lift = frame_with(
            r#"<effect id="com.alightcreative.effects.lift" locallyApplied="false">
                 <property name="fill" type="float" value="0.5" />
               </effect>"#,
            500.0,
        );
        assert!(lift.get_pixel(0, 0)[0] > plain.get_pixel(0, 0)[0]);
        for effect in [
            r#"<effect id="com.alightcreative.effects.shake2" locallyApplied="false">
                 <property name="mag" type="float" value="20" />
                 <property name="freq" type="float" value="8" />
                 <property name="angle" type="float" value="90" />
                 <property name="slack" type="float" value="0.25" />
               </effect>"#,
            r#"<effect id="com.alightcreative.effects.spin" locallyApplied="false">
                 <property name="rpm" type="float" value="10" />
               </effect>"#,
            r#"<effect id="com.alightcreative.effects.flip3" locallyApplied="false">
                 <property name="angle" type="float" value="60" />
                 <property name="axis" type="float" value="0" />
               </effect>"#,
            r#"<effect id="com.alightcreative.effects.wavewarp2" locallyApplied="false">
                 <property name="phase" type="float" value="0.25" />
                 <property name="a1d" type="float" value="0" />
                 <property name="m1" type="float" value="10" />
               </effect>"#,
            r#"<effect id="com.alightcreative.effects.swirl4" locallyApplied="false">
                 <property name="radius" type="float" value="0.8" />
                 <property name="strength" type="float" value="0.25" />
               </effect>"#,
            r#"<effect id="com.alightcreative.effects.warpblur" locallyApplied="false">
                 <property name="parr" type="vec2" value="0,100" />
                 <property name="intensity" type="float" value="0.5" />
                 <property name="scale" type="float" value="0.6" />
                 <property name="singleAxis" type="bool" value="true" />
               </effect>"#,
        ] {
            let frame = frame_with(effect, 500.0);
            assert_ne!(
                frame.as_raw(),
                plain.as_raw(),
                "efek harus mengubah frame: {effect}"
            );
        }
    }

    #[test]
    fn render_threads_env_is_clamped() {
        assert_eq!(parse_render_threads(Some("1")), 1);
        assert_eq!(parse_render_threads(Some("4")), 4);
        assert_eq!(parse_render_threads(Some("99")), 16);
        assert_eq!(parse_render_threads(Some("0")), 1);
        assert!((1..=8).contains(&parse_render_threads(None)));
        assert!((1..=8).contains(&parse_render_threads(Some("bukan-angka"))));
    }

    #[test]
    fn render_workdir_rejects_missing_folder() {
        let err = render_workdir(
            Path::new("/tmp/amrender-rs-tidak-ada-xyz"),
            Path::new("/tmp/hasil.mp4"),
            Some(720),
            Some(30),
        )
        .unwrap_err();
        assert!(err.to_string().contains("folder kerja tidak ditemukan"));
    }
    #[test]
    fn timing_frame_draws_color_and_gradient_shapes() {
        // Shape warna size 25x25 (setengah bentang) di tengah kanvas
        // 100x100 menutupi piksel tengah, bukan sudut. Gradien dari
        // fillColor di atas ke hitam di bawah: baris atas lebih terang.
        let preset = parse_preset_xml(
            r##"<scene title="Uji" width="100" height="100" totalTime="2000" fps="30">
                 <shape id="1" startTime="0" endTime="1000" fillType="color" s=".rect">
                   <transform><location value="50,50,0" /></transform>
                   <fillColor value="#ff336699" />
                   <property name="size" type="vec2" value="25,25" />
                 </shape>
                 <shape id="2" startTime="1000" endTime="2000" fillType="gradient" s=".rect">
                   <transform><location value="50,50,0" /></transform>
                   <fillColor value="#ffffffff" />
                   <property name="size" type="vec2" value="50,50" />
                 </shape>
               </scene>"##,
        )
        .expect("preset valid");
        let positions = std::collections::HashMap::new();
        let color = timing_frame(&preset, &positions, &[], 500.0, 1000.0 / 30.0, 20, 20);
        assert_eq!(color.get_pixel(10, 10).0, [0x33, 0x66, 0x99]);
        assert_eq!(color.get_pixel(0, 0).0, [0, 0, 0]);
        let gradient = timing_frame(&preset, &positions, &[], 1500.0, 1000.0 / 30.0, 20, 20);
        assert!(
            gradient.get_pixel(10, 1)[0] > gradient.get_pixel(10, 18)[0] + 100,
            "gradien atas harus jauh lebih terang dari bawah"
        );
    }

    #[test]
    fn timing_frame_draws_embed_text_with_time_mapping() {
        // Teks di embedScene mulai 1000 ms, teks lokal 0-1000 ms: tampil
        // pada 1500 ms absolut, tidak tampil pada 500 ms. Butuh font
        // sistem; bila tidak ada, test dilewati dengan catatan.
        if system_font().is_none() {
            eprintln!("font sistem tidak ditemukan, test teks dilewati");
            return;
        }
        let preset = parse_preset_xml(
            r##"<scene title="Uji" width="200" height="200" totalTime="3000" fps="30">
                 <embedScene id="15" startTime="1000" endTime="2000" fillType="intrinsic">
                   <scene width="200" height="200" totalTime="1000" fps="30">
                     <text id="20" startTime="0" endTime="1000" fillType="color"
                           size="18" font="imported?name=FontUji.ttf" align="center">
                       <transform>
                         <location value="100,100,0" />
                         <scale value="1,1" />
                       </transform>
                       <content>UJI</content>
                     </text>
                   </scene>
                 </embedScene>
               </scene>"##,
        )
        .expect("preset valid");
        let positions = std::collections::HashMap::new();
        let before = timing_frame(&preset, &positions, &[], 500.0, 1000.0 / 30.0, 100, 100);
        assert!(before.as_raw().iter().all(|byte| *byte == 0));
        let during = timing_frame(&preset, &positions, &[], 1500.0, 1000.0 / 30.0, 100, 100);
        let bright = during.pixels().filter(|pixel| pixel[0] > 150).count();
        assert!(
            bright > 20,
            "teks putih harus tampil, piksel terang {bright}"
        );
    }

    fn env_from(pairs: &[(&str, &str)]) -> impl Fn(&str) -> Option<String> {
        let owned: Vec<(String, String)> = pairs
            .iter()
            .map(|(key, value)| (key.to_string(), value.to_string()))
            .collect();
        move |name| {
            owned
                .iter()
                .find(|(key, _)| key == name)
                .map(|(_, value)| value.clone())
        }
    }

    #[test]
    fn windows_font_candidates_use_windir_bold_first_and_user_dir() {
        let candidates = font_candidates(
            FontPlatform::Windows,
            env_from(&[
                ("WINDIR", "D:\\Windows"),
                ("LOCALAPPDATA", "D:\\Users\\uji\\AppData\\Local"),
            ]),
        );
        assert_eq!(candidates[0], "D:\\Windows\\Fonts\\arialbd.ttf");
        assert!(candidates.contains(&"D:\\Windows\\Fonts\\segoeuib.ttf".to_string()));
        assert!(candidates.contains(
            &"D:\\Users\\uji\\AppData\\Local\\Microsoft\\Windows\\Fonts\\arialbd.ttf".to_string()
        ));
        let last_bold = candidates
            .iter()
            .rposition(|path| path.contains("bd.ttf") || path.contains("uib.ttf"))
            .expect("ada bold");
        let first_regular = candidates
            .iter()
            .position(|path| path.ends_with("\\arial.ttf"))
            .expect("ada regular");
        assert!(last_bold < first_regular, "semua bold sebelum regular");
        assert!(candidates.iter().all(|path| !path.ends_with(".ttc")));
    }

    #[test]
    fn windows_font_candidates_fallback_without_windir() {
        let candidates = font_candidates(FontPlatform::Windows, env_from(&[]));
        assert_eq!(candidates[0], "C:\\Windows\\Fonts\\arialbd.ttf");
        let system_root = font_candidates(
            FontPlatform::Windows,
            env_from(&[("SystemRoot", "E:\\WinNT\\")]),
        );
        assert_eq!(system_root[0], "E:\\WinNT\\Fonts\\arialbd.ttf");
    }

    #[test]
    fn macos_font_candidates_cover_supplemental_and_library_without_ttc() {
        let candidates = font_candidates(FontPlatform::MacOs, env_from(&[("HOME", "/Users/uji")]));
        assert_eq!(
            candidates[0],
            "/System/Library/Fonts/Supplemental/Arial Bold.ttf"
        );
        assert!(candidates.contains(&"/Library/Fonts/Arial Bold.ttf".to_string()));
        assert!(candidates.contains(&"/Users/uji/Library/Fonts/Arial Bold.ttf".to_string()));
        assert!(candidates.contains(&"/System/Library/Fonts/SFNS.ttf".to_string()));
        assert!(candidates.iter().all(|path| !path.ends_with(".ttc")));
        let sfns = candidates
            .iter()
            .position(|path| path.ends_with("SFNS.ttf"))
            .expect("SFNS ada");
        let first_regular = candidates
            .iter()
            .position(|path| path.ends_with("/Arial.ttf"))
            .expect("regular ada");
        assert!(sfns < first_regular);
    }

    #[test]
    fn linux_font_candidates_unchanged_and_amrender_font_first() {
        let candidates = font_candidates(FontPlatform::Linux, env_from(&[]));
        assert_eq!(
            candidates,
            vec![
                "/usr/share/fonts/truetype/noto/NotoSans-Bold.ttf",
                "/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf",
                "/usr/share/fonts/truetype/liberation/LiberationSans-Bold.ttf",
                "/usr/share/fonts/truetype/noto/NotoSans-Regular.ttf",
                "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
            ]
        );
        for platform in [
            FontPlatform::Windows,
            FontPlatform::MacOs,
            FontPlatform::Linux,
        ] {
            let with_override = font_candidates(
                platform,
                env_from(&[("AMRENDER_FONT", "/tmp/font-pilihan.ttf")]),
            );
            assert_eq!(with_override[0], "/tmp/font-pilihan.ttf");
        }
    }

    #[test]
    fn pick_system_font_skips_broken_and_ttc_candidates() {
        let valid_source = "/usr/share/fonts/truetype/noto/NotoSans-Bold.ttf";
        let Ok(valid_bytes) = std::fs::read(valid_source) else {
            eprintln!("font sistem tidak ditemukan, test pilih font dilewati");
            return;
        };
        let dir =
            std::env::temp_dir().join(format!("amrender-rs-font-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("folder sementara");
        let broken = dir.join("rusak.ttf");
        let collection = dir.join("koleksi.ttc");
        let valid = dir.join("valid.ttf");
        std::fs::write(&broken, b"bukan font").expect("tulis rusak");
        std::fs::write(&collection, &valid_bytes).expect("tulis ttc");
        std::fs::write(&valid, &valid_bytes).expect("tulis valid");
        let candidates = vec![
            broken.to_string_lossy().to_string(),
            collection.to_string_lossy().to_string(),
            valid.to_string_lossy().to_string(),
        ];
        let picked = pick_system_font(&candidates).expect("font valid terpilih");
        assert_eq!(picked.1, valid.to_string_lossy());
        assert!(font_extension_supported("font.TTF"));
        assert!(font_extension_supported("font.otf"));
        assert!(!font_extension_supported("font.ttc"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}

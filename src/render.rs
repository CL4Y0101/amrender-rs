//! Render MP4 dasar dari folder kerja hasil `prepare`.
//!
//! Bila project.xml di folder kerja memuat layer media dengan timing,
//! render memakai rentang waktu layer nyata dan transformasi dasar
//! (location, scale, rotation, opacity) yang diinterpolasi dari keyframe,
//! termasuk transformasi parent null object. Bila timing tidak tersedia,
//! render jatuh kembali ke pembagian rata antar slot dengan zoom perlahan
//! dan crossfade, dan mode itu dicatat di laporan. Ini tetap BUKAN render
//! scene Alight Motion: kedua belas jenis efek inventaris Lugu v3 plus
//! motionblur versi lama, gaussianblur, circularripple2,
//! fourcolorgradient, wipe2, pixelate2, dan transform dari preset uji
//! Pak Ko Di ditafsirkan sebagai pendekatan di crate::effects,
//! termasuk motion blur subframe temporal dan pass pasca pada lapisan
//! backing elemen. Blending dan urutan pass mengikuti perilaku
//! asli dari bedah APK: elemen ber-blending bukan normal, elemen yang
//! diikuti clipping mask, atau elemen berefek dengan opacity di bawah
//! 1 digambar ke lapisan backing dengan konten opacity 1, efek visual
//! berurutan di dalamnya, lalu opacity diterapkan sesudah efek dan
//! hasilnya di-blend melawan komposisi di bawah. Mode exclude dan
//! mode tak dikenal dilaporkan belum ditafsirkan. Efek di luar
//! inventaris itu dan geometri persis layer belum ditiru dan
//! dilaporkan di laporan render. Geometri konten media mengikuti
//! properti size shape sebagai setengah bentang dari tengahnya, jadi
//! skala efektif adalah skala transformasi kali 2 * size / dimensi
//! preset. Atribut locallyApplied pada elemen efek adalah warisan
//! format yang tidak dibaca jalur render aplikasi versi 5 (bedah APK
//! tahap 3 di docs/rea-alight-motion-apk.md), jadi renderer
//! mengabaikannya sama seperti aplikasi.

use crate::blend::{blend_rgb, BlendingMode};
use crate::effects::{
    blink_alpha, exposure_lut, fade_alpha, flicker_alpha, flip_axis_scale, hue_shift, invert_color,
    is_interpreted, legacy_wavewarp_params, lift_lut, motion_blur_samples, oscillate_offset,
    posterize_color, random_displace_offset, saturation_vibrance, shake_offset, spin_degrees,
    swing_degrees, BoxBlurParams, CircularRippleParams, ColorAdjustParams, DarkGlowParams,
    FourColorGradientParams, GaussianBlurParams, GlowParams, LumakeyParams, MotionBlurParams,
    PixelateParams, RgbSepParams, SwirlParams, TileParams, TransformEffectParams, VignetteParams,
    VortexBlurParams, WarpBlurParams, WavewarpParams, WipeParams, ZoomBlurParams,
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
    /// Mode blending yang ada di preset tetapi belum ditafsirkan
    /// renderer (exclude dan id tak dikenal): (id XML, jumlah).
    /// Dilaporkan jelas, elemennya digambar normal.
    pub uninterpreted_blending: Vec<(String, usize)>,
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

/// Berkas audio preset dari daftar aset manifest yang terunduh. Aset
/// yang dirujuk elemen `audio` XML diterima apa pun mime-nya, karena
/// preset nyata menyimpan trek audio sebagai berkas MP4 bermime
/// video/mp4 (preset uji Pak Ko Di) dan ffmpeg tetap bisa mengambil
/// trek audionya. Bila rujukan XML tidak ada atau berkasnya hilang,
/// jatuh kembali ke aset bermime audio/* pertama.
fn audio_file(workdir: &Path, manifest: &Value, preset: Option<&Preset>) -> Option<PathBuf> {
    let assets = manifest.get("assets").and_then(Value::as_array)?;
    let downloaded = |asset: &Value| {
        asset.get("ok").and_then(Value::as_bool) == Some(true)
            && asset
                .get("file")
                .and_then(Value::as_str)
                .map(|relative| workdir.join(relative).exists())
                .unwrap_or(false)
    };
    let path_of = |asset: &Value| {
        asset
            .get("file")
            .and_then(Value::as_str)
            .map(|relative| workdir.join(relative))
    };
    if let Some(preset) = preset {
        for track in &preset.audio_tracks {
            let Some(source) = track.source.as_deref() else {
                continue;
            };
            let name = source.strip_prefix("amproj:").unwrap_or(source);
            if let Some(asset) = assets.iter().find(|asset| {
                downloaded(asset) && asset.get("name").and_then(Value::as_str) == Some(name)
            }) {
                return path_of(asset);
            }
        }
    }
    assets
        .iter()
        .find(|asset| {
            downloaded(asset)
                && asset
                    .get("mime_type")
                    .and_then(Value::as_str)
                    .map(|mime| mime.starts_with("audio/"))
                    .unwrap_or(false)
        })
        .and_then(path_of)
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

/// Geometri konten media dari properti `size` shape. Size adalah
/// setengah bentang shape dari tengahnya dalam piksel preset (bukti:
/// shape media 540x960 pada kanvas 1080x1920 menutupi penuh kanvas,
/// dan shape 540x960 berskala 2/3 pada kanvas 720x1280 juga tepat
/// menutupi penuh). Affine sampling memetakan koordinat kanvas ke
/// kanvas, jadi skala efektif konten adalah skala transformasi kali
/// (2 * size / dimensi preset). Tanpa properti size faktornya 1,
/// konten menutupi penuh kanvas pada scale 1 seperti sebelumnya.
/// Faktor diterapkan pada kolom matriks (M * diag(fx, fy)) supaya
/// rotasi tetap mengelilingi tengah layer.
fn media_geometry_affine(mut affine: Affine, layer: &Layer, preset: &Preset) -> Affine {
    if let Some((size_w, size_h)) = layer.size {
        let fx = 2.0 * size_w / preset.width.max(1) as f64;
        let fy = 2.0 * size_h / preset.height.max(1) as f64;
        affine.a *= fx;
        affine.c *= fx;
        affine.b *= fy;
        affine.d *= fy;
    }
    affine
}

/// Gambar dasar slot untuk jalur timing: crop tengah rasio output lalu
/// diskalakan ke ukuran output dengan filter Triangle. Sampling
/// bilinear titik dari resolusi asli menimbulkan moire pada gambar detail,
/// jadi gambar dasar sengaja didekatkan ke resolusi output.
fn is_video_path(path: &Path) -> bool {
    path.extension()
        .and_then(|extension| extension.to_str())
        .map(|extension| {
            matches!(
                extension.to_ascii_lowercase().as_str(),
                "mp4" | "mov" | "webm" | "mkv" | "m4v"
            )
        })
        .unwrap_or(false)
}

/// Dekode satu frame video lewat ffmpeg. Implementasi awal ini membuka satu
/// proses per slot video per frame; benar secara timing, tetapi sengaja belum
/// diklaim cepat. Upgrade path: decoder persisten per slot.
fn video_frame(
    path: &Path,
    time_seconds: f64,
    out_w: u32,
    out_h: u32,
) -> Result<image::RgbImage, RenderError> {
    let filter =
        format!("scale={out_w}:{out_h}:force_original_aspect_ratio=increase,crop={out_w}:{out_h}");
    let output = Command::new(ffmpeg_program())
        .args(["-v", "error", "-stream_loop", "-1", "-i"])
        .arg(path)
        .args([
            "-ss",
            &format!("{:.6}", time_seconds.max(0.0)),
            "-frames:v",
            "1",
            "-vf",
            &filter,
            "-f",
            "rawvideo",
            "-pix_fmt",
            "rgb24",
            "pipe:1",
        ])
        .output()
        .map_err(|error| msg(format!("gagal mendekode video {}: {error}", path.display())))?;
    if !output.status.success() {
        return Err(msg(format!(
            "ffmpeg gagal mendekode video {}: {}",
            path.display(),
            String::from_utf8_lossy(&output.stderr).trim()
        )));
    }
    image::RgbImage::from_raw(out_w, out_h, output.stdout)
        .ok_or_else(|| msg(format!("frame video {} tidak lengkap", path.display())))
}

fn media_base_image(
    path: &Path,
    time_seconds: f64,
    out_w: u32,
    out_h: u32,
) -> Result<image::RgbImage, RenderError> {
    if is_video_path(path) {
        video_frame(path, time_seconds, out_w, out_h)
    } else {
        timing_base_image(path, out_w, out_h)
    }
}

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
    for effect in layer.effects.iter().filter(|effect| !effect.hidden) {
        match effect.id.as_str() {
            "com.alightcreative.effects.oscillate3"
            | "com.alightcreative.effects.oscillate2"
            | "com.alightcreative.effects.oscillate" => {
                let (dx, dy) = oscillate_offset(effect, progress, elapsed_seconds);
                affine.tx += dx * ratio_x;
                affine.ty += dy * ratio_y;
            }
            "com.alightcreative.effects.randomdisplace" => {
                let (dx, dy) = random_displace_offset(effect, progress, elapsed_seconds);
                affine.tx += dx * ratio_x;
                affine.ty += dy * ratio_y;
            }
            "com.alightcreative.effects.shake2" | "com.alightcreative.effects.shake" => {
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
            "com.alightcreative.effects.swing" | "com.alightcreative.effects.swing2" => {
                let radians = swing_degrees(effect, progress, elapsed_seconds).to_radians();
                let (sin, cos) = radians.sin_cos();
                let swing = Affine {
                    a: cos,
                    b: -sin,
                    c: sin,
                    d: cos,
                    tx: 0.0,
                    ty: 0.0,
                    opacity: 1.0,
                };
                affine = swing.compose(affine);
            }
            "com.alightcreative.effects.flip3" => {
                let (axis_degrees, axis_scale) = flip_axis_scale(effect, progress);
                let radians = axis_degrees.to_radians();
                let (sin, cos) = radians.sin_cos();
                // Pengukuran fixture web: axis=0 memutar terhadap sumbu Y,
                // sehingga lebar (X) menyusut cos(angle), bukan tinggi.
                // R(axis) * diag(axis_scale, 1) * R(-axis).
                let mut flip = Affine {
                    a: axis_scale * cos * cos + sin * sin,
                    b: (axis_scale - 1.0) * sin * cos,
                    c: (axis_scale - 1.0) * sin * cos,
                    d: axis_scale * sin * sin + cos * cos,
                    tx: 0.0,
                    ty: 0.0,
                    opacity: 1.0,
                };
                // Fixture web axis=0 menunjukkan kemiringan tepi
                // dy/dx = -0,14*tan(angle). Dalam matriks sebelum
                // kompresi X ini setara shear c=-0,14*sin(angle).
                // PENDEKATAN: konstanta perspektif dikalibrasi pada kanvas
                // 720x1280; zdist/crop lain masih perlu fixture terpisah.
                let perspective = 0.14 * effect.value_at("angle", progress, 0.0).to_radians().sin();
                flip.a += perspective * sin * cos;
                flip.b += perspective * sin * sin;
                flip.c -= perspective * cos * cos;
                flip.d -= perspective * cos * sin;
                if axis_degrees.rem_euclid(180.0).abs() < 1e-6 {
                    flip.tx += 0.02
                        * out_w as f64
                        * (2.0 * effect.value_at("angle", progress, 0.0).to_radians()).sin();
                }
                affine = flip.compose(affine);
            }
            "com.alightcreative.effects.fade" => {
                affine.opacity *= fade_alpha(effect, progress, elapsed_seconds, remaining_seconds);
            }
            "com.alightcreative.effects.blink" | "com.alightcreative.effects.blink2" => {
                affine.opacity *= blink_alpha(effect, progress, elapsed_seconds);
            }
            "com.alightcreative.effects.flicker" | "com.alightcreative.effects.flicker2" => {
                affine.opacity *= flicker_alpha(effect, progress, elapsed_seconds);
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
    wavewarp: Vec<WavewarpParams>,
    swirl: Option<SwirlParams>,
    warpblur: Option<WarpBlurParams>,
    four_color: Option<FourColorGradientParams>,
    hue_shift: Option<f64>,
    satvib: Option<(f64, f64)>,
    solid_color: Option<([f64; 3], f64, u8)>,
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
        wavewarp: Vec::new(),
        swirl: None,
        warpblur: None,
        four_color: None,
        hue_shift: None,
        satvib: None,
        solid_color: None,
    };
    for effect in layer.effects.iter().filter(|effect| !effect.hidden) {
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
                // Preset nyata menumpuk dua wavewarp2 pada satu
                // layer; semuanya diterapkan berurutan.
                sample
                    .wavewarp
                    .push(WavewarpParams::from_effect(effect, progress));
            }
            "com.alightcreative.effects.wavewarp" => {
                sample
                    .wavewarp
                    .push(legacy_wavewarp_params(effect, progress));
            }
            "com.alightcreative.effects.swirl"
            | "com.alightcreative.effects.swirl2"
            | "com.alightcreative.effects.swirl3"
            | "com.alightcreative.effects.swirl4" => {
                sample.swirl = Some(SwirlParams::from_effect(effect, progress))
            }
            "com.alightcreative.effects.warpblur"
            | "com.alightcreative.effects.turbulentdisplace"
            | "com.alightcreative.effects.turbulentdisplace2"
            | "com.alightcreative.effects.turbulentdisplace3" => {
                sample.warpblur = Some(WarpBlurParams::from_effect(effect, progress));
            }
            "com.alightcreative.fourcolorgradient" => {
                sample.four_color = Some(FourColorGradientParams::from_effect(effect, progress));
            }
            "com.alightcreative.effects.hueshift" => {
                sample.hue_shift = Some(effect.value_at("hue", progress, 0.0));
            }
            "com.alightcreative.effects.satvib" => {
                sample.satvib = Some((
                    effect.value_at("saturation", progress, 0.0),
                    effect.value_at("vib", progress, 1.0),
                ));
            }
            "com.alightcreative.solidcolor" => {
                let raw = effect
                    .property("color")
                    .and_then(|property| property.raw_value.as_deref())
                    .unwrap_or("#FF2D1EF6");
                let (_, color) = parse_argb_color(raw).unwrap_or((1.0, [45.0, 30.0, 246.0]));
                sample.solid_color = Some((
                    color,
                    effect.value_at("alpha", progress, 1.0).clamp(0.0, 1.0),
                    effect
                        .value_at("blendMode", progress, 0.0)
                        .round()
                        .clamp(0.0, 2.0) as u8,
                ));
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
    if sample.swirl.is_some() || !sample.wavewarp.is_empty() || sample.warpblur.is_some() {
        let (mut nx, mut ny) = (src_x / out_w as f64, src_y / out_h as f64);
        if let Some(swirl) = sample.swirl {
            (nx, ny) = swirl.point(nx, ny);
        }
        src_x = nx * out_w as f64;
        src_y = ny * out_h as f64;
        // Wavewarp: st layerNorm didekati koordinat sumber
        // ternormalisasi kanvas sumbu y ke atas, screenSpace memakai
        // koordinat piksel tujuan. Geseran ternormalisasi layar
        // ditambahkan ke titik sampel, y dibalik ke koordinat
        // output y ke bawah.
        for wavewarp in &sample.wavewarp {
            let (st_x, st_y) = if wavewarp.screen_space {
                (x as f64 / out_w as f64, 1.0 - y as f64 / out_h as f64)
            } else {
                (nx, 1.0 - ny)
            };
            let (ox, oy) = wavewarp.offset(st_x, st_y);
            src_x += ox * out_w as f64;
            src_y -= oy * out_h as f64;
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
    if let Some(degrees) = sample.hue_shift {
        color = hue_shift(color, degrees);
    }
    if let Some((saturation, vibrance)) = sample.satvib {
        color = saturation_vibrance(color, saturation, vibrance);
    }
    if let Some((solid, alpha, mode)) = sample.solid_color {
        let replacement = match mode {
            1 => std::array::from_fn(|index| color[index] * solid[index] / 255.0),
            2 => std::array::from_fn(|index| {
                255.0 - (255.0 - color[index]) * (255.0 - solid[index]) / 255.0
            }),
            _ => solid,
        };
        color =
            std::array::from_fn(|index| color[index] * (1.0 - alpha) + replacement[index] * alpha);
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

/// Permukaan gambar: kanvas utama opak (alpha None, perilaku lama
/// persis) atau lapisan backing transparan untuk satu elemen
/// (alpha Some, rgb tersimpan premultiplied terhadap alpha-nya).
/// Backing dibuka mengikuti urutan pass asli: konten elemen digambar
/// opacity 1 beserta efeknya, opacity elemen diterapkan sesudahnya
/// saat backing dikompositkan ke kanvas, dengan mode blending elemen
/// melawan komposisi di bawah.
struct Surface {
    img: image::RgbImage,
    alpha: Option<Vec<f32>>,
}

impl Surface {
    fn opaque(width: u32, height: u32) -> Self {
        Self {
            img: image::RgbImage::new(width, height),
            alpha: None,
        }
    }

    fn transparent(width: u32, height: u32) -> Self {
        Self {
            img: image::RgbImage::new(width, height),
            alpha: Some(vec![0.0; (width * height) as usize]),
        }
    }

    fn width(&self) -> u32 {
        self.img.width()
    }
}

#[inline]
fn composite_pixel(canvas: &mut Surface, x: u32, y: u32, color: [f64; 3], alpha: f64) {
    let alpha = alpha.clamp(0.0, 1.0);
    if alpha <= 0.0 {
        return;
    }
    let stride = canvas.width() as usize * 3;
    let base = y as usize * stride + x as usize * 3;
    let raw = canvas.img.as_mut();
    for c in 0..3 {
        raw[base + c] = (raw[base + c] as f64 * (1.0 - alpha) + color[c] * alpha).round() as u8;
    }
    let width = canvas.width();
    if let Some(alpha_map) = &mut canvas.alpha {
        let index = (y * width + x) as usize;
        let old = alpha_map[index] as f64;
        alpha_map[index] = (alpha + old * (1.0 - alpha)) as f32;
    }
}

/// Konteks gambar satu frame scene.
struct SceneContext<'a> {
    preset: &'a Preset,
    parents: &'a std::collections::HashMap<String, usize>,
    slot_position: &'a std::collections::HashMap<String, usize>,
    bases: &'a [image::RgbImage],
    frame_interval_ms: f64,
    temporal_motion_blur: bool,
    out_w: u32,
    out_h: u32,
    media_drawn: bool,
    /// Pengali opacity konten elemen yang sedang digambar ke backing:
    /// 1/opacity elemen supaya konten tergambar opacity 1 dan opacity
    /// elemen baru diterapkan sesudah efek saat komposit backing.
    /// Di luar backing selalu 1.
    opacity_scale: f64,
}

/// Gambar satu layer media aktif, termasuk motion blur subframe.
fn draw_media_layer(
    ctx: &mut SceneContext,
    canvas: &mut Surface,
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
    // Definisi resmi motionblur 1 sampai 4 berparameter identik
    // (tune, usePos, useScale, useAngle, bedah APK); versi lama
    // deprecated tetapi preset nyata masih memakainya, jadi semuanya
    // dipetakan ke jalur subframe yang sama. Perbedaan semantik antar
    // versi di luar parameter itu belum diketahui, pendekatan dicatat
    // di docs/format-notes.md.
    let motion_blur = ctx
        .temporal_motion_blur
        .then(|| layer.effects.iter().filter(|effect| !effect.hidden))
        .into_iter()
        .flatten()
        .find(|effect| {
            matches!(
                effect.id.as_str(),
                "com.alightcreative.effects.motionblur"
                    | "com.alightcreative.effects.motionblur2"
                    | "com.alightcreative.effects.motionblur3"
                    | "com.alightcreative.effects.motionblur4"
            )
        })
        .map(|effect| MotionBlurParams::from_effect(effect, progress));
    let shutter_ms = motion_blur
        .map(|params| params.tune * ctx.frame_interval_ms)
        .unwrap_or(0.0);
    let samples = match motion_blur {
        Some(params) if shutter_ms > 0.0 => {
            let freeze = Some((local_time_ms, params));
            let start = media_geometry_affine(
                prepared_affine(
                    preset,
                    ctx.parents,
                    layer,
                    local_time_ms - shutter_ms / 2.0,
                    out_w,
                    out_h,
                    freeze,
                ),
                layer,
                preset,
            );
            let end = media_geometry_affine(
                prepared_affine(
                    preset,
                    ctx.parents,
                    layer,
                    local_time_ms + shutter_ms / 2.0,
                    out_w,
                    out_h,
                    freeze,
                ),
                layer,
                preset,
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
        sample.affine = prefix.compose(media_geometry_affine(sample.affine, layer, preset));
        sample.affine.opacity *= ctx.opacity_scale;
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
        sample.affine = prefix.compose(media_geometry_affine(sample.affine, layer, preset));
        sample.affine.opacity *= ctx.opacity_scale;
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
            let pixel = canvas.img.get_pixel_mut(x, y);
            for c in 0..3 {
                pixel[c] = (pixel[c] as f64 * (1.0 - alpha) + entry[c] as f64).round() as u8;
            }
            if let Some(alpha_map) = &mut canvas.alpha {
                let index = (y * out_w + x) as usize;
                let old = alpha_map[index] as f64;
                alpha_map[index] = (alpha + old * (1.0 - alpha)) as f32;
            }
        }
    }
    ctx.media_drawn = true;
}

/// Shape warna ber-efek penyesuaian di atas media yang sudah
/// digambar. Semantik aslinya dari definisi efek resmi (bedah
/// APK): lift adalah Copy Background, keluarannya campuran
/// komposisi di bawah yang dimask alpha konten elemen dan konten
/// elemen sendiri sebesar fill, jadi shape seperti ini menyalin
/// latar lalu efek berikutnya (wavewarp2, transform, pixelate2)
/// bekerja pada salinan itu di lapisan backing elemen. Opacity
/// elemen diterapkan sesudah efek saat backing dikompositkan ke
/// komposisi, jadi opacity yang memudar melemahkan seluruh hasil
/// penyesuaian. Sebelumnya opacity ini diabaikan dan lift
/// ditafsirkan sebagai pengangkat titik hitam, penyebab utama
/// selisih wilayah pixelate2 dan transform preset Pak Ko Di:
/// shape-nya beropacity memudar 1 ke 0 sambil scale transform
/// naik 1 ke 1,7, hasil web campuran salinan terzoom terpixelate
/// di atas gambar asal, hasil lama zoom pixelate kekuatan penuh.
fn apply_adjustment_shape(
    ctx: &SceneContext,
    canvas: &mut Surface,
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
    let opacity = (affine.opacity * ctx.opacity_scale).clamp(0.0, 1.0);
    if opacity <= 0.0 {
        return;
    }
    let (bbox_x0, bbox_y0, bbox_x1, bbox_y1) = shape_bbox(ctx, layer, affine);
    let region = Some((bbox_x0, bbox_y0, bbox_x1, bbox_y1));
    // Backing elemen: konten shape warna premultiplied, alpha dari
    // geometri shape. Efek bekerja berurutan pada backing ini.
    let mut work = Surface::transparent(ctx.out_w, ctx.out_h);
    let (fill_alpha, fill) = layer
        .fill_color
        .as_deref()
        .and_then(parse_argb_color)
        .unwrap_or((1.0, [255.0, 255.0, 255.0]));
    let (half_w, half_h) = layer.size.unwrap_or((
        ctx.preset.width as f64 / 2.0,
        ctx.preset.height as f64 / 2.0,
    ));
    let det = affine.a * affine.d - affine.b * affine.c;
    if det.abs() < 1e-9 {
        return;
    }
    let center = (ctx.out_w as f64 / 2.0, ctx.out_h as f64 / 2.0);
    if let Some(alpha_map) = &mut work.alpha {
        for y in bbox_y0..bbox_y1 {
            for x in bbox_x0..bbox_x1 {
                let dx = x as f64 + 0.5 - center.0 - affine.tx;
                let dy = y as f64 + 0.5 - center.1 - affine.ty;
                let lx = (affine.d * dx - affine.b * dy) / det / ratio_x;
                let ly = (-affine.c * dx + affine.a * dy) / det / ratio_y;
                if lx.abs() <= half_w && ly.abs() <= half_h {
                    let index = (y * ctx.out_w + x) as usize;
                    alpha_map[index] = fill_alpha as f32;
                    let pixel = work.img.get_pixel_mut(x, y);
                    for c in 0..3 {
                        pixel[c] = (fill[c] * fill_alpha).round() as u8;
                    }
                }
            }
        }
    }
    // Komposisi di bawah sebelum elemen ini, sumber lift.
    let comp = surface_to_premult(canvas);
    let mut comp_copied = false;
    for effect in layer.effects.iter().filter(|effect| !effect.hidden) {
        match effect.id.as_str() {
            "com.alightcreative.effects.lift" => {
                // Copy Background: keluaran campuran comp yang
                // dimask alpha konten saat ini dan konten sendiri
                // sebesar fill.
                let fill_mix = effect.value_at("fill", progress, 0.0).clamp(0.0, 1.0) as f32;
                let mut buffer = surface_to_premult(&work);
                for (index, pixel) in buffer.iter_mut().enumerate() {
                    let content_alpha = pixel[3] / 255.0;
                    for c in 0..4 {
                        pixel[c] =
                            comp[index][c] * content_alpha * (1.0 - fill_mix) + pixel[c] * fill_mix;
                    }
                }
                premult_to_surface(&mut work, &buffer);
                comp_copied = true;
            }
            "com.alightcreative.effects.wavewarp2" => {
                let wavewarp = WavewarpParams::from_effect(effect, progress);
                let source = surface_to_premult(&work);
                let mut target = source.clone();
                for y in bbox_y0..bbox_y1 {
                    for x in bbox_x0..bbox_x1 {
                        // st layerNorm dari koordinat lokal shape,
                        // atau screenNorm piksel tujuan bila
                        // screenSpace; sumbu y ke atas.
                        let (st_x, st_y) = if wavewarp.screen_space {
                            (
                                x as f64 / ctx.out_w as f64,
                                1.0 - y as f64 / ctx.out_h as f64,
                            )
                        } else {
                            let dx = x as f64 + 0.5 - center.0 - affine.tx;
                            let dy = y as f64 + 0.5 - center.1 - affine.ty;
                            let lx = (affine.d * dx - affine.b * dy) / det / ratio_x;
                            let ly = (-affine.c * dx + affine.a * dy) / det / ratio_y;
                            (lx / (2.0 * half_w) + 0.5, 0.5 - ly / (2.0 * half_h))
                        };
                        let (ox, oy) = wavewarp.offset(st_x, st_y);
                        target[(y * ctx.out_w + x) as usize] = sample_premult_bilinear(
                            &source,
                            ctx.out_w,
                            ctx.out_h,
                            x as f64 + ox * ctx.out_w as f64,
                            y as f64 - oy * ctx.out_h as f64,
                        );
                    }
                }
                premult_to_surface(&mut work, &target);
            }
            "com.alightcreative.effects.warpblur" => {
                let warp = WarpBlurParams::from_effect(effect, progress);
                if warp.intensity <= 0.0 {
                    continue;
                }
                let source = surface_to_premult(&work);
                let mut target = source.clone();
                for y in bbox_y0..bbox_y1 {
                    for x in bbox_x0..bbox_x1 {
                        let (nx, ny) = (x as f64 / ctx.out_w as f64, y as f64 / ctx.out_h as f64);
                        let (ox, oy) = warp.offset(nx, ny);
                        let (cx, cy) = (x as f64 - ox * ratio_x, y as f64 - oy * ratio_y);
                        let (tx, ty) = (
                            warp.parr[0] * warp.intensity * 0.5 * ratio_x,
                            warp.parr[1] * warp.intensity * 0.5 * ratio_y,
                        );
                        let mut sum = [0.0_f32; 4];
                        for (sx, sy) in [(cx - tx, cy - ty), (cx, cy), (cx + tx, cy + ty)] {
                            let tap =
                                sample_premult_bilinear(&source, ctx.out_w, ctx.out_h, sx, sy);
                            for c in 0..4 {
                                sum[c] += tap[c];
                            }
                        }
                        let index = (y * ctx.out_w + x) as usize;
                        for c in 0..4 {
                            target[index][c] = sum[c] / 3.0;
                        }
                    }
                }
                premult_to_surface(&mut work, &target);
            }
            "com.alightcreative.effects.transform" => {
                let params = TransformEffectParams::from_effect(effect, progress);
                transform_surface(&mut work, &params, ratio_x, ratio_y, region);
            }
            "com.alightcreative.effects.pixelate2" => {
                let params = PixelateParams::from_effect(effect, progress);
                if params.size > 0.0 {
                    pixelate_surface(&mut work, &params, ratio_x, ratio_y, region);
                }
            }
            "com.alightcreative.effects.wipe" | "com.alightcreative.effects.wipe2" => {
                let params = WipeParams::from_effect(effect, progress);
                wipe_surface(&mut work, &params, region);
            }
            "com.alightcreative.effects.lumakey"
            | "com.alightcreative.effects.lumakey2"
            | "com.alightcreative.effects.lumakey3" => {
                let params = LumakeyParams::from_effect(effect, progress);
                lumakey_surface(&mut work, &params, region);
            }
            // Efek pass pasca pada shape penyesuaian bekerja pada
            // salinan komposisi di bawah yang dimask alpha shape,
            // sama seperti sesudah lift. Bila lift belum menyalin,
            // salinan dibuat di sini supaya coloradj, glow, dan
            // kawan-kawannya menyesuaikan gambar, bukan rect shape.
            "com.alightcreative.glow"
            | "com.alightcreative.inner-glow"
            | "com.alightcreative.effects.darkglow"
            | "com.alightcreative.effects.chromaticzoomblur"
            | "com.alightcreative.effects.chromaticvortexblur"
            | "com.alightcreative.effects.vortexblur"
            | "com.alightcreative.effects.zoomblur"
            | "com.alightcreative.effects.zoomblur2"
            | "com.alightcreative.effects.zoomblur3"
            | "com.alightcreative.effects.lensblur"
            | "com.alightcreative.effects.lensblur2"
            | "com.alightcreative.effects.gaussianblur"
            | "com.alightcreative.effects.boxblur"
            | "com.alightcreative.effects.boxblur2"
            | "com.alightcreative.effects.boxblur3"
            | "com.alightcreative.effects.fastboxblur"
            | "com.alightcreative.effects.rgbsep"
            | "com.alightcreative.effects.vignette"
            | "com.alightcreative.effects.brightcont"
            | "com.alightcreative.effects.brightcont2"
            | "com.alightcreative.effects.coloradj"
            | "com.alightcreative.effects.invert"
            | "com.alightcreative.effects.posterize" => {
                if !comp_copied {
                    let mut buffer = surface_to_premult(&work);
                    for (index, pixel) in buffer.iter_mut().enumerate() {
                        let content_alpha = pixel[3] / 255.0;
                        for c in 0..4 {
                            pixel[c] = comp[index][c] * content_alpha;
                        }
                    }
                    premult_to_surface(&mut work, &buffer);
                    comp_copied = true;
                }
                apply_post_effect(ctx, &mut work, layer, effect, progress);
            }
            _ => {}
        }
    }
    composite_backing(canvas, &work, &BlendingMode::Normal, opacity);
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

/// Apakah shape ini lapisan penyesuaian: shape warna ber-efek comp
/// (lift, wavewarp2, warpblur, transform, pixelate2, wipe2, lumakey) di atas
/// media yang sudah digambar.
/// Shape seperti ini menerapkan efeknya langsung ke komposisi di
/// bawah, jadi tidak pernah dibuka backing store untuknya.
fn is_adjustment_shape(ctx: &SceneContext, layer: &Layer) -> bool {
    layer.fill_type.as_deref() == Some("color")
        && (ctx.media_drawn
            || layer
                .effects
                .iter()
                .any(|effect| !effect.hidden && effect.id == "com.alightcreative.effects.lift"))
        && layer
            .effects
            .iter()
            .filter(|effect| !effect.hidden)
            .any(|effect| {
                matches!(
                    effect.id.as_str(),
                    "com.alightcreative.effects.lift"
                        | "com.alightcreative.effects.wavewarp2"
                        | "com.alightcreative.effects.warpblur"
                        | "com.alightcreative.effects.transform"
                        | "com.alightcreative.effects.pixelate2"
                        | "com.alightcreative.effects.wipe2"
                        | "com.alightcreative.effects.lumakey"
                        | "com.alightcreative.effects.lumakey2"
                        | "com.alightcreative.effects.lumakey3"
                )
            })
}

/// Gambar shape warna atau gradien sebagai konten scene. Geometri size
/// ditafsirkan setengah bentang dari tengah shape. Gradien preset nyata
/// hanya membawa satu fillColor tanpa stop, jadi gradien digambar dari
/// fillColor di atas ke hitam di bawah sebagai pendekatan. Efek spin,
/// flip, shake, oscillate, dan fade masuk lewat affine; swirl dan
/// wavewarp mengubah koordinat; exposure dan lift lewat LUT.
fn draw_shape_layer(
    ctx: &mut SceneContext,
    canvas: &mut Surface,
    layer: &Layer,
    local_time_ms: f64,
    prefix: Affine,
) {
    let _profile = profile::guard(&profile::SHAPE_NS);
    if is_adjustment_shape(ctx, layer) {
        apply_adjustment_shape(ctx, canvas, layer, local_time_ms);
        return;
    }
    // Shape ber-efek fourcolorgradient bisa tidak membawa fillColor
    // sama sekali (preset uji Pak Ko Di); dasarnya dianggap putih opak
    // lalu gradien empat warna dicampur di atasnya.
    let has_four_color = layer
        .effects
        .iter()
        .any(|effect| !effect.hidden && effect.id == "com.alightcreative.fourcolorgradient");
    let (fill_alpha, fill) = match layer.fill_color.as_deref().and_then(parse_argb_color) {
        Some(parsed) => parsed,
        None if has_four_color => (1.0, [255.0, 255.0, 255.0]),
        None => return,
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
    sample.affine.opacity *= ctx.opacity_scale;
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
    // Tile adalah efek overdraw: konten shape diulang melewati batas
    // layer, lalu fourcolorgradient bekerja pada koordinat layerNorm
    // backing yang diperluas itu. Tanpa ini outro Pak Ko Di tampil
    // sebagai batang keras selebar shape, sedangkan hasil web gradien
    // lembut selebar backing. PENDEKATAN: cakupan backing adalah kotak
    // pembatas layar shape tertransformasi yang diperluas 1,5 kali,
    // sesuai max-overdraw 0,5 definisi tile dan dikalibrasi dari frame
    // web outro; geometri backing persisnya belum terbaca dari APK.
    let tiled_four_color = has_four_color && sample.tile.is_some();
    let (bbox_x0, bbox_y0, bbox_x1, bbox_y1) = if tiled_four_color {
        (0, 0, out_w, out_h)
    } else {
        shape_bbox(ctx, layer, affine)
    };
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
            for wavewarp in &sample.wavewarp {
                let (st_x, st_y) = if wavewarp.screen_space {
                    (x as f64 / out_w as f64, 1.0 - y as f64 / out_h as f64)
                } else {
                    let lx = (src_x - center.0) / ratio_x;
                    let ly = (src_y - center.1) / ratio_y;
                    (lx / (2.0 * half_w) + 0.5, 0.5 - ly / (2.0 * half_h))
                };
                let (ox, oy) = wavewarp.offset(st_x, st_y);
                src_x += ox * out_w as f64;
                src_y -= oy * out_h as f64;
            }
            // Koordinat lokal shape dalam piksel preset dari tengahnya.
            let lx = (src_x - center.0) / ratio_x;
            let ly = (src_y - center.1) / ratio_y;
            // Koordinat layerNorm: (0,0) dan (1,1) sudut berlawanan
            // layer, sumbu v ke atas.
            let layer_u = lx / (2.0 * half_w) + 0.5;
            let layer_v = 0.5 - ly / (2.0 * half_h);
            if tiled_four_color {
                let bounds_half_w =
                    affine.a.abs() * half_w * ratio_x + affine.b.abs() * half_h * ratio_y;
                let bounds_half_h =
                    affine.c.abs() * half_w * ratio_x + affine.d.abs() * half_h * ratio_y;
                if (x as f64 + 0.5 - center.0 - affine.tx).abs() > 1.5 * bounds_half_w
                    || (y as f64 + 0.5 - center.1 - affine.ty).abs() > 1.5 * bounds_half_h
                {
                    continue;
                }
                // Alpha konten sesudah tile: koordinat layerNorm
                // dibungkus mirror atau berulang, diskalakan dan
                // diputar mengelilingi tengah, lalu alpha shape hanya
                // ada bila titik sampelnya di dalam rect layer.
                let tile = sample.tile.expect("tiled_four_color berarti ada tile");
                let fold = |value: f64| {
                    if tile.mirror {
                        let folded = (value - 1.0).rem_euclid(2.0);
                        (folded - 1.0).abs()
                    } else {
                        value.rem_euclid(1.0)
                    }
                };
                let mut sample_u = fold(layer_u);
                let sample_v = fold(layer_v);
                if tile.phase != 0.0 && (layer_v.rem_euclid(2.0) >= 1.0) {
                    sample_u = fold(sample_u + tile.phase);
                }
                let scale = if tile.scale.abs() < 1e-9 {
                    1.0
                } else {
                    tile.scale
                };
                let aspect = half_w / half_h.max(1e-9);
                let mut local_x = (sample_u - 0.5) / scale * aspect;
                let mut local_y = (sample_v - 0.5) / scale;
                if tile.angle_degrees != 0.0 {
                    let radians = tile.angle_degrees.to_radians();
                    let (sin, cos) = radians.sin_cos();
                    let rotated_x = cos * local_x - sin * local_y;
                    let rotated_y = sin * local_x + cos * local_y;
                    local_x = rotated_x;
                    local_y = rotated_y;
                }
                let sampled_u = local_x / aspect + 0.5;
                let sampled_v = local_y + 0.5;
                if !(0.0..=1.0).contains(&sampled_u) || !(0.0..=1.0).contains(&sampled_v) {
                    continue;
                }
            } else if lx.abs() > half_w || ly.abs() > half_h {
                continue;
            }
            if corner > 0.0 && !tiled_four_color {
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
            if let Some(four_color) = sample.four_color {
                color = four_color.apply(color, layer_u, layer_v);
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
    canvas: &mut Surface,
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
    sample.affine.opacity *= ctx.opacity_scale;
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
            && layer.blending == Some(BlendingMode::Mask)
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

/// Opacity elemen pada waktu ini: channel opacity transformasi,
/// parent, efek fade, dan prefix scene pemiliknya, sama seperti yang
/// masuk affine konten. Dipakai wrapper pass untuk menerapkan opacity
/// sesudah efek, bukan pada konten sebelum efek.
fn element_opacity(ctx: &SceneContext, layer: &Layer, local_time_ms: f64, prefix: Affine) -> f64 {
    let affine = prepared_affine(
        ctx.preset,
        ctx.parents,
        layer,
        local_time_ms,
        ctx.out_w,
        ctx.out_h,
        None,
    );
    (affine.opacity * prefix.opacity).clamp(0.0, 1.0)
}

/// Apakah elemen membawa efek visual atau dekorasi tepi (border dan
/// shadow teks), syarat jalur backing pada urutan pass asli bila
/// opacity di bawah 1.
fn has_effects_or_edge(layer: &Layer) -> bool {
    layer.effects.iter().any(|effect| !effect.hidden)
        || layer
            .text
            .as_ref()
            .is_some_and(|text| text.border_size.is_some() || text.shadow_offset.is_some())
}

/// Gambar konten satu elemen tanpa wrapper pass: media, shape, teks,
/// atau isi embedScene rekursif. Opacity konten mengikuti
/// ctx.opacity_scale; wrapper backing mengaturnya supaya konten
/// tergambar opacity 1. Untuk embedScene pada jalur backing,
/// `embed_opacity_handled` membuat prefix anak opacity 1 karena
/// opacity embed diterapkan wrapper saat komposit backing.
fn draw_element_content(
    ctx: &mut SceneContext,
    canvas: &mut Surface,
    layer: &Layer,
    embed_parent_id: Option<&str>,
    local_time_ms: f64,
    prefix: Affine,
    embed_opacity_handled: bool,
) {
    match layer.kind.as_str() {
        "shape" if layer.is_media() => draw_media_layer(ctx, canvas, layer, local_time_ms, prefix),
        "shape" if layer.blending == Some(BlendingMode::Mask) => {}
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
            if embed_opacity_handled {
                sample.affine.opacity = 1.0;
            }
            let nested_time = local_time_ms - layer.start_ms.unwrap_or(0) as f64;
            draw_scene(ctx, canvas, layer.id.as_deref(), nested_time, sample.affine);
        }
        _ => {}
    }
}

/// Apakah elemen membawa efek pass pasca yang bekerja pada hasil
/// gambar elemen utuh (gaussianblur, circularripple2, wipe2,
/// pixelate2, transform, lumakey) dengan kekuatan
/// bukan nol pada waktu ini. Efek seperti itu memaksa lapisan backing
/// supaya blur dan riak diterapkan ke elemennya sendiri, bukan ke
/// komposisi di bawah.
fn has_post_effect(layer: &Layer, local_time_ms: f64) -> bool {
    let progress = layer.progress_at(local_time_ms).unwrap_or(0.0);
    layer
        .effects
        .iter()
        .filter(|effect| !effect.hidden)
        .any(|effect| match effect.id.as_str() {
            "com.alightcreative.effects.gaussianblur" => {
                GaussianBlurParams::from_effect(effect, progress).strength > 0.001
            }
            "com.alightcreative.effects.zoomblur"
            | "com.alightcreative.effects.zoomblur2"
            | "com.alightcreative.effects.zoomblur3"
            | "com.alightcreative.effects.chromaticzoomblur" => {
                ZoomBlurParams::from_effect(effect, progress).strength.abs() > 0.001
            }
            "com.alightcreative.glow"
            | "com.alightcreative.inner-glow"
            | "com.alightcreative.effects.darkglow"
            | "com.alightcreative.effects.chromaticvortexblur"
            | "com.alightcreative.effects.vortexblur"
            | "com.alightcreative.effects.boxblur"
            | "com.alightcreative.effects.boxblur2"
            | "com.alightcreative.effects.boxblur3"
            | "com.alightcreative.effects.fastboxblur"
            | "com.alightcreative.effects.rgbsep"
            | "com.alightcreative.effects.vignette"
            | "com.alightcreative.effects.brightcont"
            | "com.alightcreative.effects.brightcont2"
            | "com.alightcreative.effects.coloradj"
            | "com.alightcreative.effects.invert"
            | "com.alightcreative.effects.posterize" => true,
            "com.alightcreative.effects.lensblur"
            | "com.alightcreative.effects.lensblur2"
            | "com.alightcreative.effects.sharpen"
            | "com.alightcreative.effects.mirror"
            | "com.alightcreative.effects.dblur" => true,
            "com.alightcreative.effects.circularripple2" => {
                CircularRippleParams::from_effect(effect, progress).strength != 0.0
            }
            // Wipe dan lumakey selalu memask, pixelate dan transform
            // selalu mengubah hasil elemen selama parameternya bukan
            // netral.
            "com.alightcreative.effects.wipe" | "com.alightcreative.effects.wipe2" => true,
            "com.alightcreative.effects.lumakey"
            | "com.alightcreative.effects.lumakey2"
            | "com.alightcreative.effects.lumakey3" => true,
            "com.alightcreative.effects.pixelate2" => {
                let params = PixelateParams::from_effect(effect, progress);
                params.size > 0.0
            }
            "com.alightcreative.effects.transform" => {
                let params = TransformEffectParams::from_effect(effect, progress);
                params.scale != 1.0
                    || params.angle_degrees != 0.0
                    || params.offset != [0.0, 0.0]
                    || params.alpha < 1.0
            }
            _ => false,
        })
}

/// Terapkan efek pass pasca elemen ke lapisan backing-nya berurutan
/// sesuai urutan efek di XML, sesudah konten elemen digambar dan
/// sebelum clipping mask serta komposit opacity dan blending.
fn apply_post_effects(
    ctx: &SceneContext,
    backing: &mut Surface,
    layer: &Layer,
    local_time_ms: f64,
) {
    let progress = layer.progress_at(local_time_ms).unwrap_or(0.0);
    for effect in layer.effects.iter().filter(|effect| !effect.hidden) {
        apply_post_effect(ctx, backing, layer, effect, progress);
    }
}

/// Satu efek pass pasca pada backing, dipakai jalur elemen biasa
/// dan shape penyesuaian.
fn apply_post_effect(
    ctx: &SceneContext,
    backing: &mut Surface,
    layer: &Layer,
    effect: &crate::model::Effect,
    progress: f64,
) {
    let _ = layer;
    match effect.id.as_str() {
        "com.alightcreative.effects.gaussianblur" => {
            let params = GaussianBlurParams::from_effect(effect, progress);
            let sigma = params.sigma(ctx.out_w as f64, ctx.out_h as f64);
            if sigma > 0.05 {
                blur_surface(backing, sigma);
            }
        }
        "com.alightcreative.effects.circularripple2" => {
            let params = CircularRippleParams::from_effect(effect, progress);
            if params.strength != 0.0 {
                ripple_surface(backing, &params);
            }
        }
        "com.alightcreative.effects.zoomblur"
        | "com.alightcreative.effects.zoomblur2"
        | "com.alightcreative.effects.zoomblur3" => {
            let params = ZoomBlurParams::from_effect(effect, progress);
            if params.strength.abs() > 0.001 {
                zoom_blur_surface(backing, &params);
            }
        }
        "com.alightcreative.effects.chromaticzoomblur" => {
            let params = ZoomBlurParams::from_effect(effect, progress);
            if params.strength.abs() > 0.001 {
                chromatic_zoom_blur_surface(backing, &params);
            }
        }
        "com.alightcreative.effects.lensblur" | "com.alightcreative.effects.lensblur2" => {
            // PENDEKATAN: lens blur dipetakan ke Gaussian karena bentuk
            // aperture shader asli belum terbukti.
            let strength = effect.value_at("strength", progress, 0.15).abs();
            let radius = effect.value_at("radius", progress, 0.15).abs();
            let sigma = (strength * radius * (ctx.out_w as f64).hypot(ctx.out_h as f64) * 0.12)
                .clamp(0.0, 64.0);
            if sigma > 0.05 {
                blur_surface(backing, sigma);
            }
        }
        "com.alightcreative.effects.sharpen" => {
            let strength = effect.value_at("strength", progress, 1.0);
            let radius = effect.value_at("radius", progress, 1.0);
            if strength.abs() > 0.001 {
                sharpen_surface(backing, strength, radius);
            }
        }
        "com.alightcreative.effects.mirror" => {
            mirror_surface(
                backing,
                effect.value_at("type", progress, 0.0).round() as i32,
                effect.value_at("offset", progress, 0.0),
                effect.value_at("alpha", progress, 1.0).clamp(0.0, 1.0),
                effect.value_at("blendMode", progress, 0.0).round() as i32,
            );
        }
        "com.alightcreative.effects.dblur" => {
            directional_blur_surface(
                backing,
                effect.value_at("strength", progress, 0.15),
                effect.value_at("angle", progress, 0.0),
            );
        }
        "com.alightcreative.effects.wipe" | "com.alightcreative.effects.wipe2" => {
            let params = WipeParams::from_effect(effect, progress);
            wipe_surface(backing, &params, None);
        }
        "com.alightcreative.effects.lumakey"
        | "com.alightcreative.effects.lumakey2"
        | "com.alightcreative.effects.lumakey3" => {
            let params = LumakeyParams::from_effect(effect, progress);
            lumakey_surface(backing, &params, None);
        }
        "com.alightcreative.effects.pixelate2" => {
            let params = PixelateParams::from_effect(effect, progress);
            if params.size > 0.0 {
                let ratio_x = ctx.out_w as f64 / ctx.preset.width.max(1) as f64;
                let ratio_y = ctx.out_h as f64 / ctx.preset.height.max(1) as f64;
                pixelate_surface(backing, &params, ratio_x, ratio_y, None);
            }
        }
        "com.alightcreative.effects.transform" => {
            let params = TransformEffectParams::from_effect(effect, progress);
            let ratio_x = ctx.out_w as f64 / ctx.preset.width.max(1) as f64;
            let ratio_y = ctx.out_h as f64 / ctx.preset.height.max(1) as f64;
            transform_surface(backing, &params, ratio_x, ratio_y, None);
        }
        "com.alightcreative.glow" => {
            let params = GlowParams::from_effect(effect, progress);
            let ratio = ctx.out_w as f64 / ctx.preset.width.max(1) as f64;
            glow_surface(backing, &params, ratio, false);
        }
        "com.alightcreative.inner-glow" => {
            let params = GlowParams::from_effect(effect, progress);
            let ratio = ctx.out_w as f64 / ctx.preset.width.max(1) as f64;
            glow_surface(backing, &params, ratio, true);
        }
        "com.alightcreative.effects.darkglow" => {
            let params = DarkGlowParams::from_effect(effect, progress);
            dark_glow_surface(backing, &params);
        }
        "com.alightcreative.effects.vortexblur"
        | "com.alightcreative.effects.chromaticvortexblur" => {
            let params = VortexBlurParams::from_effect(effect, progress);
            vortex_blur_surface(backing, &params);
        }
        "com.alightcreative.effects.boxblur"
        | "com.alightcreative.effects.boxblur2"
        | "com.alightcreative.effects.boxblur3"
        | "com.alightcreative.effects.fastboxblur" => {
            let params = BoxBlurParams::from_effect(effect, progress);
            let ratio = ctx.out_w as f64 / ctx.preset.width.max(1) as f64;
            box_blur_surface(backing, &params, ratio);
        }
        "com.alightcreative.effects.rgbsep" => {
            let params = RgbSepParams::from_effect(effect, progress);
            let ratio_x = ctx.out_w as f64 / ctx.preset.width.max(1) as f64;
            rgb_sep_surface(backing, &params, ratio_x);
        }
        "com.alightcreative.effects.vignette" => {
            let params = VignetteParams::from_effect(effect, progress);
            vignette_surface(backing, &params);
        }
        "com.alightcreative.effects.brightcont"
        | "com.alightcreative.effects.brightcont2"
        | "com.alightcreative.effects.coloradj" => {
            let params = ColorAdjustParams::from_effect(effect, progress);
            color_map_surface(backing, |color| params.apply(color));
        }
        "com.alightcreative.effects.invert" => {
            color_map_surface(backing, |color| invert_color(effect, color));
        }
        "com.alightcreative.effects.posterize" => {
            color_map_surface(backing, |color| posterize_color(effect, progress, color));
        }
        _ => {}
    }
}

/// Baca backing premultiplied sebagai buffer f32 [r, g, b, a] dengan
/// alpha diskalakan 0..255 supaya keempat kanal seragam.
fn surface_to_premult(surface: &Surface) -> Vec<[f32; 4]> {
    let alpha = surface.alpha.as_deref().unwrap_or(&[]);
    surface
        .img
        .pixels()
        .enumerate()
        .map(|(index, pixel)| {
            [
                pixel[0] as f32,
                pixel[1] as f32,
                pixel[2] as f32,
                alpha.get(index).copied().unwrap_or(1.0) * 255.0,
            ]
        })
        .collect()
}

fn premult_to_surface(surface: &mut Surface, buffer: &[[f32; 4]]) {
    for (index, pixel) in surface.img.pixels_mut().enumerate() {
        for c in 0..3 {
            pixel[c] = buffer[index][c].round().clamp(0.0, 255.0) as u8;
        }
    }
    if let Some(alpha) = &mut surface.alpha {
        for (index, value) in alpha.iter_mut().enumerate() {
            *value = (buffer[index][3] / 255.0).clamp(0.0, 1.0);
        }
    }
}

/// Sharpen unsharp-mask pendekatan memakai blur yang sama dengan Gaussian.
fn sharpen_surface(surface: &mut Surface, strength: f64, radius: f64) {
    let original = surface_to_premult(surface);
    let mut blurred_surface = Surface {
        img: surface.img.clone(),
        alpha: surface.alpha.clone(),
    };
    blur_surface(&mut blurred_surface, radius.abs().clamp(0.5, 32.0));
    let blurred = surface_to_premult(&blurred_surface);
    let amount = strength.clamp(-4.0, 4.0) as f32;
    let output: Vec<[f32; 4]> = original
        .iter()
        .zip(&blurred)
        .map(|(source, blur)| {
            let mut pixel = *source;
            for channel in 0..3 {
                pixel[channel] = (source[channel] + (source[channel] - blur[channel]) * amount)
                    .clamp(0.0, 255.0);
            }
            pixel
        })
        .collect();
    premult_to_surface(surface, &output);
}

/// Mirror horizontal/vertical berdasarkan selector APK (0 horizontal,
/// 1 vertical). Blend mode 0 normal, 1 multiply, 2 screen; 3/4 didekati
/// normal karena semantik over/under belum terbukti.
fn mirror_surface(surface: &mut Surface, kind: i32, offset: f64, alpha: f64, mode: i32) {
    let source = surface_to_premult(surface);
    let (width, height) = (surface.img.width() as i32, surface.img.height() as i32);
    let mut output = source.clone();
    for y in 0..height {
        for x in 0..width {
            let (mx, my) = if kind == 1 {
                (
                    x,
                    (height - 1 - y + (offset * height as f64) as i32).rem_euclid(height),
                )
            } else {
                (
                    (width - 1 - x + (offset * width as f64) as i32).rem_euclid(width),
                    y,
                )
            };
            let index = (y * width + x) as usize;
            let mirrored = source[(my * width + mx) as usize];
            for channel in 0..3 {
                let blend = match mode {
                    1 => source[index][channel] * mirrored[channel] / 255.0,
                    2 => {
                        255.0
                            - (255.0 - source[index][channel]) * (255.0 - mirrored[channel]) / 255.0
                    }
                    _ => mirrored[channel],
                };
                output[index][channel] =
                    (source[index][channel] as f64 * (1.0 - alpha) + blend as f64 * alpha) as f32;
            }
        }
    }
    premult_to_surface(surface, &output);
}

/// Directional blur pendekatan lima tap sepanjang angle.
fn directional_blur_surface(surface: &mut Surface, strength: f64, angle: f64) {
    let source = surface_to_premult(surface);
    let (width, height) = (surface.img.width() as i32, surface.img.height() as i32);
    let distance = strength.abs() * (width as f64).hypot(height as f64) * 0.1;
    if distance < 0.5 {
        return;
    }
    let (sin, cos) = angle.to_radians().sin_cos();
    let mut output = source.clone();
    for y in 0..height {
        for x in 0..width {
            let mut sum = [0.0_f32; 4];
            for step in -2..=2 {
                let factor = step as f64 / 2.0;
                let sx = (x as f64 + cos * distance * factor).round() as i32;
                let sy = (y as f64 + sin * distance * factor).round() as i32;
                let pixel =
                    source[(sy.clamp(0, height - 1) * width + sx.clamp(0, width - 1)) as usize];
                for channel in 0..4 {
                    sum[channel] += pixel[channel];
                }
            }
            output[(y * width + x) as usize] = sum.map(|value| value / 5.0);
        }
    }
    premult_to_surface(surface, &output);
}

/// Zoom blur radial pendekatan: empat tap dari piksel menuju centerPoint.
/// Metadata APK menyebut centerPoint/strength/adaptive; jumlah tap dan kurva
/// kekuatan belum terbukti, jadi sengaja sederhana serta dibatasi.
fn zoom_blur_surface(surface: &mut Surface, params: &ZoomBlurParams) {
    let (width, height) = (surface.img.width() as i32, surface.img.height() as i32);
    if width <= 0 || height <= 0 {
        return;
    }
    let source = surface_to_premult(surface);
    let mut output = source.clone();
    let center_x = params.center[0].clamp(0.0, 1.0) * (width - 1) as f64;
    let center_y = (1.0 - params.center[1].clamp(0.0, 1.0)) * (height - 1) as f64;
    let strength = params.strength.abs().clamp(0.0, 2.0);
    let taps = if params.adaptive { 4 } else { 3 };
    let at =
        |x: i32, y: i32| source[(y.clamp(0, height - 1) * width + x.clamp(0, width - 1)) as usize];
    for y in 0..height {
        for x in 0..width {
            let mut sum = [0.0_f32; 4];
            for step in 0..taps {
                let factor = strength * step as f64 / (taps - 1).max(1) as f64;
                let sx = (x as f64 + (center_x - x as f64) * factor).round() as i32;
                let sy = (y as f64 + (center_y - y as f64) * factor).round() as i32;
                let pixel = at(sx, sy);
                for channel in 0..4 {
                    sum[channel] += pixel[channel];
                }
            }
            output[(y * width + x) as usize] = sum.map(|value| value / taps as f32);
        }
    }
    premult_to_surface(surface, &output);
}

/// Peta warna per piksel pada backing premultiplied: warna
/// di-unpremultiply, dipetakan, lalu di-premultiply lagi. Alpha
/// tidak berubah.
fn color_map_surface(surface: &mut Surface, map: impl Fn([f64; 3]) -> [f64; 3]) {
    let (width, height) = (surface.img.width(), surface.img.height());
    for y in 0..height {
        for x in 0..width {
            let index = (y * width + x) as usize;
            let alpha = surface
                .alpha
                .as_ref()
                .map(|map| map[index] as f64)
                .unwrap_or(1.0);
            if alpha <= 0.0 {
                continue;
            }
            let pixel = surface.img.get_pixel(x, y);
            let color = [
                pixel[0] as f64 / alpha,
                pixel[1] as f64 / alpha,
                pixel[2] as f64 / alpha,
            ];
            let mapped = map(color);
            let pixel = surface.img.get_pixel_mut(x, y);
            for c in 0..3 {
                pixel[c] = (mapped[c] * alpha).round().clamp(0.0, 255.0) as u8;
            }
        }
    }
}

/// Glow luar dan dalam pendekatan: alpha elemen diblur, diwarnai
/// color, lalu glow luar dikompositkan di bawah elemen dan glow
/// dalam dicampur di tepi dalam elemen. blendMode 1 multiply dan
/// 2 screen didekati pada warna glow melawan elemen, mode lain
/// normal. PENDEKATAN kurva hardness dan blend.
fn glow_surface(surface: &mut Surface, params: &GlowParams, ratio: f64, inner: bool) {
    let (width, height) = (surface.img.width(), surface.img.height());
    let sigma = params.sigma(width as f64, height as f64, ratio);
    if sigma < 0.05 || params.alpha <= 0.0 {
        return;
    }
    let original = surface_to_premult(surface);
    let mut blurred_surface = Surface {
        img: surface.img.clone(),
        alpha: surface.alpha.clone(),
    };
    blur_surface(&mut blurred_surface, sigma);
    let blurred = surface_to_premult(&blurred_surface);
    let sharpen = |a: f32| -> f32 {
        let curved = a.powf(1.0 - params.hardness as f32 * 0.75);
        (curved * params.alpha as f32).clamp(0.0, 1.0)
    };
    let output: Vec<[f32; 4]> = original
        .iter()
        .zip(&blurred)
        .map(|(orig, blur)| {
            let orig_alpha = orig[3] / 255.0;
            let blur_alpha = blur[3] / 255.0;
            if inner {
                // Tepi dalam: alpha elemen tinggi tetapi alpha blur
                // lebih rendah di dekat batas.
                let edge = ((orig_alpha - blur_alpha) * 2.0).clamp(0.0, 1.0);
                let mix = sharpen(edge) * orig_alpha;
                let mut pixel = *orig;
                for c in 0..3 {
                    let glow_premult = params.color[c] as f32 * orig_alpha;
                    pixel[c] = orig[c] * (1.0 - mix) + glow_premult * mix;
                }
                pixel
            } else {
                let glow_alpha = sharpen(blur_alpha);
                let mut pixel = [0.0_f32; 4];
                for c in 0..3 {
                    let glow_premult = params.color[c] as f32 * glow_alpha;
                    pixel[c] = glow_premult * (1.0 - orig_alpha) + orig[c];
                }
                pixel[3] = (glow_alpha + orig_alpha * (1.0 - glow_alpha)) * 255.0;
                pixel
            }
        })
        .collect();
    premult_to_surface(surface, &output);
}

/// Dark glow pendekatan: piksel gelap di bawah threshold menjadi
/// sumber pancaran warna terblur di bawah elemen.
fn dark_glow_surface(surface: &mut Surface, params: &DarkGlowParams) {
    let (width, height) = (surface.img.width(), surface.img.height());
    let original = surface_to_premult(surface);
    let mut source_surface = Surface::transparent(width, height);
    let source: Vec<[f32; 4]> = original
        .iter()
        .map(|pixel| {
            let alpha = pixel[3] / 255.0;
            if alpha <= 0.0 {
                return [0.0; 4];
            }
            let luma = (0.2126 * pixel[0] + 0.7152 * pixel[1] + 0.0722 * pixel[2]) / 255.0;
            let dark = ((params.threshold as f32 - luma) / params.threshold.max(0.01) as f32)
                .clamp(0.0, 1.0)
                * alpha;
            [
                params.color[0] as f32 * dark,
                params.color[1] as f32 * dark,
                params.color[2] as f32 * dark,
                dark * 255.0,
            ]
        })
        .collect();
    premult_to_surface(&mut source_surface, &source);
    let sigma = (params.strength * (width as f64).hypot(height as f64) * 0.02).clamp(0.5, 64.0);
    blur_surface(&mut source_surface, sigma);
    let blurred = surface_to_premult(&source_surface);
    let output: Vec<[f32; 4]> = original
        .iter()
        .zip(&blurred)
        .map(|(orig, glow)| {
            let orig_alpha = orig[3] / 255.0;
            let glow_alpha = (glow[3] / 255.0 * params.alpha as f32).clamp(0.0, 1.0);
            let mut pixel = [0.0_f32; 4];
            for c in 0..3 {
                pixel[c] = glow[c] * params.alpha as f32 * (1.0 - orig_alpha) + orig[c];
            }
            pixel[3] = (glow_alpha + orig_alpha * (1.0 - glow_alpha)) * 255.0;
            pixel
        })
        .collect();
    premult_to_surface(surface, &output);
}

/// Box blur keluarga: iter kali box blur sumbu, horizontal saja
/// bila hblur, selain itu kedua sumbu.
fn box_blur_surface(surface: &mut Surface, params: &BoxBlurParams, ratio: f64) {
    let (width, height) = (surface.img.width() as usize, surface.img.height() as usize);
    let radius = params.radius(width as f64, height as f64, ratio);
    if radius == 0 || width == 0 || height == 0 {
        return;
    }
    let mut buffer = surface_to_premult(surface);
    let mut scratch = vec![[0.0_f32; 4]; buffer.len()];
    for _ in 0..params.iterations {
        box_blur_axis(&buffer, &mut scratch, width, height, radius, true);
        if params.horizontal_only {
            std::mem::swap(&mut buffer, &mut scratch);
        } else {
            box_blur_axis(&scratch, &mut buffer, width, height, radius, false);
        }
    }
    premult_to_surface(surface, &buffer);
}

/// RGB separation: kanal merah disampel bergeser +offset, biru
/// -offset, hijau dan alpha tetap. PENDEKATAN centerChannel dan
/// mode belum ditafsirkan.
fn rgb_sep_surface(surface: &mut Surface, params: &RgbSepParams, ratio_x: f64) {
    let (width, height) = (surface.img.width(), surface.img.height());
    let (ox, oy) = params.offset(width as f64, ratio_x);
    if ox.abs() < 0.05 && oy.abs() < 0.05 {
        return;
    }
    let source = surface_to_premult(surface);
    let mut output = source.clone();
    for y in 0..height {
        for x in 0..width {
            let index = (y * width + x) as usize;
            let red = sample_premult_bilinear(&source, width, height, x as f64 + ox, y as f64 + oy);
            let blue =
                sample_premult_bilinear(&source, width, height, x as f64 - ox, y as f64 - oy);
            output[index][0] = red[0];
            output[index][2] = blue[2];
            output[index][3] = output[index][3].max(red[3]).max(blue[3]);
        }
    }
    premult_to_surface(surface, &output);
}

/// Vignette: tepi dicampur ke warna overlay sebesar faktor
/// vignette, punchout mengurangi alpha tepi sebagai gantinya.
fn vignette_surface(surface: &mut Surface, params: &VignetteParams) {
    let (width, height) = (surface.img.width(), surface.img.height());
    if params.strength <= 0.0 {
        return;
    }
    for y in 0..height {
        for x in 0..width {
            let factor = params.factor(
                (x as f64 + 0.5) / width.max(1) as f64,
                (y as f64 + 0.5) / height.max(1) as f64,
            );
            if factor <= 0.0 {
                continue;
            }
            let index = (y * width + x) as usize;
            let alpha = surface
                .alpha
                .as_ref()
                .map(|map| map[index] as f64)
                .unwrap_or(1.0);
            if params.punchout {
                let keep = 1.0 - factor;
                let pixel = surface.img.get_pixel_mut(x, y);
                for channel in &mut pixel.0 {
                    *channel = (*channel as f64 * keep).round() as u8;
                }
                if let Some(alpha_map) = &mut surface.alpha {
                    alpha_map[index] = (alpha_map[index] as f64 * keep) as f32;
                }
            } else if alpha > 0.0 {
                let pixel = surface.img.get_pixel_mut(x, y);
                for c in 0..3 {
                    let target = params.color[c] * alpha;
                    pixel[c] = (pixel[c] as f64 * (1.0 - factor) + target * factor)
                        .round()
                        .clamp(0.0, 255.0) as u8;
                }
            }
        }
    }
}

/// Vortex blur: sampel diputar mengelilingi tengah sebesar
/// strength putaran di tengah meluruh pada radius, dirata-rata
/// tiga tap sudut. Chromatic menambahkan geseran radial kanal
/// merah dan biru sebesar colorAberration.
fn vortex_blur_surface(surface: &mut Surface, params: &VortexBlurParams) {
    let (width, height) = (surface.img.width(), surface.img.height());
    if params.strength == 0.0 && params.aberration == 0.0 {
        return;
    }
    let source = surface_to_premult(surface);
    let center_x = params.center[0].clamp(0.0, 1.0) * width as f64;
    let center_y = (1.0 - params.center[1].clamp(0.0, 1.0)) * height as f64;
    let radius_px = params.radius * width.min(height) as f64;
    let mut output = source.clone();
    for y in 0..height {
        for x in 0..width {
            let dx = x as f64 + 0.5 - center_x;
            let dy = y as f64 + 0.5 - center_y;
            let dist = (dx * dx + dy * dy).sqrt();
            let falloff = (1.0 - dist / radius_px.max(1.0)).clamp(0.0, 1.0);
            let index = (y * width + x) as usize;
            let mut sum = [0.0_f32; 4];
            for step in -1..=1 {
                let angle = params.strength * std::f64::consts::TAU * falloff * step as f64 / 2.0;
                let (sin, cos) = angle.sin_cos();
                let sx = center_x + cos * dx - sin * dy - 0.5;
                let sy = center_y + sin * dx + cos * dy - 0.5;
                let tap = sample_premult_bilinear(&source, width, height, sx, sy);
                for c in 0..4 {
                    sum[c] += tap[c] / 3.0;
                }
            }
            if params.aberration != 0.0 && dist > 0.5 {
                let shift = params.aberration * falloff * width as f64 * 0.05;
                let (ux, uy) = (dx / dist, dy / dist);
                let red = sample_premult_bilinear(
                    &source,
                    width,
                    height,
                    x as f64 + ux * shift,
                    y as f64 + uy * shift,
                );
                let blue = sample_premult_bilinear(
                    &source,
                    width,
                    height,
                    x as f64 - ux * shift,
                    y as f64 - uy * shift,
                );
                sum[0] = red[0];
                sum[2] = blue[2];
            }
            output[index] = sum;
        }
    }
    premult_to_surface(surface, &output);
}

/// Chromatic zoom blur: zoom blur dengan kekuatan berbeda per
/// kanal, merah paling jauh, biru paling dekat, hijau di tengah.
fn chromatic_zoom_blur_surface(surface: &mut Surface, params: &ZoomBlurParams) {
    let (width, height) = (surface.img.width() as i32, surface.img.height() as i32);
    if width <= 0 || height <= 0 {
        return;
    }
    let source = surface_to_premult(surface);
    let center_x = params.center[0].clamp(0.0, 1.0) * (width - 1) as f64;
    let center_y = (1.0 - params.center[1].clamp(0.0, 1.0)) * (height - 1) as f64;
    let strength = params.strength.abs().clamp(0.0, 2.0);
    let taps = 4;
    let channel_scale = [1.5, 1.0, 0.5, 1.0];
    let mut output = source.clone();
    for y in 0..height {
        for x in 0..width {
            let mut sum = [0.0_f32; 4];
            for step in 0..taps {
                let base_factor = strength * step as f64 / (taps - 1) as f64;
                for c in 0..4 {
                    let factor = (base_factor * channel_scale[c]).clamp(0.0, 1.0);
                    let sx = (x as f64 + (center_x - x as f64) * factor).round() as i32;
                    let sy = (y as f64 + (center_y - y as f64) * factor).round() as i32;
                    let pixel =
                        source[(sy.clamp(0, height - 1) * width + sx.clamp(0, width - 1)) as usize];
                    sum[c] += pixel[c] / taps as f32;
                }
            }
            output[(y * width + x) as usize] = sum;
        }
    }
    premult_to_surface(surface, &output);
}

/// Blur Gaussian pendekatan pada backing premultiplied: tiga box blur
/// terpisah horizontal dan vertikal dengan jendela geser, radius box
/// sebesar sigma dibulatkan. Tepi direplikasi (clamp) supaya alpha di
/// tepi kanvas tidak bocor jadi gelap.
fn blur_surface(surface: &mut Surface, sigma: f64) {
    let (width, height) = (surface.img.width() as usize, surface.img.height() as usize);
    if width == 0 || height == 0 {
        return;
    }
    let radius = (sigma.round() as usize).clamp(1, 64);
    let mut buffer = surface_to_premult(surface);
    let mut scratch = vec![[0.0_f32; 4]; buffer.len()];
    for _ in 0..3 {
        box_blur_axis(&buffer, &mut scratch, width, height, radius, true);
        box_blur_axis(&scratch, &mut buffer, width, height, radius, false);
    }
    premult_to_surface(surface, &buffer);
}

/// Satu box blur jendela geser sepanjang satu sumbu, tepi clamp.
fn box_blur_axis(
    source: &[[f32; 4]],
    target: &mut [[f32; 4]],
    width: usize,
    height: usize,
    radius: usize,
    horizontal: bool,
) {
    let window = (2 * radius + 1) as f32;
    let (lines, length) = if horizontal {
        (height, width)
    } else {
        (width, height)
    };
    let index_of = |line: usize, pos: usize| {
        if horizontal {
            line * width + pos
        } else {
            pos * width + line
        }
    };
    for line in 0..lines {
        let mut sum = [0.0_f32; 4];
        for offset in -(radius as isize)..=(radius as isize) {
            let pos = offset.clamp(0, length as isize - 1) as usize;
            let value = source[index_of(line, pos)];
            for c in 0..4 {
                sum[c] += value[c];
            }
        }
        for pos in 0..length {
            let entry = &mut target[index_of(line, pos)];
            for c in 0..4 {
                entry[c] = sum[c] / window;
            }
            let leaving = (pos as isize - radius as isize).clamp(0, length as isize - 1) as usize;
            let entering =
                (pos as isize + radius as isize + 1).clamp(0, length as isize - 1) as usize;
            let out_value = source[index_of(line, leaving)];
            let in_value = source[index_of(line, entering)];
            for c in 0..4 {
                sum[c] += in_value[c] - out_value[c];
            }
        }
    }
}

/// Riak melingkar pada backing premultiplied: tiap piksel tujuan
/// menyampel bilinear dari titik tujuan ditambah geseran radial
/// definisi resmi, di luar kanvas transparan.
fn ripple_surface(surface: &mut Surface, params: &CircularRippleParams) {
    let (width, height) = (surface.img.width(), surface.img.height());
    let source = surface_to_premult(surface);
    let mut target = vec![[0.0_f32; 4]; source.len()];
    for y in 0..height {
        for x in 0..width {
            let (dx, dy) =
                params.displacement(x as f64 + 0.5, y as f64 + 0.5, width as f64, height as f64);
            let sx = x as f64 + dx;
            let sy = y as f64 + dy;
            target[(y * width + x) as usize] =
                sample_premult_bilinear(&source, width, height, sx, sy);
        }
    }
    premult_to_surface(surface, &target);
}

/// Sampel bilinear buffer premultiplied pada koordinat piksel; di luar
/// kanvas transparan, tepi tidak direplikasi.
fn sample_premult_bilinear(
    buffer: &[[f32; 4]],
    width: u32,
    height: u32,
    x: f64,
    y: f64,
) -> [f32; 4] {
    if x < -1.0 || y < -1.0 || x > width as f64 || y > height as f64 {
        return [0.0; 4];
    }
    let x0 = x.floor();
    let y0 = y.floor();
    let fx = (x - x0) as f32;
    let fy = (y - y0) as f32;
    let mut sum = [0.0_f32; 4];
    for (ox, oy, weight) in [
        (0.0, 0.0, (1.0 - fx) * (1.0 - fy)),
        (1.0, 0.0, fx * (1.0 - fy)),
        (0.0, 1.0, (1.0 - fx) * fy),
        (1.0, 1.0, fx * fy),
    ] {
        let px = x0 + ox;
        let py = y0 + oy;
        if px < 0.0 || py < 0.0 || px >= width as f64 || py >= height as f64 {
            continue;
        }
        let value = buffer[(py as u32 * width + px as u32) as usize];
        for c in 0..4 {
            sum[c] += value[c] * weight;
        }
    }
    sum
}

/// Terapkan wipe2 ke permukaan: alpha premultiplied dikali mask pita
/// wipe, jadi hanya pita start..end sepanjang angle yang tersisa.
/// Pada kanvas opak (shape penyesuaian) wilayah di luar pita
/// digelapkan ke hitam mengikuti alpha yang sama, pendekatan matte.
/// Wilayah dibatasi `region` bila diberikan.
fn wipe_surface(surface: &mut Surface, params: &WipeParams, region: Option<(u32, u32, u32, u32)>) {
    let (width, height) = (surface.img.width(), surface.img.height());
    let (x0, y0, x1, y1) = region.unwrap_or((0, 0, width, height));
    for y in y0..y1.min(height) {
        for x in x0..x1.min(width) {
            let keep = params.alpha_at(x as f64 + 0.5, y as f64 + 0.5, width as f64, height as f64);
            if keep >= 1.0 {
                continue;
            }
            let pixel = surface.img.get_pixel_mut(x, y);
            for channel in &mut pixel.0 {
                *channel = (*channel as f64 * keep).round() as u8;
            }
            if let Some(alpha_map) = &mut surface.alpha {
                let index = (y * width + x) as usize;
                alpha_map[index] = (alpha_map[index] as f64 * keep) as f32;
            }
        }
    }
}

/// Terapkan lumakey ke permukaan premultiplied: alpha tiap piksel
/// dikalikan faktor luminansinya, warna premultiplied ikut diskalakan
/// supaya komposit di atas latar menghasilkan matte luminansi.
/// Luminansi dihitung dari warna asal sebelum premultiply bila alpha
/// piksel diketahui. Wilayah dibatasi `region` bila diberikan.
fn lumakey_surface(
    surface: &mut Surface,
    params: &LumakeyParams,
    region: Option<(u32, u32, u32, u32)>,
) {
    let (width, height) = (surface.img.width(), surface.img.height());
    let (x0, y0, x1, y1) = region.unwrap_or((0, 0, width, height));
    for y in y0..y1.min(height) {
        for x in x0..x1.min(width) {
            let index = (y * width + x) as usize;
            let alpha = surface
                .alpha
                .as_ref()
                .map(|map| map[index] as f64)
                .unwrap_or(1.0);
            if alpha <= 0.0 {
                continue;
            }
            let pixel = surface.img.get_pixel(x, y);
            let color = [
                pixel[0] as f64 / alpha,
                pixel[1] as f64 / alpha,
                pixel[2] as f64 / alpha,
            ];
            let keep = params.alpha_factor(color);
            if keep >= 1.0 {
                continue;
            }
            let pixel = surface.img.get_pixel_mut(x, y);
            for channel in &mut pixel.0 {
                *channel = (*channel as f64 * keep).round() as u8;
            }
            if let Some(alpha_map) = &mut surface.alpha {
                alpha_map[index] = (alpha_map[index] as f64 * keep) as f32;
            }
        }
    }
}

/// Terapkan pixelate2 ke permukaan premultiplied mengikuti
/// definisi resmi: tiap piksel menyampel titik kisi selnya,
/// threshold memotong alpha hasil sampel, saturation menskalakan
/// warna dan alpha, lalu vignette mencampur hasil ke arah warna
/// dan alpha pangkat tiga sebesar vignette kali jarak dari sudut
/// sel, hanya bila size di atas 1,5. Wilayah dibatasi `region`
/// bila diberikan.
fn pixelate_surface(
    surface: &mut Surface,
    params: &PixelateParams,
    ratio_x: f64,
    ratio_y: f64,
    region: Option<(u32, u32, u32, u32)>,
) {
    let (width, height) = (surface.img.width(), surface.img.height());
    let source = surface_to_premult(surface);
    let mut target = source.clone();
    let (x0, y0, x1, y1) = region.unwrap_or((0, 0, width, height));
    for y in y0..y1.min(height) {
        for x in x0..x1.min(width) {
            let index = (y * width + x) as usize;
            let ((sx, sy), dist) = params.sample_point(
                x as f64 + 0.5,
                y as f64 + 0.5,
                width as f64,
                height as f64,
                ratio_x,
                ratio_y,
            );
            let mut sampled = sample_premult_bilinear(&source, width, height, sx - 0.5, sy - 0.5);
            // Kerja di ruang ternormalisasi 0..1 seperti definisi.
            for channel in &mut sampled {
                *channel /= 255.0;
            }
            if sampled[3] < params.threshold as f32 {
                sampled = [0.0; 4];
            } else if sampled[3] > 0.0 && params.saturation > 0.0 {
                let factor = sampled[3].max(params.saturation as f32) / sampled[3];
                for channel in &mut sampled {
                    *channel *= factor;
                }
            }
            if params.size > 1.5 && params.vignette > 0.0 {
                let mix = (params.vignette * dist) as f32;
                for c in 0..3 {
                    let cubed = (sampled[c] * sampled[c] * sampled[c]).min(0.9);
                    sampled[c] = sampled[c] * (1.0 - mix) + cubed * mix;
                }
                let cubed_alpha = sampled[3] * sampled[3] * sampled[3];
                sampled[3] = sampled[3] * (1.0 - mix) + cubed_alpha * mix;
            }
            for c in 0..4 {
                target[index][c] = sampled[c] * 255.0;
            }
        }
    }
    premult_to_surface(surface, &target);
}

/// Terapkan efek transform ke permukaan premultiplied mengikuti
/// definisi resmi: tiap piksel tujuan menyampel titik sumber hasil
/// scale, angle, dan offset mengelilingi tengah, hasil dikali
/// alpha, maskToLayer mengalikan hasil dengan alpha asal, dan
/// fill mengompositkan warna asal kali fill di bawah hasil.
/// Wilayah dibatasi `region` bila diberikan.
fn transform_surface(
    surface: &mut Surface,
    params: &TransformEffectParams,
    ratio_x: f64,
    ratio_y: f64,
    region: Option<(u32, u32, u32, u32)>,
) {
    let (width, height) = (surface.img.width(), surface.img.height());
    let source = surface_to_premult(surface);
    let mut target = source.clone();
    let (x0, y0, x1, y1) = region.unwrap_or((0, 0, width, height));
    for y in y0..y1.min(height) {
        for x in x0..x1.min(width) {
            let index = (y * width + x) as usize;
            let original = source[index];
            let (sx, sy) = params.source_point(
                x as f64 + 0.5,
                y as f64 + 0.5,
                width as f64,
                height as f64,
                ratio_x,
                ratio_y,
            );
            let mut sampled = if params.sample == 0 {
                let px = (sx - 0.5).round();
                let py = (sy - 0.5).round();
                if px < 0.0 || py < 0.0 || px >= width as f64 || py >= height as f64 {
                    [0.0; 4]
                } else {
                    source[(py as u32 * width + px as u32) as usize]
                }
            } else {
                sample_premult_bilinear(&source, width, height, sx - 0.5, sy - 0.5)
            };
            for channel in &mut sampled {
                *channel *= params.alpha as f32;
            }
            if params.mask_to_layer {
                let keep = original[3] / 255.0;
                for channel in &mut sampled {
                    *channel *= keep;
                }
            }
            if params.fill > 0.0001 || params.mask_to_layer {
                // Komposit warna asal kali fill di bawah hasil:
                // out = asal*fill*(1-alpha hasil) + hasil.
                let under = 1.0 - (sampled[3] / 255.0).clamp(0.0, 1.0);
                for c in 0..4 {
                    target[index][c] = original[c] * params.fill as f32 * under + sampled[c];
                }
            } else {
                target[index] = sampled;
            }
        }
    }
    premult_to_surface(surface, &target);
}

/// Kompositkan lapisan backing satu elemen ke kanvas: alpha backing
/// dilemahkan opacity elemen (opacity sesudah efek), lalu warna
/// di-blend melawan komposisi di bawah menurut mode elemen. Mode
/// tanpa rumus blend (normal, exclude, tak dikenal) dikompositkan
/// normal. Rumus komposit baku dengan backdrop ber-alpha:
/// co = as(1-ab)Cs + as ab B(cb,cs) + (1-as)cb_premult.
fn composite_backing(canvas: &mut Surface, backing: &Surface, mode: &BlendingMode, opacity: f64) {
    let Some(backing_alpha) = &backing.alpha else {
        return;
    };
    let (width, height) = (canvas.width(), canvas.img.height());
    for y in 0..height {
        for x in 0..width {
            let index = (y * width + x) as usize;
            let source_alpha = backing_alpha[index] as f64 * opacity;
            if source_alpha <= 0.0 {
                continue;
            }
            let backing_pixel = backing.img.get_pixel(x, y);
            let raw_alpha = backing_alpha[index] as f64;
            let source = [
                backing_pixel[0] as f64 / raw_alpha / 255.0,
                backing_pixel[1] as f64 / raw_alpha / 255.0,
                backing_pixel[2] as f64 / raw_alpha / 255.0,
            ];
            let backdrop_alpha = canvas
                .alpha
                .as_ref()
                .map(|alpha_map| alpha_map[index] as f64)
                .unwrap_or(1.0);
            let backdrop_premult = canvas.img.get_pixel(x, y).0.map(|channel| channel as f64);
            let backdrop = if backdrop_alpha > 0.0 {
                backdrop_premult.map(|channel| channel / backdrop_alpha / 255.0)
            } else {
                [0.0; 3]
            };
            let blended = blend_rgb(mode, backdrop, source).unwrap_or(source);
            let pixel = canvas.img.get_pixel_mut(x, y);
            for c in 0..3 {
                pixel[c] = (source_alpha * (1.0 - backdrop_alpha) * source[c] * 255.0
                    + source_alpha * backdrop_alpha * blended[c] * 255.0
                    + (1.0 - source_alpha) * backdrop_premult[c])
                    .round()
                    .clamp(0.0, 255.0) as u8;
            }
            if let Some(alpha_map) = &mut canvas.alpha {
                alpha_map[index] = (source_alpha + backdrop_alpha * (1.0 - source_alpha)) as f32;
            }
        }
    }
}

/// Gambar satu elemen mengikuti urutan pass asli dari bedah APK:
/// elemen tersembunyi sudah dilewati pemanggil, transform kamera dan
/// parenting masuk lewat affine konten, lalu jalur khusus membuka
/// lapisan backing bila blending bukan normal, elemen berikutnya
/// clipping mask, atau ada efek dan opacity di bawah 1. Di dalam
/// backing konten digambar opacity 1 beserta efek visualnya
/// berurutan, clipping mask berikutnya digambar sesudah elemen dasar
/// dan efeknya lalu memotong alpha backing, dan opacity elemen
/// diterapkan sesudah efek saat backing di-blend ke komposisi di
/// bawah. Bila opacity di bawah 1 dan ada efek blend, hasil backing
/// yang sudah dilemahkan opacity itulah yang di-blend, sama seperti
/// dua lapisan pada aplikasi aslinya. Screen di aplikasi asli tanpa
/// backing store, di sini backing dipakai internal supaya rumus
/// screen melawan komposisi bisa dihitung di kanvas opak. Shape
/// penyesuaian ber-efek comp selalu langsung ke komposisi, dan mode
/// exclude serta tak dikenal digambar normal sambil dilaporkan
/// belum ditafsirkan di laporan render.
fn draw_element(
    ctx: &mut SceneContext,
    canvas: &mut Surface,
    layer: &Layer,
    embed_parent_id: Option<&str>,
    local_time_ms: f64,
    prefix: Affine,
    clipping_masks: &[&Layer],
) {
    if !matches!(layer.kind.as_str(), "shape" | "text" | "embedScene") {
        return;
    }
    if is_adjustment_shape(ctx, layer) {
        draw_element_content(
            ctx,
            canvas,
            layer,
            embed_parent_id,
            local_time_ms,
            prefix,
            false,
        );
        return;
    }
    let mode = layer.blending.clone().unwrap_or(BlendingMode::Normal);
    let opacity = element_opacity(ctx, layer, local_time_ms, prefix);
    let needs_backing = mode.uses_backing_store()
        || mode == BlendingMode::Screen
        || !clipping_masks.is_empty()
        || has_post_effect(layer, local_time_ms)
        || (opacity < 1.0 && has_effects_or_edge(layer));
    if !needs_backing {
        draw_element_content(
            ctx,
            canvas,
            layer,
            embed_parent_id,
            local_time_ms,
            prefix,
            false,
        );
        return;
    }
    if opacity <= 0.0 {
        return;
    }
    let mut backing = Surface::transparent(ctx.out_w, ctx.out_h);
    let saved_scale = ctx.opacity_scale;
    if layer.kind == "embedScene" {
        ctx.opacity_scale = 1.0;
        draw_element_content(
            ctx,
            &mut backing,
            layer,
            embed_parent_id,
            local_time_ms,
            prefix,
            true,
        );
    } else {
        ctx.opacity_scale = saved_scale / opacity;
        draw_element_content(
            ctx,
            &mut backing,
            layer,
            embed_parent_id,
            local_time_ms,
            prefix,
            false,
        );
    }
    ctx.opacity_scale = saved_scale;
    apply_post_effects(ctx, &mut backing, layer, local_time_ms);
    for mask in clipping_masks {
        let mut mask_surface = Surface::transparent(ctx.out_w, ctx.out_h);
        ctx.opacity_scale = 1.0;
        draw_element_content(
            ctx,
            &mut mask_surface,
            mask,
            embed_parent_id,
            local_time_ms,
            prefix,
            mask.kind == "embedScene",
        );
        ctx.opacity_scale = saved_scale;
        if let (Some(backing_alpha), Some(mask_alpha)) = (&mut backing.alpha, &mask_surface.alpha) {
            for index in 0..backing_alpha.len() {
                let keep = mask_alpha[index] as f64;
                if keep < 1.0 {
                    backing_alpha[index] = (backing_alpha[index] as f64 * keep) as f32;
                    let x = (index as u32) % ctx.out_w;
                    let y = (index as u32) / ctx.out_w;
                    let pixel = backing.img.get_pixel_mut(x, y);
                    for channel in &mut pixel.0 {
                        *channel = (*channel as f64 * keep).round() as u8;
                    }
                }
            }
        }
    }
    composite_backing(canvas, &backing, &mode, opacity);
}

/// Gambar layer satu scene pada waktu lokal scene itu, berurutan
/// tumpukan dokumen. embedScene digambar rekursif dengan waktu lokal
/// scene bersarangnya (waktu absolut dikurangi startTime embed, rasio
/// 1:1 terverifikasi pada preset nyata) dan affine embed sebagai
/// prefix. Elemen clipping-mask yang langsung mengikuti satu elemen
/// dasar menempel ke elemen itu sebagai mask-nya dan tidak digambar
/// sendiri; clipping-mask tanpa elemen dasar dilewati.
fn draw_scene(
    ctx: &mut SceneContext,
    canvas: &mut Surface,
    embed_parent_id: Option<&str>,
    local_time_ms: f64,
    prefix: Affine,
) {
    let scene_indices: Vec<usize> = ctx
        .preset
        .layers
        .iter()
        .enumerate()
        .filter(|(_, layer)| layer.embed_parent_id.as_deref() == embed_parent_id)
        .map(|(index, _)| index)
        .collect();
    let mut position = 0;
    while position < scene_indices.len() {
        let layer = &ctx.preset.layers[scene_indices[position]];
        if layer.hidden
            || !layer.active_at(local_time_ms)
            || layer.blending == Some(BlendingMode::ClippingMask)
            || (layer.kind == "shape" && layer.blending == Some(BlendingMode::Mask))
        {
            position += 1;
            continue;
        }
        let mut masks: Vec<&Layer> = Vec::new();
        let mut next = position + 1;
        while next < scene_indices.len() {
            let candidate = &ctx.preset.layers[scene_indices[next]];
            if candidate.blending != Some(BlendingMode::ClippingMask) {
                break;
            }
            if !candidate.hidden && candidate.active_at(local_time_ms) {
                masks.push(candidate);
            }
            next += 1;
        }
        draw_element(
            ctx,
            canvas,
            layer,
            embed_parent_id,
            local_time_ms,
            prefix,
            &masks,
        );
        position = if next > position + 1 {
            next
        } else {
            position + 1
        };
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
        true,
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
    temporal_motion_blur: bool,
    out_w: u32,
    out_h: u32,
) -> image::RgbImage {
    let mut canvas = Surface::opaque(out_w, out_h);
    let mut ctx = SceneContext {
        preset,
        parents,
        slot_position,
        bases,
        frame_interval_ms,
        temporal_motion_blur,
        out_w,
        out_h,
        media_drawn: false,
        opacity_scale: 1.0,
    };
    draw_scene(&mut ctx, &mut canvas, None, time_ms, identity_affine());
    canvas.img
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

/// Render satu frame scene dari folder kerja hasil `prepare` memakai jalur
/// yang sama dengan render video. `time_ms` dibatasi ke durasi preset.
pub fn render_workdir_frame(
    workdir: &Path,
    output: &Path,
    time_ms: f64,
    target_height: Option<u32>,
) -> Result<(u32, u32), RenderError> {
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
    if !time_ms.is_finite() || time_ms < 0.0 {
        return Err(msg("waktu frame harus angka non-negatif dalam milidetik"));
    }
    let (out_w, out_h) = scaled_dimensions(preset_w, preset_h, target_height);
    let slots = slot_images(workdir, &manifest)?;
    let preset = parse_preset_file(workdir.join("project.xml")).ok();
    let use_timing = preset.as_ref().is_some_and(|preset| {
        preset.layers.iter().any(|layer| {
            layer.depth == 0
                && layer.is_media()
                && !layer.hidden
                && layer.start_ms.is_some()
                && layer.end_ms.is_some()
        })
    });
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
                media_base_image(path, time_ms / 1000.0, out_w, out_h)
            } else if is_video_path(path) {
                video_frame(path, time_ms / 1000.0, out_w, out_h)
            } else {
                base_image(path, out_w, out_h)
            }
        })
        .collect::<Result<_, _>>()?;
    if bases.is_empty() {
        return Err(msg(
            "preset tidak memiliki gambar media yang dapat dirender",
        ));
    }
    let time_ms = time_ms.min(duration_ms as f64);
    let frame = if use_timing {
        let preset = preset.as_ref().expect("preset ada pada jalur timing");
        timing_frame_with_parents(
            preset,
            &parent_index(preset),
            &slot_position,
            &bases,
            time_ms,
            1000.0 / preset.fps.max(1) as f64,
            false,
            out_w,
            out_h,
        )
    } else {
        let duration_seconds = duration_ms as f64 / 1000.0;
        let (index, progress, fade) = slot_at_time(time_ms / 1000.0, duration_seconds, bases.len());
        let mut image = slot_frame(&bases[index], progress, out_w, out_h);
        if let Some((next, weight)) = fade {
            image = blend(&image, &slot_frame(&bases[next], 0.0, out_w, out_h), weight);
        }
        image
    };
    if let Some(parent) = output.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent)
                .map_err(|error| msg(format!("gagal membuat folder output: {error}")))?;
        }
    }
    frame
        .save(output)
        .map_err(|error| msg(format!("gagal menulis frame PNG: {error}")))?;
    Ok((out_w, out_h))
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
    let audio = audio_file(workdir, &manifest, preset.as_ref());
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
                true,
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
    let uninterpreted_blending = match &preset {
        Some(preset) if use_timing => preset
            .blending_summaries()
            .into_iter()
            .filter(|(mode, _)| !mode.is_interpreted())
            .map(|(mode, count)| (mode.xml_id().to_string(), count))
            .collect(),
        _ => Vec::new(),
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
        uninterpreted_blending,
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
    fn media_size_is_half_extent_and_locally_applied_is_ignored() {
        // Geometri preset Pak Ko Di: kanvas 720x1280, shape media size
        // 540x960 (setengah bentang), skala transformasi 2/3. Konten
        // tepat menutupi penuh kanvas, jadi tepi tidak hitam dan tile
        // mirror tidak menggambar kaleidoskop. Tanpa properti size,
        // skala 2/3 yang sama menyisakan tepi hitam.
        let positions: std::collections::HashMap<String, usize> =
            [("amproj:a.webp".to_string(), 0)].into_iter().collect();
        let bases = vec![image::RgbImage::from_pixel(20, 20, image::Rgb([200, 0, 0]))];
        let make = |size_xml: &str, locally: &str| {
            parse_preset_xml(&format!(
                r#"<scene title="Uji" width="720" height="1280" totalTime="2000" fps="30">
                     <shape id="1" startTime="0" endTime="2000" fillType="media" fillImage="amproj:a.webp">
                       <transform><scale value="0.666667,0.666667" /></transform>
                       <effect id="com.alightcreative.effects.tile" locallyApplied="{locally}">
                         <property name="scale" type="float" value="1" />
                         <property name="mirror" type="bool" value="true" />
                       </effect>
                       {size_xml}
                     </shape>
                   </scene>"#
            ))
            .expect("preset valid")
        };
        let size_xml = r#"<property name="size" type="vec2" value="540,960" />"#;
        let sized = timing_frame(
            &make(size_xml, "false"),
            &positions,
            &bases,
            0.0,
            1000.0 / 30.0,
            18,
            32,
        );
        assert_eq!(sized.get_pixel(0, 0).0, [200, 0, 0], "tepi terisi konten");
        assert_eq!(sized.get_pixel(17, 31).0, [200, 0, 0]);
        let no_size = timing_frame(
            &make("", "false"),
            &positions,
            &bases,
            0.0,
            1000.0 / 30.0,
            18,
            32,
        );
        assert_eq!(no_size.get_pixel(0, 0).0, [200, 0, 0], "tile mengisi tepi");
        // Tanpa tile, size menentukan cakupan: bersize penuh, tanpa
        // size tepi hitam pada skala 2/3.
        let make_plain = |size_xml: &str| {
            parse_preset_xml(&format!(
                r#"<scene title="Uji" width="720" height="1280" totalTime="2000" fps="30">
                     <shape id="1" startTime="0" endTime="2000" fillType="media" fillImage="amproj:a.webp">
                       <transform><scale value="0.666667,0.666667" /></transform>
                       {size_xml}
                     </shape>
                   </scene>"#
            ))
            .expect("preset valid")
        };
        let plain_sized = timing_frame(
            &make_plain(size_xml),
            &positions,
            &bases,
            0.0,
            1000.0 / 30.0,
            18,
            32,
        );
        assert_eq!(plain_sized.get_pixel(0, 0).0, [200, 0, 0]);
        let plain_no_size = timing_frame(
            &make_plain(""),
            &positions,
            &bases,
            0.0,
            1000.0 / 30.0,
            18,
            32,
        );
        assert_eq!(plain_no_size.get_pixel(0, 0).0, [0, 0, 0]);
        // locallyApplied warisan format: true dan false menghasilkan
        // frame identik, sama seperti jalur render aplikasi versi 5
        // yang tidak membacanya (bedah APK tahap 3).
        let local_true = timing_frame(
            &make(size_xml, "true"),
            &positions,
            &bases,
            0.0,
            1000.0 / 30.0,
            18,
            32,
        );
        assert_eq!(sized.as_raw(), local_true.as_raw());
    }

    #[test]
    fn hidden_effect_is_skipped() {
        // Fade hidden pada layer pembuka Pak Ko Di tidak boleh
        // menggelapkan awal layer: jalur render aplikasi hanya
        // menjalankan efek tidak hidden (bedah APK tahap 2).
        let positions: std::collections::HashMap<String, usize> =
            [("amproj:a.webp".to_string(), 0)].into_iter().collect();
        let bases = vec![image::RgbImage::from_pixel(20, 20, image::Rgb([200, 0, 0]))];
        let make = |hidden: &str| {
            parse_preset_xml(&format!(
                r#"<scene title="Uji" width="100" height="100" totalTime="2000" fps="30">
                     <shape id="1" startTime="0" endTime="2000" fillType="media" fillImage="amproj:a.webp">
                       <effect id="com.alightcreative.effects.fade" hidden="{hidden}" locallyApplied="false">
                         <property name="inTime" type="float" value="0.5" />
                         <property name="outTime" type="float" value="0" />
                       </effect>
                     </shape>
                   </scene>"#
            ))
            .expect("preset valid")
        };
        // Pada 100 ms fade terlihat memberi alpha 0,2, fade hidden
        // memberi warna penuh.
        let visible = timing_frame(
            &make("false"),
            &positions,
            &bases,
            100.0,
            1000.0 / 30.0,
            10,
            10,
        );
        assert_eq!(visible.get_pixel(5, 5).0, [40, 0, 0]);
        let hidden = timing_frame(
            &make("true"),
            &positions,
            &bases,
            100.0,
            1000.0 / 30.0,
            10,
            10,
        );
        assert_eq!(hidden.get_pixel(5, 5).0, [200, 0, 0]);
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
    fn audio_file_accepts_mp4_referenced_by_audio_element() {
        // Preset Pak Ko Di: elemen audio merujuk berkas MP4 bermime
        // video/mp4. Berkas itu harus dipilih, bukan dilewati.
        let workdir =
            std::env::temp_dir().join(format!("amrender-audio-test-{}", std::process::id()));
        let assets_dir = workdir.join("assets");
        std::fs::create_dir_all(&assets_dir).expect("folder aset uji");
        std::fs::write(assets_dir.join("trek.MP4"), b"bukan mp4 asli").expect("berkas uji");
        std::fs::write(assets_dir.join("lain.mp3"), b"bukan mp3 asli").expect("berkas uji");
        let manifest = serde_json::json!({
            "assets": [
                {"name": "lain.mp3", "file": "assets/lain.mp3", "mime_type": "audio/mpeg", "ok": true},
                {"name": "trek.MP4", "file": "assets/trek.MP4", "mime_type": "video/mp4", "ok": true}
            ]
        });
        let preset = parse_preset_xml(
            r#"<scene title="Uji" width="100" height="100" totalTime="1000" fps="30">
                 <audio id="1" startTime="0" endTime="1000" src="amproj:trek.MP4" />
               </scene>"#,
        )
        .expect("preset valid");
        let picked = audio_file(&workdir, &manifest, Some(&preset)).expect("audio terpilih");
        assert!(picked.ends_with("assets/trek.MP4"), "{picked:?}");
        // Tanpa rujukan XML jatuh kembali ke mime audio/*.
        let fallback = audio_file(&workdir, &manifest, None).expect("audio fallback");
        assert!(fallback.ends_with("assets/lain.mp3"), "{fallback:?}");
        let _ = std::fs::remove_dir_all(&workdir);
    }

    #[test]
    fn blur_and_ripple_surfaces_change_backing() {
        // Impuls putih di tengah backing transparan: sesudah blur
        // tetangganya ikut terang dan puncaknya turun, alpha menyebar.
        let mut surface = Surface::transparent(21, 21);
        composite_pixel(&mut surface, 10, 10, [255.0, 255.0, 255.0], 1.0);
        blur_surface(&mut surface, 2.0);
        let center = surface.img.get_pixel(10, 10)[0];
        let neighbor = surface.img.get_pixel(12, 10)[0];
        assert!(center > 0 && center < 255, "puncak turun: {center}");
        assert!(neighbor > 0, "tetangga ikut terang: {neighbor}");
        let alpha = surface.alpha.as_ref().expect("alpha backing");
        assert!(alpha[10 * 21 + 12] > 0.0, "alpha menyebar");

        // Riak menggeser isi backing: garis vertikal terang tidak lagi
        // lurus sesudah ripple.
        let mut surface = Surface::transparent(40, 40);
        for y in 0..40 {
            composite_pixel(&mut surface, 20, y, [255.0, 255.0, 255.0], 1.0);
        }
        let params = CircularRippleParams {
            center: [0.0, 0.0],
            frequency: 8.5,
            radius: 0.8,
            strength: 0.025,
            phase: 0.0,
            feather: 0.1,
        };
        ripple_surface(&mut surface, &params);
        let moved = (0..40).any(|y| (0..40).any(|x| x != 20 && surface.img.get_pixel(x, y)[0] > 0));
        assert!(moved, "riak menggeser garis dari kolom asalnya");
    }

    #[test]
    fn lumakey_surface_keys_dark_pixels() {
        // Backing separuh gelap separuh terang, lumakey lowThreshold
        // 0,5 feather 0: sisi gelap alpha dan warnanya habis, sisi
        // terang utuh.
        let mut surface = Surface::transparent(20, 10);
        for y in 0..10 {
            for x in 0..20 {
                let v = if x < 10 { 40.0 } else { 220.0 };
                composite_pixel(&mut surface, x, y, [v, v, v], 1.0);
            }
        }
        lumakey_surface(
            &mut surface,
            &LumakeyParams {
                version: 3,
                low_threshold: 0.5,
                high_threshold: 1.0,
                feather: 0.0,
                invert: false,
                weighted: true,
            },
            None,
        );
        assert_eq!(surface.img.get_pixel(5, 5)[0], 0);
        assert_eq!(surface.img.get_pixel(15, 5)[0], 220);
        let alpha = surface.alpha.as_ref().expect("alpha backing");
        assert_eq!(alpha[5 * 20 + 5], 0.0);
        assert_eq!(alpha[5 * 20 + 15], 1.0);
    }

    #[test]
    fn wipe_pixelate_transform_surfaces() {
        // Wipe pita atas 0..0,2 angle 90: baris atas utuh, baris
        // tengah terpotong alpha dan warnanya.
        let mut surface = Surface::transparent(20, 20);
        for y in 0..20 {
            for x in 0..20 {
                composite_pixel(&mut surface, x, y, [200.0, 200.0, 200.0], 1.0);
            }
        }
        wipe_surface(
            &mut surface,
            &WipeParams {
                start: 0.0,
                end: 0.2,
                angle_degrees: 90.0,
                feather: 0.0,
            },
            None,
        );
        assert_eq!(surface.img.get_pixel(10, 1)[0], 200);
        assert_eq!(surface.img.get_pixel(10, 10)[0], 0);
        let alpha = surface.alpha.as_ref().expect("alpha backing");
        assert_eq!(alpha[10 * 20 + 10], 0.0);

        // Pixelate size 10 rasio 1 vignette 0: gradien horizontal
        // jadi tangga, piksel dalam satu sel berwarna sama.
        let mut surface = Surface::opaque(40, 10);
        for y in 0..10 {
            for x in 0..40 {
                let v = (x * 6) as u8;
                *surface.img.get_pixel_mut(x, y) = image::Rgb([v, v, v]);
            }
        }
        pixelate_surface(
            &mut surface,
            &PixelateParams {
                size: 10.0,
                stretch: [1.0, 1.0],
                offset: [0.0, 0.0],
                angle_degrees: 0.0,
                vignette: 0.0,
                screen_space: false,
                threshold: 0.0,
                saturation: 0.0,
            },
            1.0,
            1.0,
            None,
        );
        assert_eq!(
            surface.img.get_pixel(21, 5)[0],
            surface.img.get_pixel(24, 5)[0],
            "satu sel satu warna"
        );
        // Vignette 1 menggelapkan hasil ke arah warna pangkat tiga,
        // bukan mencampur ke piksel asal.
        let mut darkened = Surface::opaque(40, 10);
        for y in 0..10 {
            for x in 0..40 {
                *darkened.img.get_pixel_mut(x, y) = image::Rgb([200, 200, 200]);
            }
        }
        pixelate_surface(
            &mut darkened,
            &PixelateParams {
                size: 10.0,
                stretch: [1.0, 1.0],
                offset: [0.0, 0.0],
                angle_degrees: 0.0,
                vignette: 1.0,
                screen_space: false,
                threshold: 0.0,
                saturation: 0.0,
            },
            1.0,
            1.0,
            None,
        );
        assert!(
            darkened.img.get_pixel(20, 5)[0] < 160,
            "vignette menggelapkan: {}",
            darkened.img.get_pixel(20, 5)[0]
        );
        assert_ne!(
            surface.img.get_pixel(21, 5)[0],
            surface.img.get_pixel(35, 5)[0],
            "sel lain warna lain"
        );

        // Transform scale 2: impuls di kanan tengah membesar dan
        // bergeser menjauhi tengah, tengah tetap.
        let mut surface = Surface::transparent(41, 41);
        composite_pixel(&mut surface, 20, 20, [255.0, 255.0, 255.0], 1.0);
        composite_pixel(&mut surface, 30, 20, [255.0, 0.0, 0.0], 1.0);
        transform_surface(
            &mut surface,
            &TransformEffectParams {
                scale: 2.0,
                angle_degrees: 0.0,
                offset: [0.0, 0.0],
                mask_to_layer: false,
                alpha: 1.0,
                fill: 0.0,
                sample: 1,
            },
            1.0,
            1.0,
            None,
        );
        assert!(surface.img.get_pixel(20, 20)[0] > 0, "tengah tetap");
        assert!(
            surface.img.get_pixel(40, 20)[0] > 0,
            "impuls kanan pindah ke tepi sesudah zoom 2x"
        );
        assert_eq!(surface.img.get_pixel(30, 20)[0], 0, "posisi asal kosong");
    }

    #[test]
    fn timing_frame_motionblur3_and_four_color_tail() {
        // Motionblur3 legacy memakai jalur subframe yang sama sebagai
        // pendekatan renderer video; renderFrame web statis tidak
        // menjalankan motion blur temporal.
        let positions: std::collections::HashMap<String, usize> =
            [("amproj:a.webp".to_string(), 0)].into_iter().collect();
        let bases = vec![image::RgbImage::from_pixel(20, 20, image::Rgb([200, 0, 0]))];
        let preset = parse_preset_xml(
            r#"<scene title="Uji" width="100" height="100" totalTime="1000" fps="30">
                 <shape id="1" startTime="0" endTime="1000" fillType="media" fillImage="amproj:a.webp">
                   <transform>
                     <location><kf t="0" v="0,50,0" /><kf t="1" v="100,50,0" /></location>
                     <scale value="0.5,1" />
                   </transform>
                   <effect id="com.alightcreative.effects.motionblur3" locallyApplied="false">
                     <property name="tune" type="float" value="1.5" />
                     <property name="usePos" type="bool" value="true" />
                     <property name="useScale" type="bool" value="true" />
                     <property name="useAngle" type="bool" value="true" />
                   </effect>
                 </shape>
               </scene>"#,
        )
        .expect("preset valid");
        let frame = timing_frame(&preset, &positions, &bases, 500.0, 800.0, 20, 20);
        let edge = frame.get_pixel(2, 10)[0];
        assert!(edge > 0 && edge < 200, "tepi motionblur3 campuran: {edge}");

        // Shape warna tanpa fillColor ber-efek fourcolorgradient
        // hitam-putih seperti ekor Pak Ko Di: sudut warna putih terang,
        // tengahnya gelap karena bobot smoothstep definisi resmi.
        let preset = parse_preset_xml(
            r##"<scene title="Uji" width="100" height="100" totalTime="1000" fps="30">
                 <shape id="1" startTime="0" endTime="1000" fillType="color" s=".rect">
                   <transform><location value="50,50,0" /></transform>
                   <effect id="com.alightcreative.fourcolorgradient" locallyApplied="false">
                     <property name="color1" type="color" value="#ff000000" />
                     <property name="color2" type="color" value="#ffffffff" />
                     <property name="color3" type="color" value="#ff000000" />
                     <property name="color4" type="color" value="#ffffffff" />
                     <property name="blend" type="float" value="0.496" />
                     <property name="alpha" type="float" value="0.95" />
                     <property name="blendMode" type="int" value="0" />
                   </effect>
                   <property name="size" type="vec2" value="50,50" />
                 </shape>
               </scene>"##,
        )
        .expect("preset valid");
        let frame = timing_frame(&preset, &positions, &bases, 500.0, 1000.0 / 30.0, 20, 20);
        assert!(
            frame.get_pixel(0, 19)[0] > 200,
            "sudut putih fourcolorgradient terang: {}",
            frame.get_pixel(0, 19)[0]
        );
        assert!(
            frame.get_pixel(10, 10)[0] < 80,
            "tengah fourcolorgradient gelap: {}",
            frame.get_pixel(10, 10)[0]
        );

        // Shape sempit ber-tile sebelum fourcolorgradient, seperti
        // outro Pak Ko Di: gradien mengisi backing melewati batang
        // shape, bukan berhenti di tepi shape.
        let preset = parse_preset_xml(
            r##"<scene title="Uji" width="100" height="100" totalTime="1000" fps="30">
                 <shape id="1" startTime="0" endTime="1000" fillType="color" s=".rect">
                   <transform><location value="50,50,0" /></transform>
                   <effect id="com.alightcreative.effects.tile" locallyApplied="false">
                     <property name="scale" type="float" value="1" />
                     <property name="phase" type="float" value="0" />
                     <property name="mirror" type="bool" value="true" />
                     <property name="angle" type="float" value="0" />
                   </effect>
                   <effect id="com.alightcreative.fourcolorgradient" locallyApplied="false">
                     <property name="color1" type="color" value="#ffffffff" />
                     <property name="color2" type="color" value="#ffffffff" />
                     <property name="color3" type="color" value="#ffffffff" />
                     <property name="color4" type="color" value="#ffffffff" />
                     <property name="blend" type="float" value="1" />
                     <property name="alpha" type="float" value="1" />
                     <property name="blendMode" type="int" value="0" />
                   </effect>
                   <property name="size" type="vec2" value="5,50" />
                 </shape>
               </scene>"##,
        )
        .expect("preset valid");
        let frame = timing_frame(&preset, &positions, &bases, 500.0, 1000.0 / 30.0, 20, 20);
        assert!(
            frame.get_pixel(8, 10)[0] > 0,
            "tile fourcolorgradient mengisi luar shape: {}",
            frame.get_pixel(8, 10)[0]
        );
    }

    #[test]
    fn adjustment_lift_copies_background_and_opacity_fades_it() {
        // Shape penyesuaian hijau ber-efek lift fill 0 di atas media
        // merah: lift menyalin latar, jadi hasilnya merah bukan
        // hijau dan bukan merah terangkat. Opacity shape 0 membuat
        // penyesuaian tidak berpengaruh sama sekali.
        let positions: std::collections::HashMap<String, usize> =
            [("amproj:a.webp".to_string(), 0)].into_iter().collect();
        let bases = vec![image::RgbImage::from_pixel(20, 20, image::Rgb([200, 0, 0]))];
        let make_preset = |opacity: &str| {
            parse_preset_xml(&format!(
                r##"<scene title="Uji" width="100" height="100" totalTime="1000" fps="30">
                     <shape id="1" startTime="0" endTime="1000" fillType="media" fillImage="amproj:a.webp">
                       <transform><location value="50,50,0" /><scale value="1,1" /></transform>
                       <property name="size" type="vec2" value="50,50" />
                     </shape>
                     <shape id="2" startTime="0" endTime="1000" fillType="color" s=".rect">
                       <transform>
                         <location value="50,50,0" /><scale value="1,1" />
                         <opacity value="{opacity}" />
                       </transform>
                       <fillColor value="#ff00ff00" />
                       <effect id="com.alightcreative.effects.lift" locallyApplied="false">
                         <property name="fill" type="float" value="0" />
                       </effect>
                       <effect id="com.alightcreative.effects.transform" locallyApplied="false">
                         <property name="scale" type="float" value="2" />
                         <property name="alpha" type="float" value="1" />
                         <property name="fill" type="float" value="0" />
                         <property name="sample" type="int" value="1" />
                       </effect>
                       <property name="size" type="vec2" value="50,50" />
                     </shape>
                   </scene>"##
            ))
            .expect("preset valid")
        };
        for opacity in ["0", "0.5", "1"] {
            let preset = make_preset(opacity);
            let frame = timing_frame(&preset, &positions, &bases, 500.0, 1000.0 / 30.0, 20, 20);
            let pixel = frame.get_pixel(10, 10);
            assert_eq!(
                pixel.0,
                [200, 0, 0],
                "opacity {opacity}: lift menyalin latar merah"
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

    fn shape_scene(shapes: &str) -> Preset {
        parse_preset_xml(&format!(
            r##"<scene title="Uji" width="100" height="100" totalTime="2000" fps="30">
                 {shapes}
               </scene>"##
        ))
        .expect("preset valid")
    }

    fn full_shape(id: u32, color: &str, extra_attrs: &str, inner: &str) -> String {
        format!(
            r##"<shape id="{id}" startTime="0" endTime="2000" fillType="color" s=".rect" {extra_attrs}>
                 <transform><location value="50,50,0" /></transform>
                 <fillColor value="{color}" />
                 <property name="size" type="vec2" value="50,50" />
                 {inner}
               </shape>"##
        )
    }

    fn shape_frame(preset: &Preset) -> image::RgbImage {
        timing_frame(
            preset,
            &std::collections::HashMap::new(),
            &[],
            500.0,
            1000.0 / 30.0,
            20,
            20,
        )
    }

    #[test]
    fn timing_frame_blends_against_composition_below() {
        // Multiply putih di atas abu-abu mempertahankan abu-abu,
        // multiply hitam menghitamkan, screen hitam mempertahankan,
        // diff putih membalik abu-abu ke sekitar 127.
        let base = full_shape(1, "#ff808080", "", "");
        for (mode, color, expected) in [
            ("multiply", "#ffffffff", 128),
            ("multiply", "#ff000000", 0),
            ("screen", "#ff000000", 128),
            ("screen", "#ffffffff", 255),
            ("diff", "#ffffffff", 127),
            ("normal", "#ffffffff", 255),
        ] {
            let top = full_shape(2, color, &format!(r#"blending="{mode}""#), "");
            let frame = shape_frame(&shape_scene(&format!("{base}{top}")));
            let got = frame.get_pixel(10, 10)[0] as i32;
            assert!(
                (got - expected).abs() <= 1,
                "{mode} {color}: dapat {got}, harap {expected}"
            );
        }
    }

    #[test]
    fn timing_frame_opacity_applies_after_effects_and_blend() {
        // Multiply putih opacity 0,5 di atas abu-abu: backing putih
        // dilemahkan opacity lalu di-blend, hasilnya tetap abu-abu.
        // Bila opacity diterapkan ke warna sumber sebelum blend,
        // hasilnya abu-abu gelap sekitar 64.
        let base = full_shape(1, "#ff808080", "", "");
        let top = r##"<shape id="2" startTime="0" endTime="2000" fillType="color" s=".rect"
                        blending="multiply">
                        <transform>
                          <location value="50,50,0" />
                          <opacity value="0.5" />
                        </transform>
                        <fillColor value="#ffffffff" />
                        <property name="size" type="vec2" value="50,50" />
                      </shape>"##;
        let frame = shape_frame(&shape_scene(&format!("{base}{top}")));
        let got = frame.get_pixel(10, 10)[0] as i32;
        assert!((got - 128).abs() <= 1, "multiply opacity: dapat {got}");

        // Exposure offset pada shape hitam opacity 0,5 di atas putih:
        // efek dulu (hitam jadi abu-abu 127), opacity sesudahnya
        // (campur putih jadi sekitar 191), bukan sebaliknya.
        let base = full_shape(1, "#ffffffff", "", "");
        let top = format!(
            r##"<shape id="2" startTime="0" endTime="2000" fillType="color" s=".rect">
                 <transform>
                   <location value="50,50,0" />
                   <opacity value="0.5" />
                 </transform>
                 <fillColor value="#ff000000" />
                 <property name="size" type="vec2" value="50,50" />
                 <effect id="com.alightcreative.effects.exposure" locallyApplied="false">
                   <property name="exposure" type="float" value="0" />
                   <property name="gamma" type="float" value="1" />
                   <property name="offset" type="float" value="0.5" />
                 </effect>
               </shape>"##
        );
        let frame = shape_frame(&shape_scene(&format!("{base}{top}")));
        let got = frame.get_pixel(10, 10)[0] as i32;
        assert!((got - 191).abs() <= 2, "exposure opacity: dapat {got}");
    }

    #[test]
    fn timing_frame_clipping_mask_cuts_layer_below() {
        // Shape merah penuh diikuti clipping-mask putih setengah
        // bentang: tengah tetap merah, sudut kembali hitam dan mask
        // sendiri tidak digambar putih.
        let base = full_shape(1, "#ffff0000", "", "");
        let mask = r##"<shape id="2" startTime="0" endTime="2000" fillType="color" s=".rect"
                        blending="clipping-mask">
                        <transform><location value="50,50,0" /></transform>
                        <fillColor value="#ffffffff" />
                        <property name="size" type="vec2" value="25,25" />
                      </shape>"##;
        let frame = shape_frame(&shape_scene(&format!("{base}{mask}")));
        assert_eq!(frame.get_pixel(10, 10).0, [255, 0, 0]);
        assert_eq!(frame.get_pixel(1, 1).0, [0, 0, 0]);
        // Tanpa mask pendamping, merah menutupi sudut juga.
        let plain = shape_frame(&shape_scene(&base));
        assert_eq!(plain.get_pixel(1, 1).0, [255, 0, 0]);
    }

    #[test]
    fn unknown_and_exclude_blending_are_reported_not_silent() {
        let preset = shape_scene(&format!(
            "{}{}",
            full_shape(1, "#ffff0000", r#"blending="mode-aneh""#, ""),
            full_shape(2, "#ff00ff00", r#"blending="exclude""#, "")
        ));
        let summaries = preset.blending_summaries();
        assert_eq!(summaries.len(), 2);
        for (mode, count) in &summaries {
            assert_eq!(*count, 1);
            assert!(!mode.is_interpreted(), "{}", mode.xml_id());
        }
        assert!(summaries
            .iter()
            .any(|(mode, _)| mode == &BlendingMode::Unknown("mode-aneh".to_string())));
        // Elemennya tetap digambar normal, bukan hilang.
        let frame = shape_frame(&preset);
        assert_eq!(frame.get_pixel(10, 10).0, [0, 255, 0]);
    }
    #[test]
    fn glow_wave_effects_change_frame() {
        let positions: std::collections::HashMap<String, usize> =
            [("amproj:a.webp".to_string(), 0)].into_iter().collect();
        let gradient = image::RgbImage::from_fn(40, 40, |x, y| {
            image::Rgb([(x * 6) as u8, (y * 6) as u8, 128])
        });
        let bases = vec![gradient];
        let frame_with = |effect: &str| {
            let preset = parse_preset_xml(&format!(
                r#"<scene title="Uji" width="100" height="100" totalTime="2000" fps="30">
                     <shape id="1" startTime="0" endTime="2000" fillType="media" fillImage="amproj:a.webp">
                       {effect}
                     </shape>
                   </scene>"#
            ))
            .expect("preset valid");
            timing_frame(&preset, &positions, &bases, 500.0, 1000.0 / 30.0, 40, 40)
        };
        let plain = frame_with("");
        for effect in [
            r#"<effect id="com.alightcreative.effects.rgbsep" locallyApplied="false"><property name="strength" type="float" value="8" /><property name="angle" type="float" value="0" /></effect>"#,
            r#"<effect id="com.alightcreative.effects.vignette" locallyApplied="false"><property name="scale" type="float" value="0.3" /><property name="feather" type="float" value="0.5" /><property name="strength" type="float" value="1" /></effect>"#,
            r#"<effect id="com.alightcreative.effects.coloradj" locallyApplied="false"><property name="brightness" type="float" value="0.2" /></effect>"#,
            r#"<effect id="com.alightcreative.effects.boxblur2" locallyApplied="false"><property name="strength" type="float" value="0.2" /><property name="iter" type="float" value="2" /></effect>"#,
            r#"<effect id="com.alightcreative.effects.chromaticzoomblur" locallyApplied="false"><property name="strength" type="float" value="0.3" /></effect>"#,
            r#"<effect id="com.alightcreative.effects.vortexblur" locallyApplied="false"><property name="strength" type="float" value="0.2" /><property name="radius" type="float" value="0.8" /></effect>"#,
            r#"<effect id="com.alightcreative.effects.invert" locallyApplied="false" />"#,
            r#"<effect id="com.alightcreative.effects.blink" locallyApplied="false"><property name="freq" type="float" value="1" /></effect>"#,
            r##"<effect id="com.alightcreative.effects.darkglow" locallyApplied="false"><property name="strength" type="float" value="0.5" /><property name="threshold" type="float" value="0.8" /><property name="color" type="color" value="#ffff0000" /></effect>"##,
        ] {
            let frame = frame_with(effect);
            assert_ne!(
                frame.as_raw(),
                plain.as_raw(),
                "efek harus mengubah frame: {effect}"
            );
        }
        // Glow pada elemen kecil di atas latar: halo menyebar keluar
        // batas shape. Diuji langsung pada backing impuls.
        let mut surface = Surface::transparent(41, 41);
        composite_pixel(&mut surface, 20, 20, [255.0, 255.0, 255.0], 1.0);
        let glow = GlowParams {
            radius: 0.2,
            alpha: 1.0,
            hardness: 0.0,
            color: [255.0, 0.0, 0.0],
            blend_mode: 0,
        };
        glow_surface(&mut surface, &glow, 1.0, false);
        assert!(surface.img.get_pixel(24, 20)[0] > 0, "halo glow menyebar");
        assert_eq!(surface.img.get_pixel(24, 20)[1], 0, "halo berwarna merah");
    }
}

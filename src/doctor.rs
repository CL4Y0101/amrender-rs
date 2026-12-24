//! Perintah `doctor`: diagnosis lingkungan lokal untuk render.
//!
//! Pemeriksaan bawaan tidak memakai jaringan. Pemeriksaan online hanya
//! berjalan bila `--online` diberikan, dan hanya satu permintaan ringan
//! ke manifest CDN publik layanan am web, bukan resolusi preset. Jalur
//! tautan share bergantung pada layanan itu, sedangkan XML, ZIP, dan QR
//! berdiri sendiri, jadi kegagalan online adalah peringatan, bukan
//! kegagalan kritis.
//!
//! Doctor tidak memasang apa pun dan tidak menghapus isi cache. Uji
//! tulis folder memakai berkas sementara kecil bernama jelas milik
//! doctor yang selalu dibersihkan.

use crate::cache::{cache_stats, format_bytes, validate_cache_dir, CacheOptions};
use serde_json::json;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

/// Manifest CDN publik layanan am web, terdokumentasi di halaman
/// dokumentasi runtime mereka sebagai metadata publik distribusi.
const ONLINE_MANIFEST_URL: &str = "https://am.zervida.my.id/cdn/manifest.json";

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DoctorOptions {
    pub cache_dir: Option<PathBuf>,
    pub online: bool,
    pub json: bool,
}

/// Parse argumen sesudah kata `doctor`. Opsi tidak dikenal, duplikat,
/// dan argumen posisi ditolak jelas supaya salah ketik tidak diam-diam
/// diabaikan.
pub fn parse_doctor_options(args: &[String]) -> Result<DoctorOptions, String> {
    let mut options = DoctorOptions::default();
    let mut index = 0;
    while index < args.len() {
        match args[index].as_str() {
            "--online" => {
                if options.online {
                    return Err("opsi --online diberikan lebih dari sekali".to_string());
                }
                options.online = true;
                index += 1;
            }
            "--json" => {
                if options.json {
                    return Err("opsi --json diberikan lebih dari sekali".to_string());
                }
                options.json = true;
                index += 1;
            }
            "--cache-dir" => {
                if options.cache_dir.is_some() {
                    return Err("opsi --cache-dir diberikan lebih dari sekali".to_string());
                }
                let value = args
                    .get(index + 1)
                    .filter(|value| !value.starts_with("--") && !value.trim().is_empty())
                    .ok_or("opsi --cache-dir butuh nilai folder")?;
                options.cache_dir = Some(PathBuf::from(value));
                index += 2;
            }
            other => {
                return Err(format!(
                    "opsi doctor tidak dikenal: {other}. Pakai --cache-dir <folder>, --online, atau --json."
                ));
            }
        }
    }
    Ok(options)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DoctorStatus {
    Ok,
    Warning,
    Failed,
}

impl DoctorStatus {
    /// Label untuk keluaran teks Bahasa Indonesia.
    pub fn label(self) -> &'static str {
        match self {
            Self::Ok => "OK",
            Self::Warning => "PERINGATAN",
            Self::Failed => "GAGAL",
        }
    }

    /// Nilai stabil untuk keluaran JSON.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Ok => "ok",
            Self::Warning => "warning",
            Self::Failed => "failed",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DoctorCheck {
    pub name: String,
    pub status: DoctorStatus,
    pub detail: String,
    pub suggestion: Option<String>,
}

impl DoctorCheck {
    fn ok(name: &str, detail: String) -> Self {
        Self {
            name: name.to_string(),
            status: DoctorStatus::Ok,
            detail,
            suggestion: None,
        }
    }

    fn warning(name: &str, detail: String, suggestion: String) -> Self {
        Self {
            name: name.to_string(),
            status: DoctorStatus::Warning,
            detail,
            suggestion: Some(suggestion),
        }
    }

    fn failed(name: &str, detail: String, suggestion: String) -> Self {
        Self {
            name: name.to_string(),
            status: DoctorStatus::Failed,
            detail,
            suggestion: Some(suggestion),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DoctorReport {
    pub checks: Vec<DoctorCheck>,
}

impl DoctorReport {
    pub fn count(&self, status: DoctorStatus) -> usize {
        self.checks
            .iter()
            .filter(|check| check.status == status)
            .count()
    }

    /// Kode keluar: 0 bila tidak ada kegagalan kritis, peringatan saja
    /// tetap 0. Bukan nol bila ada pemeriksaan berstatus GAGAL.
    pub fn exit_code(&self) -> u8 {
        if self.count(DoctorStatus::Failed) > 0 {
            1
        } else {
            0
        }
    }

    pub fn render_text(&self) -> String {
        let mut out = String::from("amrender-rs doctor\n");
        for check in &self.checks {
            out.push_str(&format!(
                "[{}] {}: {}\n",
                check.status.label(),
                check.name,
                check.detail
            ));
            if let Some(suggestion) = &check.suggestion {
                out.push_str(&format!("  Saran: {suggestion}\n"));
            }
        }
        out.push_str(&format!(
            "Ringkasan: {} OK, {} peringatan, {} gagal.\n",
            self.count(DoctorStatus::Ok),
            self.count(DoctorStatus::Warning),
            self.count(DoctorStatus::Failed)
        ));
        out
    }

    /// JSON dengan field stabil per pemeriksaan. Dibangun lewat
    /// serde_json supaya escaping tanda kutip dan garis miring
    /// terbalik selalu benar.
    pub fn to_json(&self) -> String {
        let value = json!({
            "program": "amrender-rs",
            "version": env!("CARGO_PKG_VERSION"),
            "ok": self.exit_code() == 0,
            "summary": {
                "ok": self.count(DoctorStatus::Ok),
                "warning": self.count(DoctorStatus::Warning),
                "failed": self.count(DoctorStatus::Failed),
            },
            "checks": self.checks.iter().map(|check| json!({
                "name": check.name,
                "status": check.status.as_str(),
                "detail": check.detail,
                "suggestion": check.suggestion,
            })).collect::<Vec<_>>(),
        });
        serde_json::to_string_pretty(&value).unwrap_or_else(|_| "{}".to_string())
    }
}

/// Jalankan semua pemeriksaan doctor.
pub fn run_doctor(options: &DoctorOptions) -> DoctorReport {
    let mut checks = vec![program_check()];

    let ffmpeg_program = std::env::var("AMRENDER_FFMPEG").unwrap_or_else(|_| "ffmpeg".to_string());
    let ffmpeg_version = run_tool(&ffmpeg_program, &["-version"]);
    checks.push(evaluate_tool(
        "ffmpeg",
        &ffmpeg_program,
        &ffmpeg_version,
        true,
        &ffmpeg_install_suggestion(),
    ));
    let encoders = if ffmpeg_version.is_ok() {
        run_tool(&ffmpeg_program, &["-hide_banner", "-encoders"])
    } else {
        Err("ffmpeg tidak bisa dijalankan".to_string())
    };
    checks.push(evaluate_encoder("encoder libx264", "libx264", &encoders));
    checks.push(evaluate_encoder("encoder AAC", "aac", &encoders));

    let ffprobe_program =
        std::env::var("AMRENDER_FFPROBE").unwrap_or_else(|_| "ffprobe".to_string());
    let ffprobe_version = run_tool(&ffprobe_program, &["-version"]);
    checks.push(evaluate_tool(
        "ffprobe",
        &ffprobe_program,
        &ffprobe_version,
        false,
        &format!(
            "{} ffprobe biasanya satu paket dengan ffmpeg. Bila lokasinya di luar PATH, atur AMRENDER_FFPROBE ke path ffprobe.",
            ffmpeg_install_suggestion()
        ),
    ));

    let cache_dir = CacheOptions {
        dir: options.cache_dir.clone(),
        ..CacheOptions::default()
    }
    .resolve_dir();
    checks.push(check_cache_dir(&cache_dir));
    checks.push(evaluate_font(
        crate::render::system_font().map(|(_, path)| path.as_str()),
        crate::render::FontPlatform::current(),
    ));
    checks.push(cpu_check());
    checks.push(check_temp_dir(&std::env::temp_dir()));

    if options.online {
        checks.push(evaluate_online(online_manifest_check()));
    }

    DoctorReport { checks }
}

fn program_check() -> DoctorCheck {
    DoctorCheck::ok(
        "program",
        format!(
            "amrender-rs {} di {} {}",
            env!("CARGO_PKG_VERSION"),
            std::env::consts::OS,
            std::env::consts::ARCH
        ),
    )
}

fn ffmpeg_install_suggestion() -> String {
    match std::env::consts::OS {
        "windows" => "Pasang ffmpeg, misalnya `winget install Gyan.FFmpeg`, pastikan folder bin-nya masuk PATH, atau atur AMRENDER_FFMPEG ke path ffmpeg.exe.".to_string(),
        "macos" => "Pasang ffmpeg, misalnya `brew install ffmpeg`, pastikan masuk PATH, atau atur AMRENDER_FFMPEG ke path ffmpeg.".to_string(),
        _ => "Pasang ffmpeg dari manajer paket distro, misalnya `sudo apt install ffmpeg` di Ubuntu/Debian, pastikan masuk PATH, atau atur AMRENDER_FFMPEG ke path ffmpeg.".to_string(),
    }
}

/// Keluaran satu perintah eksternal yang sudah dijalankan.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToolOutput {
    pub success: bool,
    pub stdout: String,
    pub stderr: String,
}

fn run_tool(program: &str, args: &[&str]) -> Result<ToolOutput, String> {
    match Command::new(program).args(args).output() {
        Ok(output) => Ok(ToolOutput {
            success: output.status.success(),
            stdout: String::from_utf8_lossy(&output.stdout).into_owned(),
            stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
        }),
        Err(error) => Err(error.to_string()),
    }
}

/// Ambil versi dari baris pertama keluaran `-version`, bentuknya
/// `ffmpeg version 9.1 ...` atau `ffprobe version 9.1 ...`.
pub fn parse_tool_version(tool: &str, output: &str) -> Option<String> {
    let first = output.lines().next()?.trim();
    let rest = first.strip_prefix(tool)?.trim_start();
    let rest = rest.strip_prefix("version")?.trim_start();
    let version = rest.split_whitespace().next()?;
    if version.is_empty() {
        None
    } else {
        Some(version.to_string())
    }
}

/// Nilai pemeriksaan satu alat dari keluaran perintahnya. `critical`
/// menentukan status GAGAL atau PERINGATAN bila alat tidak bisa
/// dijalankan: ffmpeg kritis untuk render, ffprobe hanya untuk
/// verifikasi hasil.
pub fn evaluate_tool(
    name: &str,
    program: &str,
    result: &Result<ToolOutput, String>,
    critical: bool,
    suggestion: &str,
) -> DoctorCheck {
    let fail = |detail: String| {
        if critical {
            DoctorCheck::failed(name, detail, suggestion.to_string())
        } else {
            DoctorCheck::warning(name, detail, suggestion.to_string())
        }
    };
    match result {
        Err(error) => fail(format!(
            "{program} tidak ditemukan atau tidak bisa dijalankan: {error}"
        )),
        Ok(output) if !output.success => {
            let snippet = output
                .stderr
                .lines()
                .next()
                .unwrap_or("tanpa keterangan")
                .trim();
            fail(format!("{program} gagal dijalankan: {snippet}"))
        }
        Ok(output) => {
            let combined = if output.stdout.trim().is_empty() {
                &output.stderr
            } else {
                &output.stdout
            };
            match parse_tool_version(name, combined) {
                Some(version) => DoctorCheck::ok(
                    name,
                    format!("{program} versi {version} ditemukan"),
                ),
                None => DoctorCheck::warning(
                    name,
                    format!("{program} bisa dijalankan tetapi versinya tidak terbaca dari keluaran -version"),
                    format!("Periksa keluaran `{program} -version` secara manual. {suggestion}"),
                ),
            }
        }
    }
}

/// Apakah encoder tertentu ada di keluaran `ffmpeg -encoders`.
/// Nama encoder adalah token kedua tiap baris dan harus sama persis,
/// supaya `libx264rgb` tidak dihitung sebagai `libx264` dan `aac_at`
/// tidak dihitung sebagai `aac`.
pub fn encoder_available(encoders_output: &str, encoder: &str) -> bool {
    encoders_output.lines().any(|line| {
        let mut tokens = line.split_whitespace();
        let Some(flags) = tokens.next() else {
            return false;
        };
        // Kolom pertama daftar encoder adalah bendera enam karakter
        // seperti V....D atau A....D, baris judul dan pemisah gugur di
        // pemeriksaan ini.
        if flags.len() != 6
            || !flags
                .chars()
                .all(|ch| ch == '.' || ch.is_ascii_alphabetic())
            || !matches!(flags.chars().next(), Some('V' | 'A' | 'S'))
        {
            return false;
        }
        tokens.next() == Some(encoder)
    })
}

pub fn evaluate_encoder(
    name: &str,
    encoder: &str,
    result: &Result<ToolOutput, String>,
) -> DoctorCheck {
    let suggestion = format!(
        "Render memakai encoder {encoder}. {} Build ffmpeg harus menyertakan encoder itu, periksa dengan `ffmpeg -hide_banner -encoders`.",
        ffmpeg_install_suggestion()
    );
    match result {
        Err(error) => DoctorCheck::failed(
            name,
            format!("tidak bisa diperiksa karena daftar encoder ffmpeg gagal dibaca: {error}"),
            suggestion,
        ),
        Ok(output) if !output.success => DoctorCheck::failed(
            name,
            "tidak bisa diperiksa karena `ffmpeg -encoders` gagal".to_string(),
            suggestion,
        ),
        Ok(output) => {
            let combined = format!("{}\n{}", output.stdout, output.stderr);
            if encoder_available(&combined, encoder) {
                DoctorCheck::ok(name, format!("encoder {encoder} tersedia di ffmpeg"))
            } else {
                DoctorCheck::failed(
                    name,
                    format!("encoder {encoder} tidak ada di daftar encoder ffmpeg"),
                    suggestion,
                )
            }
        }
    }
}

/// Periksa folder cache: validasi keamanan yang sama dengan prune,
/// keberadaan, kemampuan tulis lewat berkas sementara kecil milik
/// doctor, dan ringkasan statistik. Isi cache tidak pernah dihapus.
pub fn check_cache_dir(dir: &Path) -> DoctorCheck {
    let name = "folder cache";
    let validated = match validate_cache_dir(dir) {
        Ok(validated) => validated,
        Err(message) => {
            return DoctorCheck::warning(
                name,
                format!("{}: {message}", dir.display()),
                "Pakai subfolder cache khusus, misalnya lewat --cache-dir atau AMRENDER_CACHE_DIR, dan tunjuk folder aslinya bila sekarang berupa symlink. Cache yang tidak bisa dipakai tidak menggagalkan render lokal, tetapi inspect tautan share akan memukul layanan am web setiap kali.".to_string(),
            );
        }
    };
    let existed = validated.is_dir();
    if !existed {
        if let Err(error) = std::fs::create_dir_all(&validated) {
            return DoctorCheck::warning(
                name,
                format!(
                    "{} belum ada dan tidak bisa dibuat: {error}",
                    validated.display()
                ),
                "Periksa izin folder induknya, atau pilih folder lain lewat --cache-dir atau AMRENDER_CACHE_DIR.".to_string(),
            );
        }
    }
    if let Err(error) = write_probe(&validated) {
        return DoctorCheck::warning(
            name,
            format!("{} ada tetapi tidak bisa ditulis: {error}", validated.display()),
            "Periksa izin tulis folder itu, atau pilih folder lain lewat --cache-dir atau AMRENDER_CACHE_DIR.".to_string(),
        );
    }
    let stats_detail = match cache_stats(&validated) {
        Ok(stats) => format!(
            "{} entri resolusi, {} berkas aset, total {} ({} byte)",
            stats.resolution_entries,
            stats.asset_files,
            format_bytes(stats.total_bytes()),
            stats.total_bytes()
        ),
        Err(message) => format!("statistik tidak terbaca: {message}"),
    };
    DoctorCheck::ok(
        name,
        format!(
            "{} {}, bisa ditulis, isi cache: {stats_detail}",
            validated.display(),
            if existed {
                "ada"
            } else {
                "belum ada, baru dibuat doctor"
            }
        ),
    )
}

pub fn check_temp_dir(dir: &Path) -> DoctorCheck {
    let name = "folder sementara";
    if !dir.is_dir() {
        return DoctorCheck::warning(
            name,
            format!("{} tidak ditemukan", dir.display()),
            "Periksa variabel lingkungan folder sementara sistem (TMPDIR di Linux/macOS, TEMP di Windows).".to_string(),
        );
    }
    match write_probe(dir) {
        Ok(()) => DoctorCheck::ok(name, format!("{} bisa ditulis", dir.display())),
        Err(error) => DoctorCheck::warning(
            name,
            format!("{} tidak bisa ditulis: {error}", dir.display()),
            "Periksa izin tulis dan ruang kosong folder sementara, atau arahkan TMPDIR/TEMP ke folder yang bisa ditulis.".to_string(),
        ),
    }
}

/// Penjaga berkas uji tulis: berkas dihapus saat penjaga dibuang,
/// termasuk bila penulisan gagal di tengah.
struct ProbeFile {
    path: PathBuf,
}

impl Drop for ProbeFile {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.path);
    }
}

/// Uji tulis satu berkas sementara kecil bernama jelas milik doctor,
/// lalu hapus lagi. Tidak menyentuh berkas lain di folder itu.
pub fn write_probe(dir: &Path) -> Result<(), String> {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_nanos())
        .unwrap_or(0);
    let mut last_error = String::new();
    for attempt in 0..8 {
        let path = dir.join(format!(
            ".amrender-doctor-probe-{}-{nanos}-{attempt}.tmp",
            std::process::id()
        ));
        match std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
        {
            Ok(mut file) => {
                let _probe = ProbeFile { path };
                file.write_all(b"amrender-rs doctor\n")
                    .and_then(|_| file.flush())
                    .map_err(|error| error.to_string())?;
                return Ok(());
            }
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {
                last_error = error.to_string();
                continue;
            }
            Err(error) => return Err(error.to_string()),
        }
    }
    Err(format!(
        "nama berkas uji tulis selalu bentrok: {last_error}"
    ))
}

/// Font sistem pengganti untuk teks preset, dicari dengan cara yang
/// sama seperti renderer. Font asli preset tidak ikut paket dan tidak
/// diklaim tersedia di sini.
pub fn evaluate_font(
    font_path: Option<&str>,
    platform: crate::render::FontPlatform,
) -> DoctorCheck {
    let name = "font sistem";
    match font_path {
        Some(path) => DoctorCheck::ok(
            name,
            format!(
                "teks preset akan digambar dengan font sistem pengganti {path} (bukan font asli preset)"
            ),
        ),
        None => DoctorCheck::warning(
            name,
            "font sistem pengganti tidak ditemukan, layer teks preset tidak akan digambar".to_string(),
            match platform {
                crate::render::FontPlatform::Windows => "Atur AMRENDER_FONT ke berkas font .ttf yang ada, misalnya C:\\Windows\\Fonts\\arialbd.ttf atau C:\\Windows\\Fonts\\segoeuib.ttf.".to_string(),
                crate::render::FontPlatform::MacOs => "Atur AMRENDER_FONT ke berkas font .ttf yang ada, misalnya /System/Library/Fonts/Supplemental/Arial Bold.ttf.".to_string(),
                _ => "Atur AMRENDER_FONT ke berkas font .ttf yang ada, atau pasang font sans seperti Noto Sans, DejaVu Sans, atau Liberation Sans.".to_string(),
            },
        ),
    }
}

fn cpu_check() -> DoctorCheck {
    let name = "CPU dan thread render";
    let threads = crate::render::render_threads();
    let env_note = match std::env::var("AMRENDER_THREADS") {
        Ok(raw) => match raw.trim().parse::<usize>() {
            Ok(value) if (1..=16).contains(&value) => {
                format!(", AMRENDER_THREADS={value}")
            }
            _ => {
                return DoctorCheck::warning(
                    name,
                    format!(
                        "AMRENDER_THREADS={raw:?} tidak valid, render memakai {threads} thread penggambar frame"
                    ),
                    "Atur AMRENDER_THREADS ke angka 1 sampai 16, atau hapus variabel itu supaya mengikuti paralelisme mesin (maksimum 8).".to_string(),
                );
            }
        },
        Err(_) => String::new(),
    };
    match std::thread::available_parallelism() {
        Ok(cores) => DoctorCheck::ok(
            name,
            format!(
                "{} core terdeteksi, render memakai {threads} thread penggambar frame{env_note}",
                cores.get()
            ),
        ),
        Err(error) => DoctorCheck::warning(
            name,
            format!(
                "jumlah core tidak terdeteksi ({error}), render memakai {threads} thread penggambar frame{env_note}"
            ),
            "Render tetap jalan, atur AMRENDER_THREADS ke angka 1 sampai 16 bila ingin menentukan jumlah thread sendiri.".to_string(),
        ),
    }
}

/// Satu permintaan ringan ke manifest CDN publik layanan am web.
/// Mengembalikan status HTTP dan waktu respons, atau pesan kegagalan
/// jaringan. Tidak melakukan resolusi preset.
fn online_manifest_check() -> Result<(u16, u128), String> {
    let started = Instant::now();
    let agent = ureq::AgentBuilder::new()
        .try_proxy_from_env(true)
        .timeout_connect(Duration::from_secs(5))
        .timeout_read(Duration::from_secs(5))
        .timeout_write(Duration::from_secs(5))
        .timeout(Duration::from_secs(10))
        .build();
    let result = agent
        .get(ONLINE_MANIFEST_URL)
        .set("User-Agent", "amrender-rs/0.1 (doctor)")
        .call();
    let elapsed_ms = started.elapsed().as_millis();
    match result {
        Ok(response) => {
            let status = response.status();
            // Baca terbatas supaya koneksi selesai rapi, isinya tidak
            // dipakai dan tidak ditafsirkan.
            let mut sink = Vec::new();
            let _ = response
                .into_reader()
                .take(64 * 1024)
                .read_to_end(&mut sink);
            Ok((status, elapsed_ms))
        }
        Err(ureq::Error::Status(code, _response)) => Ok((code, elapsed_ms)),
        Err(ureq::Error::Transport(transport)) => Err(transport.to_string()),
    }
}

/// Kegagalan online selalu peringatan: jalur XML, ZIP, dan QR tetap
/// jalan tanpa layanan am web, hanya inspect tautan share yang
/// bergantung padanya.
pub fn evaluate_online(result: Result<(u16, u128), String>) -> DoctorCheck {
    let name = "layanan am web (online)";
    let suggestion = "Periksa koneksi internet dan proxy. Inspect tautan share bergantung pada layanan am web, tetapi jalur XML, ZIP, dan QR tetap jalan, dan cache resolusi yang masih ada tetap bisa dipakai.".to_string();
    match result {
        Ok((status, elapsed_ms)) if (200..300).contains(&status) => DoctorCheck::ok(
            name,
            format!(
                "GET {ONLINE_MANIFEST_URL} menjawab HTTP {status} dalam {elapsed_ms} ms. Jalur tautan share bergantung pada layanan ini."
            ),
        ),
        Ok((status, elapsed_ms)) => DoctorCheck::warning(
            name,
            format!(
                "GET {ONLINE_MANIFEST_URL} menjawab HTTP {status} dalam {elapsed_ms} ms"
            ),
            suggestion,
        ),
        Err(message) => DoctorCheck::warning(
            name,
            format!("GET {ONLINE_MANIFEST_URL} gagal: {message}"),
            suggestion,
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "amrender-rs-doctor-test-{tag}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|duration| duration.as_nanos())
                .unwrap_or(0)
        ));
        std::fs::create_dir_all(&dir).expect("buat folder test");
        dir
    }

    fn output(stdout: &str) -> Result<ToolOutput, String> {
        Ok(ToolOutput {
            success: true,
            stdout: stdout.to_string(),
            stderr: String::new(),
        })
    }

    #[test]
    fn parses_ffmpeg_and_ffprobe_versions() {
        assert_eq!(
            parse_tool_version(
                "ffmpeg",
                "ffmpeg version 9.1 Copyright (c) 2000-2026\nbuilt with gcc"
            )
            .as_deref(),
            Some("9.1")
        );
        assert_eq!(
            parse_tool_version("ffprobe", "ffprobe version 6.1.1-3ubuntu5").as_deref(),
            Some("6.1.1-3ubuntu5")
        );
        assert_eq!(parse_tool_version("ffmpeg", "bukan keluaran versi"), None);
        assert_eq!(parse_tool_version("ffmpeg", ""), None);
    }

    #[test]
    fn encoder_detection_is_exact_not_substring() {
        let encoders = "\
Encoders:
 V..... = Video
 ------
 V....D libx264rgb           libx264 H.264 RGB
 A....D aac_at               AAC AudioToolbox
 A....D libmp3lame           MP3
";
        assert!(!encoder_available(encoders, "libx264"));
        assert!(!encoder_available(encoders, "aac"));
        let encoders = format!("{encoders} V....D libx264              libx264 H.264\n A....D aac                  AAC\n");
        assert!(encoder_available(&encoders, "libx264"));
        assert!(encoder_available(&encoders, "aac"));
        assert!(!encoder_available("", "libx264"));
    }

    #[test]
    fn missing_ffmpeg_is_critical_missing_ffprobe_is_warning() {
        let missing: Result<ToolOutput, String> = Err("No such file".to_string());
        let ffmpeg = evaluate_tool("ffmpeg", "ffmpeg", &missing, true, "pasang");
        assert_eq!(ffmpeg.status, DoctorStatus::Failed);
        let ffprobe = evaluate_tool("ffprobe", "ffprobe", &missing, false, "pasang");
        assert_eq!(ffprobe.status, DoctorStatus::Warning);
        let encoder = evaluate_encoder("encoder libx264", "libx264", &missing);
        assert_eq!(encoder.status, DoctorStatus::Failed);
    }

    #[test]
    fn exit_code_zero_with_warnings_only() {
        let report = DoctorReport {
            checks: vec![
                DoctorCheck::ok("a", "baik".to_string()),
                DoctorCheck::warning("b", "kurang".to_string(), "perbaiki".to_string()),
            ],
        };
        assert_eq!(report.exit_code(), 0);
        assert_eq!(report.count(DoctorStatus::Warning), 1);
        let report = DoctorReport {
            checks: vec![DoctorCheck::failed(
                "a",
                "rusak".to_string(),
                "perbaiki".to_string(),
            )],
        };
        assert_eq!(report.exit_code(), 1);
    }

    #[test]
    fn options_parse_and_reject_unknown() {
        let args: Vec<String> = ["--online", "--json", "--cache-dir", "folder"]
            .iter()
            .map(|arg| arg.to_string())
            .collect();
        let options = parse_doctor_options(&args).expect("opsi valid");
        assert!(options.online && options.json);
        assert_eq!(options.cache_dir, Some(PathBuf::from("folder")));
        assert!(parse_doctor_options(&["--ngawur".to_string()]).is_err());
        assert!(parse_doctor_options(&["posisi".to_string()]).is_err());
        assert!(parse_doctor_options(&["--online".to_string(), "--online".to_string()]).is_err());
        assert!(parse_doctor_options(&["--cache-dir".to_string()]).is_err());
        assert!(parse_doctor_options(&[
            "--cache-dir".to_string(),
            "a".to_string(),
            "--cache-dir".to_string(),
            "b".to_string()
        ])
        .is_err());
    }

    #[test]
    fn cache_check_existing_missing_and_file() {
        let dir = temp_dir("cache");
        let check = check_cache_dir(&dir);
        assert_eq!(check.status, DoctorStatus::Ok, "{}", check.detail);
        // Berkas uji tulis doctor tidak boleh tertinggal.
        let leftovers: Vec<_> = std::fs::read_dir(&dir)
            .expect("baca folder")
            .filter_map(Result::ok)
            .collect();
        assert!(leftovers.is_empty(), "probe doctor tertinggal");

        let missing = dir.join("belum").join("ada");
        let check = check_cache_dir(&missing);
        assert_eq!(check.status, DoctorStatus::Ok, "{}", check.detail);
        assert!(missing.is_dir());

        let file = dir.join("berkas.txt");
        std::fs::write(&file, b"isi").expect("tulis berkas");
        let check = check_cache_dir(&file);
        assert_eq!(check.status, DoctorStatus::Warning);
        assert!(file.exists(), "doctor tidak boleh menghapus berkas");

        let check = check_cache_dir(Path::new("/"));
        assert_eq!(check.status, DoctorStatus::Warning);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn temp_check_missing_dir_warns() {
        let dir = temp_dir("temp");
        assert_eq!(check_temp_dir(&dir).status, DoctorStatus::Ok);
        let missing = dir.join("tidak-ada");
        assert_eq!(check_temp_dir(&missing).status, DoctorStatus::Warning);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn json_escapes_quotes_and_backslashes() {
        let report = DoctorReport {
            checks: vec![DoctorCheck::warning(
                "uji",
                "path \"C:\\cache\\amrender\" tidak bisa ditulis".to_string(),
                "pakai folder \"lain\"".to_string(),
            )],
        };
        let text = report.to_json();
        let value: serde_json::Value =
            serde_json::from_str(&text).expect("JSON doctor harus bisa diparse");
        assert_eq!(value["ok"], true);
        assert_eq!(value["summary"]["warning"], 1);
        assert_eq!(value["checks"][0]["name"], "uji");
        assert_eq!(value["checks"][0]["status"], "warning");
        assert_eq!(
            value["checks"][0]["detail"],
            "path \"C:\\cache\\amrender\" tidak bisa ditulis"
        );
    }

    #[test]
    fn online_failure_is_warning_not_critical() {
        assert_eq!(evaluate_online(Ok((200, 42))).status, DoctorStatus::Ok);
        assert_eq!(evaluate_online(Ok((503, 42))).status, DoctorStatus::Warning);
        assert_eq!(
            evaluate_online(Err("dns gagal".to_string())).status,
            DoctorStatus::Warning
        );
    }

    #[test]
    fn font_missing_warns_with_suggestion() {
        assert_eq!(
            evaluate_font(
                Some("/usr/share/fonts/NotoSans-Bold.ttf"),
                crate::render::FontPlatform::Linux
            )
            .status,
            DoctorStatus::Ok
        );
        for (platform, example) in [
            (
                crate::render::FontPlatform::Windows,
                "C:\\Windows\\Fonts\\arialbd.ttf",
            ),
            (
                crate::render::FontPlatform::MacOs,
                "/System/Library/Fonts/Supplemental/Arial Bold.ttf",
            ),
            (crate::render::FontPlatform::Linux, "Noto Sans"),
        ] {
            let missing = evaluate_font(None, platform);
            assert_eq!(missing.status, DoctorStatus::Warning);
            let suggestion = missing.suggestion.as_deref().unwrap_or("");
            assert!(suggestion.contains("AMRENDER_FONT"), "{suggestion}");
            assert!(suggestion.contains(example), "{suggestion}");
        }
    }
}

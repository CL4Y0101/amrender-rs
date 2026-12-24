//! Cache resolusi tautan share dan cache byte aset paket.
//!
//! Jalur tautan share bergantung pada layanan publik am web yang punya
//! rate limit umum 60 permintaan per menit per endpoint. Cache ini
//! menyimpan hasil resolusi (XML proyek, metadata paket, daftar project,
//! dan daftar aset) supaya inspect dan prepare berikutnya untuk tautan
//! dan selector project yang sama tidak memukul layanan lagi. Cache
//! mengurangi panggilan, bukan menghapus ketergantungan: resolusi segar
//! tetap butuh layanan itu, dan masa berlaku packageId serta URL media
//! tidak terdokumentasi, jadi TTL dibuat konservatif 24 jam mengikuti
//! cache media yang terdokumentasi sehari.
//!
//! Isi folder cache memuat XML preset dan URL aset, jadi foldernya
//! jangan dibagikan sembarangan.

use crate::fetch::{FetchError, FetchedPreset, PackageAsset, PackageMeta, ProjectChoice};
use crate::parser::parse_preset_xml;
use serde_json::{json, Value};
use std::collections::HashSet;
use std::path::{Component, Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

/// Umur maksimum entri cache resolusi sebelum diambil ulang: 24 jam.
pub const CACHE_TTL_SECONDS: u64 = 24 * 60 * 60;

/// Batas ukuran berkas cache resolusi yang mau dibaca. Entri lebih besar
/// dianggap rusak dan diabaikan, bukan dimuat ke memori tanpa batas.
const MAX_CACHE_ENTRY_BYTES: u64 = 64 * 1024 * 1024;

/// Batas byte aset yang disimpan atau dibaca dari cache aset, sama
/// dengan batas per aset pada prepare.
const MAX_ASSET_CACHE_BYTES: u64 = 64 * 1024 * 1024;

/// Pilihan cache untuk satu pemuatan preset.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CacheOptions {
    /// Folder cache eksplisit dari `--cache-dir`. Bila kosong, folder
    /// ditentukan dari variabel lingkungan atau folder cache pengguna.
    pub dir: Option<PathBuf>,
    /// `false` berarti `--no-cache`: tidak membaca dan tidak menulis.
    pub enabled: bool,
    /// `true` berarti `--refresh`: paksa ambil ulang dari layanan lalu
    /// perbarui cache. Cache lama tetap jadi cadangan bila pengambilan
    /// ulang gagal karena gangguan sementara.
    pub refresh: bool,
}

impl Default for CacheOptions {
    fn default() -> Self {
        Self {
            dir: None,
            enabled: true,
            refresh: false,
        }
    }
}

impl CacheOptions {
    pub fn disabled() -> Self {
        Self {
            enabled: false,
            ..Self::default()
        }
    }

    /// Folder cache yang dipakai: pilihan eksplisit, lalu variabel
    /// lingkungan `AMRENDER_CACHE_DIR`, lalu folder cache pengguna per
    /// platform, terakhir folder sementara sistem sebagai fallback.
    pub fn resolve_dir(&self) -> PathBuf {
        if let Some(dir) = &self.dir {
            return dir.clone();
        }
        default_cache_dir()
    }
}

/// Dari mana hasil resolusi tautan share berasal, untuk dilaporkan ke
/// pengguna apa adanya.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ResolutionSource {
    /// Baru diambil dari layanan am web pada pemuatan ini.
    Fresh { cache_note: Option<String> },
    /// Dibaca dari cache yang masih dalam TTL.
    Cache { age_seconds: u64 },
    /// Cache lewat TTL (atau refresh diminta) dan pengambilan ulang
    /// gagal karena gangguan sementara, jadi data lama dipakai dengan
    /// peringatan.
    StaleCache { age_seconds: u64, reason: String },
}

impl ResolutionSource {
    pub fn describe(&self) -> String {
        match self {
            Self::Fresh { cache_note } => match cache_note {
                Some(note) => {
                    format!("segar dari layanan am web (cache tidak diperbarui: {note})")
                }
                None => "segar dari layanan am web".to_string(),
            },
            Self::Cache { age_seconds } => {
                format!("dari cache (umur {})", describe_age(*age_seconds))
            }
            Self::StaleCache {
                age_seconds,
                reason,
            } => format!(
                "PERINGATAN cache basi (umur {}) dipakai karena pengambilan ulang gagal: {reason}",
                describe_age(*age_seconds)
            ),
        }
    }
}

pub fn describe_age(age_seconds: u64) -> String {
    if age_seconds < 60 {
        format!("{age_seconds} detik")
    } else if age_seconds < 3600 {
        format!("{} menit", age_seconds / 60)
    } else if age_seconds < 86_400 {
        format!(
            "{} jam {} menit",
            age_seconds / 3600,
            (age_seconds % 3600) / 60
        )
    } else {
        format!(
            "{} hari {} jam",
            age_seconds / 86_400,
            (age_seconds % 86_400) / 3600
        )
    }
}

/// Folder cache bawaan tanpa pilihan eksplisit.
pub fn default_cache_dir() -> PathBuf {
    default_cache_dir_for(std::env::consts::OS, |name| std::env::var(name).ok())
}

/// Logika folder cache bawaan yang bisa diuji tanpa menyentuh
/// lingkungan proses: `AMRENDER_CACHE_DIR` menang, lalu folder cache
/// pengguna per platform, terakhir folder sementara sistem.
fn default_cache_dir_for(os: &str, get: impl Fn(&str) -> Option<String>) -> PathBuf {
    let present = |name: &str| get(name).filter(|value| !value.trim().is_empty());
    if let Some(dir) = present("AMRENDER_CACHE_DIR") {
        return PathBuf::from(dir);
    }
    match os {
        "windows" => {
            if let Some(local) = present("LOCALAPPDATA") {
                return PathBuf::from(local).join("amrender-rs").join("cache");
            }
            if let Some(profile) = present("USERPROFILE") {
                return PathBuf::from(profile)
                    .join("AppData")
                    .join("Local")
                    .join("amrender-rs")
                    .join("cache");
            }
        }
        "macos" => {
            if let Some(home) = present("HOME") {
                return PathBuf::from(home)
                    .join("Library")
                    .join("Caches")
                    .join("amrender-rs");
            }
        }
        _ => {
            if let Some(xdg) = present("XDG_CACHE_HOME") {
                return PathBuf::from(xdg).join("amrender-rs");
            }
            if let Some(home) = present("HOME") {
                return PathBuf::from(home).join(".cache").join("amrender-rs");
            }
        }
    }
    std::env::temp_dir().join("amrender-rs-cache")
}

/// Normalisasi ringan URL untuk kunci cache: skema dan host huruf kecil,
/// port 443 bawaan dibuang, fragment dibuang, garis miring akhir path
/// dibuang, dan parameter query diurutkan. Path dan nilai query tidak
/// diubah hurufnya karena bisa peka huruf.
pub fn normalize_share_url(url: &str) -> String {
    let trimmed = url.trim();
    let without_fragment = trimmed.split('#').next().unwrap_or(trimmed);
    let (scheme, rest) = match without_fragment.split_once("://") {
        Some((scheme, rest)) => (scheme.to_lowercase(), rest),
        None => return without_fragment.to_string(),
    };
    let (host, tail) = match rest.find(['/', '?']) {
        Some(index) => (&rest[..index], &rest[index..]),
        None => (rest, ""),
    };
    let host = host.to_lowercase();
    let host = host.strip_suffix(":443").unwrap_or(&host).to_string();
    let (path, query) = match tail.split_once('?') {
        Some((path, query)) => (path, Some(query)),
        None => (tail, None),
    };
    let path = if path.len() > 1 {
        path.trim_end_matches('/')
    } else {
        path
    };
    let mut normalized = format!("{scheme}://{host}{path}");
    if let Some(query) = query {
        let mut pairs: Vec<&str> = query.split('&').filter(|pair| !pair.is_empty()).collect();
        pairs.sort_unstable();
        if !pairs.is_empty() {
            normalized.push('?');
            normalized.push_str(&pairs.join("&"));
        }
    }
    normalized
}

/// Normalisasi selector project untuk kunci cache: spasi tepi dibuang,
/// selector kosong sama dengan tanpa selector. Bentuk lain, misalnya
/// nama dengan dan tanpa `.xml`, sengaja dianggap kunci berbeda karena
/// diteruskan apa adanya ke layanan.
pub fn normalize_selector(selector: Option<&str>) -> Option<String> {
    selector
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string)
}

/// Hash 128 bit sederhana dari dua varian FNV-1a untuk nama berkas
/// cache. Tabrakan hash tidak berbahaya karena isi berkas menyimpan URL
/// dan selector aslinya dan keduanya diverifikasi saat membaca.
fn hash128(text: &str) -> String {
    let mut first: u64 = 0xcbf2_9ce4_8422_2325;
    let mut second: u64 = 0x8422_2325_cbf2_9ce4;
    for byte in text.bytes() {
        first ^= u64::from(byte);
        first = first.wrapping_mul(0x0000_0100_0000_01b3);
        second = second.wrapping_mul(0x0000_0100_0000_01b3);
        second ^= u64::from(byte);
    }
    format!("{first:016x}{second:016x}")
}

/// Path berkas cache resolusi untuk URL dan selector tertentu.
pub fn cache_entry_path(dir: &Path, url: &str, selector: Option<&str>) -> PathBuf {
    let normalized_url = normalize_share_url(url);
    let normalized_selector = normalize_selector(selector);
    let key = format!(
        "{normalized_url}\n{}",
        normalized_selector.as_deref().unwrap_or("")
    );
    dir.join(format!("link-{}.json", hash128(&key)))
}

fn now_unix() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs())
        .unwrap_or(0)
}

fn is_fresh(stored_at_unix: u64, now_unix: u64) -> bool {
    now_unix.saturating_sub(stored_at_unix) < CACHE_TTL_SECONDS
}

/// Entri cache resolusi yang sudah terverifikasi kuncinya dan XML-nya
/// bisa diparse.
struct CachedResolution {
    stored_at_unix: u64,
    fetched: FetchedPreset,
}

impl CachedResolution {
    fn age_seconds(&self, now_unix: u64) -> u64 {
        now_unix.saturating_sub(self.stored_at_unix)
    }

    fn into_fetched(mut self, source: ResolutionSource) -> FetchedPreset {
        self.fetched.resolution = Some(source);
        self.fetched
    }
}

/// Baca entri cache. Berkas hilang, terlalu besar, rusak, kuncinya
/// tidak cocok, atau XML-nya tidak bisa diparse semuanya menghasilkan
/// `None` supaya pemanggil mengambil ulang dari layanan.
fn read_entry(dir: &Path, url: &str, selector: Option<&str>) -> Option<CachedResolution> {
    let path = cache_entry_path(dir, url, selector);
    let metadata = std::fs::metadata(&path).ok()?;
    if metadata.len() > MAX_CACHE_ENTRY_BYTES {
        return None;
    }
    let text = std::fs::read_to_string(&path).ok()?;
    let value: Value = serde_json::from_str(&text).ok()?;
    if value.get("version").and_then(Value::as_u64) != Some(1) {
        return None;
    }
    // Verifikasi kunci: isi berkas harus menyebut URL ternormalisasi dan
    // selector yang sama persis dengan yang diminta.
    let stored_url = value.get("normalized_url").and_then(Value::as_str)?;
    if stored_url != normalize_share_url(url) {
        return None;
    }
    let stored_selector = match value.get("selector") {
        Some(Value::Null) | None => None,
        Some(Value::String(text)) => Some(text.clone()),
        Some(_) => return None,
    };
    if stored_selector != normalize_selector(selector) {
        return None;
    }
    let stored_at_unix = value.get("stored_at_unix").and_then(Value::as_u64)?;
    let xml = value.get("xml").and_then(Value::as_str)?.to_string();
    let preset = parse_preset_xml(&xml).ok()?;
    let text_field = |key: &str| {
        value
            .get(key)
            .and_then(Value::as_str)
            .filter(|text| !text.is_empty())
            .map(str::to_string)
    };
    let assets = value
        .get("assets")
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(|item| {
                    Some(PackageAsset {
                        name: item.get("name")?.as_str()?.to_string(),
                        size_bytes: item.get("size_bytes").and_then(Value::as_u64).unwrap_or(0),
                        mime_type: item
                            .get("mime_type")
                            .and_then(Value::as_str)
                            .map(str::to_string),
                        url: item.get("url").and_then(Value::as_str).map(str::to_string),
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    let projects = value
        .get("projects")
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(|item| {
                    Some(ProjectChoice {
                        name: item.get("name")?.as_str()?.to_string(),
                        title: item
                            .get("title")
                            .and_then(Value::as_str)
                            .map(str::to_string),
                        characters: item.get("characters").and_then(Value::as_u64),
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    let meta = value.get("meta").and_then(|meta| {
        if meta.is_null() {
            return None;
        }
        let field = |key: &str| {
            meta.get(key)
                .and_then(Value::as_str)
                .filter(|text| !text.is_empty())
                .map(str::to_string)
        };
        let meta = PackageMeta {
            title: field("title"),
            description: field("description"),
            thumb: field("thumb"),
        };
        if meta.title.is_none() && meta.description.is_none() && meta.thumb.is_none() {
            None
        } else {
            Some(meta)
        }
    });
    Some(CachedResolution {
        stored_at_unix,
        fetched: FetchedPreset {
            preset,
            source_url: text_field("source_url").unwrap_or_else(|| url.to_string()),
            final_url: text_field("final_url").unwrap_or_else(|| url.to_string()),
            assets,
            xml: Some(xml),
            package_id: text_field("package_id"),
            xml_name: text_field("xml_name"),
            projects,
            meta,
            resolution: None,
        },
    })
}

/// Simpan hasil resolusi segar ke cache secara atomik: tulis berkas
/// sementara di folder yang sama, lalu rename menimpa entri lama.
/// Error tidak pernah sampai ke sini karena hanya hasil sukses yang
/// disimpan pemanggil.
fn write_entry(
    dir: &Path,
    url: &str,
    selector: Option<&str>,
    fetched: &FetchedPreset,
    stored_at_unix: u64,
) -> Result<(), String> {
    let xml = fetched
        .xml
        .as_deref()
        .ok_or("hasil resolusi tanpa XML tidak di-cache")?;
    let value = json!({
        "version": 1,
        "normalized_url": normalize_share_url(url),
        "selector": normalize_selector(selector),
        "source_url": fetched.source_url,
        "final_url": fetched.final_url,
        "stored_at_unix": stored_at_unix,
        "xml": xml,
        "package_id": fetched.package_id,
        "xml_name": fetched.xml_name,
        "projects": fetched.projects.iter().map(|project| json!({
            "name": project.name,
            "title": project.title,
            "characters": project.characters,
        })).collect::<Vec<_>>(),
        "meta": fetched.meta.as_ref().map(|meta| json!({
            "title": meta.title,
            "description": meta.description,
            "thumb": meta.thumb,
        })),
        "assets": fetched.assets.iter().map(|asset| json!({
            "name": asset.name,
            "size_bytes": asset.size_bytes,
            "mime_type": asset.mime_type,
            "url": asset.url,
        })).collect::<Vec<_>>(),
    });
    let text = serde_json::to_string(&value).map_err(|error| error.to_string())?;
    if text.len() as u64 > MAX_CACHE_ENTRY_BYTES {
        return Err(format!(
            "entri cache {} byte melebihi batas {} MB",
            text.len(),
            MAX_CACHE_ENTRY_BYTES / (1024 * 1024)
        ));
    }
    std::fs::create_dir_all(dir)
        .map_err(|error| format!("folder cache tidak bisa dibuat: {error}"))?;
    let path = cache_entry_path(dir, url, selector);
    write_bytes_atomic(&path, text.as_bytes())
}

/// Tulis berkas secara atomik lewat berkas sementara di folder yang
/// sama lalu rename, supaya pembaca tidak pernah melihat isi separuh.
pub(crate) fn write_bytes_atomic(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let parent = path.parent().ok_or("path cache tanpa folder induk")?;
    std::fs::create_dir_all(parent)
        .map_err(|error| format!("folder cache tidak bisa dibuat: {error}"))?;
    let file_name = path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| "cache".to_string());
    let temp = parent.join(format!(
        ".{file_name}.tmp-{}-{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|duration| duration.as_nanos())
            .unwrap_or(0)
    ));
    std::fs::write(&temp, bytes)
        .map_err(|error| format!("berkas cache sementara tidak bisa ditulis: {error}"))?;
    match std::fs::rename(&temp, path) {
        Ok(()) => Ok(()),
        Err(first_error) => {
            // Sebagian platform menolak rename menimpa berkas lama.
            let _ = std::fs::remove_file(path);
            std::fs::rename(&temp, path).map_err(|error| {
                let _ = std::fs::remove_file(&temp);
                format!("berkas cache tidak bisa dipindah: {first_error}; {error}")
            })
        }
    }
}

/// Apakah error pengambilan ulang boleh ditutupi cache basi. Hanya
/// gangguan sementara: jaringan, rate limit 429, dan 502 sampai 504.
/// Error input 400 dan 404 harus tetap kelihatan, tidak ditutupi.
pub fn should_use_stale(error: &FetchError) -> bool {
    match error {
        FetchError::Http { .. } | FetchError::ServiceNetwork(_) => true,
        FetchError::ServiceStatus { status, .. } | FetchError::HttpStatus { status, .. } => {
            *status == 429 || (502..=504).contains(status)
        }
        _ => false,
    }
}

/// Jalankan resolusi tautan share dengan cache. `fetch` hanya dipanggil
/// bila cache tidak ada, sudah lewat TTL, atau `--refresh` diminta.
/// Hasil yang bukan resolusi tautan share (misalnya tautan pendek yang
/// ternyata menuju berkas langsung) tidak disimpan ke cache.
pub fn resolve_with_cache<F>(
    options: &CacheOptions,
    url: &str,
    selector: Option<&str>,
    fetch: F,
) -> Result<FetchedPreset, FetchError>
where
    F: FnOnce() -> Result<FetchedPreset, FetchError>,
{
    resolve_with_cache_at(options, url, selector, now_unix(), fetch)
}

fn resolve_with_cache_at<F>(
    options: &CacheOptions,
    url: &str,
    selector: Option<&str>,
    now_unix: u64,
    fetch: F,
) -> Result<FetchedPreset, FetchError>
where
    F: FnOnce() -> Result<FetchedPreset, FetchError>,
{
    if !options.enabled {
        return fetch();
    }
    let dir = options.resolve_dir();
    let cached = read_entry(&dir, url, selector);
    if !options.refresh {
        if let Some(entry) = &cached {
            if is_fresh(entry.stored_at_unix, now_unix) {
                let age_seconds = entry.age_seconds(now_unix);
                return Ok(cached
                    .expect("entri cache ada")
                    .into_fetched(ResolutionSource::Cache { age_seconds }));
            }
        }
    }
    match fetch() {
        Ok(mut fetched) => {
            let is_share_resolution =
                matches!(fetched.resolution, Some(ResolutionSource::Fresh { .. }));
            if is_share_resolution {
                let note = write_entry(&dir, url, selector, &fetched, now_unix).err();
                fetched.resolution = Some(ResolutionSource::Fresh { cache_note: note });
            }
            Ok(fetched)
        }
        Err(error) => match cached {
            Some(entry) if should_use_stale(&error) => {
                let age_seconds = entry.age_seconds(now_unix);
                Ok(entry.into_fetched(ResolutionSource::StaleCache {
                    age_seconds,
                    reason: error.to_string(),
                }))
            }
            _ => Err(error),
        },
    }
}

/// Path berkas cache byte aset untuk satu aset paket. Kuncinya ID
/// paket, nama aset, dan ukurannya, jadi aset sama dari paket sama
/// tidak diunduh ulang, sedangkan paket lain tidak tertukar.
pub fn asset_cache_path(dir: &Path, package_id: &str, name: &str, size_bytes: u64) -> PathBuf {
    let key = format!("{package_id}\n{name}\n{size_bytes}");
    let safe = crate::workspace::safe_filename(name);
    dir.join("assets").join(format!("{}-{safe}", hash128(&key)))
}

/// Baca byte aset dari cache bila berkasnya ada dan ukurannya persis
/// sama dengan ukuran aset yang dilaporkan layanan.
pub fn read_asset_cache(
    dir: &Path,
    package_id: &str,
    name: &str,
    size_bytes: u64,
) -> Option<Vec<u8>> {
    if size_bytes == 0 || size_bytes > MAX_ASSET_CACHE_BYTES {
        return None;
    }
    let path = asset_cache_path(dir, package_id, name, size_bytes);
    let metadata = std::fs::metadata(&path).ok()?;
    if metadata.len() != size_bytes {
        return None;
    }
    let bytes = std::fs::read(&path).ok()?;
    if bytes.len() as u64 == size_bytes {
        Some(bytes)
    } else {
        None
    }
}

/// Simpan byte aset ke cache secara atomik. Hanya aset yang ukuran
/// unduhannya persis sama dengan laporan layanan yang disimpan.
pub fn write_asset_cache(
    dir: &Path,
    package_id: &str,
    name: &str,
    size_bytes: u64,
    bytes: &[u8],
) -> Result<(), String> {
    if size_bytes == 0 || bytes.len() as u64 != size_bytes {
        return Err("ukuran aset tidak cocok dengan laporan layanan".to_string());
    }
    if size_bytes > MAX_ASSET_CACHE_BYTES {
        return Err("aset melebihi batas cache aset".to_string());
    }
    write_bytes_atomic(&asset_cache_path(dir, package_id, name, size_bytes), bytes)
}

/// Ambang umur bawaan `cache prune`: 7 hari. TTL segar memang 24 jam,
/// tetapi entri yang lebih tua masih berguna sebagai fallback basi
/// saat layanan am web kena rate limit atau gangguan, jadi jangan
/// dibuang terlalu cepat.
pub const DEFAULT_PRUNE_OLDER_THAN_DAYS: f64 = 7.0;

/// Berkas sementara penulisan atomik yang lebih muda dari ini tidak
/// pernah dihapus prune, karena bisa jadi penulisan sedang berjalan.
const TEMP_MIN_AGE_SECONDS: u64 = 60 * 60;

/// Jenis berkas milik cache kita sendiri.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CacheFileKind {
    Resolution,
    Asset,
    Temp,
}

/// Satu berkas cache milik kita hasil pemindaian folder.
#[derive(Debug, Clone)]
struct CacheFile {
    path: PathBuf,
    kind: CacheFileKind,
    size_bytes: u64,
    /// Waktu acuan umur: `stored_at_unix` di dalam entri resolusi bila
    /// terbaca, selain itu mtime berkas.
    timestamp_unix: u64,
}

impl CacheFile {
    fn age_seconds(&self, now_unix: u64) -> u64 {
        now_unix.saturating_sub(self.timestamp_unix)
    }
}

/// Ringkasan isi folder cache untuk `cache stats`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CacheStats {
    pub dir: PathBuf,
    pub exists: bool,
    pub resolution_entries: usize,
    pub resolution_bytes: u64,
    pub asset_files: usize,
    pub asset_bytes: u64,
    pub temp_files: usize,
    pub temp_bytes: u64,
    /// Berkas atau folder yang bukan milik kita. Tidak pernah disentuh
    /// prune, hanya dilaporkan.
    pub foreign_files: usize,
    pub foreign_bytes: u64,
    pub oldest_unix: Option<u64>,
    pub newest_unix: Option<u64>,
}

impl CacheStats {
    /// Total ukuran berkas milik kita, berkas asing tidak dihitung.
    pub fn total_bytes(&self) -> u64 {
        self.resolution_bytes + self.asset_bytes + self.temp_bytes
    }

    pub fn total_files(&self) -> usize {
        self.resolution_entries + self.asset_files + self.temp_files
    }
}

/// Pilihan `cache prune` dari CLI.
#[derive(Debug, Clone, PartialEq)]
pub struct PruneOptions {
    pub older_than_days: Option<f64>,
    pub max_size_mb: Option<f64>,
    pub all: bool,
    pub dry_run: bool,
}

impl Default for PruneOptions {
    fn default() -> Self {
        Self {
            older_than_days: None,
            max_size_mb: None,
            all: false,
            dry_run: false,
        }
    }
}

impl PruneOptions {
    pub fn validate(&self) -> Result<(), String> {
        if self.all && self.older_than_days.is_some() {
            return Err("opsi --all tidak bisa dipakai bersama --older-than-days".to_string());
        }
        if self.all && self.max_size_mb.is_some() {
            return Err("opsi --all tidak bisa dipakai bersama --max-size-mb".to_string());
        }
        if let Some(days) = self.older_than_days {
            if !days.is_finite() || days <= 0.0 {
                return Err(format!(
                    "nilai --older-than-days harus angka positif: {days}"
                ));
            }
        }
        if let Some(mb) = self.max_size_mb {
            if !mb.is_finite() || mb <= 0.0 {
                return Err(format!("nilai --max-size-mb harus angka positif: {mb}"));
            }
        }
        Ok(())
    }

    /// Ambang umur efektif dalam detik. Bila hanya --max-size-mb yang
    /// diberikan, ambang umur tidak diterapkan.
    fn older_than_seconds(&self) -> Option<u64> {
        match self.older_than_days {
            Some(days) => Some((days * 86_400.0) as u64),
            None if self.max_size_mb.is_none() && !self.all => {
                Some((DEFAULT_PRUNE_OLDER_THAN_DAYS * 86_400.0) as u64)
            }
            None => None,
        }
    }

    fn max_size_bytes(&self) -> Option<u64> {
        self.max_size_mb.map(|mb| (mb * 1024.0 * 1024.0) as u64)
    }

    /// Penjelasan kriteria prune untuk dicetak ke pengguna.
    pub fn describe(&self) -> String {
        if self.all {
            return "semua entri cache".to_string();
        }
        let mut parts = Vec::new();
        if let Some(seconds) = self.older_than_seconds() {
            parts.push(format!(
                "entri lebih tua dari {} hari",
                seconds as f64 / 86_400.0
            ));
        }
        if let Some(bytes) = self.max_size_bytes() {
            parts.push(format!(
                "buang tertua lebih dulu sampai total di bawah {}",
                format_bytes(bytes)
            ));
        }
        parts.join(", lalu ")
    }
}

/// Parse argumen `cache prune` selain `--cache-dir`, yang ditangani
/// pemanggil. Opsi tidak dikenal, duplikat, tanpa nilai, bertentangan,
/// atau bernilai tidak valid semuanya error jelas.
pub fn parse_prune_options(args: &[String]) -> Result<PruneOptions, String> {
    let mut options = PruneOptions::default();
    let mut index = 0;
    while index < args.len() {
        let arg = args[index].as_str();
        match arg {
            "--all" => {
                if options.all {
                    return Err("opsi --all diberikan lebih dari sekali".to_string());
                }
                options.all = true;
            }
            "--dry-run" => {
                if options.dry_run {
                    return Err("opsi --dry-run diberikan lebih dari sekali".to_string());
                }
                options.dry_run = true;
            }
            "--older-than-days" | "--max-size-mb" => {
                let value = args
                    .get(index + 1)
                    .filter(|value| !value.starts_with("--"))
                    .ok_or_else(|| format!("opsi {arg} butuh nilai angka"))?;
                let number: f64 = value
                    .parse()
                    .map_err(|_| format!("nilai {arg} harus berupa angka: {value}"))?;
                let slot = if arg == "--older-than-days" {
                    &mut options.older_than_days
                } else {
                    &mut options.max_size_mb
                };
                if slot.is_some() {
                    return Err(format!("opsi {arg} diberikan lebih dari sekali"));
                }
                *slot = Some(number);
                index += 1;
            }
            other => {
                return Err(format!(
                    "opsi cache prune tidak dikenal: {other}. Jalankan dengan --help."
                ));
            }
        }
        index += 1;
    }
    options.validate()?;
    Ok(options)
}

/// Laporan hasil `cache prune`. Pada dry-run, angka yang dihapus adalah
/// rencana dan `size_after_bytes` sama dengan sebelum, sedangkan
/// `estimated_size_after_bytes` adalah perkiraan sesudahnya.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PruneReport {
    pub dir: PathBuf,
    pub dry_run: bool,
    pub deleted_resolution: usize,
    pub deleted_assets: usize,
    pub deleted_temp: usize,
    pub bytes_freed: u64,
    pub skipped_foreign: usize,
    pub skipped: Vec<String>,
    pub size_before_bytes: u64,
    pub size_after_bytes: u64,
    pub estimated_size_after_bytes: u64,
}

impl PruneReport {
    pub fn deleted_total(&self) -> usize {
        self.deleted_resolution + self.deleted_assets + self.deleted_temp
    }
}

/// Format ukuran byte yang enak dibaca, selalu disertai angka byte
/// persisnya oleh pemanggil bila perlu.
pub fn format_bytes(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1024.0 && unit < UNITS.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    if unit == 0 {
        format!("{bytes} B")
    } else {
        format!("{value:.1} {}", UNITS[unit])
    }
}

fn is_hex32(text: &str) -> bool {
    text.len() == 32
        && text
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}

/// Nama berkas entri resolusi: `link-<hash 32 hex>.json`.
fn is_resolution_name(name: &str) -> bool {
    name.strip_prefix("link-")
        .and_then(|rest| rest.strip_suffix(".json"))
        .is_some_and(is_hex32)
}

/// Nama berkas cache aset: `<hash 32 hex>-<nama aman>`, nama aman hasil
/// `workspace::safe_filename` hanya berisi alfanumerik, titik, strip,
/// dan garis bawah.
fn is_asset_name(name: &str) -> bool {
    if name.len() <= 33 || !is_hex32(&name[..32]) || !name[32..].starts_with('-') {
        return false;
    }
    let rest = &name[33..];
    !rest.is_empty()
        && rest != "."
        && rest != ".."
        && rest
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'-' | b'_'))
}

/// Nama berkas sementara penulisan atomik kita:
/// `.<nama berkas cache>.tmp-<pid>-<nanos>`.
fn is_temp_name(name: &str, in_assets: bool) -> bool {
    let Some(rest) = name.strip_prefix('.') else {
        return false;
    };
    let Some((base, suffix)) = rest.rsplit_once(".tmp-") else {
        return false;
    };
    let mut parts = suffix.split('-');
    let digits = |part: Option<&str>| {
        part.is_some_and(|text| !text.is_empty() && text.bytes().all(|b| b.is_ascii_digit()))
    };
    if !digits(parts.next()) || !digits(parts.next()) || parts.next().is_some() {
        return false;
    }
    if in_assets {
        is_asset_name(base)
    } else {
        is_resolution_name(base)
    }
}

fn normalize_absolute(path: &Path) -> PathBuf {
    let absolute = if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir()
            .unwrap_or_else(|_| PathBuf::from("."))
            .join(path)
    };
    let mut normalized = PathBuf::new();
    for component in absolute.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                normalized.pop();
            }
            other => normalized.push(other.as_os_str()),
        }
    }
    normalized
}

/// Periksa folder cache aman untuk dipindai dan dibersihkan, lalu
/// kembalikan bentuk absolut ternormalisasinya. Root filesystem,
/// folder home persis, induk folder home, dan folder sistem yang jelas
/// ditolak. Folder cache yang berupa symlink juga ditolak supaya
/// penghapusan tidak pernah mengikuti symlink ke tempat lain.
pub fn validate_cache_dir(dir: &Path) -> Result<PathBuf, String> {
    let home = std::env::var("HOME")
        .ok()
        .filter(|value| !value.trim().is_empty())
        .or_else(|| {
            std::env::var("USERPROFILE")
                .ok()
                .filter(|value| !value.trim().is_empty())
        })
        .map(PathBuf::from);
    validate_cache_dir_with_home(dir, home.as_deref())
}

fn validate_cache_dir_with_home(dir: &Path, home: Option<&Path>) -> Result<PathBuf, String> {
    if let Ok(metadata) = std::fs::symlink_metadata(dir) {
        if metadata.file_type().is_symlink() {
            return Err(format!(
                "folder cache {} adalah symlink, ditolak demi keamanan",
                dir.display()
            ));
        }
        if !metadata.is_dir() {
            return Err(format!("folder cache {} bukan folder", dir.display()));
        }
    }
    let normalized = normalize_absolute(dir);
    if normalized.parent().is_none() {
        return Err(format!(
            "folder cache {} adalah root filesystem, ditolak demi keamanan",
            normalized.display()
        ));
    }
    if let Some(home) = home {
        let home = normalize_absolute(home);
        if normalized == home {
            return Err(format!(
                "folder cache {} adalah folder home persis, ditolak demi keamanan. \
                 Pakai subfolder cache, misalnya {}",
                normalized.display(),
                home.join(".cache").join("amrender-rs").display()
            ));
        }
        if home.parent() == Some(normalized.as_path()) {
            return Err(format!(
                "folder cache {} terlalu luas, ditolak demi keamanan",
                normalized.display()
            ));
        }
    }
    const SYSTEM_DIRS: [&str; 8] = [
        "/usr", "/etc", "/var", "/bin", "/sbin", "/opt", "/System", "/Windows",
    ];
    if SYSTEM_DIRS
        .iter()
        .any(|system| normalized == Path::new(system))
    {
        return Err(format!(
            "folder cache {} adalah folder sistem, ditolak demi keamanan",
            normalized.display()
        ));
    }
    Ok(normalized)
}

struct CacheScan {
    stats: CacheStats,
    files: Vec<CacheFile>,
}

fn mtime_unix(metadata: &std::fs::Metadata) -> u64 {
    metadata
        .modified()
        .ok()
        .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
        .map(|duration| duration.as_secs())
        .unwrap_or(0)
}

/// Waktu simpan dari isi entri resolusi bila terbaca. Berkas rusak atau
/// terlalu besar jatuh kembali ke mtime, tetap dihitung entri kita
/// karena nama berkasnya cocok pola.
fn resolution_timestamp(path: &Path, size_bytes: u64, fallback: u64) -> u64 {
    if size_bytes > MAX_CACHE_ENTRY_BYTES {
        return fallback;
    }
    let Ok(text) = std::fs::read_to_string(path) else {
        return fallback;
    };
    let Ok(value) = serde_json::from_str::<Value>(&text) else {
        return fallback;
    };
    value
        .get("stored_at_unix")
        .and_then(Value::as_u64)
        .unwrap_or(fallback)
}

/// Pindai folder cache tanpa mengikuti symlink. Hanya berkas reguler
/// yang namanya cocok pola kita di lokasi yang kita kenal yang masuk
/// daftar berkas kita, sisanya dihitung berkas asing.
fn scan_cache(dir: &Path) -> Result<CacheScan, String> {
    let dir = validate_cache_dir(dir)?;
    let mut stats = CacheStats {
        dir: dir.clone(),
        exists: dir.is_dir(),
        resolution_entries: 0,
        resolution_bytes: 0,
        asset_files: 0,
        asset_bytes: 0,
        temp_files: 0,
        temp_bytes: 0,
        foreign_files: 0,
        foreign_bytes: 0,
        oldest_unix: None,
        newest_unix: None,
    };
    let mut files: Vec<CacheFile> = Vec::new();
    if !stats.exists {
        return Ok(CacheScan { stats, files });
    }

    let mut scan_folder = |folder: &Path, in_assets: bool, stats: &mut CacheStats| {
        let Ok(entries) = std::fs::read_dir(folder) else {
            return;
        };
        let mut entries: Vec<_> = entries.filter_map(Result::ok).collect();
        entries.sort_by_key(|entry| entry.file_name());
        for entry in entries {
            let name = entry.file_name().to_string_lossy().into_owned();
            if !in_assets && name == "assets" {
                // Subfolder aset ditangani pemanggil, bukan di sini.
                continue;
            }
            let path = entry.path();
            let Ok(metadata) = std::fs::symlink_metadata(&path) else {
                stats.foreign_files += 1;
                continue;
            };
            let kind = if metadata.is_file() {
                if in_assets && is_asset_name(&name) {
                    Some(CacheFileKind::Asset)
                } else if !in_assets && is_resolution_name(&name) {
                    Some(CacheFileKind::Resolution)
                } else if is_temp_name(&name, in_assets) {
                    Some(CacheFileKind::Temp)
                } else {
                    None
                }
            } else {
                None
            };
            match kind {
                Some(kind) => {
                    let size_bytes = metadata.len();
                    let timestamp_unix = if kind == CacheFileKind::Resolution {
                        resolution_timestamp(&path, size_bytes, mtime_unix(&metadata))
                    } else {
                        mtime_unix(&metadata)
                    };
                    files.push(CacheFile {
                        path,
                        kind,
                        size_bytes,
                        timestamp_unix,
                    });
                }
                None => {
                    stats.foreign_files += 1;
                    if metadata.is_file() {
                        stats.foreign_bytes += metadata.len();
                    }
                }
            }
        }
    };

    scan_folder(&dir, false, &mut stats);
    let assets_dir = dir.join("assets");
    match std::fs::symlink_metadata(&assets_dir) {
        Ok(metadata) if metadata.is_dir() && !metadata.file_type().is_symlink() => {
            scan_folder(&assets_dir, true, &mut stats);
        }
        Ok(metadata) => {
            // `assets` berupa berkas atau symlink bukan milik kita,
            // tidak diikuti dan tidak disentuh.
            stats.foreign_files += 1;
            if metadata.is_file() {
                stats.foreign_bytes += metadata.len();
            }
        }
        Err(_) => {}
    }

    for file in &files {
        match file.kind {
            CacheFileKind::Resolution => {
                stats.resolution_entries += 1;
                stats.resolution_bytes += file.size_bytes;
            }
            CacheFileKind::Asset => {
                stats.asset_files += 1;
                stats.asset_bytes += file.size_bytes;
            }
            CacheFileKind::Temp => {
                stats.temp_files += 1;
                stats.temp_bytes += file.size_bytes;
            }
        }
        stats.oldest_unix = Some(stats.oldest_unix.map_or(file.timestamp_unix, |oldest| {
            oldest.min(file.timestamp_unix)
        }));
        stats.newest_unix = Some(stats.newest_unix.map_or(file.timestamp_unix, |newest| {
            newest.max(file.timestamp_unix)
        }));
    }
    Ok(CacheScan { stats, files })
}

/// Statistik folder cache untuk `cache stats`. Folder yang belum ada
/// bukan error, semua angka nol.
pub fn cache_stats(dir: &Path) -> Result<CacheStats, String> {
    Ok(scan_cache(dir)?.stats)
}

/// Pilih berkas yang akan dihapus prune, tertua lebih dulu. Logika
/// murni dengan waktu acuan sebagai parameter supaya bisa diuji tanpa
/// mengatur mtime berkas.
fn select_prune_files(files: &[CacheFile], options: &PruneOptions, now_unix: u64) -> Vec<PathBuf> {
    let mut ordered: Vec<&CacheFile> = files.iter().collect();
    ordered.sort_by(|a, b| {
        a.timestamp_unix
            .cmp(&b.timestamp_unix)
            .then_with(|| a.path.cmp(&b.path))
    });
    // Berkas sementara yang masih muda tidak pernah dipilih, bisa jadi
    // penulisan atomik sedang berjalan.
    let eligible = |file: &CacheFile| {
        file.kind != CacheFileKind::Temp || file.age_seconds(now_unix) >= TEMP_MIN_AGE_SECONDS
    };
    let mut selected: Vec<PathBuf> = Vec::new();
    let mut selected_set: HashSet<PathBuf> = HashSet::new();
    fn select(file: &CacheFile, selected: &mut Vec<PathBuf>, set: &mut HashSet<PathBuf>) {
        if set.insert(file.path.clone()) {
            selected.push(file.path.clone());
        }
    }

    if options.all {
        for file in &ordered {
            if eligible(file) {
                select(file, &mut selected, &mut selected_set);
            }
        }
        return selected;
    }
    if let Some(threshold) = options.older_than_seconds() {
        for file in &ordered {
            if eligible(file) && file.age_seconds(now_unix) > threshold {
                select(file, &mut selected, &mut selected_set);
            }
        }
    }
    if let Some(max_bytes) = options.max_size_bytes() {
        let total: u64 = files.iter().map(|file| file.size_bytes).sum();
        let already: u64 = files
            .iter()
            .filter(|file| selected_set.contains(&file.path))
            .map(|file| file.size_bytes)
            .sum();
        let mut remaining = total.saturating_sub(already);
        for file in &ordered {
            if remaining <= max_bytes {
                break;
            }
            if eligible(file) && !selected_set.contains(&file.path) {
                remaining = remaining.saturating_sub(file.size_bytes);
                select(file, &mut selected, &mut selected_set);
            }
        }
    }
    selected
}

/// Hapus satu berkas cache dengan pemeriksaan ulang tepat sebelum
/// penghapusan: harus tetap berkas reguler, bukan symlink, dan namanya
/// tetap cocok pola kita di lokasi yang kita kenal.
fn remove_cache_file(dir: &Path, file: &CacheFile) -> Result<(), String> {
    let in_assets = file.path.parent() == Some(dir.join("assets").as_path());
    if !in_assets && file.path.parent() != Some(dir) {
        return Err("lokasi berkas berubah, dilewati".to_string());
    }
    let name = file
        .path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    let pattern_ok = match file.kind {
        CacheFileKind::Resolution => !in_assets && is_resolution_name(&name),
        CacheFileKind::Asset => in_assets && is_asset_name(&name),
        CacheFileKind::Temp => is_temp_name(&name, in_assets),
    };
    if !pattern_ok {
        return Err("nama berkas tidak lagi cocok pola cache, dilewati".to_string());
    }
    let metadata = std::fs::symlink_metadata(&file.path)
        .map_err(|error| format!("berkas tidak bisa diperiksa ulang: {error}"))?;
    if metadata.file_type().is_symlink() || !metadata.is_file() {
        return Err("berkas berubah jadi bukan berkas reguler, dilewati".to_string());
    }
    std::fs::remove_file(&file.path).map_err(|error| format!("gagal menghapus: {error}"))
}

/// Jalankan `cache prune`. Hanya berkas pola kita yang dihapus satu per
/// satu, folder cache tidak pernah dihapus rekursif, berkas asing dan
/// symlink tidak disentuh.
pub fn prune_cache(dir: &Path, options: &PruneOptions) -> Result<PruneReport, String> {
    prune_cache_at(dir, options, now_unix())
}

fn prune_cache_at(
    dir: &Path,
    options: &PruneOptions,
    now_unix: u64,
) -> Result<PruneReport, String> {
    options.validate()?;
    let scan = scan_cache(dir)?;
    let dir = scan.stats.dir.clone();
    let size_before = scan.stats.total_bytes();
    let selected = select_prune_files(&scan.files, options, now_unix);
    let selected_set: HashSet<PathBuf> = selected.iter().cloned().collect();

    let mut report = PruneReport {
        dir: dir.clone(),
        dry_run: options.dry_run,
        deleted_resolution: 0,
        deleted_assets: 0,
        deleted_temp: 0,
        bytes_freed: 0,
        skipped_foreign: scan.stats.foreign_files,
        skipped: Vec::new(),
        size_before_bytes: size_before,
        size_after_bytes: size_before,
        estimated_size_after_bytes: size_before,
    };
    let young_temp = scan
        .files
        .iter()
        .filter(|file| {
            file.kind == CacheFileKind::Temp
                && file.age_seconds(now_unix) < TEMP_MIN_AGE_SECONDS
                && !selected_set.contains(&file.path)
        })
        .count();
    if young_temp > 0 && (options.all || options.max_size_mb.is_some()) {
        report.skipped.push(format!(
            "{young_temp} berkas sementara masih muda (di bawah 1 jam) dilewati"
        ));
    }

    for path in &selected {
        let Some(file) = scan.files.iter().find(|file| &file.path == path) else {
            continue;
        };
        if options.dry_run {
            match file.kind {
                CacheFileKind::Resolution => report.deleted_resolution += 1,
                CacheFileKind::Asset => report.deleted_assets += 1,
                CacheFileKind::Temp => report.deleted_temp += 1,
            }
            report.bytes_freed += file.size_bytes;
            continue;
        }
        match remove_cache_file(&dir, file) {
            Ok(()) => {
                match file.kind {
                    CacheFileKind::Resolution => report.deleted_resolution += 1,
                    CacheFileKind::Asset => report.deleted_assets += 1,
                    CacheFileKind::Temp => report.deleted_temp += 1,
                }
                report.bytes_freed += file.size_bytes;
            }
            Err(reason) => {
                report
                    .skipped
                    .push(format!("{}: {reason}", file.path.display()));
            }
        }
    }
    report.estimated_size_after_bytes = size_before.saturating_sub(report.bytes_freed);
    if !options.dry_run {
        report.size_after_bytes = scan_cache(&dir)
            .map(|scan| scan.stats.total_bytes())
            .unwrap_or(report.estimated_size_after_bytes);
    }
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    const SHARE_URL: &str = "https://alightcreative.com/am/share/u/uid123/p/pid456";

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "amrender-rs-cache-test-{tag}-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|duration| duration.as_nanos())
                .unwrap_or(0)
        ));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn synthetic_fetched(title_suffix: &str) -> FetchedPreset {
        let xml = include_str!("../fixtures/synthetic-preset.xml").to_string();
        let preset = parse_preset_xml(&xml).unwrap();
        FetchedPreset {
            preset,
            source_url: SHARE_URL.to_string(),
            final_url: SHARE_URL.to_string(),
            assets: vec![PackageAsset {
                name: "foto.webp".to_string(),
                size_bytes: 1234,
                mime_type: Some("image/webp".to_string()),
                url: Some("/api/link/pid456/media/foto.webp?user=uid123".to_string()),
            }],
            xml: Some(xml),
            package_id: Some(format!("pid456{title_suffix}")),
            xml_name: Some("project.xml".to_string()),
            projects: vec![ProjectChoice {
                name: "project.xml".to_string(),
                title: Some("Tes".to_string()),
                characters: Some(100),
            }],
            meta: Some(PackageMeta {
                title: Some("Paket Tes".to_string()),
                description: None,
                thumb: None,
            }),
            resolution: Some(ResolutionSource::Fresh { cache_note: None }),
        }
    }

    fn options(dir: &Path) -> CacheOptions {
        CacheOptions {
            dir: Some(dir.to_path_buf()),
            enabled: true,
            refresh: false,
        }
    }

    #[test]
    fn cache_key_differs_by_selector_and_normalizes_url() {
        let dir = Path::new("/tmp/cache-uji");
        assert_ne!(
            cache_entry_path(dir, SHARE_URL, None),
            cache_entry_path(dir, SHARE_URL, Some("kedua"))
        );
        assert_ne!(
            cache_entry_path(dir, SHARE_URL, Some("kedua")),
            cache_entry_path(dir, SHARE_URL, Some("kedua.xml"))
        );
        // Bentuk URL yang sama setelah normalisasi memakai entri sama.
        assert_eq!(
            cache_entry_path(dir, SHARE_URL, None),
            cache_entry_path(
                dir,
                "HTTPS://AlightCreative.com:443/am/share/u/uid123/p/pid456/#fragmen",
                None
            )
        );
        assert_eq!(
            normalize_share_url("https://contoh.com/a/?b=2&a=1"),
            "https://contoh.com/a?a=1&b=2"
        );
    }

    #[test]
    fn cache_hit_returns_same_resolution_without_fetching() {
        let dir = temp_dir("hit");
        let opts = options(&dir);
        let first =
            resolve_with_cache_at(&opts, SHARE_URL, None, 1_000, || Ok(synthetic_fetched("")))
                .unwrap();
        assert!(matches!(
            first.resolution,
            Some(ResolutionSource::Fresh { cache_note: None })
        ));
        let calls = Cell::new(0);
        let second = resolve_with_cache_at(&opts, SHARE_URL, None, 1_600, || {
            calls.set(calls.get() + 1);
            Ok(synthetic_fetched("-lain"))
        })
        .unwrap();
        assert_eq!(calls.get(), 0, "hit cache tidak boleh memanggil fetch");
        assert_eq!(
            second.resolution,
            Some(ResolutionSource::Cache { age_seconds: 600 })
        );
        assert_eq!(second.package_id.as_deref(), Some("pid456"));
        assert_eq!(second.xml_name.as_deref(), Some("project.xml"));
        assert_eq!(second.projects.len(), 1);
        assert_eq!(second.assets.len(), 1);
        assert_eq!(second.assets[0].mime_type.as_deref(), Some("image/webp"));
        assert_eq!(second.preset.title, first.preset.title);
        assert_eq!(second.xml, first.xml);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn expired_entry_is_refetched() {
        let dir = temp_dir("ttl");
        let opts = options(&dir);
        resolve_with_cache_at(&opts, SHARE_URL, None, 1_000, || Ok(synthetic_fetched(""))).unwrap();
        assert!(is_fresh(1_000, 1_000 + CACHE_TTL_SECONDS - 1));
        assert!(!is_fresh(1_000, 1_000 + CACHE_TTL_SECONDS));
        let calls = Cell::new(0);
        let refreshed =
            resolve_with_cache_at(&opts, SHARE_URL, None, 1_000 + CACHE_TTL_SECONDS, || {
                calls.set(calls.get() + 1);
                Ok(synthetic_fetched("-baru"))
            })
            .unwrap();
        assert_eq!(calls.get(), 1);
        assert_eq!(refreshed.package_id.as_deref(), Some("pid456-baru"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn corrupt_and_mismatched_entries_are_ignored() {
        let dir = temp_dir("rusak");
        let opts = options(&dir);
        resolve_with_cache_at(&opts, SHARE_URL, Some("kedua"), 1_000, || {
            Ok(synthetic_fetched(""))
        })
        .unwrap();
        let path = cache_entry_path(&dir, SHARE_URL, Some("kedua"));
        // Isi rusak: diambil ulang, bukan error.
        std::fs::write(&path, b"bukan json").unwrap();
        let calls = Cell::new(0);
        resolve_with_cache_at(&opts, SHARE_URL, Some("kedua"), 1_100, || {
            calls.set(calls.get() + 1);
            Ok(synthetic_fetched(""))
        })
        .unwrap();
        assert_eq!(calls.get(), 1);
        // Kunci di dalam berkas tidak cocok: ditolak walau nama berkas sama.
        let text = std::fs::read_to_string(&path).unwrap();
        let mut value: Value = serde_json::from_str(&text).unwrap();
        value["selector"] = json!("project-lain");
        std::fs::write(&path, value.to_string()).unwrap();
        assert!(read_entry(&dir, SHARE_URL, Some("kedua")).is_none());
        value["selector"] = json!("kedua");
        value["normalized_url"] = json!("https://alightcreative.com/am/share/u/lain/p/lain");
        std::fs::write(&path, value.to_string()).unwrap();
        assert!(read_entry(&dir, SHARE_URL, Some("kedua")).is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn stale_fallback_only_for_transient_errors() {
        let transient = [
            FetchError::Http {
                url: SHARE_URL.to_string(),
                message: "koneksi putus".to_string(),
            },
            FetchError::ServiceNetwork("dns gagal".to_string()),
            FetchError::ServiceStatus {
                status: 429,
                message: "too many requests".to_string(),
                retry_after: Some("30".to_string()),
            },
            FetchError::ServiceStatus {
                status: 502,
                message: "bad gateway".to_string(),
                retry_after: None,
            },
            FetchError::HttpStatus {
                url: SHARE_URL.to_string(),
                status: 504,
                message: "timeout".to_string(),
                retry_after: None,
            },
        ];
        for error in &transient {
            assert!(should_use_stale(error), "{error}");
        }
        let permanent = [
            FetchError::ServiceStatus {
                status: 400,
                message: "tidak valid".to_string(),
                retry_after: None,
            },
            FetchError::ServiceStatus {
                status: 404,
                message: "tidak ditemukan".to_string(),
                retry_after: None,
            },
            FetchError::InvalidUrl("salah".to_string()),
            FetchError::Service("respons aneh".to_string()),
        ];
        for error in &permanent {
            assert!(!should_use_stale(error), "{error}");
        }

        // Entri basi dipakai saat 429, tetapi 404 tetap error.
        let dir = temp_dir("basi");
        let opts = options(&dir);
        resolve_with_cache_at(&opts, SHARE_URL, None, 1_000, || Ok(synthetic_fetched(""))).unwrap();
        let later = 1_000 + CACHE_TTL_SECONDS + 60;
        let stale = resolve_with_cache_at(&opts, SHARE_URL, None, later, || {
            Err(FetchError::ServiceStatus {
                status: 429,
                message: "too many requests".to_string(),
                retry_after: Some("30".to_string()),
            })
        })
        .unwrap();
        match stale.resolution {
            Some(ResolutionSource::StaleCache { reason, .. }) => {
                assert!(reason.contains("429"), "{reason}");
            }
            other => panic!("harusnya cache basi, dapat {other:?}"),
        }
        let error = resolve_with_cache_at(&opts, SHARE_URL, None, later, || {
            Err(FetchError::ServiceStatus {
                status: 404,
                message: "tidak ditemukan".to_string(),
                retry_after: None,
            })
        })
        .unwrap_err();
        assert!(error.to_string().contains("404"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn no_cache_and_refresh_behave() {
        let dir = temp_dir("opsi");
        // --no-cache: fetch selalu dipanggil dan tidak ada berkas ditulis.
        let mut opts = options(&dir);
        opts.enabled = false;
        let calls = Cell::new(0);
        for _ in 0..2 {
            resolve_with_cache_at(&opts, SHARE_URL, None, 1_000, || {
                calls.set(calls.get() + 1);
                Ok(synthetic_fetched(""))
            })
            .unwrap();
        }
        assert_eq!(calls.get(), 2);
        assert!(!cache_entry_path(&dir, SHARE_URL, None).exists());
        // --refresh: entri segar tetap diambil ulang dan diperbarui.
        let opts = options(&dir);
        resolve_with_cache_at(&opts, SHARE_URL, None, 1_000, || Ok(synthetic_fetched(""))).unwrap();
        let mut refresh = options(&dir);
        refresh.refresh = true;
        let calls = Cell::new(0);
        let fetched = resolve_with_cache_at(&refresh, SHARE_URL, None, 1_100, || {
            calls.set(calls.get() + 1);
            Ok(synthetic_fetched("-refresh"))
        })
        .unwrap();
        assert_eq!(calls.get(), 1);
        assert_eq!(fetched.package_id.as_deref(), Some("pid456-refresh"));
        let entry = read_entry(&dir, SHARE_URL, None).unwrap();
        assert_eq!(entry.stored_at_unix, 1_100);
        assert_eq!(entry.fetched.package_id.as_deref(), Some("pid456-refresh"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn default_cache_dir_prefers_env_then_platform() {
        let from_env = default_cache_dir_for("linux", |name| match name {
            "AMRENDER_CACHE_DIR" => Some("/tmp/cache-saya".to_string()),
            "HOME" => Some("/home/tes".to_string()),
            _ => None,
        });
        assert_eq!(from_env, PathBuf::from("/tmp/cache-saya"));
        let linux = default_cache_dir_for("linux", |name| match name {
            "HOME" => Some("/home/tes".to_string()),
            _ => None,
        });
        assert_eq!(linux, PathBuf::from("/home/tes/.cache/amrender-rs"));
        let windows = default_cache_dir_for("windows", |name| match name {
            "LOCALAPPDATA" => Some("C:\\Users\\tes\\AppData\\Local".to_string()),
            _ => None,
        });
        assert_eq!(
            windows,
            PathBuf::from("C:\\Users\\tes\\AppData\\Local")
                .join("amrender-rs")
                .join("cache")
        );
    }

    #[test]
    fn asset_cache_roundtrip_checks_size() {
        let dir = temp_dir("aset");
        assert!(read_asset_cache(&dir, "pid456", "foto.webp", 4).is_none());
        write_asset_cache(&dir, "pid456", "foto.webp", 4, b"data").unwrap();
        assert_eq!(
            read_asset_cache(&dir, "pid456", "foto.webp", 4),
            Some(b"data".to_vec())
        );
        // Ukuran atau paket berbeda tidak boleh kena entri yang sama.
        assert!(read_asset_cache(&dir, "pid456", "foto.webp", 5).is_none());
        assert!(read_asset_cache(&dir, "paket-lain", "foto.webp", 4).is_none());
        assert!(write_asset_cache(&dir, "pid456", "foto.webp", 5, b"data").is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }
    const PRUNE_NOW: u64 = 2_000_000_000;
    const DAY: u64 = 86_400;

    fn write_resolution_entry(dir: &Path, hash_char: char, stored_at: u64, size: usize) -> PathBuf {
        let name = format!("link-{}.json", hash_char.to_string().repeat(32));
        let base = format!("{{\"stored_at_unix\":{stored_at},\"pad\":\"");
        let tail = "\"}";
        let pad = size.saturating_sub(base.len() + tail.len());
        let content = format!("{base}{}{tail}", "x".repeat(pad));
        let path = dir.join(name);
        std::fs::write(&path, content).unwrap();
        path
    }

    fn write_asset_entry(dir: &Path, hash_char: char, name: &str, size: usize) -> PathBuf {
        let assets = dir.join("assets");
        std::fs::create_dir_all(&assets).unwrap();
        let path = assets.join(format!("{}-{name}", hash_char.to_string().repeat(32)));
        std::fs::write(&path, vec![b'a'; size]).unwrap();
        path
    }

    #[cfg(unix)]
    fn set_mtime_unix(path: &Path, unix: u64) {
        let status = std::process::Command::new("touch")
            .arg("-d")
            .arg(format!("@{unix}"))
            .arg(path)
            .status()
            .unwrap();
        assert!(status.success());
    }

    #[test]
    fn cache_stats_missing_folder_and_mixed_content() {
        let dir = temp_dir("stats");
        let missing = dir.join("belum-ada");
        let stats = cache_stats(&missing).unwrap();
        assert!(!stats.exists);
        assert_eq!(stats.total_files(), 0);
        assert_eq!(stats.total_bytes(), 0);
        assert_eq!(stats.oldest_unix, None);

        write_resolution_entry(&dir, 'a', PRUNE_NOW - 10 * DAY, 100);
        write_resolution_entry(&dir, 'b', PRUNE_NOW - DAY, 200);
        write_asset_entry(&dir, 'c', "foto.webp", 300);
        std::fs::write(dir.join("catatan.txt"), b"asing").unwrap();
        std::fs::write(dir.join("assets").join("bukan-aset.bin"), b"asing juga").unwrap();
        let stats = cache_stats(&dir).unwrap();
        assert!(stats.exists);
        assert_eq!(stats.resolution_entries, 2);
        assert_eq!(stats.resolution_bytes, 300);
        assert_eq!(stats.asset_files, 1);
        assert_eq!(stats.asset_bytes, 300);
        assert_eq!(stats.total_bytes(), 600);
        assert_eq!(stats.foreign_files, 2);
        // Aset mtime-nya waktu nyata test yang jauh lebih tua dari
        // acuan PRUNE_NOW, jadi aset adalah yang tertua dan entri
        // resolusi muda adalah yang terbaru.
        assert!(stats.oldest_unix.unwrap() < PRUNE_NOW - 10 * DAY);
        assert_eq!(stats.newest_unix, Some(PRUNE_NOW - DAY));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn prune_age_default_seven_days_and_dry_run_changes_nothing() {
        let dir = temp_dir("prune-umur");
        let old = write_resolution_entry(&dir, 'a', PRUNE_NOW - 10 * DAY, 100);
        let young = write_resolution_entry(&dir, 'b', PRUNE_NOW - DAY, 100);
        let foreign = dir.join("penting.txt");
        std::fs::write(&foreign, b"jangan disentuh").unwrap();

        let dry = PruneOptions {
            dry_run: true,
            ..PruneOptions::default()
        };
        let report = prune_cache_at(&dir, &dry, PRUNE_NOW).unwrap();
        assert_eq!(report.deleted_resolution, 1);
        assert_eq!(report.bytes_freed, 100);
        assert_eq!(report.size_after_bytes, report.size_before_bytes);
        assert_eq!(
            report.estimated_size_after_bytes,
            report.size_before_bytes - 100
        );
        assert!(
            old.exists() && young.exists() && foreign.exists(),
            "dry-run tidak boleh mengubah apa pun"
        );

        let report = prune_cache_at(&dir, &PruneOptions::default(), PRUNE_NOW).unwrap();
        assert_eq!(report.deleted_total(), 1);
        assert_eq!(report.skipped_foreign, 1);
        assert!(!old.exists());
        assert!(young.exists() && foreign.exists());
        assert_eq!(report.size_after_bytes, 100);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(unix)]
    #[test]
    fn prune_age_applies_to_assets_by_mtime() {
        let dir = temp_dir("prune-aset-umur");
        let old_asset = write_asset_entry(&dir, 'c', "lagu.mp3", 50);
        set_mtime_unix(&old_asset, PRUNE_NOW - 30 * DAY);
        let young_asset = write_asset_entry(&dir, 'd', "foto.webp", 50);
        set_mtime_unix(&young_asset, PRUNE_NOW - DAY);
        let report = prune_cache_at(&dir, &PruneOptions::default(), PRUNE_NOW).unwrap();
        assert_eq!(report.deleted_assets, 1);
        assert!(!old_asset.exists() && young_asset.exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn prune_max_size_deletes_oldest_first() {
        let dir = temp_dir("prune-ukuran");
        let oldest = write_resolution_entry(&dir, 'a', PRUNE_NOW - 3 * DAY, 100);
        let middle = write_resolution_entry(&dir, 'b', PRUNE_NOW - 2 * DAY, 100);
        let newest = write_resolution_entry(&dir, 'c', PRUNE_NOW - DAY, 100);
        let options = PruneOptions {
            max_size_mb: Some(150.0 / (1024.0 * 1024.0)),
            ..PruneOptions::default()
        };
        let report = prune_cache_at(&dir, &options, PRUNE_NOW).unwrap();
        assert_eq!(report.deleted_resolution, 2);
        assert!(!oldest.exists() && !middle.exists() && newest.exists());
        assert_eq!(report.size_after_bytes, 100);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn prune_all_keeps_foreign_files() {
        let dir = temp_dir("prune-semua");
        let resolution = write_resolution_entry(&dir, 'a', PRUNE_NOW - DAY, 100);
        let asset = write_asset_entry(&dir, 'b', "foto.webp", 100);
        let foreign_top = dir.join("dokumen.pdf");
        std::fs::write(&foreign_top, b"asing").unwrap();
        let foreign_asset = dir.join("assets").join("foto-keluarga.jpg");
        std::fs::write(&foreign_asset, b"asing").unwrap();
        // Nama mirip pola tetapi hash tidak valid: tetap asing.
        let almost = dir.join("link-bukanhex.json");
        std::fs::write(&almost, b"asing").unwrap();

        let options = PruneOptions {
            all: true,
            ..PruneOptions::default()
        };
        let report = prune_cache_at(&dir, &options, PRUNE_NOW).unwrap();
        assert_eq!(report.deleted_resolution, 1);
        assert_eq!(report.deleted_assets, 1);
        assert_eq!(report.skipped_foreign, 3);
        assert!(!resolution.exists() && !asset.exists());
        assert!(foreign_top.exists() && foreign_asset.exists() && almost.exists());
        assert!(dir.exists(), "folder cache tidak boleh ikut terhapus");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(unix)]
    #[test]
    fn prune_never_follows_symlinks() {
        let dir = temp_dir("prune-symlink");
        let outside = temp_dir("prune-symlink-luar");
        let target = outside.join("target.json");
        std::fs::write(&target, b"isi penting").unwrap();
        let link = dir.join(format!("link-{}.json", "f".repeat(32)));
        std::os::unix::fs::symlink(&target, &link).unwrap();
        let resolution = write_resolution_entry(&dir, 'a', PRUNE_NOW - DAY, 100);

        let options = PruneOptions {
            all: true,
            ..PruneOptions::default()
        };
        let report = prune_cache_at(&dir, &options, PRUNE_NOW).unwrap();
        assert_eq!(report.deleted_resolution, 1);
        assert!(!resolution.exists());
        assert!(link.symlink_metadata().unwrap().file_type().is_symlink());
        assert_eq!(std::fs::read(&target).unwrap(), b"isi penting");
        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::remove_dir_all(&outside);
    }

    #[test]
    fn prune_temp_files_only_when_old() {
        let dir = temp_dir("prune-temp");
        let temp_name = format!(".link-{}.json.tmp-123-456", "a".repeat(32));
        let temp = dir.join(&temp_name);
        std::fs::write(&temp, b"separuh").unwrap();
        let stats = cache_stats(&dir).unwrap();
        assert_eq!(stats.temp_files, 1);
        assert_eq!(stats.foreign_files, 0);

        // Temp masih muda, mtime waktu nyata, acuan PRUNE_NOW jauh di
        // masa depan dari mtime sebenarnya tidak dipakai di sini:
        // pakai waktu nyata sebagai acuan supaya temp benar-benar muda.
        let options = PruneOptions {
            all: true,
            ..PruneOptions::default()
        };
        let report = prune_cache(&dir, &options).unwrap();
        assert_eq!(report.deleted_temp, 0);
        assert!(temp.exists());
        assert!(
            report.skipped.iter().any(|note| note.contains("sementara")),
            "{:?}",
            report.skipped
        );

        // Logika pemilihan murni: temp tua terpilih, temp muda tidak.
        let files = vec![
            CacheFile {
                path: dir.join("temp-tua"),
                kind: CacheFileKind::Temp,
                size_bytes: 10,
                timestamp_unix: PRUNE_NOW - 2 * 3600,
            },
            CacheFile {
                path: dir.join("temp-muda"),
                kind: CacheFileKind::Temp,
                size_bytes: 10,
                timestamp_unix: PRUNE_NOW - 60,
            },
        ];
        let selected = select_prune_files(&files, &options, PRUNE_NOW);
        assert_eq!(selected, vec![dir.join("temp-tua")]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn prune_options_reject_conflicts_and_invalid_values() {
        let parse = |args: &[&str]| {
            parse_prune_options(&args.iter().map(|arg| arg.to_string()).collect::<Vec<_>>())
        };
        assert!(parse(&["--all", "--older-than-days", "3"]).is_err());
        assert!(parse(&["--all", "--max-size-mb", "10"]).is_err());
        assert!(parse(&["--older-than-days", "-1"]).is_err());
        assert!(parse(&["--older-than-days", "0"]).is_err());
        assert!(parse(&["--max-size-mb", "0"]).is_err());
        assert!(parse(&["--max-size-mb", "abc"]).is_err());
        assert!(parse(&["--older-than-days"]).is_err());
        assert!(parse(&["--tidak-dikenal"]).is_err());
        assert!(parse(&["--all", "--all"]).is_err());
        assert!(parse(&["--dry-run", "--dry-run"]).is_err());
        let ok = parse(&[
            "--older-than-days",
            "2.5",
            "--max-size-mb",
            "100",
            "--dry-run",
        ])
        .unwrap();
        assert_eq!(ok.older_than_days, Some(2.5));
        assert_eq!(ok.max_size_mb, Some(100.0));
        assert!(ok.dry_run);
        assert_eq!(PruneOptions::default().older_than_seconds(), Some(7 * DAY));
    }

    #[test]
    fn dangerous_cache_dirs_are_rejected() {
        assert!(validate_cache_dir(Path::new("/")).is_err());
        let home = Path::new("/home/pengguna-uji");
        assert!(validate_cache_dir_with_home(home, Some(home)).is_err());
        assert!(validate_cache_dir_with_home(Path::new("/home"), Some(home)).is_err());
        assert!(validate_cache_dir_with_home(
            Path::new("/home/pengguna-uji/.cache/amrender-rs"),
            Some(home)
        )
        .is_ok());
        // Path dengan .. yang menormalisasi ke home juga ditolak.
        assert!(validate_cache_dir_with_home(
            Path::new("/home/pengguna-uji/.cache/../.."),
            Some(home)
        )
        .is_err());
    }

    #[cfg(unix)]
    #[test]
    fn symlinked_cache_dir_is_rejected() {
        let dir = temp_dir("dir-symlink");
        let real = dir.join("asli");
        std::fs::create_dir_all(&real).unwrap();
        let link = dir.join("tautan");
        std::os::unix::fs::symlink(&real, &link).unwrap();
        assert!(validate_cache_dir(&link).is_err());
        assert!(cache_stats(&link).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }
}

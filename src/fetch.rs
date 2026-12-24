//! Pengambil preset dari URL publik.
//!
//! Batas yang dijaga modul ini:
//! - Hanya URL https yang dibagikan pengguna yang diambil.
//! - Redirect diikuti sampai halaman share atau berkas paket.
//! - Paket yang memang publik (ZIP berisi XML proyek, atau XML langsung)
//!   diunduh dan dibaca.
//! - Halaman share Alight Motion hanya memuat metadata publik. Berkas paket
//!   di baliknya teramati membutuhkan autentikasi aplikasi, jadi modul ini
//!   tidak mengakali autentikasi apa pun.
//! - Tautan share diambil lewat layanan publik am web
//!   (https://am.zervida.my.id/), layanan yang sama yang dipakai paket
//!   am-render. Jalur link ini bergantung pada layanan tersebut, sedangkan
//!   jalur QR, XML, dan ZIP berdiri sendiri.

use crate::cache::{resolve_with_cache, CacheOptions, ResolutionSource};
use crate::model::Preset;
use crate::parser::{parse_preset_file, parse_preset_xml};
use std::fmt;
use std::io::{Cursor, Read};
use std::path::Path;

/// Batas ukuran unduhan supaya preset raksasa tidak menghabiskan memori.
const MAX_DOWNLOAD_BYTES: u64 = 128 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PackageAsset {
    pub name: String,
    pub size_bytes: u64,
    pub mime_type: Option<String>,
    pub url: Option<String>,
}

/// Satu project XML di dalam paket hasil resolusi tautan share.
/// Bentuknya mengikuti field `projects` pada respons layanan am web:
/// `{ name, title, characters }`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProjectChoice {
    pub name: String,
    pub title: Option<String>,
    pub characters: Option<u64>,
}

/// Metadata paket dari field `meta` respons layanan am web:
/// `{ title, description, thumb, projects }`. Daftar project-nya
/// disimpan terpisah pada `FetchedPreset::projects`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PackageMeta {
    pub title: Option<String>,
    pub description: Option<String>,
    pub thumb: Option<String>,
}

#[derive(Debug, Clone)]
pub struct FetchedPreset {
    pub preset: Preset,
    pub source_url: String,
    pub final_url: String,
    pub assets: Vec<PackageAsset>,
    pub xml: Option<String>,
    /// ID paket dari layanan am web, hanya ada pada jalur tautan share.
    pub package_id: Option<String>,
    /// Nama berkas XML project yang terpilih, bila layanan melaporkannya.
    pub xml_name: Option<String>,
    /// Semua project di dalam paket, kosong di luar jalur tautan share.
    pub projects: Vec<ProjectChoice>,
    /// Metadata paket dari layanan am web, bila tersedia.
    pub meta: Option<PackageMeta>,
    /// Sumber resolusi tautan share: segar dari layanan, dari cache,
    /// atau cache basi. Kosong di luar jalur tautan share.
    pub resolution: Option<ResolutionSource>,
}

impl FetchedPreset {
    /// Hasil muat tanpa informasi paket layanan, untuk jalur lokal,
    /// ZIP, XML langsung, dan QR.
    pub fn plain(
        preset: Preset,
        source_url: String,
        final_url: String,
        assets: Vec<PackageAsset>,
        xml: Option<String>,
    ) -> Self {
        Self {
            preset,
            source_url,
            final_url,
            assets,
            xml,
            package_id: None,
            xml_name: None,
            projects: Vec::new(),
            meta: None,
            resolution: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FetchError {
    InvalidUrl(String),
    Http {
        url: String,
        message: String,
    },
    UnknownPackage(String),
    SharePackageNotPublic {
        title: String,
        description: String,
    },
    Service(String),
    /// Gangguan jaringan saat menghubungi layanan am web. Dipisah dari
    /// `Service` supaya cache basi hanya menutupi gangguan sementara,
    /// bukan respons layanan yang memang menolak.
    ServiceNetwork(String),
    /// Respons error HTTP dari layanan am web, dengan pesan dari body
    /// JSON `{ error }` dan header `Retry-After` bila ada.
    ServiceStatus {
        status: u16,
        message: String,
        retry_after: Option<String>,
    },
    /// Respons error HTTP dari unduhan lain (berkas langsung, aset).
    HttpStatus {
        url: String,
        status: u16,
        message: String,
        retry_after: Option<String>,
    },
    Qr(String),
    Parse(String),
}

impl fmt::Display for FetchError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidUrl(message) => write!(f, "URL tidak valid: {message}"),
            Self::Http { url, message } => write!(f, "gagal mengambil {url}: {message}"),
            Self::UnknownPackage(message) => {
                write!(f, "paket tidak dikenali: {message}")
            }
            Self::SharePackageNotPublic { title, description } => write!(
                f,
                "halaman share terbaca ({title}; {description}), tetapi berkas paketnya \
                 tidak bisa diunduh publik tanpa aplikasi Alight Motion, dan \
                 layanan am web juga tidak mengembalikan paketnya. Gunakan \
                 berkas XML atau paket ZIP hasil ekspor, atau buka tautan ini di aplikasi."
            ),
            Self::Service(message) => {
                write!(
                    f,
                    "layanan am web gagal mengambil preset dari tautan share: {message}"
                )
            }
            Self::ServiceNetwork(message) => {
                write!(
                    f,
                    "jaringan gagal menghubungi layanan am web untuk tautan share: {message}"
                )
            }
            Self::ServiceStatus {
                status,
                message,
                retry_after,
            } => write!(
                f,
                "{}",
                describe_http_status("layanan am web", *status, message, retry_after.as_deref())
            ),
            Self::HttpStatus {
                status,
                message,
                retry_after,
                ..
            } => write!(
                f,
                "{}",
                describe_http_status("server", *status, message, retry_after.as_deref())
            ),
            Self::Qr(message) => write!(f, "{message}"),
            Self::Parse(message) => write!(f, "gagal membaca preset hasil unduhan: {message}"),
        }
    }
}

impl std::error::Error for FetchError {}

/// Pesan error HTTP yang membedakan sebabnya: input tidak valid,
/// tidak ditemukan, rate limit, atau gangguan layanan/sumber.
fn describe_http_status(
    who: &str,
    status: u16,
    message: &str,
    retry_after: Option<&str>,
) -> String {
    match status {
        400 => format!("{who} menolak permintaan sebagai tidak valid (HTTP 400): {message}"),
        404 => format!("{who} tidak menemukan yang diminta (HTTP 404): {message}"),
        429 => {
            let retry = match retry_after {
                Some(value) if !value.trim().is_empty() => {
                    format!(" Coba lagi setelah {value} (Retry-After).")
                }
                _ => " Coba lagi nanti.".to_string(),
            };
            format!(
                "rate limit {who} tercapai (HTTP 429, batas umum 60 permintaan per menit per endpoint): {message}.{retry}"
            )
        }
        502..=504 => format!(
            "{who} atau sumbernya sedang gangguan (HTTP {status}): {message}. Coba lagi nanti."
        ),
        _ => format!("{who} menjawab HTTP {status}: {message}"),
    }
}

/// Jenis URL yang dikenali sebelum unduhan dimulai.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UrlKind {
    /// Tautan pendek alight.link atau alight.page.link.
    ShortLink,
    /// Halaman share alightcreative.com/am/share/u/.../p/...
    SharePage,
    /// URL https lain, diperlakukan sebagai berkas paket atau XML langsung.
    DirectFile,
}

pub fn classify_url(url: &str) -> Result<UrlKind, FetchError> {
    let (host, path) = split_https_url(url)?;
    match host.as_str() {
        "alight.link" | "alight.page.link" | "alightcreative.page.link" | "alight.to" => {
            if path.trim_matches('/').is_empty() {
                Err(FetchError::InvalidUrl(format!(
                    "tautan pendek tanpa kode preset: {url}"
                )))
            } else {
                Ok(UrlKind::ShortLink)
            }
        }
        "alightcreative.com" | "www.alightcreative.com" => {
            if parse_share_ids(&path).is_some() {
                Ok(UrlKind::SharePage)
            } else {
                Err(FetchError::InvalidUrl(format!(
                    "URL alightcreative.com bukan halaman share preset: {url}"
                )))
            }
        }
        _ => Ok(UrlKind::DirectFile),
    }
}

/// Ambil uid dan pid dari path halaman share, bila bentuknya cocok.
pub fn parse_share_ids(path: &str) -> Option<(String, String)> {
    let parts: Vec<&str> = path.trim_matches('/').split('/').collect();
    if parts.len() == 5 && parts[0] == "am" && parts[1] == "share" && parts[2] == "u" {
        // Bentuk nyata: am/share/u/<uid>/p/<pid> adalah 6 segmen, ditangani di bawah.
        return None;
    }
    if parts.len() == 6
        && parts[0] == "am"
        && parts[1] == "share"
        && parts[2] == "u"
        && parts[4] == "p"
        && !parts[3].is_empty()
        && !parts[5].is_empty()
    {
        return Some((parts[3].to_string(), parts[5].to_string()));
    }
    None
}

fn split_https_url(url: &str) -> Result<(String, String), FetchError> {
    let rest = url
        .strip_prefix("https://")
        .ok_or_else(|| FetchError::InvalidUrl(format!("hanya URL https yang didukung: {url}")))?;
    let (host, path) = match rest.find('/') {
        Some(index) => (&rest[..index], &rest[index..]),
        None => (rest, "/"),
    };
    let host = host.split(':').next().unwrap_or(host).to_lowercase();
    if host.is_empty() || !host.contains('.') {
        return Err(FetchError::InvalidUrl(format!(
            "host tidak dikenali pada URL: {url}"
        )));
    }
    let path = path.split(['?', '#']).next().unwrap_or(path).to_string();
    Ok((host, path))
}

/// Pilihan pemuatan preset: selector project di dalam paket dan
/// perilaku cache resolusi tautan share.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct LoadOptions {
    /// Nama berkas XML, nama tanpa `.xml`, atau indeks numerik,
    /// diteruskan apa adanya sebagai query `project=` ke endpoint
    /// resolusi layanan am web. Hanya berlaku untuk tautan share.
    pub project: Option<String>,
    /// Cache resolusi tautan share. Bawaan aktif dengan TTL 24 jam.
    pub cache: CacheOptions,
}

impl LoadOptions {
    pub fn with_project(project: Option<&str>) -> Self {
        Self {
            project: project.map(str::to_string),
            cache: CacheOptions::default(),
        }
    }
}

/// Muat preset dari input CLI: URL https diambil dari jaringan, selain itu
/// diperlakukan sebagai berkas XML lokal.
pub fn load_preset(input: &str) -> Result<FetchedPreset, FetchError> {
    load_preset_with_project(input, None)
}

/// Seperti `load_preset`, dengan pilihan project di dalam paket.
/// Pilihan ini hanya berlaku untuk tautan share (termasuk tautan pendek
/// dan payload QR berisi tautan share); input lain menolaknya dengan
/// error jelas, bukan mengabaikannya.
pub fn load_preset_with_project(
    input: &str,
    project: Option<&str>,
) -> Result<FetchedPreset, FetchError> {
    load_preset_with_options(input, &LoadOptions::with_project(project))
}

/// Seperti `load_preset`, dengan selector project dan pilihan cache.
/// Cache hanya berlaku untuk jalur tautan share, termasuk payload QR
/// yang berisi tautan share. Berkas lokal, ZIP, XML langsung, dan URL
/// berkas langsung tidak masuk cache resolusi.
pub fn load_preset_with_options(
    input: &str,
    options: &LoadOptions,
) -> Result<FetchedPreset, FetchError> {
    let project = match options.project.as_deref() {
        Some(value) if value.trim().is_empty() => {
            return Err(FetchError::InvalidUrl(
                "pilihan --project tidak boleh kosong".to_string(),
            ))
        }
        other => other,
    };
    if input.starts_with("https://") || input.starts_with("http://") {
        fetch_preset_with_options(input, options)
    } else if is_image_path(input) {
        crate::qr::load_preset_from_qr_image_with_options(input, options)
    } else if project.is_some() {
        Err(FetchError::InvalidUrl(
            "opsi --project hanya berlaku untuk tautan share Alight Motion, bukan berkas lokal"
                .to_string(),
        ))
    } else if input.to_lowercase().ends_with(".zip") {
        let body = std::fs::read(input)
            .map_err(|error| FetchError::Parse(format!("gagal membaca paket: {error}")))?;
        let (preset, assets) = preset_from_zip(&body)?;
        Ok(FetchedPreset::plain(
            preset,
            input.to_string(),
            input.to_string(),
            assets,
            None,
        ))
    } else {
        let preset = parse_preset_file(Path::new(input))
            .map_err(|error| FetchError::Parse(error.to_string()))?;
        Ok(FetchedPreset::plain(
            preset,
            input.to_string(),
            input.to_string(),
            Vec::new(),
            None,
        ))
    }
}

fn is_image_path(input: &str) -> bool {
    let lower = input.to_lowercase();
    [".png", ".jpg", ".jpeg", ".webp"]
        .iter()
        .any(|ext| lower.ends_with(ext))
}

/// Basis layanan publik am web yang dipakai jalur tautan share.
const AM_WEB_BASE: &str = "https://am.zervida.my.id";

pub fn fetch_preset(url: &str) -> Result<FetchedPreset, FetchError> {
    fetch_preset_with_project(url, None)
}

pub fn fetch_preset_with_project(
    url: &str,
    project: Option<&str>,
) -> Result<FetchedPreset, FetchError> {
    fetch_preset_with_options(url, &LoadOptions::with_project(project))
}

/// Ambil preset dari URL dengan selector project dan cache resolusi.
/// Cache dikunci dari URL yang diberikan pengguna plus selector, jadi
/// hit cache tautan pendek juga tidak perlu mengikuti redirect lagi.
/// URL berkas langsung tidak masuk cache ini.
pub fn fetch_preset_with_options(
    url: &str,
    options: &LoadOptions,
) -> Result<FetchedPreset, FetchError> {
    let project = options.project.as_deref();
    match classify_url(url)? {
        UrlKind::SharePage => resolve_with_cache(&options.cache, url, project, || {
            fetch_via_am_web(url, url, project)
        }),
        UrlKind::ShortLink => resolve_with_cache(&options.cache, url, project, || {
            // Ikuti redirect tautan pendek sampai halaman share, lalu ambil
            // paketnya lewat layanan am web. Bila redirect ternyata menuju
            // berkas langsung, isi unduhannya ditafsirkan seperti biasa dan
            // tidak disimpan ke cache resolusi.
            let (final_url, content_type, body) = download(url)?;
            let (host, path) = split_https_url(&final_url)?;
            if host.ends_with("alightcreative.com") && parse_share_ids(&path).is_some() {
                fetch_via_am_web(url, &final_url, project)
            } else if project.is_some() {
                Err(FetchError::InvalidUrl(
                    "opsi --project hanya berlaku untuk tautan share Alight Motion, tautan ini menuju berkas langsung"
                        .to_string(),
                ))
            } else {
                preset_from_body(url, &final_url, content_type.as_deref(), &body)
            }
        }),
        UrlKind::DirectFile => {
            if project.is_some() {
                return Err(FetchError::InvalidUrl(
                    "opsi --project hanya berlaku untuk tautan share Alight Motion, bukan URL berkas langsung"
                        .to_string(),
                ));
            }
            let (final_url, content_type, body) = download(url)?;
            preset_from_body(url, &final_url, content_type.as_deref(), &body)
        }
    }
}

/// Ambil preset dari halaman share lewat endpoint publik am web.
/// Perilaku terverifikasi 24 Desember 2026: GET
/// /api/project-xml?url=<URL share terenkode> menjawab JSON berisi
/// xml proyek, packageId, projects, xmlName, dan media (nama, ukuran,
/// mime, dan URL unduhan relatif /api/link/<packageId>/media/<nama>?user=<uid>).
fn fetch_via_am_web(
    source_url: &str,
    share_url: &str,
    project: Option<&str>,
) -> Result<FetchedPreset, FetchError> {
    let api_url = project_xml_url(share_url, project);
    let (_, _, body) = download(&api_url).map_err(|error| match error {
        FetchError::HttpStatus {
            status,
            message,
            retry_after,
            ..
        } => FetchError::ServiceStatus {
            status,
            message,
            retry_after,
        },
        FetchError::Http { message, .. } => FetchError::ServiceNetwork(message),
        other => other,
    })?;
    preset_from_am_web_json(source_url, share_url, &body)
}

/// URL endpoint resolusi share link. Query `project=` hanya ditambahkan
/// bila pengguna memilih project, nilainya diteruskan apa adanya
/// (nama berkas, nama tanpa `.xml`, atau indeks numerik) sesuai
/// dokumentasi publik layanan.
fn project_xml_url(share_url: &str, project: Option<&str>) -> String {
    let mut url = format!(
        "{AM_WEB_BASE}/api/project-xml?url={}",
        percent_encode(share_url)
    );
    if let Some(project) = project {
        url.push_str("&project=");
        url.push_str(&percent_encode(project));
    }
    url
}

/// Tafsirkan respons JSON layanan am web menjadi preset dan daftar aset.
pub fn preset_from_am_web_json(
    source_url: &str,
    share_url: &str,
    body: &[u8],
) -> Result<FetchedPreset, FetchError> {
    let value: serde_json::Value = serde_json::from_slice(body).map_err(|error| {
        FetchError::Service(format!("respons bukan JSON yang dikenali: {error}"))
    })?;
    if let Some(message) = value
        .get("error")
        .and_then(|error| error.as_str())
        .filter(|message| !message.is_empty())
    {
        return Err(FetchError::Service(message.to_string()));
    }
    let xml = value
        .get("xml")
        .and_then(|xml| xml.as_str())
        .ok_or_else(|| FetchError::Service("respons tidak memuat XML proyek".to_string()))?;
    let preset = parse_preset_xml(xml).map_err(|error| FetchError::Parse(error.to_string()))?;
    let assets = value
        .get("media")
        .and_then(|media| media.as_array())
        .map(|items| {
            items
                .iter()
                .filter_map(|item| {
                    Some(PackageAsset {
                        name: item.get("name")?.as_str()?.to_string(),
                        size_bytes: item.get("size").and_then(|size| size.as_u64()).unwrap_or(0),
                        mime_type: item
                            .get("mime")
                            .and_then(|v| v.as_str())
                            .map(str::to_string),
                        url: item.get("url").and_then(|v| v.as_str()).map(str::to_string),
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    let projects = parse_project_choices(value.get("projects"))
        .or_else(|| parse_project_choices(value.get("meta").and_then(|m| m.get("projects"))))
        .unwrap_or_default();
    let meta = value.get("meta").and_then(|meta| {
        let text = |key: &str| {
            meta.get(key)
                .and_then(|v| v.as_str())
                .filter(|v| !v.is_empty())
                .map(str::to_string)
        };
        let meta = PackageMeta {
            title: text("title"),
            description: text("description"),
            thumb: text("thumb"),
        };
        if meta.title.is_none() && meta.description.is_none() && meta.thumb.is_none() {
            None
        } else {
            Some(meta)
        }
    });
    Ok(FetchedPreset {
        preset,
        source_url: source_url.to_string(),
        final_url: share_url.to_string(),
        assets,
        xml: Some(xml.to_string()),
        package_id: value
            .get("packageId")
            .and_then(|v| v.as_str())
            .filter(|v| !v.is_empty())
            .map(str::to_string),
        xml_name: value
            .get("xmlName")
            .and_then(|v| v.as_str())
            .filter(|v| !v.is_empty())
            .map(str::to_string),
        projects,
        meta,
        resolution: Some(ResolutionSource::Fresh { cache_note: None }),
    })
}

/// Daftar `projects` respons layanan: entri `{ name, title, characters }`.
/// Entri tanpa nama dilewati, field lain boleh kosong.
fn parse_project_choices(value: Option<&serde_json::Value>) -> Option<Vec<ProjectChoice>> {
    let items = value?.as_array()?;
    Some(
        items
            .iter()
            .filter_map(|item| {
                Some(ProjectChoice {
                    name: item.get("name")?.as_str()?.to_string(),
                    title: item
                        .get("title")
                        .and_then(|v| v.as_str())
                        .filter(|v| !v.is_empty())
                        .map(str::to_string),
                    characters: item.get("characters").and_then(|v| v.as_u64()),
                })
            })
            .collect(),
    )
}

fn percent_encode(text: &str) -> String {
    let mut encoded = String::with_capacity(text.len());
    for byte in text.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                encoded.push(byte as char)
            }
            _ => encoded.push_str(&format!("%{byte:02X}")),
        }
    }
    encoded
}

pub(crate) fn download(url: &str) -> Result<(String, Option<String>, Vec<u8>), FetchError> {
    let agent = ureq::AgentBuilder::new().try_proxy_from_env(true).build();
    let response = agent
        .get(url)
        .set("User-Agent", "amrender-rs/0.1 (preset inspect)")
        .call()
        .map_err(|error| match error {
            ureq::Error::Status(code, response) => {
                let retry_after = response.header("retry-after").map(str::to_string);
                let mut body = Vec::new();
                let _ = response
                    .into_reader()
                    .take(64 * 1024 + 1)
                    .read_to_end(&mut body);
                http_status_error(url, code, retry_after, &body)
            }
            ureq::Error::Transport(transport) => FetchError::Http {
                url: url.to_string(),
                message: transport.to_string(),
            },
        })?;
    let final_url = response.get_url().to_string();
    let content_type = response.header("content-type").map(str::to_string);
    let mut body = Vec::new();
    response
        .into_reader()
        .take(MAX_DOWNLOAD_BYTES + 1)
        .read_to_end(&mut body)
        .map_err(|error| FetchError::Http {
            url: url.to_string(),
            message: error.to_string(),
        })?;
    if body.len() as u64 > MAX_DOWNLOAD_BYTES {
        return Err(FetchError::UnknownPackage(format!(
            "unduhan melebihi batas {} MB",
            MAX_DOWNLOAD_BYTES / (1024 * 1024)
        )));
    }
    Ok((final_url, content_type, body))
}

/// Bangun error terstruktur dari respons HTTP gagal: pesan diambil dari
/// body JSON `{ error }` bila ada, selain itu cuplikan teks body, dan
/// header `Retry-After` diteruskan apa adanya.
fn http_status_error(
    url: &str,
    status: u16,
    retry_after: Option<String>,
    body: &[u8],
) -> FetchError {
    FetchError::HttpStatus {
        url: url.to_string(),
        status,
        message: error_message_from_body(body)
            .unwrap_or_else(|| format!("server menjawab HTTP {status} tanpa keterangan")),
        retry_after,
    }
}

fn error_message_from_body(body: &[u8]) -> Option<String> {
    if let Ok(value) = serde_json::from_slice::<serde_json::Value>(body) {
        if let Some(message) = value
            .get("error")
            .and_then(|error| error.as_str())
            .filter(|message| !message.trim().is_empty())
        {
            return Some(message.trim().to_string());
        }
    }
    let text = String::from_utf8_lossy(body);
    let text = text.trim();
    if text.is_empty() {
        return None;
    }
    let mut snippet: String = text.chars().take(300).collect();
    if text.chars().count() > 300 {
        snippet.push_str("...");
    }
    Some(snippet)
}

/// Tafsirkan isi unduhan: ZIP paket, XML langsung, atau halaman share HTML.
pub fn preset_from_body(
    source_url: &str,
    final_url: &str,
    content_type: Option<&str>,
    body: &[u8],
) -> Result<FetchedPreset, FetchError> {
    if body.starts_with(b"PK\x03\x04") {
        let (preset, assets) = preset_from_zip(body)?;
        return Ok(FetchedPreset::plain(
            preset,
            source_url.to_string(),
            final_url.to_string(),
            assets,
            None,
        ));
    }

    let text = String::from_utf8_lossy(body);
    let trimmed = text.trim_start();
    if trimmed.starts_with("<?xml") || trimmed.starts_with("<scene") {
        let preset =
            parse_preset_xml(&text).map_err(|error| FetchError::Parse(error.to_string()))?;
        return Ok(FetchedPreset::plain(
            preset,
            source_url.to_string(),
            final_url.to_string(),
            Vec::new(),
            Some(text.into_owned()),
        ));
    }

    let looks_html = trimmed.starts_with("<!DOCTYPE") || trimmed.starts_with("<html");
    if looks_html {
        return preset_from_share_html(source_url, final_url, &text);
    }

    Err(FetchError::UnknownPackage(format!(
        "isi unduhan dari {final_url} bukan ZIP paket, XML preset, atau halaman share \
         (content-type: {})",
        content_type.unwrap_or("tidak diketahui")
    )))
}

/// Ekstrak XML proyek dan daftar aset dari paket ZIP di memori.
pub fn preset_from_zip(body: &[u8]) -> Result<(Preset, Vec<PackageAsset>), FetchError> {
    let mut archive = zip::ZipArchive::new(Cursor::new(body)).map_err(|error| {
        FetchError::UnknownPackage(format!("berkas ZIP tidak bisa dibuka: {error}"))
    })?;

    let mut assets = Vec::new();
    let mut xml_candidates: Vec<(String, String)> = Vec::new();
    for index in 0..archive.len() {
        let mut entry = archive.by_index(index).map_err(|error| {
            FetchError::UnknownPackage(format!("entri ZIP tidak bisa dibaca: {error}"))
        })?;
        if entry.is_dir() {
            continue;
        }
        assets.push(PackageAsset {
            name: entry.name().to_string(),
            size_bytes: entry.size(),
            mime_type: None,
            url: None,
        });
        if entry.name().to_lowercase().ends_with(".xml") {
            let mut xml = String::new();
            entry.read_to_string(&mut xml).map_err(|error| {
                FetchError::UnknownPackage(format!("XML di dalam paket tidak terbaca: {error}"))
            })?;
            xml_candidates.push((entry.name().to_string(), xml));
        }
    }

    if assets.is_empty() {
        return Err(FetchError::UnknownPackage("paket ZIP kosong".to_string()));
    }

    // Utamakan project.xml, lalu XML pertama yang root-nya scene.
    xml_candidates.sort_by_key(|(name, _)| {
        if name.to_lowercase().ends_with("project.xml") {
            0
        } else {
            1
        }
    });
    for (_, xml) in &xml_candidates {
        if let Ok(preset) = parse_preset_xml(xml) {
            return Ok((preset, assets));
        }
    }

    Err(FetchError::UnknownPackage(
        "tidak ada XML proyek Alight Motion di dalam paket ZIP".to_string(),
    ))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShareMetadata {
    pub title: String,
    pub description: String,
    /// URL objek metadata paket yang diturunkan dari URL thumbnail publik
    /// pada halaman share, bila ada.
    pub meta_url: Option<String>,
}

pub fn parse_share_html(html: &str) -> ShareMetadata {
    ShareMetadata {
        title: og_content(html, "og:title").unwrap_or_else(|| "tanpa judul".to_string()),
        description: og_content(html, "og:description")
            .unwrap_or_else(|| "tanpa keterangan".to_string()),
        meta_url: derive_meta_url(html),
    }
}

fn og_content(html: &str, property: &str) -> Option<String> {
    let needle = format!("property=\"{property}\"");
    let start = html.find(&needle)?;
    let rest = &html[start..];
    let content_start = rest.find("content=\"")? + "content=\"".len();
    let rest = &rest[content_start..];
    let end = rest.find('"')?;
    Some(decode_html_entities(&rest[..end]))
}

fn decode_html_entities(text: &str) -> String {
    text.replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
}

/// URL thumbnail publik berbentuk ...%2Fthumb-small.jpg?alt=media&token=...
/// Objek metadata paket berada di prefix yang sama dengan nama meta.json.
fn derive_meta_url(html: &str) -> Option<String> {
    let marker = "firebasestorage.googleapis.com";
    let start = html.find(marker)?;
    let rest = &html[start..];
    let end = rest.find(['"', '\'', '<', ' ']).unwrap_or(rest.len());
    let thumb_url = decode_html_entities(&rest[..end]);
    let base = thumb_url.split('?').next()?;
    for thumb in ["thumb-small.jpg", "thumb-med.jpg", "thumb-tiny.jpg"] {
        if let Some(prefix) = base.strip_suffix(thumb) {
            return Some(format!("https://{prefix}meta.json?alt=media"));
        }
    }
    None
}

fn preset_from_share_html(
    source_url: &str,
    final_url: &str,
    html: &str,
) -> Result<FetchedPreset, FetchError> {
    let metadata = parse_share_html(html);

    // Coba satu-satunya jalur publik yang ditunjukkan halaman itu sendiri:
    // objek meta.json di prefix storage yang sama dengan thumbnail.
    // Teramati pada preset nyata: server menjawab 403 tanpa autentikasi
    // aplikasi. Bila suatu saat objek itu publik dan memuat tautan unduhan,
    // tautan itu diikuti satu kali.
    if let Some(meta_url) = &metadata.meta_url {
        if let Ok((_, _, body)) = download(meta_url) {
            if body.starts_with(b"PK\x03\x04") || body.starts_with(b"<?xml") {
                return preset_from_body(source_url, meta_url, None, &body);
            }
            let text = String::from_utf8_lossy(&body);
            if let Some(link) = extract_https_url(&text) {
                let (link_final, content_type, link_body) = download(&link)?;
                return preset_from_body(
                    source_url,
                    &link_final,
                    content_type.as_deref(),
                    &link_body,
                );
            }
        }
    }

    let _ = final_url;
    Err(FetchError::SharePackageNotPublic {
        title: metadata.title,
        description: metadata.description,
    })
}

fn extract_https_url(text: &str) -> Option<String> {
    let start = text.find("https://")?;
    let rest = &text[start..];
    let end = rest
        .find(['"', '\'', '<', '>', ' ', '\n', '\r', '\t'])
        .unwrap_or(rest.len());
    Some(decode_html_entities(&rest[..end]))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn classifies_alight_urls() {
        assert_eq!(
            classify_url("https://alight.link/kodepreset123").unwrap(),
            UrlKind::ShortLink
        );
        assert_eq!(
            classify_url("https://alightcreative.com/am/share/u/abc123/p/def456-7890").unwrap(),
            UrlKind::SharePage
        );
        assert_eq!(
            classify_url("https://example.com/preset.zip").unwrap(),
            UrlKind::DirectFile
        );
    }

    #[test]
    fn rejects_invalid_urls() {
        assert!(classify_url("http://alight.link/abc").is_err());
        assert!(classify_url("https://alight.link/").is_err());
        assert!(classify_url("https://alightcreative.com/tentang").is_err());
        assert!(classify_url("bukan url").is_err());
    }

    #[test]
    fn parses_share_ids() {
        assert_eq!(
            parse_share_ids("/am/share/u/uid123/p/pid456-abcdef"),
            Some(("uid123".to_string(), "pid456-abcdef".to_string()))
        );
        assert_eq!(parse_share_ids("/am/share/u/uid123"), None);
    }

    #[test]
    fn parses_share_html_metadata() {
        let html = r#"<html><head>
            <meta property="og:title" content="Judul &amp; Tes" />
            <meta property="og:description" content="This Alight Motion package contains 1 project, total 596.6 kb." />
            <meta property="og:image" content="https://firebasestorage.googleapis.com/v0/b/bucket/o/share%2Fu%2Fx%2Fp%2Fy%2Fthumb-small.jpg?alt=media&amp;token=rahasia" />
            </head></html>"#;
        let metadata = parse_share_html(html);
        assert_eq!(metadata.title, "Judul & Tes");
        assert!(metadata.description.contains("596.6 kb"));
        assert_eq!(
            metadata.meta_url.as_deref(),
            Some(
                "https://firebasestorage.googleapis.com/v0/b/bucket/o/share%2Fu%2Fx%2Fp%2Fy%2Fmeta.json?alt=media"
            )
        );
    }

    fn synthetic_zip() -> Vec<u8> {
        let xml = include_str!("../fixtures/synthetic-preset.xml");
        let mut buffer = Cursor::new(Vec::new());
        {
            let mut writer = zip::ZipWriter::new(&mut buffer);
            let options = zip::write::SimpleFileOptions::default();
            writer.start_file("project.xml", options).unwrap();
            writer.write_all(xml.as_bytes()).unwrap();
            writer.start_file("media/foto.webp", options).unwrap();
            writer.write_all(b"webp-palsu").unwrap();
            writer.finish().unwrap();
        }
        buffer.into_inner()
    }

    #[test]
    fn extracts_preset_from_zip_package() {
        let fetched = preset_from_body(
            "https://example.com/preset.zip",
            "https://example.com/preset.zip",
            Some("application/zip"),
            &synthetic_zip(),
        )
        .unwrap();
        assert_eq!(fetched.assets.len(), 2);
        assert_eq!(fetched.assets[0].name, "project.xml");
        assert!(!fetched.preset.title.is_empty());
    }

    #[test]
    fn rejects_unknown_package_bytes() {
        let error = preset_from_body(
            "https://example.com/preset.bin",
            "https://example.com/preset.bin",
            Some("application/octet-stream"),
            b"bukan paket apa pun",
        )
        .unwrap_err();
        assert!(matches!(error, FetchError::UnknownPackage(_)));
    }

    #[test]
    fn parses_am_web_json_response() {
        let xml = include_str!("../fixtures/synthetic-preset.xml");
        let body = serde_json::json!({
            "url": "https://alightcreative.com/am/share/u/uid123/p/pid456",
            "xml": xml,
            "packageId": "pid456",
            "projects": [{"name": "project.xml", "title": "Tes", "characters": xml.len()}],
            "xmlName": "project.xml",
            "media": [
                {"name": "foto.webp", "size": 1234, "mime": "image/webp",
                 "url": "/api/link/pid456/media/foto.webp?user=uid123"},
                {"name": "lagu.mp3", "size": 5678, "mime": "audio/mpeg",
                 "url": "/api/link/pid456/media/lagu.mp3?user=uid123"}
            ]
        })
        .to_string();
        let fetched = preset_from_am_web_json(
            "https://alight.link/abc123",
            "https://alightcreative.com/am/share/u/uid123/p/pid456",
            body.as_bytes(),
        )
        .unwrap();
        assert!(!fetched.preset.title.is_empty());
        assert_eq!(fetched.assets.len(), 2);
        assert_eq!(fetched.assets[0].name, "foto.webp");
        assert_eq!(fetched.assets[1].size_bytes, 5678);
        assert_eq!(fetched.package_id.as_deref(), Some("pid456"));
        assert_eq!(fetched.xml_name.as_deref(), Some("project.xml"));
        assert_eq!(fetched.projects.len(), 1);
        assert!(fetched.meta.is_none());
    }

    #[test]
    fn am_web_error_response_is_clear_error() {
        let error = preset_from_am_web_json(
            "https://alight.link/abc123",
            "https://alightcreative.com/am/share/u/uid123/p/pid456",
            br#"{"error":"preset tidak ditemukan"}"#,
        )
        .unwrap_err();
        assert!(matches!(error, FetchError::Service(_)));
        assert!(error.to_string().contains("preset tidak ditemukan"));
    }

    #[test]
    fn am_web_response_without_xml_is_clear_error() {
        let error = preset_from_am_web_json(
            "https://alight.link/abc123",
            "https://alightcreative.com/am/share/u/uid123/p/pid456",
            br#"{"packageId":"pid456"}"#,
        )
        .unwrap_err();
        assert!(matches!(error, FetchError::Service(_)));
    }

    #[test]
    fn parses_am_web_multi_project_response() {
        // Fixture sintetis mengikuti bentuk terdokumentasi respons
        // GET /api/project-xml: url, xml, packageId, meta, projects,
        // xmlName, dan media. Project kedua yang terpilih.
        let xml = include_str!("../fixtures/synthetic-preset.xml");
        let body = serde_json::json!({
            "url": "https://alightcreative.com/am/share/u/uid123/p/pid456",
            "xml": xml,
            "packageId": "pid456",
            "meta": {
                "title": "Paket Tes",
                "description": "This Alight Motion package contains 2 projects.",
                "thumb": "https://contoh.com/thumb.jpg",
                "projects": [
                    {"name": "project.xml", "title": "Pertama", "characters": 100},
                    {"name": "kedua.xml", "title": "Kedua", "characters": xml.len()}
                ]
            },
            "projects": [
                {"name": "project.xml", "title": "Pertama", "characters": 100},
                {"name": "kedua.xml", "title": "Kedua", "characters": xml.len()}
            ],
            "xmlName": "kedua.xml",
            "media": [
                {"name": "foto.webp", "size": 1234, "mime": "image/webp",
                 "url": "/api/link/pid456/media/foto.webp?user=uid123"}
            ]
        })
        .to_string();
        let fetched = preset_from_am_web_json(
            "https://alight.link/abc123",
            "https://alightcreative.com/am/share/u/uid123/p/pid456",
            body.as_bytes(),
        )
        .unwrap();
        assert_eq!(fetched.package_id.as_deref(), Some("pid456"));
        assert_eq!(fetched.xml_name.as_deref(), Some("kedua.xml"));
        assert_eq!(fetched.projects.len(), 2);
        assert_eq!(fetched.projects[0].name, "project.xml");
        assert_eq!(fetched.projects[0].title.as_deref(), Some("Pertama"));
        assert_eq!(fetched.projects[0].characters, Some(100));
        assert_eq!(fetched.projects[1].name, "kedua.xml");
        let meta = fetched.meta.expect("metadata paket terbaca");
        assert_eq!(meta.title.as_deref(), Some("Paket Tes"));
        assert!(meta.description.unwrap().contains("2 projects"));
        assert_eq!(fetched.assets[0].mime_type.as_deref(), Some("image/webp"));
        assert!(fetched.assets[0].url.as_deref().unwrap().contains("pid456"));
    }

    #[test]
    fn project_selection_is_forwarded_as_query() {
        let share = "https://alightcreative.com/am/share/u/uid123/p/pid456";
        // Tanpa pilihan, URL sama seperti perilaku lama.
        assert_eq!(
            project_xml_url(share, None),
            "https://am.zervida.my.id/api/project-xml?url=https%3A%2F%2Falightcreative.com%2Fam%2Fshare%2Fu%2Fuid123%2Fp%2Fpid456"
        );
        // Nama berkas, nama tanpa .xml, dan indeks numerik diteruskan
        // apa adanya sebagai query project=.
        for selector in ["kedua.xml", "kedua", "1"] {
            let url = project_xml_url(share, Some(selector));
            assert!(
                url.ends_with(&format!("&project={selector}")),
                "selector {selector} tidak diteruskan: {url}"
            );
        }
        // Selector dengan karakter khusus terenkode.
        assert!(project_xml_url(share, Some("project saya.xml"))
            .ends_with("&project=project%20saya.xml"));
    }

    #[test]
    fn project_option_rejected_for_local_input() {
        let error =
            load_preset_with_project("fixtures/synthetic-preset.xml", Some("kedua")).unwrap_err();
        assert!(error.to_string().contains("--project"));
        let error =
            fetch_preset_with_project("https://example.com/preset.zip", Some("1")).unwrap_err();
        assert!(error.to_string().contains("--project"));
    }

    #[test]
    fn http_error_body_and_retry_after_are_reported() {
        // 429 dengan body JSON { error } dan Retry-After.
        let error = http_status_error(
            "https://am.zervida.my.id/api/project-xml",
            429,
            Some("30".to_string()),
            br#"{"error":"too many requests"}"#,
        );
        match &error {
            FetchError::HttpStatus {
                status,
                message,
                retry_after,
                ..
            } => {
                assert_eq!(*status, 429);
                assert_eq!(message, "too many requests");
                assert_eq!(retry_after.as_deref(), Some("30"));
            }
            other => panic!("error tidak terduga: {other}"),
        }
        let text = error.to_string();
        assert!(text.contains("rate limit"), "{text}");
        assert!(text.contains("60 permintaan per menit"), "{text}");
        assert!(text.contains("Retry-After"), "{text}");
        assert!(text.contains("30"), "{text}");
    }

    #[test]
    fn http_error_messages_differ_by_status() {
        let cases = [
            (400, "tidak valid"),
            (404, "tidak menemukan"),
            (502, "gangguan"),
            (503, "gangguan"),
            (504, "gangguan"),
        ];
        for (status, needle) in cases {
            let error = http_status_error(
                "https://am.zervida.my.id/api/project-xml",
                status,
                None,
                br#"{"error":"keterangan layanan"}"#,
            );
            let text = error.to_string();
            assert!(text.contains(needle), "HTTP {status}: {text}");
            assert!(text.contains("keterangan layanan"), "HTTP {status}: {text}");
            assert!(text.contains(&status.to_string()), "HTTP {status}: {text}");
        }
        // Body bukan JSON: cuplikan teksnya yang dilaporkan.
        let error = http_status_error("https://contoh.com/x", 404, None, b"tidak ada di sini");
        assert!(error.to_string().contains("tidak ada di sini"));
        // Body kosong: tetap ada keterangan statusnya.
        let error = http_status_error("https://contoh.com/x", 500, None, b"");
        assert!(error.to_string().contains("HTTP 500"));
    }

    #[test]
    fn service_status_display_names_am_web() {
        let error = FetchError::ServiceStatus {
            status: 429,
            message: "too many requests".to_string(),
            retry_after: Some("60".to_string()),
        };
        let text = error.to_string();
        assert!(text.contains("layanan am web"), "{text}");
        assert!(text.contains("rate limit"), "{text}");
    }

    #[test]
    fn percent_encodes_share_url() {
        assert_eq!(
            percent_encode("https://alightcreative.com/am/share/u/a/p/b"),
            "https%3A%2F%2Falightcreative.com%2Fam%2Fshare%2Fu%2Fa%2Fp%2Fb"
        );
    }

    #[test]
    fn share_html_without_public_package_is_clear_error() {
        // Tanpa URL thumbnail, tidak ada jalur publik yang dicoba, jadi
        // hasilnya langsung error yang menjelaskan batasnya. Test ini
        // offline karena meta_url kosong.
        let html = r#"<!DOCTYPE html><html><head>
            <meta property="og:title" content="Preset Tes" />
            <meta property="og:description" content="1 project, total 10 kb." />
            </head><body>Import Package</body></html>"#;
        let error = preset_from_body(
            "https://alight.link/abc123",
            "https://alightcreative.com/am/share/u/x/p/y",
            Some("text/html"),
            html.as_bytes(),
        )
        .unwrap_err();
        match error {
            FetchError::SharePackageNotPublic { title, .. } => {
                assert_eq!(title, "Preset Tes");
            }
            other => panic!("error tidak terduga: {other}"),
        }
    }
}

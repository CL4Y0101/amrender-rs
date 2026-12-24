//! Pembaca gambar QR sebagai pintu masuk preset.
//!
//! Yang terverifikasi tahap ini: gambar PNG/JPG/WebP bisa didekode,
//! payload teks QR dikenali bentuknya, lalu disambungkan ke jalur inspect
//! yang sudah ada. Format payload QR 5MB Alight Motion yang sebenarnya
//! BELUM terverifikasi karena belum ada contoh gambar QR nyata di
//! workspace. Karena itu modul ini hanya menangani bentuk payload generik
//! yang masuk akal dan melaporkan sisanya sebagai tidak dikenali, tanpa
//! mengarang format khusus Alight Motion:
//! - URL https (termasuk alight.link) diteruskan ke pengambil URL.
//! - Teks XML preset langsung diparse.
//! - Teks base64 yang isinya ZIP paket atau XML preset diekstrak.
//! Payload lain berhenti dengan error jelas yang memuat cuplikan payload,
//! supaya contoh QR nyata dari pengguna bisa dipakai memetakan formatnya.

use crate::fetch::{
    fetch_preset_with_options, preset_from_body, FetchError, FetchedPreset, LoadOptions,
};
use crate::parser::parse_preset_xml;
use std::fmt;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum QrError {
    NotImage(String),
    NoQrFound,
    UnknownPayload(String),
}

impl fmt::Display for QrError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotImage(message) => {
                write!(f, "berkas bukan gambar yang bisa dibaca: {message}")
            }
            Self::NoQrFound => write!(
                f,
                "tidak ada kode QR yang terbaca pada gambar ini. \
                 Pastikan gambar QR utuh, tidak terpotong, dan cukup tajam."
            ),
            Self::UnknownPayload(preview) => write!(
                f,
                "payload QR tidak dikenali sebagai URL https, XML preset, atau base64 paket. \
                 Cuplikan payload: {preview}. \
                 Format QR 5MB Alight Motion belum terverifikasi, kirim contoh gambar QR \
                 nyata ini untuk pemetaan format berikutnya."
            ),
        }
    }
}

impl std::error::Error for QrError {}

/// Dekode payload teks QR pertama yang terbaca dari byte gambar.
pub fn decode_qr_image(bytes: &[u8]) -> Result<String, QrError> {
    let image =
        image::load_from_memory(bytes).map_err(|error| QrError::NotImage(error.to_string()))?;
    let gray = image.to_luma8();
    let mut prepared = rqrr::PreparedImage::prepare(gray);
    let grids = prepared.detect_grids();
    for grid in grids {
        if let Ok((_meta, content)) = grid.decode() {
            if !content.trim().is_empty() {
                return Ok(content);
            }
        }
    }
    Err(QrError::NoQrFound)
}

/// Bentuk payload QR yang dikenali modul ini.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum QrPayload {
    Url(String),
    Xml(String),
    Base64Package(Vec<u8>),
    Unknown(String),
}

pub fn classify_payload(payload: &str) -> QrPayload {
    let trimmed = payload.trim();
    if trimmed.starts_with("https://") {
        return QrPayload::Url(trimmed.to_string());
    }
    if trimmed.starts_with("<?xml") || trimmed.starts_with("<scene") {
        return QrPayload::Xml(trimmed.to_string());
    }
    if let Some(bytes) = decode_base64(trimmed) {
        if bytes.starts_with(b"PK\x03\x04")
            || bytes.starts_with(b"<?xml")
            || bytes.starts_with(b"<scene")
        {
            return QrPayload::Base64Package(bytes);
        }
    }
    QrPayload::Unknown(trimmed.to_string())
}

/// Sambungkan payload QR ke jalur inspect yang sudah ada.
pub fn preset_from_qr_payload(payload: &str, source: &str) -> Result<FetchedPreset, FetchError> {
    preset_from_qr_payload_with_project(payload, source, None)
}

pub fn preset_from_qr_payload_with_project(
    payload: &str,
    source: &str,
    project: Option<&str>,
) -> Result<FetchedPreset, FetchError> {
    preset_from_qr_payload_with_options(payload, source, &LoadOptions::with_project(project))
}

/// Seperti `preset_from_qr_payload_with_project`, dengan pilihan cache.
/// Payload berisi tautan share ikut cache resolusi, payload XML dan
/// paket langsung tidak.
pub fn preset_from_qr_payload_with_options(
    payload: &str,
    source: &str,
    options: &LoadOptions,
) -> Result<FetchedPreset, FetchError> {
    let project = options.project.as_deref();
    match classify_payload(payload) {
        QrPayload::Url(url) => fetch_preset_with_options(&url, options),
        QrPayload::Xml(xml) => {
            let preset =
                parse_preset_xml(&xml).map_err(|error| FetchError::Parse(error.to_string()))?;
            if project.is_some() {
                return Err(FetchError::InvalidUrl(
                    "opsi --project hanya berlaku untuk tautan share Alight Motion, \
                     payload QR ini berisi XML langsung"
                        .to_string(),
                ));
            }
            Ok(FetchedPreset::plain(
                preset,
                source.to_string(),
                source.to_string(),
                Vec::new(),
                Some(xml),
            ))
        }
        QrPayload::Base64Package(bytes) => {
            if project.is_some() {
                return Err(FetchError::InvalidUrl(
                    "opsi --project hanya berlaku untuk tautan share Alight Motion, \
                     payload QR ini berisi paket langsung"
                        .to_string(),
                ));
            }
            preset_from_body(source, source, None, &bytes)
        }
        QrPayload::Unknown(text) => Err(FetchError::Qr(
            QrError::UnknownPayload(preview(&text)).to_string(),
        )),
    }
}

/// Baca berkas gambar QR lalu inspeksi preset di dalamnya.
pub fn load_preset_from_qr_image(path: &str) -> Result<FetchedPreset, FetchError> {
    load_preset_from_qr_image_with_project(path, None)
}

pub fn load_preset_from_qr_image_with_project(
    path: &str,
    project: Option<&str>,
) -> Result<FetchedPreset, FetchError> {
    load_preset_from_qr_image_with_options(path, &LoadOptions::with_project(project))
}

pub fn load_preset_from_qr_image_with_options(
    path: &str,
    options: &LoadOptions,
) -> Result<FetchedPreset, FetchError> {
    let bytes = std::fs::read(path)
        .map_err(|error| FetchError::Parse(format!("gagal membaca gambar QR: {error}")))?;
    let payload = decode_qr_image(&bytes).map_err(|error| FetchError::Qr(error.to_string()))?;
    preset_from_qr_payload_with_options(&payload, path, options)
}

fn preview(text: &str) -> String {
    let mut out: String = text.chars().take(80).collect();
    if text.chars().count() > 80 {
        out.push_str("...");
    }
    out
}

/// Dekoder base64 standar kecil, cukup untuk payload paket. Mengembalikan
/// None bila teks bukan base64 yang valid.
fn decode_base64(text: &str) -> Option<Vec<u8>> {
    let clean: Vec<u8> = text
        .bytes()
        .filter(|byte| !byte.is_ascii_whitespace())
        .collect();
    if clean.len() < 8 || clean.len() % 4 != 0 {
        return None;
    }
    let value = |byte: u8| -> Option<u32> {
        match byte {
            b'A'..=b'Z' => Some(u32::from(byte - b'A')),
            b'a'..=b'z' => Some(u32::from(byte - b'a') + 26),
            b'0'..=b'9' => Some(u32::from(byte - b'0') + 52),
            b'+' => Some(62),
            b'/' => Some(63),
            _ => None,
        }
    };
    let mut out = Vec::with_capacity(clean.len() / 4 * 3);
    for chunk in clean.chunks_exact(4) {
        let padding = chunk.iter().filter(|&&byte| byte == b'=').count();
        if padding > 2 {
            return None;
        }
        let mut acc: u32 = 0;
        for (index, &byte) in chunk.iter().enumerate() {
            let digit = if byte == b'=' {
                if index < 2 {
                    return None;
                }
                0
            } else {
                value(byte)?
            };
            acc = (acc << 6) | digit;
        }
        out.push((acc >> 16) as u8);
        if padding < 2 {
            out.push((acc >> 8) as u8);
        }
        if padding < 1 {
            out.push(acc as u8);
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    const XML_PAYLOAD: &str = "<scene title=\"Preset QR Sintetis\" width=\"1080\" \
        height=\"1920\" totalTime=\"10000\" fps=\"30\"></scene>";

    fn qr_png_bytes(payload: &str) -> Vec<u8> {
        let code = qrcode::QrCode::new(payload.as_bytes()).unwrap();
        let image = code
            .render::<image::Luma<u8>>()
            .min_dimensions(512, 512)
            .build();
        let mut bytes = Cursor::new(Vec::new());
        image.write_to(&mut bytes, image::ImageFormat::Png).unwrap();
        bytes.into_inner()
    }

    #[test]
    fn decodes_synthetic_qr_and_inspects_xml_payload() {
        let bytes = qr_png_bytes(XML_PAYLOAD);
        let payload = decode_qr_image(&bytes).unwrap();
        assert_eq!(payload, XML_PAYLOAD);
        let fetched = preset_from_qr_payload(&payload, "fixture-qr.png").unwrap();
        assert_eq!(fetched.preset.title, "Preset QR Sintetis");
        assert_eq!(fetched.preset.width, 1080);
        assert_eq!(fetched.preset.fps, 30);
    }

    #[test]
    fn classifies_url_and_unknown_payloads() {
        assert_eq!(
            classify_payload("https://alight.link/abc123"),
            QrPayload::Url("https://alight.link/abc123".to_string())
        );
        assert!(matches!(
            classify_payload("halo dunia bukan preset"),
            QrPayload::Unknown(_)
        ));
    }

    #[test]
    fn unknown_payload_is_clear_error() {
        let error = preset_from_qr_payload("halo dunia", "qr.png").unwrap_err();
        assert!(matches!(error, FetchError::Qr(_)));
        assert!(error.to_string().contains("belum terverifikasi"));
    }

    #[test]
    fn image_without_qr_is_clear_error() {
        let blank = image::GrayImage::from_pixel(64, 64, image::Luma([255u8]));
        let mut bytes = Cursor::new(Vec::new());
        blank.write_to(&mut bytes, image::ImageFormat::Png).unwrap();
        assert_eq!(
            decode_qr_image(&bytes.into_inner()),
            Err(QrError::NoQrFound)
        );
    }

    #[test]
    fn non_image_bytes_are_clear_error() {
        assert!(matches!(
            decode_qr_image(b"ini bukan gambar sama sekali"),
            Err(QrError::NotImage(_))
        ));
    }
}

//! Folder kerja preset: unduh aset, manifest, ganti slot, frame statis.
//!
//! Batas tahap ini: frame statis hanya komposit gambar pertama (pengganti
//! slot pertama bila ada, selain itu aset slot pertama) dengan crop tengah
//! mengikuti rasio preset. Ini fondasi pipa gambar, bukan renderer Alight
//! Motion: transformasi, keyframe, efek, teks, dan blending belum ditiru.

use crate::cache::{read_asset_cache, write_asset_cache, CacheOptions};
use crate::fetch::{download, FetchedPreset};
use serde_json::{json, Value};
use std::collections::HashSet;
use std::path::{Path, PathBuf};

pub const MAX_ASSET_BYTES: u64 = 64 * 1024 * 1024;
pub const MAX_TOTAL_BYTES: u64 = 256 * 1024 * 1024;
const AM_WEB_BASE: &str = "https://am.zervida.my.id";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AssetReport {
    pub name: String,
    pub file: Option<String>,
    pub size_bytes: u64,
    pub ok: bool,
    pub error: Option<String>,
    /// Byte aset diambil dari cache aset, bukan diunduh ulang.
    pub from_cache: bool,
}

#[derive(Debug)]
pub struct PrepareReport {
    pub workdir: PathBuf,
    pub manifest_path: PathBuf,
    pub assets: Vec<AssetReport>,
}

/// Nama berkas aman: hanya basename, karakter di luar alfanumerik dan
/// titik, strip, garis bawah diganti garis bawah. Nama kosong atau titik
/// saja menjadi "aset".
pub fn safe_filename(name: &str) -> String {
    let base = name.rsplit(['/', '\\']).next().unwrap_or(name);
    let cleaned: String = base
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_') {
                c
            } else {
                '_'
            }
        })
        .collect();
    let trimmed = cleaned.trim_matches('.');
    if trimmed.is_empty() {
        "aset".to_string()
    } else {
        trimmed.to_string()
    }
}

fn unique_name(name: &str, used: &mut HashSet<String>) -> String {
    let safe = safe_filename(name);
    if used.insert(safe.clone()) {
        return safe;
    }
    let (stem, ext) = match safe.rsplit_once('.') {
        Some((stem, ext)) if !stem.is_empty() => (stem.to_string(), format!(".{ext}")),
        _ => (safe.clone(), String::new()),
    };
    for n in 2.. {
        let candidate = format!("{stem}-{n}{ext}");
        if used.insert(candidate.clone()) {
            return candidate;
        }
    }
    unreachable!()
}

fn resolve_asset_url(url: &str) -> Option<String> {
    if url.starts_with("https://") {
        Some(url.to_string())
    } else if url.starts_with('/') {
        Some(format!("{AM_WEB_BASE}{url}"))
    } else {
        None
    }
}

fn slot_asset_file(slot_uri: &str, assets: &[AssetReport]) -> Option<String> {
    let base = slot_uri.rsplit(['/', ':', '\\']).next().unwrap_or(slot_uri);
    assets
        .iter()
        .find(|a| a.ok && safe_filename(&a.name) == safe_filename(base))
        .and_then(|a| a.file.clone())
}

/// Unduh aset paket ke <workdir>/assets, tulis project.xml bila ada, dan
/// manifest.json. Aset tanpa URL unduhan atau yang gagal dicatat di laporan
/// dan manifest, tidak menghentikan aset lain.
pub fn prepare(fetched: &FetchedPreset, workdir: &Path) -> Result<PrepareReport, String> {
    prepare_with_cache(fetched, workdir, &CacheOptions::disabled())
}

/// Seperti `prepare`, dengan cache byte aset. Aset yang sudah pernah
/// diunduh untuk package_id, nama, dan ukuran yang sama disalin dari
/// cache alih-alih diunduh ulang, dan ditandai `from_cache` di laporan
/// serta manifest. `--refresh` melewati bacaan cache aset tetapi tetap
/// memperbaruinya, `--no-cache` mematikan baca dan tulis cache aset.
pub fn prepare_with_cache(
    fetched: &FetchedPreset,
    workdir: &Path,
    cache: &CacheOptions,
) -> Result<PrepareReport, String> {
    let cache_dir = if cache.enabled {
        Some(cache.resolve_dir())
    } else {
        None
    };
    let assets_dir = workdir.join("assets");
    std::fs::create_dir_all(&assets_dir).map_err(|e| format!("gagal membuat folder kerja: {e}"))?;
    if let Some(xml) = &fetched.xml {
        std::fs::write(workdir.join("project.xml"), xml)
            .map_err(|e| format!("gagal menulis project.xml: {e}"))?;
    }

    let mut used = HashSet::new();
    let mut total: u64 = 0;
    let mut reports = Vec::new();
    for asset in &fetched.assets {
        let fail = |error: String| AssetReport {
            name: asset.name.clone(),
            file: None,
            size_bytes: asset.size_bytes,
            ok: false,
            error: Some(error),
            from_cache: false,
        };
        if asset.size_bytes > MAX_ASSET_BYTES {
            reports.push(fail(format!(
                "melebihi batas {} MB per aset",
                MAX_ASSET_BYTES / (1024 * 1024)
            )));
            continue;
        }
        if total + asset.size_bytes > MAX_TOTAL_BYTES {
            reports.push(fail("melebihi batas total unduhan".to_string()));
            continue;
        }
        // Cache aset dulu: package_id, nama, dan ukuran harus sama persis.
        let cached_body = if cache.refresh {
            None
        } else {
            match (&cache_dir, &fetched.package_id) {
                (Some(dir), Some(package_id)) => {
                    read_asset_cache(dir, package_id, &asset.name, asset.size_bytes)
                }
                _ => None,
            }
        };
        let obtained: Result<(Vec<u8>, bool), String> = match cached_body {
            Some(body) => Ok((body, true)),
            None => match asset.url.as_deref().and_then(resolve_asset_url) {
                None => Err("tidak ada URL unduhan untuk aset ini".to_string()),
                Some(url) => download(&url)
                    .map(|(_, _, body)| (body, false))
                    .map_err(|e| e.to_string()),
            },
        };
        match obtained {
            Ok((body, from_cache)) => {
                if body.len() as u64 > MAX_ASSET_BYTES {
                    reports.push(fail("isi unduhan melebihi batas per aset".to_string()));
                    continue;
                }
                if total + body.len() as u64 > MAX_TOTAL_BYTES {
                    reports.push(fail("melebihi batas total unduhan".to_string()));
                    continue;
                }
                let file = unique_name(&asset.name, &mut used);
                match std::fs::write(assets_dir.join(&file), &body) {
                    Ok(()) => {
                        total += body.len() as u64;
                        if !from_cache {
                            if let (Some(dir), Some(package_id)) = (&cache_dir, &fetched.package_id)
                            {
                                // Gagal menulis cache aset tidak menggagalkan
                                // prepare, asetnya sudah ada di folder kerja.
                                let _ = write_asset_cache(
                                    dir,
                                    package_id,
                                    &asset.name,
                                    asset.size_bytes,
                                    &body,
                                );
                            }
                        }
                        reports.push(AssetReport {
                            name: asset.name.clone(),
                            file: Some(format!("assets/{file}")),
                            size_bytes: body.len() as u64,
                            ok: true,
                            error: None,
                            from_cache,
                        });
                    }
                    Err(e) => reports.push(fail(format!("gagal menulis berkas: {e}"))),
                }
            }
            Err(e) => reports.push(fail(e)),
        }
    }

    let preset = &fetched.preset;
    let manifest = json!({
        "version": 1,
        "title": preset.title,
        "source": fetched.source_url,
        "width": preset.width,
        "height": preset.height,
        "duration_ms": preset.duration_ms,
        "fps": preset.fps,
        "slots": preset.media_slots.iter().enumerate().map(|(i, slot)| json!({
            "index": i + 1,
            "uri": slot.uri,
            "mime_type": slot.mime_type,
            "reference_count": slot.reference_count,
            "asset_file": slot_asset_file(&slot.uri, &reports),
            "replacement": Value::Null,
        })).collect::<Vec<_>>(),
        "assets": fetched.assets.iter().zip(&reports).map(|(asset, report)| json!({
            "name": report.name,
            "file": report.file,
            "size_bytes": report.size_bytes,
            "mime_type": asset.mime_type,
            "ok": report.ok,
            "error": report.error,
            "from_cache": report.from_cache,
        })).collect::<Vec<_>>(),
        "audio_tracks": preset.audio_tracks.len(),
        "resolution": fetched.resolution.as_ref().map(|source| source.describe()),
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
    });
    let manifest_path = workdir.join("manifest.json");
    write_manifest(&manifest_path, &manifest)?;
    Ok(PrepareReport {
        workdir: workdir.to_path_buf(),
        manifest_path,
        assets: reports,
    })
}

pub fn read_manifest(workdir: &Path) -> Result<Value, String> {
    let path = workdir.join("manifest.json");
    let text = std::fs::read_to_string(&path)
        .map_err(|e| format!("manifest tidak terbaca di {}: {e}", path.display()))?;
    serde_json::from_str(&text).map_err(|e| format!("manifest bukan JSON valid: {e}"))
}

fn write_manifest(path: &Path, manifest: &Value) -> Result<(), String> {
    let text = serde_json::to_string_pretty(manifest).map_err(|e| e.to_string())?;
    std::fs::write(path, text + "\n").map_err(|e| format!("gagal menulis manifest: {e}"))
}

/// Validasi berkas adalah gambar yang bisa dibaca, kembalikan dimensinya.
pub fn validate_image(path: &Path) -> Result<(u32, u32), String> {
    let img = image::open(path).map_err(|e| {
        format!(
            "berkas bukan gambar yang bisa dibaca ({}): {e}",
            path.display()
        )
    })?;
    Ok((img.width(), img.height()))
}

/// Ganti slot (1-based) dengan gambar pengguna: validasi, salin ke
/// replacements/, catat di manifest. Mengembalikan path relatif salinan.
pub fn replace_slot(
    workdir: &Path,
    slot_index: usize,
    image_path: &Path,
) -> Result<String, String> {
    let (width, height) = validate_image(image_path)?;
    let mut manifest = read_manifest(workdir)?;
    let slots = manifest
        .get_mut("slots")
        .and_then(Value::as_array_mut)
        .ok_or("manifest tidak memuat daftar slot")?;
    if slot_index == 0 || slot_index > slots.len() {
        return Err(format!(
            "slot {slot_index} tidak ada, preset punya {} slot",
            slots.len()
        ));
    }
    let ext = image_path
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| safe_filename(&e.to_lowercase()))
        .filter(|e| !e.is_empty())
        .unwrap_or_else(|| "img".to_string());
    let dir = workdir.join("replacements");
    std::fs::create_dir_all(&dir).map_err(|e| format!("gagal membuat folder pengganti: {e}"))?;
    let file = format!("slot-{slot_index}.{ext}");
    std::fs::copy(image_path, dir.join(&file))
        .map_err(|e| format!("gagal menyalin gambar pengganti: {e}"))?;
    let relative = format!("replacements/{file}");
    slots[slot_index - 1]["replacement"] = json!({
        "file": relative,
        "source_name": image_path.file_name().map(|n| n.to_string_lossy().into_owned()),
        "width": width,
        "height": height,
    });
    write_manifest(&workdir.join("manifest.json"), &manifest)?;
    Ok(relative)
}

/// Slot yang sudah diganti menurut manifest: (indeks, berkas pengganti).
pub fn replaced_slots(manifest: &Value) -> Vec<(usize, String)> {
    manifest
        .get("slots")
        .and_then(Value::as_array)
        .map(|slots| {
            slots
                .iter()
                .filter_map(|slot| {
                    let file = slot.get("replacement")?.get("file")?.as_str()?;
                    let index = slot.get("index")?.as_u64()? as usize;
                    Some((index, file.to_string()))
                })
                .collect()
        })
        .unwrap_or_default()
}

/// Fondasi frame statis: gambar slot pertama (pengganti bila ada) di-crop
/// tengah mengikuti rasio preset lalu diskalakan ke tinggi target, di atas
/// latar hitam, disimpan PNG. Bukan hasil render Alight Motion.
pub fn render_static_frame(
    workdir: &Path,
    output: &Path,
    target_height: u32,
) -> Result<(u32, u32), String> {
    let manifest = read_manifest(workdir)?;
    let preset_w = manifest["width"].as_u64().unwrap_or(1080) as u32;
    let preset_h = manifest["height"].as_u64().unwrap_or(1920) as u32;
    let slot = manifest
        .get("slots")
        .and_then(Value::as_array)
        .and_then(|slots| slots.first())
        .ok_or("preset tidak punya slot media untuk frame statis")?;
    let relative = slot
        .get("replacement")
        .and_then(|r| r.get("file"))
        .and_then(Value::as_str)
        .or_else(|| slot.get("asset_file").and_then(Value::as_str))
        .ok_or("slot pertama tidak punya aset terunduh atau pengganti")?;
    let img = image::open(workdir.join(relative))
        .map_err(|e| format!("gambar slot pertama tidak terbaca: {e}"))?
        .to_rgb8();

    let out_h = target_height.max(2);
    let out_w = ((preset_w as f64 * out_h as f64 / preset_h.max(1) as f64).round() as u32).max(2);
    // Crop tengah mengikuti rasio output, lalu resize.
    let (iw, ih) = (img.width(), img.height());
    let target_ratio = out_w as f64 / out_h as f64;
    let (crop_w, crop_h) = if iw as f64 / ih as f64 > target_ratio {
        (((ih as f64 * target_ratio) as u32).max(1), ih)
    } else {
        (iw, ((iw as f64 / target_ratio) as u32).max(1))
    };
    let x = (iw - crop_w) / 2;
    let y = (ih - crop_h) / 2;
    let cropped = image::imageops::crop_imm(&img, x, y, crop_w, crop_h).to_image();
    let resized = image::imageops::resize(
        &cropped,
        out_w,
        out_h,
        image::imageops::FilterType::Triangle,
    );
    resized
        .save(output)
        .map_err(|e| format!("gagal menyimpan frame PNG: {e}"))?;
    Ok((out_w, out_h))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(tag: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("amrender-rs-test-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn safe_filename_strips_paths_and_bad_chars() {
        assert_eq!(safe_filename("../../etc/passwd"), "passwd");
        assert_eq!(safe_filename("media/foto saya!.webp"), "foto_saya_.webp");
        assert_eq!(safe_filename(".."), "aset");
        assert_eq!(safe_filename("11476..webp"), "11476..webp");
    }

    #[test]
    fn unique_names_dedupe() {
        let mut used = HashSet::new();
        assert_eq!(unique_name("a.webp", &mut used), "a.webp");
        assert_eq!(unique_name("x/a.webp", &mut used), "a-2.webp");
    }

    #[test]
    fn validate_image_accepts_png_rejects_text() {
        let dir = temp_dir("validate");
        let png = dir.join("uji.png");
        image::RgbImage::from_pixel(8, 6, image::Rgb([200, 40, 40]))
            .save(&png)
            .unwrap();
        assert_eq!(validate_image(&png).unwrap(), (8, 6));
        let txt = dir.join("bukan.txt");
        std::fs::write(&txt, b"bukan gambar").unwrap();
        assert!(validate_image(&txt).is_err());
    }

    #[test]
    fn prepare_uses_asset_cache_without_network() {
        let dir = temp_dir("prepare-cache");
        let cache_dir = dir.join("cache");
        crate::cache::write_asset_cache(&cache_dir, "pid456", "foto.webp", 4, b"data").unwrap();
        let xml = include_str!("../fixtures/synthetic-preset.xml").to_string();
        let fetched = FetchedPreset {
            preset: crate::parser::parse_preset_xml(&xml).unwrap(),
            source_url: "https://alightcreative.com/am/share/u/uid123/p/pid456".to_string(),
            final_url: "https://alightcreative.com/am/share/u/uid123/p/pid456".to_string(),
            assets: vec![crate::fetch::PackageAsset {
                name: "foto.webp".to_string(),
                size_bytes: 4,
                mime_type: Some("image/webp".to_string()),
                // Tanpa URL unduhan: hanya cache yang bisa memenuhinya.
                url: None,
            }],
            xml: Some(xml),
            package_id: Some("pid456".to_string()),
            xml_name: Some("project.xml".to_string()),
            projects: Vec::new(),
            meta: None,
            resolution: None,
        };
        let options = CacheOptions {
            dir: Some(cache_dir),
            enabled: true,
            refresh: false,
        };
        let workdir = dir.join("kerja");
        let report = prepare_with_cache(&fetched, &workdir, &options).unwrap();
        assert_eq!(report.assets.len(), 1);
        assert!(report.assets[0].ok);
        assert!(report.assets[0].from_cache);
        assert_eq!(
            std::fs::read(workdir.join("assets/foto.webp")).unwrap(),
            b"data"
        );
        let manifest = read_manifest(&workdir).unwrap();
        assert_eq!(manifest["assets"][0]["from_cache"], json!(true));
        // --no-cache tidak membaca cache aset, jadi aset tanpa URL gagal.
        let report =
            prepare_with_cache(&fetched, &dir.join("kerja2"), &CacheOptions::disabled()).unwrap();
        assert!(!report.assets[0].ok);
        assert!(!report.assets[0].from_cache);
    }

    #[test]
    fn manifest_replace_and_frame_roundtrip() {
        let dir = temp_dir("manifest");
        let manifest = json!({
            "version": 1, "title": "Uji", "width": 1080, "height": 1920,
            "slots": [
                {"index": 1, "uri": "amproj:a.webp", "asset_file": null, "replacement": null},
                {"index": 2, "uri": "amproj:b.webp", "asset_file": null, "replacement": null}
            ],
            "assets": []
        });
        write_manifest(&dir.join("manifest.json"), &manifest).unwrap();
        let img = dir.join("pengganti.png");
        image::RgbImage::from_pixel(40, 80, image::Rgb([10, 120, 200]))
            .save(&img)
            .unwrap();
        let relative = replace_slot(&dir, 2, &img).unwrap();
        assert_eq!(relative, "replacements/slot-2.png");
        let loaded = read_manifest(&dir).unwrap();
        assert_eq!(
            replaced_slots(&loaded),
            vec![(2, "replacements/slot-2.png".to_string())]
        );
        assert!(replace_slot(&dir, 3, &img).is_err());
        // Frame memakai slot pertama, yang belum punya gambar: error jelas.
        assert!(render_static_frame(&dir, &dir.join("frame.png"), 720).is_err());
        replace_slot(&dir, 1, &img).unwrap();
        let (w, h) = render_static_frame(&dir, &dir.join("frame.png"), 720).unwrap();
        assert_eq!((w, h), (405, 720));
        assert!(dir.join("frame.png").exists());
    }
}

use amrender_rs::cache::{
    cache_stats, describe_age, format_bytes, parse_prune_options, prune_cache, CacheOptions,
};
use amrender_rs::doctor::{parse_doctor_options, run_doctor};
use amrender_rs::fetch::{load_preset_with_options, FetchedPreset, LoadOptions};
use amrender_rs::workspace;
use std::env;
use std::path::PathBuf;
use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();

    match run(&args) {
        Ok(code) => code,
        Err(message) => {
            eprintln!("Error: {message}");
            ExitCode::from(2)
        }
    }
}

fn run(args: &[String]) -> Result<ExitCode, String> {
    let Some(command) = args.first().map(String::as_str) else {
        print_help();
        return Ok(ExitCode::SUCCESS);
    };

    match command {
        "inspect" => inspect(args).map(|()| ExitCode::SUCCESS),
        "qr" => inspect_qr(args).map(|()| ExitCode::SUCCESS),
        "prepare" => prepare(args).map(|()| ExitCode::SUCCESS),
        "replace" => replace(args).map(|()| ExitCode::SUCCESS),
        "frame" => frame(args).map(|()| ExitCode::SUCCESS),
        "render" => render(args).map(|()| ExitCode::SUCCESS),
        "cache" => cache_command(args).map(|()| ExitCode::SUCCESS),
        "doctor" => doctor(args),
        "help" | "--help" | "-h" => {
            print_help();
            Ok(ExitCode::SUCCESS)
        }
        _ => Err(format!(
            "perintah tidak dikenal: {command}. Jalankan dengan --help."
        )),
    }
}

/// Perintah `doctor`: diagnosis lingkungan lokal untuk render.
/// Bawaan tanpa jaringan, `--online` menambah satu permintaan ringan
/// ke manifest publik layanan am web. Kode keluar bukan nol hanya
/// bila ada pemeriksaan kritis yang gagal, peringatan saja tetap 0.
fn doctor(args: &[String]) -> Result<ExitCode, String> {
    let options = parse_doctor_options(&args[1..])?;
    let report = run_doctor(&options);
    if options.json {
        println!("{}", report.to_json());
    } else {
        print!("{}", report.render_text());
    }
    Ok(ExitCode::from(report.exit_code()))
}

fn inspect_qr(args: &[String]) -> Result<(), String> {
    let path = args
        .get(1)
        .ok_or("penggunaan: amrender-rs qr <gambar.png|jpg|webp>")?;
    let lower = path.to_ascii_lowercase();
    if ![".png", ".jpg", ".jpeg", ".webp"]
        .iter()
        .any(|ext| lower.ends_with(ext))
    {
        return Err("perintah qr membutuhkan gambar png, jpg, jpeg, atau webp".to_string());
    }
    let mut forwarded = vec!["inspect".to_string()];
    forwarded.extend(args.iter().skip(1).cloned());
    inspect(&forwarded)
}

fn inspect(args: &[String]) -> Result<(), String> {
    let path = args
        .get(1)
        .ok_or("penggunaan: amrender-rs inspect <project.xml|paket.zip|qr-preset.png|https://alight.link/...>")?;
    let options = load_options(args)?;
    let fetched = load_preset_with_options(path, &options).map_err(|error| error.to_string())?;
    let preset = &fetched.preset;

    if fetched.source_url != fetched.final_url {
        println!("Sumber: {} -> {}", fetched.source_url, fetched.final_url);
    }
    print_resolution_source(&fetched);
    print_package_summary(&fetched);
    if !fetched.assets.is_empty() {
        println!("Aset paket: {} berkas", fetched.assets.len());
        for asset in &fetched.assets {
            println!("  {} ({} byte)", asset.name, asset.size_bytes);
        }
    }

    println!("Judul: {}", preset.title);
    println!("Resolusi: {}x{}", preset.width, preset.height);
    if let (Some(width), Some(height)) = (preset.export_width, preset.export_height) {
        println!("Resolusi ekspor: {width}x{height}");
    }
    println!(
        "Durasi: {:.3} detik ({} ms)",
        preset.duration_seconds(),
        preset.duration_ms
    );
    println!("FPS: {}", preset.fps);
    println!("Scene: {}", preset.scene_count);
    println!("Slot media: {}", preset.media_slots.len());
    for (index, slot) in preset.media_slots.iter().enumerate() {
        let mime = slot.mime_type.as_deref().unwrap_or("tipe tidak diketahui");
        let labels = if slot.labels.is_empty() {
            "-".to_string()
        } else {
            slot.labels.join(", ")
        };
        println!(
            "  {}. [slot-{}] {} ({}, dipakai {} kali, label: {})",
            index + 1,
            index + 1,
            slot.uri,
            mime,
            slot.reference_count,
            labels
        );
    }
    print_layer_summary(preset);
    print_effect_summary(preset);
    println!(
        "Audio: {} ({} trek)",
        if preset.has_audio() {
            "ada"
        } else {
            "tidak ada"
        },
        preset.audio_tracks.len()
    );
    if let Some(workdir) = option_value(args, "--workdir") {
        let manifest = workspace::read_manifest(std::path::Path::new(&workdir))?;
        let replaced = workspace::replaced_slots(&manifest);
        if replaced.is_empty() {
            println!("Slot diganti: belum ada (folder kerja {workdir})");
        } else {
            for (index, file) in replaced {
                println!("Slot {index} diganti: {file}");
            }
        }
    }

    Ok(())
}

/// Ringkasan layer: jumlah per jenis, rentang waktu layer media per slot,
/// dan jumlah keyframe transformasi.
fn print_layer_summary(preset: &amrender_rs::model::Preset) {
    if preset.layers.is_empty() {
        println!("Layer: 0");
        return;
    }
    let mut kinds: Vec<(String, usize)> = Vec::new();
    for layer in &preset.layers {
        match kinds.iter_mut().find(|(kind, _)| *kind == layer.kind) {
            Some((_, count)) => *count += 1,
            None => kinds.push((layer.kind.clone(), 1)),
        }
    }
    let nested = preset.layers.iter().filter(|l| l.depth > 0).count();
    println!(
        "Layer: {} ({}{})",
        preset.layers.len(),
        kinds
            .iter()
            .map(|(kind, count)| format!("{kind} {count}"))
            .collect::<Vec<_>>()
            .join(", "),
        if nested > 0 {
            format!(", {nested} di scene bersarang")
        } else {
            String::new()
        }
    );
    let media_layers: Vec<_> = preset
        .layers
        .iter()
        .filter(|layer| layer.is_media() && layer.depth == 0)
        .collect();
    println!("Layer media scene utama: {}", media_layers.len());
    for (index, slot) in preset.media_slots.iter().enumerate() {
        let ranges: Vec<_> = media_layers
            .iter()
            .filter(|layer| layer.media_uri.as_deref() == Some(slot.uri.as_str()))
            .filter_map(|layer| Some((layer.start_ms?, layer.end_ms?)))
            .collect();
        if let (Some(start), Some(end)) = (
            ranges.iter().map(|(start, _)| *start).min(),
            ranges.iter().map(|(_, end)| *end).max(),
        ) {
            println!(
                "  Slot {}: {} layer, rentang {}-{} ms",
                index + 1,
                ranges.len(),
                start,
                end
            );
        }
    }
    // Inventaris layer non-media: shape warna, gradien, teks, embedScene.
    let color_shapes = preset
        .layers
        .iter()
        .filter(|l| l.kind == "shape" && l.fill_type.as_deref() == Some("color"))
        .count();
    let gradient_shapes = preset
        .layers
        .iter()
        .filter(|l| l.kind == "shape" && l.fill_type.as_deref() == Some("gradient"))
        .count();
    let text_layers: Vec<_> = preset.layers.iter().filter(|l| l.kind == "text").collect();
    let embeds = preset
        .layers
        .iter()
        .filter(|l| l.kind == "embedScene")
        .count();
    if color_shapes + gradient_shapes + text_layers.len() + embeds > 0 {
        println!(
            "Layer non-media: shape warna {color_shapes}, shape gradien {gradient_shapes}, teks {}, embedScene {embeds}",
            text_layers.len()
        );
        for layer in &text_layers {
            if let Some(text) = &layer.text {
                println!(
                    "  Teks {:?} font {} ukuran {} rentang {}-{} ms{}",
                    text.content,
                    text.font.as_deref().unwrap_or("-"),
                    text.font_size
                        .map(|size| size.to_string())
                        .unwrap_or_else(|| "-".to_string()),
                    layer.start_ms.unwrap_or(0),
                    layer.end_ms.unwrap_or(0),
                    if layer.depth > 0 {
                        " (scene bersarang)"
                    } else {
                        ""
                    }
                );
            }
        }
    }
    let blending = preset.blending_summaries();
    if !blending.is_empty() {
        println!(
            "Blending: {}",
            blending
                .iter()
                .map(|(mode, count)| {
                    format!(
                        "{} x{count}{}",
                        mode.xml_id(),
                        if mode.is_interpreted() {
                            ""
                        } else {
                            " [belum ditafsirkan]"
                        }
                    )
                })
                .collect::<Vec<_>>()
                .join(", ")
        );
    }
    let channel_count = |pick: fn(&amrender_rs::model::LayerTransform) -> usize| {
        preset
            .layers
            .iter()
            .map(|l| pick(&l.transform))
            .sum::<usize>()
    };
    println!(
        "Keyframe transformasi: {} (location {}, scale {}, rotation {}, opacity {}), total elemen kf {}",
        preset.transform_keyframe_count(),
        channel_count(|t| t.location.keyframes.len()),
        channel_count(|t| t.scale.keyframes.len()),
        channel_count(|t| t.rotation.keyframes.len()),
        channel_count(|t| t.opacity.keyframes.len()),
        preset.element_counts.get("kf").copied().unwrap_or(0)
    );
}

/// Ringkasan efek teratas: ID pendek, jumlah kemunculan, keyframe
/// properti, jenis layer pemakai, dan tanda bila renderer sudah
/// menafsirkannya.
fn print_effect_summary(preset: &amrender_rs::model::Preset) {
    let summaries = preset.effect_summaries();
    let total: usize = summaries.iter().map(|s| s.count).sum();
    println!("Efek: {total} elemen, {} jenis", summaries.len());
    for summary in summaries.iter().take(8) {
        println!(
            "  {} x{} (keyframe {}, layer {}, properti: {}){}",
            amrender_rs::effects::short_name(&summary.id),
            summary.count,
            summary.keyframe_count,
            summary.layer_kinds.join("/"),
            summary.property_names.join(", "),
            if amrender_rs::effects::is_interpreted(&summary.id) {
                " [ditafsirkan renderer]"
            } else {
                " [belum ditafsirkan]"
            }
        );
    }
    if summaries.len() > 8 {
        let rest: usize = summaries.iter().skip(8).map(|s| s.count).sum();
        println!(
            "  ... dan {} jenis lain ({} elemen), belum ditafsirkan",
            summaries.len() - 8,
            rest
        );
    }
}

fn option_value(args: &[String], option: &str) -> Option<String> {
    args.windows(2)
        .find(|pair| pair[0] == option)
        .map(|pair| pair[1].clone())
}

/// Pilihan muat dari argumen CLI: `--project`, `--cache-dir`,
/// `--no-cache`, dan `--refresh`. Cache resolusi tautan share aktif
/// secara bawaan dengan TTL 24 jam.
fn load_options(args: &[String]) -> Result<LoadOptions, String> {
    let no_cache = args.iter().any(|arg| arg == "--no-cache");
    let refresh = args.iter().any(|arg| arg == "--refresh");
    if no_cache && refresh {
        return Err("opsi --no-cache dan --refresh tidak bisa dipakai bersamaan".to_string());
    }
    Ok(LoadOptions {
        project: option_value_checked(args, "--project")?,
        cache: CacheOptions {
            dir: option_value_checked(args, "--cache-dir")?.map(PathBuf::from),
            enabled: !no_cache,
            refresh,
        },
    })
}

/// Sumber resolusi tautan share: segar dari layanan, dari cache, atau
/// cache basi dengan peringatan. Di luar jalur tautan share tidak ada
/// yang dicetak.
fn print_resolution_source(fetched: &FetchedPreset) {
    if let Some(source) = &fetched.resolution {
        println!("Resolusi link: {}", source.describe());
    }
}

/// Seperti `option_value`, tetapi opsi yang hadir tanpa nilai adalah
/// error jelas, bukan diam-diam dianggap tidak ada.
fn option_value_checked(args: &[String], option: &str) -> Result<Option<String>, String> {
    match args.iter().position(|arg| arg == option) {
        None => Ok(None),
        Some(index) => match args.get(index + 1) {
            Some(value) if !value.trim().is_empty() => Ok(Some(value.clone())),
            _ => Err(format!("opsi {option} butuh nilai")),
        },
    }
}

/// Ringkasan paket hasil resolusi tautan share: ID paket, metadata, dan
/// daftar project dengan tanda project yang terpilih. Di luar jalur
/// tautan share tidak ada yang dicetak.
fn print_package_summary(fetched: &FetchedPreset) {
    if let Some(package_id) = &fetched.package_id {
        println!("Paket: {package_id}");
    }
    if let Some(meta) = &fetched.meta {
        if let Some(title) = &meta.title {
            println!("Judul paket: {title}");
        }
        if let Some(description) = &meta.description {
            println!("Keterangan paket: {description}");
        }
    }
    if !fetched.projects.is_empty() {
        println!("Project tersedia: {}", fetched.projects.len());
        for (index, project) in fetched.projects.iter().enumerate() {
            let title = project.title.as_deref().unwrap_or("-");
            let characters = project
                .characters
                .map(|count| format!("{count} karakter"))
                .unwrap_or_else(|| "ukuran tidak diketahui".to_string());
            let selected = if fetched.xml_name.as_deref() == Some(project.name.as_str()) {
                " [terpilih]"
            } else {
                ""
            };
            println!(
                "  [{index}] {} ({title}, {characters}){selected}",
                project.name
            );
        }
        println!("Pilih project lain dengan --project <nama berkas|nama tanpa .xml|indeks>.");
    } else if let Some(xml_name) = &fetched.xml_name {
        println!("Project terpilih: {xml_name}");
    }
}

fn prepare(args: &[String]) -> Result<(), String> {
    let input = args.get(1).ok_or(
        "penggunaan: amrender-rs prepare <input> --workdir <folder> [--replace 1=foto.jpg]",
    )?;
    let workdir = option_value(args, "--workdir").ok_or("opsi --workdir wajib untuk prepare")?;
    let options = load_options(args)?;
    let fetched = load_preset_with_options(input, &options).map_err(|e| e.to_string())?;
    print_resolution_source(&fetched);
    print_package_summary(&fetched);
    let report =
        workspace::prepare_with_cache(&fetched, std::path::Path::new(&workdir), &options.cache)?;
    println!("Folder kerja: {}", report.workdir.display());
    println!("Manifest: {}", report.manifest_path.display());
    for asset in &report.assets {
        if asset.ok {
            println!(
                "  OK {} -> {} ({} byte{})",
                asset.name,
                asset.file.as_deref().unwrap_or("-"),
                asset.size_bytes,
                if asset.from_cache { ", dari cache" } else { "" }
            );
        } else {
            println!(
                "  GAGAL {}: {}",
                asset.name,
                asset.error.as_deref().unwrap_or("-")
            );
        }
    }
    let ok = report.assets.iter().filter(|a| a.ok).count();
    let from_cache = report
        .assets
        .iter()
        .filter(|a| a.ok && a.from_cache)
        .count();
    println!(
        "Aset siap: {ok} dari {} ({from_cache} dari cache)",
        report.assets.len()
    );
    println!("Slot media: {}", fetched.preset.media_slots.len());
    for pair in args.windows(2).filter(|pair| pair[0] == "--replace") {
        let (slot, file) = pair[1]
            .split_once('=')
            .ok_or("format --replace harus <slot>=<berkas>")?;
        let slot: usize = slot.parse().map_err(|_| "nomor slot harus angka")?;
        let relative = workspace::replace_slot(
            std::path::Path::new(&workdir),
            slot,
            std::path::Path::new(file),
        )?;
        println!("Slot {slot} diganti: {relative}");
    }
    Ok(())
}

fn replace(args: &[String]) -> Result<(), String> {
    let workdir = option_value(args, "--workdir").ok_or("opsi --workdir wajib")?;
    let slot: usize = option_value(args, "--slot")
        .ok_or("opsi --slot wajib")?
        .parse()
        .map_err(|_| "nomor slot harus angka")?;
    let file = option_value(args, "--file").ok_or("opsi --file wajib")?;
    let relative = workspace::replace_slot(
        std::path::Path::new(&workdir),
        slot,
        std::path::Path::new(&file),
    )?;
    println!("Slot {slot} diganti: {relative}");
    Ok(())
}

fn frame(args: &[String]) -> Result<(), String> {
    let workdir = option_value(args, "--workdir").ok_or("opsi --workdir wajib")?;
    let out = option_value(args, "--out").unwrap_or_else(|| "frame.png".to_string());
    let height: u32 = option_value(args, "--height")
        .map(|v| v.parse().map_err(|_| "nilai --height harus angka positif"))
        .transpose()?
        .unwrap_or(720);
    let time_ms: f64 = option_value(args, "--time-ms")
        .map(|v| {
            v.parse()
                .map_err(|_| "nilai --time-ms harus angka non-negatif")
        })
        .transpose()?
        .unwrap_or(0.0);
    let (w, h) = amrender_rs::render::render_workdir_frame(
        std::path::Path::new(&workdir),
        std::path::Path::new(&out),
        time_ms,
        Some(height),
    )
    .map_err(|error| error.to_string())?;
    println!("Frame scene: {out} ({w}x{h}, {time_ms:.3} ms)");
    Ok(())
}

fn render(args: &[String]) -> Result<(), String> {
    if let Some(workdir) = option_value(args, "--workdir") {
        let out = option_value(args, "--out").unwrap_or_else(|| "hasil.mp4".to_string());
        let height = option_value(args, "--height")
            .or_else(|| option_value(args, "--res"))
            .map(|v| parse_u32(&v, "--height"))
            .transpose()?;
        let fps = option_value(args, "--fps")
            .map(|v| parse_u32(&v, "--fps"))
            .transpose()?;
        let report = amrender_rs::render::render_workdir(
            std::path::Path::new(&workdir),
            std::path::Path::new(&out),
            height,
            fps,
        )
        .map_err(|error| error.to_string())?;
        println!(
            "Render selesai: {} ({}x{}, {} FPS, {} frame, {:.3} detik)",
            report.output.display(),
            report.width,
            report.height,
            report.fps,
            report.frames,
            report.duration_seconds
        );
        println!(
            "Slot: {} (diganti: {}), audio: {}",
            report.slot_count,
            if report.replaced_slots.is_empty() {
                "tidak ada".to_string()
            } else {
                report
                    .replaced_slots
                    .iter()
                    .map(usize::to_string)
                    .collect::<Vec<_>>()
                    .join(", ")
            },
            report
                .audio_file
                .as_ref()
                .map(|p| p.display().to_string())
                .unwrap_or_else(|| "tidak ada".to_string())
        );
        println!(
            "Ukuran: {} byte, waktu render: {:.1} detik",
            report.size_bytes, report.elapsed_seconds
        );
        println!("Mode timing: {}", report.timing_mode);
        let format_effects = |effects: &[(String, usize)]| {
            if effects.is_empty() {
                "tidak ada".to_string()
            } else {
                effects
                    .iter()
                    .map(|(id, count)| format!("{} x{count}", amrender_rs::effects::short_name(id)))
                    .collect::<Vec<_>>()
                    .join(", ")
            }
        };
        println!(
            "Efek ditafsirkan: {}",
            format_effects(&report.interpreted_effects)
        );
        println!(
            "Efek belum ditafsirkan: {}",
            format_effects(&report.uninterpreted_effects)
        );
        println!(
            "Blending belum ditafsirkan: {}",
            if report.uninterpreted_blending.is_empty() {
                "tidak ada".to_string()
            } else {
                report
                    .uninterpreted_blending
                    .iter()
                    .map(|(id, count)| format!("{id} x{count}"))
                    .collect::<Vec<_>>()
                    .join(", ")
            }
        );
        for note in &report.notes {
            println!("Catatan: {note}");
        }
        println!(
            "Catatan: render dasar dengan transformasi, tafsiran pendekatan efek inventaris preset, shape warna, gradien, teks font sistem pengganti, serta blending dan urutan pass mengikuti perilaku asli dari bedah APK (mode exclude dan tak dikenal dilaporkan di atas), efek di luar inventaris belum ditiru, bukan hasil render Alight Motion."
        );
        return Ok(());
    }
    let input = args.get(1).ok_or(
        "penggunaan: amrender-rs render <input> [--media foto1.jpg,foto2.png] [--res 720] [--fps 30] [--out hasil.mp4]",
    )?;
    let options = load_options(args)?;
    let output = PathBuf::from(
        option_value(args, "--out").unwrap_or_else(|| "amrender-output.mp4".to_string()),
    );
    let height = option_value(args, "--height")
        .or_else(|| option_value(args, "--res"))
        .map(|value| parse_u32(&value, "--res"))
        .transpose()?;
    let fps = option_value(args, "--fps")
        .map(|value| parse_u32(&value, "--fps"))
        .transpose()?;
    let media: Vec<PathBuf> = option_value(args, "--media")
        .map(|value| {
            value
                .split(',')
                .filter(|item| !item.trim().is_empty())
                .map(|item| PathBuf::from(item.trim()))
                .collect()
        })
        .unwrap_or_default();
    let fetched = load_preset_with_options(input, &options).map_err(|error| error.to_string())?;
    if media.len() > fetched.preset.media_slots.len() {
        return Err(format!(
            "--media memberi {} berkas, preset hanya punya {} slot",
            media.len(),
            fetched.preset.media_slots.len()
        ));
    }
    let workdir = std::env::temp_dir().join(format!(
        "amrender-rs-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|duration| duration.as_nanos())
            .unwrap_or(0)
    ));
    let result = (|| -> Result<_, String> {
        workspace::prepare_with_cache(&fetched, &workdir, &options.cache)?;
        for (index, path) in media.iter().enumerate() {
            workspace::replace_slot(&workdir, index + 1, path)?;
        }
        amrender_rs::render::render_workdir(&workdir, &output, height, fps)
            .map_err(|error| error.to_string())
    })();
    let cleanup = std::fs::remove_dir_all(&workdir);
    let report = result?;
    if let Err(error) = cleanup {
        eprintln!(
            "Peringatan: folder sementara {} gagal dibersihkan: {error}",
            workdir.display()
        );
    }
    println!(
        "Render selesai: {} ({}x{}, {} FPS, {} frame, {:.1} detik render)",
        report.output.display(),
        report.width,
        report.height,
        report.fps,
        report.frames,
        report.elapsed_seconds
    );
    println!(
        "Efek belum ditafsirkan: {}",
        report.uninterpreted_effects.len()
    );
    println!(
        "Blending belum ditafsirkan: {}",
        report.uninterpreted_blending.len()
    );
    Ok(())
}

fn parse_u32(value: &str, option: &str) -> Result<u32, String> {
    value
        .parse::<u32>()
        .map_err(|_| format!("nilai {option} harus berupa angka positif: {value}"))
}

/// Perintah `cache stats` dan `cache prune`: lihat dan bersihkan
/// folder cache resolusi tautan share serta cache byte aset. Folder
/// bawaan sama persis dengan inspect dan prepare, termasuk variabel
/// lingkungan AMRENDER_CACHE_DIR.
fn cache_command(args: &[String]) -> Result<(), String> {
    let action = args.get(1).map(String::as_str).ok_or(
        "penggunaan: amrender-rs cache stats [--cache-dir <folder>] | \
         amrender-rs cache prune [--cache-dir <folder>] [--older-than-days <hari>] \
         [--max-size-mb <mb>] [--all] [--dry-run]",
    )?;
    if action != "stats" && action != "prune" {
        return Err(format!(
            "aksi cache tidak dikenal: {action}. Pakai stats atau prune."
        ));
    }
    // Pisahkan --cache-dir dari argumen lain, sisanya divalidasi ketat
    // per aksi supaya opsi salah ketik tidak diam-diam diabaikan.
    let mut cache_dir: Option<PathBuf> = None;
    let mut rest: Vec<String> = Vec::new();
    let mut index = 2;
    while index < args.len() {
        if args[index] == "--cache-dir" {
            if cache_dir.is_some() {
                return Err("opsi --cache-dir diberikan lebih dari sekali".to_string());
            }
            let value = args
                .get(index + 1)
                .filter(|value| !value.starts_with("--") && !value.trim().is_empty())
                .ok_or("opsi --cache-dir butuh nilai folder")?;
            cache_dir = Some(PathBuf::from(value));
            index += 2;
        } else {
            rest.push(args[index].clone());
            index += 1;
        }
    }
    let dir = CacheOptions {
        dir: cache_dir,
        ..CacheOptions::default()
    }
    .resolve_dir();

    if action == "stats" {
        if !rest.is_empty() {
            return Err(format!(
                "opsi cache stats tidak dikenal: {}. Jalankan dengan --help.",
                rest[0]
            ));
        }
        let stats = cache_stats(&dir)?;
        println!("Folder cache: {}", stats.dir.display());
        if !stats.exists {
            println!("Folder belum ada, cache kosong.");
        }
        println!(
            "Entri resolusi: {} berkas, {} ({} byte)",
            stats.resolution_entries,
            format_bytes(stats.resolution_bytes),
            stats.resolution_bytes
        );
        println!(
            "Cache aset: {} berkas, {} ({} byte)",
            stats.asset_files,
            format_bytes(stats.asset_bytes),
            stats.asset_bytes
        );
        if stats.temp_files > 0 {
            println!(
                "Berkas sementara: {} berkas, {} ({} byte)",
                stats.temp_files,
                format_bytes(stats.temp_bytes),
                stats.temp_bytes
            );
        }
        println!(
            "Total cache: {} berkas, {} ({} byte)",
            stats.total_files(),
            format_bytes(stats.total_bytes()),
            stats.total_bytes()
        );
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|duration| duration.as_secs())
            .unwrap_or(0);
        match (stats.oldest_unix, stats.newest_unix) {
            (Some(oldest), Some(newest)) => {
                println!(
                    "Entri tertua: unix {oldest} (umur {})",
                    describe_age(now.saturating_sub(oldest))
                );
                println!(
                    "Entri terbaru: unix {newest} (umur {})",
                    describe_age(now.saturating_sub(newest))
                );
            }
            _ => println!("Entri tertua dan terbaru: belum ada"),
        }
        if stats.foreign_files > 0 {
            println!(
                "Berkas asing (bukan milik amrender-rs, tidak disentuh): {} berkas, {} byte",
                stats.foreign_files, stats.foreign_bytes
            );
        }
        return Ok(());
    }

    let options = parse_prune_options(&rest)?;
    let report = prune_cache(&dir, &options)?;
    println!("Folder cache: {}", report.dir.display());
    println!(
        "Kriteria: {}{}",
        options.describe(),
        if report.dry_run {
            " (dry-run, tidak ada yang dihapus)"
        } else {
            ""
        }
    );
    let verb = if report.dry_run {
        "Akan dihapus"
    } else {
        "Dihapus"
    };
    println!(
        "{verb}: {} entri resolusi, {} berkas aset, {} berkas sementara",
        report.deleted_resolution, report.deleted_assets, report.deleted_temp
    );
    println!(
        "Ruang {}: {} ({} byte)",
        if report.dry_run {
            "yang akan dibebaskan"
        } else {
            "dibebaskan"
        },
        format_bytes(report.bytes_freed),
        report.bytes_freed
    );
    if report.skipped_foreign > 0 {
        println!(
            "Dilewati: {} berkas asing bukan milik amrender-rs",
            report.skipped_foreign
        );
    }
    for note in &report.skipped {
        println!("Dilewati: {note}");
    }
    println!(
        "Ukuran cache: {} ({} byte) sebelum, {} ({} byte) sesudah{}",
        format_bytes(report.size_before_bytes),
        report.size_before_bytes,
        format_bytes(if report.dry_run {
            report.estimated_size_after_bytes
        } else {
            report.size_after_bytes
        }),
        if report.dry_run {
            report.estimated_size_after_bytes
        } else {
            report.size_after_bytes
        },
        if report.dry_run {
            " (perkiraan dry-run)"
        } else {
            ""
        }
    );
    Ok(())
}

fn print_help() {
    println!(
        "amrender-rs\n\nPenggunaan:\n  amrender-rs inspect <project.xml|paket.zip|gambar QR png/jpg/webp|https://alight.link/...|URL paket ZIP/XML>\n  amrender-rs qr <gambar.png|jpg|webp>\n  amrender-rs render <input> --media foto1.jpg,foto2.png --res 720 --fps 30 --out hasil.mp4\n  amrender-rs render --workdir <folder> --out hasil.mp4 --height 720 --fps 30\n  amrender-rs prepare <input> --workdir <folder> [--replace 1=foto.jpg]
  amrender-rs replace --workdir <folder> --slot 1 --file foto.jpg
  amrender-rs frame --workdir <folder> --out frame.png --height 720 [--time-ms 1500]
  amrender-rs inspect <input> --workdir <folder>  (menampilkan slot yang diganti)
  amrender-rs inspect <tautan share> [--project <nama|nama tanpa .xml|indeks>]
  amrender-rs prepare <tautan share> --workdir <folder> [--project <nama|indeks>]
  Opsi cache tautan share untuk inspect dan prepare:
    --cache-dir <folder>  folder cache resolusi dan aset
    --no-cache            jangan baca atau tulis cache
    --refresh             paksa ambil ulang dari layanan, lalu perbarui cache
  amrender-rs cache stats [--cache-dir <folder>]
  amrender-rs cache prune [--cache-dir <folder>] [--older-than-days <hari>] [--max-size-mb <mb>] [--all] [--dry-run]
    prune bawaan menghapus entri lebih tua dari 7 hari, cache basi di bawah itu tetap jadi cadangan saat layanan gangguan
  amrender-rs doctor [--cache-dir <folder>] [--online] [--json]
    diagnosis lingkungan lokal: ffmpeg, encoder libx264 dan AAC, ffprobe, folder cache, font sistem, CPU, folder sementara
    bawaan tanpa jaringan, --online menambah satu permintaan ringan ke manifest publik layanan am web
    kode keluar bukan nol hanya bila ada pemeriksaan kritis yang gagal, peringatan saja tetap 0\n\nCatatan: tautan share alight.link diambil lewat layanan publik am web (am.zervida.my.id), sedangkan QR, XML, dan ZIP berdiri sendiri. Hasil resolusi tautan share di-cache 24 jam di folder cache pengguna (atau AMRENDER_CACHE_DIR) supaya tidak memukul layanan berulang kali, cache mengurangi panggilan, bukan menghapus ketergantungan ke layanan itu. Render dari folder kerja memakai timing dan transformasi dasar layer bila tersedia, selain itu pembagian rata antar slot, plus mux audio preset. Efek dan teks preset belum ditiru, bukan render scene Alight Motion."
    );
}

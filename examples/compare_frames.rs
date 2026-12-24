//! Bandingkan dua PNG dengan MAE per kanal.
//!
//! `cargo run --example compare_frames -- actual.png reference.png [--max-mae 8]`

use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq)]
struct Metrics {
    mae: f64,
    max_error: u8,
}

fn compare(actual: &image::RgbaImage, reference: &image::RgbaImage) -> Result<Metrics, String> {
    if actual.dimensions() != reference.dimensions() {
        return Err(format!(
            "dimensi berbeda: aktual {}x{}, referensi {}x{}",
            actual.width(),
            actual.height(),
            reference.width(),
            reference.height()
        ));
    }
    if actual.width() == 0 || actual.height() == 0 {
        return Err("gambar kosong tidak dapat dibandingkan".to_string());
    }
    let mut sum = 0_u64;
    let mut max_error = 0_u8;
    for (actual, reference) in actual.pixels().zip(reference.pixels()) {
        for channel in 0..4 {
            let error = actual[channel].abs_diff(reference[channel]);
            sum += u64::from(error);
            max_error = max_error.max(error);
        }
    }
    Ok(Metrics {
        mae: sum as f64 / (u64::from(actual.width()) * u64::from(actual.height()) * 4) as f64,
        max_error,
    })
}

fn load(path: &str) -> Result<image::RgbaImage, String> {
    image::open(Path::new(path))
        .map(|image| image.into_rgba8())
        .map_err(|error| format!("gagal membaca {path}: {error}"))
}

fn main() -> Result<(), String> {
    let mut args = std::env::args().skip(1);
    let actual_path = args
        .next()
        .ok_or("pakai: compare_frames <aktual.png> <referensi.png> [--max-mae <angka>]")?;
    let reference_path = args
        .next()
        .ok_or("pakai: compare_frames <aktual.png> <referensi.png> [--max-mae <angka>]")?;
    let max_mae = match args.next().as_deref() {
        None => None,
        Some("--max-mae") => Some(
            args.next()
                .ok_or("--max-mae butuh angka")?
                .parse::<f64>()
                .map_err(|_| "--max-mae harus angka")?,
        ),
        Some(other) => return Err(format!("opsi tidak dikenal: {other}")),
    };
    if args.next().is_some() {
        return Err("terlalu banyak argumen".to_string());
    }
    let metrics = compare(&load(&actual_path)?, &load(&reference_path)?)?;
    println!("{{\"actual\":{actual_path:?},\"reference\":{reference_path:?},\"mae_rgba\":{:.6},\"max_error\":{}}}", metrics.mae, metrics.max_error);
    if max_mae.is_some_and(|limit| metrics.mae > limit) {
        return Err(format!(
            "MAE {:.6} melebihi batas {:.6}",
            metrics.mae,
            max_mae.unwrap()
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn metrics_are_zero_for_same_image() {
        let image = image::RgbaImage::from_pixel(2, 2, image::Rgba([1, 2, 3, 4]));
        assert_eq!(
            compare(&image, &image),
            Ok(Metrics {
                mae: 0.0,
                max_error: 0
            })
        );
    }

    #[test]
    fn metrics_include_every_rgba_channel() {
        let actual = image::RgbaImage::from_pixel(1, 1, image::Rgba([0, 10, 20, 30]));
        let reference = image::RgbaImage::from_pixel(1, 1, image::Rgba([4, 8, 20, 40]));
        assert_eq!(
            compare(&actual, &reference),
            Ok(Metrics {
                mae: 4.0,
                max_error: 10
            })
        );
    }
}

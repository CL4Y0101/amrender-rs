//! Benchmark renderer frame dengan workdir hasil `prepare`.
//!
//! `cargo run --release --example benchmark_frame -- kerja 1000 720 20`

use std::path::Path;
use std::time::Instant;

fn main() -> Result<(), String> {
    let mut args = std::env::args().skip(1);
    let workdir = args
        .next()
        .ok_or("pakai: benchmark_frame <workdir> [time-ms] [height] [iterasi]")?;
    let time_ms = args
        .next()
        .map(|v| v.parse())
        .transpose()
        .map_err(|_| "time-ms harus angka")?
        .unwrap_or(1000.0);
    let height = args
        .next()
        .map(|v| v.parse())
        .transpose()
        .map_err(|_| "height harus angka")?
        .unwrap_or(720_u32);
    let iterations: u32 = args
        .next()
        .map(|v| v.parse())
        .transpose()
        .map_err(|_| "iterasi harus angka")?
        .unwrap_or(20);
    if iterations == 0 || args.next().is_some() {
        return Err("iterasi harus positif dan argumen tidak boleh berlebih".to_string());
    }
    let output =
        std::env::temp_dir().join(format!("amrender-benchmark-{}.png", std::process::id()));
    let started = Instant::now();
    for _ in 0..iterations {
        amrender_rs::render::render_workdir_frame(
            Path::new(&workdir),
            &output,
            time_ms,
            Some(height),
        )
        .map_err(|error| error.to_string())?;
    }
    let _ = std::fs::remove_file(&output);
    let elapsed = started.elapsed();
    let ms_per_frame = elapsed.as_secs_f64() * 1000.0 / f64::from(iterations);
    println!("{{\"workdir\":{workdir:?},\"time_ms\":{time_ms:.3},\"height\":{height},\"iterations\":{iterations},\"elapsed_ms\":{:.3},\"ms_per_frame\":{ms_per_frame:.3},\"fps_equivalent\":{:.3}}}", elapsed.as_secs_f64() * 1000.0, 1000.0 / ms_per_frame);
    Ok(())
}

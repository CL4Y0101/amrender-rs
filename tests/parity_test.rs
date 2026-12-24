//! Regresi visual referensi: render timestamp tertentu lalu bandingkan dengan PNG acuan.

use amrender_rs::render::render_workdir_frame;
use std::path::Path;

fn mae_against(workdir: &Path, reference_path: &Path, time_ms: f64) -> Option<f64> {
    if !workdir.is_dir() || !reference_path.is_file() {
        return None; // Lewati bila artefak lokal tidak ada di mesin ini.
    }
    let actual_path = std::env::temp_dir().join(format!(
        "parity-actual-{}-{}.png",
        std::process::id(),
        time_ms as u64
    ));
    let (w, h) =
        render_workdir_frame(workdir, &actual_path, time_ms, Some(1280)).expect("render frame");
    assert_eq!((w, h), (720, 1280));
    let actual = image::open(&actual_path).unwrap().into_rgba8();
    let reference = image::open(reference_path).unwrap().into_rgba8();
    let mut sum = 0_u64;
    for (a, r) in actual.pixels().zip(reference.pixels()) {
        for c in 0..4 {
            sum += u64::from(a[c].abs_diff(r[c]));
        }
    }
    let _ = std::fs::remove_file(&actual_path);
    Some(sum as f64 / (u64::from(w) * u64::from(h) * 4) as f64)
}

#[test]
fn parity_against_web_reference_timestamps() {
    let workdir = Path::new(r"D:\rea-analysis\rust-work");
    let reference_dir = Path::new(r"D:\rea-analysis\web-references\pak-ko-di");
    // Ambang per timestamp dari baseline terukur 24 Des 2026 plus margin
    // kecil; menurun boleh, naik berarti regresi paritas.
    let limits = [
        (200.0, 1.2),
        (500.0, 4.7),
        (1000.0, 4.7),
        (3000.0, 4.6),
        (6300.0, 3.8),
        (8300.0, 4.5),
        (11000.0, 6.0),
        (14500.0, 0.3),
    ];
    for (time_ms, limit) in limits {
        let reference = reference_dir.join(format!("{}.png", time_ms as u64));
        let Some(mae) = mae_against(workdir, &reference, time_ms) else {
            continue;
        };
        assert!(
            mae < limit,
            "MAE RGBA {mae:.6} pada {time_ms} ms melebihi ambang {limit}"
        );
    }
}

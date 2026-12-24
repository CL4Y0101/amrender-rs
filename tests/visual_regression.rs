use amrender_rs::{parse_preset_xml, render::render_workdir_frame};
use std::path::PathBuf;

#[test]
fn synthetic_scene_renders_different_timestamps_deterministically() {
    let xml = include_str!("../fixtures/visual-regression.xml");
    let preset = parse_preset_xml(xml).expect("fixture valid");
    assert_eq!((preset.width, preset.height), (160, 240));
    assert_eq!(preset.media_slots.len(), 1);
    let workdir = std::env::temp_dir().join(format!("amrender-visual-{}", std::process::id()));
    std::fs::create_dir_all(workdir.join("assets")).expect("folder fixture");
    let input = image::RgbImage::from_fn(160, 240, |x, y| {
        image::Rgb([x as u8, y as u8, ((x + y) / 2) as u8])
    });
    input
        .save(workdir.join("assets/source.png"))
        .expect("gambar fixture");
    std::fs::write(workdir.join("project.xml"), xml).expect("XML fixture");
    std::fs::write(
        workdir.join("manifest.json"),
        r#"{"width":160,"height":240,"duration_ms":2000,"fps":30,"slots":[{"index":1,"uri":"amproj:source.png","asset_file":"assets/source.png","replacement":null}]}"#,
    ).expect("manifest fixture");
    let first = PathBuf::from(workdir.join("first.png"));
    let middle = PathBuf::from(workdir.join("middle.png"));
    let repeated = PathBuf::from(workdir.join("repeated.png"));
    assert_eq!(
        render_workdir_frame(&workdir, &first, 0.0, Some(120)).unwrap(),
        (80, 120)
    );
    render_workdir_frame(&workdir, &middle, 1000.0, Some(120)).unwrap();
    render_workdir_frame(&workdir, &repeated, 0.0, Some(120)).unwrap();
    let first_bytes = std::fs::read(&first).unwrap();
    assert_eq!(
        first_bytes,
        std::fs::read(&repeated).unwrap(),
        "render deterministik"
    );
    assert_ne!(
        first_bytes,
        std::fs::read(&middle).unwrap(),
        "keyframe harus bergerak"
    );
    std::fs::remove_dir_all(workdir).expect("bersihkan fixture sementara");
}

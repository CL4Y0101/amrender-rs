use amrender_rs::{parse_preset_file, parse_preset_xml};
use std::path::PathBuf;

#[test]
fn parses_synthetic_fixture() {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("fixtures/synthetic-preset.xml");
    let preset = parse_preset_file(path).expect("fixture harus terbaca");

    assert_eq!(preset.title, "Preset Sintetis & Uji");
    assert_eq!((preset.width, preset.height), (1080, 1920));
    assert_eq!(preset.duration_ms, 20599);
    assert_eq!(preset.fps, 60);
    assert_eq!(preset.scene_count, 2);
    assert_eq!(preset.media_slots.len(), 3);
    assert_eq!(preset.media_slots[0].reference_count, 2);
    assert_eq!(preset.audio_tracks.len(), 1);
    assert!(preset.has_audio());
    assert_eq!(preset.layers.len(), 10);
    assert_eq!(preset.layers.iter().filter(|l| l.is_media()).count(), 4);
    assert_eq!(preset.transform_keyframe_count(), 9);
    assert_eq!(preset.layers.iter().filter(|l| l.depth > 0).count(), 1);
    let color_shape = preset
        .layers
        .iter()
        .find(|l| l.fill_type.as_deref() == Some("color") && l.kind == "shape")
        .expect("shape warna fixture");
    assert_eq!(color_shape.fill_color.as_deref(), Some("#ff336699"));
    assert_eq!(color_shape.shape_type.as_deref(), Some(".roundrect"));
    assert_eq!(color_shape.corner_radius, Some(25.0));
    assert_eq!(color_shape.size, Some((135.0, 240.0)));
    let gradient_shape = preset
        .layers
        .iter()
        .find(|l| l.fill_type.as_deref() == Some("gradient"))
        .expect("shape gradien fixture");
    assert_eq!(gradient_shape.fill_color.as_deref(), Some("#ff9dd4d8"));
    let text_layer = preset
        .layers
        .iter()
        .find(|l| l.kind == "text")
        .expect("teks fixture");
    assert_eq!(text_layer.embed_parent_id.as_deref(), Some("15"));
    let text = text_layer.text.as_ref().expect("isi teks fixture");
    assert_eq!(text.content, "UJI");
    assert_eq!(text.font.as_deref(), Some("imported?name=FontUji-Bold.ttf"));
    assert_eq!(text.font_size, Some(18.0));
    assert_eq!(text.wrap_width, Some(512.0));
    assert_eq!(text.align.as_deref(), Some("center"));
    assert_eq!(text.border_color.as_deref(), Some("#ff000000"));
    assert_eq!(text.border_size, Some(7.0));
    assert_eq!(text.shadow_offset, Some((0.0, 9.0)));
    let summaries = preset.effect_summaries();
    assert_eq!(summaries.len(), 4);
    assert!(summaries.iter().all(|s| s.count == 1));
    assert!(summaries
        .iter()
        .any(|s| s.id == "com.alightcreative.effects.tile"));
    assert!(summaries
        .iter()
        .any(|s| s.id == "com.alightcreative.effects.motionblur4"));
}

#[test]
fn accepts_negative_layer_start_time() {
    let preset = parse_preset_xml(
        r#"<scene title="negative" width="720" height="1280" totalTime="3000" fps="30"><shape startTime="-67" endTime="3000" fillType="color" /></scene>"#,
    )
    .expect("negative startTime is valid AM data");
    assert_eq!(preset.layers[0].start_ms, Some(-67));
}

#[test]
fn preset_without_audio_reports_no_audio() {
    let preset = parse_preset_xml(
        r#"<scene title="Tanpa Audio" width="720" height="1280" totalTime="3000" fps="30" />"#,
    )
    .expect("preset valid");

    assert!(!preset.has_audio());
    assert!(preset.media_slots.is_empty());
}

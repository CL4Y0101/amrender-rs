pub mod blend;
pub mod cache;
pub mod doctor;
pub mod effects;
pub mod fetch;
pub mod model;
pub mod parser;
pub mod qr;
pub mod render;
pub mod workspace;

pub use blend::{blend_rgb, BlendingMode};
pub use cache::{CacheOptions, ResolutionSource};
pub use fetch::{
    classify_url, fetch_preset, fetch_preset_with_options, fetch_preset_with_project, load_preset,
    load_preset_with_options, load_preset_with_project, FetchError, FetchedPreset, LoadOptions,
    PackageAsset, PackageMeta, ProjectChoice, UrlKind,
};
pub use model::{
    AudioTrack, Effect, EffectProperty, EffectSummary, Keyframe, Layer, LayerTransform, MediaAsset,
    MediaSlot, Preset, TextLayer, TransformChannel,
};
pub use parser::{parse_preset_file, parse_preset_xml, ParseError};
pub use qr::{classify_payload, decode_qr_image, QrError, QrPayload};

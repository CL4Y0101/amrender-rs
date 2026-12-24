use crate::blend::BlendingMode;
use crate::model::{
    AudioTrack, Effect, EffectProperty, Keyframe, Layer, LayerTransform, MediaAsset, MediaSlot,
    Preset, TextLayer, TransformChannel,
};
use std::collections::BTreeMap;
use std::fmt;
use std::fs;
use std::path::Path;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ParseError {
    Io(String),
    MissingRootScene,
    MissingAttribute { element: String, attribute: String },
    InvalidNumber { attribute: String, value: String },
    MalformedXml(String),
}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(message) => write!(f, "gagal membaca berkas: {message}"),
            Self::MissingRootScene => write!(f, "elemen root <scene> tidak ditemukan"),
            Self::MissingAttribute { element, attribute } => {
                write!(f, "atribut {attribute} pada <{element}> tidak ditemukan")
            }
            Self::InvalidNumber { attribute, value } => {
                write!(f, "atribut {attribute} bukan angka valid: {value}")
            }
            Self::MalformedXml(message) => write!(f, "XML tidak valid: {message}"),
        }
    }
}

impl std::error::Error for ParseError {}

#[derive(Debug, Clone)]
struct Element {
    name: String,
    attributes: BTreeMap<String, String>,
    children: Vec<Element>,
    text: String,
}

impl Element {
    fn child(&self, name: &str) -> Option<&Element> {
        self.children.iter().find(|child| child.name == name)
    }
}

impl Element {
    fn attr(&self, name: &str) -> Option<&str> {
        self.attributes.get(name).map(String::as_str)
    }

    fn required_attr(&self, name: &str) -> Result<&str, ParseError> {
        self.attr(name).ok_or_else(|| ParseError::MissingAttribute {
            element: self.name.clone(),
            attribute: name.to_string(),
        })
    }

    fn required_u64(&self, name: &str) -> Result<u64, ParseError> {
        parse_u64(name, self.required_attr(name)?)
    }

    fn optional_u64(&self, name: &str) -> Result<Option<u64>, ParseError> {
        self.attr(name)
            .map(|value| parse_u64(name, value))
            .transpose()
    }

    fn optional_i64(&self, name: &str) -> Result<Option<i64>, ParseError> {
        self.attr(name)
            .map(|value| parse_i64(name, value))
            .transpose()
    }

    fn required_u32(&self, name: &str) -> Result<u32, ParseError> {
        let value = self.required_u64(name)?;
        u32::try_from(value).map_err(|_| ParseError::InvalidNumber {
            attribute: name.to_string(),
            value: value.to_string(),
        })
    }

    fn optional_u32(&self, name: &str) -> Result<Option<u32>, ParseError> {
        self.optional_u64(name)?
            .map(|value| {
                u32::try_from(value).map_err(|_| ParseError::InvalidNumber {
                    attribute: name.to_string(),
                    value: value.to_string(),
                })
            })
            .transpose()
    }
}

fn parse_u64(attribute: &str, value: &str) -> Result<u64, ParseError> {
    value
        .trim()
        .parse::<u64>()
        .map_err(|_| ParseError::InvalidNumber {
            attribute: attribute.to_string(),
            value: value.to_string(),
        })
}

fn parse_i64(attribute: &str, value: &str) -> Result<i64, ParseError> {
    value
        .trim()
        .parse::<i64>()
        .map_err(|_| ParseError::InvalidNumber {
            attribute: attribute.to_string(),
            value: value.to_string(),
        })
}

pub fn parse_preset_file(path: impl AsRef<Path>) -> Result<Preset, ParseError> {
    let xml = fs::read_to_string(path).map_err(|error| ParseError::Io(error.to_string()))?;
    parse_preset_xml(&xml)
}

pub fn parse_preset_xml(xml: &str) -> Result<Preset, ParseError> {
    let tree = scan_tree(xml)?;
    let mut elements = Vec::new();
    flatten(&tree, &mut elements);
    let root = tree
        .iter()
        .find(|element| element.name == "scene")
        .ok_or(ParseError::MissingRootScene)?;

    let media_assets: Vec<MediaAsset> = elements
        .iter()
        .filter(|element| element.name == "media")
        .filter_map(|element| {
            element.attr("uri").map(|uri| MediaAsset {
                uri: uri.to_string(),
                mime_type: element.attr("type").map(str::to_string),
                filename: element.attr("filename").map(str::to_string),
                title: element.attr("title").map(str::to_string),
            })
        })
        .collect();

    let media_slots = collect_media_slots(&elements, &media_assets);
    let audio_tracks = elements
        .iter()
        .filter(|element| element.name == "audio")
        .map(|element| {
            Ok(AudioTrack {
                source: element.attr("src").map(str::to_string),
                start_ms: element.optional_i64("startTime")?,
                end_ms: element.optional_i64("endTime")?,
            })
        })
        .collect::<Result<Vec<_>, ParseError>>()?;

    let mut element_counts = BTreeMap::new();
    for element in &elements {
        *element_counts.entry(element.name.clone()).or_insert(0) += 1;
    }

    Ok(Preset {
        title: root.attr("title").unwrap_or("Tanpa judul").to_string(),
        width: root.required_u32("width")?,
        height: root.required_u32("height")?,
        export_width: root.optional_u32("exportWidth")?,
        export_height: root.optional_u32("exportHeight")?,
        duration_ms: root.required_u64("totalTime")?,
        fps: root.required_u32("fps")?,
        scene_count: element_counts.get("scene").copied().unwrap_or(0),
        media_assets,
        media_slots,
        audio_tracks,
        layers: collect_layers(root),
        element_counts,
    })
}

fn collect_media_slots(elements: &[&Element], assets: &[MediaAsset]) -> Vec<MediaSlot> {
    let mut slots: Vec<MediaSlot> = Vec::new();

    for element in elements.iter().copied() {
        if element.name != "shape"
            || element.attr("fillType") != Some("media")
            || element.attr("hidden") == Some("true")
        {
            continue;
        }

        let Some(uri) = element.attr("fillImage") else {
            continue;
        };

        if let Some(slot) = slots.iter_mut().find(|slot| slot.uri == uri) {
            slot.reference_count += 1;
            if let Some(label) = element.attr("label") {
                if !slot.labels.iter().any(|existing| existing == label) {
                    slot.labels.push(label.to_string());
                }
            }
        } else {
            let mime_type = assets
                .iter()
                .find(|asset| asset.uri == uri)
                .and_then(|asset| asset.mime_type.clone());
            slots.push(MediaSlot {
                uri: uri.to_string(),
                mime_type,
                reference_count: 1,
                labels: element
                    .attr("label")
                    .map(|label| vec![label.to_string()])
                    .unwrap_or_default(),
            });
        }
    }

    slots
}

fn flatten<'a>(elements: &'a [Element], out: &mut Vec<&'a Element>) {
    for element in elements {
        out.push(element);
        flatten(&element.children, out);
    }
}

/// Jenis elemen yang diperlakukan sebagai layer, sesuai yang teramati di
/// preset nyata: shape, text, nullobj, embedScene, dan audio.
const LAYER_KINDS: [&str; 5] = ["shape", "text", "nullobj", "embedScene", "audio"];

fn collect_layers(root: &Element) -> Vec<Layer> {
    let mut layers = Vec::new();
    let mut order = 0usize;
    collect_layers_in_scene(root, 0, None, &mut order, &mut layers);
    layers
}

fn collect_layers_in_scene(
    scene: &Element,
    depth: usize,
    embed_parent_id: Option<&str>,
    order: &mut usize,
    layers: &mut Vec<Layer>,
) {
    for child in &scene.children {
        if LAYER_KINDS.contains(&child.name.as_str()) {
            layers.push(layer_from_element(child, depth, embed_parent_id, *order));
            *order += 1;
        }
        // Scene bersarang tinggal di dalam embedScene; layer di dalamnya
        // dicatat dengan depth lebih dalam, timing lokal scene itu, dan
        // embed pemiliknya supaya renderer bisa memetakan waktunya ke
        // waktu scene utama.
        if let Some(nested) = child.child("scene") {
            collect_layers_in_scene(nested, depth + 1, child.attr("id"), order, layers);
        } else if child.name == "scene" {
            collect_layers_in_scene(child, depth + 1, embed_parent_id, order, layers);
        }
    }
}

fn parse_values(raw: &str) -> Vec<f64> {
    raw.split(',')
        .filter_map(|part| part.trim().parse::<f64>().ok())
        .collect()
}

fn channel_from(element: Option<&Element>) -> TransformChannel {
    let Some(element) = element else {
        return TransformChannel::default();
    };
    let mut keyframes: Vec<Keyframe> = element
        .children
        .iter()
        .filter(|child| child.name == "kf")
        .filter_map(|kf| {
            Some(Keyframe {
                t: kf.attr("t")?.parse().ok()?,
                values: parse_values(kf.attr("v")?),
                easing: kf.attr("e").map(str::to_string),
            })
        })
        .collect();
    // Keyframe preset nyata tidak selalu urut; urutkan sekali di parser
    // supaya sampling per piksel tidak mengurutkan ulang.
    keyframes.sort_by(|a, b| a.t.partial_cmp(&b.t).unwrap_or(std::cmp::Ordering::Equal));
    TransformChannel {
        static_values: element.attr("value").map(parse_values),
        keyframes,
    }
}

fn layer_from_element(
    element: &Element,
    depth: usize,
    embed_parent_id: Option<&str>,
    order: usize,
) -> Layer {
    let transform = element.child("transform");
    let size = element
        .children
        .iter()
        .find(|child| child.name == "property" && child.attr("name") == Some("size"))
        .and_then(|property| property.attr("value"))
        .map(parse_values)
        .and_then(|values| match values.as_slice() {
            [w, h, ..] => Some((*w, *h)),
            _ => None,
        });
    let corner_radius = element
        .children
        .iter()
        .find(|child| child.name == "property" && child.attr("name") == Some("cornerRadius"))
        .and_then(|property| property.attr("value"))
        .and_then(|value| value.parse::<f64>().ok());
    let text = if element.name == "text" {
        let border = element.child("border");
        let shadow = element.child("shadow");
        Some(TextLayer {
            content: element
                .child("content")
                .map(|content| content.text.trim().to_string())
                .unwrap_or_default(),
            font: element.attr("font").map(str::to_string),
            font_size: element.attr("size").and_then(|v| v.parse().ok()),
            wrap_width: element.attr("wrapWidth").and_then(|v| v.parse().ok()),
            align: element.attr("align").map(str::to_string),
            border_color: border
                .and_then(|border| border.child("color"))
                .and_then(|color| {
                    color.attr("value").map(str::to_string).or_else(|| {
                        color
                            .children
                            .iter()
                            .find(|child| child.name == "kf")
                            .and_then(|kf| kf.attr("v"))
                            .map(str::to_string)
                    })
                }),
            border_size: border
                .and_then(|border| border.child("size"))
                .and_then(|size| size.attr("value"))
                .and_then(|value| value.parse().ok()),
            shadow_offset: shadow
                .and_then(|shadow| shadow.child("offset"))
                .and_then(|offset| offset.attr("value"))
                .map(parse_values)
                .and_then(|values| match values.as_slice() {
                    [x, y, ..] => Some((*x, *y)),
                    _ => None,
                }),
        })
    } else {
        None
    };
    Layer {
        id: element.attr("id").map(str::to_string),
        kind: element.name.clone(),
        label: element.attr("label").map(str::to_string),
        start_ms: element.optional_i64("startTime").ok().flatten(),
        end_ms: element.optional_i64("endTime").ok().flatten(),
        order,
        depth,
        parent_id: element.attr("parent").map(str::to_string),
        embed_parent_id: embed_parent_id.map(str::to_string),
        hidden: element.attr("hidden") == Some("true"),
        fill_type: element.attr("fillType").map(str::to_string),
        media_uri: element
            .attr("fillImage")
            .or_else(|| element.attr("src"))
            .map(str::to_string),
        fill_color: element
            .child("fillColor")
            .and_then(|fill| fill.attr("value"))
            .map(str::to_string),
        shape_type: element.attr("s").map(str::to_string),
        blending: element.attr("blending").map(BlendingMode::from_xml_id),
        corner_radius,
        text,
        size,
        transform: LayerTransform {
            location: channel_from(transform.and_then(|t| t.child("location"))),
            scale: channel_from(transform.and_then(|t| t.child("scale"))),
            rotation: channel_from(transform.and_then(|t| t.child("rotation"))),
            opacity: channel_from(transform.and_then(|t| t.child("opacity"))),
        },
        effects: element
            .children
            .iter()
            .filter(|child| child.name == "effect")
            .filter_map(effect_from_element)
            .collect(),
    }
}

/// Satu elemen `effect` beserta properti anaknya. Properti memakai bentuk
/// yang sama seperti channel transformasi: atribut value statis atau
/// daftar elemen kf dengan t, v, dan e opsional.
fn effect_from_element(element: &Element) -> Option<Effect> {
    Some(Effect {
        id: element.attr("id")?.to_string(),
        locally_applied: element.attr("locallyApplied") == Some("true"),
        hidden: element.attr("hidden") == Some("true"),
        properties: element
            .children
            .iter()
            .filter(|child| child.name == "property")
            .filter_map(|property| {
                Some(EffectProperty {
                    name: property.attr("name")?.to_string(),
                    kind: property.attr("type").map(str::to_string),
                    raw_value: property.attr("value").map(str::to_string),
                    channel: channel_from(Some(property)),
                })
            })
            .collect(),
    })
}

/// Pindai XML menjadi pohon elemen. Teks di antara tag disimpan pada elemen
/// induknya. Tag penutup yang tidak cocok diabaikan supaya parser tetap
/// toleran terhadap variasi preset.
fn scan_tree(xml: &str) -> Result<Vec<Element>, ParseError> {
    let bytes = xml.as_bytes();
    let mut roots: Vec<Element> = Vec::new();
    let mut stack: Vec<Element> = Vec::new();
    let mut index = 0;

    while index < bytes.len() {
        let Some(relative_start) = xml[index..].find('<') else {
            break;
        };
        let start = index + relative_start;
        if start > index {
            if let Some(top) = stack.last_mut() {
                top.text.push_str(&decode_entities(&xml[index..start]));
            }
        }

        if xml[start..].starts_with("<!--") {
            let Some(end) = xml[start + 4..].find("-->") else {
                return Err(ParseError::MalformedXml("komentar tidak ditutup".into()));
            };
            index = start + 4 + end + 3;
            continue;
        }

        if xml[start..].starts_with("<![CDATA[") {
            let Some(end) = xml[start + 9..].find("]]>") else {
                return Err(ParseError::MalformedXml("CDATA tidak ditutup".into()));
            };
            if let Some(top) = stack.last_mut() {
                top.text.push_str(&xml[start + 9..start + 9 + end]);
            }
            index = start + 9 + end + 3;
            continue;
        }

        let Some(end) = find_tag_end(xml, start) else {
            return Err(ParseError::MalformedXml("tag tidak ditutup".into()));
        };
        let raw_tag = xml[start + 1..end].trim();
        index = end + 1;

        if raw_tag.is_empty() || raw_tag.starts_with('?') || raw_tag.starts_with('!') {
            continue;
        }
        if let Some(closing) = raw_tag.strip_prefix('/') {
            let closing = closing.trim();
            if let Some(position) = stack.iter().rposition(|element| element.name == closing) {
                while stack.len() > position {
                    let finished = stack.pop().expect("stack tidak kosong");
                    match stack.last_mut() {
                        Some(parent) => parent.children.push(finished),
                        None => roots.push(finished),
                    }
                }
            }
            continue;
        }

        let self_closing = raw_tag.ends_with('/');
        let raw_tag = raw_tag.strip_suffix('/').unwrap_or(raw_tag).trim_end();
        let (name, attributes) = parse_tag(raw_tag)?;
        let element = Element {
            name: name.to_string(),
            attributes,
            children: Vec::new(),
            text: String::new(),
        };
        if self_closing {
            match stack.last_mut() {
                Some(parent) => parent.children.push(element),
                None => roots.push(element),
            }
        } else {
            stack.push(element);
        }
    }
    while let Some(finished) = stack.pop() {
        match stack.last_mut() {
            Some(parent) => parent.children.push(finished),
            None => roots.push(finished),
        }
    }
    Ok(roots)
}

fn find_tag_end(xml: &str, start: usize) -> Option<usize> {
    let mut quote: Option<char> = None;
    for (offset, ch) in xml[start..].char_indices() {
        match (quote, ch) {
            (Some(active), current) if current == active => quote = None,
            (None, '"' | '\'') => quote = Some(ch),
            (None, '>') => return Some(start + offset),
            _ => {}
        }
    }
    None
}

fn parse_tag(raw: &str) -> Result<(&str, BTreeMap<String, String>), ParseError> {
    let name_end = raw.find(|ch: char| ch.is_whitespace()).unwrap_or(raw.len());
    let name = &raw[..name_end];
    if name.is_empty() {
        return Err(ParseError::MalformedXml("nama elemen kosong".into()));
    }

    let mut attributes = BTreeMap::new();
    let mut rest = raw[name_end..].trim_start();

    while !rest.is_empty() {
        let equals = rest.find('=').ok_or_else(|| {
            ParseError::MalformedXml(format!("atribut tanpa nilai pada <{name}>"))
        })?;
        let attr_name = rest[..equals].trim();
        if attr_name.is_empty() || attr_name.chars().any(char::is_whitespace) {
            return Err(ParseError::MalformedXml(format!(
                "nama atribut tidak valid pada <{name}>"
            )));
        }

        rest = rest[equals + 1..].trim_start();
        let quote = rest
            .chars()
            .next()
            .ok_or_else(|| ParseError::MalformedXml(format!("nilai atribut {attr_name} kosong")))?;
        if quote != '"' && quote != '\'' {
            return Err(ParseError::MalformedXml(format!(
                "nilai atribut {attr_name} harus memakai tanda kutip"
            )));
        }

        let value_start = quote.len_utf8();
        let value_end = rest[value_start..].find(quote).ok_or_else(|| {
            ParseError::MalformedXml(format!("nilai atribut {attr_name} tidak ditutup"))
        })? + value_start;
        let raw_value = &rest[value_start..value_end];
        attributes.insert(attr_name.to_string(), decode_entities(raw_value));
        rest = rest[value_end + quote.len_utf8()..].trim_start();
    }

    Ok((name, attributes))
}

fn decode_entities(value: &str) -> String {
    let mut output = String::with_capacity(value.len());
    let mut rest = value;

    while let Some(start) = rest.find('&') {
        output.push_str(&rest[..start]);
        let entity_and_rest = &rest[start..];
        let Some(end) = entity_and_rest.find(';') else {
            output.push_str(entity_and_rest);
            return output;
        };
        let entity = &entity_and_rest[1..end];
        let decoded = match entity {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            _ if entity.starts_with("#x") || entity.starts_with("#X") => {
                u32::from_str_radix(&entity[2..], 16)
                    .ok()
                    .and_then(char::from_u32)
            }
            _ if entity.starts_with('#') => {
                entity[1..].parse::<u32>().ok().and_then(char::from_u32)
            }
            _ => None,
        };

        if let Some(ch) = decoded {
            output.push(ch);
        } else {
            output.push_str(&entity_and_rest[..=end]);
        }
        rest = &entity_and_rest[end + 1..];
    }

    output.push_str(rest);
    output
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_root_media_slots_and_audio() {
        let xml = r#"
            <scene title="Preset &amp; Uji" width="1080" height="1920"
                   exportWidth="720" exportHeight="1280" totalTime="20599" fps="60">
              <media uri="amproj:lagu.mp3" type="audio/mpeg" />
              <media uri="amproj:satu.webp" type="image/webp" />
              <media uri="amproj:dua.webp" type="image/webp" />
              <audio startTime="0" endTime="20599" src="amproj:lagu.mp3" />
              <shape fillType="media" fillImage="amproj:satu.webp" label="Foto 1" />
              <shape fillType="media" fillImage="amproj:satu.webp" label="Foto 1" />
              <shape fillType="media" fillImage="amproj:dua.webp" label="Foto 2" />
              <shape fillType="color" />
            </scene>
        "#;

        let preset = parse_preset_xml(xml).expect("preset valid");
        assert_eq!(preset.title, "Preset & Uji");
        assert_eq!((preset.width, preset.height), (1080, 1920));
        assert_eq!(preset.duration_ms, 20599);
        assert_eq!(preset.fps, 60);
        assert_eq!(preset.media_slots.len(), 2);
        assert_eq!(preset.media_slots[0].reference_count, 2);
        assert!(preset.has_audio());
    }

    #[test]
    fn parses_layers_timing_parent_and_keyframes() {
        let xml = r#"
            <scene title="Uji" width="1080" height="1920" totalTime="9000" fps="60">
              <nullobj id="9" label="Nol" startTime="0" endTime="9000">
                <transform>
                  <location value="540,960,0" />
                  <scale>
                    <kf t="0" v="1.6,1.6" />
                    <kf t="0.5" v="1,1" e="cubicBezier 0.42 0 0.58 1" />
                    <kf t="1" v="1.4,1.4" />
                  </scale>
                </transform>
              </nullobj>
              <shape id="10" startTime="0" endTime="5000" parent="9"
                     fillType="media" fillImage="amproj:a.webp">
                <property name="size" type="vec2" value="540,960" />
              </shape>
              <embedScene id="15" startTime="0" endTime="3000" fillType="intrinsic">
                <scene width="1080" height="1920" totalTime="3000" fps="60">
                  <text id="20" startTime="0" endTime="3000" fillType="color" />
                </scene>
              </embedScene>
            </scene>
        "#;
        let preset = parse_preset_xml(xml).expect("preset valid");
        assert_eq!(preset.layers.len(), 4);
        assert_eq!(preset.layers[0].kind, "nullobj");
        assert_eq!(preset.layers[1].parent_id.as_deref(), Some("9"));
        assert_eq!(preset.layers[1].size, Some((540.0, 960.0)));
        assert!(preset.layers[1].is_media());
        assert!(preset.layers[1].active_at(4999.0));
        assert!(!preset.layers[1].active_at(5000.0));
        assert_eq!(preset.layers[3].kind, "text");
        assert_eq!(preset.layers[3].depth, 1);
        assert_eq!(preset.transform_keyframe_count(), 3);
        // Interpolasi linear di tengah segmen pertama scale nullobj.
        let scale = preset.layers[0]
            .transform
            .scale
            .sample(0.25)
            .expect("nilai scale");
        assert!((scale[0] - 1.3).abs() < 1e-9);
        // Di luar keyframe terakhir nilai ditahan.
        let held = preset.layers[0]
            .transform
            .scale
            .sample(2.0)
            .expect("nilai scale");
        assert!((held[0] - 1.4).abs() < 1e-9);
    }

    #[test]
    fn cubic_bezier_easing_bends_interpolation() {
        let xml = r#"
            <scene title="Uji" width="100" height="100" totalTime="1000" fps="30">
              <shape id="1" startTime="0" endTime="1000" fillType="color">
                <transform>
                  <opacity>
                    <kf t="0" v="0" />
                    <kf t="1" v="1" e="cubicBezier 0.42 0 0.58 1" />
                  </opacity>
                </transform>
              </shape>
            </scene>
        "#;
        let preset = parse_preset_xml(xml).expect("preset valid");
        let opacity = &preset.layers[0].transform.opacity;
        let mid = opacity.sample(0.5).expect("opacity")[0];
        assert!((mid - 0.5).abs() < 1e-6, "ease-in-out simetris di tengah");
        let quarter = opacity.sample(0.25).expect("opacity")[0];
        assert!(
            quarter < 0.25,
            "awal ease-in-out lebih lambat dari linear: {quarter}"
        );
    }

    #[test]
    fn parses_effects_properties_and_inventory() {
        let xml = r#"
            <scene title="Uji" width="100" height="100" totalTime="2000" fps="30">
              <shape id="1" startTime="0" endTime="2000" fillType="media" fillImage="amproj:a.webp">
                <effect id="com.alightcreative.effects.tile" locallyApplied="false">
                  <property name="scale" type="float" value="1" />
                  <property name="mirror" type="bool" value="true" />
                </effect>
                <effect id="com.alightcreative.effects.exposure" locallyApplied="false">
                  <property name="exposure" type="float">
                    <kf t="0" v="0.2" />
                    <kf t="1" v="0" e="cubicBezier 0.42 0 0.58 1" />
                  </property>
                  <property name="gamma" type="float" value="1" />
                </effect>
              </shape>
              <shape id="2" startTime="0" endTime="2000" fillType="media" fillImage="amproj:a.webp">
                <effect id="com.alightcreative.effects.tile" locallyApplied="true">
                  <property name="scale" type="float" value="2" />
                </effect>
              </shape>
            </scene>
        "#;
        let preset = parse_preset_xml(xml).expect("preset valid");
        assert_eq!(preset.layers[0].effects.len(), 2);
        let tile = &preset.layers[0].effects[0];
        assert_eq!(tile.id, "com.alightcreative.effects.tile");
        assert!(!tile.locally_applied);
        assert!(tile.bool_at("mirror", false));
        assert_eq!(tile.value_at("scale", 0.5, 9.0), 1.0);
        let exposure = &preset.layers[0].effects[1];
        assert_eq!(exposure.keyframe_count(), 2);
        assert!((exposure.value_at("exposure", 0.5, 9.0) - 0.1).abs() < 1e-9);
        assert!(preset.layers[1].effects[0].locally_applied);
        let summaries = preset.effect_summaries();
        assert_eq!(summaries.len(), 2);
        assert_eq!(summaries[0].id, "com.alightcreative.effects.tile");
        assert_eq!(summaries[0].count, 2);
        assert_eq!(summaries[1].keyframe_count, 2);
        assert_eq!(summaries[1].property_names, vec!["exposure", "gamma"]);
    }

    #[test]
    fn rejects_missing_scene() {
        let error = parse_preset_xml("<project />").expect_err("harus gagal");
        assert_eq!(error, ParseError::MissingRootScene);
    }

    #[test]
    fn rejects_invalid_number() {
        let xml = r#"<scene width="lebar" height="1920" totalTime="1000" fps="30" />"#;
        let error = parse_preset_xml(xml).expect_err("harus gagal");
        assert!(matches!(error, ParseError::InvalidNumber { .. }));
    }
}

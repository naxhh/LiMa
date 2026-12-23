//! Colours for the 3D viewer: which colour each triangle of a model has.
//!
//! 3MF files carry colour in three ways, all read here:
//! - painted triangles (`paint_color`, or PrusaSlicer's `mmu_segmentation`): a filament number per
//!   triangle, usually split into smaller painted pieces; the dominant filament wins;
//! - a filament per object, from the slicer's object settings (`extruder`);
//! - the 3MF material resources (`colorgroup` / `basematerials`, with `pid` and `p1`).
//!
//! The filament numbers become colours through the slicer's filament list.
//! A model only counts as coloured when it ends up with two or more colours: a single-colour
//! print keeps the viewer's own tinted body, like an STL.
//!
//! Unlike [`crate::model_thumbs::mesh`], this applies the build items and component
//! transforms, so a plate of several objects comes out assembled the way the slicer shows it.

use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read};
use std::path::Path;

use rustc_hash::FxHashSet;

use crate::model_thumbs::{self, Tri};

/// An sRGB colour.
pub type Rgb = [u8; 3];

/// Colour of triangles that have none, in a model that has some.
pub const NEUTRAL: Rgb = [159, 180, 199];

/// Instancing can multiply a model; stop copying past this many triangles.
const MAX_OUTPUT_TRIANGLES: usize = 6_000_000;
/// How deep components may nest, and how deep a painted triangle may be split.
const MAX_DEPTH: usize = 16;

#[derive(Debug, Default)]
pub struct ColouredMesh {
    pub tris: Vec<Tri>,
    /// One colour per triangle, or `None` when the model isn't coloured.
    pub colours: Option<Vec<Rgb>>,
}

/// The mesh of `source` with its colours. STL and OBJ never have any.
pub fn mesh(source: &Path) -> Result<ColouredMesh, String> {
    if model_thumbs::extension(source).as_deref() != Some("3mf") {
        return Ok(ColouredMesh {
            tris: model_thumbs::mesh(source)?,
            colours: None,
        });
    }
    let size = std::fs::metadata(source).map_err(|e| e.to_string())?.len();
    if size > model_thumbs::MAX_RENDER_BYTES {
        return Err(format!("too large to parse ({} MB)", size / (1024 * 1024)));
    }
    mesh_3mf(source)
}

// ---------- reading the 3MF ----------

type Transform = [f32; 12];
const IDENTITY: Transform = [1., 0., 0., 0., 1., 0., 0., 0., 1., 0., 0., 0.];

/// A resource: `(part of the archive, object id)`.
type Key = (String, u32);

#[derive(Default)]
struct Object {
    /// Range of triangles in [`Parsed::tris`].
    span: Option<(usize, usize)>,
    components: Vec<Component>,
}

struct Component {
    /// `None`: the same part as the object.
    part: Option<String>,
    id: u32,
    transform: Transform,
}

#[derive(Default)]
struct Parsed {
    tris: Vec<Tri>,
    /// What each triangle says about its own colour.
    colours: Vec<Option<Rgb>>,
    objects: HashMap<Key, Object>,
    /// `<build>` items: the top-level objects and where they go.
    build: Vec<(u32, Transform)>,
    build_part: Option<String>,
}

/// What the slicer's settings files say.
#[derive(Default)]
struct Settings {
    /// Filament colours, in filament order (filament 1 first).
    filaments: Vec<Rgb>,
    /// Filament chosen for a whole object, by top-level object id.
    extruders: HashMap<u32, usize>,
}

fn mesh_3mf(source: &Path) -> Result<ColouredMesh, String> {
    let mut zip = model_thumbs::open_zip(source)?;
    let names = model_thumbs::entry_names(&zip);
    let settings = read_settings(&mut zip, &names);

    let mut parsed = Parsed::default();
    for part in names
        .iter()
        .filter(|n| n.to_ascii_lowercase().ends_with(".model"))
    {
        let xml = zip
            .by_name(part)
            .map_err(|e| e.to_string())?
            .take(model_thumbs::MAX_RENDER_BYTES * 4);
        let part = part.trim_start_matches('/').to_string();
        parse_part(
            BufReader::with_capacity(64 * 1024, xml),
            &part,
            &settings,
            &mut parsed,
        )
        .map_err(|e| e.to_string())?;
    }
    Ok(assemble(parsed, &settings))
}

/// Reads a small settings entry (the slicer configs are well under a megabyte).
fn read_entry(
    zip: &mut zip::ZipArchive<std::fs::File>,
    names: &[String],
    want: &str,
) -> Option<String> {
    let name = names.iter().find(|n| n.eq_ignore_ascii_case(want))?;
    let mut text = String::new();
    zip.by_name(name)
        .ok()?
        .take(8 * 1024 * 1024)
        .read_to_string(&mut text)
        .ok()?;
    Some(text)
}

fn read_settings(zip: &mut zip::ZipArchive<std::fs::File>, names: &[String]) -> Settings {
    let mut settings = Settings::default();

    // Bambu Studio and OrcaSlicer: JSON, plus per-object settings.
    if let Some(text) = read_entry(zip, names, "Metadata/project_settings.config")
        && let Ok(json) = serde_json::from_str::<serde_json::Value>(&text)
        && let Some(list) = json.get("filament_colour").and_then(|v| v.as_array())
    {
        settings.filaments = list
            .iter()
            .filter_map(|v| v.as_str().and_then(parse_hex))
            .collect();
    }
    // PrusaSlicer: `; extruder_colour = "#FF8000";"#00FF00"` lines.
    if settings.filaments.is_empty()
        && let Some(text) = read_entry(zip, names, "Metadata/Slic3r_PE.config")
    {
        for key in ["extruder_colour", "filament_colour"] {
            let line = text.lines().find_map(|l| {
                let (name, value) = l.trim_start_matches(';').split_once('=')?;
                (name.trim() == key).then_some(value)
            });
            let found: Vec<Rgb> = line
                .unwrap_or_default()
                .split(';')
                .filter_map(|v| parse_hex(v.trim().trim_matches('"')))
                .collect();
            if !found.is_empty() {
                settings.filaments = found;
                break;
            }
        }
    }

    for config in [
        "Metadata/model_settings.config",
        "Metadata/Slic3r_PE_model.config",
    ] {
        if let Some(text) = read_entry(zip, names, config) {
            settings.extruders.extend(object_extruders(&text));
        }
    }
    settings
}

/// `extruder` metadata of each object (not of its parts or volumes).
fn object_extruders(config: &str) -> HashMap<u32, usize> {
    let mut found = HashMap::new();
    let mut object = None;
    let mut in_part = false;
    for chunk in config.split('>') {
        let Some((_, tag)) = chunk.split_once('<') else {
            continue;
        };
        let (closing, body) = match tag.strip_prefix('/') {
            Some(rest) => (true, rest),
            None => (false, tag),
        };
        let name = body
            .split(|c: char| c.is_whitespace() || c == '/')
            .next()
            .unwrap_or("");
        match (name, closing) {
            ("object", false) => {
                object = attr(tag, "id").and_then(|v| v.parse().ok());
                in_part = false;
            }
            ("object", true) => object = None,
            ("part" | "volume", false) => in_part = true,
            ("part" | "volume", true) => in_part = false,
            ("metadata", false) if !in_part && attr(tag, "key") == Some("extruder") => {
                if let (Some(id), Some(n)) =
                    (object, attr(tag, "value").and_then(|v| v.parse().ok()))
                {
                    found.insert(id, n);
                }
            }
            _ => {}
        }
    }
    found
}

/// Calls `each(name, value)` for every `name="value"` in a tag. Prefixes (`p:path`) are dropped.
/// Lenient on purpose: slicers and exporters write all kinds of XML.
fn for_attrs<'a>(tag: &'a str, mut each: impl FnMut(&'a str, &'a str)) {
    let mut rest = tag;
    while let Some((before, after)) = rest.split_once('=') {
        rest = after.trim_start();
        let Some(quote) = rest.chars().next().filter(|c| matches!(c, '"' | '\'')) else {
            continue;
        };
        let Some((value, tail)) = rest[1..].split_once(quote) else {
            break;
        };
        rest = tail;
        if let Some(name) = before.split_whitespace().next_back() {
            each(name.rsplit(':').next().unwrap_or(name), value.trim());
        }
    }
}

fn attr<'a>(tag: &'a str, key: &str) -> Option<&'a str> {
    let mut found = None;
    for_attrs(tag, |name, value| {
        if name == key {
            found = Some(value);
        }
    });
    found
}

fn parse_hex(text: &str) -> Option<Rgb> {
    let hex = text.trim().trim_start_matches('#');
    if !(hex.len() == 6 || hex.len() == 8) || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let byte = |i: usize| u8::from_str_radix(&hex[i..i + 2], 16).ok();
    Some([byte(0)?, byte(2)?, byte(4)?])
}

fn parse_transform(text: &str) -> Option<Transform> {
    let mut out = [0.0; 12];
    let mut values = text.split_whitespace();
    for slot in &mut out {
        *slot = values.next()?.parse().ok()?;
    }
    values.next().is_none().then_some(out)
}

/// Reads one `.model` part tag by tag: the XML can be hundreds of MB, so it is never held in memory.
fn parse_part(
    mut xml: impl BufRead,
    part: &str,
    settings: &Settings,
    out: &mut Parsed,
) -> std::io::Result<()> {
    // Material resources of this part: group id -> colours.
    let mut groups: HashMap<u32, Vec<Rgb>> = HashMap::new();
    let mut group: Option<u32> = None;
    // The object being read, with the colour it gives its triangles by default.
    let mut object: Option<u32> = None;
    let mut object_colour: (Option<u32>, usize) = (None, 0);
    let mut vertices: Vec<[f32; 3]> = Vec::new();
    let mut mesh_start = 0usize;
    let mut chunk = Vec::new();

    loop {
        chunk.clear();
        xml.read_until(b'>', &mut chunk)?;
        // Without a closing '>' this is the end of the file.
        let Some(text) = chunk.strip_suffix(b">") else {
            return Ok(());
        };
        let text = str::from_utf8(text).map_err(std::io::Error::other)?;
        let Some((_, tag)) = text.split_once('<') else {
            continue;
        };
        let (closing, body) = match tag.strip_prefix('/') {
            Some(rest) => (true, rest),
            None => (false, tag),
        };
        let name = body
            .split(|c: char| c.is_whitespace() || c == '/')
            .next()
            .unwrap_or("");
        let local = name.rsplit(':').next().unwrap_or(name);

        if closing {
            match local {
                "mesh" => {
                    if let Some(id) = object {
                        out.objects.entry((part.to_string(), id)).or_default().span =
                            Some((mesh_start, out.tris.len()));
                    }
                }
                "object" => object = None,
                "colorgroup" | "basematerials" => group = None,
                _ => {}
            }
            continue;
        }

        match local {
            "object" => {
                let (mut id, mut pid, mut pindex) = (None, None, 0);
                for_attrs(tag, |k, v| match k {
                    "id" => id = v.parse().ok(),
                    "pid" => pid = v.parse().ok(),
                    "pindex" => pindex = v.parse().unwrap_or(0),
                    _ => {}
                });
                object = id;
                object_colour = (pid, pindex);
                if let Some(id) = id {
                    out.objects.entry((part.to_string(), id)).or_default();
                }
            }
            "mesh" => {
                vertices.clear();
                mesh_start = out.tris.len();
            }
            "vertex" => {
                let mut p = [None; 3];
                for_attrs(tag, |k, v| match k {
                    "x" => p[0] = v.parse().ok(),
                    "y" => p[1] = v.parse().ok(),
                    "z" => p[2] = v.parse().ok(),
                    _ => {}
                });
                if let [Some(x), Some(y), Some(z)] = p {
                    vertices.push([x, y, z]);
                }
            }
            "triangle" => {
                let (mut v, mut pid, mut p1) = ([None; 3], None, None);
                let mut painted = 0usize;
                for_attrs(tag, |k, val| match k {
                    "v1" => v[0] = val.parse::<f32>().ok(),
                    "v2" => v[1] = val.parse::<f32>().ok(),
                    "v3" => v[2] = val.parse::<f32>().ok(),
                    "pid" => pid = val.parse::<u32>().ok(),
                    "p1" => p1 = val.parse::<usize>().ok(),
                    "paint_color" | "mmu_segmentation" => painted = dominant_state(val),
                    _ => {}
                });
                let at = |i: Option<f32>| i.and_then(|i| vertices.get(i as usize));
                let (Some(a), Some(b), Some(c)) = (at(v[0]), at(v[1]), at(v[2])) else {
                    continue;
                };
                let colour = if painted > 0 {
                    settings.filaments.get(painted - 1).copied()
                } else {
                    let (pid, p1) = match pid {
                        Some(pid) => (Some(pid), p1.unwrap_or(object_colour.1)),
                        None => (object_colour.0, object_colour.1),
                    };
                    pid.and_then(|pid| groups.get(&pid)?.get(p1).copied())
                };
                out.tris.push([*a, *b, *c]);
                out.colours.push(colour);
            }
            "colorgroup" | "basematerials" => {
                group = attr(tag, "id").and_then(|v| v.parse().ok());
                if let Some(id) = group {
                    groups.entry(id).or_default();
                }
            }
            "color" | "base" => {
                let key = if local == "color" {
                    "color"
                } else {
                    "displaycolor"
                };
                if let (Some(id), Some(colour)) = (group, attr(tag, key).and_then(parse_hex)) {
                    groups.entry(id).or_default().push(colour);
                }
            }
            "component" => {
                let (mut id, mut path, mut transform) = (None, None, IDENTITY);
                for_attrs(tag, |k, v| match k {
                    "objectid" => id = v.parse().ok(),
                    "path" => path = Some(v.trim_start_matches('/').to_string()),
                    "transform" => transform = parse_transform(v).unwrap_or(IDENTITY),
                    _ => {}
                });
                if let (Some(owner), Some(id)) = (object, id) {
                    out.objects
                        .entry((part.to_string(), owner))
                        .or_default()
                        .components
                        .push(Component {
                            part: path,
                            id,
                            transform,
                        });
                }
            }
            // Other parts carry an empty `<build/>`, so the root is the part with items.
            "item" if out.build_part.as_deref().is_none_or(|p| p == part) => {
                out.build_part = Some(part.to_string());
                let (mut id, mut transform) = (None, IDENTITY);
                for_attrs(tag, |k, v| match k {
                    "objectid" => id = v.parse().ok(),
                    "transform" => transform = parse_transform(v).unwrap_or(IDENTITY),
                    _ => {}
                });
                if let Some(id) = id {
                    out.build.push((id, transform));
                }
            }
            _ => {}
        }
    }
}

// ---------- painted triangles ----------

/// The filament that covers most of a painted triangle: `0` for unpainted, else the filament number.
///
/// `code` is a hex string whose nibbles are read last to first. A nibble is either a leaf
/// (low 2 bits `0`, then 2 bits of state; state 3 means the next nibble holds `state - 3`),
/// or a split into `low 2 bits + 1` children, each coded the same way. Children are weighted
/// equally, which is exact for 3 and 4 children and close enough for the rest.
fn dominant_state(code: &str) -> usize {
    let nibbles: Vec<u8> = code
        .bytes()
        .rev()
        .filter_map(|b| (b as char).to_digit(16))
        .map(|d| d as u8)
        .collect();
    let mut weights: Vec<f32> = Vec::new();
    walk(&nibbles, &mut 0, 1.0, 0, &mut weights);
    let mut best = (0usize, 0.0f32);
    for (state, &weight) in weights.iter().enumerate() {
        if weight > best.1 {
            best = (state, weight);
        }
    }
    best.0
}

fn walk(nibbles: &[u8], at: &mut usize, weight: f32, depth: usize, weights: &mut Vec<f32>) {
    let Some(&nibble) = nibbles.get(*at) else {
        return;
    };
    *at += 1;
    let split = (nibble & 3) as usize;
    if split == 0 {
        let mut state = (nibble >> 2) as usize;
        if state == 3 {
            state = 3 + nibbles.get(*at).copied().unwrap_or(0) as usize;
            *at += 1;
        }
        if weights.len() <= state {
            weights.resize(state + 1, 0.0);
        }
        weights[state] += weight;
    } else if depth < MAX_DEPTH {
        let children = split + 1;
        for _ in 0..children {
            walk(nibbles, at, weight / children as f32, depth + 1, weights);
        }
    }
}

// ---------- putting it together ----------

fn apply(t: &Transform, p: [f32; 3]) -> [f32; 3] {
    [
        p[0] * t[0] + p[1] * t[3] + p[2] * t[6] + t[9],
        p[0] * t[1] + p[1] * t[4] + p[2] * t[7] + t[10],
        p[0] * t[2] + p[1] * t[5] + p[2] * t[8] + t[11],
    ]
}

/// The transform that applies `first`, then `second` (3MF uses row vectors).
fn then(first: &Transform, second: &Transform) -> Transform {
    let mut out = [0.0; 12];
    for col in 0..3 {
        for row in 0..3 {
            out[row * 3 + col] = (0..3)
                .map(|k| first[row * 3 + k] * second[k * 3 + col])
                .sum();
        }
        out[9 + col] = apply(second, [first[9], first[10], first[11]])[col];
    }
    out
}

/// One mesh object placed in the model.
struct Placement {
    span: (usize, usize),
    transform: Transform,
    extruder: usize,
}

fn assemble(parsed: Parsed, settings: &Settings) -> ColouredMesh {
    let mut placements = Vec::new();
    if let Some(root) = &parsed.build_part {
        for (id, transform) in &parsed.build {
            // The settings name the top-level object; everything inside it uses its filament.
            let extruder = settings.extruders.get(id).copied().unwrap_or(1);
            place(
                &parsed,
                (root.clone(), *id),
                *transform,
                extruder,
                0,
                &mut placements,
            );
        }
    }
    if placements.is_empty() {
        // No usable build section: lay every mesh out as it is.
        let mut all: Vec<_> = parsed
            .objects
            .iter()
            .filter_map(|((_, id), o)| Some((o.span?, *id)))
            .collect();
        all.sort_unstable();
        placements = all
            .into_iter()
            .map(|(span, id)| Placement {
                span,
                transform: IDENTITY,
                extruder: settings.extruders.get(&id).copied().unwrap_or(1),
            })
            .collect();
    }

    let mut tris = Vec::new();
    let mut colours: Vec<Option<Rgb>> = Vec::new();
    for placement in &placements {
        let fallback = settings
            .filaments
            .get(placement.extruder.saturating_sub(1))
            .copied();
        for i in placement.span.0..placement.span.1.min(parsed.tris.len()) {
            if tris.len() >= MAX_OUTPUT_TRIANGLES {
                break;
            }
            let t = parsed.tris[i];
            tris.push(if placement.transform == IDENTITY {
                t
            } else {
                t.map(|p| apply(&placement.transform, p))
            });
            colours.push(parsed.colours[i].or(fallback));
        }
    }

    let distinct: FxHashSet<Rgb> = colours.iter().flatten().copied().collect();
    let colours =
        (distinct.len() >= 2).then(|| colours.into_iter().map(|c| c.unwrap_or(NEUTRAL)).collect());
    ColouredMesh { tris, colours }
}

fn place(
    parsed: &Parsed,
    key: Key,
    transform: Transform,
    extruder: usize,
    depth: usize,
    out: &mut Vec<Placement>,
) {
    let Some(object) = parsed.objects.get(&key) else {
        return;
    };
    if let Some(span) = object.span {
        out.push(Placement {
            span,
            transform,
            extruder,
        });
    }
    if depth >= MAX_DEPTH {
        return;
    }
    for c in &object.components {
        let child = (c.part.clone().unwrap_or_else(|| key.0.clone()), c.id);
        place(
            parsed,
            child,
            then(&c.transform, &transform),
            extruder,
            depth + 1,
            out,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn decodes_painted_triangles() {
        // A whole triangle painted with filament 1 or 2.
        assert_eq!(dominant_state("4"), 1);
        assert_eq!(dominant_state("8"), 2);
        assert_eq!(dominant_state("0"), 0);
        // States from 3 on use a second nibble: "0C" is filament 3, "1C" filament 4.
        assert_eq!(dominant_state("0C"), 3);
        assert_eq!(dominant_state("1C"), 4);
        // Split in four (read last to first: 3, then 0 0 4 0): one quarter painted, so unpainted wins.
        assert_eq!(dominant_state("04003"), 0);
        // Split in four with three quarters painted with filament 2.
        assert_eq!(dominant_state("88483"), 2);
        // Nested split: 3, '4' leaf, '3' split into 4 4 0 4, '4', '4'.
        assert_eq!(dominant_state("444044343"), 1);
        // Garbage and truncated input never panic.
        assert_eq!(dominant_state(""), 0);
        assert_eq!(dominant_state("3"), 0);
        assert_eq!(dominant_state(&"3".repeat(10_000)), 0);
    }

    #[test]
    fn reads_colours() {
        assert_eq!(parse_hex("#FF8000"), Some([255, 128, 0]));
        assert_eq!(parse_hex("#ff800080"), Some([255, 128, 0]));
        assert_eq!(parse_hex("FF8000"), Some([255, 128, 0]));
        assert_eq!(parse_hex("#FF80"), None);
        assert_eq!(parse_hex("red"), None);
    }

    #[test]
    fn reads_the_filament_of_each_object() {
        let config = r#"<config>
            <object id="2"><metadata key="name" value="a"/><metadata key="extruder" value="3"/>
              <part id="1"><metadata key="extruder" value="2"/></part></object>
            <object id="4"><metadata type="object" key="extruder" value="2"/></object>
          </config>"#;
        let found = object_extruders(config);
        assert_eq!(found.get(&2), Some(&3), "the part's own setting is ignored");
        assert_eq!(found.get(&4), Some(&2));
    }

    #[test]
    fn composes_transforms_in_3mf_order() {
        let shift_x = [1., 0., 0., 0., 1., 0., 0., 0., 1., 10., 0., 0.];
        let scale_2 = [2., 0., 0., 0., 2., 0., 0., 0., 2., 0., 0., 0.];
        // Scale first, then shift: (1, 0, 0) -> (2, 0, 0) -> (12, 0, 0).
        let both = then(&scale_2, &shift_x);
        assert_eq!(apply(&both, [1., 0., 0.]), [12., 0., 0.]);
        assert_eq!(parse_transform("1 0 0 0 1 0 0 0 1 5 6 7").unwrap()[11], 7.0);
        assert!(parse_transform("1 0 0").is_none());
    }

    const TWO_COLOURS: &[u8] = br##"<?xml version="1.0"?>
        <model xmlns="http://schemas.microsoft.com/3dmanufacturing/core/2015/02"
               xmlns:m="http://schemas.microsoft.com/3dmanufacturing/material/2015/02">
          <resources>
            <m:colorgroup id="5"><m:color color="#FF0000FF"/><m:color color="#0000FF"/></m:colorgroup>
            <object id="1" pid="5" pindex="0"><mesh>
              <vertices><vertex x="0" y="0" z="0"/><vertex x="10" y="0" z="0"/><vertex x="0" y="10" z="0"/><vertex x="0" y="0" z="10"/></vertices>
              <triangles>
                <triangle v1="0" v2="1" v3="2"/>
                <triangle v1="0" v2="1" v3="3" pid="5" p1="1"/>
              </triangles></mesh></object>
          </resources>
          <build><item objectid="1"/></build>
        </model>"##;

    fn write_3mf(path: &Path, files: &[(&str, &[u8])]) {
        let mut zip = zip::ZipWriter::new(std::fs::File::create(path).unwrap());
        for (name, data) in files {
            zip.start_file(*name, zip::write::SimpleFileOptions::default())
                .unwrap();
            zip.write_all(data).unwrap();
        }
        zip.finish().unwrap();
    }

    fn tmp(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("lima-colour-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        dir.join(name)
    }

    #[test]
    fn colours_from_material_groups() {
        let path = tmp("groups.3mf");
        write_3mf(&path, &[("3D/3dmodel.model", TWO_COLOURS)]);
        let m = mesh(&path).unwrap();
        assert_eq!(m.tris.len(), 2);
        // The object's colour, then the triangle's own.
        assert_eq!(m.colours.unwrap(), vec![[255, 0, 0], [0, 0, 255]]);
    }

    #[test]
    fn one_colour_is_not_a_coloured_model() {
        let path = tmp("single.3mf");
        let model = String::from_utf8_lossy(TWO_COLOURS).replace(" pid=\"5\" p1=\"1\"", "");
        write_3mf(&path, &[("3D/3dmodel.model", model.as_bytes())]);
        let m = mesh(&path).unwrap();
        assert_eq!(m.tris.len(), 2);
        assert!(m.colours.is_none());
    }

    /// A Bambu-style project: the build item points at an object whose mesh lives in another
    /// part; one filament per object, and one painted triangle.
    #[test]
    fn colours_from_filaments_painting_and_components() {
        let root = br#"<model><resources>
              <object id="2" type="model"><components>
                <component p:path="/3D/Objects/object_2.model" objectid="1" transform="1 0 0 0 1 0 0 0 1 0 0 0"/>
              </components></object>
              <object id="4" type="model"><components>
                <component p:path="/3D/Objects/object_2.model" objectid="1"/>
              </components></object>
            </resources>
            <build><item objectid="2" transform="1 0 0 0 1 0 0 0 1 100 0 0"/><item objectid="4"/></build></model>"#;
        let part = br#"<model><resources><object id="1"><mesh>
              <vertices><vertex x="0" y="0" z="0"/><vertex x="1" y="0" z="0"/><vertex x="0" y="1" z="0"/></vertices>
              <triangles><triangle v1="0" v2="1" v3="2"/><triangle v1="0" v2="1" v3="2" paint_color="8"/></triangles>
            </mesh></object></resources><build/></model>"#;
        let settings = br##"{"filament_colour": ["#111111", "#22AA22", "#3333FF"]}"##;
        let objects = br#"<config>
              <object id="2"><metadata key="extruder" value="1"/></object>
              <object id="4"><metadata key="extruder" value="3"/></object></config>"#;
        let path = tmp("bambu.3mf");
        write_3mf(
            &path,
            &[
                ("3D/3dmodel.model", root),
                ("3D/Objects/object_2.model", part),
                ("Metadata/project_settings.config", settings),
                ("Metadata/model_settings.config", objects),
            ],
        );

        let m = mesh(&path).unwrap();
        // The same mesh placed twice: 4 triangles.
        assert_eq!(m.tris.len(), 4);
        assert_eq!(
            m.tris[0][1],
            [101.0, 0.0, 0.0],
            "the build transform is applied"
        );
        assert_eq!(m.tris[2][1], [1.0, 0.0, 0.0]);
        assert_eq!(
            m.colours.unwrap(),
            vec![
                [0x11, 0x11, 0x11], // object 2: filament 1
                [0x22, 0xAA, 0x22], // painted with filament 2
                [0x33, 0x33, 0xFF], // object 4: filament 3
                [0x22, 0xAA, 0x22],
            ]
        );
    }

    #[test]
    fn stl_and_plain_3mf_have_no_colours() {
        let path = tmp("plain.3mf");
        let model = br#"<model><resources><object id="1"><mesh>
              <vertices><vertex x="0" y="0" z="0"/><vertex x="1" y="0" z="0"/><vertex x="0" y="1" z="0"/></vertices>
              <triangles><triangle v1="0" v2="1" v3="2"/></triangles></mesh></object></resources></model>"#;
        write_3mf(&path, &[("3D/3dmodel.model", model)]);
        let m = mesh(&path).unwrap();
        assert_eq!(m.tris.len(), 1);
        assert!(m.colours.is_none());
    }
}

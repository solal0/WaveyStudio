//! The importer contract (spec §6.7) and the built-in importers.
//!
//! An importer reads a source file already copied into the project and
//! says what it is to a game (its [`Kind`]) and what it found. It never
//! changes the source, never touches the network, and must give the same
//! answer for the same bytes and settings. A failure or a panic leaves the
//! file as raw data marked `import_failed`.
//!
//! In R1 every runtime payload is the source itself (spec §7.5): textures,
//! sounds and fonts are decoded by the engine as they are, so nothing here
//! writes cooked files yet. 3D formats (glTF, OBJ, FBX) are recognized and
//! kept as raw data until the model importer lands.

use std::io::Cursor;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::atomic::{AtomicBool, Ordering};

use serde_json::{json, Map, Value};

use crate::detect::{Detection, Family};
use crate::Kind;

/// The importer of last resort: any file, byte for byte.
pub const RAW: &str = "wavey.importer.raw";

/// Largest decoded image an importer will inspect (16k × 16k RGBA).
const MAX_PIXELS: u64 = 16_384 * 16_384;

/// What an importer is handed.
pub struct Input<'a> {
    pub name: &'a str,
    /// The file on disk, for formats that name files beside them (a
    /// glTF's `.bin`, an OBJ's `.mtl`).
    pub path: &'a std::path::Path,
    /// The asset's GUID, for the `wavey://` references a payload makes.
    pub guid: &'a str,
    pub bytes: &'a [u8],
    pub detection: &'a Detection,
    pub settings: &'a Value,
    /// Set when the user cancels: stop at the next checkpoint.
    pub cancel: &'a AtomicBool,
}

impl Input<'_> {
    pub fn cancelled(&self) -> bool {
        self.cancel.load(Ordering::Relaxed)
    }
}

/// What an importer found.
#[derive(Clone, Debug, PartialEq)]
pub struct Output {
    pub kind: Kind,
    pub info: Map<String, Value>,
    pub warnings: Vec<String>,
    /// Generated sub-assets (§6.7): a model's meshes, textures and prefab,
    /// each read as `wavey://<guid>/<key>`.
    pub payloads: Vec<Payload>,
}

/// One generated sub-asset.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Payload {
    pub key: String,
    pub kind: Kind,
    pub bytes: Vec<u8>,
}

impl Output {
    fn of(kind: Kind) -> Output {
        Output {
            kind,
            info: Map::new(),
            warnings: Vec::new(),
            payloads: Vec::new(),
        }
    }

    fn with(mut self, key: &str, value: Value) -> Output {
        self.info.insert(key.into(), value);
        self
    }
}

pub trait Importer: Send + Sync {
    /// `wavey.importer.<name>`.
    fn id(&self) -> &'static str;
    /// Raised whenever the output changes: older imports become stale.
    fn version(&self) -> u32;
    fn accepts(&self, detection: &Detection) -> bool;
    fn default_settings(&self) -> Value {
        Value::Object(Map::new())
    }
    fn import(&self, input: &Input) -> Result<Output, String>;
}

/// The importers, in the order they are asked; [`Raw`] answers last.
pub struct Registry {
    importers: Vec<Box<dyn Importer>>,
}

impl std::fmt::Debug for Registry {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let ids: Vec<_> = self.importers.iter().map(|i| i.id()).collect();
        f.debug_tuple("Registry").field(&ids).finish()
    }
}

impl Default for Registry {
    fn default() -> Self {
        Registry::builtin()
    }
}

impl Registry {
    pub fn builtin() -> Registry {
        Registry {
            importers: vec![
                Box::new(Image),
                Box::new(Audio),
                Box::new(Font),
                Box::new(RobloxModel),
                Box::new(RobloxMesh),
                Box::new(Scene),
                Box::new(Video),
                Box::new(crate::model::Model),
                Box::new(Script),
                Box::new(Text),
                Box::new(Raw),
            ],
        }
    }

    /// The importer for `detection` (always one: [`Raw`] takes anything).
    pub fn for_detection(&self, detection: &Detection) -> &dyn Importer {
        self.importers
            .iter()
            .find(|i| i.accepts(detection))
            .map(|i| i.as_ref())
            .unwrap_or(&Raw)
    }

    pub fn by_id(&self, id: &str) -> Option<&dyn Importer> {
        self.importers
            .iter()
            .find(|i| i.id() == id)
            .map(|i| i.as_ref())
    }

    /// Runs `importer`, turning a panic into an error (spec §6.7 rule 3).
    pub fn run(importer: &dyn Importer, input: &Input) -> Result<Output, String> {
        if input.cancelled() {
            return Err("cancelled".into());
        }
        match catch_unwind(AssertUnwindSafe(|| importer.import(input))) {
            Ok(result) => result,
            Err(panic) => {
                let message = panic
                    .downcast_ref::<&str>()
                    .map(|s| s.to_string())
                    .or_else(|| panic.downcast_ref::<String>().cloned())
                    .unwrap_or_else(|| "unknown panic".into());
                Err(format!("the {} importer crashed: {message}", importer.id()))
            }
        }
    }
}

/// Any file, kept byte for byte as [`Kind::Data`]. Says so when the file
/// is a format Wavey recognizes but cannot convert yet.
pub struct Raw;

impl Importer for Raw {
    fn id(&self) -> &'static str {
        RAW
    }
    fn version(&self) -> u32 {
        1
    }
    fn accepts(&self, _: &Detection) -> bool {
        true
    }
    fn import(&self, input: &Input) -> Result<Output, String> {
        let mut output = Output::of(Kind::Data);
        let format = input.detection.format;
        let note = match input.detection.family {
            Family::ImageOther => Some("this image format isn't converted yet"),
            Family::ImageHdr => Some("HDR images are kept for lighting work to come"),
            Family::AudioOther => Some("this audio format isn't decoded"),
            Family::FontOther => Some("only TTF and OTF fonts are loaded"),
            Family::Model3d => Some("this 3D format isn't converted; export glTF, OBJ or FBX"),
            // wavey: MP4, MOV, AVI: a VideoFrame plays WebM.
            _ if format.starts_with("video.") => {
                Some("a VideoFrame plays WebM (VP8 or VP9) only; convert it to .webm")
            }
            _ => None,
        };
        if let Some(note) = note {
            output.warnings.push(format!(
                "recognized as {format}, but {note}; kept as raw data"
            ));
        }
        Ok(output)
    }
}

/// Text a game reads: checked as UTF-8 (a BOM is kept), or UTF-16 with
/// a BOM.
pub struct Text;

fn encoding(bytes: &[u8]) -> Result<&'static str, String> {
    if bytes.starts_with(&[0xff, 0xfe]) {
        return Ok("utf-16le");
    }
    if bytes.starts_with(&[0xfe, 0xff]) {
        return Ok("utf-16be");
    }
    match std::str::from_utf8(bytes) {
        Ok(_) if bytes.starts_with(&[0xef, 0xbb, 0xbf]) => Ok("utf-8-bom"),
        Ok(_) => Ok("utf-8"),
        Err(err) => Err(format!("not valid UTF-8 at byte {}", err.valid_up_to())),
    }
}

impl Importer for Text {
    fn id(&self) -> &'static str {
        "wavey.importer.text"
    }
    fn version(&self) -> u32 {
        1
    }
    fn accepts(&self, d: &Detection) -> bool {
        matches!(d.family, Family::Text | Family::Vector)
    }
    fn import(&self, input: &Input) -> Result<Output, String> {
        Ok(Output::of(Kind::Text).with("encoding", json!(encoding(input.bytes)?)))
    }
}

/// `.luau` and `.lua`: offered as scripts; readable as text.
pub struct Script;

impl Importer for Script {
    fn id(&self) -> &'static str {
        "wavey.importer.script"
    }
    fn version(&self) -> u32 {
        1
    }
    fn accepts(&self, d: &Detection) -> bool {
        d.family == Family::Script
    }
    fn import(&self, input: &Input) -> Result<Output, String> {
        Ok(Output::of(Kind::Script).with("encoding", json!(encoding(input.bytes)?)))
    }
}

/// Images the engine decodes as they are.
pub struct Image;

impl Importer for Image {
    fn id(&self) -> &'static str {
        "wavey.importer.image"
    }
    fn version(&self) -> u32 {
        1
    }
    fn accepts(&self, d: &Detection) -> bool {
        d.family == Family::Image
    }
    fn import(&self, input: &Input) -> Result<Output, String> {
        let (width, height) = wavey_assets::image_dimensions(input.bytes)
            .ok_or_else(|| format!("could not read this {}", input.detection.format))?;
        if width as u64 * height as u64 > MAX_PIXELS {
            return Err(format!("{width}×{height} is larger than Wavey decodes"));
        }
        let asset = wavey_assets::Asset {
            bytes: input.bytes.to_vec(),
            kind: wavey_assets::sniff(input.bytes),
        };
        let image = wavey_assets::decode_image(&asset).map_err(|e| e.to_string())?;
        let alpha = image.pixels().any(|p| p.0[3] != u8::MAX);
        Ok(Output::of(Kind::Texture)
            .with("width", json!(width))
            .with("height", json!(height))
            .with("alpha", json!(alpha)))
    }
}

/// WAV, MP3, Ogg Vorbis, FLAC: what the engine's decoder reports.
pub struct Audio;

impl Importer for Audio {
    fn id(&self) -> &'static str {
        "wavey.importer.audio"
    }
    fn version(&self) -> u32 {
        1
    }
    fn accepts(&self, d: &Detection) -> bool {
        d.family == Family::Audio
    }
    fn import(&self, input: &Input) -> Result<Output, String> {
        use symphonia::core::formats::FormatOptions;
        use symphonia::core::io::MediaSourceStream;
        use symphonia::core::meta::MetadataOptions;
        use symphonia::core::probe::Hint;

        let stream = MediaSourceStream::new(
            Box::new(Cursor::new(input.bytes.to_vec())),
            Default::default(),
        );
        let mut hint = Hint::new();
        hint.with_extension(&crate::detect::extension(input.name));
        let probed = symphonia::default::get_probe()
            .format(
                &hint,
                stream,
                &FormatOptions::default(),
                &MetadataOptions::default(),
            )
            .map_err(|e| format!("could not read this audio: {e}"))?;
        let track = probed.format.default_track().ok_or("no audio track")?;
        let params = &track.codec_params;
        let rate = params.sample_rate.ok_or("no sample rate")?;
        let mut output = Output::of(Kind::Audio).with("sampleRate", json!(rate));
        if let Some(channels) = params.channels {
            output = output.with("channels", json!(channels.count()));
        }
        if let Some(frames) = params.n_frames {
            let seconds = frames as f64 / rate as f64;
            output = output.with("duration", json!((seconds * 1000.0).round() / 1000.0));
        }
        Ok(output)
    }
}

/// TTF and OTF: the family a `Font` names it by.
pub struct Font;

impl Importer for Font {
    fn id(&self) -> &'static str {
        "wavey.importer.font"
    }
    fn version(&self) -> u32 {
        1
    }
    fn accepts(&self, d: &Detection) -> bool {
        d.family == Family::Font
    }
    fn import(&self, input: &Input) -> Result<Output, String> {
        let face = ttf_parser::Face::parse(input.bytes, 0)
            .map_err(|e| format!("could not read this font: {e}"))?;
        let name = |id| {
            face.names()
                .into_iter()
                .filter(|n| n.name_id == id && n.is_unicode())
                .find_map(|n| n.to_string())
        };
        let family = name(ttf_parser::name_id::TYPOGRAPHIC_FAMILY)
            .or_else(|| name(ttf_parser::name_id::FAMILY))
            .ok_or("the font names no family")?;
        Ok(Output::of(Kind::Font)
            .with("family", json!(family))
            .with("weight", json!(face.weight().to_number()))
            .with("italic", json!(face.is_italic())))
    }
}

/// `.rbxm`/`.rbxmx`: inserted as they are.
pub struct RobloxModel;

impl Importer for RobloxModel {
    fn id(&self) -> &'static str {
        "wavey.importer.rbxm"
    }
    fn version(&self) -> u32 {
        1
    }
    fn accepts(&self, d: &Detection) -> bool {
        d.family == Family::RobloxModel
    }
    fn import(&self, input: &Input) -> Result<Output, String> {
        let dom = read_dom(input.bytes)?;
        let roots = dom.root_refs().len();
        Ok(Output::of(Kind::Model).with("roots", json!(roots)))
    }
}

fn read_dom(bytes: &[u8]) -> Result<wavey_dom::WeakDom, String> {
    if wavey_xml::is_xml(bytes) {
        let text = std::str::from_utf8(bytes).map_err(|e| e.to_string())?;
        wavey_xml::deserialize(text).map_err(|e| e.to_string())
    } else {
        wavey_binary::deserialize(bytes).map_err(|e| e.to_string())
    }
}

/// A Roblox `.mesh`.
pub struct RobloxMesh;

impl Importer for RobloxMesh {
    fn id(&self) -> &'static str {
        "wavey.importer.mesh"
    }
    fn version(&self) -> u32 {
        1
    }
    fn accepts(&self, d: &Detection) -> bool {
        d.family == Family::RobloxMesh
    }
    fn import(&self, input: &Input) -> Result<Output, String> {
        let mesh = wavey_mesh::parse(input.bytes).map_err(|e| e.to_string())?;
        Ok(Output::of(Kind::Mesh)
            .with("vertices", json!(mesh.vertices.len()))
            .with("triangles", json!(mesh.indices.len() / 3)))
    }
}

/// `.wavey`, `.rbxl`, `.rbxlx`: scenes, opened rather than inserted.
pub struct Scene;

impl Importer for Scene {
    fn id(&self) -> &'static str {
        "wavey.importer.scene"
    }
    fn version(&self) -> u32 {
        1
    }
    fn accepts(&self, d: &Detection) -> bool {
        matches!(d.family, Family::Scene | Family::RobloxPlace)
    }
    fn import(&self, _input: &Input) -> Result<Output, String> {
        Ok(Output::of(Kind::Scene))
    }
}

/// WebM, played by `VideoFrame`.
pub struct Video;

impl Importer for Video {
    fn id(&self) -> &'static str {
        "wavey.importer.video"
    }
    fn version(&self) -> u32 {
        1
    }
    fn accepts(&self, d: &Detection) -> bool {
        d.family == Family::Video
    }
    fn import(&self, _input: &Input) -> Result<Output, String> {
        Ok(Output::of(Kind::Video))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::detect::detect;

    fn run(name: &str, bytes: &[u8]) -> (String, Result<Output, String>) {
        let detection = detect(name, bytes);
        let registry = Registry::builtin();
        let importer = registry.for_detection(&detection);
        let cancel = AtomicBool::new(false);
        let input = Input {
            name,
            path: std::path::Path::new(name),
            guid: "00000000-0000-4000-8000-000000000000",
            bytes,
            detection: &detection,
            settings: &Value::Null,
            cancel: &cancel,
        };
        (importer.id().to_string(), Registry::run(importer, &input))
    }

    fn png(w: u32, h: u32, alpha: u8) -> Vec<u8> {
        let mut out = Vec::new();
        let image = image::RgbaImage::from_pixel(w, h, image::Rgba([10, 20, 30, alpha]));
        image
            .write_to(&mut Cursor::new(&mut out), image::ImageFormat::Png)
            .unwrap();
        out
    }

    #[test]
    fn image_records_size_and_alpha() {
        let (id, out) = run("a.png", &png(3, 2, 128));
        assert_eq!(id, "wavey.importer.image");
        let out = out.unwrap();
        assert_eq!(out.kind, Kind::Texture);
        assert_eq!(out.info["width"], 3);
        assert_eq!(out.info["alpha"], true);
        assert_eq!(
            run("b.png", &png(1, 1, 255)).1.unwrap().info["alpha"],
            false
        );
    }

    #[test]
    fn webm_is_a_video_and_mp4_says_to_convert() {
        let webm = [0x1A, 0x45, 0xDF, 0xA3, 0x42, 0x82, 0x84, b'w', b'e', b'b', b'm'];
        assert_eq!(run("clip.webm", &webm).1.unwrap().kind, Kind::Video);
        let mp4 = [0, 0, 0, 24, b'f', b't', b'y', b'p', b'i', b's', b'o', b'm'];
        let out = run("clip.mp4", &mp4).1.unwrap();
        assert_eq!(out.kind, Kind::Data);
        assert!(out.warnings[0].contains(".webm"), "{:?}", out.warnings);
    }

    #[test]
    fn broken_image_fails_cleanly() {
        let (_, out) = run(
            "a.png",
            &[0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a, 1],
        );
        assert!(out.is_err());
    }

    #[test]
    fn wav_records_length() {
        let mut wav = Vec::new();
        let rate = 8000u32;
        let samples = vec![0i16; 4000];
        let data_len = (samples.len() * 2) as u32;
        wav.extend_from_slice(b"RIFF");
        wav.extend_from_slice(&(36 + data_len).to_le_bytes());
        wav.extend_from_slice(b"WAVEfmt ");
        wav.extend_from_slice(&16u32.to_le_bytes());
        wav.extend_from_slice(&1u16.to_le_bytes());
        wav.extend_from_slice(&1u16.to_le_bytes());
        wav.extend_from_slice(&rate.to_le_bytes());
        wav.extend_from_slice(&(rate * 2).to_le_bytes());
        wav.extend_from_slice(&2u16.to_le_bytes());
        wav.extend_from_slice(&16u16.to_le_bytes());
        wav.extend_from_slice(b"data");
        wav.extend_from_slice(&data_len.to_le_bytes());
        for s in samples {
            wav.extend_from_slice(&s.to_le_bytes());
        }
        let out = run("jump.wav", &wav).1.unwrap();
        assert_eq!(out.kind, Kind::Audio);
        assert_eq!(out.info["duration"], 0.5);
        assert_eq!(out.info["channels"], 1);
    }

    #[test]
    fn core_content_font_has_its_family() {
        let bytes = wavey_core_content_font();
        let out = run("Manrope-Bold.ttf", &bytes).1.unwrap();
        assert_eq!(out.kind, Kind::Font);
        assert_eq!(out.info["family"], "Manrope");
    }

    fn wavey_core_content_font() -> Vec<u8> {
        wavey_core_content::get("fonts/wavey/Manrope-Bold.ttf")
            .expect("Core Content ships Manrope")
            .to_vec()
    }

    #[test]
    fn unknown_formats_stay_raw_and_models_go_to_the_model_importer() {
        let (id, out) = run("thing.xyz", &[0, 159, 146, 150]);
        assert_eq!(id, RAW);
        assert_eq!(out.unwrap().kind, Kind::Data);
        let (id, out) = run("ship.glb", b"glTF\x02\0\0\0");
        assert_eq!(id, "wavey.importer.model");
        assert!(out.unwrap_err().contains("glTF"));
    }

    #[test]
    fn text_checks_utf8() {
        assert_eq!(
            run("a.csv", b"\xef\xbb\xbfa,b").1.unwrap().info["encoding"],
            "utf-8-bom"
        );
        assert_eq!(run("s.luau", b"print(1)").1.unwrap().kind, Kind::Script);
    }

    #[test]
    fn panics_become_errors() {
        struct Boom;
        impl Importer for Boom {
            fn id(&self) -> &'static str {
                "boom"
            }
            fn version(&self) -> u32 {
                1
            }
            fn accepts(&self, _: &Detection) -> bool {
                true
            }
            fn import(&self, _: &Input) -> Result<Output, String> {
                panic!("bad file")
            }
        }
        let detection = detect("x", b"x");
        let cancel = AtomicBool::new(false);
        let input = Input {
            name: "x",
            path: std::path::Path::new("x"),
            guid: "00000000-0000-4000-8000-000000000000",
            bytes: b"x",
            detection: &detection,
            settings: &Value::Null,
            cancel: &cancel,
        };
        let err = Registry::run(&Boom, &input).unwrap_err();
        assert!(err.contains("bad file"), "{err}");
    }
}

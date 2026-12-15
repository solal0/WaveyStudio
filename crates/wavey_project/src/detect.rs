//! What a file is (spec §6.3): its signature first, then its extension,
//! then whether its bytes read as text. A signature that disagrees with
//! the extension wins, with a warning. The result is only metadata: no
//! file is ever refused for what it is.

use wavey_assets::AssetKind;

use crate::meta::Detected;

/// How many leading bytes [`detect`] wants.
pub const HEAD: usize = 64 * 1024;

/// Which importer family a format belongs to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Family {
    /// PNG, JPEG, WebP, BMP, TGA, DDS: decoded as they are.
    Image,
    /// TIFF, GIF: recognized; no converter yet.
    ImageOther,
    /// Radiance HDR, OpenEXR: kept as source for later lighting work.
    ImageHdr,
    /// WAV, MP3, Ogg Vorbis, FLAC.
    Audio,
    /// Opus, AAC, WMA…: recognized, not decoded.
    AudioOther,
    /// TTF, OTF.
    Font,
    /// TTC, WOFF, WOFF2: recognized, not loaded.
    FontOther,
    /// glTF, GLB, OBJ, FBX.
    Model3d,
    /// `.rbxm`, `.rbxmx`.
    RobloxModel,
    /// `.rbxl`, `.rbxlx`: a scene, imported only when asked.
    RobloxPlace,
    /// `.wavey`.
    Scene,
    /// A Roblox `.mesh`.
    RobloxMesh,
    /// WebM.
    Video,
    /// `.luau`, `.lua`.
    Script,
    /// Text a game reads (JSON, CSV, …).
    Text,
    /// SVG.
    Vector,
    Archive,
    Document,
    Unknown,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Method {
    Magic,
    Extension,
    Content,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Confidence {
    Low,
    Medium,
    High,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Detection {
    /// `image.png`, `audio.wav`, `data`, …
    pub format: &'static str,
    pub mime: &'static str,
    pub family: Family,
    pub method: Method,
    pub confidence: Confidence,
    /// Extension and signature disagree, and so on.
    pub warning: Option<String>,
}

impl Detection {
    pub fn record(&self) -> Detected {
        Detected {
            kind: self.format.into(),
            mime: self.mime.into(),
            method: match self.method {
                Method::Magic => "magic",
                Method::Extension => "extension",
                Method::Content => "content",
            }
            .into(),
            confidence: match self.confidence {
                Confidence::Low => "low",
                Confidence::Medium => "medium",
                Confidence::High => "high",
            }
            .into(),
        }
    }
}

type Format = (&'static str, &'static str, Family);

const DATA: Format = ("data", "application/octet-stream", Family::Unknown);
const TEXT: Format = ("text.plain", "text/plain", Family::Text);

/// By extension (lower case, without the dot).
const EXTENSIONS: &[(&str, Format)] = &[
    ("png", ("image.png", "image/png", Family::Image)),
    ("jpg", ("image.jpeg", "image/jpeg", Family::Image)),
    ("jpeg", ("image.jpeg", "image/jpeg", Family::Image)),
    ("webp", ("image.webp", "image/webp", Family::Image)),
    ("bmp", ("image.bmp", "image/bmp", Family::Image)),
    ("tga", ("image.tga", "image/x-tga", Family::Image)),
    ("dds", ("image.dds", "image/vnd-ms.dds", Family::Image)),
    ("tif", ("image.tiff", "image/tiff", Family::ImageOther)),
    ("tiff", ("image.tiff", "image/tiff", Family::ImageOther)),
    ("gif", ("image.gif", "image/gif", Family::ImageOther)),
    ("hdr", ("image.hdr", "image/vnd.radiance", Family::ImageHdr)),
    ("exr", ("image.exr", "image/x-exr", Family::ImageHdr)),
    (
        "psd",
        ("image.psd", "image/vnd.adobe.photoshop", Family::Document),
    ),
    ("wav", ("audio.wav", "audio/wav", Family::Audio)),
    ("mp3", ("audio.mp3", "audio/mpeg", Family::Audio)),
    ("ogg", ("audio.ogg", "audio/ogg", Family::Audio)),
    ("flac", ("audio.flac", "audio/flac", Family::Audio)),
    ("opus", ("audio.opus", "audio/opus", Family::AudioOther)),
    ("m4a", ("audio.m4a", "audio/mp4", Family::AudioOther)),
    ("aac", ("audio.aac", "audio/aac", Family::AudioOther)),
    ("wma", ("audio.wma", "audio/x-ms-wma", Family::AudioOther)),
    ("ttf", ("font.ttf", "font/ttf", Family::Font)),
    ("otf", ("font.otf", "font/otf", Family::Font)),
    ("ttc", ("font.ttc", "font/collection", Family::FontOther)),
    ("woff", ("font.woff", "font/woff", Family::FontOther)),
    ("woff2", ("font.woff2", "font/woff2", Family::FontOther)),
    ("gltf", ("model.gltf", "model/gltf+json", Family::Model3d)),
    ("glb", ("model.glb", "model/gltf-binary", Family::Model3d)),
    ("obj", ("model.obj", "model/obj", Family::Model3d)),
    (
        "fbx",
        ("model.fbx", "application/octet-stream", Family::Model3d),
    ),
    (
        "rbxm",
        (
            "model.rbxm",
            "application/x-roblox-model",
            Family::RobloxModel,
        ),
    ),
    (
        "rbxmx",
        ("model.rbxmx", "application/xml", Family::RobloxModel),
    ),
    (
        "rbxl",
        (
            "scene.rbxl",
            "application/x-roblox-place",
            Family::RobloxPlace,
        ),
    ),
    (
        "rbxlx",
        ("scene.rbxlx", "application/xml", Family::RobloxPlace),
    ),
    (
        "wavey",
        ("scene.wavey", "application/x-wavey-scene", Family::Scene),
    ),
    (
        "mesh",
        (
            "mesh.roblox",
            "application/octet-stream",
            Family::RobloxMesh,
        ),
    ),
    ("webm", ("video.webm", "video/webm", Family::Video)),
    ("mp4", ("video.mp4", "video/mp4", Family::Unknown)),
    ("mov", ("video.mov", "video/quicktime", Family::Unknown)),
    ("avi", ("video.avi", "video/x-msvideo", Family::Unknown)),
    ("svg", ("vector.svg", "image/svg+xml", Family::Vector)),
    ("zip", ("archive.zip", "application/zip", Family::Archive)),
    ("gz", ("archive.gzip", "application/gzip", Family::Archive)),
    (
        "tar.gz",
        ("archive.tar.gz", "application/gzip", Family::Archive),
    ),
    (
        "tgz",
        ("archive.tar.gz", "application/gzip", Family::Archive),
    ),
    ("zst", ("archive.zstd", "application/zstd", Family::Archive)),
    ("pdf", ("document.pdf", "application/pdf", Family::Document)),
    ("luau", ("script.luau", "text/x-luau", Family::Script)),
    ("lua", ("script.lua", "text/x-lua", Family::Script)),
    ("txt", TEXT),
    ("md", ("text.markdown", "text/markdown", Family::Text)),
    ("json", ("text.json", "application/json", Family::Text)),
    ("csv", ("text.csv", "text/csv", Family::Text)),
    (
        "tsv",
        ("text.tsv", "text/tab-separated-values", Family::Text),
    ),
    ("xml", ("text.xml", "application/xml", Family::Text)),
    ("toml", ("text.toml", "application/toml", Family::Text)),
    ("ini", ("text.ini", "text/plain", Family::Text)),
    ("cfg", ("text.cfg", "text/plain", Family::Text)),
    ("yaml", ("text.yaml", "application/yaml", Family::Text)),
    ("yml", ("text.yaml", "application/yaml", Family::Text)),
];

/// `name`'s extension in lower case: the compound one when the table knows
/// it (`tar.gz`), else the last.
pub fn extension(name: &str) -> String {
    let lower = name.to_lowercase();
    for (ext, _) in EXTENSIONS.iter().filter(|(ext, _)| ext.contains('.')) {
        if lower.ends_with(&format!(".{ext}")) {
            return ext.to_string();
        }
    }
    match lower.rfind('.') {
        Some(dot) if dot > 0 => lower[dot + 1..].to_string(),
        _ => String::new(),
    }
}

fn by_extension(ext: &str) -> Option<Format> {
    EXTENSIONS.iter().find(|(e, _)| *e == ext).map(|(_, f)| *f)
}

/// The format `head` (a file's first bytes) announces, if any. `ext` only
/// tells a Roblox place from a model, which share a signature.
fn by_magic(head: &[u8], ext: &str) -> Option<Format> {
    let starts = |magic: &[u8]| head.starts_with(magic);
    let place = matches!(ext, "rbxl" | "rbxlx");
    let format = |ext: &str| by_extension(ext);
    if starts(wavey_binary::wavey::MAGIC) {
        return format("wavey");
    }
    if starts(b"glTF") {
        return format("glb");
    }
    if starts(b"Kaydara FBX Binary") || starts(b"; FBX") {
        return format("fbx");
    }
    if head.len() >= 12 && starts(b"RIFF") && &head[8..12] == b"WAVE" {
        return format("wav");
    }
    if starts(b"fLaC") {
        return format("flac");
    }
    if starts(&[0, 1, 0, 0]) || starts(b"true") {
        return format("ttf");
    }
    if starts(b"OTTO") {
        return format("otf");
    }
    if starts(b"ttcf") {
        return format("ttc");
    }
    if starts(b"wOFF") {
        return format("woff");
    }
    if starts(b"wOF2") {
        return format("woff2");
    }
    if starts(b"II*\0") || starts(b"MM\0*") {
        return format("tiff");
    }
    if starts(b"GIF87a") || starts(b"GIF89a") {
        return format("gif");
    }
    if starts(b"#?RADIANCE") || starts(b"#?RGBE") {
        return format("hdr");
    }
    if starts(&[0x76, 0x2f, 0x31, 0x01]) {
        return format("exr");
    }
    if starts(b"8BPS") {
        return format("psd");
    }
    if starts(b"PK\x03\x04") || starts(b"PK\x05\x06") {
        return format("zip");
    }
    if starts(&[0x1f, 0x8b]) {
        return format(if ext == "tar.gz" || ext == "tgz" {
            "tar.gz"
        } else {
            "gz"
        });
    }
    if starts(&[0x28, 0xb5, 0x2f, 0xfd]) {
        return format("zst");
    }
    if starts(b"%PDF-") {
        return format("pdf");
    }
    if head.len() >= 12 && &head[4..8] == b"ftyp" {
        return format(if ext == "m4a" {
            "m4a"
        } else if ext == "mov" {
            "mov"
        } else {
            "mp4"
        });
    }
    match wavey_assets::sniff(head) {
        AssetKind::Png => format("png"),
        AssetKind::Jpeg => format("jpg"),
        AssetKind::Webp => format("webp"),
        AssetKind::Bmp => format("bmp"),
        AssetKind::Tga => format("tga"),
        AssetKind::Dds => format("dds"),
        AssetKind::RobloxMesh { .. } => format("mesh"),
        AssetKind::RobloxBinaryModel => format(if place { "rbxl" } else { "rbxm" }),
        AssetKind::RobloxXmlModel => format(if place { "rbxlx" } else { "rbxmx" }),
        AssetKind::Ogg => format("ogg"),
        // A bare MPEG frame sync is two bytes; only trust it with the name.
        AssetKind::Mp3 if starts(b"ID3") || ext == "mp3" => format("mp3"),
        AssetKind::Webm => format("webm"),
        AssetKind::Mp3 | AssetKind::Unknown => None,
    }
}

/// Whether `head` reads as text: UTF-16 with a BOM, or UTF-8 with no
/// control byte but tab, newlines, form feed and escape (a character cut
/// off by the end of `head` still counts).
pub fn is_text(head: &[u8]) -> bool {
    if head.starts_with(&[0xff, 0xfe]) || head.starts_with(&[0xfe, 0xff]) {
        return true;
    }
    let control =
        |&b: &u8| (b < 0x20 && !matches!(b, b'\t' | b'\n' | b'\r' | 0x0c | 0x1b)) || b == 0x7f;
    if head.is_empty() || head.iter().any(control) {
        return false;
    }
    match std::str::from_utf8(head) {
        Ok(_) => true,
        Err(err) => err.error_len().is_none(),
    }
}

/// Detects `name` from its first bytes (`head`, up to [`HEAD`]).
pub fn detect(name: &str, head: &[u8]) -> Detection {
    let ext = extension(name);
    let named = by_extension(&ext);
    let make = |(format, mime, family): Format, method, confidence, warning| Detection {
        format,
        mime,
        family,
        method,
        confidence,
        warning,
    };
    if let Some(found) = by_magic(head, &ext) {
        let warning = match named {
            Some(named) if named.0 != found.0 => Some(format!(
                "named .{ext} but its bytes are {}; going by its bytes",
                found.0
            )),
            _ => None,
        };
        return make(found, Method::Magic, Confidence::High, warning);
    }
    let text = is_text(head);
    match named {
        // Formats that are text underneath: check they are.
        Some(format @ (_, _, Family::Text | Family::Script | Family::Vector))
        | Some(format @ ("model.gltf" | "model.obj" | "scene.rbxlx" | "model.rbxmx", _, _)) => {
            if text {
                let gltf = format.0 == "model.gltf" && !contains(head, b"\"asset\"");
                let warning = gltf.then(|| "no \"asset\" object: may not be glTF".to_string());
                make(format, Method::Content, Confidence::Medium, warning)
            } else {
                let warning = Some(format!("named .{ext} but is not text"));
                make(DATA, Method::Content, Confidence::Medium, warning)
            }
        }
        Some(format) => make(format, Method::Extension, Confidence::Medium, None),
        None if text && contains(head, b"<svg") => make(
            by_extension("svg").unwrap_or(TEXT),
            Method::Content,
            Confidence::Low,
            None,
        ),
        None if text => make(TEXT, Method::Content, Confidence::Low, None),
        None => make(DATA, Method::Content, Confidence::Low, None),
    }
}

fn contains(head: &[u8], needle: &[u8]) -> bool {
    head.windows(needle.len()).any(|w| w == needle)
}

#[cfg(test)]
mod tests {
    use super::*;

    const PNG: &[u8] = &[0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a, 0, 0];

    #[test]
    fn signature_wins_with_a_warning() {
        let d = detect("photo.jpg", PNG);
        assert_eq!(d.format, "image.png");
        assert_eq!(d.method, Method::Magic);
        assert!(d.warning.unwrap().contains(".jpg"));
        assert_eq!(detect("photo.png", PNG).warning, None);
    }

    #[test]
    fn signatures() {
        let cases: &[(&str, &[u8], &str)] = &[
            ("x", b"glTF\x02\0\0\0", "model.glb"),
            ("x", b"RIFF\0\0\0\0WAVEfmt ", "audio.wav"),
            ("x", b"fLaC\0", "audio.flac"),
            ("x", b"OggS\0", "audio.ogg"),
            ("x", b"ID3\x04", "audio.mp3"),
            ("x", &[0, 1, 0, 0, 0, 9], "font.ttf"),
            ("x", b"OTTO", "font.otf"),
            ("x", b"GIF89a", "image.gif"),
            ("x", b"#?RADIANCE\n", "image.hdr"),
            ("x", b"PK\x03\x04", "archive.zip"),
            ("x", b"%PDF-1.7", "document.pdf"),
            ("x", b"Kaydara FBX Binary  \0", "model.fbx"),
            ("x", b"<wavey!>\x89\xff", "scene.wavey"),
            ("m.rbxm", b"<roblox!\x89\xff", "model.rbxm"),
            ("p.rbxl", b"<roblox!\x89\xff", "scene.rbxl"),
            ("b.tar.gz", &[0x1f, 0x8b, 8], "archive.tar.gz"),
        ];
        for (name, head, want) in cases {
            assert_eq!(detect(name, head).format, *want, "{name} {head:?}");
        }
    }

    #[test]
    fn text_and_unknown() {
        assert_eq!(detect("notes", b"hello").format, "text.plain");
        assert_eq!(detect("level.dat", &[1, 0, 2, 3]).format, "data");
        assert_eq!(
            detect("noext", &[0xde, 0xad, 0xbe, 0xef]).family,
            Family::Unknown
        );
        assert_eq!(detect("a.csv", b"a,b\n1,2").format, "text.csv");
        let d = detect("a.json", &[0, 1, 2]);
        assert_eq!(d.format, "data");
        assert!(d.warning.is_some());
        assert_eq!(detect("s.luau", b"print(1)").family, Family::Script);
        assert_eq!(detect("pic", b"<?xml?><svg/>").format, "vector.svg");
        assert!(detect("m.gltf", b"{}").warning.is_some());
        assert!(detect("m.gltf", b"{\"asset\":{}}").warning.is_none());
        assert_eq!(detect("empty.bin", b"").format, "data");
    }

    #[test]
    fn cut_utf8_still_text() {
        let mut head = "h\u{e9}".as_bytes().to_vec();
        head.pop();
        assert!(is_text(&head));
        assert!(!is_text(&[b'a', 0xff, b'b']));
        assert!(!is_text(&[1, 2, 3]));
        assert!(is_text(b"a\tb\r\n"));
    }

    #[test]
    fn extensions() {
        assert_eq!(extension("A.PNG"), "png");
        assert_eq!(extension("b.tar.gz"), "tar.gz");
        assert_eq!(extension(".gitignore"), "");
        assert_eq!(extension("none"), "");
    }
}

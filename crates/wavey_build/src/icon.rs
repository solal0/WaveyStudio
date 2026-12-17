//! The game's icon in its program (D-15, icon half): `identity.icon` (a
//! project-relative `.ico`, `.png` or `.jpg`), else Wavey's own, written
//! into the copied Player as its icon resources. Explorer, the taskbar and
//! the Player's window (which loads icon group 1) all show it.

use std::path::Path;

use image::ImageEncoder as _;
use wavey_project::Project;

/// The owner's mark, white on transparency; [`logo`] colours it.
const WAVEY_PNG: &[u8] = include_bytes!("../../../assets/Wavey.png");
/// The brand blue the mark is drawn in.
pub const BRAND: [u8; 3] = [0x00, 0xA2, 0xFF];

/// Wavey's logo: `assets/Wavey.png` in [`BRAND`], its alpha kept.
pub fn logo() -> image::RgbaImage {
    let mut image = image::load_from_memory(WAVEY_PNG)
        .expect("assets/Wavey.png is a PNG")
        .into_rgba8();
    for pixel in image.pixels_mut() {
        pixel.0 = [BRAND[0], BRAND[1], BRAND[2], pixel[3]];
    }
    image
}

/// Sizes a converted picture is drawn at, as Windows asks for them.
const SIZES: [u32; 7] = [16, 24, 32, 48, 64, 128, 256];

/// Puts the project's icon, and its version resource for program `exe`
/// (D-15), into `program`; says where the icon came from.
pub fn stamp(project: &Project, program: &Path, title: &str, exe: &str) -> Result<String, String> {
    let named = project.manifest().identity.icon.trim();
    let (ico, source) = if named.is_empty() {
        (
            ico_of(&image::DynamicImage::ImageRgba8(logo()))?,
            "Wavey's (no icon set in Game Settings › Build)".to_owned(),
        )
    } else {
        let path = project.root().join(named);
        let bytes =
            std::fs::read(&path).map_err(|err| format!("{named}: cannot read it: {err}"))?;
        (
            to_ico(&bytes).map_err(|err| format!("{named}: {err}"))?,
            named.to_owned(),
        )
    };
    let identity = &project.manifest().identity;
    let version =
        crate::version::info(title, &identity.publisher, &project.manifest().version, exe);
    write_resources(program, &ico, &version)?;
    Ok(source)
}

/// `bytes` as an `.ico`: as it is when it already is one, else the picture
/// centred on a transparent square at each of [`SIZES`].
fn to_ico(bytes: &[u8]) -> Result<Vec<u8>, String> {
    if bytes.starts_with(&[0, 0, 1, 0]) {
        return Ok(bytes.to_vec());
    }
    let picture = image::load_from_memory(bytes).map_err(|err| format!("not a picture: {err}"))?;
    ico_of(&picture)
}

/// `picture` centred on a transparent square at each of [`SIZES`], as an `.ico`.
fn ico_of(picture: &image::DynamicImage) -> Result<Vec<u8>, String> {
    let mut frames = Vec::new();
    for size in SIZES {
        let fitted = picture.resize(size, size, image::imageops::FilterType::Lanczos3);
        let mut square = image::RgbaImage::new(size, size);
        let (x, y) = ((size - fitted.width()) / 2, (size - fitted.height()) / 2);
        image::imageops::overlay(&mut square, &fitted.to_rgba8(), x.into(), y.into());
        let mut png = Vec::new();
        image::codecs::png::PngEncoder::new(&mut png)
            .write_image(&square, size, size, image::ExtendedColorType::Rgba8)
            .map_err(|err| err.to_string())?;
        frames.push(
            image::codecs::ico::IcoFrame::with_encoded(
                png,
                size,
                size,
                image::ExtendedColorType::Rgba8,
            )
            .map_err(|err| err.to_string())?,
        );
    }
    let mut out = Vec::new();
    image::codecs::ico::IcoEncoder::new(&mut out)
        .encode_images(&frames)
        .map_err(|err| err.to_string())?;
    Ok(out)
}

/// An `.ico`'s pictures, each `(GRPICONDIRENTRY without its id, bytes)`.
/// One `.ico` entry: its first 12 header bytes and its picture's bytes.
type Entry<'a> = ([u8; 12], &'a [u8]);

fn pictures(ico: &[u8]) -> Result<Vec<Entry<'_>>, String> {
    let bad = || "not an .ico file".to_owned();
    let count = u16::from_le_bytes(ico.get(4..6).ok_or_else(bad)?.try_into().unwrap()) as usize;
    (0..count)
        .map(|i| {
            let entry = ico.get(6 + i * 16..6 + i * 16 + 16).ok_or_else(bad)?;
            let size = u32::from_le_bytes(entry[8..12].try_into().unwrap()) as usize;
            let offset = u32::from_le_bytes(entry[12..16].try_into().unwrap()) as usize;
            let data = ico.get(offset..offset + size).ok_or_else(bad)?;
            Ok((entry[..12].try_into().unwrap(), data))
        })
        .collect()
}

/// The `RT_GROUP_ICON` 1 directory for `pictures`, ids 1..=n.
fn group(pictures: &[([u8; 12], &[u8])]) -> Vec<u8> {
    let mut out = vec![0, 0, 1, 0];
    out.extend_from_slice(&(pictures.len() as u16).to_le_bytes());
    for (index, (entry, _)) in pictures.iter().enumerate() {
        out.extend_from_slice(entry);
        out.extend_from_slice(&(index as u16 + 1).to_le_bytes());
    }
    out
}

#[cfg(windows)]
fn write_resources(program: &Path, ico: &[u8], version: &[u8]) -> Result<(), String> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::System::LibraryLoader::{
        BeginUpdateResourceW, EndUpdateResourceW, UpdateResourceW,
    };
    const RT_ICON: usize = 3;
    const RT_GROUP_ICON: usize = 14;
    const RT_VERSION: usize = 16;
    let pictures = pictures(ico)?;
    let wide: Vec<u16> = program.as_os_str().encode_wide().chain([0]).collect();
    let fail = |what: &str| format!("{}: cannot {what} its icon", program.display());
    // SAFETY: `wide` is NUL-terminated; each buffer outlives its call; the
    // handle is ended exactly once.
    unsafe {
        let handle = BeginUpdateResourceW(wide.as_ptr(), 0);
        if handle.is_null() {
            return Err(fail("open"));
        }
        let mut ok = true;
        for (index, (_, data)) in pictures.iter().enumerate() {
            ok &= UpdateResourceW(
                handle,
                RT_ICON as _,
                (index + 1) as _,
                0,
                data.as_ptr().cast(),
                data.len() as u32,
            ) != 0;
        }
        let dir = group(&pictures);
        ok &= UpdateResourceW(
            handle,
            RT_GROUP_ICON as _,
            1 as _,
            0,
            dir.as_ptr().cast(),
            dir.len() as u32,
        ) != 0;
        // US English, the language the version table names.
        ok &= UpdateResourceW(
            handle,
            RT_VERSION as _,
            1 as _,
            0x0409,
            version.as_ptr().cast(),
            version.len() as u32,
        ) != 0;
        // Discard everything when a picture failed: the program stays as copied.
        if EndUpdateResourceW(handle, i32::from(!ok)) == 0 || !ok {
            return Err(fail("write"));
        }
    }
    Ok(())
}

#[cfg(not(windows))]
fn write_resources(_program: &Path, ico: &[u8], _version: &[u8]) -> Result<(), String> {
    pictures(ico).map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_png_becomes_an_ico_with_every_size() {
        let mut png = Vec::new();
        image::RgbaImage::from_pixel(40, 20, image::Rgba([255, 0, 0, 255]))
            .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
            .unwrap();
        let ico = to_ico(&png).unwrap();
        let pictures = pictures(&ico).unwrap();
        assert_eq!(pictures.len(), SIZES.len());
        let dir = group(&pictures);
        assert_eq!(dir.len(), 6 + 14 * SIZES.len());
    }

    #[test]
    fn wavey_s_own_icon_is_the_mark_in_brand_blue() {
        let logo = logo();
        let opaque = logo
            .pixels()
            .find(|p| p[3] == 255)
            .expect("the mark has solid pixels");
        assert_eq!(&opaque.0[..3], &BRAND);
        let ico = ico_of(&image::DynamicImage::ImageRgba8(logo)).unwrap();
        assert_eq!(pictures(&ico).unwrap().len(), SIZES.len());
    }
}

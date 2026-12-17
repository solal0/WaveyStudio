//! The game's version resource (D-15, version half): what Explorer's
//! Properties › Details shows for the built program: its title, publisher,
//! version and file name, from Game Settings › Build.

/// One `VS_VERSIONINFO`-family node: header, key, value, children, each
/// part 4-byte aligned from the node's start. `value_len` is in the units
/// the node's type counts in (bytes for binary, characters for text).
fn node(key: &str, text: bool, value: &[u8], value_len: u16, children: &[Vec<u8>]) -> Vec<u8> {
    let mut out = vec![0u8; 6];
    out.extend(key.encode_utf16().chain([0]).flat_map(u16::to_le_bytes));
    pad(&mut out);
    out.extend_from_slice(value);
    for child in children {
        pad(&mut out);
        out.extend_from_slice(child);
    }
    let length = out.len() as u16;
    out[0..2].copy_from_slice(&length.to_le_bytes());
    out[2..4].copy_from_slice(&value_len.to_le_bytes());
    out[4..6].copy_from_slice(&u16::from(text).to_le_bytes());
    out
}

fn pad(out: &mut Vec<u8>) {
    while !out.len().is_multiple_of(4) {
        out.push(0);
    }
}

fn string(key: &str, value: &str) -> Vec<u8> {
    let wide: Vec<u16> = value.encode_utf16().chain([0]).collect();
    let bytes: Vec<u8> = wide.iter().flat_map(|c| c.to_le_bytes()).collect();
    node(key, true, &bytes, wide.len() as u16, &[])
}

/// `1.2.3` as four numbers, missing or unreadable parts 0.
pub(crate) fn numbers(version: &str) -> [u16; 4] {
    let mut out = [0u16; 4];
    for (slot, part) in out.iter_mut().zip(version.trim().split('.')) {
        *slot = part.trim().parse().unwrap_or(0);
    }
    out
}

/// The `RT_VERSION` resource for a program named `exe` (without `.exe`).
pub(crate) fn info(title: &str, publisher: &str, version: &str, exe: &str) -> Vec<u8> {
    let [a, b, c, d] = numbers(version).map(u32::from);
    let (high, low) = ((a << 16) | b, (c << 16) | d);
    let fixed: Vec<u8> = [
        0xFEEF_04BD, // signature
        0x0001_0000, // structure version
        high,
        low, // file version
        high,
        low,     // product version
        0x3F,    // flags mask
        0,       // flags
        0x40004, // VOS_NT_WINDOWS32
        1,       // VFT_APP
        0,
        0,
        0,
    ]
    .iter()
    .flat_map(|v: &u32| v.to_le_bytes())
    .collect();
    let file = format!("{exe}.exe");
    let mut strings = vec![
        string("FileDescription", title),
        string("ProductName", title),
        string("FileVersion", version),
        string("ProductVersion", version),
        string("InternalName", exe),
        string("OriginalFilename", &file),
    ];
    if !publisher.trim().is_empty() {
        strings.push(string("CompanyName", publisher));
    }
    // US English, Unicode: the table Explorer reads.
    let table = node("040904B0", true, &[], 0, &strings);
    let string_info = node("StringFileInfo", true, &[], 0, &[table]);
    let translation = node("Translation", false, &0x04B0_0409u32.to_le_bytes(), 4, &[]);
    let var_info = node("VarFileInfo", true, &[], 0, &[translation]);
    node("VS_VERSION_INFO", false, &fixed, fixed.len() as u16, &[string_info, var_info])
}

#[cfg(test)]
mod tests {
    use super::{info, numbers};

    #[test]
    fn versions_read_four_numbers() {
        assert_eq!(numbers("1.2.3"), [1, 2, 3, 0]);
        assert_eq!(numbers(" 0.10 "), [0, 10, 0, 0]);
        assert_eq!(numbers("beta"), [0, 0, 0, 0]);
    }

    #[test]
    fn the_resource_is_laid_out_as_windows_reads_it() {
        let bytes = info("My Game", "Me", "1.2.3", "My Game");
        // Its own length first, then the fixed info's 52 bytes, binary.
        assert_eq!(u16::from_le_bytes([bytes[0], bytes[1]]) as usize, bytes.len());
        assert_eq!(u16::from_le_bytes([bytes[2], bytes[3]]), 52);
        let wide = |s: &str| s.encode_utf16().flat_map(u16::to_le_bytes).collect::<Vec<u8>>();
        let key = wide("VS_VERSION_INFO");
        assert_eq!(&bytes[6..6 + key.len()], &key[..]);
        // The fixed info sits 4-aligned after the key: 6 + 32 bytes → 40.
        assert_eq!(&bytes[40..44], &0xFEEF_04BDu32.to_le_bytes());
        assert_eq!(&bytes[48..52], &0x0001_0002u32.to_le_bytes());
        for text in ["My Game.exe", "1.2.3", "CompanyName", "040904B0"] {
            let needle = wide(text);
            assert!(bytes.windows(needle.len()).any(|w| w == needle), "{text}");
        }
    }
}

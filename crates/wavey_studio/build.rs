//! Fetches the `luau-lsp` release this editor bundles (see `src/luau_lsp`)
//! for the target being built, checks it against a pinned SHA-256, and
//! leaves it in `$OUT_DIR/luau-lsp.zip` for `include_bytes!`.
//!
//! Offline builds: set `RBX_LUAU_LSP_ZIP` to an already-downloaded copy of
//! the same release asset; it is checked against the same hash. A target
//! with no release asset embeds an empty file, and the editor falls back to
//! the program on `PATH`. `RBX_BUNDLE_PROGRAMS=0` does the same, for a
//! packager that ships it itself.
//!
//! It also compiles the UI string catalogs in `i18n/` (see `build/i18n.rs`).

use std::env;
use std::fs;
use std::io::Read as _;
use std::path::PathBuf;

use sha2::{Digest as _, Sha256};

#[path = "build/i18n.rs"]
mod i18n;
#[path = "build/winres.rs"]
mod winres;

/// Bumping this means updating every hash below from the release page
/// (`gh release view -R JohnnyMorganz/luau-lsp <version> --json assets`).
const VERSION: &str = "1.70.1";

/// `(target_os, target_arch, asset, sha256)`. The macOS asset is universal.
const ASSETS: &[(&str, &str, &str, &str)] = &[
    (
        "linux",
        "x86_64",
        "luau-lsp-linux-x86_64.zip",
        "1a2ea1ae4f98f8946cefd970a4b54853e11ab4775e6932faa7f60cf920346567",
    ),
    (
        "linux",
        "aarch64",
        "luau-lsp-linux-arm64.zip",
        "6062345b95124ca937b8c324b74bc3fddb1d6919ba133c58f8b17945ce1acbc2",
    ),
    (
        "macos",
        "x86_64",
        "luau-lsp-macos.zip",
        "7d3936e8dec6dc77547abd061d2e950da392562a5f94858b880f23dba50d84cd",
    ),
    (
        "macos",
        "aarch64",
        "luau-lsp-macos.zip",
        "7d3936e8dec6dc77547abd061d2e950da392562a5f94858b880f23dba50d84cd",
    ),
    (
        "windows",
        "x86_64",
        "luau-lsp-win64.zip",
        "64225b9738102a30de6ee09fb28e5a3827edc402ecf2a6364af570312468159f",
    ),
];

const LOCAL_VARIABLE: &str = "RBX_LUAU_LSP_ZIP";

/// Set to `0` to embed none of the programs; the editor then uses the ones
/// on `PATH`.
const BUNDLE_VARIABLE: &str = "RBX_BUNDLE_PROGRAMS";

/// Whether the programs are embedded: false only when the variable is `0`.
fn bundling() -> bool {
    env::var(BUNDLE_VARIABLE).map_or(true, |value| value != "0")
}

/// Gives `waveystudio.exe` its icon (Explorer, taskbar, Alt+Tab) and version
/// on MSVC targets: `windows/waveystudio.ico` and the package version turned
/// into a compiled resource file, which `link.exe` takes as an input like
/// an object file.
fn windows_resources() {
    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows")
        || env::var("CARGO_CFG_TARGET_ENV").as_deref() != Ok("msvc")
    {
        return;
    }
    let source = "windows/wavey.ico"; // wavey: Wavey's icon (L7)
    println!("cargo:rerun-if-changed={source}");
    let ico = fs::read(source).expect("windows/wavey.ico is in the tree");
    let res =
        PathBuf::from(env::var("OUT_DIR").expect("cargo sets OUT_DIR")).join("waveystudio.res");
    let version = env::var("CARGO_PKG_VERSION").unwrap_or_default();
    fs::write(&res, winres::res(&ico, &version)).expect("OUT_DIR is writable");
    println!("cargo:rustc-link-arg-bin=waveystudio={}", res.display());
}

/// The main thread's stack, in bytes: what Linux and macOS give a program's
/// main thread by default.
const MAIN_STACK: u32 = 8 * 1024 * 1024;

/// Gives `waveystudio.exe`'s main thread the stack Linux and macOS give theirs.
/// Windows reserves 1 MiB unless the linker is told otherwise, and opening a
/// place passed on the command line overflowed it in a debug build (`thread
/// 'main' has overflowed its stack` just after the scene was built), where
/// the same open from Home, or on Linux, was fine.
fn windows_main_stack() {
    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let arg = if env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
        format!("/STACK:{MAIN_STACK}")
    } else {
        format!("-Wl,--stack,{MAIN_STACK}")
    };
    println!("cargo:rustc-link-arg-bin=waveystudio={arg}");
}

/// Names the app "Wavey Studio" on macOS: AppKit titles the app menu after
/// the bundle's `CFBundleName`, and an unbundled binary has none, so the
/// menu read "waveystudio" (setting the process name at run time doesn't
/// reach it). An `Info.plist` linked into `__TEXT,__info_plist` is read as
/// the main bundle's, which also gives Accessibility and Keychain prompts a
/// stable identity.
fn mac_info_plist() {
    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("macos") {
        return;
    }
    let version = env::var("CARGO_PKG_VERSION").unwrap_or_default();
    let plist = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleIdentifier</key><string>io.github.chteau.wavey.Editor</string>
  <key>CFBundleName</key><string>Wavey Studio</string>
  <key>CFBundleDisplayName</key><string>Wavey Studio</string>
  <key>CFBundleExecutable</key><string>Wavey Studio</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>{version}</string>
  <key>CFBundleVersion</key><string>{version}</string>
  <key>NSHighResolutionCapable</key><true/>
</dict>
</plist>
"#
    );
    let path = PathBuf::from(env::var("OUT_DIR").expect("cargo sets OUT_DIR")).join("Info.plist");
    fs::write(&path, plist).expect("OUT_DIR is writable");
    println!(
        "cargo:rustc-link-arg-bin=waveystudio=-Wl,-sectcreate,__TEXT,__info_plist,{}",
        path.display()
    );
}

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-env-changed={BUNDLE_VARIABLE}");
    i18n::generate(
        &PathBuf::from(env::var("CARGO_MANIFEST_DIR").expect("cargo sets CARGO_MANIFEST_DIR")),
        &PathBuf::from(env::var("OUT_DIR").expect("cargo sets OUT_DIR")),
    );
    windows_resources();
    windows_main_stack();
    mac_info_plist();
    println!("cargo:rerun-if-env-changed={LOCAL_VARIABLE}");
    println!("cargo:rustc-env=LUAU_LSP_VERSION={VERSION}");

    let out = PathBuf::from(env::var("OUT_DIR").expect("cargo sets OUT_DIR")).join("luau-lsp.zip");
    if !bundling() {
        fs::write(&out, []).expect("OUT_DIR is writable");
        return;
    }
    let os = env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    let arch = env::var("CARGO_CFG_TARGET_ARCH").unwrap_or_default();
    let Some(&(_, _, asset, sha256)) = ASSETS.iter().find(|(o, a, ..)| *o == os && *a == arch)
    else {
        println!("cargo:warning=no luau-lsp release for {os}/{arch}; the editor will look on PATH");
        fs::write(&out, []).expect("OUT_DIR is writable");
        return;
    };

    // Already fetched and intact: a rebuild costs nothing.
    if fs::read(&out).is_ok_and(|bytes| hex_sha256(&bytes) == sha256) {
        return;
    }
    let bytes = match env::var_os(LOCAL_VARIABLE) {
        Some(path) => fs::read(&path).unwrap_or_else(|error| {
            panic!(
                "{LOCAL_VARIABLE}={}: {error}",
                PathBuf::from(&path).display()
            )
        }),
        None => download(
            &format!(
                "https://github.com/JohnnyMorganz/luau-lsp/releases/download/{VERSION}/{asset}"
            ),
            sha256,
        ),
    };
    let actual = hex_sha256(&bytes);
    assert_eq!(
        actual, sha256,
        "{asset} does not match the pinned hash for luau-lsp {VERSION}"
    );
    fs::write(&out, bytes).expect("OUT_DIR is writable");
}

/// `url`'s bytes, once they hash to `sha256`. CI runners drop the odd
/// connection, and GitHub's CDN now and then answers 200 with the wrong
/// bytes; a few spaced retries ride both out. The callers still check the
/// hash, which then only fails for a file that really changed upstream.
fn download(url: &str, sha256: &str) -> Vec<u8> {
    const ATTEMPTS: u32 = 4;
    let mut attempt = 1;
    loop {
        let result = fetch(url).and_then(|bytes| match hex_sha256(&bytes) {
            actual if actual == sha256 => Ok(bytes),
            actual => Err(format!("got {} bytes hashing to {actual}", bytes.len()).into()),
        });
        match result {
            Ok(bytes) => return bytes,
            Err(error) if attempt < ATTEMPTS => {
                println!("cargo:warning=download attempt {attempt} of {url} failed: {error}");
                std::thread::sleep(std::time::Duration::from_secs(5 * u64::from(attempt)));
                attempt += 1;
            }
            Err(error) => panic!("could not download {url}: {error} (set {LOCAL_VARIABLE} to a local copy to build offline)"),
        }
    }
}

fn fetch(url: &str) -> Result<Vec<u8>, Box<dyn std::error::Error>> {
    let mut response = ureq::get(url).call()?;
    let mut bytes = Vec::new();
    response.body_mut().as_reader().read_to_end(&mut bytes)?;
    Ok(bytes)
}

fn hex_sha256(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}


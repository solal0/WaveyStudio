use std::fs;
use std::path::{Path, PathBuf};

use semver::Version;
use sha2::{Digest, Sha256};

use super::install::{self, Location};
use super::release::{self, Release};
use super::{verify, Prefs};

/// A test-only key (not the release key) and what it signed: the
/// `SHA256SUMS` in `fixtures/`, listing `sha256("waveystudio payload")` for the
/// Linux package and `sha256("windows payload")` for the Windows one.
const TEST_KEY: &str = "RWR/uoaIHwJczLudK+RPj4eaHl7ooelXLDIhnSwT4wiJyhstAH2izTPZ";
const SUMS: &str = include_str!("fixtures/SHA256SUMS");
const SIGNATURE: &str = include_str!("fixtures/SHA256SUMS.minisig");
// wavey: the signed fixture is upstream's release, under upstream's names.
const LINUX_PACKAGE: &str = concat!("rbx", "studio-0.2.0-x86_64-unknown-linux-gnu.tar.gz");

fn v(text: &str) -> Version {
    Version::parse(text).unwrap()
}

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("rbx-updater-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn release(tag: &str, prerelease: bool) -> Release {
    Release::parse(&format!(
        r#"{{"tag_name":"{tag}","html_url":"https://github.com/solal0/WaveyStudio/releases/tag/{tag}",
            "prerelease":{prerelease},"draft":false,"assets":[
            {{"name":"Wavey Studio-0.2.0-x86_64-unknown-linux-gnu.tar.gz","browser_download_url":"https://x/linux"}},
            {{"name":"Wavey Studio-0.2.0-aarch64-apple-darwin.tar.gz","browser_download_url":"https://x/mac"}},
            {{"name":"Wavey Studio-0.2.0-x86_64-pc-windows-msvc.zip","browser_download_url":"https://x/win"}},
            {{"name":"Wavey Studio-0.2.0-x86_64.AppImage","browser_download_url":"https://x/appimage"}},
            {{"name":"SHA256SUMS","browser_download_url":"https://x/sums"}},
            {{"name":"SHA256SUMS.minisig","browser_download_url":"https://x/sig"}}]}}"#
    ))
    .unwrap()
}

#[test]
fn versions_compare_as_semver() {
    let current = v("0.1.0");
    assert!(release("v0.2.0", false).is_newer_than(&current).unwrap());
    assert!(release("0.1.1", false).is_newer_than(&current).unwrap());
    assert!(release("v0.10.0", false)
        .is_newer_than(&v("0.9.0"))
        .unwrap());
    assert!(!release("v0.1.0", false).is_newer_than(&current).unwrap());
    assert!(!release("v0.0.9", false).is_newer_than(&current).unwrap());
    assert!(!release("v0.2.0-beta.1", false)
        .is_newer_than(&current)
        .unwrap());
    assert!(!release("v0.2.0", true).is_newer_than(&current).unwrap());
    assert!(release("nightly", false).is_newer_than(&current).is_err());
}

#[test]
fn the_package_for_each_target_is_picked_by_name() {
    let release = release("v0.2.0", false);
    let version = v("0.2.0");
    let binary = Location::Binary(PathBuf::from("/opt/rbxnative/rbxnative"));
    let pick = |location: &Location, target| {
        release
            .asset(&location.package_name(&version, target))
            .map(|asset| asset.browser_download_url.clone())
    };
    assert_eq!(
        pick(&binary, "x86_64-unknown-linux-gnu").unwrap(),
        "https://x/linux"
    );
    assert_eq!(
        pick(&binary, "aarch64-apple-darwin").unwrap(),
        "https://x/mac"
    );
    assert_eq!(
        pick(&binary, "x86_64-pc-windows-msvc").unwrap(),
        "https://x/win"
    );
    let image = Location::AppImage(PathBuf::from("/home/x/Apps/Wavey Studio.AppImage"));
    assert_eq!(
        pick(&image, "x86_64-unknown-linux-gnu").unwrap(),
        "https://x/appimage"
    );
    assert!(pick(&binary, "riscv64gc-unknown-linux-gnu").is_err());
    assert!(release
        .asset(&release::package_name(
            &v("0.3.0"),
            "x86_64-unknown-linux-gnu"
        ))
        .is_err());
    assert_eq!(
        release::package_name(&version, "x86_64-pc-windows-msvc"),
        "Wavey Studio-0.2.0-x86_64-pc-windows-msvc.zip"
    );
}

#[test]
fn a_good_signature_verifies() {
    verify::signature(TEST_KEY, SUMS.as_bytes(), SIGNATURE).unwrap();
}

#[test]
fn tampered_sums_are_refused() {
    let tampered = SUMS.replacen("2459fb", "2459fc", 1);
    assert!(verify::signature(TEST_KEY, tampered.as_bytes(), SIGNATURE).is_err());
    let appended = format!("{SUMS}deadbeef  evil.tar.gz\n");
    assert!(verify::signature(TEST_KEY, appended.as_bytes(), SIGNATURE).is_err());
}

#[test]
fn another_key_is_refused() {
    assert!(verify::signature(verify::PUBLIC_KEY, SUMS.as_bytes(), SIGNATURE).is_err());
    assert!(verify::signature(TEST_KEY, SUMS.as_bytes(), "not a signature").is_err());
}

#[test]
fn the_release_key_parses() {
    assert!(minisign_verify::PublicKey::from_base64(verify::PUBLIC_KEY).is_ok());
}

#[test]
fn a_package_must_match_its_listed_sum() {
    let listed = verify::sum_for(SUMS, LINUX_PACKAGE).unwrap();
    let hash = |bytes: &[u8]| verify::hex(&Sha256::digest(bytes));
    assert_eq!(hash(concat!("rbx", "studio payload").as_bytes()), listed);
    assert_ne!(hash(concat!("rbx", "studio payload!").as_bytes()), listed);
    assert!(verify::sum_for(
        SUMS,
        concat!("rbx", "studio-0.2.0-aarch64-apple-darwin.tar.gz")
    )
    .is_err());
    assert!(verify::sum_for("abc  x.tar.gz\n", "x.tar.gz").is_err());
    let binary_mode = format!("{listed} *{LINUX_PACKAGE}\n");
    assert_eq!(
        verify::sum_for(&binary_mode, LINUX_PACKAGE).unwrap(),
        listed
    );
}

#[test]
fn the_windows_dance_moves_the_running_exe_aside() {
    let dir = scratch("windows");
    let exe = dir.join("waveystudio.exe");
    let new = dir.join("staged.exe");
    fs::write(&exe, "old").unwrap();
    fs::write(&new, "new").unwrap();
    let old = install::old_exe(&exe);
    assert_eq!(old, dir.join("waveystudio.old.exe"));
    install::swap_aside(&new, &exe, &old).unwrap();
    assert_eq!(fs::read_to_string(&exe).unwrap(), "new");
    assert_eq!(fs::read_to_string(&old).unwrap(), "old");
    assert!(!new.exists());

    // A second update replaces the leftover from the first.
    fs::write(&new, "newer").unwrap();
    install::swap_aside(&new, &exe, &old).unwrap();
    assert_eq!(fs::read_to_string(&exe).unwrap(), "newer");
    assert_eq!(fs::read_to_string(&old).unwrap(), "new");

    // The next launch deletes it.
    Location::of(&exe).clear_leftovers();
    assert!(!old.exists());
    assert!(exe.exists());
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn a_swapped_out_executable_still_names_the_install() {
    let path = |p: &str| install::running_path(PathBuf::from(p));
    assert_eq!(
        path("/opt/rbx/waveystudio (deleted)"),
        PathBuf::from("/opt/rbx/waveystudio")
    );
    assert_eq!(
        path("C:/rbx/waveystudio.old.exe"),
        PathBuf::from("C:/rbx/waveystudio.exe")
    );
    assert_eq!(
        path("/opt/rbx/waveystudio"),
        PathBuf::from("/opt/rbx/waveystudio")
    );
}

#[test]
fn a_failed_swap_puts_the_running_exe_back() {
    let dir = scratch("rollback");
    let exe = dir.join("waveystudio.exe");
    fs::write(&exe, "old").unwrap();
    let missing = dir.join("never-downloaded.exe");
    assert!(install::swap_aside(&missing, &exe, &install::old_exe(&exe)).is_err());
    assert_eq!(fs::read_to_string(&exe).unwrap(), "old");
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn unix_renames_over_the_running_binary() {
    let dir = scratch("unix");
    let exe = dir.join("waveystudio");
    let new = dir.join("staged");
    fs::write(&exe, "old").unwrap();
    fs::write(&new, "new").unwrap();
    install::swap_over(&new, &exe).unwrap();
    assert_eq!(fs::read_to_string(&exe).unwrap(), "new");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(
            fs::metadata(&exe).unwrap().permissions().mode() & 0o777,
            0o755
        );
    }
    fs::remove_dir_all(dir).unwrap();
}

fn tar_gz(files: &[(&str, &[u8])], out: &Path) {
    let gz =
        flate2::write::GzEncoder::new(fs::File::create(out).unwrap(), flate2::Compression::fast());
    let mut tar = tar::Builder::new(gz);
    for (path, bytes) in files {
        let mut header = tar::Header::new_gnu();
        header.set_size(bytes.len() as u64);
        header.set_mode(0o755);
        header.set_cksum();
        tar.append_data(&mut header, path, *bytes).unwrap();
    }
    tar.into_inner().unwrap().finish().unwrap();
}

#[test]
fn a_package_replaces_a_bare_binary() {
    let dir = scratch("package");
    let exe = dir.join("waveystudio-renamed");
    fs::write(&exe, "old").unwrap();
    let archive = dir.join("pkg.tar.gz");
    let inner = format!("waveystudio-0.2.0-x/{}", release::EXE_NAME);
    tar_gz(
        &[("waveystudio-0.2.0-x/LICENSE", b"MIT"), (&inner, b"new")],
        &archive,
    );
    let unpacked = dir.join("unpacked");
    install::unpack(&archive, &unpacked).unwrap();
    Location::of(&exe).replace_from(&unpacked).unwrap();
    assert_eq!(fs::read_to_string(&exe).unwrap(), "new");
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn a_package_replaces_a_whole_app_bundle() {
    let dir = scratch("bundle");
    let bundle = dir.join("Wavey Studio.app");
    let exe = bundle.join("Contents/MacOS/waveystudio");
    fs::create_dir_all(exe.parent().unwrap()).unwrap();
    fs::write(&exe, "old").unwrap();
    fs::write(bundle.join("Contents/Info.plist"), "old plist").unwrap();
    let location = Location::of(&exe);
    assert_eq!(location, Location::Bundle(bundle.clone()));
    assert_eq!(location.dir(), dir);

    let archive = dir.join("pkg.tar.gz");
    tar_gz(
        &[
            (
                "waveystudio-0.2.0-aarch64-apple-darwin/Wavey Studio.app/Contents/Info.plist",
                b"new plist",
            ),
            (
                "waveystudio-0.2.0-aarch64-apple-darwin/Wavey Studio.app/Contents/MacOS/waveystudio",
                b"new",
            ),
        ],
        &archive,
    );
    let unpacked = dir.join("unpacked");
    install::unpack(&archive, &unpacked).unwrap();
    location.replace_from(&unpacked).unwrap();
    assert_eq!(fs::read_to_string(&exe).unwrap(), "new");
    assert_eq!(
        fs::read_to_string(bundle.join("Contents/Info.plist")).unwrap(),
        "new plist"
    );
    assert!(!dir.join("Wavey Studio.app.old").exists());
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn a_zip_package_unpacks() {
    use std::io::Write;
    let dir = scratch("zip");
    let archive = dir.join("pkg.zip");
    let mut zip = zip::ZipWriter::new(fs::File::create(&archive).unwrap());
    zip.start_file(
        "waveystudio-0.2.0-x86_64-pc-windows-msvc/waveystudio.exe",
        zip::write::SimpleFileOptions::default(),
    )
    .unwrap();
    zip.write_all(b"new").unwrap();
    zip.finish().unwrap();
    let unpacked = dir.join("unpacked");
    install::unpack(&archive, &unpacked).unwrap();
    assert_eq!(
        fs::read_to_string(
            unpacked.join("waveystudio-0.2.0-x86_64-pc-windows-msvc/waveystudio.exe")
        )
        .unwrap(),
        "new"
    );
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn flatpak_is_detected_by_id_or_info_file() {
    let dir = scratch("flatpak");
    let info = dir.join(".flatpak-info");
    assert!(!install::in_flatpak(None, &info));
    assert!(!install::in_flatpak(Some("".into()), &info));
    assert!(install::in_flatpak(
        Some("io.github.chteau.rbx_native.Editor".into()),
        &info
    ));
    fs::write(&info, "[Application]").unwrap();
    assert!(install::in_flatpak(None, &info));
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn an_unwritable_folder_is_detected() {
    let dir = scratch("writable");
    assert!(install::writable(&dir));
    assert!(!install::writable(&dir.join("does-not-exist")));
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&dir, fs::Permissions::from_mode(0o555)).unwrap();
        // root ignores the mode bits; the check is still right for it.
        let root = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(dir.join("probe"))
            .is_ok();
        assert_eq!(install::writable(&dir), root);
        fs::set_permissions(&dir, fs::Permissions::from_mode(0o755)).unwrap();
    }
    assert_eq!(
        fs::read_dir(&dir)
            .unwrap()
            .filter(|e| e.as_ref().unwrap().file_name() != "probe")
            .count(),
        0
    );
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn prefs_default_to_automatic() {
    let prefs: Prefs = serde_json::from_str("{}").unwrap();
    assert!(prefs.automatic);
    assert_eq!(prefs, Prefs::default());
    let off: Prefs = serde_json::from_str(r#"{"automatic":false}"#).unwrap();
    assert!(!off.automatic);
    // A file from before the API dump switch keeps it on.
    assert!(off.api_dump);
}

#[test]
fn a_fresh_staging_folder_survives_another_copys_launch() {
    let dir = scratch("staging");
    let exe = dir.join("waveystudio");
    fs::write(&exe, "old").unwrap();
    let ours = install::Staging::new(&dir).unwrap();
    let theirs = dir.join(".waveystudio-update-1");
    fs::create_dir_all(&theirs).unwrap();
    assert!(ours
        .path()
        .ends_with(format!(".waveystudio-update-{}", std::process::id())));

    Location::of(&exe).clear_leftovers();
    assert!(ours.path().exists() && theirs.exists());

    install::clear_stale_staging(&dir, std::time::Duration::ZERO);
    assert!(!ours.path().exists() && !theirs.exists());
    assert!(exe.exists());
    drop(ours);
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn only_this_repos_release_pages_are_opened() {
    let page = "https://github.com/solal0/WaveyStudio/releases/tag/v0.3.0";
    assert_eq!(release::notes_page(page), page);
    let list = "https://github.com/solal0/WaveyStudio/releases";
    for bad in [
        "https://evil.example/",
        "https://github.com/solal0/WaveyStudio/releases.evil.example/x",
        "file:///etc/passwd",
    ] {
        assert_eq!(release::notes_page(bad), list);
    }
}

#[test]
fn every_request_names_the_release_version() {
    assert_eq!(
        wavey_net::USER_AGENT,
        concat!("wavey/", env!("CARGO_PKG_VERSION"))
    );
}

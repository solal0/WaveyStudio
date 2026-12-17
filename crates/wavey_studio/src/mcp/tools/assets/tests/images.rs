use serde_json::json;

use super::super::super::tests::{place, run};
use super::PNG;

#[test]
fn upload_image_says_why_it_cannot_run() {
    let (error, text) = run(
        &place(),
        "upload_image",
        json!({ "imagePaths": ["https://example.com/sky.png"] }),
    );
    assert!(error);
    assert!(
        text.contains("upload_image is not available in Wavey Studio"),
        "{text}"
    );
}

#[test]
fn store_image_keeps_a_local_image_under_a_handle() {
    let dir = std::env::temp_dir().join(format!("rbx-mcp-store-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("logo.png");
    std::fs::write(&file, PNG).unwrap();
    let empty = dir.join("empty.jpg");
    std::fs::write(&empty, b"").unwrap();
    let place_file = dir.join("place.rbxl");
    std::fs::write(&place_file, b"<roblox/>").unwrap();
    let dom = place();
    let (error, first) = run(&dom, "store_image", json!({ "filePath": file }));
    let (_, second) = run(&dom, "store_image", json!({ "filePath": file }));
    let (_, wrong) = run(&dom, "store_image", json!({ "filePath": place_file }));
    // Studio reads before it checks the name, so a missing file of the wrong
    // kind is unreadable rather than refused.
    let (_, missing) = run(
        &dom,
        "store_image",
        json!({ "filePath": dir.join("gone.gif") }),
    );
    let (_, blank) = run(&dom, "store_image", json!({ "filePath": empty }));
    let _ = std::fs::remove_dir_all(&dir);
    assert!(!error, "{first}");
    assert!(
        first.starts_with("IMAGEID_") && first.len() == 8 + 36,
        "{first}"
    );
    assert_ne!(first, second);
    assert_eq!(
        wrong,
        "Error loading image: Unsupported image file extension \".rbxl\". Supported: jpg, jpeg, png."
    );
    assert!(blank.starts_with("Error loading image: File is empty or could not be read:"));
    assert!(missing.starts_with("Error loading image: File is empty or could not be read:"));
}

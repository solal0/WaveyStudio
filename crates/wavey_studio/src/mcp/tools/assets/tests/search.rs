use serde_json::{json, Value};

use super::super::super::tests::{place, run};
use super::{json_body, mock};

/// Runs `search_asset` and reads its compact JSON answer.
fn search(arguments: Value) -> Value {
    let (error, text) = run(&place(), "search_asset", arguments);
    assert!(!error, "{text}");
    assert!(!text.contains('\n'), "Studio answers compact JSON: {text}");
    serde_json::from_str(&text).unwrap()
}

/// The store: hits 9 (paid) and 10 (free), then their details.
fn store() -> super::Seen {
    mock(|target, _| match target {
        t if t.contains("assets:search") => json_body(json!({
            "creatorStoreAssets": [{ "asset": { "id": 9 } }, { "asset": { "id": 10 } }],
        })),
        t if t.contains("/toolbox-service/v1/items/details") => json_body(json!({
            "data": [
                {
                    "asset": { "id": 10, "name": "Drizzle" },
                    "creator": { "name": "Sounds Inc" },
                    "fiatProduct": { "isFree": true, "published": true },
                },
                {
                    "asset": { "id": 9, "name": "Rain", "description": "Wet." },
                    "creator": { "name": "Sounds Inc" },
                },
            ],
        })),
        _ => (404, Vec::new()),
    })
}

#[test]
fn a_creator_store_search_answers_studios_rows_in_the_stores_order() {
    let seen = store();
    let answer = search(json!({
        "query": "rain",
        "scope": "creator_store",
        "assetType": "Audio",
        "maxResults": 3,
    }));
    assert_eq!(answer["status"], "success");
    assert_eq!(answer["scope"], "creator_store");
    assert_eq!(answer["resultCount"], 2);
    assert_eq!(answer["searchSources"], json!(["creator_store"]));
    let row = &answer["results"][0];
    assert_eq!(row["assetId"], "9");
    assert_eq!(row["name"], "Rain");
    assert_eq!(row["assetType"], "Audio");
    assert_eq!(row["isFree"], false);
    assert_eq!(row["description"], "Wet.");
    assert_eq!(row["creatorName"], "Sounds Inc");
    assert_eq!(
        row["creatorStoreUrl"],
        "https://create.roblox.com/store/asset/9"
    );
    assert_eq!(answer["results"][1]["name"], "Drizzle");
    let target = seen
        .lock()
        .unwrap()
        .iter()
        .map(|(target, _)| target.clone())
        .find(|target| target.contains("assets:search"))
        .unwrap();
    for part in ["searchCategoryType=Audio", "query=rain", "maxPageSize=3"] {
        assert!(target.contains(part), "{part} not in {target}");
    }
}

#[test]
fn a_price_filter_keeps_only_free_or_paid_hits() {
    store();
    let free = search(json!({ "query": "rain", "priceFilter": "free" }));
    assert_eq!(free["resultCount"], 1);
    assert_eq!(free["results"][0]["assetId"], "10");
    let paid = search(json!({ "query": "rain", "priceFilter": "paid" }));
    assert_eq!(paid["results"][0]["assetId"], "9");
}

#[test]
fn auto_skips_what_needs_an_account() {
    store();
    let answer = search(json!({ "query": "rain" }));
    assert_eq!(answer["scope"], "auto");
    for source in ["user", "group", "universe"] {
        assert!(
            answer["skippedSources"][source]
                .as_str()
                .unwrap()
                .contains("no Roblox account"),
            "{answer}"
        );
    }
    assert_eq!(answer["searchSources"], json!(["creator_store"]));
    let answer = search(json!({ "query": "rain", "includeSources": ["creator_store"] }));
    assert!(answer.get("skippedSources").is_none());
}

#[test]
fn a_search_that_needs_an_account_answers_why() {
    for scope in ["user", "group", "universe"] {
        let answer = search(json!({ "scope": scope }));
        assert_eq!(answer["status"], "error");
        assert!(
            answer["error"]
                .as_str()
                .unwrap()
                .contains("unavailable in Wavey Studio"),
            "{answer}"
        );
    }
    let answer = search(json!({ "scope": "everywhere" }));
    assert_eq!(answer["error"], "Unknown scope \"everywhere\".");
}

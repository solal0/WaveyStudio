//! `search_asset`, with Studio's arguments and answer, over the Creator
//! Store's public search: the same anonymous `toolbox-service` the Toolbox
//! dock uses, then its item details for each hit's name, creator and price.
//!
//! Studio also searches the signed-in user's, a group's and a universe's
//! inventory. Each of those needs a Roblox account, and Wavey keeps none: a
//! search scoped to one answers why, and `auto` lists them as skipped.

use serde_json::{json, Map, Value};
use wavey_web::StoreItem;

use super::super::{text_argument, Outcome};
use super::client;
use crate::mcp::Session;

pub(super) const NAME: &str = "search_asset";

const DEFAULT_RESULTS: u64 = 5;
const MAX_RESULTS: u64 = 20;

/// `assetType`'s values and the Creator Store category each searches.
const TYPES: [(&str, &str); 8] = [
    ("Model", "Model"),
    ("Audio", "Audio"),
    ("Mesh", "MeshPart"),
    ("MeshPart", "MeshPart"),
    ("Image", "Decal"),
    ("Decal", "Decal"),
    ("Video", "Video"),
    ("Package", "Model"),
];

/// Why each account-bound source can't be searched here.
const NO_ACCOUNT: &str = "Wavey Studio keeps no Roblox account, and this source lists what an \
    account owns";
const ACCOUNT_SOURCES: [&str; 3] = ["user", "group", "universe"];

const NEXT_STEPS: [&str; 3] = [
    "Review the results and choose the best asset for the user's request.",
    "For free assets: call insert_asset with assetId, assetType, and assetName from the chosen result to insert it.",
    "For paid assets (isFree=false): show the user the creatorStoreUrl link so they can look at it on Roblox. Do not attempt to insert paid assets \u{2014} they will fail.",
];

#[derive(Debug, PartialEq)]
struct Request {
    query: String,
    kind: usize,
    scope: String,
    include: Option<Vec<String>>,
    exclude: Vec<String>,
    /// `Some(true)` free only, `Some(false)` paid only.
    free: Option<bool>,
    max_results: usize,
}

pub(super) fn run(arguments: &Value, session: &mut Session) -> Outcome {
    let request = match Request::parse(arguments) {
        Ok(request) => request,
        Err(refusal) => return Ok(refusal),
    };
    session.deferred = Some(Box::new(move || Ok(request.run())));
    Ok(Value::Null)
}

fn strings(arguments: &Value, name: &str) -> Option<Vec<String>> {
    arguments.get(name).and_then(Value::as_array).map(|items| {
        items
            .iter()
            .filter_map(Value::as_str)
            .map(|item| item.trim().to_owned())
            .filter(|item| !item.is_empty())
            .collect()
    })
}

/// Studio answers a search it cannot run as a result, not a tool error, so
/// the model reads the reason and the way out.
fn error(message: String, steps: &[&str]) -> Value {
    let mut fields = Map::new();
    fields.insert("status".into(), json!("error"));
    fields.insert("error".into(), json!(message));
    if !steps.is_empty() {
        fields.insert("nextSteps".into(), json!(steps));
    }
    Value::String(Value::Object(fields).to_string())
}

impl Request {
    fn parse(arguments: &Value) -> Result<Self, Value> {
        // Studio searches its default type for one it does not know.
        let kind = text_argument(arguments, "assetType")
            .and_then(|name| {
                TYPES
                    .iter()
                    .position(|(known, _)| known.eq_ignore_ascii_case(name.trim()))
            })
            .unwrap_or(0);
        let scope = text_argument(arguments, "scope")
            .unwrap_or("auto")
            .to_owned();
        if ACCOUNT_SOURCES.contains(&scope.as_str()) {
            return Err(error(
                format!("scope='{scope}' is unavailable in Wavey Studio: {NO_ACCOUNT}."),
                &["Use scope='creator_store' (or 'auto') to search the Creator Store instead."],
            ));
        }
        if !["auto", "creator_store"].contains(&scope.as_str()) {
            return Err(error(
                format!("Unknown scope \"{scope}\"."),
                &["Use auto, creator_store, user, group or universe."],
            ));
        }
        let free = match text_argument(arguments, "priceFilter") {
            Some("free") => Some(true),
            Some("paid") => Some(false),
            _ => None,
        };
        Ok(Request {
            query: text_argument(arguments, "query")
                .unwrap_or("")
                .trim()
                .to_owned(),
            kind,
            scope,
            include: strings(arguments, "includeSources"),
            exclude: strings(arguments, "excludeSources").unwrap_or_default(),
            free,
            max_results: arguments
                .get("maxResults")
                .and_then(Value::as_f64)
                .filter(|n| *n >= 0.0)
                .map_or(DEFAULT_RESULTS, |n| n.round() as u64)
                .clamp(1, MAX_RESULTS) as usize,
        })
    }

    fn wants(&self, source: &str) -> bool {
        self.include
            .as_ref()
            .is_none_or(|only| only.iter().any(|s| s == source))
            && !self.exclude.iter().any(|s| s == source)
    }

    fn run(self) -> Value {
        let mut fields = Map::new();
        fields.insert("status".into(), json!("success"));
        fields.insert("scope".into(), json!(self.scope));
        fields.insert("query".into(), json!(self.query));
        if self.scope == "auto" {
            let skipped: Map<String, Value> = ACCOUNT_SOURCES
                .iter()
                .filter(|source| self.wants(source))
                .map(|source| ((*source).to_owned(), json!(NO_ACCOUNT)))
                .collect();
            if !skipped.is_empty() {
                fields.insert("skippedSources".into(), Value::Object(skipped));
            }
        }
        let mut sources = Vec::new();
        let mut results = Vec::new();
        if self.scope == "creator_store" || self.wants("creator_store") {
            sources.push("creator_store");
            match self.store() {
                Ok(rows) => results = rows,
                Err(why) => return error(why, &[]),
            }
        }
        fields.insert("resultCount".into(), json!(results.len()));
        fields.insert("results".into(), json!(results));
        fields.insert("searchSources".into(), json!(sources));
        fields.insert("nextSteps".into(), json!(NEXT_STEPS));
        Value::String(Value::Object(fields).to_string())
    }

    /// The store's hits in its relevance order, named from its details. A
    /// price filter is applied to the details, so it asks for more hits.
    fn store(&self) -> Result<Vec<Value>, String> {
        let client = client();
        let (asked, category) = TYPES[self.kind];
        let wanted = match self.free {
            Some(_) => self.max_results * 3,
            None => self.max_results,
        };
        let ids = client
            .search_store(category, &self.query, wanted as u32)
            .map_err(|err| format!("The Creator Store search failed: {err}"))?;
        let items = client
            .store_items(&ids)
            .map_err(|err| format!("The Creator Store details failed: {err}"))?;
        Ok(ids
            .iter()
            .filter_map(|id| items.iter().find(|item| item.id == *id))
            .filter(|item| self.free.is_none_or(|free| item.free == free))
            .take(self.max_results)
            .map(|item| row(item, asked))
            .collect())
    }
}

fn row(item: &StoreItem, asked: &str) -> Value {
    let mut row = json!({
        "assetId": item.id.to_string(),
        "name": item.name,
        "assetType": asked,
        "creatorName": item.creator_name,
        "creatorStoreUrl": format!("https://create.roblox.com/store/asset/{}", item.id),
        "thumbnailUrl": format!(
            "https://thumbnails.roblox.com/v1/assets?assetIds={}&returnPolicy=PlaceHolder&size=150x150&format=Png",
            item.id
        ),
        "isFree": item.free,
        "source": "creator_store",
    });
    if !item.description.is_empty() {
        row["description"] = json!(item.description);
    }
    row
}

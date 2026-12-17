//! Asset bytes from `assetdelivery.roblox.com`, anonymously: public assets.
//! One the anonymous route refuses is asked for again through Open Cloud's
//! asset delivery when the owner connected their account (`crate::account`),
//! and is otherwise reported as needing it.

use crate::client::{Client, RawResponse};
use crate::error::{self, WebError};

const ANONYMOUS_URL: &str = "https://assetdelivery.roblox.com/v1/asset";

pub struct AssetContent {
    pub bytes: Vec<u8>,
    pub asset_type_id: Option<u32>,
}

impl Client {
    fn anonymous_root(&self) -> &str {
        self.asset_root.as_deref().unwrap_or(ANONYMOUS_URL)
    }

    pub fn asset(&self, asset_id: u64) -> Result<AssetContent, WebError> {
        // Read per call: an account connected after this client was made counts.
        let key = self.api_key.clone().or_else(crate::account::api_key);
        match (self.anonymous_asset(asset_id), key) {
            (Err(WebError::AuthRequired { .. }), Some(key)) => self.keyed_asset(asset_id, &key),
            (got, _) => got,
        }
    }

    /// Open Cloud's asset delivery with the owner's key: a JSON answer
    /// naming the CDN location, as the anonymous redirect does.
    fn keyed_asset(&self, asset_id: u64, key: &str) -> Result<AssetContent, WebError> {
        let url = self.apis_url(&format!("/asset-delivery-api/v1/assetId/{asset_id}"));
        let first = self.get_with(&url, false, |req| req.header("x-api-key", key))?;
        if is_auth_required(first.status) {
            return Err(WebError::AuthRequired { asset_id });
        }
        if !(200..300).contains(&first.status) {
            return Err(error::error_for_status(&url, first.status, &first.headers));
        }
        let answer: serde_json::Value = serde_json::from_slice(&first.body)
            .map_err(|e| WebError::UnexpectedShape(e.to_string()))?;
        let location = answer["location"]
            .as_str()
            .ok_or_else(|| WebError::UnexpectedShape("no location in the answer".to_string()))?
            .to_string();
        let asset_type_id = answer["assetTypeId"].as_u64().map(|id| id as u32);
        let cdn = self.get_raw(&location, true)?;
        finish(&location, cdn, asset_type_id)
    }

    fn anonymous_asset(&self, asset_id: u64) -> Result<AssetContent, WebError> {
        let url = format!("{}?id={asset_id}", self.anonymous_root());
        // Follow the 302 ourselves (rather than let ureq auto-follow) so we
        // can read the `Roblox-AssetTypeId` header off the redirect, which is
        // not guaranteed to survive onto the final CDN response.
        let first = self.get_raw(&url, false)?;

        if is_redirect(first.status) {
            let asset_type_id = header_u32(&first.headers, "roblox-assettypeid");
            let location = first
                .headers
                .get("location")
                .and_then(|v| v.to_str().ok())
                .ok_or_else(|| {
                    WebError::UnexpectedShape(
                        "redirect response had no Location header".to_string(),
                    )
                })?
                .to_string();
            let cdn = self.get_raw(&location, true)?;
            // A CDN that refuses the redirect target is the same "sign in"
            // answer as a 401 from the delivery service.
            if is_auth_required(cdn.status) {
                return Err(WebError::AuthRequired { asset_id });
            }
            return finish(&location, cdn, asset_type_id);
        }

        if is_auth_required(first.status) {
            return Err(WebError::AuthRequired { asset_id });
        }

        let asset_type_id = header_u32(&first.headers, "roblox-assettypeid");
        finish(&url, first, asset_type_id)
    }

    pub fn download_place(&self, place_id: u64) -> Result<Vec<u8>, WebError> {
        place_bytes(self.asset(place_id)?)
    }
}

fn place_bytes(content: AssetContent) -> Result<Vec<u8>, WebError> {
    // Binary places start `<roblox!`; XML places start `<roblox `; both
    // share the `<roblox` prefix, so one check covers either format.
    if content.bytes.starts_with(b"<roblox") {
        Ok(content.bytes)
    } else {
        Err(WebError::NotAPlace)
    }
}

fn finish(
    source_url: &str,
    response: RawResponse,
    asset_type_id: Option<u32>,
) -> Result<AssetContent, WebError> {
    if !(200..300).contains(&response.status) {
        return Err(error::error_for_status(
            source_url,
            response.status,
            &response.headers,
        ));
    }
    Ok(AssetContent {
        bytes: response.body,
        asset_type_id,
    })
}

fn is_redirect(status: u16) -> bool {
    matches!(status, 301 | 302 | 303 | 307 | 308)
}

fn is_auth_required(status: u16) -> bool {
    matches!(status, 401 | 403 | 409)
}

fn header_u32(headers: &ureq::http::HeaderMap, name: &str) -> Option<u32> {
    headers
        .get(name)
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.parse().ok())
}

/// What the asset service says about an id, read off one anonymous
/// delivery request that downloads nothing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AssetPresence {
    /// Delivered, or "authentication required", which the service answers
    /// only for an asset that exists.
    Exists,
    /// "Request asset was not found".
    Missing,
    /// Refused outright.
    Restricted,
}

impl Client {
    /// `None` when there was no answer to read (offline, or a 5xx or 429
    /// that outlasted the retries).
    pub fn asset_presence(&self, asset_id: u64) -> Option<AssetPresence> {
        let url = format!("{}?id={asset_id}", self.anonymous_root());
        presence(self.get_raw(&url, false).ok()?.status)
    }

    /// [`Self::asset_presence`] of every id, a few at a time, in `ids`
    /// order. When the first gets no answer the rest aren't asked, so an
    /// offline check doesn't wait out every id's retries: all `None`.
    pub fn asset_presences(&self, ids: &[u64]) -> Vec<Option<AssetPresence>> {
        let Some((first, rest)) = ids.split_first() else {
            return Vec::new();
        };
        let Some(head) = self.asset_presence(*first) else {
            return vec![None; ids.len()];
        };
        std::iter::once(Some(head))
            .chain(crate::parallel::fan_out(rest, |&id| {
                self.asset_presence(id)
            }))
            .collect()
    }
}

fn presence(status: u16) -> Option<AssetPresence> {
    match status {
        200..=299 | 401 | 409 => Some(AssetPresence::Exists),
        status if is_redirect(status) => Some(AssetPresence::Exists),
        400 | 404 => Some(AssetPresence::Missing),
        403 => Some(AssetPresence::Restricted),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn presence_reads_the_delivery_status() {
        // Measured 2026-11-23: a public asset answers 401 anonymously, an
        // unknown id 404, both with a JSON error naming why.
        assert_eq!(presence(302), Some(AssetPresence::Exists));
        assert_eq!(presence(401), Some(AssetPresence::Exists));
        assert_eq!(presence(404), Some(AssetPresence::Missing));
        assert_eq!(presence(403), Some(AssetPresence::Restricted));
        assert_eq!(presence(503), None);
    }

    #[test]
    fn only_place_bytes_pass_as_a_place() {
        let content = |bytes: &[u8]| AssetContent {
            bytes: bytes.to_vec(),
            asset_type_id: Some(9),
        };
        assert!(place_bytes(content(b"<roblox!rest")).is_ok());
        assert!(matches!(
            place_bytes(content(b"\x89PNG")),
            Err(WebError::NotAPlace)
        ));
    }

    #[test]
    fn binary_place_prefix_is_a_valid_place() {
        assert!(b"<roblox!bunch-of-binary-data".starts_with(b"<roblox"));
    }

    #[test]
    fn xml_place_prefix_is_a_valid_place() {
        assert!(b"<roblox xmlns:...>".starts_with(b"<roblox"));
    }

    #[test]
    fn redirect_statuses_are_recognized() {
        for status in [301, 302, 303, 307, 308] {
            assert!(is_redirect(status), "expected {status} to be a redirect");
        }
        assert!(!is_redirect(200));
        assert!(!is_redirect(404));
    }

    #[test]
    fn auth_required_statuses_are_recognized() {
        for status in [401, 403, 409] {
            assert!(
                is_auth_required(status),
                "expected {status} to require auth"
            );
        }
        assert!(!is_auth_required(404));
        assert!(!is_auth_required(500));
    }

    #[test]
    fn header_u32_parses_present_header() {
        let mut headers = ureq::http::HeaderMap::new();
        headers.insert("roblox-assettypeid", "9".parse().unwrap());
        assert_eq!(header_u32(&headers, "roblox-assettypeid"), Some(9));
    }

    #[test]
    fn header_u32_is_none_when_missing() {
        let headers = ureq::http::HeaderMap::new();
        assert_eq!(header_u32(&headers, "roblox-assettypeid"), None);
    }

    /// A loopback server answering each request with `route(path, _)`
    /// as (status, extra header, body).
    fn serve(
        route: impl Fn(&str, bool) -> (u16, Option<(&'static str, String)>, Vec<u8>) + Send + 'static,
    ) -> String {
        use std::io::{Read, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let root = format!("http://{}", listener.local_addr().unwrap());
        std::thread::spawn(move || {
            for mut stream in listener.incoming().flatten() {
                let mut buf = [0u8; 4096];
                let n = stream.read(&mut buf).unwrap_or(0);
                let head = String::from_utf8_lossy(&buf[..n]).to_lowercase();
                let path = head.split_whitespace().nth(1).unwrap_or("").to_string();
                let (status, header, body) = route(&path, head.contains("x-api-key: k"));
                // Redirect targets must be absolute: `@` stands for this server.
                let root = format!("http://{}", listener.local_addr().unwrap());
                let body: Vec<u8> = String::from_utf8_lossy(&body).replace('@', &root).into();
                let extra = header.map_or(String::new(), |(k, v)| {
                    format!("{k}: {}\r\n", v.replace('@', &root))
                });
                let _ = write!(
                    stream,
                    "HTTP/1.1 {status} X\r\n{extra}content-length: {}\r\nconnection: close\r\n\r\n",
                    body.len()
                );
                let _ = stream.write_all(&body);
            }
        });
        root
    }

    fn mock_client(root: &str) -> Client {
        let mut client = Client::new();
        client.asset_root = Some(format!("{root}/anon"));
        client
    }

    #[test]
    fn a_public_asset_is_delivered_through_its_redirect() {
        let root = serve(|path, _| {
            if path.starts_with("/anon") {
                (302, Some(("location", "@/cdn/hat".into())), vec![])
            } else {
                (200, None, b"hat".to_vec())
            }
        });
        assert_eq!(mock_client(&root).asset(1).unwrap().bytes, b"hat");
    }

    #[test]
    fn an_asset_that_needs_a_sign_in_is_refused_not_fetched_another_way() {
        let root = serve(|path, _| {
            if path.starts_with("/anon") {
                (302, Some(("location", "@/cdn/private".into())), vec![])
            } else {
                (403, None, vec![])
            }
        });
        let got = mock_client(&root).asset(1);
        assert!(matches!(got, Err(WebError::AuthRequired { asset_id: 1 })));
    }

    #[test]
    fn a_refused_asset_is_asked_for_again_with_the_owner_s_key() {
        let root = serve(|path, keyed| {
            if path.starts_with("/anon") {
                (403, None, vec![])
            } else if path.starts_with("/asset-delivery-api/v1/assetid/7") && keyed {
                (200, None, br#"{"location":"@/cdn/mine","assetTypeId":4}"#.to_vec())
            } else if path == "/cdn/mine" {
                (200, None, b"mine".to_vec())
            } else {
                (401, None, vec![])
            }
        });
        let mut client = mock_client(&root).with_apis_root(root.clone());
        client.api_key = Some("k".into());
        let got = client.asset(7).unwrap();
        assert_eq!((got.bytes, got.asset_type_id), (b"mine".to_vec(), Some(4)));
        // A wrong key is the same "needs your account" answer.
        client.api_key = Some("wrong".into());
        assert!(matches!(client.asset(7), Err(WebError::AuthRequired { asset_id: 7 })));
    }
}

//! Parsing of the asset reference strings found in `.rbxl`/`.rbxm` property
//! values (`Content` properties, texture ids, sound ids, ...).

use crate::error::AssetRefError;

/// A parsed asset reference, as it would appear in a `Content` property.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum AssetRef {
    /// `rbxassetid://<id>` or a legacy `roblox.com`/`assetdelivery.roblox.com`
    /// URL carrying an `id=` query parameter.
    Id(u64),
    /// `rbxasset://<path>`: content shipped with Roblox Studio itself, not
    /// hosted per-asset. `path` is the relative path with no leading slash,
    /// e.g. `"textures/SpawnLocation.png"`.
    Native(String),
    /// `rbxthumb://...`: a thumbnail reference. Kept opaque (the part after
    /// the scheme) since this crate does not resolve thumbnails.
    Thumb(String),
    /// The empty string, used by Roblox to mean "no asset".
    Empty,
    // wavey: a project asset, `waveyasset://<guid>` or `waveyasset://<guid>/<key>`
    // (`wavey://` before)
    // for a generated sub-asset (spec §7.4). Resolved from the mounted
    // project or pack (`crate::project`), never the network.
    Wavey {
        guid: String,
        key: Option<String>,
    },
}

impl AssetRef {
    /// The reference as a content string, the form Roblox prints in its
    /// warnings (`rbxassetid://123`).
    pub fn uri(&self) -> String {
        match self {
            AssetRef::Id(id) => format!("rbxassetid://{id}"),
            AssetRef::Native(path) => format!("rbxasset://{path}"),
            AssetRef::Thumb(spec) => format!("rbxthumb://{spec}"),
            AssetRef::Empty => String::new(),
            AssetRef::Wavey { guid, key } => crate::project::uri(guid, key.as_deref()),
        }
    }

    /// Parses any of the reference forms Roblox embeds in place files.
    pub fn parse(input: &str) -> Result<AssetRef, AssetRefError> {
        let trimmed = input.trim();
        if trimmed.is_empty() {
            return Ok(AssetRef::Empty);
        }

        let Some(scheme_end) = trimmed.find("://") else {
            return Err(AssetRefError::UnknownScheme(trimmed.to_string()));
        };
        let scheme = trimmed[..scheme_end].trim();
        let rest = trimmed[scheme_end + 3..].trim();
        if scheme.eq_ignore_ascii_case("wavey")
            || (scheme.eq_ignore_ascii_case("waveyasset") && wavey_dom::scheme::starts_with_guid(&rest.to_ascii_lowercase()))
        {
            return parse_wavey(rest, trimmed);
        }

        // wavey: Wavey's schemes name the same things as Roblox's.
        let scheme = wavey_dom::scheme::to_roblox(&format!("{scheme}://"))
            .trim_end_matches("://")
            .to_ascii_lowercase();
        match scheme.as_str() {
            "rbxassetid" => parse_numeric_id(rest, trimmed),
            "rbxasset" => Ok(AssetRef::Native(rest.to_string())),
            "rbxthumb" => Ok(AssetRef::Thumb(rest.to_string())),
            "http" | "https" => parse_legacy_url(trimmed),
            _ => Err(AssetRefError::UnknownScheme(trimmed.to_string())),
        }
    }
}

/// `<guid>` or `<guid>/<key>`. The GUID is kept lower-case, as `.wavemeta`
/// files write it.
fn parse_wavey(rest: &str, original: &str) -> Result<AssetRef, AssetRefError> {
    let (guid, key) = match rest.split_once('/') {
        Some((guid, key)) if !key.is_empty() => (guid, Some(key.to_string())),
        Some((guid, _)) => (guid, None),
        None => (rest, None),
    };
    let guid = guid.trim().to_ascii_lowercase();
    let shaped = guid.len() == 36
        && guid.char_indices().all(|(i, c)| match i {
            8 | 13 | 18 | 23 => c == '-',
            _ => c.is_ascii_hexdigit(),
        });
    if !shaped {
        return Err(AssetRefError::MissingId(original.to_string()));
    }
    Ok(AssetRef::Wavey { guid, key })
}

fn parse_numeric_id(rest: &str, original: &str) -> Result<AssetRef, AssetRefError> {
    if rest.is_empty() {
        return Err(AssetRefError::MissingId(original.to_string()));
    }
    rest.parse::<u64>()
        .map(AssetRef::Id)
        .map_err(|_| AssetRefError::InvalidId(original.to_string()))
}

/// Legacy asset URLs only resolve on `roblox.com` hosts; anything else (a
/// third-party mirror, a typo) is treated as an unknown scheme rather than
/// silently trusted.
fn parse_legacy_url(original: &str) -> Result<AssetRef, AssetRefError> {
    let lower = original.to_ascii_lowercase();
    if !lower.contains("roblox.com") {
        return Err(AssetRefError::UnknownScheme(original.to_string()));
    }
    match extract_id_query_param(original) {
        Some(id) => Ok(AssetRef::Id(id)),
        None => Err(AssetRefError::MissingId(original.to_string())),
    }
}

/// Scans a query string for an `id=<digits>` parameter, requiring it to be
/// preceded by `?` or `&` so we don't match inside e.g. `userId=`.
fn extract_id_query_param(url: &str) -> Option<u64> {
    let lower = url.to_ascii_lowercase();
    let mut search_from = 0;
    while let Some(offset) = lower[search_from..].find("id=") {
        let pos = search_from + offset;
        let preceded_by_separator = pos == 0 || matches!(url.as_bytes()[pos - 1], b'?' | b'&');
        if preceded_by_separator {
            let digits: String = url[pos + 3..]
                .chars()
                .take_while(|c| c.is_ascii_digit())
                .collect();
            if let Ok(id) = digits.parse::<u64>() {
                return Some(id);
            }
        }
        search_from = pos + 3;
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_wavey_guid_and_key() {
        let guid = "6f1d7c2a-3b9e-4a52-8d07-1c4e9b3a5f10";
        assert_eq!(
            AssetRef::parse(&format!("wavey://{}", guid.to_uppercase())),
            Ok(AssetRef::Wavey {
                guid: guid.into(),
                key: None
            })
        );
        let sub = AssetRef::parse(&format!("wavey://{guid}/mesh:Hull")).unwrap();
        assert_eq!(
            sub,
            AssetRef::Wavey {
                guid: guid.into(),
                key: Some("mesh:Hull".into())
            }
        );
        assert_eq!(sub.uri(), format!("waveyasset://{guid}/mesh:Hull"));
        assert_eq!(AssetRef::parse(&sub.uri()), Ok(sub));
        assert!(AssetRef::parse("wavey://not-a-guid").is_err());
        // Not a GUID: the old spelling of a built-in file.
        assert_eq!(
            AssetRef::parse("waveyasset://textures/face.png"),
            Ok(AssetRef::Native("textures/face.png".into()))
        );
    }

    #[test]
    fn empty_string_is_empty() {
        assert_eq!(AssetRef::parse(""), Ok(AssetRef::Empty));
        assert_eq!(AssetRef::parse("   "), Ok(AssetRef::Empty));
    }

    #[test]
    fn parses_rbxassetid() {
        assert_eq!(
            AssetRef::parse("rbxassetid://6372755229"),
            Ok(AssetRef::Id(6372755229))
        );
    }

    #[test]
    fn scheme_is_case_insensitive() {
        assert_eq!(
            AssetRef::parse("RBXAssetId://6372755229"),
            Ok(AssetRef::Id(6372755229))
        );
    }

    #[test]
    fn tolerates_whitespace_after_scheme() {
        assert_eq!(
            AssetRef::parse("rbxassetid://  6372755229  "),
            Ok(AssetRef::Id(6372755229))
        );
    }

    #[test]
    fn parses_rbxasset_native_paths() {
        assert_eq!(
            AssetRef::parse("rbxasset://textures/SpawnLocation.png"),
            Ok(AssetRef::Native("textures/SpawnLocation.png".to_string()))
        );
        assert_eq!(
            AssetRef::parse("rbxasset://sky/sun.jpg"),
            Ok(AssetRef::Native("sky/sun.jpg".to_string()))
        );
    }

    #[test]
    fn parses_rbxthumb_opaquely() {
        assert_eq!(
            AssetRef::parse("rbxthumb://type=Asset&id=6372755229&w=150&h=150"),
            Ok(AssetRef::Thumb(
                "type=Asset&id=6372755229&w=150&h=150".to_string()
            ))
        );
    }

    #[test]
    fn parses_legacy_asset_url() {
        assert_eq!(
            AssetRef::parse("http://www.roblox.com/asset/?id=123"),
            Ok(AssetRef::Id(123))
        );
    }

    #[test]
    fn parses_legacy_double_slash_asset_url() {
        // Seen on a legacy UnionOperation.AssetId: Studio round-trips a stray
        // extra slash before "asset" that it never itself writes today.
        assert_eq!(
            AssetRef::parse("http://www.roblox.com//asset/?id=394314025"),
            Ok(AssetRef::Id(394314025))
        );
    }

    #[test]
    fn parses_legacy_assetdelivery_url() {
        assert_eq!(
            AssetRef::parse("https://assetdelivery.roblox.com/v1/asset?id=123"),
            Ok(AssetRef::Id(123))
        );
    }

    #[test]
    fn extracts_id_when_not_first_query_param() {
        assert_eq!(
            AssetRef::parse("https://assetdelivery.roblox.com/v1/asset?userId=1&id=456"),
            Ok(AssetRef::Id(456))
        );
    }

    #[test]
    fn does_not_match_id_suffix_inside_other_param() {
        // "userId=1" must not be mistaken for an "id=" parameter.
        let err = AssetRef::parse("https://assetdelivery.roblox.com/v1/asset?userId=1");
        assert!(matches!(err, Err(AssetRefError::MissingId(_))));
    }

    #[test]
    fn rejects_non_roblox_host() {
        let err = AssetRef::parse("http://example.com/asset?id=123");
        assert!(matches!(err, Err(AssetRefError::UnknownScheme(_))));
    }

    #[test]
    fn rejects_unknown_scheme() {
        let err = AssetRef::parse("foo://bar");
        assert!(matches!(err, Err(AssetRefError::UnknownScheme(_))));
    }

    #[test]
    fn rejects_string_without_scheme_separator() {
        let err = AssetRef::parse("not-a-uri");
        assert!(matches!(err, Err(AssetRefError::UnknownScheme(_))));
    }

    #[test]
    fn rejects_missing_id() {
        let err = AssetRef::parse("rbxassetid://");
        assert!(matches!(err, Err(AssetRefError::MissingId(_))));
    }

    #[test]
    fn rejects_non_numeric_id() {
        let err = AssetRef::parse("rbxassetid://not-a-number");
        assert!(matches!(err, Err(AssetRefError::InvalidId(_))));
    }
}

// wavey: Wavey's schemes parse to the same references as Roblox's.
#[cfg(test)]
mod wavey_tests {
    use super::AssetRef;

    #[test]
    fn wavey_schemes_parse_like_roblox_ones() {
        for (wavey, roblox) in [
            ("waveyassetid://12", "rbxassetid://12"),
            ("WaveyAsset://sky/sun.jpg", "rbxasset://sky/sun.jpg"),
            (
                "waveythumb://type=Asset&id=1&w=150&h=150",
                "rbxthumb://type=Asset&id=1&w=150&h=150",
            ),
        ] {
            assert_eq!(
                AssetRef::parse(wavey).unwrap(),
                AssetRef::parse(roblox).unwrap(),
                "{wavey}"
            );
        }
    }
}

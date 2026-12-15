//! Build profiles (spec §10.3), read from `wavey.project.json`'s `builds`.
//! `development` and `release` exist without being written down; a key a
//! profile leaves out takes its kind's default. Keys this build does not
//! use yet (signing, encryption, scripts as bytecode) are ignored.

use serde_json::Value;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Development,
    Release,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Profile {
    pub name: String,
    pub kind: Kind,
    /// Where the finished build goes, project-relative.
    pub directory: String,
    /// The game's program name, without `.exe`; the title when unset.
    pub exe_name: Option<String>,
    /// Globs (project-relative, `**` across folders) always included.
    pub include: Vec<String>,
    pub exclude: Vec<String>,
    /// `contentPolicy.unreferencedAssets: "include-all"`.
    pub include_unreferenced: bool,
    /// `contentPolicy.robloxContent`: carry the kept Roblox content the game
    /// uses (D-24, default) or leave it to be downloaded at first run.
    pub carry_roblox: bool,
    /// Frames of `--smoke-test`, or `None` when it is off.
    pub smoke_frames: Option<u64>,
    /// `postBuild.zip`.
    pub zip: bool,
}

impl Profile {
    /// The profile `name` from `builds` (the manifest's object).
    pub fn from_builds(builds: &Value, name: &str) -> Result<Profile, String> {
        let entry = builds.get(name);
        let kind = match entry.and_then(|e| e["kind"].as_str()) {
            Some("release") => Kind::Release,
            Some("development") => Kind::Development,
            Some(other) => return Err(format!("profile {name:?}: unknown kind {other:?}")),
            None if name == "release" => Kind::Release,
            None if name == "development" => Kind::Development,
            None if entry.is_some() => Kind::Development,
            None => {
                return Err(format!(
                    "no build profile {name:?} (development and release always exist)"
                ))
            }
        };
        let empty = Value::Null;
        let e = entry.unwrap_or(&empty);
        let strings = |v: &Value| -> Vec<String> {
            v.as_array()
                .map(|a| {
                    a.iter()
                        .filter_map(|s| s.as_str().map(str::to_owned))
                        .collect()
                })
                .unwrap_or_default()
        };
        let release = kind == Kind::Release;
        let smoke_on = e["smokeTest"]["enabled"].as_bool().unwrap_or(true);
        let seconds = e["smokeTest"]["seconds"].as_f64().unwrap_or(5.0).max(0.1);
        Ok(Profile {
            name: name.to_owned(),
            kind,
            directory: e["output"]["directory"]
                .as_str()
                .map_or_else(|| format!("build/{name}"), str::to_owned),
            exe_name: e["output"]["name"].as_str().map(str::to_owned),
            include: match e.get("include") {
                Some(list) => strings(list),
                None => vec!["data/**".into()],
            },
            exclude: strings(&e["exclude"]),
            include_unreferenced: e["contentPolicy"]["unreferencedAssets"].as_str()
                == Some("include-all"),
            carry_roblox: e["contentPolicy"]["robloxContent"].as_str() != Some("download"),
            smoke_frames: smoke_on.then(|| (seconds * 60.0).round() as u64),
            zip: e["postBuild"]["zip"].as_bool().unwrap_or(release),
        })
    }
}

/// Whether the project-relative `path` matches `pattern`: `**` is any
/// number of folders, `*` any run of characters within one name, `?` one.
pub fn glob(pattern: &str, path: &str) -> bool {
    let pattern: Vec<&str> = pattern.trim_start_matches("./").split('/').collect();
    let path: Vec<&str> = path.split('/').collect();
    segments(&pattern, &path)
}

fn segments(pattern: &[&str], path: &[&str]) -> bool {
    match pattern.split_first() {
        None => path.is_empty(),
        Some((&"**", rest)) => (0..=path.len()).any(|skip| segments(rest, &path[skip..])),
        Some((first, rest)) => path
            .split_first()
            .is_some_and(|(name, tail)| name_matches(first, name) && segments(rest, tail)),
    }
}

fn name_matches(pattern: &str, name: &str) -> bool {
    let (p, n): (Vec<char>, Vec<char>) = (pattern.chars().collect(), name.chars().collect());
    fn go(p: &[char], n: &[char]) -> bool {
        match p.split_first() {
            None => n.is_empty(),
            Some(('*', rest)) => (0..=n.len()).any(|skip| go(rest, &n[skip..])),
            Some(('?', rest)) => !n.is_empty() && go(rest, &n[1..]),
            Some((c, rest)) => {
                n.first().is_some_and(|m| m.eq_ignore_ascii_case(c)) && go(rest, &n[1..])
            }
        }
    }
    go(&p, &n)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn the_two_profiles_exist_unwritten() {
        let builds = json!({});
        let release = Profile::from_builds(&builds, "release").unwrap();
        assert_eq!(release.kind, Kind::Release);
        assert_eq!(release.directory, "build/release");
        assert!(release.zip && release.carry_roblox);
        assert_eq!(release.smoke_frames, Some(300));
        let dev = Profile::from_builds(&builds, "development").unwrap();
        assert!(!dev.zip);
        assert!(Profile::from_builds(&builds, "demo")
            .unwrap_err()
            .contains("no build profile"));
    }

    #[test]
    fn a_written_profile_overrides_its_kind() {
        let builds = json!({"demo": {
            "kind": "release",
            "output": {"directory": "out/demo", "name": "Demo"},
            "include": [],
            "contentPolicy": {"unreferencedAssets": "include-all", "robloxContent": "download"},
            "smokeTest": {"enabled": false},
            "postBuild": {"zip": false}
        }});
        let demo = Profile::from_builds(&builds, "demo").unwrap();
        assert_eq!(demo.directory, "out/demo");
        assert_eq!(demo.exe_name.as_deref(), Some("Demo"));
        assert!(demo.include.is_empty() && demo.include_unreferenced && !demo.carry_roblox);
        assert_eq!((demo.smoke_frames, demo.zip), (None, false));
    }

    #[test]
    fn globs_cross_folders_only_with_two_stars() {
        assert!(glob("data/**", "data/levels/1.csv"));
        assert!(glob("data/**", "data/a.bin"));
        assert!(!glob("data/*", "data/levels/1.csv"));
        assert!(glob("assets/**/*.PSD", "assets/art/x/cover.psd"));
        assert!(glob("assets/?.txt", "assets/a.txt"));
        assert!(!glob("assets/**", "data/a.txt"));
    }
}

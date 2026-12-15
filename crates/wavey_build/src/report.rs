//! `build-report.json` (spec §10.8): what went in, what was left out, what
//! was found, and what came out, with hashes.

use std::path::Path;
use std::time::SystemTime;

use serde_json::{json, Value};

use crate::diagnostic::Diagnostic;
use crate::profile::Profile;
use crate::resolve::Plan;
use crate::roblox::Kept;
use crate::Stage;

pub struct Inputs<'a> {
    pub project: &'a wavey_project::Project,
    pub profile: &'a Profile,
    pub plan: &'a Plan,
    pub kept: &'a Kept,
    pub manifest: &'a wavey_pack::Manifest,
    pub started: SystemTime,
    pub pack_sha: &'a str,
    pub smoke: Option<&'a Value>,
    /// Folder, program and archive, for a build that finished.
    pub output: Option<(&'a Path, &'a Path, Option<&'a Path>)>,
}

pub fn build(inputs: &Inputs, diags: &[Diagnostic], timings: &[(Stage, f64)]) -> Value {
    let unix = |t: SystemTime| {
        t.duration_since(SystemTime::UNIX_EPOCH)
            .map_or(0, |d| d.as_secs())
    };
    let assets: Vec<Value> = inputs
        .plan
        .assets
        .iter()
        .map(|(guid, a)| {
            json!({
                "path": a.path,
                "guid": guid,
                "kind": a.meta.kind.name(),
                "size": a.meta.source.size,
                "sha256": a.meta.source.sha256,
                "subAssets": a.meta.sub_assets.len(),
                "why": a.why,
            })
        })
        .collect();
    let excluded: Vec<Value> = inputs
        .plan
        .excluded
        .iter()
        .map(|(path, why)| json!({"path": path, "why": why}))
        .collect();
    let listed: u64 = inputs.manifest.content.values().map(|p| p.size).sum();
    let named: u64 = inputs
        .manifest
        .assets
        .iter()
        .map(|a| a.size + a.sub_assets.iter().map(|s| s.size).sum::<u64>())
        .sum();
    let output = inputs.output.map(|(dir, program, archive)| {
        json!({
            "folder": dir.display().to_string(),
            "program": {"path": program.display().to_string(), "sha256": file_sha(program)},
            "pack": {"path": "data/game.wavepack", "sha256": inputs.pack_sha},
            "archive": archive.map(|a| json!({"path": a.display().to_string(), "sha256": file_sha(a)})),
        })
    });
    json!({
        "format": "wavey.build-report",
        "formatVersion": 1,
        "wavey": env!("CARGO_PKG_VERSION"),
        "runtimeApiLevel": wavey_pack::RUNTIME_API_LEVEL,
        "game": {
            "gameId": inputs.manifest.game.game_id,
            "title": inputs.manifest.game.title,
            "version": inputs.manifest.game.version,
        },
        "project": inputs.project.manifest().name,
        "profile": inputs.profile.name,
        "target": crate::bundle::TARGET,
        "started": unix(inputs.started),
        "stages": timings.iter().map(|(s, t)| json!({"stage": s.name(), "seconds": t})).collect::<Vec<_>>(),
        "ok": output.is_some(),
        "scenes": inputs.plan.scenes.iter().map(|s| s.path.clone()).collect::<Vec<_>>(),
        "assets": assets,
        "excluded": excluded,
        "dedupSavedBytes": named.saturating_sub(listed),
        "roblox": {
            "files": inputs.kept.ids.len() + inputs.kept.native.len(),
            "bytes": inputs.kept.bytes(),
            "missing": inputs.kept.missing,
        },
        "diagnostics": diags.iter().map(Diagnostic::to_json).collect::<Vec<_>>(),
        "smokeTest": inputs.smoke.cloned(),
        "output": output,
    })
}

fn file_sha(path: &Path) -> Option<String> {
    std::fs::read(path)
        .ok()
        .map(|bytes| wavey_pack::sha256(&bytes))
}

pub fn write(path: &Path, report: &Value) -> Result<(), String> {
    let text = serde_json::to_string_pretty(report).unwrap_or_default() + "\n";
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|err| format!("{}: {err}", parent.display()))?;
    }
    std::fs::write(path, text).map_err(|err| format!("{}: {err}", path.display()))
}

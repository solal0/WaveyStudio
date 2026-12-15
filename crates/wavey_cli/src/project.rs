//! `wavey new`, `wavey import`, `wavey assets`.

use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

use wavey_project::import::{self, Collision, Options};
use wavey_project::templates::{self, Template};
use wavey_project::Project;

/// Makes a project in `folder` (missing or empty) from `template` and
/// returns its scene. `name` defaults to the folder's name.
pub fn create(folder: &Path, name: Option<&str>, template: Template) -> Result<PathBuf, String> {
    let name = name
        .map(str::to_string)
        .or_else(|| folder.file_name().map(|n| n.to_string_lossy().into_owned()))
        .unwrap_or_else(|| "MyGame".into());
    let project = templates::create(folder, &name, template, templates::plain_scene())
        .map_err(|e| e.to_string())?;
    Ok(project.entry_scene())
}

fn open(root: &Path) -> Result<Project, String> {
    let root = Project::find(root)
        .ok_or_else(|| format!("{} is not in a Wavey project", root.display()))?;
    Project::open(&root)
        .map(|(p, _)| p)
        .map_err(|e| e.to_string())
}

/// Copies `inputs` into `to` inside the project at `root` and imports
/// them; one line per outcome.
pub fn import(
    root: &Path,
    inputs: &[PathBuf],
    to: &str,
    collision: Collision,
    keep_archives: bool,
) -> Result<Vec<String>, String> {
    let project = open(root)?;
    let options = Options {
        collision,
        extract_archives: !keep_archives,
        ..Options::new()
    };
    let plan = import::plan(&project, inputs, to, &options).map_err(|e| e.to_string())?;
    let summary = import::run(
        &project,
        &plan,
        &options,
        &mut |_| {},
        &AtomicBool::new(false),
    )
    .map_err(|e| e.to_string())?;
    let mut lines = Vec::new();
    for item in &summary.imported {
        lines.push(format!(
            "{} -> {} {} wavey://{}",
            item.path,
            item.kind.name(),
            item.status.name(),
            item.guid
        ));
        lines.extend(item.messages.iter().map(|m| format!("  {m}")));
    }
    for (source, why) in summary.skipped.iter().chain(&summary.failed) {
        lines.push(format!("{}: not imported: {why}", source.display()));
    }
    for (source, note) in &summary.notes {
        lines.push(format!("{}: {note}", source.display()));
    }
    Ok(lines)
}

/// Every asset of the project at `root`, after a reconcile.
pub fn assets(root: &Path) -> Result<Vec<String>, String> {
    let project = open(root)?;
    Ok(project
        .library()
        .records()
        .into_iter()
        .map(|(path, meta)| {
            format!(
                "{path}\t{}\t{}\t{} bytes\twavey://{}",
                meta.kind.name(),
                meta.status.name(),
                meta.source.size,
                meta.guid
            )
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_import_and_list() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("Game");
        let scene = create(&root, None, Template::Baseplate).unwrap();
        let dom = crate::read(&scene).unwrap();
        assert_eq!(
            dom.root_refs().len(),
            templates::plain_scene().root_refs().len()
        );

        let file = dir.path().join("table.bin");
        std::fs::write(&file, [1u8, 2, 3]).unwrap();
        let lines = import(&root, &[file], "data", Collision::KeepBoth, false).unwrap();
        assert!(
            lines[0].starts_with("data/table.bin -> Data ok wavey://"),
            "{lines:?}"
        );

        let listed = assets(&root.join("scenes")).unwrap();
        assert_eq!(listed.len(), 1);
        assert!(listed[0].starts_with("data/table.bin\tData\tok\t3 bytes"));
        assert!(create(&root, None, Template::Baseplate).is_err());
    }
}

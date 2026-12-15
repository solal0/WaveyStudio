//! wavey: every project template (spec §5.8) runs: its server scripts
//! start without an error in a Play session, and its client scripts
//! compile.

use wavey_dom::{Variant, WeakDom};
use wavey_project::templates::{self, Template};
use wavey_sim::{conformance, Session};

/// Every script's class and source in `dom`.
fn scripts(dom: &WeakDom) -> Vec<(String, String, String)> {
    let mut out = Vec::new();
    let mut stack = dom.root_refs().to_vec();
    while let Some(r) = stack.pop() {
        let instance = dom.get(r).unwrap();
        stack.extend(instance.children().iter().copied());
        if let Some(Variant::String(source)) = instance.properties().get("Source") {
            out.push((
                instance.class().to_string(),
                instance.name().to_string(),
                source.clone(),
            ));
        }
    }
    out
}

fn run(template: Template) -> Vec<String> {
    let dir = tempfile::tempdir().unwrap();
    let project = templates::create(
        &dir.path().join("Game"),
        "Game",
        template,
        conformance::bare_place(),
    )
    .unwrap();
    let dom = wavey_binary::deserialize(&std::fs::read(project.entry_scene()).unwrap()).unwrap();
    for (class, name, source) in scripts(&dom) {
        wavey_lua::compile_check(&source, &name)
            .unwrap_or_else(|err| panic!("{template:?} {class} {name}: {err}"));
    }
    let mut session = Session::new(dom).unwrap();
    session.set_services(wavey_lua::server::Services {
        project: Some(project.content()),
        ..Default::default()
    });
    session.start();
    let mut lines = Vec::new();
    for _ in 0..60 {
        session.step();
        for (_, output) in session.take_output() {
            lines.extend(output.lines().to_vec());
        }
    }
    lines
}

#[test]
fn every_template_starts_cleanly() {
    let expected = [
        (Template::Baseplate, None),
        (Template::Sandbox, None),
        (Template::Obby, Some("Obstacle course ready: 1 lava parts")),
        (Template::Hud, Some("UI sample ready: 10 coins")),
        (Template::SaveLoad, Some("Save/Load sample ready")),
        (
            Template::RawData,
            Some("Raw data sample: 5 platforms from levels.csv, 256 columns from heights.bin"),
        ),
    ];
    for (template, line) in expected {
        let lines = run(template);
        let errors: Vec<&String> = lines
            .iter()
            .filter(|l| l.contains("rror") || l.contains("Stack Begin") || l.contains("nil value"))
            .collect();
        assert!(errors.is_empty(), "{template:?}: {lines:#?}");
        if let Some(line) = line {
            assert!(lines.iter().any(|l| l == line), "{template:?}: {lines:#?}");
        }
    }
}

//! Draft tests: local reads, edits, rebases and parses.

use super::*;
use crate::shell::game_settings::catalog::LocalKind;

fn index_of(property: &str) -> usize {
    LOCAL_FIELDS
        .iter()
        .position(|f| f.property == property)
        .unwrap()
}

fn field(property: &str) -> &'static LocalField {
    &LOCAL_FIELDS[index_of(property)]
}

fn dom_with(class: &str, props: &[(&str, Variant)]) -> WeakDom {
    let mut dom = WeakDom::new();
    let r = dom.new_instance(class, class, None);
    for (name, value) in props {
        dom.set_property(r, name, value.clone()).unwrap();
    }
    dom
}

#[test]
fn local_read_uses_the_property_else_the_default() {
    let db = ReflectionDatabase::embedded();
    let dom = dom_with("Players", &[("RespawnTime", Variant::Float32(9.))]);
    let d = LocalDraft::read(&dom, &db);
    assert_eq!(
        d.value(index_of("RespawnTime")),
        Some(&Variant::Float32(9.))
    );
    assert_eq!(
        d.value(index_of("CharacterAutoLoads")),
        db.default_value("Players", "CharacterAutoLoads")
    );
}

#[test]
fn local_fields_of_a_missing_service_show_the_default_and_take_edits() {
    let db = ReflectionDatabase::embedded();
    let dom = dom_with("Players", &[]);
    let mut d = LocalDraft::read(&dom, &db);
    let i = index_of("HttpEnabled");
    assert_eq!(d.value(i), Some(&Variant::Bool(false)));
    d.set(i, Variant::Bool(true));
    assert!(d.is_dirty());
}

#[test]
fn local_edits_revert_and_report_writes() {
    let db = ReflectionDatabase::embedded();
    let dom = dom_with("Players", &[("RespawnTime", Variant::Float32(9.))]);
    let mut d = LocalDraft::read(&dom, &db);
    let i = index_of("RespawnTime");
    d.set(i, Variant::Float32(3.));
    assert!(d.is_edited(i) && d.is_dirty());
    let writes = d.writes();
    assert_eq!(writes.len(), 1);
    assert_eq!(writes[0].0.property, "RespawnTime");
    assert_eq!(writes[0].1, Variant::Float32(3.));
    d.set(i, Variant::Float32(9.));
    assert!(!d.is_dirty() && d.writes().is_empty());
}

#[test]
fn local_rebase_follows_the_place_and_keeps_differing_edits() {
    let db = ReflectionDatabase::embedded();
    let read = |t: f32| {
        LocalDraft::read(
            &dom_with("Players", &[("RespawnTime", Variant::Float32(t))]),
            &db,
        )
    };
    let i = index_of("RespawnTime");
    let mut d = read(9.);
    assert!(!d.rebase(read(9.)));
    d.set(i, Variant::Float32(3.));
    assert!(d.rebase(read(5.)));
    assert_eq!(d.value(i), Some(&Variant::Float32(3.)));
    assert!(d.rebase(read(3.)));
    assert!(!d.is_dirty());
}

#[test]
fn parse_float_checks_the_range() {
    let db = ReflectionDatabase::embedded();
    let f = field("RespawnTime");
    assert_eq!(parse_local(f, &db, " 2.5 "), Ok(Variant::Float32(2.5)));
    assert!(parse_local(f, &db, "-1").unwrap_err().contains("3600"));
    assert!(parse_local(f, &db, "abc").is_err());
    assert!(parse_local(f, &db, "NaN").is_err());
}

#[test]
fn parse_enum_is_case_insensitive_and_lists_names_on_error() {
    let db = ReflectionDatabase::embedded();
    let f = field("GameSettingsAvatar");
    let items = db.enum_items("GameAvatarType").unwrap();
    let (name, value) = &items[0];
    assert_eq!(
        parse_local(f, &db, &name.to_uppercase()),
        Ok(Variant::Enum(*value))
    );
    let err = parse_local(f, &db, "nope").unwrap_err();
    assert!(err.contains(name.as_str()));
}

#[test]
fn parse_bool_accepts_true_and_false() {
    let db = ReflectionDatabase::embedded();
    let f = field("HttpEnabled");
    assert_eq!(parse_local(f, &db, "True"), Ok(Variant::Bool(true)));
    assert_eq!(parse_local(f, &db, "false"), Ok(Variant::Bool(false)));
    assert!(parse_local(f, &db, "yes").is_err());
}

#[test]
fn every_local_field_resolves_in_the_reflection_database() {
    let db = ReflectionDatabase::embedded();
    for f in LOCAL_FIELDS {
        // The embedded dump predates these two newer properties.
        let newer = matches!(
            f.property,
            "LoadCharacterLayeredClothing" | "EnableDynamicHeads"
        );
        let Some(p) = db.resolve_property(f.class, f.property) else {
            assert!(newer, "{}.{} unresolved", f.class, f.property);
            continue;
        };
        match f.kind {
            LocalKind::Bool => assert_eq!(p.value_type, "bool", "{}", f.property),
            LocalKind::Float { .. } => assert!(
                p.value_type == "float" || p.value_type == "double",
                "{}: {}",
                f.property,
                p.value_type
            ),
            LocalKind::Enum(name) => {
                assert_eq!(p.value_type, name, "{}", f.property);
                assert!(
                    db.enum_items(name).is_some_and(|i| !i.is_empty()),
                    "{name} has no items"
                );
            }
        }
    }
}

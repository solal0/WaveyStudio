//! The window's edits, kept apart from the place until Save: each against
//! the place file's property as the window read it. An edit that puts a
//! value back is forgotten, so "dirty" means a real change.

use std::collections::BTreeMap;

use wavey_dom::{Ref, Variant, WeakDom};
use wavey_reflection::ReflectionDatabase;

use super::catalog::{LocalField, LocalKind, LOCAL_FIELDS};

#[cfg(test)]
mod tests;

/// One slot per [`LOCAL_FIELDS`] entry, by index.
#[derive(Debug, Clone, Default, PartialEq)]
pub(super) struct LocalDraft {
    /// The value when read: the property if the service sets it, else the
    /// reflection default (also when the place has no such service yet:
    /// Save creates it); `None` only when reflection has no default.
    original: Vec<Option<Variant>>,
    edits: BTreeMap<usize, Variant>,
}

impl LocalDraft {
    pub(super) fn read(dom: &WeakDom, db: &ReflectionDatabase) -> Self {
        let original = LOCAL_FIELDS
            .iter()
            .map(|f| {
                let set = service(dom, f.class)
                    .and_then(|r| dom.get(r))
                    .and_then(|instance| instance.properties().get(f.property));
                match set {
                    Some(v) => Some(v.clone()),
                    None => db.default_value(f.class, f.property).cloned(),
                }
            })
            .collect();
        Self {
            original,
            edits: BTreeMap::new(),
        }
    }

    /// Takes `fresh`'s originals (the place changed under the window, by
    /// undo or the Properties panel) and keeps the edits that still differ
    /// from them. Returns whether any original changed.
    pub(super) fn rebase(&mut self, fresh: LocalDraft) -> bool {
        if self.original == fresh.original {
            return false;
        }
        let edits = std::mem::take(&mut self.edits);
        self.original = fresh.original;
        for (index, value) in edits {
            self.set(index, value);
        }
        true
    }

    pub(super) fn value(&self, index: usize) -> Option<&Variant> {
        self.edits
            .get(&index)
            .or_else(|| self.original.get(index)?.as_ref())
    }

    /// Records an edit; one equal to the original is forgotten instead.
    /// Ignored for a field whose service is missing.
    pub(super) fn set(&mut self, index: usize, value: Variant) {
        let Some(Some(original)) = self.original.get(index) else {
            return;
        };
        if *original == value {
            self.edits.remove(&index);
        } else {
            self.edits.insert(index, value);
        }
    }

    pub(super) fn is_edited(&self, index: usize) -> bool {
        self.edits.contains_key(&index)
    }

    pub(super) fn is_dirty(&self) -> bool {
        !self.edits.is_empty()
    }

    /// The edited fields with their new values, in index order.
    pub(super) fn writes(&self) -> Vec<(&'static LocalField, Variant)> {
        self.edits
            .iter()
            .map(|(&i, v)| (&LOCAL_FIELDS[i], v.clone()))
            .collect()
    }
}

/// The first root instance of `class`: services sit at the root.
pub(super) fn service(dom: &WeakDom, class: &str) -> Option<Ref> {
    dom.root_refs()
        .iter()
        .copied()
        .find(|&r| dom.get(r).is_some_and(|i| i.class() == class))
}

/// `text` as `field`'s value, or why it isn't one: a float in the field's
/// range for `Float`, an item name (case-insensitive) for `Enum`.
pub(super) fn parse_local(
    field: &LocalField,
    db: &ReflectionDatabase,
    text: &str,
) -> Result<Variant, String> {
    let text = text.trim();
    match field.kind {
        LocalKind::Bool => match text.to_ascii_lowercase().as_str() {
            "true" => Ok(Variant::Bool(true)),
            "false" => Ok(Variant::Bool(false)),
            _ => Err(t!("gamesettings3-enter-bool").to_string()),
        },
        LocalKind::Float { min, max } => {
            let range = t!("gamesettings3-enter-number", min = min, max = max);
            match text.parse::<f32>() {
                Ok(v) if v.is_finite() && (min..=max).contains(&v) => Ok(Variant::Float32(v)),
                _ => Err(range),
            }
        }
        LocalKind::Enum(name) => {
            let items = db.enum_items(name).unwrap_or(&[]);
            items
                .iter()
                .find(|(item, _)| item.eq_ignore_ascii_case(text))
                .map(|(_, value)| Variant::Enum(*value))
                .ok_or_else(|| {
                    let names: Vec<&str> = items.iter().map(|(n, _)| n.as_str()).collect();
                    t!("gamesettings3-enter-one-of", names = names.join(", "))
                })
        }
    }
}

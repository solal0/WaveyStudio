//! rbx-native's Team Presence plugin is skipped. It talks to a cloud relay
//! Wavey Studio has no part of: run here it would open a broken
//! Collaborators widget.

use wavey_dom::{Variant, WeakDom};
use wavey_lua::plugin::{PluginSource, SourceBody};

/// The Team Presence plugin on the Creator Store.
pub(super) const TEAM_PRESENCE_ASSET: u64 = 96_675_894_010_955;

/// The Manage Plugins status of a skipped plugin.
pub(super) const NOTE: &str = "Needs a cloud relay Wavey Studio doesn't use";

/// Whether `source` is the Team Presence plugin, told by its code rather
/// than its file name: a Creator Store install is named after the listing
/// and a copy in Studio's folder can be renamed. Its scripts make the
/// "wavey" toolbar and keep the key in the `RbxNativePresence` folder.
pub(super) fn is_team_presence(source: &PluginSource) -> bool {
    let sources: Vec<&str> = match &source.body {
        SourceBody::Luau(text) => vec![text.as_str()],
        SourceBody::Model(dom) => script_sources(dom),
    };
    let has = |needle: &str| sources.iter().any(|text| text.contains(needle));
    // wavey: the Roblox Studio plugin's toolbar keeps upstream's name (wire value).
    has(concat!("CreateToolbar(\"rbx", "-native\")")) && has("RbxNativePresence")
}

fn script_sources(dom: &WeakDom) -> Vec<&str> {
    let mut found = Vec::new();
    let mut stack = dom.root_refs().to_vec();
    while let Some(instance) = stack.pop().and_then(|r| dom.get(r)) {
        stack.extend_from_slice(instance.children());
        if let Some(Variant::String(text)) = instance.properties().get("Source") {
            found.push(text.as_str());
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;
    use wavey_lua::plugin::Origin;

    fn luau(text: &str) -> PluginSource {
        PluginSource {
            name: "Anything".into(),
            body: SourceBody::Luau(text.into()),
            origin: Origin::Roblox {
                path: "Anything.lua".into(),
            },
        }
    }

    #[test]
    fn team_presence_is_recognised_whatever_its_file_is_called() {
        // The two marks its scripts carry, split across them as shipped.
        let main = concat!("local toolbar = plugin:CreateToolbar(\"rbx", "-native\")").to_owned();
        let secret = "local folder = \"RbxNativePresence\"".to_owned();
        let mut dom = WeakDom::new();
        let script = dom.new_instance("Script", "Renamed", None);
        let module = dom.new_instance("ModuleScript", "Secret", Some(script));
        dom.set_property(script, "Source", Variant::String(main))
            .unwrap();
        dom.set_property(module, "Source", Variant::String(secret))
            .unwrap();
        let source = PluginSource {
            name: "My copy".into(),
            body: SourceBody::Model(dom),
            origin: Origin::Roblox {
                path: "My copy.rbxm".into(),
            },
        };
        assert!(is_team_presence(&source));
    }

    #[test]
    fn other_plugins_are_not() {
        assert!(!is_team_presence(&luau(
            "local t = plugin:CreateToolbar(\"rbx-native\")"
        )));
        assert!(!is_team_presence(&luau("print('RbxNativePresence')")));
    }
}

//! The About page (`Help › About Wavey Studio`): the version, where the source
//! lives, and the credits, one section per group of `crate::credits`.

use gpui_kit::*;

use crate::credits;
use crate::updater;

use super::kit::{ghost_icon, Row, Section};
use super::SettingsWindow;

const REPOSITORY: &str = "https://github.com/solal0/WaveyStudio";
const RELEASES: &str = "https://github.com/solal0/WaveyStudio/releases";

/// "v0.2.3" for a release, with a note for a local build.
pub(super) fn version() -> String {
    updater::current()
        .map(|v| format!("v{v}"))
        .unwrap_or_else(|| {
            t!(
                "settingswindow-about-dev-build",
                version = env!("CARGO_PKG_VERSION")
            )
        })
}

/// A row's link out, opened in the browser.
fn link(id: impl Into<ElementId>, label: &'static str, url: &'static str) -> impl IntoElement {
    ghost_icon(id, "external-link", label).on_click(move |_, _, cx| cx.open_url(url))
}

impl SettingsWindow {
    pub(super) fn about_page(&self) -> Vec<Section> {
        let app = Section::new(
            crate::wavey::PRODUCT, // wavey: name
            vec![
                Row::new(
                    t!("settingswindow-about-version"),
                    link(
                        "about-releases",
                        t!("settingswindow-about-releases"),
                        RELEASES,
                    ),
                )
                .describe(version()),
                Row::new(
                    t!("settingswindow-about-source"),
                    link(
                        "about-source",
                        t!("settingswindow-about-repository"),
                        REPOSITORY,
                    ),
                )
                .describe(t!("settingswindow-about-source-describe")),
                // wavey: Wavey's own licence line beside the attribution.
                Row::new(t!("wavey-about-licence"), div())
                    .describe(t!("wavey-about-licence-describe")),
                Row::new(t!("settingswindow-about-licences"), div())
                    .describe(t!("settingswindow-about-licences-describe")),
                // wavey: said once here rather than in every prompt.
                Row::new(t!("wavey-about-roblox"), div())
                    .describe(t!("wavey-about-roblox-describe")),
            ],
        );
        let groups = credits::groups().iter().enumerate().map(|(g, group)| {
            let rows = group
                .entries
                .iter()
                .enumerate()
                .map(|(e, credit)| {
                    Row::new(
                        credit.name.as_str(),
                        link(
                            ("about-credit", g * 100 + e),
                            t!("settingswindow-about-open-page"),
                            credit.url.as_str(),
                        ),
                    )
                    .chip(credit.license.as_str())
                    .describe(format!("{} \u{b7} {}", credit.owner, credit.used_for))
                })
                .collect();
            Section::new(group.title.as_str(), rows)
        });
        std::iter::once(app).chain(groups).collect()
    }
}

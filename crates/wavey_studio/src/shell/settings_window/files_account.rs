//! The Files & recovery and Account pages: Auto-Recovery, updates, the
//! offline switch and Discord Rich Presence. Wavey signs in to no Roblox
//! account and keeps no Roblox key.

use gpui_kit::component::h_flex;
use gpui_kit::component::slider::{SliderEvent, SliderState, SliderValue};
use gpui_kit::*;

use crate::recovery::{self, INTERVAL_DEFAULT, INTERVAL_MINUTES};

use super::kit::{readout, secondary_button, ticked_slider, toggle, Row, Section};
use super::nav::tilde;
use super::{SettingsWindow, Shell};

/// The Interval row's slider, one stop per minute.
pub(super) struct RecoveryControls {
    interval: Entity<SliderState>,
}

impl RecoveryControls {
    pub(super) fn new(
        shell: &Entity<Shell>,
        _window: &mut Window,
        cx: &mut Context<SettingsWindow>,
    ) -> (Self, Subscription) {
        let (low, high) = INTERVAL_MINUTES;
        let minutes = shell.read(cx).recovery.minutes();
        let interval = cx.new(|_| {
            SliderState::new()
                .min(low as f32)
                .max(high as f32)
                .step(1.)
                .default_value(minutes as f32)
        });
        let subscription = cx.subscribe(&interval, |this, _, event: &SliderEvent, cx| {
            if let SliderEvent::Change(SliderValue::Single(value)) = event {
                let minutes = value.round() as u32;
                this.shell
                    .update(cx, |shell, cx| shell.set_recovery_minutes(minutes, cx));
            }
        });
        (RecoveryControls { interval }, subscription)
    }
}

impl SettingsWindow {
    fn updates_section(&mut self, cx: &mut Context<Self>) -> Section {
        use crate::updater::{self, Status};

        let blocked = updater::blocked();
        let automatic = match &blocked {
            None => {
                let on = updater::automatic();
                let shell = self.shell.clone();
                let weak = cx.entity().downgrade();
                Row::new(
                    t!("core-setting-automatic-updates"),
                    toggle("auto-update", on, move |_, _, cx| {
                        if let Err(error) = updater::set_automatic(!on) {
                            shell.update(cx, |shell, _| {
                                shell.output.push_warning(&t!(
                                    "settingswindow3-updates-save-failed",
                                    error = error
                                ));
                            });
                        }
                        let _ = weak.update(cx, |_, cx| cx.notify());
                    }),
                )
                .describe(t!("settingswindow3-updates-automatic-describe"))
                .changed(!on, |_, _| {
                    let _ = updater::set_automatic(true);
                })
            }
            Some(blocked) => Row::new(
                t!("core-setting-automatic-updates"),
                readout(t!("settingswindow3-off")),
            )
            .describe(blocked.reason()),
        };
        let version = super::about::version();
        let status = updater::status();
        let description: SharedString = match &status {
            Status::Idle => t!("settingswindow3-updates-idle", version = version).into(),
            Status::Checking => t!("settingswindow3-updates-checking-describe").into(),
            Status::UpToDate(v) => t!("settingswindow3-updates-latest", version = v).into(),
            Status::Installed(v) => t!("settingswindow3-updates-installed", version = v).into(),
            Status::Failed(e) => t!("settingswindow3-updates-failed", error = e).into(),
        };
        let control = if blocked.is_none() {
            let label = if status == Status::Checking {
                t!("settingswindow3-updates-checking")
            } else {
                t!("settingswindow3-updates-check-now")
            };
            secondary_button("update-check", "refresh-cw", label)
                .on_click(cx.listener(|_, _, _, cx| {
                    if updater::begin() {
                        // Its own thread, like the launch check: a download
                        // can take minutes, too long to hold a pool worker.
                        std::thread::spawn(updater::finish);
                        cx.spawn(async move |this, cx| {
                            while updater::running() {
                                cx.background_executor()
                                    .timer(std::time::Duration::from_millis(250))
                                    .await;
                            }
                            let _ = this.update(cx, |_, cx| cx.notify());
                        })
                        .detach();
                    }
                    cx.notify();
                }))
                .into_any_element()
        } else {
            div().into_any_element()
        };
        let api_on = updater::api_dump();
        let api_description: SharedString =
            match wavey_reflection::ReflectionDatabase::active_dump() {
                _ if !api_on => t!("settingswindow3-api-off").into(),
                wavey_reflection::ActiveDump::Bundled => t!("settingswindow3-api-bundled").into(),
                wavey_reflection::ActiveDump::Fetched { version, added } => t!(
                    "settingswindow3-api-fetched",
                    version = version,
                    added = added
                )
                .into(),
            };
        let shell = self.shell.clone();
        let weak = cx.entity().downgrade();
        let api = Row::new(
            t!("settingswindow3-api-newer"),
            toggle("api-dump", api_on, move |_, _, cx| {
                if let Err(error) = updater::set_api_dump(!api_on) {
                    shell.update(cx, |shell, _| {
                        shell.output.push_warning(&t!(
                            "settingswindow3-updates-save-failed",
                            error = error
                        ));
                    });
                }
                let _ = weak.update(cx, |_, cx| cx.notify());
            }),
        )
        .describe(api_description)
        .changed(!api_on, |_, _| {
            let _ = updater::set_api_dump(true);
        });
        Section::new(
            t!("settingswindow3-updates-section"),
            vec![
                automatic,
                Row::new(t!("settingswindow3-updates-check-row"), control).describe(description),
                api,
            ],
        )
    }

    pub(super) fn files_page(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<Section> {
        let (enabled, minutes) = {
            let state = &self.shell.read(cx).recovery;
            (state.enabled(), state.minutes())
        };
        // A reset elsewhere moves the setting; the slider follows it.
        let interval = self.recovery.interval.clone();
        if (interval.read(cx).value().end() - minutes as f32).abs() > 1e-4 {
            interval.update(cx, |state, cx| state.set_value(minutes as f32, window, cx));
        }
        let (low, high) = INTERVAL_MINUTES;
        let ticks: Vec<f32> = (low..=high)
            .map(|stop| (stop - low) as f32 / (high - low) as f32)
            .collect();
        let shown = recovery::folder().as_deref().map(tilde).unwrap_or_default();
        let updates = self.updates_section(cx);
        vec![
            Section::new(
                t!("settingswindow3-recovery-title"),
                vec![
                    Row::new(
                        t!("settingswindow3-recovery-title"),
                        toggle(
                            "auto-recovery",
                            enabled,
                            self.set(move |shell, cx| shell.set_auto_recovery(!enabled, cx)),
                        ),
                    )
                    .describe(t!("settingswindow3-recovery-describe"))
                    .changed(!enabled, |shell, cx| shell.set_auto_recovery(true, cx)),
                    Row::new(
                        t!("settingswindow3-recovery-interval"),
                        h_flex()
                            .gap(px(10.))
                            .items_center()
                            .child(ticked_slider(&interval, 180., &ticks, cx))
                            .child(readout(t!(
                                "settingswindow3-recovery-minutes",
                                minutes = minutes
                            ))),
                    )
                    .describe(t!("settingswindow3-recovery-interval-describe"))
                    .indent()
                    .changed(minutes != INTERVAL_DEFAULT, |shell, cx| {
                        shell.set_recovery_minutes(INTERVAL_DEFAULT, cx)
                    }),
                    Row::new(
                        t!("settingswindow3-recovery-folder"),
                        secondary_button(
                            "open-auto-saves",
                            "folder",
                            t!("settingswindow3-recovery-open"),
                        )
                        .on_click(|_, _, cx| recovery::open_folder(cx)),
                    )
                    .describe_mono(shown),
                ],
            ),
            updates,
        ]
    }

    pub(super) fn account_page(&mut self, cx: &mut Context<Self>) -> Vec<Section> {
        vec![
            Section::new(
                t!("wavey-settings-network"),
                vec![{
                    let offline = wavey_net::forced();
                    let detected = wavey_net::status() == wavey_net::Status::Detected;
                    let control = if wavey_net::env_forced() {
                        readout(t!("settingswindow3-offline-env")).into_any_element()
                    } else {
                        toggle(
                            "offline-mode",
                            offline,
                            self.set(move |shell, cx| shell.set_offline(!offline, cx)),
                        )
                        .into_any_element()
                    };
                    Row::new(t!("settingswindow3-offline"), control)
                        .describe(if detected {
                            t!("settingswindow3-offline-detected")
                        } else {
                            t!("settingswindow3-offline-describe")
                        })
                        .changed(offline, |shell, cx| shell.set_offline(false, cx))
                }],
            ),
            {
                let enabled = self.shell.read(cx).discord.is_some();
                let hide = self.shell.read(cx).discord_hide_names;
                Section::new(
                    "Discord",
                    vec![
                        Row::new(
                            "Rich Presence",
                            toggle(
                                "discord-presence",
                                enabled,
                                self.set(move |shell, cx| shell.set_discord_presence(!enabled, cx)),
                            ),
                        )
                        .describe(t!("settingswindow3-discord-describe"))
                        .changed(enabled, |shell, cx| shell.set_discord_presence(false, cx)),
                        Row::new(
                            t!("settingswindow3-discord-hide"),
                            toggle(
                                "discord-hide-names",
                                hide,
                                self.set(move |shell, cx| shell.set_discord_hide_names(!hide, cx)),
                            ),
                        )
                        .describe(t!("settingswindow3-discord-hide-describe"))
                        .indent()
                        .changed(!hide, |shell, cx| shell.set_discord_hide_names(true, cx)),
                    ],
                )
            },
        ]
    }
}

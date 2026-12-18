//! The Files & recovery and Account pages: Auto-Recovery, updates, the
//! offline switch, the owner's Roblox account (an Open Cloud key, D-27)
//! and Discord Rich Presence.

use gpui_kit::component::h_flex;
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::component::input::Input;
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
                }, {
                    let on = wavey_net::roblox_content();
                    Row::new(
                        t!("wavey-roblox-content-setting"),
                        toggle(
                            "roblox-content",
                            on,
                            self.set(move |shell, cx| shell.set_roblox_content(!on, cx)),
                        ),
                    )
                    .describe(t!("wavey-roblox-content-describe"))
                }, {
                    use crate::roblox_consent::Download;
                    let on = wavey_net::roblox_content();
                    let state = crate::roblox_consent::download_state();
                    let ready = on && state != Download::Running;
                    let button = secondary_button(
                        "roblox-defaults",
                        "download",
                        t!("wavey-roblox-defaults-download"),
                    )
                    .when(ready, |b| {
                        b.on_click(self.set(|shell, cx| shell.download_roblox_defaults(cx)))
                    })
                    .when(!ready, |b| b.opacity(0.4).cursor_default());
                    let describe = match state {
                        _ if !on => t!("wavey-roblox-downloads-off").to_owned(),
                        Download::Idle => t!("wavey-roblox-defaults-describe").to_owned(),
                        Download::Running => t!("wavey-roblox-defaults-running").to_owned(),
                        Download::Done { kept, failed } => {
                            t!("wavey-roblox-defaults-done", kept = kept, failed = failed)
                        }
                    };
                    Row::new(t!("wavey-roblox-defaults-setting"), button).describe(describe)
                }, {
                    let on = wavey_net::dev_tools();
                    Row::new(
                        t!("wavey-dev-tools-setting"),
                        toggle("dev-tools", on, self.set(move |shell, cx| shell.set_dev_tools(!on, cx))),
                    )
                    .describe(t!("wavey-dev-tools-describe"))
                }],
            ),
            self.roblox_account_section(cx),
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

    /// The owner's Roblox account: a key field and Connect, or who it is
    /// and Disconnect.
    fn roblox_account_section(&mut self, cx: &mut Context<Self>) -> Section {
        use crate::shell::roblox_account::AccountStatus;
        let status = self.shell.read(cx).roblox_account.clone();
        let row = if wavey_web::account::connected() && status != AccountStatus::Checking {
            let who = match &status {
                AccountStatus::Checked(info) => match info.user_id {
                    Some(id) => t!("wavey-account-connected-as", user = id, key = info.name.clone()),
                    None => t!("wavey-account-connected-key", key = info.name.clone()),
                },
                _ => t!("wavey-account-connected").to_owned(),
            };
            let warn = matches!(&status, AccountStatus::Checked(info) if !info.can_download);
            Row::new(
                t!("wavey-account-roblox"),
                secondary_button("roblox-disconnect", "log-out", t!("wavey-account-disconnect"))
                    .on_click(self.set(|shell, cx| shell.disconnect_roblox(cx))),
            )
            .describe(if warn {
                format!("{who}\n{}", t!("wavey-account-no-scope"))
            } else {
                who
            })
        } else {
            let field = self.roblox_key.clone();
            let connect_field = field.clone();
            let shell = self.shell.clone();
            let control = h_flex()
                .gap(px(8.))
                .items_center()
                .child(
                    h_flex()
                        .w(px(220.))
                        .h(px(30.))
                        .px(px(10.))
                        .items_center()
                        .border_1()
                        .border_color(crate::tokens::border2())
                        .rounded(px(6.))
                        .bg(crate::tokens::dock())
                        .child(Input::new(&field).appearance(false)),
                )
                .child(
                    secondary_button("roblox-connect", "log-in", t!("wavey-account-connect"))
                        .on_click(move |_, window, cx| {
                            let key = connect_field.read(cx).value().to_string();
                            connect_field.update(cx, |state, cx| state.set_value("", window, cx));
                            shell.update(cx, |shell, cx| shell.connect_roblox(key, cx));
                        }),
                );
            let describe = match status {
                AccountStatus::Checking => t!("wavey-account-checking").to_owned(),
                AccountStatus::Failed(err) => t!("wavey-account-failed", error = err),
                _ => t!("wavey-account-describe").to_owned(),
            };
            // wavey: the key is only ever used to download from Roblox.
            if !wavey_net::roblox_content() {
                return Section::new(
                    t!("wavey-account-section"),
                    vec![Row::new(
                        t!("wavey-account-roblox"),
                        div().opacity(0.4).child(control),
                    )
                    .describe(t!("wavey-roblox-downloads-off"))],
                );
            }
            Row::new(t!("wavey-account-roblox"), control).describe(describe)
        };
        Section::new(t!("wavey-account-section"), vec![row])
    }
}

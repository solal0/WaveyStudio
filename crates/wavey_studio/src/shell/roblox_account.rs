//! wavey: Settings › Account's Roblox account (D-27): the owner's own Open
//! Cloud key, checked with Roblox, kept in Windows Credential Manager, and
//! used only for an asset the anonymous route refuses (`wavey_web::account`).

use gpui_kit::*;

use super::Shell;

/// What Settings › Account shows about the account.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) enum AccountStatus {
    #[default]
    Unknown,
    Checking,
    Checked(wavey_web::account::KeyInfo),
    Failed(String),
}

/// The saved key, made current for every download. At startup, once.
pub(crate) fn load_saved_key() {
    #[cfg(windows)]
    wavey_web::account::set_api_key(wavey_web::account::keyring::load());
}

impl Shell {
    /// Checks `key` with Roblox; a key Roblox knows is saved and used.
    pub(crate) fn connect_roblox(&mut self, key: String, cx: &mut Context<Self>) {
        let key = key.trim().to_owned();
        if key.is_empty() {
            return;
        }
        self.roblox_account = AccountStatus::Checking;
        cx.notify();
        cx.spawn(async move |this, cx| {
            let checked = cx
                .background_spawn(async move {
                    let info = wavey_web::Client::new()
                        .introspect(&key)
                        .map_err(|err| err.to_string())?;
                    #[cfg(windows)]
                    wavey_web::account::keyring::save(&key).map_err(|err| err.to_string())?;
                    wavey_web::account::set_api_key(Some(key));
                    Ok::<_, String>(info)
                })
                .await;
            let _ = this.update(cx, |shell, cx| {
                shell.roblox_account = match checked {
                    Ok(info) => AccountStatus::Checked(info),
                    Err(err) => AccountStatus::Failed(err),
                };
                cx.notify();
            });
        })
        .detach();
    }

    pub(crate) fn disconnect_roblox(&mut self, cx: &mut Context<Self>) {
        #[cfg(windows)]
        wavey_web::account::keyring::forget();
        wavey_web::account::set_api_key(None);
        self.roblox_account = AccountStatus::Unknown;
        cx.notify();
    }
}

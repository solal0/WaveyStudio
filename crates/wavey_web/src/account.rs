//! The owner's own Roblox account, as an Open Cloud API key they made for
//! it (D-27, which narrows D-25): used for one thing, downloading an asset
//! the anonymous route refuses, through Open Cloud's asset delivery. With
//! no key, nothing changes: every request stays anonymous. The key is kept
//! in Windows Credential Manager, never in a file, a project or a log.

use std::sync::RwLock;

use crate::client::Client;
use crate::error::WebError;

static KEY: RwLock<Option<String>> = RwLock::new(None);

/// Every [`Client`] made after this uses `key` (or none).
pub fn set_api_key(key: Option<String>) {
    *KEY.write().unwrap_or_else(|e| e.into_inner()) = key.filter(|k| !k.trim().is_empty());
}

/// Whether an account is connected.
pub fn connected() -> bool {
    api_key().is_some()
}

pub(crate) fn api_key() -> Option<String> {
    KEY.read().unwrap_or_else(|e| e.into_inner()).clone()
}

/// What Roblox says about a key.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KeyInfo {
    pub name: String,
    pub user_id: Option<u64>,
    /// Holds `legacy-asset:manage`, the scope asset delivery needs.
    pub can_download: bool,
}

#[derive(serde::Deserialize)]
struct Introspect {
    #[serde(default)]
    name: String,
    #[serde(default, rename = "authorizedUserId")]
    user_id: Option<serde_json::Value>,
    #[serde(default)]
    scopes: Vec<Scope>,
}

#[derive(serde::Deserialize)]
struct Scope {
    #[serde(default)]
    name: String,
    #[serde(default)]
    operations: Vec<String>,
}

impl Client {
    /// Asks Roblox about `key` (`POST /api-keys/v1/introspect`).
    pub fn introspect(&self, key: &str) -> Result<KeyInfo, WebError> {
        let url = self.apis_url("/api-keys/v1/introspect");
        let response = self.post_json(&url, &serde_json::json!({ "apiKey": key }))?;
        if !(200..300).contains(&response.status) {
            return Err(crate::error::error_for_status(&url, response.status, &response.headers));
        }
        let info: Introspect = serde_json::from_slice(&response.body)
            .map_err(|e| WebError::UnexpectedShape(e.to_string()))?;
        let user_id = info.user_id.and_then(|v| match v {
            serde_json::Value::Number(n) => n.as_u64(),
            serde_json::Value::String(s) => s.parse().ok(),
            _ => None,
        });
        let can_download = info.scopes.iter().any(|scope| {
            scope.name == "legacy-asset"
                && (scope.operations.is_empty() || scope.operations.iter().any(|op| op == "manage"))
        });
        Ok(KeyInfo { name: info.name, user_id, can_download })
    }
}

/// The key in Windows Credential Manager.
#[cfg(windows)]
pub mod keyring {
    use windows_sys::Win32::Foundation::FILETIME;
    use windows_sys::Win32::Security::Credentials::{
        CredDeleteW, CredFree, CredReadW, CredWriteW, CREDENTIALW, CRED_PERSIST_LOCAL_MACHINE,
        CRED_TYPE_GENERIC,
    };

    fn target() -> Vec<u16> {
        "Wavey/Roblox Open Cloud key\0".encode_utf16().collect()
    }

    pub fn load() -> Option<String> {
        let target = target();
        let mut cred: *mut CREDENTIALW = std::ptr::null_mut();
        // SAFETY: `target` is NUL-terminated; `cred` is freed below.
        unsafe {
            if CredReadW(target.as_ptr(), CRED_TYPE_GENERIC, 0, &mut cred) == 0 {
                return None;
            }
            let blob = std::slice::from_raw_parts(
                (*cred).CredentialBlob,
                (*cred).CredentialBlobSize as usize,
            );
            let key = String::from_utf8(blob.to_vec()).ok();
            CredFree(cred as *const _);
            key
        }
    }

    pub fn save(key: &str) -> std::io::Result<()> {
        let mut target = target();
        let mut blob = key.as_bytes().to_vec();
        let cred = CREDENTIALW {
            Flags: 0,
            Type: CRED_TYPE_GENERIC,
            TargetName: target.as_mut_ptr(),
            Comment: std::ptr::null_mut(),
            LastWritten: FILETIME { dwLowDateTime: 0, dwHighDateTime: 0 },
            CredentialBlobSize: blob.len() as u32,
            CredentialBlob: blob.as_mut_ptr(),
            Persist: CRED_PERSIST_LOCAL_MACHINE,
            AttributeCount: 0,
            Attributes: std::ptr::null_mut(),
            TargetAlias: std::ptr::null_mut(),
            UserName: std::ptr::null_mut(),
        };
        // SAFETY: every pointer in `cred` outlives the call.
        if unsafe { CredWriteW(&cred, 0) } == 0 {
            return Err(std::io::Error::last_os_error());
        }
        Ok(())
    }

    pub fn forget() {
        let target = target();
        // SAFETY: `target` is NUL-terminated. A missing entry is fine.
        unsafe { CredDeleteW(target.as_ptr(), CRED_TYPE_GENERIC, 0) };
    }
}

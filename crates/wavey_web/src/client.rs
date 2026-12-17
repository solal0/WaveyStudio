//! HTTP plumbing shared by every endpoint module. Every request is
//! anonymous, but asset delivery's keyed retry (see `crate::account`).

use std::time::Duration;

use crate::error::WebError;
use crate::retry;

/// Blocking client for Roblox's public web routes. Cheap to clone: the
/// underlying `ureq::Agent` pools connections behind an `Arc`.
#[derive(Clone)]
pub struct Client {
    agent: ureq::Agent,
    /// Asset delivery's root (the URL an asset id is appended to), for a
    /// local mock in tests.
    pub(crate) asset_root: Option<String>,
    apis_root: String,
    /// A key for this client only (tests); else the connected account's.
    pub(crate) api_key: Option<String>,
}

/// A response reduced to what every endpoint needs to make its own
/// success/error decision: ureq's "4xx/5xx is an error" is off so callers
/// can tell a 404 (give up) from a 429 (wait).
pub(crate) struct RawResponse {
    pub status: u16,
    pub headers: ureq::http::HeaderMap,
    pub body: Vec<u8>,
}

type GetBuilder = ureq::RequestBuilder<ureq::typestate::WithoutBody>;

impl Default for Client {
    fn default() -> Self {
        Client::new()
    }
}

impl Client {
    pub fn new() -> Self {
        let config = wavey_net::config()
            .http_status_as_error(false)
            .timeout_global(Some(Duration::from_secs(30)))
            .build();
        Client {
            agent: config.into(),
            asset_root: None,
            apis_root: "https://apis.roblox.com".to_string(),
            api_key: None,
        }
    }

    /// Sends asset downloads to `root` (the URL an `?id=` is appended to)
    /// instead of Roblox's asset delivery: a local stand-in for tests.
    pub fn with_asset_root(mut self, root: impl Into<String>) -> Self {
        self.asset_root = Some(root.into());
        self
    }

    /// Points the `apis.roblox.com` calls at another server (a local mock).
    pub fn with_apis_root(mut self, root: impl Into<String>) -> Self {
        self.apis_root = root.into();
        self
    }

    pub(crate) fn apis_url(&self, path: &str) -> String {
        format!("{}{}", self.apis_root, path)
    }

    pub(crate) fn get_raw(
        &self,
        url: &str,
        follow_redirects: bool,
    ) -> Result<RawResponse, WebError> {
        self.get_with(url, follow_redirects, |req| req)
    }

    /// Like [`get_raw`](Self::get_raw), but lets the caller add query
    /// parameters through ureq's own builder so values (e.g. an opaque
    /// pagination cursor) are percent-encoded correctly.
    ///
    /// A GET is safe to repeat, so a rate limit or a dropped connection is
    /// retried here rather than surfaced, see [`retry`]. `configure` is
    /// therefore `Fn`: it builds a fresh request per attempt.
    pub(crate) fn get_with(
        &self,
        url: &str,
        follow_redirects: bool,
        configure: impl Fn(GetBuilder) -> GetBuilder,
    ) -> Result<RawResponse, WebError> {
        // The query string is dropped: the retry line it may end up in goes
        // to stderr.
        let what = url.split('?').next().unwrap_or(url);
        retry::idempotent(what, || {
            let mut req = configure(self.agent.get(url));
            if !follow_redirects {
                req = req.config().max_redirects(0).build();
            }
            run(req.call())
        })
    }

    pub(crate) fn post_json<T: serde::Serialize>(
        &self,
        url: &str,
        body: &T,
    ) -> Result<RawResponse, WebError> {
        run(self.agent.post(url).send_json(body))
    }
}

fn run(
    result: Result<ureq::http::Response<ureq::Body>, ureq::Error>,
) -> Result<RawResponse, WebError> {
    let mut response = result?;
    let status = response.status().as_u16();
    let headers = response.headers().clone();
    let body = response
        .body_mut()
        .read_to_vec()
        .map_err(|err| WebError::Transport(err.to_string()))?;
    Ok(RawResponse {
        status,
        headers,
        body,
    })
}

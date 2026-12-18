//! Offline mode for the whole app: one place that knows whether Roblox and
//! the web can be reached, and one gate every HTTP request goes through.
//!
//! The app is offline when the user says so (Settings › Account › Offline
//! mode, or `RBX_NATIVE_OFFLINE=1`) or when it can't reach Roblox (a probe
//! at startup, again whenever a request fails to connect, and on a timer).
//! Offline, every agent made with [`agent`] or [`config`] refuses requests
//! to the outside straight away with [`OFFLINE`] in the error, instead of
//! waiting on a dead network; requests to this machine (the Play probe's
//! channel, Argon, a local relay) always go through. Features check
//! [`status`] to grey themselves out with [`Status::reason`].
//!
//! wavey: Wavey adds a product [`Profile`] (Wavey spec §4.2, §4.3). In the
//! default `Wavey` profile the gate refuses every request that leaves this
//! machine, and the Roblox probe never runs. `Compat` keeps upstream's
//! behaviour for conformance tooling and must be asked for in code.

use std::io;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicU8, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use ureq::http::{Request, Response};
use ureq::middleware::MiddlewareNext;
use ureq::typestate::AgentScope;
use ureq::{Agent, Body, SendBody};

/// The marker in every error a request refused offline carries, so callers
/// can tell "offline" from a real failure.
pub const OFFLINE: &str = "offline";

/// Where the probe knocks: Roblox's API front door. Any HTTP answer at all
/// means it can be reached.
const PROBE_URL: &str = "https://apis.roblox.com/";
const PROBE_TIMEOUT: Duration = Duration::from_secs(5);
/// How often the probe runs while online, and while offline (to notice the
/// network coming back).
const ONLINE_EVERY: Duration = Duration::from_secs(120);
const OFFLINE_EVERY: Duration = Duration::from_secs(15);
/// A failed connection re-probes at most this often.
const MIN_REPROBE: Duration = Duration::from_secs(5);

/// Where the app stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    Online,
    /// Roblox can't be reached (no network, or Roblox is down).
    Detected,
    /// The user turned offline mode on.
    Forced,
}

impl Status {
    pub fn offline(self) -> bool {
        self != Status::Online
    }

    /// Why a feature that needs Roblox is unavailable, for its tooltip or
    /// message; empty online.
    pub fn reason(self) -> &'static str {
        match self {
            Status::Online => "",
            Status::Detected => "Offline: Roblox can\u{2019}t be reached",
            Status::Forced => "Offline mode is on (Settings \u{203a} Account)",
        }
    }
}

static FORCED: AtomicBool = AtomicBool::new(false);
static DETECTED: AtomicBool = AtomicBool::new(false);
/// Milliseconds since the epoch of the last probe start, 0 for never.
static LAST_PROBE: AtomicU64 = AtomicU64::new(0);
/// 0 idle, 1 a probe is running.
static PROBING: AtomicU8 = AtomicU8::new(0);
static WATCHING: Mutex<bool> = Mutex::new(false);

// wavey: product profile.
/// Which product the process is: Wavey (the default) or upstream-compatible.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Profile {
    /// No request leaves this machine, and nothing probes Roblox.
    Wavey,
    /// Upstream's behaviour: the gate refuses only while offline.
    Compat,
}

static COMPAT: AtomicBool = AtomicBool::new(false);

pub fn profile() -> Profile {
    if COMPAT.load(Ordering::Relaxed) {
        Profile::Compat
    } else {
        Profile::Wavey
    }
}

/// For conformance tooling only. Wavey's own binaries never call it.
pub fn set_profile(profile: Profile) {
    COMPAT.store(profile == Profile::Compat, Ordering::Relaxed);
}

/// The marker in a policy refusal, after [`OFFLINE`], so callers that
/// degrade gracefully when offline also do when blocked.
const BLOCKED: &str = "blocked by Wavey's network policy";

/// Where the app stands now. Cheap: two atomic loads.
pub fn status() -> Status {
    if FORCED.load(Ordering::Relaxed) || env_forced() {
        Status::Forced
    } else if DETECTED.load(Ordering::Relaxed) {
        Status::Detected
    } else {
        Status::Online
    }
}

pub fn is_offline() -> bool {
    status().offline()
}

/// Whether `RBX_NATIVE_OFFLINE` holds the app offline, whatever the
/// setting says.
pub fn env_forced() -> bool {
    std::env::var("RBX_NATIVE_OFFLINE").is_ok_and(|v| !v.is_empty() && v != "0")
}

/// Turns offline mode on or off (the Settings toggle). Turning it off
/// checks the network again at once, off the caller's thread.
pub fn set_forced(on: bool) {
    let was = FORCED.swap(on, Ordering::Relaxed);
    if was && !on {
        reprobe(true);
    }
}

pub fn forced() -> bool {
    FORCED.load(Ordering::Relaxed)
}

/// Whether the network answered when last asked; for tests and the probe.
pub fn set_detected(offline: bool) {
    DETECTED.store(offline, Ordering::Relaxed);
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64)
}

/// Knocks on Roblox once and records the answer; blocking (up to the probe
/// timeout), so never on a UI thread. Skipped while offline mode is on.
pub fn probe() -> Status {
    // wavey: no probe in the Wavey profile (spec §4.3 item 2).
    if profile() == Profile::Wavey || FORCED.load(Ordering::Relaxed) || env_forced() {
        return status();
    }
    LAST_PROBE.store(now_ms(), Ordering::Relaxed);
    let agent: Agent = Agent::config_builder()
        .timeout_global(Some(PROBE_TIMEOUT))
        .http_status_as_error(false)
        .build()
        .into();
    let reached = agent.head(PROBE_URL).call().is_ok();
    set_detected(!reached);
    status()
}

/// A probe on a thread of its own, unless one is running or (unless
/// `now`) one ran a moment ago.
fn reprobe(now: bool) {
    let last = LAST_PROBE.load(Ordering::Relaxed);
    if !now && last != 0 && now_ms().saturating_sub(last) < MIN_REPROBE.as_millis() as u64 {
        return;
    }
    if PROBING
        .compare_exchange(0, 1, Ordering::AcqRel, Ordering::Relaxed)
        .is_err()
    {
        return;
    }
    let _ = std::thread::Builder::new()
        .name("wavey_net probe".into())
        .spawn(|| {
            probe();
            PROBING.store(0, Ordering::Release);
        });
}

/// Starts the app's watch over the network (once): a probe now, then on a
/// timer, faster while offline.
pub fn watch() {
    // wavey: nothing to watch without a probe.
    if profile() == Profile::Wavey {
        return;
    }
    let Ok(mut started) = WATCHING.lock() else {
        return;
    };
    if *started {
        return;
    }
    *started = true;
    let _ = std::thread::Builder::new()
        .name("wavey_net watch".into())
        .spawn(|| {
            let mut last = None::<Instant>;
            loop {
                let every = if status() == Status::Detected {
                    OFFLINE_EVERY
                } else {
                    ONLINE_EVERY
                };
                if last.is_none_or(|t| t.elapsed() >= every) {
                    probe();
                    last = Some(Instant::now());
                }
                std::thread::sleep(Duration::from_secs(1));
            }
        });
}

/// Whether `host` is this machine, which offline mode never cuts off.
fn is_local(host: &str) -> bool {
    let host = host.trim_start_matches('[').trim_end_matches(']');
    host == "localhost"
        || host.ends_with(".localhost")
        || host
            .parse::<std::net::IpAddr>()
            .is_ok_and(|ip| ip.is_loopback() || ip.is_unspecified())
}

// wavey: content Wavey keeps (owner decision A-7, 2026-12-10).
/// The hosts the Wavey profile may reach: where Roblox's built-in content
/// (Studio content packages, the version that names them), public assets
/// (meshes, textures, animations, sounds, material packs) and their
/// thumbnails are downloaded from. What comes back is kept in Wavey's data
/// folder (`wavey_assets::cache_root`), so it is fetched once and works
/// offline after. Every other Roblox service stays
/// refused.
const CONTENT_HOSTS: [&str; 4] = [
    "setup.rbxcdn.com",
    "clientsettings.roblox.com",
    "assetdelivery.roblox.com",
    "thumbnails.roblox.com",
];

// wavey: the user's say on downloading Roblox's content, asked on first
// launch (Settings › Account changes it). Off until they say yes.
static ROBLOX_CONTENT: AtomicBool = AtomicBool::new(false);

/// Lets the Wavey profile download Roblox's content (or stops it): the
/// user's own choice, so nothing of Roblox's is fetched before they agree.
pub fn set_roblox_content(on: bool) {
    ROBLOX_CONTENT.store(on, Ordering::Relaxed);
}

/// Whether the user agreed to download Roblox's content.
pub fn roblox_content() -> bool {
    ROBLOX_CONTENT.load(Ordering::Relaxed)
}

// wavey: Settings › Account › Online developer tools. Off by default.
static DEV_TOOLS: AtomicBool = AtomicBool::new(false);

/// What the script tools download from (Wally packages, luau-lsp's API
/// definitions): GitHub and the Wally registry, nothing of Roblox's.
const DEV_HOSTS: [&str; 6] = [
    "api.github.com",
    "github.com",
    "codeload.github.com",
    "raw.githubusercontent.com",
    "objects.githubusercontent.com",
    "api.wally.run",
];

/// Lets the Wavey profile reach [`DEV_HOSTS`] (or stops it).
pub fn set_dev_tools(on: bool) {
    DEV_TOOLS.store(on, Ordering::Relaxed);
}

pub fn dev_tools() -> bool {
    DEV_TOOLS.load(Ordering::Relaxed)
}

const DEV_TOOLS_OFF: &str = "online developer tools are off (Settings › Account)";

// wavey: Settings › Account › Check for updates. On by default.
static UPDATES: AtomicBool = AtomicBool::new(true);

pub fn set_updates(on: bool) {
    UPDATES.store(on, Ordering::Relaxed);
}

pub fn updates() -> bool {
    UPDATES.load(Ordering::Relaxed)
}

/// The updater's requests: Wavey's own GitHub releases and the storage
/// their files redirect to.
fn is_update_request(host: &str, path: &str) -> bool {
    const REPO: &str = "/solal0/WaveyStudio/";
    match host.to_ascii_lowercase().as_str() {
        "api.github.com" => path.starts_with("/repos/solal0/WaveyStudio/releases"),
        "github.com" => path.starts_with(REPO),
        "objects.githubusercontent.com" | "release-assets.githubusercontent.com" => true,
        _ => false,
    }
}

/// The message a Roblox download refused for want of consent carries.
const NO_CONSENT: &str = "Roblox downloads are off (Settings › Account)";

/// Open Cloud's asset delivery and its key check: all an owner's own key
/// (`wavey_web::account`) is ever sent to.
fn is_account_path(host: &str, path: &str) -> bool {
    host.eq_ignore_ascii_case("apis.roblox.com")
        && (path.starts_with("/asset-delivery-api/") || path == "/api-keys/v1/introspect")
}

/// Why the Wavey profile refuses `host` (and `path` on it), if it does.
fn wavey_refusal(host: &str, path: &str) -> Option<&'static str> {
    if updates() && is_update_request(host, path) {
        return None;
    }
    if DEV_HOSTS.contains(&host.to_ascii_lowercase().as_str()) {
        return (!dev_tools()).then_some(DEV_TOOLS_OFF);
    }
    if !(is_content_host(host) || is_account_path(host, path)) {
        Some(BLOCKED)
    } else if !roblox_content() {
        Some(NO_CONSENT)
    } else {
        None
    }
}

/// Whether the Wavey profile lets a request to `host` through (see
/// [`CONTENT_HOSTS`]); asset delivery redirects to `*.rbxcdn.com`.
pub fn is_content_host(host: &str) -> bool {
    let host = host.to_ascii_lowercase();
    CONTENT_HOSTS.contains(&host.as_str()) || host.ends_with(".rbxcdn.com")
}

/// Whether a connection to `host` is refused right now: the check for
/// clients that don't go through ureq (the relay's WebSocket).
pub fn blocks(host: &str) -> bool {
    // wavey: the profile refuses outside hosts too, content hosts aside.
    !is_local(host)
        && (is_offline() || (profile() == Profile::Wavey && wavey_refusal(host, "").is_some()))
}

// wavey: a policy refusal, shaped as an offline one.
fn blocked_error(host: &str, why: &str) -> ureq::Error {
    ureq::Error::Io(io::Error::new(
        io::ErrorKind::NotConnected,
        format!("{OFFLINE}: {why} ({host})"),
    ))
}

/// The error a request refused offline fails with.
pub fn offline_error() -> ureq::Error {
    ureq::Error::Io(io::Error::new(
        io::ErrorKind::NotConnected,
        format!("{OFFLINE}: {}", status().reason()),
    ))
}

/// Whether `error` is a request [`gate`] refused, or a failure to connect
/// at all (what offline looks like from the inside).
pub fn is_offline_error(error: &ureq::Error) -> bool {
    match error {
        ureq::Error::Io(e) => {
            e.kind() == io::ErrorKind::NotConnected && e.to_string().starts_with(OFFLINE)
        }
        _ => false,
    }
}

/// Whether `message` (an error turned to text somewhere up the stack) came
/// from a request refused offline.
pub fn is_offline_message(message: &str) -> bool {
    message.contains(&format!("{OFFLINE}: "))
}

fn connection_failed(error: &ureq::Error) -> bool {
    matches!(
        error,
        ureq::Error::HostNotFound | ureq::Error::ConnectionFailed | ureq::Error::Io(_)
    ) || matches!(error, ureq::Error::Timeout(t) if matches!(t, ureq::Timeout::Connect | ureq::Timeout::Resolve))
}

/// The middleware: refuses outside requests while offline, and re-probes
/// when one fails to connect.
pub fn gate(
    request: Request<SendBody>,
    next: MiddlewareNext,
) -> Result<Response<Body>, ureq::Error> {
    let host = request.uri().host().unwrap_or_default();
    let local = is_local(host);
    // wavey: deny by default, whatever offline mode says: only Roblox's
    // content, and only once the user agreed.
    if !local && profile() == Profile::Wavey {
        if let Some(why) = wavey_refusal(host, request.uri().path()) {
            return Err(blocked_error(host, why));
        }
    }
    if !local && is_offline() {
        return Err(offline_error());
    }
    let result = next.handle(request);
    if !local {
        match &result {
            Err(error) if connection_failed(error) => reprobe(false),
            Ok(_) if DETECTED.load(Ordering::Relaxed) => set_detected(false),
            _ => {}
        }
    }
    result
}

/// What every request names itself as: the app and its release version,
/// which this crate shares with the editor through the workspace version.
pub const USER_AGENT: &str = concat!("wavey/", env!("CARGO_PKG_VERSION"));

/// An agent config with the gate and [`USER_AGENT`] in: what every app agent
/// is built from.
pub fn config() -> ureq::config::ConfigBuilder<AgentScope> {
    Agent::config_builder()
        .middleware(gate)
        .user_agent(USER_AGENT)
}

/// A default agent with the gate in, for one-off requests.
pub fn agent() -> Agent {
    config().build().into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_updater_reaches_wavey_s_releases_and_nothing_else() {
        assert_eq!(
            wavey_refusal("api.github.com", "/repos/solal0/WaveyStudio/releases/latest"),
            None
        );
        assert_eq!(
            wavey_refusal("github.com", "/solal0/WaveyStudio/releases/download/v1/x.zip"),
            None
        );
        assert!(wavey_refusal("api.github.com", "/repos/someone/else/releases").is_some());
    }

    // wavey: profile tests. They read the default profile and never change it.
    #[test]
    fn wavey_is_the_default_profile() {
        assert_eq!(profile(), Profile::Wavey);
    }

    #[test]
    fn wavey_refuses_outside_hosts_at_once() {
        let started = Instant::now();
        let err = agent()
            .get("https://apis.roblox.com/")
            .call()
            .expect_err("refused");
        assert!(started.elapsed() < Duration::from_millis(500));
        assert!(is_offline_error(&err), "{err}");
        assert!(err.to_string().contains(BLOCKED), "{err}");
        assert!(err.to_string().contains("apis.roblox.com"), "{err}");
        assert!(blocks("example.com"));
        assert!(blocks("10.0.0.2"));
        for host in [
            "apis.roblox.com",
            "auth.roblox.com",
            "users.roblox.com",
            "rbxcdn.com.evil.net",
            "evilrbxcdn.com",
        ] {
            assert!(blocks(host), "{host}");
        }
        assert!(!blocks("127.0.0.1"));
        assert!(!blocks("localhost"));
    }

    // The only test that changes the consent switch.
    #[test]
    fn roblox_content_waits_for_the_users_yes() {
        let content = [
            "setup.rbxcdn.com",
            "assetdelivery.roblox.com",
            "fts.rbxcdn.com",
            "Thumbnails.Roblox.com",
        ];
        assert!(!roblox_content());
        for host in content {
            assert!(blocks(host), "{host}");
            assert_eq!(wavey_refusal(host, "/"), Some(NO_CONSENT));
        }
        let err = agent()
            .get("https://setup.rbxcdn.com/x")
            .call()
            .expect_err("refused");
        assert!(
            is_offline_error(&err) && err.to_string().contains(NO_CONSENT),
            "{err}"
        );

        set_roblox_content(true);
        for host in content {
            assert!(!blocks(host) || is_offline(), "{host}");
        }
        // The owner's key reaches asset delivery and its check, nothing else.
        assert_eq!(
            wavey_refusal("apis.roblox.com", "/asset-delivery-api/v1/assetId/1"),
            None
        );
        assert_eq!(
            wavey_refusal("apis.roblox.com", "/api-keys/v1/introspect"),
            None
        );
        assert_eq!(
            wavey_refusal("apis.roblox.com", "/toolbox-service/v1/marketplace"),
            Some(BLOCKED)
        );
        assert!(blocks("users.roblox.com"));
        set_roblox_content(false);
    }

    #[test]
    fn wavey_lets_this_machine_through() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let server = std::thread::spawn(move || {
            use std::io::{Read, Write};
            let (mut stream, _) = listener.accept().unwrap();
            let mut buf = [0u8; 1024];
            let _ = stream.read(&mut buf);
            stream
                .write_all(b"HTTP/1.1 200 OK\r\ncontent-length: 2\r\nconnection: close\r\n\r\nok")
                .unwrap();
        });
        let body = agent()
            .get(&format!("http://127.0.0.1:{port}/"))
            .call()
            .expect("local request goes through")
            .body_mut()
            .read_to_string()
            .unwrap();
        assert_eq!(body, "ok");
        server.join().unwrap();
    }

    #[test]
    fn wavey_never_probes() {
        let before = LAST_PROBE.load(Ordering::Relaxed);
        probe();
        assert_eq!(LAST_PROBE.load(Ordering::Relaxed), before);
    }

    #[test]
    fn this_machine_is_never_offline() {
        assert!(is_local("127.0.0.1"));
        assert!(is_local("localhost"));
        assert!(is_local("[::1]"));
        assert!(!is_local("apis.roblox.com"));
        assert!(!is_local("10.0.0.2"));
    }

    #[test]
    fn offline_refuses_at_once_and_says_why() {
        FORCED.store(true, Ordering::Relaxed);
        let started = Instant::now();
        let err = agent()
            .get("https://apis.roblox.com/")
            .call()
            .expect_err("refused");
        assert!(started.elapsed() < Duration::from_millis(500));
        assert!(is_offline_error(&err), "{err}");
        assert!(is_offline_message(&err.to_string()), "{err}");
        assert_eq!(status(), Status::Forced);
        assert!(status().reason().contains("Settings"));
        FORCED.store(false, Ordering::Relaxed);
    }
}

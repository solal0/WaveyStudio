//! wavey: the network audit (Wavey spec §4.3 item 3, §26.4). Every outside
//! connection must go through `wavey_net`'s gate, so this fails when source in
//! any workspace crate opens one some other way: a bare `ureq` agent or
//! request, a WebSocket, a TCP connect, a UDP socket or another HTTP client.
//! A loopback listener (a test server, a local channel) is not a connection
//! to the outside and is not counted.
//!
//! A new site either goes through `wavey_net::config()`/`agent()` (or checks
//! `wavey_net::blocks(host)` first) or is added below with its reason.

use std::path::{Path, PathBuf};

/// What opens a connection without the gate.
const PATTERNS: &[&str] = &[
    "Agent::config_builder",
    "Agent::new_with",
    "ureq::get(",
    "ureq::post(",
    "ureq::put(",
    "ureq::head(",
    "ureq::delete(",
    "ureq::agent(",
    "tungstenite::connect(",
    "TcpStream::connect",
    "UdpSocket::bind",
    "TcpListener::bind",
    "reqwest::",
    "quinn::Endpoint",
];

/// Reviewed sites: (file under crates/, why it is allowed).
const ALLOWED: &[(&str, &str)] = &[
    (
        "wavey_net/src/lib.rs",
        "the gate itself; its probe never runs in the Wavey profile",
    ),
    (
        "wavey_lua/src/server/services/stream.rs",
        "game WebSocket client, checked with wavey_net::is_offline() and wavey_net::blocks(host) first",
    ),
    (
        "wavey_play/src/channel.rs",
        "[REMOVE] legacy real-client Play (L2); loopback channel",
    ),
];

fn crates_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .to_path_buf()
}

fn sources(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            sources(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
}

/// Test code: a `tests.rs`/`*_tests.rs` file or anything after a file's
/// `#[cfg(test)]`.
fn is_test_file(relative: &str) -> bool {
    relative.ends_with("/tests.rs")
        || relative.ends_with("_tests.rs")
        || relative.contains("/tests/")
}

fn loopback(line: &str) -> bool {
    line.contains("127.0.0.1") || line.contains("LOCALHOST") || line.contains("\"localhost")
}

#[test]
fn every_outside_connection_goes_through_the_gate() {
    let root = crates_dir();
    let mut found = Vec::new();
    let mut crates: Vec<_> = std::fs::read_dir(&root)
        .unwrap()
        .map(|e| e.unwrap().path().join("src"))
        .filter(|p| p.is_dir())
        .collect();
    crates.sort();
    for src in crates {
        let mut files = Vec::new();
        sources(&src, &mut files);
        for file in files {
            let relative = file
                .strip_prefix(&root)
                .unwrap()
                .to_string_lossy()
                .replace('\\', "/");
            if is_test_file(&relative) || ALLOWED.iter().any(|(path, _)| *path == relative) {
                continue;
            }
            let text = std::fs::read_to_string(&file).unwrap();
            let live = text.split("#[cfg(test)]").next().unwrap_or("");
            for (n, line) in live.lines().enumerate() {
                let code = line.split("//").next().unwrap_or("");
                if PATTERNS.iter().any(|p| code.contains(p)) && !loopback(code) {
                    found.push(format!("{relative}:{}: {}", n + 1, line.trim()));
                }
            }
        }
    }
    assert!(
        found.is_empty(),
        "connections that bypass wavey_net's gate (route them through wavey_net or review them into ALLOWED):\n{}",
        found.join("\n")
    );
}

#[test]
fn every_allowed_file_still_exists() {
    for (path, _) in ALLOWED {
        assert!(crates_dir().join(path).is_file(), "stale entry: {path}");
    }
}

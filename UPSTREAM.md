# Upstream

Wavey is a downstream fork of **rbx-native** by chteau (MIT, see `LICENSE`). It is not the rbx-native project, and neither project is affiliated with Roblox.

## Pinned base

| | |
|---|---|
| Repository | https://github.com/chteau/rbx-native |
| Tag | `v0.3.5` |
| Commit | `d3d93423f18a1ca6233901c64c7809b0faf39975` (2026-12-06 22:54:41 +0100) |
| Upstream branch at pin time | `dev` (and `main` pointed at the same commit) |
| Rust toolchain required | `rust-version = "1.96"` (root `Cargo.toml`), edition 2021, resolver 2 |
| Bundled Roblox API dump | `assets/API-Dump.json` as committed upstream on 2026-12-02 (`git log -1 -- assets/API-Dump.json`) |
| Luau | 0.748 via `mlua` git rev `3c0fd85882` + `vendor/luau0-src` (root `Cargo.toml` `[patch.crates-io]`) |

## Remotes and branches

| Name | Meaning |
|---|---|
| remote `upstream` | `chteau/rbx-native`. Fetch only. |
| remote `origin` | **Not configured yet.** Wavey has no hosted repository. CI (§24.3, §24.4) needs one before it can run. |
| `upstream/v0.3.5` | Pristine mirror of the pinned tag. Never commit to it. |
| `main` | Wavey releases. Currently at the pinned tag. |
| `develop` | Integration branch. Wavey's work lands here. |
| `sync/<tag>` | Throwaway merge branches for a new upstream tag (D-12). |
| `feat/*`, `fix/*` | Short-lived. |

## Updating the pin

1. `git fetch upstream --tags`
2. `git branch upstream/<tag> <tag>`, then `git checkout -b sync/<tag> develop`, then `git merge <tag>`
3. Build and run the full test suite. Re-run the capability-ledger tests (`docs/wavey/CAPABILITY_LEDGER.md`).
4. Update this file and `docs/wavey/CHANGES.md`, then merge into `develop`.

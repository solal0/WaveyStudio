# Wavey upstream audit

Answers to the audit questions in `Wavey_Idea.md` Appendix D. Each entry gives the question, how it was answered, the finding (with file paths at the pinned commit), and what it means for the spec.

- **Pinned upstream:** `chteau/rbx-native` tag `v0.3.5`, commit `d3d93423f18a1ca6233901c64c7809b0faf39975` (see `UPSTREAM.md`).
- **Audited on:** 2026-12-09, Windows 11 x86_64, rustc 1.100.1.
- **Status:** M0 set (AUD-01, 02, 03, 05, 06, 07, 08, 09, 10, 11, 18, 19, 21, 22, 30) answered below. Items marked **to verify** have a stated method but no executed evidence yet. AUD-21 and AUD-22 were verified by execution.

Findings that contradict or extend the spec are tagged **⚠ SPEC** and collected in "Proposed spec amendments" at the end. Under §27.1 rule 1 they are proposals; none has been applied to the spec.

---

## AUD-01 — Local Run host: which parts depend on GPUI, and what is the minimal extraction seam?

**Method:** read `crates/rbx_studio/src/shell/local_run.rs` and `shell/local_run/*`, `workspace_view/{pump,play_input,core_gui}*`, `audio.rs`. Counted `crate::`/`gpui` references.

**Finding:**

| Responsibility | Where | GPUI-coupled? |
|---|---|---|
| Simulation driving (frame loop at `FRAME_HZ = 60`, `MAX_FRAMES_PER_TICK = 4`, 8 ms tick) | `shell/local_run.rs` (2,292 lines) as `impl Shell` methods; `Running` holds a GPUI `Task<()>` | **Yes**: state lives on `Shell` and runs as a GPUI task. The logic it drives is a small set of calls on `rbx_sim::Session`. |
| The runtime itself | `rbx_sim::Session` (`crates/rbx_sim/src/session.rs`): `new(dom)`, `start`, `join`, `join_later`, `step`, `input(index, Input)`, `set_fetcher`, `set_avatars`, `set_services`, `take_output`, `take_teleports`, `take_prompts`, `shutdown` | **No.** `rbx_sim` has no GPUI, `rbx_studio` or `cpal` dependency. `crates/rbx_sim/examples/play.rs` already runs Play (local) with no editor ("Play (local) without the editor"). |
| Viewport rendering | `workspace_view/pump.rs` (1,179 lines, 0 GPUI refs): a render thread owns `rbx_viewer::Headless`, draws offscreen, reads back about 5 MB per frame, and sends pixels to the UI thread | Thread: **no**. Presentation (`RenderImage` upload in `workspace_view/frame.rs`, `canvas.rs`): **yes**. |
| Input mapping | `workspace_view/play_input.rs` (474 lines): GPUI key/mouse events → queued `rbx_sim` inputs | **Yes**, at the event-type boundary only. |
| Audio output | `audio.rs` (471 lines) and `shell/local_run/sound.rs` (358 lines): a `Source` trait, a stereo 48 kHz mixer over `rbx_sim::audio::{Clip, Voice}` | **No.** Depends only on `rbx_sim`, `futures::oneshot` and `crate::game_settings`. |
| Core GUI (top bar, chat, People list, backpack, health, escape menu, emotes, toasts, kick message) and loading screen | `workspace_view/core_gui.rs` + `core_gui/*` (5,155 lines) | **Yes**: drawn entirely with GPUI elements. |
| Game `ScreenGui`s | `rbx_viewer` GUI renderer (`Headless::render_gui`, `set_player_gui`) | **No.** |
| Multi-peer tabs, test windows, remote players, MCP, replay UI | `shell/local_run/{tabs,windows,remote,mcp,replay}.rs` | **Yes**, but editor-only. The Player does not need them. |

**Minimal seam:** the Player does not need to extract `shell/local_run.rs`. The GPUI-free pieces are already in libraries (`rbx_sim::Session`, `rbx_viewer::Headless`). Shared code worth moving into a `wavey_host` crate is only the audio mixer and output (`audio.rs` + `local_run/sound.rs`, about 830 lines, no GPUI). The Player needs new code for: the winit event loop and input mapping, presenting frames, and a **non-GPUI core GUI**. The GPUI core GUI cannot be reused. Spec §9.6/L6 already requires it to be restyled, so it is rewritten either way. **⚠ SPEC (A-1)**.

## AUD-02 — Does `rbx_sim` compile and run without `rbx_cloud`/`rbx_net`?

**Method:** `cargo tree --offline -p rbx_sim -e normal -i rbx_cloud`; grep of `rbx_cloud::`/`rbx_net::` in `crates/rbx_sim/src`.

**Finding:** `rbx_sim` depends on `rbx_cloud` directly (`crates/rbx_sim/Cargo.toml:21`). Every use is in `src/live.rs` and `src/live/memory.rs`: the "Live" DataStore/MemoryStore mode, which reads an Open Cloud key at `live.rs:60-61` and checks `rbx_net::is_offline()` at `live.rs:57`. Nothing else inside `rbx_sim` calls `live::`. Outside callers: `rbx_studio/src/shell/local_run/data.rs:210` and `rbx_sim/examples/play.rs:113`. `offline_pack.rs` only mentions `rbx_cloud` in a doc comment (line 21).

`rbx_net` also reaches `rbx_sim` through `rbx_lua` (`HttpService`/WebSocket in `server/services/stream.rs`, plugin HTTP). That is the gate itself, which the Player needs for opt-in game HTTP, so it is not a violation.

**Impact:** confirmed feasible. A `roblox-live` Cargo feature on `rbx_sim` that gates `mod live` and the `rbx_cloud` dependency is a self-contained change (two files plus the manifest), offerable upstream. Whether it compiles is **to verify** in M1 with `cargo check -p rbx_sim --no-default-features`.

## AUD-03 — Can `rbx_viewer` present to a plain winit surface without GPUI?

**Method:** read `crates/rbx_viewer/{Cargo.toml,src/main.rs,src/app.rs,src/headless.rs,src/headless/changes.rs}`.

**Finding:** yes, two ways:
1. `rbx_viewer::app::open_window` already runs a winit 0.30 event loop and presents `Renderer` to a wgpu surface (binary `rbxview`). It shows a static place with a free camera.
2. `rbx_viewer::Headless` is the embedding API the editor uses. It renders a live DOM (`apply_changes(dom, &[Change])`, `set_gui_screen`, `render_gui`, `render_viewport_frame`, `tick`) into **CPU pixel buffers** through its own GPU device and readback (`capture::Offscreen`).

Option 2 works for a Player today (readback, then a texture upload to a winit surface), but it pays the readback cost on every frame. The efficient seam is a `Headless` method that renders into a caller-provided `wgpu` surface texture. The size of that seam is **to verify** in the M2 spike.

**⚠ SPEC (A-2):** `rbx_viewer` itself depends on `rbx_cloud` on every non-wasm target (`Cargo.toml:67-68`), for `CloudFetcher` in `src/assets.rs:16,55` and a dev survey in `src/scene/union/survey.rs:28`. Spec §3.6 names only `rbx_sim` as the crate pulling `rbx_cloud` into the Player. `rbx_viewer` needs the same feature gate (for example `roblox-cloud`, default on upstream and off for the Player).

## AUD-05 — Can the cpal audio output move into the Player?

**Method:** read `crates/rbx_studio/src/audio.rs`, `shell/local_run/sound.rs`, and `rbx_studio/Cargo.toml:181-196`.

**Finding:** yes. Neither file uses GPUI. Output is `cpal` 0.15 on Windows/macOS. **⚠ SPEC (A-3):** on Linux it is not `cpal`: it is the pure-Rust `pulseaudio` 0.3 crate (PulseAudio protocol; PipeWire answers it), chosen so that nothing links libasound or libpulse. Spec §3.5 ("Audio output (Player): cpal 0.15") should say "upstream's output backends: cpal (Windows/macOS), pulseaudio protocol (Linux)". The mixer reads `crate::game_settings` (volume) in two places. That is the only editor coupling to replace with a parameter.

## AUD-06 — Which `rbx_lua` seams exist for adding a new service or global?

**Method:** read `crates/rbx_lua/src/{game.rs,hooks.rs,server/hooks.rs,server.rs}`.

**Finding:** `LuaGame::get_service` (`game.rs:30`) asks the installed `Hooks` first: `hooks.service(lua, ctx, class)`. If that returns `Some`, the value is returned before reflection is consulted. The trait (`hooks.rs:48`) also offers `implicit_service` and `game_member`. Three implementations exist: `ServerHooks` (`server/hooks.rs:718`, used by Local Run/`ServerVm`), `PluginHooks`, `CommandBarHooks`. `ServerHooks::service` currently returns `Ok(None)` (`server/hooks.rs:901`). Other seams: `Physics` (`server.rs:107`), `AssetSource` (`server/services.rs:113`), `AssetOwners`, and globals set at `ServerVm` creation (`server.rs:490-503`, before `lua.sandbox(true)`).

**Impact:** `game:GetService("Wavey")` can be served by returning a Wavey userdata from `ServerHooks::service`. The smallest seam is a host-supplied service provider stored on `ServerHooks`, a few lines in one upstream file, marked `// wavey:`. **D-05 → service via hooks; no reflection class required.**

## AUD-07 — Can the reflection overlay add wholly new classes bound by `rbx_lua`?

**Method:** read `crates/rbx_reflection/src/{overlay.rs,embedded.rs}`.

**Finding:** the overlay merges a **complete newer API dump** over the bundled one, add-only (`overlay.rs` header). `check_newer` rejects an overlay with fewer than 90% of the bundled class count (`MIN_CLASS_SHARE_PERCENT`, `overlay.rs:29,80`), and `check_whole` requires core classes (`CORE_CLASSES`, `overlay.rs:18,64`). It is installed once, before the global database is first built (`embedded.rs:72`). So a small Wavey-only overlay holding one `Wavey` class would be **rejected**.

**Impact:** the overlay is not the vehicle for the `Wavey` service. With AUD-06 it is not needed at runtime. Type definitions for `luau-lsp` (§11.6) should be generated separately (`wavey_apigen`). **⚠ SPEC (A-4):** §11.6/§3.6 "reflection overlay" wording should become "hooks-served service + generated definitions"; a reflection class is optional, and only for Explorer/Properties display.

## AUD-08 — Content URI call sites and use of the `AssetFetcher` seam

**Method:** grep `rbxassetid://` and `impl … AssetFetcher` across `crates/`; read `rbx_assets/src/{asset_ref.rs,resolver.rs}`.

**Finding:** `AssetRef` has four variants: `Id(u64)`, `Native(String)` (`rbxasset://`), `Thumb(String)`, `Empty` (`asset_ref.rs:8-21`). `AssetFetcher` (`resolver.rs:30`) is keyed by **numeric id**: `fetch_id(u64)` and `fetch_thumb(&str)`. `AssetResolver` combines disk cache, fetcher and `NativeContent`. Runtime implementations: `rbx_viewer::assets::CloudFetcher` (network), `rbx_studio::shell::local_run::{Fetcher, EditFetcher}` (`local_run.rs:330,355`), `rbx_sim::replay::Fetcher`, `rbx_assets::MemoryFetcher`, and test or example fetchers. Literal `rbxassetid://` occurrences: rbx_viewer 131, rbx_studio 115, rbx_sim 31, rbx_lua 20, rbx_assets 19 (most are in tests and docs).

**⚠ SPEC (A-5):** `wavey://<guid>` (D-07) cannot travel through `fetch_id(u64)`. It needs either a new `AssetRef::Wavey(Guid)` variant plus `fetch_key(&str)` on `AssetFetcher` (default `NotFound`, so it stays upstream-compatible), or a mapping layer that assigns synthetic ids at load. Recommended: the new variant plus a defaulted trait method, which is the smallest seam. Decide in M3 (needed by AUD-15).

## AUD-09 — `rbxasset://` call sites and templates needing Core Content

**Method:** grep `rbxasset://`; read `rbx_assets/src/native.rs`.

**Finding:** files with `rbxasset://` per crate: rbx_viewer 23, rbx_studio 19, rbx_assets 8, rbx_sim 8, rbx_lua 7, rbx_binary 6, rbx_xml 4, others 1–2. Native content resolves in this order: Roblox CDN (`https://setup.rbxcdn.com`, version from `https://clientsettings.roblox.com/v2/client-version/{WindowsStudio64,WindowsPlayer}`, `native.rs:17-29`), then a local Sober install (`native.rs:203`), then a local Windows Roblox install (`native.rs:240`, `local_install.rs`). Every step is Roblox-sourced, which confirms spec §3.3 item 3 and L4.

**Impact:** `NativeContent` is the single hook point for Core Content (an `rbxasset://` alias table over a `wavey_core_content` store), selected by the product profile. The exact list of paths the templates touch is **to verify** in M1 by running the templates with a logging `NativeContent` and recording every path requested.

## AUD-10 — Inventory of network calls

**Method:** grep of URL hosts in `crates/**/*.rs`; grep of HTTP client and socket construction (`ureq::Agent`, `ureq::get`, `tungstenite::connect`, `TcpStream::connect`, `TcpListener::bind`, `UdpSocket::bind`); read `crates/rbx_net/src/lib.rs`.

**Finding:**
- **Gate:** `rbx_net::config()` builds a `ureq` agent with the `gate` middleware (`lib.rs:234-266`). The middleware refuses non-loopback requests while offline. `rbx_net::blocks(host)` covers non-ureq clients. The startup/periodic probe targets `https://apis.roblox.com/` (`lib.rs:29`; every 120 s online and 15 s offline, `lib.rs:33-34`), confirming §4.3 item 2. `USER_AGENT` is `rbx-native/<ver>` (`lib.rs:255`).
- **Agents built through the gate:** `rbx_studio` `kits.rs:257`, `luau_lsp/api.rs:78`, `updater.rs:365`, `wally_client.rs:60`, `live_dump.rs:167`, `mcp/tools/docs/fetch.rs:77`, `theme/github.rs:143`, `argon_client/thread.rs:60,65`; `rbx_lua` `plugin/http.rs:90`, `server/services/stream.rs:72`.
- **Outside `ureq`:** `rbx_lua/src/server/services/stream.rs:158` (`tungstenite::connect`, guarded by `rbx_net::is_offline()` at line 142). Loopback-only: `rbx_studio/src/mcp/{broker,endpoint}.rs`, `rbx_figma/src/oauth.rs:125`. `rbx_presence` (13 files) and `rbx_play` (4), `rbx_tc` (2) and `rbx_cloud` (4) construct clients; all are `[REMOVE]`/feature-gated crates. `quinn 0.11.11` is in the lockfile **only through `rbx_tc`**.
- **Build time:** `crates/rbx_studio/build.rs:198-238` downloads `luau-lsp`, `cloudflared` and `slirp4netns` from GitHub releases with pinned SHA-256s (see AUD-18).
- **Hosts named in source** (count of literal occurrences, including docs and tests): `create.roblox.com` 52, `github.com` 43, `apis.roblox.com` 31, `www.roblox.com` 30, `users.roblox.com` 8, `assetdelivery.roblox.com` 8, `www.figma.com`/`api.figma.com` 14, `thumbnails.roblox.com` 6, `games.roblox.com` 5, `*.rbxcdn.com` 15, `ntfy.sh` 4, `*.trycloudflare.com` 16, `economy/inventory/groups/catalog/avatar/develop/publish.roblox.com`, `clientsettings.roblox.com`, `setup.rbxcdn.com`, `raw.githubusercontent.com`, `api.github.com`, `api.wally.run`, `kenney.nl`, `polyhaven.com`, `quaternius.com`.

**Impact:** the gate middleware is the right place for a deny-by-default host allowlist (§4.3). The per-feature trigger map (which UI action contacts which host) is **to verify** in M1 together with the network audit test (§26.4).

## AUD-11 — Documents, save, recovery, Script Sync, file watching and OS drop

**Method:** read module headers in `crates/rbx_studio/src/{save.rs,recovery.rs,shell/save.rs,shell/recovery.rs,shell/script_sync.rs,shell/documents.rs}` and the drop handler in `shell.rs`.

**Finding:**
- **Save** (`save.rs`, 451 lines): writes the DOM back in the format it was opened in (binary/XML, sniffed once at load). The write is atomic: a sibling `<name>.tmp-<pid>` is written fully, then renamed over the original. The shell wiring (`shell/save.rs`) dispatches Ctrl+S and shares the key dispatcher with undo, grouping and the clipboard.
- **Recovery** (`recovery.rs`, 531 lines): one background copy per place every few minutes while there are unsaved changes, stored in `<config>/recovery`, and deleted on a manual save.
- **Documents** (`shell/documents.rs`): editor tabs (place, Script, UI, Animation). The model is one place per window, not a project.
- **Script Sync** (`shell/script_sync.rs`, 539 lines): Studio-style two-way sync between a container and a directory of `.luau` files, with file watching (`notify` 7).
- **OS drop:** `Shell::drop_files(paths)` (`shell/insert_file.rs:46`), wired in `shell.rs:2655` through GPUI `on_drop::<ExternalPaths>`. It sorts each path four ways: Playtest repro → repro window; model (`.rbxm/.rbxmx`, `is_model_file`) → insert as one undo step; place → open; **anything else → `import_files`** (`shell/import3d.rs:104`). That function handles images, video (behind a switch) and `Format::of` 3D files (`rbx_import`: fbx/obj/gltf/glb), and reports any other file as `import3d-unsupported-file`. **⚠ SPEC:** `import_as` returns early when offline (`self.import_offline(cx)`, `import3d.rs:114`), because upstream import is a **Roblox upload** flow. So the only offline drop targets today are models and places. Universal import (§6) therefore replaces the `else` branch of `drop_files`. It does not extend `import3d`.

**Impact:** the atomic-write and recovery patterns are reusable for project saves (§5, §20.3). The single-place document model confirms that the project system (M3) is new work layered over `Shell`, not a replacement for it.

## AUD-18 — `build.rs` downloads; release workflow reuse

**Method:** read `crates/rbx_studio/build.rs` and `.github/workflows/{ci,release}.yml`.

**Finding:** `rbx_studio/build.rs` fetches three programs at build time, each checked against a pinned SHA-256: `luau-lsp` (all targets), `cloudflared` (Play tunnel) and `slirp4netns` (Linux, GPL-2.0+). Offline builds can set `RBX_LUAU_LSP_ZIP`, `RBX_CLOUDFLARED_ASSET` and `RBX_SLIRP4NETNS_ASSET` to local copies, and `RBX_BUNDLE_PROGRAMS=0` disables bundling. The same `build.rs` writes the Windows icon/version `.res` with an **in-tree pure-Rust `.res` writer** (`crates/rbx_studio/build/winres.rs`, linked with `cargo:rustc-link-arg-bin`) and an 8 MiB main stack. `rbx_bytecode/build.rs` runs a nested `cargo` build. CI (`ci.yml`) runs fmt (Linux), clippy `-D warnings`, `cargo build --workspace --all-targets` and `cargo test --workspace` on Linux, Windows and macOS. `release.yml` uses `cargo-about` (`.github/release/about.toml`) for third-party notices and signs with minisign.

**Impact:** CI is reusable as-is for the M0 gate. For Wavey, `cloudflared` and `slirp4netns` disappear with legacy Play/Presence (L2). `luau-lsp` stays as a pinned build-time fetch, with a mirror or vendored zip for offline CI. The `winres` writer is relevant to D-15.

## AUD-19 — License inventory and shader lineage

**Method:** read `assets/credits.toml` (32 entries), `README.md`, `docs/research/local-run/PLAN.md`; looked for `deny.toml`/cargo-about configuration.

**Finding:** credits by license: MIT 7, "Idea only" 4, OFL-1.1 2, "No licence stated" 2, CC0 2, Apache-2.0 2, MPL-2.0 1 (symphonia), ISC 1 (Lucide), CC BY 4.0 2, "Roblox Terms of Use" 1, "Reference only" 1, **GPL-2.0-or-later 1** (`slirp4netns`, `credits.toml:145-148`, confirming §24.2 item 4). There is no `deny.toml` (no dependency license gate). Third-party notices are generated by `cargo-about` at release only. Shader lineage: `README.md:249` ("material and lighting behaviour comes from Roblox's decompiled shaders") and `README.md:417` ("Roblox's shader sources, which I studied to reproduce its lighting"), confirming L3/D-17.

**Impact:** add `cargo-deny` with a license allowlist (M1). Legal review items L3 (D-17) and L5 (D-18) are confirmed as blocking public release. No legal conclusion is drawn here (§27.1 rule 8).

## AUD-21 — Baseline tests and benchmarks, and their runtime

**Answered.** At the pin, on Windows: the cold dev build takes 11 min 26 s (exit 0). `cargo test --workspace` gives 8,246 passed, 0 failed, 96 ignored in 25 min 22 s. The slowest suites are `rbx_sim` conformance (400 s) and `rbx_viewer` fidelity (318 s). Details: `docs/wavey/BASELINE.md`. Per D-13 (Windows only), no Linux baseline is needed.

## AUD-22 — Luau `buffer`, bytecode loading, `require` in the sandbox

**Method:** read `crates/rbx_lua/src/{luau.rs,server.rs,runtime/globals.rs,hooks.rs}`.

**Finding:** VMs are created with `mlua::Lua::new()` (the safe standard libraries) and sandboxed with `lua.sandbox(true)` (`server.rs:503`, `runtime.rs:146`, `plugin/vm.rs:76`). `loadstring` is replaced by Roblox's version (`luau.rs:81,127`). `require` of a numeric asset goes through `Hooks::require_asset` (`ServerHooks`: `LoadModule` via the physics/sim channel, `server/hooks.rs:719`). No `set_mode`/binary-chunk loading path was found in `rbx_lua`, so source text is the only load path (relevant to D-19). `buffer` is **present** in the sandboxed `rbx_lua::Runtime`. Running `target/debug/rbxlua.exe crates/rbx_sim/tests/smoke/combat.rbxlx probe.luau` (a probe that does `buffer.create(4)`, then `writeu32`/`readu32`) printed `buffer: buffer true` and `loadstring: function`. `ServerVm` builds its VM with the same `mlua::Lua::new()`. Its own probe is part of the M2 Player tests. Per-script connection tracking for hot reload is M6 scope and was not audited.

## AUD-30 — `#[ignore]` tests and fuzzing

**Method:** grep `#[ignore` across `crates/`; looked for `cargo-fuzz`, `proptest`, `arbitrary`.

**Finding:** 106 ignored tests. By crate: rbx_viewer 48, rbx_studio 17, rbx_cloud 10, rbx_mesh 9, rbx_terrain 4, rbx_assets 4, rbx_audit 3, and 1–2 each elsewhere. By reason: "needs a GPU" 25 (+2 with a fixture), fixture environment variables (`RBX_MESH_FIXTURES`, `RBX_TERRAIN_FIXTURE`, `RBX_ROUND_TRIP_FIXTURE`, …) about 14, network (`api.wally.run`, "needs the network") 5, real Roblox or Sober install 2, writes for a real-Studio comparison 4, opens a window 1. **No fuzz targets exist** for any workspace crate, and there is no proptest or arbitrary harness (only vendored `gpui-pre` mentions fuzzing).

**Impact:** fuzzing of parsers (§23.4, §26.4) is new work. Start with `rbx_binary`, `rbx_xml`, `rbx_mesh` and the `.wavepack` reader. The GPU-ignored tests need a GPU runner (upstream has `gpu-probe.yml`) to count toward capability-ledger evidence.

---

## M1 follow-ups (open)

- **Discord art assets:** Wavey's Discord application must have the image keys listed in DECISIONS.md, or presence shows no pictures.
- **Persisted attribute names** (`RbxNativeLayer`, `RbxNativeNotes`, and others) are still upstream's, so existing places keep their layers and notes. Renaming them needs a reader for both names. Deferred.
- **Deep Roblox panels:** the menus, palette and ribbon are filtered. Panels opened from inside other panels (the Home games list, a dock's own buttons) have not been walked yet. The gate refuses their requests in any case, so they fail as if offline.
- **Release scripts:** `.github/release/*` still produce upstream's package names; reworked in M5.

## Spec amendments

**Status: A-1 to A-5 ACCEPTED 2026-12-09.** The owner delegated the call ("do what's best"). Where these differ from `Wavey_Idea.md`, they take precedence. Also by owner decision: D-13 is **Windows only** (see `DECISIONS.md`). A-3's Linux half therefore no longer applies; the Player uses `cpal` (WASAPI).

| # | Section | Current text | Proposed | Evidence |
|---|---|---|---|---|
| A-1 | §9.2, §29.2 D-01 | Option A: extract the host from `rbx_studio::shell::local_run` into a shared host crate. | **A′:** build `wavey_player` directly on `rbx_sim::Session` + `rbx_viewer::Headless` (both GPUI-free already); move only the GPUI-free audio mixer/output into `wavey_host`; write a new non-GPUI core GUI and loading screen (required anyway by L6). Studio's `local_run` stays as it is. | AUD-01 |
| A-2 | §3.6 rules, Appendix A | Only `rbx_sim` pulls `rbx_cloud` into the Player. | `rbx_viewer` also depends on `rbx_cloud` (`CloudFetcher`). Add a `roblox-cloud` feature to `rbx_viewer` alongside `roblox-live` on `rbx_sim`. | AUD-03 |
| A-3 | §3.5 table, §16.2 | Player audio output: `cpal` 0.15. | `cpal` on Windows/macOS; the pure-Rust `pulseaudio` protocol crate on Linux (upstream's choice, no system library linked). | AUD-05 |
| A-4 | §11.6, D-05 | `Wavey` service via the reflection overlay. | The overlay only accepts a near-complete API dump. Serve `Wavey` through `Hooks::service` and generate `luau-lsp` definitions separately. | AUD-06, AUD-07 |
| A-5 | §7.4, D-07 | `wavey://<guid>` resolves through the `AssetFetcher` seam. | `AssetFetcher` is keyed by `u64`. Add `AssetRef::Wavey` and a defaulted `fetch_key` method (or an id-mapping layer). Decide in M3. | AUD-08 |
| A-6 | §5.5 (D-03), §7.4 | Scenes are `.rbxl/.rbxlx`; `wavey://` is the only Wavey scheme. | Scenes are `.wavey` (owner decision). The Roblox schemes get Wavey twins (`waveyasset://` and the others); Roblox files remain import and export formats. | Owner, 2026-12-09 |
| A-8 | §4.3, §22.4, §23, Appendix A | Optional Roblox Open Cloud keys in the OS keyring for Compatibility Services; Figma import kept, network-gated; Team Presence and legacy Play kept behind flags. | **No Roblox account, key or cloud service anywhere.** Removed: `wavey_cloud` (Open Cloud client, `waveycloud`, keyring), `wavey_presence` and `relay/`, `wavey_figma`, the Team Presence plugin, Play's `cloudflared` tunnel and `slirp4netns`. The new `wavey_web` is anonymous only (public asset download, avatars, Creator Store search). Features that only worked signed in are gone or refuse with a reason. | Owner, 2026-12-10 ("remove all api key/cloud reference") |

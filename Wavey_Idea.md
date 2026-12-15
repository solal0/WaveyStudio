# Wavey — Definitive Product & Technical Specification

> **Create locally. Build independently. Share anywhere.**
>
> Wavey is a Roblox Studio–style game creation environment, built as a downstream fork of [rbx-native](https://github.com/chteau/rbx-native), whose defining feature is that a finished game is a **standalone, separately distributable build** that runs without Wavey Studio, without Roblox, without a Wavey account and without any Wavey-operated service.

| | |
|---|---|
| **Document status** | Definitive specification, version 1.0 (replaces every earlier `Wavey_Idea*.md` / `Idea.md`) |
| **Written** | 9 December 2026 |
| **Upstream base examined** | `chteau/rbx-native`, branch `dev`, release **v0.3.5**, merge commit `d3d93423f18a1ca6233901c64c7809b0faf39975` (6 Dec 2026). The repository was cloned and its source, manifests, CI, packaging and docs were read directly. The first Wavey task is to pin this (or a newer) commit explicitly (§24.3). |
| **Intended reader** | A high-capability AI coding agent (and the human team supervising it) that will implement Wavey. Read §1.3 and §27.1 before writing any code. |
| **What this document is not** | It is not an implementation. It contains no application source code beyond short interface/schema sketches that pin down behavior. |

---

## Table of contents

1. [Executive summary and vision](#1-executive-summary-and-vision)
2. [Product principles and differentiators](#2-product-principles-and-differentiators)
3. [rbx-native foundation and architecture](#3-rbx-native-foundation-and-architecture)
4. [Branding and editor experience](#4-branding-and-editor-experience)
5. [Project model and file structure](#5-project-model-and-file-structure)
6. [Universal file import](#6-universal-file-import)
7. [Asset management and processing](#7-asset-management-and-processing)
8. [Asset packaging and `.wavepack`](#8-asset-packaging-and-wavepack)
9. [Standalone runtime — Wavey Player](#9-standalone-runtime--wavey-player)
10. [Build and distribution system](#10-build-and-distribution-system)
11. [Luau runtime and API](#11-luau-runtime-and-api)
12. [Scene and object model](#12-scene-and-object-model)
13. [Physics](#13-physics)
14. [Rendering and materials](#14-rendering-and-materials)
15. [Animation](#15-animation)
16. [Audio](#16-audio)
17. [Runtime UI and UI editor](#17-runtime-ui-and-ui-editor)
18. [Input](#18-input)
19. [Multiplayer and networking](#19-multiplayer-and-networking)
20. [Persistence and save data](#20-persistence-and-save-data)
21. [Plugins and extensibility](#21-plugins-and-extensibility)
22. [Roblox project migration](#22-roblox-project-migration)
23. [Security and privacy](#23-security-and-privacy)
24. [Licensing and upstream maintenance](#24-licensing-and-upstream-maintenance)
25. [Performance and profiling](#25-performance-and-profiling)
26. [Testing and quality requirements](#26-testing-and-quality-requirements)
27. [Development roadmap](#27-development-roadmap)
28. [Acceptance criteria](#28-acceptance-criteria)
29. [Risks and unresolved decisions](#29-risks-and-unresolved-decisions)
30. [References](#30-references)
- [Appendix A — Upstream crate disposition](#appendix-a--upstream-crate-disposition)
- [Appendix B — Reference manifests and layouts](#appendix-b--reference-manifests-and-layouts)
- [Appendix C — Glossary](#appendix-c--glossary)
- [Appendix D — First-task audit checklist](#appendix-d--first-task-audit-checklist)

---

## 1. Executive summary and vision

### 1.1 What Wavey is

Wavey is a desktop game-creation environment with four cooperating parts:

| Part | Role | Origin |
|---|---|---|
| **Wavey Studio** | The editor: 3D viewport, Explorer, Properties, script editor, asset manager, animation editor, UI editor, terrain tools, playtesting, profiling, Build. | Adapted from upstream `rbx_studio` (binary `rbxstudio`). |
| **Wavey Player** | A separate executable that runs a built game. It does **not** link the editor or its UI toolkit. | **New** (`wavey_player`), assembled from upstream's Local Run runtime (`rbx_sim`), renderer (`rbx_viewer`) and Luau engine (`rbx_lua`). |
| **Wavey Build** | The pipeline that turns a project into a Game Build: validate, resolve, import-cook, pack, bundle the Player, verify, smoke-test. Available in Studio and as a headless CLI. | **New** (`wavey_build`, `wavey_pack`, `wavey_cli`). |
| **Wavey Project & Asset System** | A folder-based project, stable asset identifiers, universal file import, import pipeline, dependency tracking. | **New** (`wavey_project`, `wavey_assets`), built on upstream `rbx_dom` / `rbx_binary` / `rbx_xml` / `rbx_assets` / `rbx_import`. |

### 1.2 The vision in one paragraph

A creator opens Wavey Studio, builds a 3D game in a familiar Studio-style editor, writes Luau, drags **any** file from their computer into the project, presses **Play** to test locally (offline), presses **Build**, and receives a folder or archive they can give to anyone — through a download link, a USB stick, GitHub, itch.io or their own website. The recipient runs it on a machine that has never seen Wavey or Roblox. Nothing phones home. The creator can keep editing, rebuild, and ship updates on their own terms.

### 1.3 How to use this document (for the implementing agent)

1. **Audit before building.** Appendix D lists questions the upstream code must answer before major work starts. Do not guess answers; trace the code. Record answers in `docs/wavey/AUDIT.md`.
2. **Do not rebuild what upstream has.** Upstream is ~720,000 lines of Rust. Wavey's value is the standalone path, the project/asset system, the Build pipeline and the offline/ownership guarantees — not a new editor, renderer or physics engine.
3. **Prefer new crates over edits to upstream crates.** Where an upstream seam is missing, add the smallest seam, mark it (§24.5), and consider offering it upstream.
4. **Every ledger tag is a promise.** Sections tag capabilities as `[UP]` (exists upstream), `[ADAPT]` (exists, must change), `[NEW]` (Wavey must build) or `[REMOVE]` (must be removed, disabled or isolated). See §1.4.
5. **Unknowns are marked, not hidden.** `AUD-nn` references an audit question (Appendix D). `D-nn` references a decision (§29.2) with options and a recommended default. If you hit one, follow the stated default unless the audit disproves its premise, and record the outcome.
6. **Milestones are gates, not dates.** Work in the order of §27. Do not start a milestone whose dependencies are unmet.
7. **First proof:** *Build a small game in Wavey Studio, copy the output to a machine with no Wavey and no Roblox installed, and play it.* Everything is prioritized around making that reliable (§27, M0–M4).

### 1.4 Conventions

**Requirement language.** MUST / MUST NOT / SHOULD / MAY are used in their RFC 2119 sense.

**Ledger tags** (used throughout):

| Tag | Meaning |
|---|---|
| `[UP]` | Exists in upstream at the pinned commit. Wavey inherits it. Wavey still needs its own regression test before claiming it (§3.4). |
| `[ADAPT]` | Exists upstream but must be changed, extended, re-hosted or re-skinned for Wavey. |
| `[NEW]` | Does not exist upstream. Wavey must implement it. |
| `[REMOVE]` | Exists upstream and conflicts with Wavey's direction. Remove, disable by default, or isolate behind an explicit opt-in. |

**Evidence levels.** Upstream facts in this document are either **Verified** (read in the cloned source, manifests or docs at the pinned commit) or **Upstream claim** (stated in upstream docs such as `ROADMAP.md`, not independently re-tested). Coverage percentages, conformance counts and fidelity numbers quoted from upstream are upstream claims.

**Names.** Studio binary `waveystudio`; Player binary `waveyplayer`; CLI `wavey`. New crates use the prefix `wavey_`. **Upstream `rbx_*` crate names are kept unchanged** to keep merges tractable (§24.4). "Upstream" always means `chteau/rbx-native`.

**Normative sketches.** Rust/JSON/Luau snippets show shape and behavior. Field names are normative unless marked *illustrative*.

**Invented numbers.** Numeric limits that this document gives as defaults (sizes, retention counts, timeouts) are *tunable defaults*, not measured facts, and are marked "default". Performance targets are expressed relative to a measured Wavey baseline (§25), never as absolute promises.

---

## 2. Product principles and differentiators

### 2.1 Principles

| # | Principle | What it means concretely |
|---|---|---|
| P1 | **Standalone-first** | The primary output of Wavey is a Game Build that runs by itself. There is no "publish to a platform" step. |
| P2 | **Creator ownership** | Projects are plain folders on the creator's disk. Builds belong to the creator. Distribution channel is the creator's choice. |
| P3 | **Offline-first** | Editing, importing, scripting, playtesting, building and playing work with the network physically disconnected. Online features are optional, additive and individually switchable. |
| P4 | **No mandatory accounts, telemetry or validation** | No sign-in, no license check, no analytics, no remote validation, anywhere in Studio or Player. |
| P5 | **Familiar workflow** | Preserve the Studio mental model (Explorer, Properties, viewport, Luau, Play/Run/Server & Clients) — it is the main reason the upstream foundation is valuable. |
| P6 | **Accept every file; understand only what we can** | Any file can be imported and shipped byte-for-byte. Conversion, preview and optimization are promised only for formats with a real importer. |
| P7 | **Honest compatibility** | Roblox-compatible behavior is labelled, measured and bounded (compatible / adapted / Wavey-only / unsupported). No claim of "runs every Roblox game". |
| P8 | **Reuse before rewrite** | Keep Rust, GPUI, wgpu, Rapier, Luau and the upstream DataModel unless an audit proves a concrete blocker. |
| P9 | **Honest security** | Capability-based sandboxing; no claim that client-side content can be made secret from the machine's owner. |
| P10 | **Reproducible, inspectable builds** | Pack contents are deterministic for identical inputs; every build produces a machine-readable report. |

### 2.2 Differentiators

| Topic | Roblox Studio workflow | Wavey |
|---|---|---|
| Distribution | Publish to Roblox; players need Roblox. | Build a standalone Game Build; share it any way you like. |
| Runtime dependency | Roblox client and servers. | Wavey Player bundled into the build; nothing else required. |
| Accounts | Required. | Never required. |
| Source files | Opaque place on a cloud service (or local file). | Open project folder; originals preserved; Git-friendly. |
| Arbitrary files | Only asset types Roblox's pipeline accepts. | Any file is importable and shippable; unknown files become raw data assets readable from Luau. |
| Offline | Limited. | Full: edit, play, build, run. |
| Multiplayer | Roblox-hosted servers. | Optional: local, LAN, dedicated servers hosted by the creator (post-R1). |
| Ownership of output | Platform terms. | Creator's. |

### 2.3 Explicit non-goals

- Reproducing Roblox's marketplace, identity, economy, moderation, anti-cheat, matchmaking or cloud servers.
- Bit-exact Roblox physics or rendering. Upstream's runtime is behavior-matched to goldens, not identical; Wavey inherits that honesty.
- A new renderer, editor toolkit, physics engine or scripting language (§3.5).
- Ray tracing, soft-body simulation, cloth, or voice chat as baseline features. They are not promised anywhere in the core or secondary tiers (§27.4).
- Mobile or console targets. Desktop (Windows, Linux, macOS) only for the planned scope.
- Anti-cheat or DRM. Wavey can provide integrity checking and optional packaging encryption; it cannot prevent a machine's owner from inspecting what runs on their machine (§23.5).
- Running arbitrary existing Roblox games unchanged.

---

## 3. rbx-native foundation and architecture

### 3.1 What upstream is (verified)

rbx-native is an unofficial Studio replacement written in Rust for Linux, Windows and macOS. It reads and writes Roblox place and model files (binary and XML), renders with wgpu, runs Luau, includes an editor built on GPUI, and — since v0.3.0 — a from-scratch runtime called **Local Run** that plays a place with no Roblox client and no internet. Upstream describes itself as **pre-alpha**. It is single-maintainer-driven, its `dev` branch moves very fast, and its `ROADMAP.md` is edited only by the maintainer.

- License: **MIT**, `Copyright (c) 2026 chteau` (verified in `LICENSE`).
- Toolchain: Rust **1.96+**, edition 2021, Cargo workspace `members = ["crates/*"]`, `resolver = "2"`, thin LTO in release.
- Size: 31 crates, ~720,000 lines of Rust. The editor crate `rbx_studio` alone is ~327,000 lines; `rbx_viewer` ~125,000; `rbx_lua` ~55,000; `rbx_sim` ~50,000.
- Platforms (README): Linux X11 (main target), Windows (supported; editor runs; CI runs clippy/build/tests), macOS (supported; tested on Apple Silicon), Wayland works without pointer lock.
- Releases: signed (minisign) packages for Windows (Inno Setup), macOS (`.dmg`, ad-hoc signed `.app`), Linux (AppImage, tarball), plus a Flatpak; an in-app auto-updater that verifies signature and SHA-256.

### 3.2 Verified crate inventory

(`LOC` = approximate lines of Rust, verified by counting. Full disposition in Appendix A.)

| Crate | Purpose (verified) | LOC |
|---|---|---|
| `rbx_dom` | Instance tree (`WeakDom`), `Variant` property types (incl. `Content`, `Font`, `SharedString`, `Unknown{type_id, raw}`), change log, attributes. | 8k |
| `rbx_binary`, `rbx_xml` | Read/write binary `.rbxl/.rbxm` (LZ4 chunks) and XML `.rbxlx/.rbxmx`; round-trip tested. | 8k, 4k |
| `rbx_reflection` | Class/property/enum database built from Roblox's API dump (`assets/API-Dump.json`, synced daily by CI); an **overlay** mechanism merges a newer dump over the bundled one (add-only). | 3k |
| `rbx_mesh` | Roblox `.mesh` parser, versions 1.00–7.00 (README), skinned meshes (`SkinnedMesh`, `Bone`, `Envelope`), FACS. | 3.5k |
| `rbx_terrain` | Voxel terrain storage, codecs, mesher. | 5k |
| `rbx_lua` | Sandboxed Luau (via `mlua` 0.12.x on Luau 0.748, vendored `luau0-src`): instances, signals, task scheduler, `require`, services, `rbx_lua::server::ServerVm`, plugin host, Edit-context debugger, test runner. | 55k |
| `rbx_sim` | **Local Run**: server + per-client DataModels in one process, Rapier physics, Humanoids, replication, streaming, GUI, audio decode/mix model, video, TTS, DataStores (local/live), record/replay, bots, load tests, offline asset pack. | 50k |
| `rbx_viewer` | wgpu 30 renderer + `rbxview` (desktop via winit 0.30, and WebGPU in a browser); GUI renderer (cosmic-text, taffy); skinning; terrain; headless (`wgpu` `noop`) host. | 125k |
| `rbx_assets` | `AssetRef` parsing (`rbxassetid://`, `rbxasset://`, legacy URLs, `rbxthumb://`), disk cache, `AssetResolver`, `AssetFetcher` **trait seam**, `sniff` (magic-byte kind detection), image/DDS decode, `refs` (reference walker), native-content resolver. | 4.4k |
| `rbx_import` | Reads `.fbx/.obj/.gltf/.glb` geometry (`gltf`, `tobj`, `fbxcel`), counts triangles, decimates with `meshopt`; prepares files for **Roblox** upload. | 2.9k |
| `rbx_animation` | KeyframeSequence authoring and playback, animation graph. | 18k |
| `rbx_autorig`, `rbx_csg`, `rbx_materials` | Auto-rigger; union/CSG booleans; `Enum.Material` texture-pack table (colour/normal/metalness/roughness) and material physics table. | 10k, 4k, 0.6k |
| `rbx_net` | Offline gate: every outside HTTP request goes through one agent that refuses immediately when offline. | 0.3k |
| `rbx_permissions` | One permission model for MCP clients and plugins (capabilities, policy, store). | 0.6k |
| `rbx_wasm` | WASM plugins under `wasmtime` 49 (fuel budget, memory cap, one JSON host call gated by permissions). | 1k |
| `rbx_audit` | Script security audit (remotes, requires) and the pre-publish check. | 5k |
| `rbx_loren` | Optional bundled game framework "Loren" (MIT) and a Rust port of its CLI. | 17k |
| `rbx_cloud`, `rbx_ugc` | Roblox Open Cloud client/CLI; UGC helpers. | 15k, 4k |
| `rbx_play` | Play with the **real Roblox client** (Sober/Roséline), window embedding, network simulator. | 18k |
| `rbx_presence`, `rbx_tc` | Team Presence (sealed relay) and "native Team Create" (Roblox protocol). | 16k, 6k |
| `rbx_figma`, `rbx_eyedropper`, `rbx_pixels` | Figma import; eyedropper; per-frame pixel loops. | 4k, 0.5k, 0.2k |
| `rbx_bytecode` | Luau bytecode / IR / assembly inspection. | 0.4k |
| `rbx_parser_cli` | CLI tools `rbxdump`, `rbxlua`, `rbxaudit`, `rbxmerge`. | 3k |
| `rbx_studio` | The editor (GPUI Kit). | 327k |
| Repo extras | `vendor/` (patched `gpui-base`, `gpui-pre*`, `rustls`; vendored `luau0-src`, `loren`), `relay/` (Cloudflare Worker relay), `plugins/`, `examples/plugins`, `packaging/{windows,flatpak,install}`, `scripts/` (check, bench, goldens), `.github/workflows` (CI, release, goldens). | — |

Key dependency versions from `Cargo.lock`: wgpu 30.0.x (renderer; GPUI brings its own 29.x), winit 0.30, `gpui-pre` 0.3.4 / `gpui-kit` 0.6.1, `rapier3d-f64` 0.36 (with `parry3d-f64`), `mlua` 0.12.2 (git-patched), `wasmtime` 49, `symphonia` 0.5 (MPL-2.0), `cpal` 0.15 (editor only), `cosmic-text` 0.19, `taffy` 0.13, `image` 0.25, `gltf` 1.4, `tobj` 4, `meshopt` 0.7, `zip` 8.6 (feature `deflate` only), `lz4_flex` 0.14, `sha2`, `minisign-verify` 0.3, `memmap2`, `notify` 7, `mime_guess`, `dirs`, `ruzstd` 0.9 (pure-Rust zstd; transitively present).

### 3.3 Local Run — what it is and what it is not (verified)

Local Run (`rbx_sim`, `rbx_lua::server`, editor glue in `rbx_studio::shell::local_run`) is **the** asset Wavey is built around. Verified properties:

- A server VM and one client VM per local player, each with its own DataModel, **in one process**, with upstream's own replication between them across a simulated link (`rbx_sim::link`: latency, jitter, loss; ordered reliable stream; unreliable remotes). Ordering rules are derived from goldens recorded against a real Roblox server (Upstream claim: ~3,500 goldens, 56 rows still off).
- Fixed 60 Hz frame (`FRAME_HZ`), Roblox's frame order (PreAnimation → Stepped → PreSimulation → physics → PostSimulation → resume waits → Heartbeat → Touched → deferred queue), physics at 240 Hz in four substeps with adaptive stepping fitted to goldens.
- Rapier (`rapier3d-f64` 0.36) physics; Humanoids (R6/R15: walk, jump, climb, seats, swimming, death); terrain collision and water; unions via `rbx_csg`; constraints (Hinge, Prismatic, BallSocket, Rope, Spring, AlignPosition/Orientation, LinearVelocity, AngularVelocity, VectorForce, Torque) and welds.
- Play, Play Here, Run (server only) and Server & Clients (server + 1–8 local players) on Studio's keys; record/replay (`.rbxnrec`, per-frame hash); load tests with scripted bots; Remote Inspector, Leak Finder, MicroProfiler, ScriptProfiler, Network Simulator.
- Game API coverage (Upstream claim): 74% of the members game scripts can reach, measured from the API dump (`docs/research/local-run/COVERAGE.md`).
- Local DataStores/MemoryStore persisted on the machine (modes Kept / Fresh / Live / Off); "Live" talks to Roblox Open Cloud.
- Sound (Vorbis/MP3/WAV/FLAC via `symphonia`), 3D rolloff/panning, WebM video (VP8/VP9/Opus), text-to-speech; runtime GUI with a clean-room core GUI; `EditableMesh`/`EditableImage`.
- Clean-room rules (`docs/research/local-run/PLAN.md`): no proprietary code, no leaked sources, no decompiled engine code, reverse engineering only for observing behavior, MPL-2.0 only as an unmodified crate, no GPL/AGPL in the tree.

**What Local Run is not** (all verified from source/docs; these are Wavey's core new work):

1. **It runs inside the editor process.** The play host — window/surface, input capture, frame presentation, audio *output* (`cpal` 0.15 is a dependency of `rbx_studio`, not of `rbx_sim`), windowing of multiple client tabs, the escape-menu/loading-screen composition — lives in `rbx_studio::shell::local_run` (~8,800 lines across 15 files) and `rbx_studio/src/audio.rs`. `rbx_sim` itself does **not** depend on GPUI, `rbx_studio` or `cpal` (its dev-dependencies include `rbx_viewer` and `rbx_play`).
2. **It is a place player, not a game player.** It loads a Roblox place (`.rbxl/.rbxlx`) and emulates Roblox. It has no concept of a packaged game, a manifest, a pack, a save directory per game, or a runtime version.
3. **It depends on Roblox's network for built-in content.** `rbxasset://` paths (default skybox, textures, fonts, sounds) are resolved from Roblox's CDN (`setup.rbxcdn.com`) and `clientsettings.roblox.com`, with fallbacks that read a local Sober/Roblox install. The texture packs behind every `Enum.Material` are Roblox-published asset ids fetched from Roblox. Avatars, thumbnails, the loading screen's name/creator/icon and `rbxassetid://` models are fetched from Roblox. **A standalone game cannot assume any of these.**
4. **Its multiplayer is simulated in-process.** Server and clients are separate VMs/DOMs but exchange packets across an in-memory simulated link. Remote players (`rbx_sim::remote`, protocol `VERSION = 5`) are a *thin viewer* protocol: the host runs the remote player's client VM and streams its DataModel changes, while the remote editor only displays and sends input. This is not a real client/server split across processes or machines (§19).
5. **Audio clips are fully decoded to memory** (`Clip { samples: Vec<f32> }`); there is no streaming decode.
6. **It is Roblox-flavored by design** (identity via Roblox user ids, Roblox-styled core GUI and loading screen, Roblox API shapes). Wavey keeps the API shapes it needs (§11) but must replace the identity, branding and network behavior.

### 3.4 The upstream capability ledger

Wavey MUST maintain `docs/wavey/CAPABILITY_LEDGER.md`: one row per capability Wavey advertises, with state:

| State | Meaning |
|---|---|
| **Inherited-verified** | Exists upstream; Wavey regression test exists and passes. |
| **Inherited-unverified** | Exists upstream; no Wavey test yet. **Not advertised.** |
| **Modified** | Behavior differs from upstream; Wavey-owned tests. |
| **Wavey-only** | New. |

No feature may appear in Wavey marketing, docs or release notes unless its ledger state is **Inherited-verified**, **Modified** or **Wavey-only** with passing tests. Upstream's `ROADMAP.md` checkmarks are leads, not evidence.

### 3.5 Technology decisions (what stays, what changes)

Do **not** adopt the C++/CMake/Qt/Dear ImGui/Jolt/Diligent/RmlUi/Vulkan-direct stack proposed in earlier Wavey drafts. Those were greenfield options. With a working Rust foundation the cost-benefit is inverted.

| Area | Wavey decision | Why | Revisit only if |
|---|---|---|---|
| Language/build | Rust (1.96+), Cargo workspace | Upstream's. Single toolchain for editor, runtime, CLI. | An audited blocker. |
| Editor UI | GPUI / GPUI Kit (upstream's, with vendored patches) | The editor is ~327k lines of GPUI code. Replacing the toolkit = rewriting the editor. | A specific workflow GPUI cannot support. |
| Renderer | `rbx_viewer` on wgpu 30 | Working, fidelity-tuned, shared by editor, viewer and Local Run. | Measured limits on target hardware. |
| Physics | Rapier (`rapier3d-f64` 0.36) via `rbx_sim` | Integrated with Roblox-style assemblies, constraints, Humanoids and goldens. | Benchmarks show a documented gap not fixable in the integration (§13.5). |
| Scripting | Luau 0.748 via `mlua` | Central to the product; deeply integrated. | — |
| Data model | `rbx_dom::WeakDom` + `rbx_reflection` | Scenes, editor, runtime, plugins, serializers all use it. | A project/build need that cannot be expressed (§5.5). |
| Scene serialization | Roblox binary/XML via `rbx_binary` / `rbx_xml` | Round-trip tested; opens Roblox files; preserves unknown properties. | — |
| In-game UI | Roblox-style GUI objects rendered by `rbx_viewer`'s GUI renderer | Exists; UI Editor exists. | — |
| Plugins | Luau (sandboxed) and WASM (`wasmtime`) under `rbx_permissions` | Exists; safer than native ABI. | — |
| Package container | ZIP64-based `.wavepack` v1 (§8) | Standard, inspectable, library in tree; custom container only if needed. | Measured need for streaming, patching or encryption the ZIP layout cannot serve. |
| Hashing | SHA-256 (`sha2`, in tree) | Already present; universally verifiable. | Benchmarks justify BLAKE3. |
| Signatures | Ed25519 in **minisign** format (`minisign-verify`, in tree) | Upstream already verifies release signatures this way. | — |
| Windowing (Player) | `winit` 0.30 | Already used by `rbx_viewer`'s `rbxview` window. | — |
| Audio output (Player) | `cpal` 0.15 | Already used by the editor. | — |

### 3.6 Target architecture

```
                         ┌─────────────────────────── Wavey Studio (waveystudio) ───────────────────────────┐
 OS file drop ─────────► │ rbx_studio (GPUI)  ── project/asset UI ── Build UI ── Play (in-editor Local Run)  │
                         └──────┬─────────────────────┬───────────────────────┬─────────────────────────────┘
                                │                     │                       │
                        wavey_project           wavey_assets             wavey_build ◄──── wavey_cli (`wavey`)
                        (manifest, scenes)      (asset DB, importers,    (validate, resolve, cook,
                                │                dependency graph)        pack, bundle, verify, smoke-test)
                                │                     │                       │
        ┌───────────────────────┴─────────────────────┴───────┐        wavey_pack (.wavepack read/write/verify)
        │ rbx_dom · rbx_binary · rbx_xml · rbx_reflection     │                  │
        │ rbx_assets (AssetFetcher seam) · rbx_import · rbx_mesh                 │
        └───────────────────────────────────────────────────────────────────────┼─────────────┐
                                                                                │             │
                         ┌──────────────── Wavey Player (waveyplayer) ──────────┴─────────────┴──┐
                         │ wavey_player: winit window · cpal audio · input · save dirs · crash log│
                         │   ├─ wavey_pack (PackFetcher: AssetFetcher over a mounted .wavepack)   │
                         │   ├─ wavey_core_content (bundled replacement for Roblox native content)│
                         │   ├─ rbx_sim (Local Run: Session, Simulation, physics, replication)    │
                         │   ├─ rbx_lua (Luau + Wavey service bindings)                           │
                         │   └─ rbx_viewer (renderer, GUI renderer)                               │
                         │   ✗ no rbx_studio · ✗ no GPUI · ✗ no rbx_cloud/rbx_play/rbx_tc/presence │
                         └─────────────────────────────────────────────────────────────────────────┘
```

Rules:

- The Player MUST NOT link `rbx_studio`, GPUI crates, `rbx_cloud`, `rbx_play`, `rbx_tc`, `rbx_presence`, `rbx_figma`, `rbx_ugc` or any code that contacts Roblox endpoints. `rbx_sim` currently depends on `rbx_cloud` (for the "Live" DataStore mode) and `rbx_net`; the Player build MUST exclude that code through a Cargo feature (e.g. `roblox-live`, default **off** for Wavey) introduced as a small, upstream-offerable change (§24.5). A CI test enforces the rule (§26.4, AC-N04).
- The editor MAY link runtime libraries for playtesting; the Player MUST NOT link the editor.
- Editor UI (GPUI) and runtime game UI (`rbx_viewer` GUI renderer) remain separate systems (§17).
- New Wavey Luau bindings register through existing `rbx_lua` host/hook seams (`rbx_lua::server` hooks, `AssetSource`, `Physics` trait). If a seam is missing, add the smallest one (AUD-06).

### 3.7 Classification of upstream functionality

**Inherited as-is (`[UP]`)** — keep, test, do not rewrite: Roblox file parsing/writing and reflection; the instance model; the editor's Explorer, Properties, Command Bar, undo/redo, dockable layout, gizmos, Align tool, Script Sync (right-click a folder → *Sync with Directory*, two-way sync with plain `.luau` files), script editor with `luau-lsp`, Edit-context debugger (standard/conditional/logpoint breakpoints, stepping, Watch, Call Stack), Animation Editor and Animation Graph, UI Editor, Terrain editor, Asset Manager dock, themes (Default, Light, High contrast, Studio Dark), i18n (`t!()` tables), keyboard shortcuts (including a remappable shortcut store), crash log, recovery/autosave, Local Run runtime and its debugging tools, the renderer, GUI renderer and terrain, offline gate, permissions, Luau/WASM plugin hosts, `rbx_audit`, record/replay, load-test bots, benchmark harness, release/updater/installer machinery (as a pattern).

**Needs adaptation (`[ADAPT]`):** Local Run → Player host; `rbx_assets` resolution → project/pack resolution; native-content resolution → Wavey Core Content; identity/avatars/loading screen/core GUI → Wavey-neutral; DataStore persistence location; luau-lsp type definitions (currently downloaded from the network at run time) → bundled and generated; Asset Manager (place-centric) → project-centric; "Insert from File" and OS drop (currently `.rbxm/.rbxmx`) → universal import; Pre-publish check → Build preflight; offline probe target (currently Roblox's API front door) → none; updater → opt-in with Wavey's feed; installer/packaging templates → Wavey identity; templates on Home.

**Wavey must add (`[NEW]`):** Project manifest and project lifecycle; asset database with stable GUIDs and sidecar metadata; universal import and raw data assets; importer framework; Core Content pack; `.wavepack` and the Player's pack loader; Wavey Player; Build pipeline, profiles, CLI, report, smoke test; `Wavey` Luau service (Assets, Data, Save, Game, Window, Settings, FileDialog); Wavey API coverage matrix and generated type definitions; real server/client networking and dedicated server mode (post-R1); optional signing/encryption tooling; plugin extension points for importers and build steps; migration report.

**Must be removed or isolated (`[REMOVE]`):** Roblox account/Open Cloud login and publishing as part of the default workflow; Roblox Creator Store/Toolbox and "Popular plugins" catalog; native Team Create (`rbx_tc`) **including the vendored `rustls` patch that sends Roblox's private ClientHello extensions** (§24.7); Team Presence's Cloudflare relay and tunnel; legacy Sober/Roséline "real client" Play and its bundled helpers; bundling of GPL/LGPL helper programs (`slirp4netns`); Discord presence; Roblox-hosted avatar/thumbnail/loading-screen fetches; automatic network fetch of `rbxasset://` / `rbxassetid://` content; the daily Roblox API-dump sync as a *runtime* concern; any telemetry-like pings (the offline probe).

---

## 4. Branding and editor experience

### 4.1 Product identity `[ADAPT]`

| Item | Requirement |
|---|---|
| Names | Product **Wavey**; editor **Wavey Studio**; runtime **Wavey Player**; package **`.wavepack`**; CLI **`wavey`**. |
| Binaries | `waveystudio`, `waveyplayer`, `wavey`. Upstream's `rbxdump`, `rbxlua`, `rbxaudit`, `rbxview`, `rbxcloud` remain available as developer tools, renamed only if packaging demands it. |
| Assets | New logo, app icons (`.ico`, `.icns`, PNG set), installer art, About page, splash. Upstream's `assets/icons/brand/rbxnative-logo.svg` and name MUST NOT be reused as Wavey branding (the MIT license does not grant trademark/logo rights; §24.6). |
| Window titles, About, credits | Wavey identity plus a visible, permanent "Based on rbx-native by chteau (MIT)" attribution and third-party credits (§24.2). |
| Strings | Branding strings changed through a **Wavey locale override layer** over upstream's `t!()` i18n tables, not by editing every upstream string in place (reduces merge conflicts). |
| Repo-wide audit | Before renaming, grep for `rbx-native`, `RbxNative`, `rbxnative`, `rbxstudio`, `chteau`, `roblox` and categorize each hit (keep / rebrand / remove). Attribution hits are kept. |
| File associations | Register `wavey.project.json` (project) and `.wavepack` (pack, Player only). Upstream place files (`.rbxl` etc.) association is NOT registered by default. |
| Distinction | Wavey MUST NOT use Roblox logos, imply endorsement, or use "Roblox" in its product names. Compatibility may be described factually ("opens Roblox-format files") with a non-affiliation notice. |

### 4.2 Product mode (the "Wavey profile") `[NEW]`

Because upstream is one large editor, Wavey introduces a single **product profile** switch evaluated at startup (`wavey` | `compat`), read from build configuration and not user-editable in release builds of Wavey:

- `wavey` profile (default, the only profile shipped in Wavey releases): Roblox-service surfaces hidden or disabled; **all Roblox hostnames blocked at the `rbx_net` gate**; native-content resolution uses Wavey Core Content only; identity is a local profile; offline-first UX.
- `compat` profile (developer/debug, not shipped): behaves like upstream, for conformance tests that compare against Roblox-recorded goldens and for the migration tooling when the user explicitly opts in to a Roblox online action (§22.4).

Runtime gating through one central profile is chosen over wholesale compile-time removal **for the first release** because rbx_studio is a single 327k-line crate in which Roblox services are woven through menus, ribbon, commands and docks; deleting them physically would create permanent merge conflicts with a fast-moving upstream. Compile-time feature gating is introduced incrementally (§24.5, D-04).

### 4.3 Network policy gate `[ADAPT]`

Upstream routes outside HTTP requests through `rbx_net` (verified: "one gate every web request goes through"). Wavey turns this single choke point into a **policy**:

1. A deny-by-default allowlist. In the `wavey` profile the allowlist is empty unless the user enables a specific optional feature (update check, creator-selected hosts for game HTTP, optional services). Roblox hostnames (`*.roblox.com`, `*.rbxcdn.com`, `*.robloxlabs.com` and equivalents) are explicitly denied in the `wavey` profile.
2. **Remove the offline probe's target.** Upstream probes `https://apis.roblox.com/` at startup, every 120 s online and every 15 s offline. Wavey MUST remove this probe; connectivity is only inferred from the failure of a user-initiated request.
3. A **CI check** that fails if any crate in the Studio/Player dependency graph constructs an HTTP client outside `rbx_net` (grep for direct `ureq`/`reqwest`/`tungstenite`/socket use outside an allowlisted set) (§26.4).
4. The Studio status bar shows a network indicator; Settings › Privacy › Network lists every host any enabled feature may contact and every request made this session, with the ability to block each.

### 4.4 Editor experience: what Studio MUST provide

Wavey Studio MUST present a coherent, complete authoring experience. Most of it is `[UP]`; the table states what changes.

| Area | State | Requirements / changes |
|---|---|---|
| 3D viewport & camera | `[UP]` | Free-flight camera, orbit/pan/zoom, orthographic camera, focus on selection, quality levels, wireframe/debug views as upstream. |
| Explorer / hierarchy | `[UP]` | Studio-style service order, drag/drop reparenting, search/filter, multi-select, Expand/Collapse All. |
| Properties inspector | `[UP]` | Reflection-driven (from `rbx_reflection`), categories, search, attribute editor, color/BrickColor pickers. Wavey adds editors for asset properties that open the asset picker (§7.6). |
| Object creation | `[UP]` | Insert Object, Insert from File, templates. Wavey filters the Insert menu to classes the runtime supports (§11.4). |
| Transform tools & gizmos | `[UP]` | Select/Move/Scale/Rotate, local/world space, Geometric and Physical dragger modes, snapping, Align tool, pivot editing. |
| Selection | `[UP]` | Multi-select, selection history. |
| Materials | `[UP]`/`[ADAPT]` | Material property editing (`Enum.Material`, `MaterialVariant`, `SurfaceAppearance`); built-in material textures come from Core Content (§14.2). |
| Lighting & cameras | `[UP]` | `Lighting`, `Sky`, post effects as in §14; `Camera` editing. |
| Physics config | `[UP]` | Anchoring, collision groups (`PhysicsService`), constraints/attachment/weld tools, physical properties, material physics table. |
| Terrain | `[UP]` | Voxel smooth terrain editor, water, grass. |
| Animation editing | `[UP]` | Animation Editor (KeyframeSequence), Animation Graph, auto-rigger. |
| Audio | `[UP]`/`[NEW]` | Sound preview exists; Wavey adds an asset audio preview (waveform, loop, trim metadata is secondary). |
| UI creation | `[UP]` | UI Editor. |
| Script editor | `[UP]` | Syntax highlighting, completion, hover, go-to-definition, Script Analysis (via `luau-lsp`), folding, find-in-place. **`[ADAPT]`: type definitions and docs bundled/generated offline** (§11.6). |
| Debugging | `[UP]` | Edit-context debugger; Local Run Remote Inspector, Leak Finder, MicroProfiler, ScriptProfiler; Output with context filtering. |
| Undo/redo | `[UP]` | History; transaction semantics as upstream. Wavey MUST route asset-database operations (import, replace, rename) through the same undo system where reversible, and clearly label operations that are not undoable (deleting files from disk goes to the OS trash/`.wavey/trash`, never hard-deleted). |
| Save/load | `[ADAPT]` | Project-centric (§5). Atomic writes; autosave and crash recovery as upstream's `recovery`/`save`. |
| Docking & layouts | `[UP]` | Dockable panels, drag rearrange, layout presets, reset to default. Wavey adds default layouts: *Build*, *Scripting*, *Animation*, *UI*. |
| Themes & settings | `[UP]`/`[ADAPT]` | Upstream themes system (`THEMES.md`, manifest tokens, icon packs). Wavey ships a Wavey theme as default; Studio Dark kept as an option. |
| Shortcuts | `[UP]` | Studio keys (F5/F8/F7/Shift+F5) and a remappable shortcut store. Wavey adds Build (Ctrl+B) and *Build and Run* (Ctrl+Shift+B) defaults. |
| Playtesting | `[UP]` | Play, Play Here, Run, Server & Clients (1–8 local players) in detachable tabs. Wavey adds **Play Build** (§10.9): launch the most recent Game Build in the Player. |
| Profiling | `[UP]` | See §25. |
| Plugins | `[UP]` | See §21. |

### 4.5 New Studio surfaces `[NEW]`

1. **Home**: New Project (templates), Open Project, Recent Projects, **no sign-in, no "My Games"**. Upstream's Home (templates + recent places) is adapted.
2. **Project panel** (in the Asset Manager dock): the project's `assets/` tree on disk with import status badges, drop targets and context menus (§6.4, §7.6).
3. **Import dialog / queue** with progress, cancel, per-item results (§6.5).
4. **Build panel and Build menu**: profile selector, *Build*, *Build and Run*, *Clean*, *Open Output Folder*, *Verify Build*, build report viewer with click-to-navigate to offending asset/script/instance (§10.8).
5. **Project Settings** (backed by `wavey.project.json`): identity, versions, entry scene, build profiles, capabilities, icons, import defaults, asset roots.
6. **Privacy & Network settings** (§4.3, §23.7).
7. **Compatibility report viewer** for opened Roblox content (§22.3).

---
## 5. Project model and file structure

### 5.1 Design goals

A Wavey **project** is a normal folder on disk that: is understandable without Wavey; works with Git and backups; contains the creator's original source files; has a small human-readable manifest; contains scenes in an existing, round-trip-tested format; never stores absolute or machine-specific paths; and never stores secrets.

Upstream today is **place-centric** (open a `.rbxl`/`.rbxlx`, edit, save). Verified: the editor has a `documents` module, `save.rs`, `recovery.rs`, Script Sync (a folder ↔ scripts two-way sync) and an Asset Manager dock listing assets a place uses. It has no project manifest, no per-project asset folder and no concept of build profiles. Wavey adds a project layer **above** the place concept; it does not replace it (AUD-11).

### 5.2 Directory layout `[NEW]`

```text
MyGame/
├── wavey.project.json            # project manifest (required) — §5.4
├── scenes/                       # scenes: Roblox-format DataModel files
│   ├── Main.rbxl                 #   (.rbxl binary or .rbxlx XML — §5.5, D-03)
│   └── Level2.rbxl
├── assets/                       # imported source files, organized by the creator, any depth
│   ├── models/
│   │   ├── ship.glb
│   │   └── ship.glb.wavemeta     #   sidecar: GUID + import settings (§7.2)
│   ├── textures/
│   ├── audio/
│   ├── fonts/
│   └── misc/
├── data/                         # conventional home for arbitrary data files (same rules as assets/)
├── src/                          # OPTIONAL: Script Sync directory (plain .luau files) — §5.6
├── packages/                     # reserved for future package dependencies (§21.5)
├── build/                        # build outputs and reports (ignored by VCS)
├── .wavey/                       # generated state, safe to delete (ignored by VCS)
│   ├── cache/                    #   cooked/imported runtime payloads, thumbnails, content-addressed
│   ├── import-db/                #   asset database index and dependency graph cache
│   ├── editor/                   #   layout, breakpoints, open tabs, per-user UI state
│   ├── local-links.json          #   machine-specific linked-file paths (never committed)
│   ├── backups/                  #   automatic backups before migrations and bulk operations
│   └── trash/                    #   deleted assets awaiting purge
├── .gitignore                    # generated at project creation: build/, .wavey/
└── README.md                     # optional
```

Rules:

1. **`assets/` and `data/` are asset roots.** The manifest's `assetRoots` lists them; additional roots MAY be added (project-relative only). The asset database indexes everything under every asset root.
2. **Folder structure is preserved** exactly as the creator arranges it, including empty folders. Wavey never flattens, renames or reorganizes imported files except to resolve name collisions (§6.6) or to sanitize names illegal on the host OS (§6.6).
3. **`.wavey/` is derived state.** Deleting it MUST be safe: Studio rebuilds it (reimport from sources, re-index). It MUST NOT contain the only copy of anything the creator authored. (Exception: `editor/` per-user UI state; losing it only resets layout.)
4. **Everything committed** to VCS is: `wavey.project.json`, `scenes/`, `assets/` (including `*.wavemeta`), `data/`, `src/`, `packages/` lockfile (when introduced).
5. **No absolute paths and no secrets** in committed files. Signing keys and encryption keys never live in the project (§23.5).
6. **Paths are POSIX-style (`/`) in all manifests and databases**, case-sensitive in meaning, normalized to Unicode NFC. Two assets whose paths differ only by case are a *collision error* regardless of the host filesystem (so projects are portable between case-sensitive and case-insensitive systems).

### 5.3 Project lifecycle `[NEW]`

| Operation | Behavior |
|---|---|
| **New Project** | Choose template (§5.8), name, location. Creates the layout above, a `Main` scene, a generated `gameId` (§5.4), `.gitignore`. Optionally `git init` if Git is on `PATH` (never required). |
| **Open Project** | Select a folder containing `wavey.project.json` (or the manifest file). Studio loads the manifest, scans asset roots, reconciles the asset database (§7.3), opens the entry scene. **Opening a project NEVER executes project scripts or plugins** (Edit mode never runs game scripts; plugins load per §21.3). |
| **Open Roblox file** | Opening a bare `.rbxl/.rbxlx/.rbxm/.rbxmx` outside a project opens it in *compat mode* (upstream behavior). *Import into project* (§22) creates a project from it. |
| **Save** | Saves the open scene(s) atomically (write to temp in the same directory, flush, rename) and the manifest if changed. Autosave and crash recovery per upstream (`recovery`). |
| **Save As / Duplicate Project** | Copies the project folder (excluding `.wavey/cache`, `build/`); preserves GUIDs (a duplicate is a fork; GUIDs are only unique within a project lineage, which is fine because packs are self-contained). |
| **Rename asset / move / delete** | Performed through Studio's file operations so the `.wavemeta` moves with its file and references stay valid (GUID-based). Deleting an asset referenced by scenes warns and lists referrers; deleted files go to `.wavey/trash` (restorable) then to the OS trash on purge. |
| **External edits** | A file watcher (`notify`, in tree) detects add/change/remove under asset roots while Studio runs; changes trigger (re)import (§6.8). On open, a full reconcile catches changes made while Studio was closed. |
| **Project upgrade** | Opening a project whose `formatVersion` is older triggers an automatic, backed-up migration (`.wavey/backups/<timestamp>/`); a newer `formatVersion` than Studio supports opens read-only with an explanation (never silently downgrades). |
| **Close** | Persists editor state; no network activity. |

### 5.4 Project manifest `wavey.project.json` `[NEW]`

Human-readable JSON (UTF-8, no BOM, stable key order, 2-space indent so diffs are clean). Only data that cannot be derived from scenes belongs here.

```jsonc
{
  "format": "wavey.project",
  "formatVersion": 1,
  "projectId": "b7a3c1e0-5d2f-4c11-9a8e-3f0d6a9c7e21",   // UUIDv4, generated locally on creation
  "name": "My Game",
  "gameId": "com.example.mygame",                         // reverse-DNS style; names the save directory; MUST be stable once shipped
  "version": "0.1.0",                                     // game version (SemVer) shown in builds and Wavey.Game.Info
  "engine": {
    "minStudio": "0.1.0",                                 // oldest Studio able to open this project
    "runtimeApiLevel": 1                                  // Wavey runtime API level the project targets (§11.5, §10.10)
  },
  "entryScene": "scenes/Main.rbxl",
  "scenes": ["scenes/Main.rbxl", "scenes/Level2.rbxl"],    // scenes included in builds by default
  "assetRoots": ["assets", "data"],
  "scriptSync": { "enabled": false, "directory": "src" },
  "identity": {
    "title": "My Game",
    "publisher": "Example Studio",
    "description": "",
    "icon": "assets/branding/icon.png",                   // asset path; must be a project asset
    "license": "",                                        // free text or SPDX id for the game's own license; shipped in the build's notices
    "website": ""
  },
  "capabilities": {                                       // declared runtime permissions (§23.3); everything not listed is denied
    "network": { "http": [], "multiplayer": false },
    "fs": { "userPickedFiles": false }
  },
  "importDefaults": { "texture": {}, "mesh": {}, "audio": {} },
  "robloxAssets": { "policy": "error" },                  // error | warn-omit — how builds treat rbxassetid:// references (D-09, §10.4)
  "builds": {
    "development": { /* §10.3 profile object */ },
    "release": { /* … */ }
  }
}
```

Rules: unknown top-level keys MUST be preserved on save (forward compatibility). `projectId` and `gameId` MUST NOT change on Save As. Changing `gameId` after release orphans players' saves; Studio warns and requires confirmation, and records the previous id in `previousGameIds` so a build can migrate saves (§20.5).

### 5.5 Scenes and the DataModel decision `[ADAPT]`

**Decision (D-03):** a **scene** is a standard Roblox-format DataModel file — binary (`.rbxl`, default) or XML (`.rbxlx`, selectable per project for VCS-friendliness) — read and written by upstream's `rbx_binary` / `rbx_xml` into `rbx_dom::WeakDom`.

Why: (1) it is the format the entire editor, runtime, plugin hosts and migration path already use; (2) it is round-trip tested upstream on real files and preserves unknown properties (`Variant::Unknown`); (3) it keeps Roblox migration trivial; (4) inventing a Wavey scene format would require re-implementing serialization for ~950 reflected classes, a second reflection-driven serializer and a second editor save path, with no user-visible benefit. A Wavey-specific format is justified only by a future requirement the Roblox formats cannot represent (none identified).

Consequences:

- Scenes reference assets through `Content` properties (`Content::Uri(String)`), so Wavey needs a **project asset URI scheme** (§7.4): `wavey://<guid>`.
- Wavey-specific data that must live *in* a scene (rare) uses **Attributes** or a documented `Folder` with a reserved name (e.g. `__Wavey`), never new serialized classes, until the reflection overlay can host Wavey classes (AUD-07). Project-level settings live in the manifest instead.
- Scenes are binary by default for size and speed; XML is offered because it diffs and merges more readably. Studio provides a *Convert scene format* command. Wavey SHOULD ship `rbxmerge` (upstream tool) integration so structured merges of scenes are possible.

### 5.6 Scripts in a project `[ADAPT]`

**Decision (D-06):** the scene is the single source of truth for scripts (`Script.Source` is stored in the DataModel). Upstream's **Script Sync** is offered as an *opt-in mirror*: when enabled for a folder, scripts are mirrored two-way to `.luau` files in `src/` (or a chosen directory) and **the mirror is authoritative while sync is active**, exactly as upstream behaves. Rationale: keeping two competing sources of truth at all times is forbidden by P10; Script Sync already solves the "edit in an external editor/Git" workflow. A future "source-on-disk mode" where scenes elide script sources is *secondary* (§27.4).

Script file naming under Script Sync follows upstream's existing convention (AUD-11); Wavey MUST NOT introduce a second convention.

### 5.7 Multiple scenes `[NEW]`

A game may have several scenes (levels, menus). Builds include scenes listed in `scenes` plus any scene referenced by a script through `Wavey.Game:LoadSceneAsync(name)` string literals (build analyzer, §10.4) plus explicit includes. At runtime `Wavey.Game:LoadSceneAsync` replaces the DataModel (server and clients) using upstream's teleport/place-reload machinery (verified: Local Run keeps "the place files a teleport may reload into"; AUD-13). Players, local profile and `Wavey.Save` state persist across scene loads; DataModel state does not.

### 5.8 Templates `[ADAPT]`

Upstream's Home templates (`place_templates.rs`) are adapted. Wavey ships at least: **Baseplate**, **Third-person character sandbox**, **Obstacle course**, **UI menu + HUD sample**, **Save/Load sample**, **Raw data sample** (reads an imported CSV and a binary file), and (after M7) **Multiplayer sample**. Templates are Wavey-authored or CC0 and MUST render and run with **zero blocked Roblox network fetches** (§14.2, AC-N03).

### 5.9 Persistence of editor state

Layouts, open tabs, breakpoints, selections and Output filters are per-user and stored in `.wavey/editor/` (project-scoped) and the user config directory (global). They are never required to open or build a project.

---

## 6. Universal file import

### 6.1 Requirement

Wavey MUST let a user bring **any file** from their computer into a project without first moving it into a special folder, and MUST be honest about the difference between **accepting** a file (always) and **understanding** it (only with a real importer).

The user MUST be able to:

- Drag files from the OS file manager into Wavey Studio.
- Select multiple files, and drop whole folders (recursively).
- Preserve folder structure.
- Drop onto a specific project folder in the Project panel (or onto the Explorer/viewport for placeable types).
- Replace an existing asset (keeping its identity).
- Reimport a modified file.
- Import files with unknown extensions, or no extension.
- Import files Wavey does not understand.

### 6.2 The accept/understand rule

| Situation | Behavior |
|---|---|
| Known format with an importer | Detect → copy → inspect → import (convert/optimize) → register typed asset (+ sub-assets). Preview available. |
| Known family, unsupported variant | Accept, register as raw data, warn: "recognized as *X* but this variant isn't supported." Offer "convert to supported format" only if a real converter exists. |
| Unknown or unrecognized | Accept, **preserve byte-for-byte**, register as a **raw data asset** (generic binary), readable at runtime through `Wavey.Data` (§11.7). Never reject for being unknown. |
| Corrupt/unparseable known file | Accept, register as raw data with `status: import_failed` and the error. The file is never lost or deleted. |

Wavey MUST NOT claim automatic conversion for formats it cannot interpret.

### 6.3 File detection `[ADAPT]`/`[NEW]`

Detection is layered, in this order; the first confident result wins, disagreements are logged:

1. **Magic bytes / signatures.** Upstream's `rbx_assets::sniff` (verified) detects PNG, JPEG, WebP, BMP, TGA, DDS, Roblox `.mesh` (with version), Roblox binary/XML models, OGG, MP3 and WebM. Wavey extends the table (`wavey_assets::detect`) with: GLB (`glTF` magic), glTF (JSON with `"asset"`), FBX (`Kernel` binary header / ASCII header), OBJ (text heuristics), WAV/RIFF, FLAC (`fLaC`), TTF (`0x00010000`/`true`), OTF (`OTTO`), TTC, WOFF/WOFF2, TIFF, GIF, HDR (`#?RADIANCE`), EXR (`0x762f3101`), PSD, SVG (XML root), ZIP, Gzip/Zstd, PDF, plain text (UTF-8/UTF-16 validation), JSON/CSV/XML/TOML/INI heuristics.
2. **Extension** (case-insensitive), including compound extensions (`.tar.gz`).
3. **MIME type** by extension (`mime_guess` is already in the dependency tree) used as metadata only, never as proof of content.
4. **Content heuristics** (text vs binary) for files with unknown extension.

The result is stored in the asset's `.wavemeta` as `detected: { kind, mime, confidence, method }`. A mismatch between extension and signature (e.g. `.png` containing JPEG) is warned about and the **signature wins**.

### 6.4 Drag and drop `[ADAPT]`

Verified: the editor window already accepts OS drops (`on_drop` with GPUI `ExternalPaths` in `rbx_studio/src/shell.rs`, handled by `Shell::drop_files`, today only inserting `.rbxm/.rbxmx` models). Wavey extends the dispatch (AUD-11 verifies platform behavior on X11, Wayland, Windows, macOS):

| Drop target | Behavior |
|---|---|
| **Project panel / Asset Manager folder** | Import into that folder (creating subfolders for dropped directories). |
| **Project panel (empty area / root)** | Import into the asset root's default subfolder for the detected kind (`assets/models`, `assets/textures`, `assets/audio`, `assets/fonts`) — *or* the root of `assets/` if the user's setting "organize by type" is off (default: **off**; preserve what the user dropped). |
| **3D viewport** | Placeable types (static mesh/model, image as Decal/Texture on the surface under the cursor, sound as a Sound in the part under the cursor): import then place at the drop point. Others import only. |
| **Explorer, on an Instance** | Context-sensitive: an image onto a `Part` offers "Apply as Texture/Decal/SurfaceAppearance.ColorMap"; a sound onto a part creates a `Sound`; a `.luau` file creates a script; mesh onto `MeshPart` sets `MeshId`. Otherwise import only. |
| **Script editor** | `.luau/.lua/.txt` insert as a new script or text. |
| **Window elsewhere** | Opens the Import dialog (§6.5). |
| **No project open** | Prompt to create a project or open the file in compat mode (Roblox formats). |

`Insert from File…` and `File › Import…` (file chooser) MUST offer the identical pipeline for platforms where drag-and-drop is unreliable (e.g. Wayland, sandboxed Flatpak).

### 6.5 Import dialog, progress, cancellation, errors `[NEW]`

- **Two-phase import.** *Phase 1 (fast, mandatory):* copy each file into the project (temp file in the destination directory, flush, atomic rename), compute SHA-256, detect type, create/update `.wavemeta`. After phase 1 **every dropped file already exists in the project as at least a raw data asset.** *Phase 2 (async, per importer):* typed import producing generated sub-assets and runtime payloads.
- **Never blocks the UI thread.** Phase 2 runs on a worker pool; Studio stays interactive.
- **Progress:** per-file and aggregate (bytes and item counts), current stage name, ETA best-effort.
- **Cancellation:** *Cancel* stops pending items and asks importers to stop at the next checkpoint. Files already copied stay in the project as raw assets (`status: pending_import`) with a *Resume import* action; nothing is deleted.
- **Error recovery:** an importer error, panic (caught at the importer boundary) or timeout marks that asset `import_failed` with a message and keeps the raw file; the batch continues. A summary lists successes, warnings and failures with *Retry*, *Import as raw data*, *Show in folder*.
- **Batch options:** import settings preset per kind; "apply to all"; "skip duplicates"; "replace existing".

### 6.6 Names, paths, duplicates, collisions `[NEW]`

- **Sanitization:** names illegal on the host OS (reserved Windows device names `CON`, `NUL`, `COM1`…; trailing dots/spaces; `<>:"|?*`) are rewritten deterministically and the original name is recorded in `.wavemeta.originalName`. Upstream already has a hardened path sanitizer for `rbxasset://` paths (refuses `..`, `\`, `:`, drive prefixes, device names — verified in `rbx_assets`); reuse its rules.
- **Collisions** (same destination name, or names differing only by case): prompt per item with *Replace (keep identity)*, *Keep both (auto-suffix ` (2)`)*, *Skip*; "apply to all".
- **Duplicate detection:** by SHA-256 of the source bytes across the project. A duplicate prompts: *Reference existing asset*, *Import anyway (copy)*, *Skip*. Duplicate *content* is deduplicated in the cooked payload store and in packs regardless (§8.5).
- **Recursive folders:** traverse depth-first, stable (sorted) order; **do not follow symlinks** that leave the dropped folder unless the user opts in; detect symlink cycles; skip OS junk (`.DS_Store`, `Thumbs.db`, `desktop.ini`) by default (configurable ignore list); respect no `.gitignore`.
- **Large files:** no hard size cap. Above a configurable threshold (default 512 MiB) Studio asks whether to *copy into the project* or *link externally*. An external link records a machine-specific path only in `.wavey/local-links.json` (never committed) and builds that need it fail with a clear message on machines lacking the file. Default is always copy.
- **Free disk space** is checked before copying; failure is reported before any partial state is created.

### 6.7 Importer framework `[NEW]`

An **importer** converts one source file into zero or more **assets**. Behavior contract (Rust trait names *illustrative*):

```rust
pub trait AssetImporter: Send + Sync {
    fn id(&self) -> &'static str;                 // "wavey.importer.gltf"
    fn version(&self) -> u32;                     // bump on any output change; forces reimport
    fn extensions(&self) -> &'static [&'static str];
    fn detect(&self, probe: &FileProbe) -> Confidence;            // from magic bytes + extension
    fn default_settings(&self) -> ImportSettings;                 // JSON-serializable, shown in UI
    fn import(&self, ctx: &mut ImportContext) -> Result<ImportOutput, ImportError>;
}
// ImportContext gives: read-only source bytes/stream, settings, progress/cancel token,
//   a writer for runtime payloads (content-addressed), a diagnostics sink, a deterministic RNG-free clock.
// ImportOutput: main asset + sub-assets (key, kind, payload ref, dependencies) + warnings.
```

Requirements:

1. **Deterministic**: same source bytes + settings + importer version ⇒ identical output payload bytes (so packs are reproducible).
2. **Non-destructive**: never modifies the source file.
3. **Bounded**: enforce memory, decoded-size, decompression-ratio and time limits (§23.4). Parser panics are caught at the importer boundary and reported as `import_failed`.
4. **Pure of the network**: importers MUST NOT perform network I/O.
5. **Stable sub-asset identity**: sub-asset GUID = UUIDv5(namespace = parent GUID, name = stable sub-asset key such as `mesh:Hull`, `material:Wood`, `anim:Run`). Reimport therefore keeps references valid when the key persists.
6. **Registered via a registry** consulted by detection order and priority; user can override which importer handles an extension per project.
7. **Extensible**: built-in importers use the trait directly; third-party importers arrive through the plugin system (§21.4) in M8 and the same contract (via a WASM host API with permission `import.provide`).

### 6.8 Reimport and replace `[NEW]`

- **Detect change:** file watcher + on-open reconcile compare SHA-256 against `.wavemeta.source.sha256`.
- **Reimport:** re-run the importer with the stored settings; GUIDs of the main asset and of sub-assets whose keys persist are preserved; scenes referencing them update automatically. Removed sub-assets become **missing references** shown in diagnostics (never silently deleted). A *reimport diff* (new/changed/removed sub-assets, warnings) is shown.
- **Replace…** swaps the source file but keeps the GUID and settings (e.g. replace a placeholder texture).
- **Settings change** (e.g. mesh scale) triggers reimport of that asset.
- **Importer version bump** marks affected assets *stale*; Studio offers *Reimport stale assets*; builds always reimport stale assets automatically.
- **In-play hot reload** of changed textures/meshes/sounds is secondary (§11.10).

### 6.9 Format support matrix

| Category | Format(s) | R1 behavior | Runtime representation | State |
|---|---|---|---|---|
| **Any file** | (unknown / any) | Raw data asset, byte-for-byte | Raw bytes via `Wavey.Data` | `[NEW]` — **R1** |
| **Text/config/data** | `.txt .json .csv .tsv .xml .toml .ini .cfg .md .yaml` | Data asset flagged `text` (UTF-8 validated; BOM preserved) | Raw bytes / string via `Wavey.Data` | `[NEW]` — **R1** |
| **Luau scripts** | `.luau .lua` | Offered as *script asset*; *Create Script from file*; Script Sync interplay | Script instance in scene | `[ADAPT]` — **R1** |
| **Images** | PNG, JPEG, WebP, BMP, TGA, DDS | Typed *texture* asset; dimensions/alpha recorded | Decoded by upstream paths (`rbx_assets::decode_image`, DDS) | `[UP]`/`[ADAPT]` — **R1** |
| | TIFF, GIF (first frame), (HDR/EXR as data) | Convert to PNG payload via `image` crate if the needed codec feature is enabled; otherwise raw data with explanation. HDR/EXR are accepted as *texture (HDR)* and kept source-preserved; they have **no runtime use until the environment-lighting feature** (§14.2) | PNG payload / source bytes | `[NEW]` — **R1** (TIFF/GIF), secondary (HDR use) |
| **Audio** | WAV, MP3, OGG (Vorbis), FLAC | Typed *audio* asset; duration, channels, sample rate recorded; waveform preview | Source bytes decoded by `symphonia` at load (§16) | `[UP]` — **R1** |
| | Opus, AAC/M4A, WMA, others | Raw data (decoders not enabled). `symphonia` supports more codecs; enabling them is a secondary item | — | secondary |
| **Fonts** | TTF, OTF | Typed *font* asset → generated font-family descriptor so `Font` properties can reference it | Face bytes + family descriptor (§17.5) | `[ADAPT]` — **R1** |
| **3D static** | glTF, GLB, OBJ, FBX | Typed *model* asset: mesh sub-assets (geometry), material sub-assets (`SurfaceAppearance` data), texture sub-assets, and a *prefab* (a Model of MeshParts) | Mesh payload (§7.5) consumed by the renderer | `[ADAPT]` — **R1** (static geometry+materials). Uses upstream's geometry readers in `rbx_import` |
| **3D skeletal/animation** | glTF/GLB skins and animations, FBX, BVH | Accepted. Skeleton/animation conversion is **secondary** (§15.3). Until then the file is preserved as raw data and static geometry is imported if possible | — | secondary |
| **Roblox formats** | `.rbxm .rbxmx` | *Model asset* (insertable; scripts/assets handled by migration rules §22) | Model payload | `[UP]` — **R1** |
| | `.rbxl .rbxlx` | Offered: *Import as scene* / *Open as project*. Never auto-imported as a plain asset without asking | Scene | `[UP]` — **R1** |
| | `.mesh` (Roblox) | Typed *mesh* asset (parsed by `rbx_mesh`) | Roblox `.mesh` bytes | `[UP]` — **R1** |
| **Video** | WebM (VP8/VP9/Opus) | Typed *video* asset; plays through `VideoFrame` (upstream) | Source bytes | `[UP]` — secondary (**R2**) |
| | MP4/MOV/AVI | Raw data | — | long-term |
| **Vector** | SVG | Raw data in R1; rasterize-at-import is secondary | — | secondary |
| **Archives/documents** | ZIP, PDF, PSD, … | Raw data | — | — |

### 6.10 Previews `[NEW]`/`[ADAPT]`

Typed assets provide previews in the Project panel and a details pane: image (zoom, channels), audio (waveform, play, stop; upstream has a sound preview), 3D model (orbit view using `rbx_viewer`'s headless renderer), font (specimen text), text/data (monospace viewer, truncated for huge files), raw binary (size, SHA-256, detected type, optional hex dump of the first N KiB). Preview generation MUST be async, cached under `.wavey/cache/thumbs/`, and MUST NOT run importers' heavy paths on the UI thread.

---

## 7. Asset management and processing

### 7.1 Lifecycle

```
 Import ─► Identify ─► Preserve source ─► Process ─► Generate runtime ─► Reference ─► Package ─► Load at runtime
 (drop)    (detect)    (copy + hash +     (importer:   representation      (scenes,     (Build:    (Player: mount pack,
                        .wavemeta)         convert,     (content-addressed   scripts,     resolve,   resolve wavey://,
                                           optimize)    payload in cache)    materials)   cook, pack) decode, cache)
```

### 7.2 Asset classes `[NEW]`

| Class | Definition | Lives in | Shipped in builds? |
|---|---|---|---|
| **Source file** | The creator's original file, preserved byte-for-byte. | `assets/…` | Only if flagged `exposeSource` (typed assets) or if it *is* the runtime form (raw/data assets, direct-format images/audio). |
| **Imported asset** | A database record for a source file: GUID, kind, importer id+version, settings, detected type, status. | `.wavemeta` + `.wavey/import-db` | Its runtime payload(s), if referenced or included. |
| **Generated asset (sub-asset)** | Produced by an importer from one source (a mesh from a glTF, a material, a texture, a prefab, an animation). Not independently editable; follows its parent. | derived; keyed `parent GUID + key` | If referenced. |
| **Optimized runtime resource** | The cooked payload: what the Player loads (possibly the source bytes themselves when already optimal). | `.wavey/cache/payloads/<sha256>` then pack | Yes. |
| **Arbitrary binary data** | Any file with no importer. | `assets/`, `data/` | If referenced by a script through a literal path, explicitly included, or in an always-include folder. |
| **Editor-only resource** | Thumbnails, import caches, PSD/Blender sources, notes. | `.wavey/`, or assets with `include: never` | Never. |
| **Runtime dependency** | A directed edge from an asset/instance/script to an asset it needs. | dependency graph | Drives inclusion. |

### 7.3 Asset database `[NEW]`

`wavey_assets` maintains an in-memory database persisted to `.wavey/import-db/`:

- **Authoritative data is on disk** in `.wavemeta` sidecars (committed). The database is a cache; deleting `.wavey/` rebuilds it by scanning asset roots and reading sidecars.
- **Reconcile on open** (and via watcher): detect new files (create sidecar, import), changed files (stale → reimport), removed files (mark missing; keep sidecar until the user confirms), moved files (a sidecar moved with its file preserves the GUID; a lone file whose SHA-256 matches a missing record is offered as *"moved or renamed?"*).
- **Orphan sidecars** (sidecar without its file) are reported, never auto-deleted.
- **GUID collisions** (two sidecars with the same GUID, e.g. after a bad merge or manual copy) are detected and one is re-GUIDed with a warning and a reference-fix prompt.

`.wavemeta` (JSON, stable key order; committed):

```jsonc
{
  "format": "wavey.assetmeta", "formatVersion": 1,
  "guid": "6f1d7c2a-3b9e-4a52-8d07-1c4e9b3a5f10",
  "originalName": "ship.glb",                     // only present if sanitized/renamed
  "detected": { "kind": "model.gltf", "mime": "model/gltf-binary", "method": "magic", "confidence": "high" },
  "source": { "sha256": "…", "size": 1048576 },   // no mtime (avoids VCS churn)
  "importer": { "id": "wavey.importer.gltf", "version": 3 },
  "settings": { "scale": 1.0, "upAxis": "Y", "generateCollision": "hull" },
  "subAssets": [ { "key": "mesh:Hull", "guid": "…" }, { "key": "prefab:Root", "guid": "…" } ],
  "include": "auto",                              // auto | always | never
  "exposeSource": false,                          // true: ship the original bytes and let Wavey.Data read them
  "tags": [],
  "status": "ok"                                  // ok | stale | pending_import | import_failed | missing
}
```

### 7.4 Asset identity and references `[NEW]`

- **Stable identifier:** a UUID (v4, random at first import), stored in `.wavemeta`. It survives rename, move, reimport and replace.
- **Reference URI in scenes:** `wavey://<guid>` — a legal value for any `Content` property (`MeshId`, `TextureID`, `SoundId`, `AnimationId`, `Image`, `SurfaceAppearance` maps, `Font` family, …). It is stored as an ordinary `Content::Uri` string, so scenes remain valid Roblox-format files (D-07).
- **Sub-asset reference:** `wavey://<parent-guid>/<key>` for generated assets (e.g. `wavey://6f1d…/mesh:Hull`), or directly the sub-asset's own GUID. Editors insert the form that stays stable on reimport.
- **Path aliases for scripts:** project-relative paths (`"assets/audio/jump.wav"`) are accepted by the `Wavey.Assets` API and resolved through the path table in the manifest at runtime (§8.4). The build analyzer rewrites statically analyzable literals to GUIDs only for validation, not by editing the script.
- **Roblox references** (`rbxassetid://`, `rbxasset://`, `rbxthumb://`) keep working in Studio when the user has chosen to allow Roblox compatibility fetches; in a Game Build they are handled by the policy in §10.4.
- **Missing references:** a `wavey://` GUID not found in the database yields a *Missing Asset* diagnostic with a **repair** action (relink to another asset, restore from trash, or clear). At runtime a missing asset behaves per §9.8 (visible placeholder + log, never a silent hole or crash).

**How resolution is implemented** (verified seam): `rbx_assets::AssetRef::parse` currently knows `Id(u64)`, `Native(path)`, `Thumb`, `Empty`; `AssetFetcher` is a trait seam (`fetch_id(u64)`), and `AssetResolver` combines cache + fetcher + native content. Wavey adds `AssetRef::Project(Guid)` (and sub-asset form), a **`ProjectFetcher`** (Studio: reads `.wavey/cache` payloads, cooking on demand) and a **`PackFetcher`** (Player: reads a mounted `.wavepack`), plus routes `Native` paths to Core Content (§7.8). AUD-08 enumerates every call site that parses `Content` URIs (renderer, sim, GUI, sound, animation, fonts, plugins) so none is missed; all go through `AssetRef` + `AssetResolver`.

### 7.5 Runtime resource representations `[NEW]`/`[ADAPT]`

| Kind | Runtime payload in R1 | Notes |
|---|---|---|
| Raw/data | Source bytes (unchanged) | Compressed in the pack if compressible (§8.6). |
| Texture (PNG/JPEG/WebP/BMP/TGA/DDS) | Source bytes when the format is directly decodable by upstream (`decode_image`); otherwise PNG produced by the importer | **Cooking** to block-compressed DDS/BC with mip chains is *secondary*; KTX2/Basis is *evaluated later* (§8.6). Upstream's renderer has no KTX2 path (verified: no KTX2/Basis dependency). |
| Audio | Source bytes (WAV/MP3/Vorbis/FLAC), decoded by `symphonia` | Never recompressed (already compressed or lossless); optional lossless re-encode is secondary. |
| Font | Source TTF/OTF bytes + generated family descriptor | §17.5. |
| Mesh | **WaveyMesh payload**: a versioned, compact binary of positions, normals, UVs, colors, indices, submesh ranges, optional skin (bones/weights) and optional LODs, produced from the importer's geometry via `meshopt` (vertex cache/fetch optimization, optional quantization) | The renderer consumes `rbx_mesh::Mesh`/`SkinnedMesh`-shaped data. AUD-15 determines whether WaveyMesh can be (a) Roblox `.mesh` v7 emitted by Wavey, or (b) a new tiny format decoded into the same in-memory structs. Default: **(b)**, because Roblox `.mesh` cannot hold everything glTF can and Wavey must not depend on a format Roblox may extend. The payload's *schema is Wavey-owned and versioned*. |
| Material | A `SurfaceAppearance`/`MaterialVariant` instance tree stored as a *model asset* payload (Roblox binary model) referencing texture GUIDs | Uses upstream's material pipeline: colour/normal/metalness/roughness maps (§14.2). glTF's packed metallic-roughness texture is split into separate maps at import (channel split via `image`). |
| Animation | `KeyframeSequence` model payload (Roblox binary model) | §15. |
| Model/prefab | Roblox binary model (`rbx_binary`) | Inserting copies the tree (§12.4). |
| Scene | Roblox binary place (`rbx_binary`) | |
| Video | Source WebM bytes | |

### 7.6 Asset Manager and asset picker UI `[ADAPT]`

- Project-centric Asset Manager listing files under asset roots with: type icon, name, size, import status, referencing-count, *include* mode badge. Filters: kind, status, unused, missing, stale, `include`.
- Context menu: Reveal in file manager, Rename, Move, Duplicate, Delete (to trash), Replace…, Reimport, Import Settings…, Copy Reference (GUID URI), Copy Path, *Find References*, Include → Auto/Always/Never, Expose Source.
- **Asset picker** (a Properties editor for Content fields): a searchable popover of project assets of the right kind, with drag-and-drop from the Project panel, and a *Clear* action. Roblox id entry is available only when Roblox compatibility fetches are enabled.
- **Dependency view:** *Find References* lists scenes/instances/scripts that reference an asset; *What does this reference?* shows its outgoing edges.
- **Unused asset report:** assets with no inbound edges and `include: auto`; offers *Include: never* or *Delete*.
- **Missing/broken assets panel** with repair actions (§7.4).

### 7.7 Dependency discovery `[ADAPT]`/`[NEW]`

The **dependency graph** (nodes: assets, sub-assets, scenes, scripts, instances-with-content; edges: references) is built from:

1. **Scene walk.** Every `Content::Uri` and `Content::Object` property in every included scene, via upstream's reference walker (`rbx_assets::refs`, verified: it already finds every asset a place refers to and every asset those refer to in turn — a model's meshes and scripts, a font family's faces — and powers upstream's "Make available offline").
2. **Importer edges.** Model → meshes, materials, textures; font → faces; animation → none; material → textures.
3. **Script analysis.** Luau source is parsed (the Luau compiler is already present); string literals passed to `Wavey.Assets:*`, `Wavey.Data:*`, `Wavey.Game:LoadSceneAsync`, `ContentProvider:PreloadAsync`, and literal `wavey://…` strings anywhere become edges. **Dynamic** strings (computed paths) cannot be resolved; the analyzer emits a *warning* naming the call site and suggests an explicit include.
4. **Explicit includes.** Per-asset `include: always`, per-folder globs in the build profile (`include`/`exclude`), and the manifest's `scenes` list.

Cycles are legal. Traversal is deterministic (sorted by GUID).

### 7.8 Wavey Core Content `[NEW]` — mandatory for a standalone Player

Verified problem (§3.3): upstream resolves Roblox's *built-in* content (`rbxasset://…` fonts, skybox faces, particle/decal textures, sounds, spawn/stud textures) from Roblox's CDN or from a local Roblox install, and the `Enum.Material` texture packs are Roblox-published assets fetched by id. A Wavey Game Build **cannot** depend on, fetch or redistribute those.

**Requirement:** a new crate **`wavey_core_content`** ships with Studio and with every Game Build a **Wavey-licensed replacement set**, mapped through the same `rbxasset://` resolver seam (`rbx_assets::NativeContent`, verified to exist):

1. **Mapping table**: `rbxasset://<path>` → Core Content entry. Requests in the `wavey` profile consult Core Content **only**; the CDN and local-install fallbacks are disabled (`[REMOVE]`).
2. **Coverage list** (D-08): everything requested by Wavey's templates and sample projects with the *no-network* test (AC-N03): default sky, default material texture packs for every `Enum.Material` used by templates (CC0 sources such as Poly Haven, ambientCG; credited per CREDITS convention), studs/spawn/decal/particle textures, default fonts (SIL OFL fonts; upstream already bundles Manrope and JetBrains Mono under OFL with notices), character sound set, core GUI icons (Lucide, ISC).
3. **Graceful degradation:** an `rbxasset://` path with no mapping resolves to a neutral placeholder (flat grey texture, silent sound, system/fallback font), logs a **once-per-path warning**, and appears in the build report as *unmapped native content*. It never triggers a network request and never fails the frame.
4. **Licensing hygiene:** every Core Content file has a recorded source and license in `assets/credits.toml`-style metadata (upstream's `CREDITS.md` is generated from such a file and tested for sync — reuse the mechanism); only CC0/permissive content is allowed; no file may be derived from Roblox-owned assets.
5. **Packaging:** Core Content is part of the Player runtime template (shipped inside the Player binary or alongside it as `core.wavepack`), versioned with the Player.

Core Content scope grows over milestones; M1 delivers the subset needed by the Baseplate template and the sample projects, with the test as the gate.

### 7.9 Roblox-hosted assets inside Wavey projects `[NEW]`

`rbxassetid://` references may exist (migration, or deliberately). In Studio with Roblox compatibility fetches **disabled** (default) they render as placeholders with a warning. They are **never** silently bundled into builds: bulk-copying other people's Roblox assets would be a licensing and terms-of-service problem Wavey must not create. Policy and the user's lawful options (replace with own files, or, for assets the user owns, download through the user's own optional credentials as an explicit action) are in §10.4 and §22.4 (D-09).

---

## 8. Asset packaging and `.wavepack`

### 8.1 What a `.wavepack` is — and is not

A **`.wavepack`** is a versioned, integrity-checked **content container** holding a Game Build's cooked data: scenes, scripts, runtime payloads, raw data, manifest and metadata. It is **not** a runnable program. A **Game Build** is *Wavey Player + one or more packs + notices* (§10.2). Distributing a ZIP of that folder is merely transport.

### 8.2 Container evaluation (decision D-02)

Requirements: random access to one asset without touching others; memory-mappable stored entries for large assets; per-asset integrity hashes; deterministic output; readable when **appended to an executable**; inspectable with standard tools; small parser attack surface; room for signing and optional encryption; multi-pack mounting for later patches/DLC. Streaming and patching are future needs, not R1 needs.

| Option | Random access | Append to exe | Standard tooling | Compression | Attack surface | Verdict |
|---|---|---|---|---|---|---|
| **ZIP64** (`zip` crate 8.6, already in tree) | Yes (central directory) | Yes (EOCD found from the end; prefix data tolerated) | Excellent (any unzip tool) | Per entry: stored, deflate (enabled); zstd method 93 if the crate feature is enabled (verify) | Mature parser; we never extract to disk, only index by name | **Chosen for v1** |
| tar + zstd | No (sequential) | Awkward | Good | Whole-stream | Low | Rejected: no random access |
| **Custom indexed container** | Yes | Yes (trailer) | None (must ship inspector) | Per chunk (zstd) | New parser to fuzz | **Deferred**: justified only by measured need — partial reads of compressed chunks, delta patching, or per-chunk encryption that ZIP's layout cannot serve |
| SQLite database | Yes | Awkward | Good | Weak | Large engine | Rejected |
| SquashFS | Yes | Poor on Windows | Poor on Windows/macOS | Yes | Large | Rejected (platform support) |
| Existing game "pak" formats / PhysicsFS | Yes | Varies | Varies | Varies | External dependency | Rejected (needless dependency) |

**Decision:** `.wavepack` **v1 is a ZIP64-conformant container with a Wavey layout contract** (below), written and read by `wavey_pack`. Because it is a ZIP, standard tools can list it (debuggability), the parser is a widely-used library, and appending to an executable works without a custom locator. A custom container (`wavepack` v2) may replace it later under the same manifest semantics if benchmarks show a need. The layout contract, not the byte container, is the stable abstraction: all code uses `wavey_pack::{PackWriter, PackReader}` and never `zip` directly.

### 8.3 Layout contract (v1)

```text
game.wavepack  (a ZIP64 archive)
├── wavepack/manifest.json         # the manifest (§8.4); first entry; always stored (uncompressed)
├── wavepack/manifest.sig          # OPTIONAL minisign (Ed25519) signature over manifest.json bytes
├── wavepack/LICENSES/…            # notices that must travel with the content (§24.2)
└── content/<aa>/<sha256-hex>      # content-addressed payloads; <aa> = first 2 hex chars; no extension
```

Determinism rules (MUST): entries sorted by name (byte order); all timestamps fixed to the ZIP epoch (1980-01-01 00:00:00); no extra fields, no comments, no UID/GID; fixed compression method and level per kind; no absolute paths; manifest JSON canonicalized (sorted keys, no insignificant whitespace). Identical inputs and Wavey version produce identical pack bytes.

Entry hardening (the **reader** MUST reject): names that are absolute, contain `..`, backslashes, NUL, control characters, drive prefixes, or duplicate after normalization; entries outside `wavepack/` and `content/`; more entries than a configured maximum; any entry whose declared uncompressed size exceeds the manifest's declared size for it, or whose size exceeds a per-entry maximum; a total compression ratio above a configured limit; nested archives are never auto-opened.

### 8.4 Manifest

JSON for v1 (simple, diffable, inspectable). CBOR/FlatBuffers are not needed at expected sizes; reconsider if manifests exceed a few MiB (benchmark-driven).

```jsonc
{
  "format": "wavepack", "formatVersion": { "major": 1, "minor": 0 },
  "role": "game",                                  // game | core | patch | dlc
  "createdBy": { "tool": "wavey-build", "version": "0.1.0", "runtimeApiLevel": 1 },
  "game": {
    "projectId": "…", "gameId": "com.example.mygame", "title": "My Game",
    "version": "1.0.0", "buildNumber": 42, "publisher": "Example Studio"
  },
  "requires": { "runtimeApiLevel": 1, "minPlayerVersion": "0.1.0", "packFormatMajor": 1 },
  "entryScene": "scenes/Main.rbxl",
  "capabilities": { "network": { "http": [], "multiplayer": false }, "fs": { "userPickedFiles": false } },
  "assets": [
    {
      "guid": "6f1d7c2a-…", "path": "assets/audio/jump.wav", "kind": "audio",
      "payload": "sha256:ab12…", "size": 48210, "storedSize": 48210,
      "codec": "store",                             // store | deflate | zstd(if enabled)
      "deps": [], "exposeSource": false
    }
  ],
  "scenes": [ { "name": "Main", "guid": "…", "payload": "sha256:…" } ],
  "paths": { "assets/audio/jump.wav": "6f1d7c2a-…" },   // path → GUID table for script path aliases (§7.4)
  "integrity": { "algorithm": "sha256", "manifestHash": "sha256:…" },   // hash of canonical manifest minus this field
  "signature": { "present": false, "keyId": null },
  "encryption": { "enabled": false },
  "notices": ["wavepack/LICENSES/THIRD-PARTY.html"]
}
```

Notes: `assets[].payload` is the content hash, so identical payloads **deduplicate** (one `content/` entry, many manifest rows). The `paths` table maps project paths to GUIDs; it MAY be omitted by a profile (`includePathTable: false`) when the game only uses GUID content; scripts using path aliases then fail validation at build time.

### 8.5 Asset identifiers, hashes, compression

- **ID:** GUID per asset/sub-asset (stable across builds).
- **Hash:** SHA-256 of the *stored payload bytes before ZIP-level compression* (so verification is independent of the compression codec). Recorded per asset and per content entry.
- **Compression policy:** `store` for already-compressed or incompressible data (PNG, JPEG, WebP, OGG, MP3, FLAC, WebM, glTF-embedded images, encrypted blobs); `deflate` (and `zstd` once enabled and verified) for compressible data (scenes, scripts, text/data, uncompressed audio, meshes). The classification is by detected kind and by a cheap incompressibility probe on the first block; never recompress compressed formats. Level defaults favor load speed over ratio for Release unless the profile sets `compression: "max"`.
- **Deduplication:** by content hash across the entire pack.
- **Texture cooking and KTX2/Basis:** R1 ships textures in upstream-decodable formats as-is. Block-compressed (BC) DDS cooking with mips, and KTX2/Basis Universal, are *secondary*, to be introduced only with renderer support and benchmarks (GPU texture compression availability must be checked per adapter via wgpu features).
- **Mesh optimization:** `meshopt` (already in tree at 0.7) vertex-cache/fetch/overdraw optimization and optional quantization at import; LOD generation is secondary.
- **Large assets / lazy loading:** entries stored uncompressed can be memory-mapped (`memmap2`, in tree) and read by range; the Player loads assets lazily on first use and supports preload groups through `Wavey.Assets:PreloadAsync`. True **streaming** audio decode is a separate new feature (§16.3).

### 8.6 Loading behavior (Player)

1. **Locate** packs (§9.3). **Mount** each pack: open, read EOCD + central directory, parse `wavepack/manifest.json`.
2. **Validate** the manifest: format major supported; minor ≤ supported; `requires.runtimeApiLevel` ≤ Player's; manifest hash matches; signature verified if present/required (§23.5); all entry names pass hardening; declared sizes consistent.
3. **Index** `guid → entry`, `path → guid`.
4. **Integrity mode** (build-time default, overridable at launch by `--verify`): `lazy` (default; each payload's SHA-256 is verified on first read, failure → asset error, game continues with placeholder and an error log), `full` (verify every entry at startup; slow for big packs), `off` (development builds only).
5. **Serve** assets through `PackFetcher` implementing upstream's `AssetFetcher`/`AssetResolver` seam; cache decoded resources in the existing asset cache with memory limits; never write extracted content to disk.
6. **Multi-pack mounting (design now, implement in R2/M9):** packs mount in a defined order (base, then patches/DLC, then user mods when allowed); a later pack's entry for the same GUID overrides an earlier one only if the later pack's `role` is `patch`/`dlc` *and* it is signed by a key trusted by the base pack. This keeps the v1 reader compatible with future patching.

### 8.7 Compatibility and versioning

- `formatVersion.major` increments on breaking layout changes; a Player refuses a higher major. `minor` is additive; a Player accepts a minor ≤ its own and ignores unknown manifest keys.
- `runtimeApiLevel` is an integer bumped when Luau-visible runtime behavior changes incompatibly (§11.5). A pack declares the level it was built against; a Player refuses a higher level and, for a lower level, follows its compatibility policy (§10.10).
- `createdBy.version` is diagnostic, not a compatibility gate.

### 8.8 Tooling

`wavey pack list|info|verify|extract` (extract is a developer/debug command; refuses to run on encrypted packs without a key; writes only inside a chosen empty directory with the same path hardening). The pack inspector is also available in Studio's Build panel. Pack parsing and `wavey_pack` are **fuzz-tested** (§26.4).

---
## 9. Standalone runtime — Wavey Player

### 9.1 Purpose and hard requirements

The Wavey Player runs a Game Build. It is the answer to "the editor must not be required to run an exported game".

1. **Independent.** A Game Build runs on a machine with no Wavey Studio, no Roblox, no Rust toolchain, no Wavey account, and no network.
2. **No editor code.** `wavey_player` MUST NOT depend on `rbx_studio`, GPUI, `gpui-*`, `rbx_cloud`, `rbx_play`, `rbx_tc`, `rbx_presence`, `rbx_figma`, `rbx_ugc` or the Roblox-network code paths (§3.6). Enforced by a dependency-graph test and a binary string audit (AC-N04).
3. **Same engine as Studio's Play.** The Player and Studio's in-editor Play MUST run the same `rbx_sim` / `rbx_lua` / `rbx_viewer` code on the same scene and scripts. There is no second simulation.
4. **Read-only content, writable user data.** Packed content is immutable; everything the game writes goes to per-user directories (§9.9, §20).
5. **No hidden I/O.** No telemetry, no update check, no remote validation, no downloads. Any network use is declared by the game's capabilities and visible to the player (§23.3).

### 9.2 Architecture and the extraction problem (decision D-01)

**Fact (verified §3.3):** the play *host* lives in the editor crate. `rbx_sim` supplies the simulation (`Session`, `Simulation`, `Input`, replication, `gui::CoreGui` model, audio mixing model `Voice`), and `rbx_viewer` supplies rendering (including a `Headless` host with a `wgpu` `noop` backend and a GUI canvas), but window presentation, input capture and audio device output are implemented in `rbx_studio` (`shell::local_run/*`, `audio.rs`) against GPUI.

**Options.**

| Option | Description | Pros | Cons |
|---|---|---|---|
| **A. New Wavey host crate** (recommended) | `wavey_player` implements the thin host layer itself (winit window + wgpu surface, input mapping to `rbx_sim::Input`, cpal output driving `Voice` mixing, frame pacing, loading/escape UI composition) and depends on `rbx_sim`, `rbx_viewer`, `rbx_lua`, `rbx_assets`, `wavey_pack`, `wavey_core_content`. It studies the editor's host code as reference but does not move it. | Zero edits to the 327k-line editor crate ⇒ minimal merge conflicts; Player never inherits GPUI. | Some duplicated logic that may drift from the editor's host behavior. |
| B. Extract a shared `rbx_host` crate from `rbx_studio` and have both use it | Refactor upstream code out of the editor. | No duplication. | Large, conflict-prone refactor of fast-moving upstream code; blocks on upstream acceptance or permanent divergence. |
| C. Ship the editor binary in a "player mode" | Hide the UI. | Fastest to demo. | Violates §9.1(2); huge binary; links GPUI; unacceptable. |

**Decision D-01: Option A**, with a strict rule that host logic duplicated from the editor must be (a) limited to window/input/audio-output/pacing glue, (b) covered by a **host-parity test** that runs the same recorded input (`.rbxnrec` replay) through both hosts' abstractions where feasible, and (c) re-checked at every upstream sync. If the M2 spike shows more than a small fraction of `local_run` logic is reusable *as-is*, extract that part into a Wavey-owned crate that wraps (not edits) it, and offer it upstream as an optional PR.

**Expected Player dependency graph** (no GPUI anywhere):

```
wavey_player ─┬─ rbx_sim   (Local Run: Session/Simulation/physics/replication/audio model/gui model)
              ├─ rbx_lua   (Luau engine, ServerVm, Wavey bindings)
              ├─ rbx_viewer (wgpu renderer, GUI renderer; surface presentation)
              ├─ rbx_assets (AssetRef/AssetResolver/AssetFetcher; decode)
              ├─ rbx_dom · rbx_binary · rbx_xml · rbx_reflection(embedded dump) · rbx_mesh · rbx_terrain · rbx_animation · rbx_materials · rbx_csg
              ├─ wavey_pack, wavey_core_content, wavey_save (persistence), wavey_net (post-R1)
              ├─ winit 0.30 (window/input)   · cpal 0.15 (audio output)   · symphonia (decode)
              └─ rbx_net  (policy gate only; allowlist empty by default)
```

Audit items that gate this plan: AUD-01 (host responsibilities inventory), AUD-02 (building `rbx_sim` without `rbx_cloud`), AUD-03 (presenting `rbx_viewer` frames to a winit surface vs reading back offscreen frames), AUD-04 (input and gamepad sources), AUD-05 (audio output path), AUD-27 (GPU adapter requirements).

### 9.3 Startup and content location `[NEW]`

The Player locates content in this order, **release builds ignore any user-supplied pack path**:

1. **Embedded pack** (single-file builds): footer trailer in the executable (§10.6, D-14).
2. **Adjacent pack:** `<app-dir>/data/game.wavepack`, where `<app-dir>` is the directory of the real (symlink-resolved) executable; on macOS bundles `Contents/Resources/game.wavepack`; for AppImage, `$APPDIR` is used.
3. *Development/test builds only:* `--pack <path>` or `WAVEY_PACK=<path>`. A release Player MUST NOT honor either (prevents a shipped game from being repurposed to load arbitrary content, and keeps the trust model simple).

Core Content (§7.8) is **embedded in the Player binary** at compile time (a `role: core` pack embedded via `include_bytes!`) so the Player is self-sufficient.

### 9.4 Lifecycle

```
process start
 ├─ 1. Parse CLI; set up logging + crash handler (user log dir)            [NEW/ADAPT crash_log]
 ├─ 2. Resolve user dirs (config/data/logs/cache) from gameId (needs manifest → step 3 first, logging buffered)
 ├─ 3. Locate + mount packs; validate manifest; verify integrity per mode   → fatal error dialog on failure
 ├─ 4. Check capabilities; first-run capability prompt if the game declares optional ones (§23.3)
 ├─ 5. Create window + wgpu surface; apply saved display settings
 ├─ 6. Start audio device (non-fatal if none)
 ├─ 7. Show splash/loading (game-defined or Wavey default)
 ├─ 8. Load entry scene → rbx_sim Session (server + local client(s)) → run ReplicatedFirst → game.Loaded
 ├─ 9. Main loop: fixed 60 Hz simulation (FRAME_HZ), render, audio, input, save-flush, window events
 └─10. Shutdown: BindToClose handlers (bounded wait), flush saves atomically, stop audio, close pack, exit code
```

Fatal startup failures (missing/corrupt pack, unsupported format or runtime API level, no usable GPU adapter, incompatible OS) show a **native-style error window or, if impossible, a stderr message and a non-zero exit**, with the log path, the Wavey Player version, the pack's `gameId`/version, and a plain-language reason. They never silently exit.

### 9.5 Process and thread model

R1 is **one process per game instance**:

| Thread | Responsibility |
|---|---|
| Main | winit event loop, window/input, presentation. |
| Simulation | `Session` stepping at 60 Hz (upstream already runs Local Run on a session thread — verified `session.rs` measures the session thread's CPU time), Luau execution, physics, replication. |
| Render | wgpu submission (upstream's render-thread mirror pattern, verified in `rbx_viewer`). |
| Audio callback | cpal stream mixing `Voice`s produced by the simulation; lock-free handoff. |
| Asset workers | Pack reads, decode (image, mesh, audio), hashing; never on main/sim threads. |
| Save writer | Debounced atomic writes (§20). |

A **dedicated server** is the same Player in `--server` mode (§9.8, §19): the simulation thread only, no window, no GPU, no audio. A separate executable is not needed; decide only if binary size or attack-surface reduction later justifies it (D-10 notes).

### 9.6 Host responsibilities (what `wavey_player` implements) `[NEW]`

- **Window & display:** windowed / borderless / exclusive fullscreen, resolution, vsync, DPI scaling, window title/icon from the manifest, minimum size, focus/minimize handling, pointer lock and cursor visibility (`MouseBehavior`), clipboard (text only).
- **Input:** winit keyboard/mouse/IME text → `rbx_sim::Input` (verified shape: keys, mouse, `MouseBehavior`, gamepad plug/unplug and buttons by `Enum.KeyCode` names, `Sensor`). **Gamepad source is a new dependency:** upstream's workspace has no gamepad backend library in `Cargo.lock` (e.g. no `gilrs`); the Player needs one (candidate `gilrs`; D-21, AUD-04). Touch is out of scope.
- **Audio output:** cpal device selection, mixing `Voice` streams from `rbx_sim` (rolloff, panning, loudness already modelled upstream), master volume, device changes, graceful no-audio mode.
- **Frame presentation:** acquire/present the surface; handle resize, device loss and surface errors by recreating resources.
- **Core GUI and loading screen:** adapt upstream's clean-room core GUI so the default look is **Wavey-neutral and Wavey-branded**, not a pixel-match of Roblox's client (verified: upstream's escape menu, emotes menu and loading screen are "measured side by side with the real client"; that trade dress MUST NOT be the Wavey default — D-17 discusses legal review). Required core UI: escape menu (resume, settings, quit-to-desktop; *Leave game* semantics adapted to scene/menu), settings (volume, device, display, graphics quality, sensitivity, key rebinding in R2), chat window (when `Chat` is used), player list, performance stats overlay, error/warning toast.
- **Identity:** a **local profile** (display name chosen at first run or default, stable local `UserId`, no Roblox avatar fetch). `Players.LocalPlayer.UserId/Name/DisplayName` come from it. Avatars use Wavey's offline default character (upstream's Rig Builder-style blocks rig `rbx_sim::character`, verified clean-room) or the game's own character.
- **Loading screen:** game-defined (a ScreenGui in `ReplicatedFirst` per standard behavior) or a default Wavey/project-branded splash; an optional "Made with Wavey" mark is **off by default**, never required (attribution lives in notices).
- **Save directories & logs:** §9.9.
- **Crash handling:** panic hook + crash log in the user log dir (adapt upstream's `crash_log`); never uploaded; shows the log path.

### 9.7 Command-line interface

| Flag | Meaning | Build types |
|---|---|---|
| `--help`, `--version`, `--licenses` | Info; `--licenses` prints/opens the bundled third-party notices. | all |
| `--windowed` / `--fullscreen` / `--borderless`, `--resolution WxH`, `--vsync on|off` | Override display settings for this run. | all |
| `--no-audio` | Disable audio device. | all |
| `--no-network` | Force the network gate to refuse everything (verification, air-gapped use). | all |
| `--log-level error|warn|info|debug|trace`, `--log-file PATH` | Logging. | all (file path restricted to user dirs unless dev) |
| `--save-dir PATH` | Override the writable data root (portable mode, testing). | all |
| `--verify` | Fully verify the pack (every payload hash, manifest, signature) and exit with 0/1. | all |
| `--smoke-test [--frames N] [--seconds S]` | Run headless for a bounded time (§10.12), print a JSON result, exit code reflects success. | all |
| `--headless` | No window/GPU/audio (also implied by `--server` and `--smoke-test`). | all |
| `--server [--port N] [--max-players N] [--bind ADDR]` | Dedicated-server mode (post-R1; §19). | server-capable builds |
| `--connect HOST:PORT` | Join a server (post-R1). | all |
| `--pack PATH`, `--dev-console`, `--profiler` | Development conveniences. | **dev builds only** |

Release builds MUST NOT expose a debug console or a way to run arbitrary Luau from outside.

### 9.8 Modes

| Mode | Window/GPU | Audio | Used for |
|---|---|---|---|
| Normal play | yes | yes | Players. |
| `--headless` | no (`wgpu` `noop` where rendering state is needed) | no | CI, smoke tests, dedicated server. Upstream verified: `rbx_sim` is "headless Run of a place"; `rbx_viewer::Headless` exists. |
| `--verify` | no | no | Integrity check only. |

Missing or failing assets at runtime (§9.1 principle): a missing/corrupt asset yields a **visible placeholder** (magenta-checker texture, silent sound, default mesh box, fallback font), a single log line per asset, a counter in the performance overlay, and no crash; scripts see the same error semantics as a failed Roblox load (`ContentProvider` status `Failure`).

### 9.9 Per-user data locations `[NEW]`

Never beside the executable (it may be read-only or shared). Use OS conventions (the `dirs` crate is already in the tree; `rbx_assets::cache_root` shows the existing pattern: XDG on Linux, `%LOCALAPPDATA%` on Windows):

| Purpose | Windows | macOS | Linux |
|---|---|---|---|
| Saves (`Wavey.Save`, local DataStores) | `%APPDATA%\<gameId>\saves` | `~/Library/Application Support/<gameId>/saves` | `$XDG_DATA_HOME/<gameId>/saves` (default `~/.local/share`) |
| Settings (display, audio, bindings, capability consent) | `%APPDATA%\<gameId>\config` | `~/Library/Preferences/<gameId>` or Application Support | `$XDG_CONFIG_HOME/<gameId>` |
| Logs & crash logs | `%LOCALAPPDATA%\<gameId>\logs` | `~/Library/Logs/<gameId>` | `$XDG_STATE_HOME/<gameId>/logs` |
| Cache (decoded, shader/pipeline caches) | `%LOCALAPPDATA%\<gameId>\cache` | `~/Library/Caches/<gameId>` | `$XDG_CACHE_HOME/<gameId>` |

`--save-dir` redirects the saves/config/logs/cache roots under one folder (portable mode). All writes are atomic (§20). A running game holds an advisory lock on its save root to prevent two instances corrupting the same save (second instance runs read-only for saves with a visible warning, or exits, per game setting).

### 9.10 System requirements

Minimum hardware, OS versions and GPU feature levels are **to be measured, not invented**. Verified constraints to start from: the renderer uses wgpu with storage buffers and compute (upstream notes WebGL2 cannot run it), so a Vulkan, Metal or DirectX 12 capable adapter is required; Linux builds follow upstream's baseline (glibc ≥ 2.35 per upstream's release notes); `gpu::Unavailable` and adapter-report helpers exist in `rbx_viewer` (AUD-27). The Build report states the requirements Wavey measured on its test matrix; the Player shows a clear message when no adapter is usable.

---

## 10. Build and distribution system

### 10.1 What Build is

**Build is a local, repeatable, offline operation** that turns the saved project and a *build profile* into a distributable **Game Build**. It MUST NOT upload anything, contact any server, require an account, or modify the project's sources. It is not "Publish with a renamed button": there is no hosted destination.

### 10.2 Terms and output forms

| Term | Meaning |
|---|---|
| **Game Build** | The complete, runnable product for one target: Wavey Player (renamed) + pack(s) + notices (+ platform metadata). Runs without Studio. |
| **Pack** | A `.wavepack` content container (§8). Not runnable alone. |
| **Archive** | A ZIP/tar/dmg wrapper around a Game Build for transport. Not an executable. |
| **Runtime template** | The prebuilt Wavey Player for a target, shipped with Studio (§10.7). |

Distribution forms (R1 = Folder + ZIP/tar; others per milestone, §27):

| Form | Contents | Milestone |
|---|---|---|
| **Folder build (portable)** | Directory with executable + `data/game.wavepack` + `licenses/` | **R1** (Windows, Linux) |
| **Compressed archive** | `.zip` (Windows) / `.tar.gz` or `.tar.zst` (Linux) of the folder build | **R1** |
| **Executable + data directory** | Same as folder build | R1 |
| **macOS app bundle** | `MyGame.app/Contents/{MacOS,Resources,Info.plist}` (+ optional `.dmg`) | M5 |
| **Self-contained single executable** | Player with the pack appended (footer trailer); no `data/` directory | M5 (D-14) |
| **Windows installer** | Inno Setup template adapted from upstream's `packaging/windows/RbxNative.iss` | M5 / secondary |
| **Linux AppImage** | Adapted from upstream's AppImage packaging | M5 / secondary |
| **Dedicated-server package** | Player (server-capable) + server pack + `server.json` | M7 |

Folder build reference layout (Windows):

```text
MyGame-1.0.0-windows-x86_64/
├── MyGame.exe                     # waveyplayer renamed; icon + version resource per profile (D-15)
├── data/
│   └── game.wavepack
├── licenses/                      # THIRD-PARTY-LICENSES.html, NOTICE, rbx-native MIT text, fonts' OFL, Core Content credits
├── README.txt                     # optional, from profile
└── build-info.json                # tiny: gameId, version, build number, runtimeApiLevel, pack SHA-256s, target
```

### 10.3 Build profiles `[NEW]`

Stored in `wavey.project.json` under `builds`. Defaults ship for **development** and **release**; others (Demo, QA, Dedicated Server) are user-created. A profile object:

```jsonc
"release": {
  "target": { "os": "windows", "arch": "x86_64" },       // windows|linux|macos ; x86_64|aarch64
  "kind": "release",                                      // development | release
  "output": { "form": "folder+zip", "directory": "build/release", "name": "{title}-{version}-{os}-{arch}" },
  "entryScene": "scenes/Main.rbxl",
  "scenes": ["scenes/Main.rbxl", "scenes/Level2.rbxl"],
  "include": ["data/**"],                                  // extra globs always included
  "exclude": ["assets/**/*.psd"],
  "contentPolicy": {
    "unreferencedAssets": "exclude",                       // exclude | include-all
    "robloxAssets": "error",                               // error | warn-omit (overrides project default) — §10.4
    "stripEditorOnly": true
  },
  "scripts": { "ship": "source", "stripComments": false },  // source | bytecode (bytecode is secondary, D-19)
  "compression": "balanced",                               // fast | balanced | max
  "integrity": { "verify": "lazy" },                       // lazy | full | off(dev only)
  "signing": { "enabled": false, "keyRef": null },         // key referenced by id in OS keyring/file; never in project
  "encryption": { "enabled": false, "keySource": "passphrase" },  // passphrase | keyfile ; "embedded" is REJECTED (§23.5)
  "window": { "mode": "windowed", "width": 1280, "height": 720, "vsync": true, "resizable": true },
  "graphics": { "defaultQuality": "auto" },
  "logging": { "level": "warn", "toFile": true },
  "saveData": { "gameIdOverride": null },
  "network": { "multiplayer": false },
  "identity": { "title": "My Game", "version": "1.0.0", "buildNumber": "auto", "publisher": "Example Studio", "icon": "assets/branding/icon.png" },
  "notices": { "includeThirdParty": true, "extraFiles": ["LICENSE-GAME.txt"] },
  "postBuild": { "zip": true, "openFolder": false },
  "smokeTest": { "enabled": true, "seconds": 10 }
}
```

*development* profile differences: `integrity.verify: off` allowed, bytecode off, dev console and profiler flags enabled, logging `debug`, `--pack` override allowed, no signing, fast compression, smoke test optional.

Studio's UI exposes sensible defaults and keeps the long tail under *Advanced*.

### 10.4 Pipeline stages

Each stage has defined inputs/outputs, writes into a build workspace `build/.work/<profile>/`, and reports structured diagnostics. A stage failure aborts the build; **the previous successful output in `build/<profile>/` is never touched until the new build fully succeeds** (atomic swap of the final directory; the previous output is kept as `build/<profile>.previous` for one generation, configurable).

| # | Stage | What it does |
|---|---|---|
| 1 | **Preflight** | Ensure the project is saved (offer to save), manifest valid, no import in progress, reconcile the asset database (reimport stale assets), validate profile, check free disk space, locate the runtime template for the target (§10.7) and verify its signature/hash. |
| 2 | **Resolve** | Build the dependency graph (§7.7) from the included scenes, importer edges, script analysis, explicit includes. Determine the included asset set. |
| 3 | **Validate** | Run the validation rules (below) over scenes, scripts, assets and the capability declaration. Errors abort; warnings are collected. |
| 4 | **Prepare / cook** | Ensure runtime payloads exist for every included asset (importers run if stale); apply profile cooking (compression class, optional script bytecode compile); strip editor-only data from scenes (selection, editor-only instances/attributes reserved with the `__Editor` prefix, plugin-parked instances); normalize scene serialization (binary) for determinism. |
| 5 | **Package** | Content-address payloads, deduplicate, write the manifest (§8.4), write the pack (§8.3) deterministically, add notices; optionally sign and/or encrypt (§23.5). |
| 6 | **Bundle** | Copy the Player runtime template for the target; apply identity (executable name, icon, version resource/Info.plist/`.desktop`) via the platform bundler; place the pack(s), notices and `build-info.json`; or append the pack for single-file (§10.6). |
| 7 | **Verify** | Re-open the produced output with `wavey_pack`: every manifest entry exists, every hash matches, the manifest hash matches, signature (if any) verifies, entry names pass hardening, sizes match, every dependency in the graph is present. |
| 8 | **Smoke test** | Run the produced Player with `--smoke-test` in a sterile environment (§10.12). |
| 9 | **Emit** | Atomically move the build into `build/<profile>/`, write `build-report.json` + `build-report.html`, optionally create the archive (ZIP/tar). Never upload. |

**Validation rules** (each has an id, severity default and a project/profile override; "E" aborts, "W" reports):

| Rule id | Finding | Default |
|---|---|---|
| `missing-asset` | A `wavey://` reference, path-alias literal or explicit include cannot be resolved. | E |
| `roblox-asset` | An `rbxassetid://` / `rbxthumb://` / legacy roblox.com content reference remains in an included scene or script. Policy `error` (default) fails the build listing each; `warn-omit` replaces it with a placeholder and warns (D-09). Wavey never fetches or bundles it. | E |
| `unmapped-native` | An `rbxasset://` path has no Core Content mapping (§7.8). | W |
| `unsupported-api` | Script/scene uses a class, service, property or method the Wavey runtime marks *Unsupported* (§11.5) with certainty (static). | E for classes/services, W for dynamic uses |
| `script-error` | Luau compile/syntax error in any script that will ship. | E |
| `script-analysis` | `luau-lsp`/analyzer type errors (optional strict mode). | W (E if strict) |
| `remote-security` | Upstream's remote audit rules (`rbx_audit`): unvalidated remote arguments, remotes with no listener, bad `require` targets. | W |
| `dynamic-asset-path` | A computed string flows into `Wavey.Assets`/`Wavey.Data` (cannot analyze). | W |
| `duplicate-scene/asset` | Name or GUID collision. | E |
| `bad-capability` | Script uses network/file APIs not declared in `capabilities`. | E |
| `bad-gameid` | Invalid or changed-without-confirmation `gameId`. | E |
| `size-budget` | Pack/asset exceeds the profile's optional budgets. | W |
| `heavy-geometry` / `place-budget` | Over soft limits (adapted from upstream's pre-publish check; **Roblox limits are not applied by default**; Wavey's own configurable budgets are). | W |
| `unanchored-parts`, `deprecated-api`, `datastore-without-pcall`, `streaming-index` | Carried over from upstream's pre-publish check as quality warnings. | W |
| `editor-only-leak` | Editor-only data detected in a shipped scene. | W |
| `online-feature` | Game declares or uses network features: reported so the creator knows the build is not fully offline. | info |

Upstream's `rbxaudit --prepublish` machinery (`rbx_audit`, `docs/prepublish-check.md`, verified) is the starting point; every rule that queries Roblox's asset service is **removed** (it needs the network and Roblox).

### 10.5 Asset policy summary

| Asset origin | In a Game Build |
|---|---|
| Referenced imported asset | Included (runtime payload). |
| Raw/data asset referenced by a literal path | Included byte-for-byte. |
| Raw/data asset in an `include: always` or `include` glob | Included. |
| Unreferenced asset, `include: auto` | Excluded (listed in the report as *unused*). |
| `include: never` / editor-only | Excluded. |
| Source file of a typed asset | Excluded unless `exposeSource` (§7.3). |
| Roblox-hosted reference | Per `roblox-asset` rule. |
| Core Content | Embedded in the Player. |

### 10.6 Platform output details

**Windows x86_64 (R1).** Player is a GUI-subsystem executable (no console window; `--log-file` and the log directory carry diagnostics; a console variant may ship for servers/CI). Static CRT recommended so no Visual C++ redistributable is required (verify with a dependency walk in the smoke test; AUD-20). Icon and version resources: D-15. ZIP archive via `zip`.

**Linux x86_64 (R1).** Folder + `.tar.gz`/`.tar.zst`. The binary dynamically uses system graphics/windowing libraries via standard loaders (Vulkan loader; X11/Wayland); requirements are listed in the report. glibc baseline follows upstream's release builds. Provide a `.desktop` template and an icon PNG alongside the executable.

**macOS (M5).** App bundle: `MyGame.app/Contents/MacOS/MyGame`, `Resources/{game.wavepack,icon.icns}`, `Info.plist` (bundle id = `gameId`, version, minimum OS, high-resolution capable). **Ad-hoc codesign is required to run arm64 binaries**; proper Developer-ID signing and notarization require the creator's Apple Developer account and macOS tooling and are *optional integrations*, documented but never required. Appending data to a Mach-O binary is **not** used on macOS (it interferes with signing); macOS builds keep the pack in `Resources`. Cross-building a macOS bundle from Windows/Linux is out of scope until signing tooling can run there (D-13).

**Single-file (M5, D-14).** The pack is appended to the Player executable followed by a fixed-size **footer** (`magic "WAVEYPLR"`, footer version, pack offset, pack length, SHA-256 of the footer fields). The Player reads its own executable's tail, locates the pack, and mounts it via an offset reader (the ZIP reader tolerates prefix data; the pack is read in place, not extracted). Notes/risks: code-signing must happen **after** appending (Windows Authenticode includes overlay data in the hash when it precedes the certificate table; verify on target OS versions) and antivirus heuristics treat appended-data executables with suspicion; both are listed in §29.1. A folder build remains the recommended default.

### 10.7 Runtime templates and cross-target builds `[NEW]`

- Studio ships a **runtime template** for its **host target** in `runtimes/<os>-<arch>/` containing the Player executable, a template manifest (Player version, runtime API level, pack format version, supported targets, SHA-256, signature).
- **Wavey Build never invokes a Rust toolchain.** Building a game = packaging content with a prebuilt Player (this is why the creator needs no compiler).
- Templates for other targets are **optional downloads** from a release feed the user explicitly enables (download is an explicit user action, HTTPS, minisign-verified, SHA-256-checked, with a visible host in the network policy); or can be installed from a local file (offline distribution of templates via USB). Studio never downloads silently.
- **Cross-target rule:** produce a Game Build for target T on host H only if (a) T's template is present and verified, (b) all packaging steps for T can be performed on H (folder/zip/tar always can; macOS bundles can be *assembled* anywhere but are not signed unless the signing tool for T is available), and (c) the report states which verification steps (smoke test) could **not** run because T ≠ H. Do not promise cross-compilation, cross-signing or cross-testing that is not implemented.
- Template provenance for releases: built by Wavey's CI from a tagged commit, with `THIRD-PARTY-LICENSES.html` produced by `cargo-about` (as upstream's release workflow does, verified) and signed with minisign.

### 10.8 Build report `[NEW]`

`build-report.json` (machine-readable) and `build-report.html` (human-readable), also shown in Studio with click-through to assets/scripts/instances:

- Wavey Studio/Player/runtime API versions, profile, target, timestamps (UTC), duration per stage; toolchain/dependency versions (importer ids/versions).
- Included assets (path, GUID, kind, size, stored size, compression, hash, why-included: referenced-by/explicit/glob), excluded/unused assets, deduplication savings, largest assets, total pack size.
- All diagnostics with severity, rule id, location (asset path / script path:line / instance path), suggested fix.
- Capability declaration and *online feature* summary.
- Unmapped native content and Roblox references (and what the policy did).
- Verification results (hash/signature/entry checks) and smoke-test result with the captured log tail.
- Output files with SHA-256 (the pack and the executable).
- Reproducibility info: input hash (project manifest + included asset hashes + profile + Wavey versions), `SOURCE_DATE_EPOCH` used.

### 10.9 Studio and CLI integration

- **Studio:** *Build* (Ctrl+B), *Build and Run* (Ctrl+Shift+B), *Play Build* (launch the last successful output of the selected profile in the Player, in its own window), *Clean*, *Open Output Folder*, *Verify Build*, *Inspect Pack*. Builds run on a worker; Studio stays responsive; *Cancel* is supported at stage boundaries and inside long cook stages.
- **CLI (`wavey`, no GUI, usable in CI):** `wavey build [--project DIR] [--profile NAME] [--target OS-ARCH] [--output DIR] [--json]`, `wavey verify PATH`, `wavey pack list|info|verify|extract`, `wavey import FILE… --into assets/…`, `wavey doctor` (environment/runtime-template checks), `wavey api-coverage`. Exit codes: 0 success; 1 build error; 2 usage error; 3 verification failed; 4 smoke test failed.

### 10.10 Runtime compatibility and versioning

Two numbers govern compatibility (not marketing versions):

- **Pack format version** `{major, minor}` (§8.7).
- **Runtime API level** (integer): incremented when Luau-visible behavior changes incompatibly (renamed/removed member, changed semantics of a documented Wavey or Adapted API). *Additive* changes do not bump it.

Policy (decided to favor creator control and reliability):

1. A Game Build contains its own Player; it always runs with the runtime it was built with. **No build downloads or switches runtimes, and nothing auto-updates.**
2. Rebuilding with a newer Studio upgrades the runtime; the report lists API-level changes and deprecations; Studio's project upgrade path (§5.3) handles project format changes with backups.
3. A pack run by a *different* Player (patches/DLC, `--pack` in dev) is accepted only if `formatVersion.major` equal, `minor ≤ Player's`, `requires.runtimeApiLevel ≤ Player's`.
4. `engine.minStudio` prevents older Studio from silently mangling newer projects (§5.3).
5. Deprecated Wavey APIs survive at least one API level with a warning before removal.

### 10.11 Reproducibility

**R1 scope: pack contents are deterministic** given identical project inputs, profile, Wavey version and `SOURCE_DATE_EPOCH` (where timestamps are needed at all, they are fixed). The report records the input hash so two builds can be compared. **Not in R1:** byte-identical Player executables (depends on the Rust toolchain; later via pinned toolchains and `--remap-path-prefix`), byte-identical archives across archivers (the build produces the archive itself with fixed metadata), and reproducible installers. Non-deterministic inputs (timestamps, absolute paths, hash-map iteration order, thread-scheduling-dependent output, random UUIDs generated *during* build) are forbidden in the pack and tested (§26.2).

### 10.12 Smoke test and clean-machine verification

**Automated smoke test (stage 8)** — runs the *produced* Player, not the in-tree one:

1. Copy/extract the output into a fresh temp directory.
2. Start with a **sterile environment**: temp `HOME`/`APPDATA`/`XDG_*`, `--no-network`, `--headless --smoke-test --seconds N`; on Linux optionally under `unshare -n` (upstream used this to validate offline operation; verified in its ROADMAP).
3. The Player mounts the pack, verifies integrity, loads the entry scene, runs server and one client for N seconds (scripts execute, `ReplicatedFirst` and `PlayerAdded` fire), loads every scene listed in the build, exercises a configurable list of asset preloads, then exits.
4. It prints a one-line JSON result (`{"ok":true,"frames":…,"errors":0,"warnings":…,"missingAssets":[],"blockedNetwork":[]}`) and exits `0` only if no unhandled script error occurred, no asset load failed, **no outbound connection was attempted** (any attempt is recorded by the network gate), and no path outside the sterile directories was opened for writing.
5. Smoke test **fails the build** on non-zero exit (unless `smokeTest.enabled:false`, which the report flags).

Limits: the smoke test runs on the **build host**; it proves the output launches *there* and is self-consistent. It cannot prove it runs on a machine lacking libraries the host happens to have. Therefore:

**Clean-machine verification (release gate, §28 AC-B09):** a documented procedure and CI job copy the output to a **freshly provisioned VM/container image per supported OS** (no Wavey, no Roblox, no dev tools, minimal OS), launch with a display (software-GPU CI images, or a real GPU runner), play a scripted scenario, and run `--verify`. Missing system libraries are reported by a **dependency report** generated at build time (Linux: required shared libraries via ELF inspection; Windows: imported DLLs) and listed in the build report as runtime requirements.

### 10.13 Signing, notarization, installers (secondary but specified)

- **Pack signing** (optional): minisign-format Ed25519 signature over `manifest.json` (§23.5). Studio manages publisher keys in the OS keyring (upstream stores credentials via keyring/`oo7`, verified) or in an encrypted key file; keys are never stored in projects.
- **Executable signing** (Windows Authenticode, macOS Developer-ID + notarization): *integrations* that call the creator's installed platform tools with the creator's certificates; Wavey never holds or ships certificates. Documented limits: signing improves OS trust prompts; it is not DRM.
- **Installers:** Windows installer template (Inno Setup, adapted from `packaging/windows/RbxNative.iss`), macOS `.dmg`, Linux AppImage — generated only when the corresponding tool is available on the host.

### 10.14 Updates (creator-controlled, optional, later)

R1 has **no update mechanism in Game Builds**. A creator ships a new build. Later (M9) Wavey MAY provide an *optional* library in the Player for creators who host their own manifest feed: HTTPS only; signed manifest; hash-verified delta packs (content-addressed entries make a delta = "new payloads + new manifest"); path-traversal-safe; explicit user consent before download; rollback to the previous pack on failure. Wavey operates no update servers.

### 10.15 Dedicated server build

A profile with `kind: "server"` (post-R1) packages scenes, scripts, physics-relevant assets and data, can exclude client-only presentation assets when the creator opts in (`serverStripClientAssets`, default **false**, because static analysis cannot prove a script won't read an asset), and produces `server.json` (bind address, port, tick/step settings, max players, log paths). See §19.7.

---
## 11. Luau runtime and API

### 11.1 Principles

1. **Luau is central.** Keep upstream's Luau integration (Luau **0.748**, `mlua` 0.12.2 pinned to a git revision, vendored `luau0-src`; verified). Upstream tracks the Luau version "as live Roblox ships it"; Wavey MUST decide its own policy (D-22 in §29): *pin a Luau version per Wavey release* and upgrade deliberately, because a Game Build's behavior must not change under a creator.
2. **Familiar but Wavey's own.** The API feels like Roblox's (`game`, `workspace`, `Instance.new`, `task`, signals, `RemoteEvent`, services) because the object model and Local Run implement that shape — but Wavey publishes **its own documented API reference** with explicit support tiers (§11.4). Wavey documentation is written by Wavey from the reflection database plus its own descriptions; Roblox's Creator Documentation text (CC BY 4.0 — verified in upstream CREDITS) is not copied wholesale, and any reuse carries attribution.
3. **No blind copying.** Where Roblox behavior depends on Roblox infrastructure (accounts, catalog, cloud DataStores, moderation, teleport to other servers) or conflicts with standalone execution, Wavey defines **Adapted** or **Wavey-only** behavior, or marks the API **Unsupported** with a precise error.
4. **Compatibility is explicit and testable.** Each member has a tier; tiers are enforced at runtime and checked at build time.

### 11.2 Runtime execution `[UP]`

Verified properties inherited from `rbx_lua` / `rbx_sim`:

- Sandboxed Luau VMs; one VM for the server and one per local client (plus plugin VMs in Studio). No raw `io`/`os` library access for game scripts.
- Roblox's task scheduler semantics (`task.wait/spawn/defer/delay`), deferred signal behavior as measured, newest-connection-first handler order, `Heartbeat/Stepped/PreSimulation/PostSimulation/PreAnimation`, frame order and 60 Hz fixed step (§3.3).
- `require` of `ModuleScript`s, `RunContext` (Legacy/Server/Client), `Script`/`LocalScript` placement rules (`PlayerScripts`, `PlayerGui`, `Backpack`, `ReplicatedFirst`, `ServerScriptService`, `Workspace`).
- Events/signals: `Connect`, `Once`, `Wait`, `Disconnect`; `BindableEvent/Function`, `RemoteEvent/Function`, `UnreliableRemoteEvent` with Roblox's argument rules.
- Edit-context debugger (breakpoints, stepping, Watch, Call Stack), script profiler, Leak Finder, Remote Inspector.
- Output with per-peer/context labelling, runtime error → source-line links in the editor.

Luau features to verify in the sandbox (AUD-22): the native **`buffer`** library (required by `Wavey.Data`), `string.pack/unpack`, `utf8`, typed `require` of string paths, and loading precompiled bytecode (needed only for D-19).

### 11.3 Script types and execution contexts

| Context | Scripts | Where it runs | Available `Wavey` APIs |
|---|---|---|---|
| **Server** | `Script` (RunContext Legacy/Server), server `ModuleScript`s | Server VM (the host machine: same process in single-player; headless Player in dedicated mode) | `Assets`, `Data`, `Save`, `Game`, `Net` (host), `Debug` |
| **Client** | `LocalScript`, client `ModuleScript`s, RunContext Client | Client VM per local player | `Assets`, `Data`, `Save` (the player's own machine), `Game`, `Window`, `Settings`, `FileDialog` (if capability), `Net` (join), `Debug` |
| **Shared** | `ModuleScript` in `ReplicatedStorage` | Whichever requires it | Per requiring context |
| **Edit/Plugin** | Luau plugins (Roblox-style and native) | Per-plugin VM in Studio | None of the game APIs; plugin API (§21) |
| **Build** `[NEW]` | *Build scripts* (`.build.luau` in `build/scripts/`, listed in the profile) | Sandboxed VM driven by Wavey Build; no DataModel play, read-only project/asset/graph API, write only to the build workspace; **no network** | `Wavey.Build` (separate namespace; §21.4) |

### 11.4 Services, classes and the API coverage matrix

**Policy.** Every class and member in the reflection database is assigned a tier by a generated, committed table (`docs/wavey/api/coverage.json`) that the build analyzer, the Insert menu, autocomplete and the docs all read:

| Tier | Meaning | Runtime behavior |
|---|---|---|
| **Compatible** | Behavior intentionally matches the supported Roblox behavior; covered by Wavey tests (inheriting upstream's goldens where they apply). | Works. |
| **Adapted** | Same shape, different standalone semantics (documented). | Works as documented. |
| **Wavey-only** | New (`Wavey` service, extra properties). | Works. |
| **Unsupported** | Not implemented or impossible standalone. | Calling/reading raises `[WAVEY_E_UNSUPPORTED] <Class>.<Member>: not supported in Wavey. See <docs link>`; the build analyzer reports a static use as an error; autocomplete does not offer it and the Insert menu hides unsupported classes. |

Seed data: upstream's `docs/research/local-run/COVERAGE.md` + `studio-reach.tsv` generation tooling (verified present; Upstream claim 74% of members reachable by game scripts). Wavey extends the generator (`wavey api-coverage`) to emit tiers, and the Wavey docs site is generated from it. **Wavey publishes only what its own tests back.**

**Intended classification of notable services** (final lists are generated; this table fixes *policy*):

| Service/area | Tier | Wavey behavior |
|---|---|---|
| `Workspace`, `Lighting`, `Players`, `Teams`, `RunService`, `UserInputService`, `ContextActionService`, `TweenService`, `CollectionService`, `PhysicsService`, `SoundService`, `StarterGui/Player/Pack`, `ReplicatedStorage/First`, `ServerStorage`, `ServerScriptService`, `Debris`, `GuiService`, `LocalizationService`, `ContentProvider`, `Chat` (Local Run chat), `ProximityPromptService` | Compatible (subject to coverage matrix) | As upstream Local Run, minus Roblox-network coupling. |
| `DataStoreService`, `MemoryStoreService` | **Adapted** | Local backend under the game's save directory (§20); no online "Live" mode. |
| `TeleportService` | **Adapted** | Teleport between *scenes in the same game* (`Wavey.Game:LoadSceneAsync` is the preferred native API). |
| `HttpService` | **Adapted** | JSON helpers always; `RequestAsync/GetAsync/PostAsync` only for hosts in the game's declared `capabilities.network.http`, subject to the player's consent (§23.3). New work (no runtime HTTP exists in Local Run). |
| `Players` avatar/user APIs | **Adapted** | Local profile; avatar APIs return Wavey defaults; online user lookups unsupported. |
| `AssetService`, `InsertService` | **Adapted** | `CreateEditableMesh/Image*`, `CreateMeshPartAsync` local (as upstream); `LoadAssetAsync`/`InsertService:LoadAsset` accept **`wavey://` model assets** only; numeric Roblox ids unsupported. |
| `MarketplaceService`, `GamePassService`, `BadgeService`, `SocialService`, `VoiceChatService`, `AvatarEditorService`, `GroupService`, `PolicyService`, `FriendService`-like APIs (*non-exhaustive*) | **Unsupported** by design | Roblox platform services. No stubs that silently succeed. |
| `Wavey` | **Wavey-only** | §11.7. |

### 11.5 Runtime API level and deprecation

`runtimeApiLevel` (integer, §10.10) is stored in the manifest and the pack. Rules: bump on any incompatible change to a **Compatible/Adapted/Wavey-only** member's documented behavior; additive changes do not bump; deprecations are announced via the generated docs and build warnings for ≥ 1 level before removal; the Player refuses packs with a higher level than it supports (§8.7).

### 11.6 Reflection extension, type definitions and docs `[ADAPT]`/`[NEW]`

- **Single source of truth.** The reflection database (`rbx_reflection`) feeds the Properties panel, Explorer icons, serialization, plugin inspection **and** the generated Luau type definitions and API docs. Do not hand-maintain parallel lists.
- **Extending reflection.** Upstream's `rbx_reflection::overlay` merges a newer API dump over the bundled one (verified: add-only, with sanity thresholds). Wavey adds a **Wavey overlay** (a dump-format JSON authored by Wavey) defining the `Wavey` service, its sub-objects and Wavey-only members, plus an *availability layer* mapping each class/member to a tier. AUD-07 verifies that the overlay mechanism can introduce wholly new classes and that `rbx_lua` can bind them. **Fallback (D-05):** if new reflected classes cannot be hosted, expose `Wavey` as an injected global table and keep the same member shapes; the documented API remains identical except for the access expression.
- **Offline type definitions.** Upstream's script editor uses `luau-lsp`, built in at compile time, but its Roblox API **definitions and doc text are downloaded at run time** (verified in README/CREDITS). Wavey MUST NOT: it generates `Wavey.d.luau` (global types + services + Wavey API) from its reflection + tier tables with a build-time tool (`wavey_apigen`), **bundles** it with Studio, and configures `luau-lsp` to use only it. `luau-lsp` itself (MIT) is bundled; its binary is fetched **at Wavey's build time** by upstream's `build.rs` (verified: downloads a pinned release with a SHA-256 check) — Wavey's release CI must mirror/vendor that artifact so source builds need no network at runtime (AUD-17).
- **API reference:** generated Markdown/HTML in the repo and bundled offline in Studio (Help → API Reference), with tier badges and examples tested by the doc-test runner (§26).

### 11.7 The `Wavey` service `[NEW]`

Accessed as `local Wavey = game:GetService("Wavey")` (D-05). Errors are Luau errors whose message starts with a stable code: `[WAVEY_E_NOT_FOUND]`, `[WAVEY_E_UNSUPPORTED]`, `[WAVEY_E_PERMISSION]`, `[WAVEY_E_IO]`, `[WAVEY_E_LIMIT]`, `[WAVEY_E_FORMAT]`, `[WAVEY_E_INVALID_ARGUMENT]`. Yielding functions end in `Async`. Metadata functions are non-yielding (served from the in-memory manifest).

```lua
-- Types (documented, generated into Wavey.d.luau)
export type AssetKind = "Texture" | "Audio" | "Font" | "Mesh" | "Model" | "Material"
  | "Animation" | "Scene" | "Video" | "Data" | "Text" | "Script"
export type AssetInfo = {
  Guid: string, Path: string, Kind: AssetKind, Size: number, Hash: string,   -- Hash = SHA-256 hex of the payload
  ExposesSource: boolean,
}
```

**`Wavey.Assets` — typed resources.**

```lua
Assets:ResolveContent(path: string): string          -- → "wavey://<guid>" usable in any Content property; errors if unknown
Assets:Exists(path: string): boolean
Assets:GetInfo(path: string): AssetInfo?
Assets:List(prefix: string?, kind: AssetKind?): { AssetInfo }
Assets:PreloadAsync(paths: { string }, progress: ((loaded: number, total: number) -> ())?): { Failed: { string } }
Assets:LoadModelAsync(path: string): Instance        -- a fresh clone of a model/prefab asset's root
Assets:LoadEditableMeshAsync(path: string): EditableMesh      -- from a Mesh asset
Assets:LoadEditableImageAsync(path: string): EditableImage    -- from a Texture asset
```

Typed assets are normally used through ordinary properties: `part.MeshId = Assets:ResolveContent("assets/models/ship.glb#mesh:Hull")`, `sound.SoundId = …`, `Animation.AnimationId = …`, `Font.new(…)`. `ContentProvider:PreloadAsync` keeps working for `wavey://` content. Path alias grammar: `assets/path/to/file.ext` for a main asset and `assets/path/to/file.ext#<sub-asset-key>` for a generated sub-asset.

**`Wavey.Data` — generic binary/text access (no importer required).**

```lua
Data:Exists(path: string): boolean
Data:GetSize(path: string): number
Data:GetHash(path: string): string
Data:List(prefix: string?): { { Path: string, Size: number, Kind: AssetKind } }
Data:ReadBytesAsync(path: string): buffer           -- whole file as a Luau buffer
Data:ReadStringAsync(path: string): string          -- bytes as a Lua string (no encoding validation)
Data:OpenAsync(path: string): DataStream             -- for large files
-- DataStream: .Size: number, .Position: number
--   :ReadAsync(count: number): buffer   :ReadAtAsync(offset: number, count: number): buffer
--   :Seek(offset: number): ()           :Close(): ()
```

Rules: `Wavey.Data` can read **Data and Text assets byte-for-byte** (including *every* imported raw file, whatever its extension, and any file whose `include` is `always`) and **any typed asset whose `exposeSource` is true** (it returns the original source bytes). For typed assets without `exposeSource` it raises `[WAVEY_E_PERMISSION]` (their cooked payloads are engine-internal). It never touches the host filesystem. Reads are lazy, range-capable (stored entries are memory-mapped) and cached with a bounded budget; `Open` handles close automatically on script destruction.

**`Wavey.Save`** — §20. **`Wavey.Net`** — §19.

**`Wavey.Game`**

```lua
Game.Info: {
  GameId: string, Title: string, Version: string, BuildNumber: number, Publisher: string,
  RuntimeVersion: string, RuntimeApiLevel: number,
  Platform: "windows" | "macos" | "linux", Architecture: string,
  IsStudio: boolean, IsDevelopmentBuild: boolean, IsServer: boolean,
}
Game:LoadSceneAsync(name: string): ()          -- server context drives it; see §5.7
Game.SceneLoading: RBXScriptSignal<string>
Game.SceneLoaded: RBXScriptSignal<string>
Game:GetCapabilities(): { string }
Game:Quit(exitCode: number?): ()               -- client: closes the game after BindToClose; server (dedicated): stops
```

**`Wavey.Window`** *(client only)*: `SetMode(mode: "windowed"|"borderless"|"fullscreen")`, `GetResolution(): Vector2`, `SetResolution(size: Vector2)`, `SetVSync(on: boolean)`, `ModeChanged` signal. Cannot move/size the window outside the OS's rules; changes persist in settings.

**`Wavey.Settings`** *(client)*: `Get(key: string): any`, `Set(key: string, value: any)`, `Changed` signal. User-scoped preferences persisted in the config directory; keys namespaced by the game; JSON-compatible values only. Roblox's `UserGameSettings` continues to work (saved per user, as upstream does) and is the source for the escape-menu settings.

**`Wavey.FileDialog`** *(client; requires `capabilities.fs.userPickedFiles`)*: `PromptOpenAsync(options): { FileHandle }?`, `PromptSaveAsync(options): FileHandle?`; `FileHandle`: `Name`, `ReadAllBytesAsync(): buffer`, `WriteAllBytesAsync(data: buffer): ()`. Handles are opaque, valid only for the session, never expose or accept raw paths, and every prompt is a native OS dialog initiated by a user input event (rate-limited). This is the **only** way a game script touches files outside its own save sandbox.

**`Wavey.Debug`**: `Log(level, message)` (goes to the Player log and, in dev builds, the console), `GetBuildInfo()`; assertions use Luau's `assert`.

### 11.8 Resource loading: typed vs generic

| Need | Use | Notes |
|---|---|---|
| Show a texture/mesh/play a sound/animate | Ordinary properties with `wavey://` content (or `Assets:ResolveContent`). | Engine decodes and caches. |
| Insert a prefab | `Assets:LoadModelAsync`. | Clone semantics. |
| Parse a game-specific file (CSV, JSON, level format, save template, binary tables) | `Data:ReadStringAsync/ReadBytesAsync/OpenAsync`. | Any imported file works, even with no importer. |
| Read the user's own files | `FileDialog` (capability). | Broker only. |
| Persist player progress | `Save` (§20). | Writable sandbox. |

Project asset access (`Assets`, `Data`) is **always separate** from filesystem access (`FileDialog`, `Save`). Broader filesystem permissions, if ever added, MUST be explicit capabilities shown to the player (§23.3).

### 11.9 Events, signals, replication hooks `[UP]`

Inherited unchanged (§11.2). Wavey adds `Wavey.Game.SceneLoading/Loaded`, `Wavey.Settings.Changed`, `Wavey.Window.ModeChanged`. Remote communication uses Roblox-shaped `RemoteEvent/Function` (§19).

### 11.10 Hot reload (secondary)

- **R1:** *Restart Play* fast path and re-running a Play session picks up all saved changes. `ModuleScript` re-`require` on next require after restart.
- **Secondary (M6):** (1) **Asset hot reload** during Play in Studio when a source file is reimported: swap the affected texture/mesh/sound resource in place (upstream measures "reload" timings in `BENCHMARKS.md`, so a reload path exists). (2) **Live script reload**: saving a script during Play stops that script's threads, disconnects the connections it created, and re-runs it; state in other scripts is untouched; module scripts are re-required lazily; documented limits (script-owned connections must be tracked per script — Leak Finder already tracks connection origins; AUD-22). State the semantics in docs; never promise state preservation.
- Never in Game Builds.

### 11.11 Debugging and error reporting

Studio: Edit-context debugger and Local Run debugging tools (§25). Player: Luau errors write to the log with script path, line and traceback; dev builds can show an on-screen error overlay; release builds show nothing to the player unless the game does (but errors are always logged). `warn`/`print`/`error` go to the log with context (server/client). Crashes produce a crash log (§9.6).

### 11.12 Sandbox

No `io`, `os`, `debug` (beyond Roblox-permitted), `loadstring` (Roblox disables it by default; Wavey keeps it disabled), `dofile`, FFI, native library loading. All I/O goes through documented APIs governed by capabilities (§23.3). The earlier-draft idea of unrestricted script file read/write and native DLL loading is **rejected**.

---

## 12. Scene and object model

### 12.1 Model `[UP]`

The scene is an `rbx_dom::WeakDom`: a tree of `Instance`s (class, name, parent, children, typed properties, attributes, tags) described by `rbx_reflection`. Services are top-level children of the `DataModel` (`game`). Properties have defaults, types (`Variant`), serialization names and change events. Unknown classes/properties in loaded files are **preserved** (never dropped) and shown as read-only *unknown* data.

### 12.2 Services and containers

The standard container/service layout is inherited (Workspace, Lighting, Players, ReplicatedStorage, ReplicatedFirst, ServerStorage, ServerScriptService, StarterGui, StarterPack, StarterPlayer, SoundService, Teams, Chat, etc.). Replication boundaries (what reaches clients; `ServerStorage` and `ServerScriptService` never replicate) are upstream's measured behavior.

### 12.3 Objects creators need `[UP]`

Parts and meshes (`Part`, `MeshPart`, `UnionOperation`, `WedgePart`, …), `Model`, `Terrain`, `Camera`, lights (`PointLight`, `SpotLight`, `SurfaceLight`), `Sound`, `Attachment` and constraints, `Humanoid` and rigs, `Animation`/`Animator`, GUI objects, `ParticleEmitter/Beam/Trail`, `Decal/Texture`, `SurfaceAppearance/MaterialVariant`, `Script/LocalScript/ModuleScript`, `RemoteEvent/Function`, `BindableEvent/Function`, `Folder`, value objects, `Configuration`. Availability follows the coverage matrix (§11.4); Wavey's Insert menu lists only supported classes.

### 12.4 Prefabs and model assets `[NEW]`

A **model asset** is a Roblox binary model (`.rbxm` payload) registered in the asset database (from a dropped `.rbxm`, from *Save Selection as Asset*, or generated by an importer, e.g. a glTF prefab). Inserting it into a scene **copies** the instance tree (like Studio's insert); there is no live link in R1. *Linked prefab instances* (a prefab edited in one place updating all uses, with per-instance overrides) are secondary (§27.4) and, when added, are expressed with a reserved attribute (`WaveyPrefab = <guid>`) plus an override list, so scenes remain valid Roblox files.

### 12.5 Scene switching

§5.7. Scenes are independent DataModels; transitioning replaces the DataModel on server and clients and preserves players, the local profile and save state.

### 12.6 Streaming, large scenes `[UP]`

`Workspace.StreamingEnabled` streaming is implemented upstream (`rbx_sim::streaming`, server decides, link delivers). Upstream notes far meshes stay at LOD 0 (Upstream claim); automatic mesh LOD is not available. Large-scene budgets are tracked in the performance harness (§25).

---

## 13. Physics

### 13.1 Decision

**Keep Rapier.** Upstream's physics is `rapier3d-f64` 0.36 (with `parry3d-f64`; f64 chosen because places far from the origin lost sub-steps in f32), integrated with Roblox-style assemblies, material physics tables, constraints, Humanoids and goldens. Replacing it (e.g. with Jolt) would be a multi-month migration of `rbx_sim::physics` and every golden. Wavey does **not** switch on reputation or feature checklists (§3.5). A switch is only considered if the benchmark suite (§13.5) demonstrates a gap that is both important to Wavey's games and not reasonably fixable inside the existing integration.

### 13.2 Required capabilities and status

| Capability | Status | Notes |
|---|---|---|
| Rigid-body dynamics, anchored/unanchored, assemblies | `[UP]` | Rapier bodies per assembly; adaptive stepping fitted to goldens; 240 Hz in contact (Upstream claim). |
| Shapes | `[UP]` | Block, ball, cylinder, wedge, corner wedge (vertex layout unverified vs Studio per upstream notes), capsule (axis assumed), MeshPart per `CollisionFidelity` (Box/Hull/Default V-HACD/PreciseConvexDecomposition), unions (`rbx_csg`), terrain collision & water. |
| Collision detection/filtering | `[UP]` | `PhysicsService` collision groups; `CanCollide/CanQuery/CanTouch`; Touched/TouchEnded ordering. |
| Constraints & joints | `[UP]` (listed) | Hinge (motor/servo/limits), Prismatic, BallSocket, Rope, Spring, AlignPosition/Orientation, LinearVelocity, AngularVelocity, VectorForce, Torque, Weld. Other Roblox constraint classes (Cylindrical, Universal, Plane, Rod, Motor, …) **AUD-25** to confirm; unsupported ones are tiered *Unsupported* with clear errors. |
| Character controllers | `[UP]` Humanoid R6/R15 (walk, jump, climb, seats, swim, death) | `ControllerManager`-style controllers are **open upstream** (not implemented). Wavey R1 keeps Humanoid; a *Wavey enhanced controller* is secondary (§13.4). |
| Vehicles | `[ADAPT]` via constraints | Roblox has no dedicated vehicle solver; vehicles are constraint assemblies (hinge motors, springs) with `VehicleSeat` behavior to be verified (AUD-25). Rapier's built-in ray-cast vehicle controller is a *candidate* for a Wavey-only helper, **not promised**. |
| Ragdolls | `[ADAPT]` | `BallSocketConstraint` rigs work as joints; upstream states force-based `AnimationConstraint` simulation is **impossible** in its project. Wavey provides a documented ragdoll recipe (Motor6D → BallSocket conversion) as a template/plugin; no engine promise. |
| Spatial queries | `[UP]` (to verify) | `Raycast`, region/part-bounds queries, shape casts via parry. Exact API list: coverage matrix. |
| Fixed/adaptive timestep | `[UP]` | `PhysicsSteppingMethod = Fixed` available. |
| Determinism | Partial | Same-machine, same-build `.rbxnrec` replay reproduces runs with a per-frame hash; cross-platform bit-exactness is **not promised**. |
| Physics debug visualization | `[UP]`/`[ADAPT]` | Editor shows constraints/attachments; collision-shape/contact visualization in Play is secondary. |

### 13.3 Out of scope as baseline

Soft bodies, cloth, fluids, destruction, GPU physics. Not promised anywhere; revisit only after a justified product need and a backend capable of it.

### 13.4 Character feel

Movement feel is determined by controller logic (acceleration, friction, slopes, step handling, jump, network authority, animation), not the solver alone. Wavey MUST NOT silently change feel between versions: Humanoid behavior is frozen by goldens (`conformance` tests such as `SwimMove`, `Humanoid*`). A **"Wavey enhanced" controller** (configurable acceleration curves, jump buffering, coyote time, moving-platform handling) is a *secondary* deliverable shipped as an opt-in module, never replacing Humanoid.

### 13.5 Physics benchmark suite `[NEW]`

An automated benchmark scene set (stored in the repo, deterministic, run in CI nightly and on demand) containing: 1,000 and 10,000 mixed sleeping/active bodies; box stacks; fast projectiles (tunneling check); compound assemblies; a 100-body constraint ragdoll chain; a constraint-based vehicle on a suspension course; a moving platform; stairs; steep slopes; dense contact piles; a character-controller course. Measures: frame and step time, CPU scaling, memory, contact/constraint counts, tunneling, sleep behavior, repeatability. Upstream's bench harness (`scripts/bench.sh`, `BENCHMARKS.md`) and load-test bots (`rbxlua loadtest`) are the base. Outcome envelopes are stored as files; a demo video is not a benchmark.

---

## 14. Rendering and materials

### 14.1 Decision

**Keep `rbx_viewer` on wgpu.** It is the renderer used by the editor, the standalone viewer and Local Run; it has a headless host, a GUI renderer, terrain, skinning, shadows and calibrated lighting (Upstream claim: mean ΔE 1.55 over 76 scenes against the real client). Direct Vulkan/Metal/DX rewrites, Diligent/bgfx, or a deferred pipeline are out of scope absent measured blockers.

### 14.2 Capabilities (status)

| Capability | Status | Notes |
|---|---|---|
| Lighting, sun/ambient, shadows (incl. culled big-map shadows), local lights | `[UP]` | `Lighting` service properties as upstream. |
| Sky (6-face skybox), `Sky`, atmosphere-like effects | `[UP]` / **AUD-09** | Default sky textures come from `rbxasset://` ⇒ **Core Content replacement required** (§7.8). |
| Post effects | `[UP]` verified: **bloom, color correction**; others (depth of field, sun rays, atmosphere) **AUD-25** | Quality tiers via `QualityLevel` + `FrameRateManager`. |
| Materials | `[UP]`/`[ADAPT]` | `Enum.Material` texture packs (colour, normal, metalness, roughness) are **Roblox-published assets** (`rbx_materials` is a table of asset ids) ⇒ **Wavey Core Content must supply replacement pack textures** for every material Wavey advertises (CC0 sources; unmapped ones fall back to flat colour with a once-per-material warning). `SurfaceAppearance` and `MaterialVariant` (project textures) are the Wavey PBR path. |
| PBR from imported models | `[NEW]` | glTF metallic-roughness materials import as `SurfaceAppearance` with ColorMap/NormalMap/MetalnessMap/RoughnessMap; the packed MR texture is channel-split at import (glTF: roughness in green, metalness in blue). Emissive/occlusion/alpha-mode mapping documented with unsupported cases warned. |
| Decals, textures, particles, beams, trails | `[UP]` | Default particle textures need Core Content. |
| Meshes, skinned meshes, `EditableMesh` | `[UP]` | `rbx_mesh` (v1.00–7.00), skinning shader, FACS; far meshes stay LOD 0 (claim). |
| Terrain (smooth voxel, water, grass) | `[UP]` | |
| Unions (CSG) | `[UP]` | Legacy-union resolver is a port of MIT `csg.js`; exact Roblox CSG results are out of scope. |
| Cameras | `[UP]` | `Camera`, modes, perspective + orthographic (orthographic is behind an upstream "beta" flag mirroring Studio; Wavey enables it by default after verification). |
| Quality levels & automatic frame-rate management | `[UP]` | Exposed in Player settings. |
| `ViewportFrame` | `[UP]` | |
| Environment lighting from HDR images | `[NEW]` secondary | Image-based lighting would need a new renderer path (cubemap prefiltering). HDR/EXR files are accepted by import (§6.9) but unused until this lands. |
| Ray tracing, SSR/SSAO/TAA, GPU-driven culling, deferred path | not promised | Long-term/optional only after measurement (§27.4). |

### 14.3 Honesty rule

Rendering fidelity claims quoted from upstream describe matching *Roblox's* look. Wavey's own acceptance is "renders its templates and sample projects correctly on the supported GPU/OS matrix with Core Content" (§28). **D-17:** because upstream states the lighting/material behavior was fitted using studies of Roblox's shader sources (README Thanks section) and the renderer reproduces a proprietary look, Wavey MUST obtain a legal review of the renderer's lineage before the first public release; the outcome may require rewriting specific shader code (§24.7).

### 14.4 Player rendering responsibilities

Surface creation/presentation, resize, vsync modes, device-lost handling, shader/pipeline cache in the user cache dir, graceful adapter errors (§9.10), quality setting persistence. GPU timestamp profiling is secondary (verify wgpu timestamp-query availability per adapter).

---

## 15. Animation

### 15.1 Existing `[UP]`

`rbx_animation` (≈18k lines): `KeyframeSequence` authoring and playback, `Animator`/`AnimationTrack` (weights, priorities, looped, speed), **Animation Graph**, `rbx_autorig` (auto-rigger), Motor6D/joint playback, character animation (upstream's own `Animate` script and R6/R15 rigs, emotes). Studio has the Animation Editor and Sequence Editor. Upstream: published `Animation.AnimationId` playback downloads from Roblox on each play (cache keeps it).

### 15.2 Wavey animation assets `[ADAPT]`

An **Animation asset** is a `KeyframeSequence` stored as a Roblox binary model payload. `Animation.AnimationId = wavey://<guid>` resolves through the asset layer to the payload (no Roblox download). Authoring in the Animation Editor saves to an animation asset in the project (`assets/animations/*.rbxm` with a `.wavemeta`). Roblox-published animations cannot be fetched by Wavey builds (§7.9).

### 15.3 Import of external skeletal animation (secondary, M6)

glTF/FBX/BVH skins and animations → Wavey animation assets: map the source skeleton to the target rig (R6/R15 or a custom `Motor6D`/skinned rig), resample curves to keyframes with documented tolerance, preserve events as `KeyframeMarker`s, warn on unsupported features (blend shapes beyond FACS, IK constraints). Until implemented, such files import as raw data and static geometry only. Fidelity is **not promised for arbitrary DCC output** (§6.9). The corpus of real-world fixture rigs (CC0) is the acceptance base.

### 15.4 Pipeline order

Animation pose evaluation → root motion (only when a script/rig explicitly drives it; avoid double application) → physics step → constraint/ragdoll blending (script-controlled) → skinning at render. This order is upstream's frame order (§3.3); Wavey documents it and tests it with an animation golden.

### 15.5 Not promised

IK solvers (`IKControl`-class behavior), retargeting between arbitrary skeletons, runtime animation compression/streaming, root-motion pipeline beyond Roblox semantics. They are candidates only after a measured product need.

---

## 16. Audio

### 16.1 Existing `[UP]`

Local Run models sound as `Voice`s over decoded `Clip`s: OGG Vorbis, MP3, WAV, FLAC (symphonia, pure Rust); 2D and 3D playback, rolloff modes, equal-power panning (measured), loudness curves fitted to real-client measurements, `Sound` and the `Audio*` API instances (as upstream states), `SoundGroup` behavior per coverage matrix, WebM video with Opus, text-to-speech. Device output is `cpal` 0.15 in the **editor** only.

### 16.2 Player audio output `[NEW]`

`wavey_player` owns a cpal output stream: device enumeration/selection, master volume and per-group volume from settings, device hot-swap, underrun handling, and a no-audio fallback (log once; the game continues). The mixing model stays in `rbx_sim` (Voices); the Player provides the callback that mixes them. Spatial audio parameters and listener come from the client camera as upstream does.

### 16.3 Streaming and memory `[NEW]`

Upstream decodes whole clips into memory. For long music this is unacceptable at scale (a 5-minute stereo 44.1 kHz clip is ≈ 26 M samples ≈ 106 MB as `f32`). Wavey adds a **streaming decode path** (D-20): assets above a size/duration threshold (default: > 10 s or > 4 MiB, configurable per asset via import setting `streaming: auto|always|never`) are decoded incrementally on an asset worker into a ring buffer feeding the voice; seeking and looping are supported; memory is bounded. Short effects stay fully decoded. `symphonia` supports packet-wise decoding, so this is feasible without new codecs (AUD-24 verifies integration points in `Clip`/`Voice`).

### 16.4 Effects and environment

Reverb/EQ/other `SoundEffect` and `AudioEffect` classes: **to be listed from the coverage matrix (AUD-25)**; unsupported ones tier *Unsupported*. Doppler: not promised unless present. No third-party audio middleware dependency.

### 16.5 Tooling

Asset audio preview (waveform, loop, duration; secondary: trimming/loudness metadata), Sound emitter placement via normal `Sound` instances in parts/attachments, Studio audio device selection and a debug overlay for voice count (upstream lists "Audio debug tools" as planned; Wavey does it in M6). Voice chat is **not planned**; if ever added it needs an explicit permission and privacy design.

---

## 17. Runtime UI and UI editor

### 17.1 Separation

- **Editor UI** = GPUI/GPUI Kit (`rbx_studio`). Used only in Studio.
- **Runtime game UI** = Roblox-style GUI objects rendered by `rbx_viewer`'s GUI renderer (layout via `taffy`, text via `cosmic-text`, plus `rbx_sim::gui` for the core GUI model). Used in Studio's Play **and** in the Player.

These are different systems and MUST remain so. No Qt, Dear ImGui or RmlUi is introduced.

### 17.2 Runtime UI features `[UP]` (verified at class level; exact coverage by matrix)

`ScreenGui`, `SurfaceGui`, `BillboardGui`, `Frame`, `ScrollingFrame`, `TextLabel/Button/Box`, `ImageLabel/Button`, `ViewportFrame`, `VideoFrame`, layout objects (`UIListLayout`, `UIGridLayout`, `UIPadding`, `UIScale`, `UIAspectRatioConstraint`, `UICorner`, `UIStroke`, `UIGradient`, …), `UDim2` scale/offset, anchors, clipping, `ZIndex`, localization via `LocalizationService`/`LocalizationTable`, GUI navigation (keyboard/gamepad). Known upstream approximations (claims): text stroke and `MaxVisibleGraphemes` approximate; `StyleSheet` state selectors, `@Query` and property transitions **parse but never apply**; `UIPageLayout` reads as one page with no transition. These are listed in Wavey's coverage matrix as *Adapted* or *Unsupported* until fixed.

### 17.3 UI editor `[UP]`

Upstream's UI Editor (canvas, live layout) is kept; its Figma import is removed (A-8, D-25). Wavey adds: device/aspect presets and safe-area preview (secondary), reusable UI component prefabs (model assets), and project-asset pickers for image/font fields. Editor property model = runtime object model (no second UI description).

### 17.4 Accessibility and localization

Localization via upstream tables is kept. Accessibility of *runtime game UI* (screen-reader exposure, scalable text) is **secondary**: text scaling and reduced-motion honor upstream settings (`UserGameSettings`); screen-reader support is long-term (needs a platform accessibility layer). Editor accessibility follows upstream's work (keyboard traversal fixes are verified in the source).

### 17.5 Fonts `[ADAPT]`

Roblox fonts are described by a **font family JSON** (`rbxasset://fonts/families/*.json` listing faces by weight/style). Verified in `rbx_viewer`/`rbx_dom`: `Font { family: <content uri>, weight, style }`. Wavey:

- Ships Core Content font families (OFL) under `rbxasset://fonts/families/…` aliases so Roblox-style scenes resolve offline (§7.8).
- On importing a TTF/OTF, generates a **family descriptor asset** referencing the imported face file(s) by `wavey://` and registers it; `Font.new("wavey://<family-guid>", weight, style)` works; multi-face families can be assembled in the Asset Manager.
- Verification item AUD-14: confirm the text stack accepts families whose faces are project assets rather than `rbxasset://` content, and that `fontdb`/`cosmic-text` receive the bytes without writing temp files.

---

## 18. Input

### 18.1 Existing `[UP]`

`rbx_sim::Input` models keyboard, mouse (with `MouseBehavior`: default/lock-center/lock-current), mouse wheel, gamepads 1–8 (plug/unplug, buttons by `Enum.KeyCode` names, sticks via sensors), touch-equivalent events and motion `Sensor`s; `UserInputService`, `ContextActionService`, the newer `InputContext/InputAction/InputBinding` system (verified `input_actions` module in Studio), keyboard/gamepad GUI navigation. Studio's Controller Emulator exists but depends on host tools not available in sandboxed builds.

### 18.2 Wavey Player requirements `[NEW]`

- **Keyboard/mouse/text:** winit → `Input`; IME composition for `TextBox` (AUD-04 verifies winit IME wiring); cursor lock via winit/pointer-lock where supported (Wayland caveat inherited: pointer lock not supported on Wayland by upstream's backend; Player uses winit's confine/lock where the platform provides it and documents the limitation).
- **Gamepad:** a new dependency (D-21: candidate `gilrs`), mapping to Roblox `KeyCode` names and standard layouts; hot-plug; deadzones/rumble optional. Verify license and platform coverage at selection.
- **Rebinding:** an *Input settings* page (R2) writing per-user overrides of `InputAction` bindings and `ContextActionService` default keys the game chooses to expose; stored via `Wavey.Settings`.
- **Touch/mobile/VR:** out of scope.

### 18.3 Studio

Studio's own shortcut remapping (upstream store) is kept; Wavey's defaults add Build commands (§4.4).

---
## 19. Multiplayer and networking

### 19.1 Scope and tiers

Multiplayer is **optional** and never requires a Wavey-operated service. It is split deliberately:

| Tier | Capability | Milestone |
|---|---|---|
| **Core (R1)** | Single-player games; **local server/client testing inside Studio** (Server & Clients with 1–8 local players in one process, simulated link with latency/jitter/loss) `[UP]`. | inherited |
| **Secondary (M7)** | Dedicated server mode (headless Player); direct-connect (IP:port) clients; LAN discovery; real transport between processes/machines; listen-server hosting from inside a game; server-side validation tooling; documented hosting. | M7 |
| **Long-term** | Relay/NAT-traversal helpers, invite codes through a creator-run or third-party relay, host migration, client-side prediction beyond Roblox semantics, interest-management tuning, voice. | after M7 |

The document does **not** commit to player-count limits, a bespoke wire protocol, or latency guarantees. Those are derived from measurements (§19.9) and recorded per release.

### 19.2 What exists and what is missing (verified, §3.3)

Exists: separate server and client VMs/DataModels; Roblox-shaped replication rules (server → client changes in order at end of server frame; new instances with properties then children; `ServerStorage`/`ServerScriptService` never replicate; client changes don't replicate except owned physics, humanoid state and animation tracks; remotes both ways; reliable ordered stream; unreliable remotes may be lost/overtake; `ReplicatedFirst` loads before the rest; StreamingEnabled with server-decided streaming); a simulated link; `rbx_sim::remote` (thin remote-viewer protocol, `VERSION = 5`, LZ4-compressed frames); load-test bots; Remote Inspector; Network Simulator over the run's own link.

Missing (Wavey new work): a **transport between processes/machines**, a **serializable wire form** for the existing in-memory packets (AUD-23 determines whether `rbx_lua::server::{Packet, Wire}` and `rbx_sim::link::Pipe` messages can be encoded as-is), a **dedicated server mode**, session discovery, connection management (handshake, timeouts, reasons, reconnect), authentication options, rate limiting and server-side hardening, and hosting documentation.

### 19.3 Replication model

Wavey adopts upstream's **measured replication semantics** (§19.2) as the specification of behavior: that is what Roblox-shaped scripts expect and what the goldens test. Wavey adds only: (a) real transport; (b) explicit **limits** (payload size, rate per remote, queue depth), configurable and enforced on the server; (c) clear **disconnect reasons**; (d) a documented list of *differences from Roblox* where standalone semantics apply (e.g. no Roblox-platform throttling numbers; limits are Wavey's own and documented).

Authority: the server is authoritative. Clients are untrusted. Network ownership of physics follows upstream (owned parts' physics replicate from the owner; the server may reassign/disable). Remote calls validate on the server; `rbx_audit`'s remote-security rules run in Build preflight (§10.4).

### 19.4 Transport abstraction (decision D-10)

Define a Wavey-owned `Transport` interface (listen/connect, reliable ordered stream(s), unreliable datagrams, connection events, per-peer statistics) so replication code never depends on a networking library. Backends:

1. **In-process** (existing simulated link) — tests and Studio.
2. **Loopback/real network** — new.

Candidate real transports (prototype and compare; D-10): **QUIC (`quinn`)** — provides TLS 1.3 encryption, multiple reliable streams, unreliable datagrams, congestion control; `quinn 0.11.x` already appears in `Cargo.lock` transitively (verify provenance, features and license at selection) — versus a **UDP game-networking library** (reliable/unreliable channels; e.g. renet-class crates) with encryption layered separately. Selection criteria: needs reliable ordered + unreliable; encryption without custom crypto; behavior on Windows/macOS/Linux firewalls; dependency weight and license; maturity; ease of simulating loss/latency in tests; no required central service. **No wire format is invented before replication semantics are serialized and tested**; the handshake carries an explicit **protocol version integer** with refuse-newer semantics, mirroring the existing `rbx_sim::remote::VERSION` pattern, and the concrete number starts at 1 on first release (a counter, not a promise).

### 19.5 Session discovery and joining

- **Direct connect:** `host:port` (and IPv6). Always available.
- **LAN discovery (optional):** mDNS/DNS-SD or UDP broadcast announcing game id, title, version, player count, port. User-visible; never silently enabled. Games opt in via `Wavey.Net:Discover`.
- **Join by code:** requires a rendezvous/relay and is a **long-term, third-party-or-creator-run** option behind an adapter interface; not baseline.
- **NAT traversal / UPnP / NAT-PMP:** optional, explicit, user-visible, never automatic; relay adapters are the long-term path.

### 19.6 Authority, security, connection handling

- Encryption in transit comes from the chosen transport (TLS/DTLS-class). Server identity: **self-generated certificate with fingerprint pinning** (shown in the host UI; shared out-of-band or via LAN announce) or a CA certificate provided by the host. No invented token formats: optional **join secret** (shared passphrase mixed into the handshake via a standard PAKE or sent over the already-encrypted channel — decision recorded with the transport spike).
- Handshake: protocol version, `gameId`, game version and pack manifest hash (so mismatched builds are rejected with a clear reason), runtime API level.
- Per-connection and per-remote **rate limits, payload caps, queue caps**; misbehaving clients are disconnected with a reason.
- Timeouts, keepalives, graceful leave (`PlayerRemoving`), **no reconnect in M7 baseline** (secondary), **no host migration** until an authority and state-transfer design exists (long-term).
- `Wavey.Net` capability `network.multiplayer` must be declared; the Player shows a first-run consent for hosting/joining and for listening sockets (firewall prompts are the OS's).

### 19.7 Dedicated server (M7)

`waveyplayer --server --port N [--bind ADDR] [--max-players N] [--config server.json]`: headless (no window, GPU, audio); loads the server pack; simulation + replication only; logs to the log directory (and stdout); handles SIGTERM/Ctrl-C with `BindToClose`; exposes a local-only admin interface is **not** included in M7. `server.json` (illustrative): bind, port, name, max players, tick settings, rate limits, log level, data directory, join secret reference. `max-players` has **no built-in cap**; documentation lists *measured* capacity from the load-test harness for the reference scenes, never a guarantee. Packaging: the dedicated-server profile (§10.15). Deployment guides (systemd unit, container image example, firewall notes) are documentation deliverables.

### 19.8 Studio support

Keep Server & Clients, Network Simulator (`[UP]`), Remote Inspector. Add: *Connect to server* and *Host in Studio* testing against a real transport; a pack-based dedicated-server test runner for CI (`wavey test-server`).

### 19.9 Testing

Deterministic simulated-network tests (latency, jitter, packet loss, reordering, disconnects) using the existing link and a transport-level fault injector; loopback integration tests; upstream's bot-based load test (`rbxlua loadtest` / Load test dock) adapted to run against a real dedicated server, recording server step time, memory, bandwidth. Capacity statements in release notes cite these runs.

---

## 20. Persistence and save data

### 20.1 Principles

Local-first; per-game sandbox; atomic writes; versioned schemas; never beside the executable; no cloud dependency; no claim of tamper-proofing.

### 20.2 `Wavey.Save` API `[NEW]`

```lua
local Save = Wavey.Save                                  -- context-local: persists on the machine running this context
Save:GetSlot(name: string): SaveSlot                      -- name matches [A-Za-z0-9._-]{1,64}
Save:ListSlots(): { SlotInfo }
Save:DeleteSlot(name: string): ()
Save.WriteFailed: RBXScriptSignal<string, string>         -- slot, error code

type SlotInfo = { Name: string, Modified: number, Size: number, SchemaVersion: number }

SaveSlot:ReadAsync(): (any?, SlotInfo?)                   -- nil if the slot is empty; verified; falls back to a valid backup (logged)
SaveSlot:WriteAsync(value: any, schemaVersion: number?): ()      -- JSON-compatible value
SaveSlot:ReadBytesAsync(): (buffer?, SlotInfo?)
SaveSlot:WriteBytesAsync(data: buffer, schemaVersion: number?): ()
SaveSlot:GetInfo(): SlotInfo?
SaveSlot:Exists(): boolean
SaveSlot:Delete(): ()
SaveSlot:ListBackups(): { { Id: string, Modified: number, Size: number } }
SaveSlot:RestoreBackupAsync(id: string): ()
```

JSON-compatible values: `nil`, booleans, finite numbers, valid UTF-8 strings, arrays, string-keyed tables; cyclic or unsupported values (functions, Instances, userdata such as `Vector3`) raise `[WAVEY_E_INVALID_ARGUMENT]` (a documented helper module converts common datatypes). Slot size cap default 64 MiB (configurable per game in capabilities/profile).

### 20.3 Storage format and guarantees

```text
<saves>/slots/<name>/current.wsave      # header + body
<saves>/slots/<name>/backup-<n>.wsave   # newest N (default 3)
<saves>/datastores/…                    # DataStoreService local backend (§20.4)
<saves>/.lock                           # advisory lock for the whole save root
```

`.wsave`: magic `WSAVE`, a small JSON header (`formatVersion`, `contentType` `json|bytes`, `schemaVersion`, `created`, `modified`, `bodySize`, `bodySha256`), then the body. Writes: serialize → write `current.wsave.tmp` in the same directory → flush/fsync → rotate the previous `current` into the backup ring → atomic rename (`rename(2)` on Unix; `MoveFileExW` with replace + write-through on Windows) → fsync the directory where the OS supports it. On open: remove stale `.tmp`; verify `bodySha256`; if `current` is invalid use the newest valid backup and log it; if none, report an empty slot with a `corrupt` flag rather than returning partial data. Writes happen on the save-writer thread, debounced per slot; the game receives completion via the yielding call or `WriteFailed`. **Close/crash safety:** a crash during write leaves either the old or the new file complete; never a truncated `current`.

**Schema versions** are the game's responsibility: the number is stored and returned; the game migrates in Luau. A newer-than-expected number is returned unchanged for the game to refuse or handle.

### 20.4 `DataStoreService` compatibility `[ADAPT]`

Upstream's local DataStores (verified: kept per place under `<config>/local-run/<place>/`, modes Kept/Fresh/Live/Off, with player test purchases) move to `<saves>/datastores/` keyed by `gameId`; "Live" (Open Cloud) is **removed** from Wavey. Semantics of `GetAsync/SetAsync/UpdateAsync/IncrementAsync/RemoveAsync`, `OrderedDataStore`, MemoryStore and request-budget errors follow upstream's local behavior (tested by upstream goldens where recorded). Local DataStore *file format* and atomicity are audited (AUD-12); if not atomic-write safe they are migrated to the same atomic write routine. In multiplayer, DataStores belong to the **server context's machine**; a player's own machine never hosts shared data. Documentation states that DataStores are the Roblox-compatible API and `Wavey.Save` is the Wavey-native one; new games SHOULD prefer `Wavey.Save`.

### 20.5 Identity and migration of saves

`UserId` for DataStore keys = the local profile's id (Local Run's Roblox-id-based identity is replaced, §9.6). If a creator changes `gameId`, `previousGameIds` lets the Player copy/migrate old saves **with a visible notice**, never silently.

### 20.6 Import/export, backups, encryption

- **Import/Export:** `Save:ListSlots` + `ReadBytesAsync` with `FileDialog` lets a game implement export; Studio provides a *Saves* inspector to open the saves folder of a project's last Play/Build (view and delete slots).
- **Encryption (secondary):** optional per-slot encryption using a **key the game supplies at runtime** (e.g. derived from a player passphrase with Argon2id via a Wavey helper). Wavey never stores the key. The HMAC/AEAD tag gives *corruption and casual-edit detection*, not tamper-proofing: the player controls the machine (§23.5).
- **Cloud saves:** adapter-based, creator-selected, post-R1; Wavey operates none.
- **Settings and logs** live beside saves per §9.9, not inside slots.

---

## 21. Plugins and extensibility

### 21.1 What exists (verified)

- **Roblox-style plugins** run in Studio from rbx-native's plugin folder (and optionally Studio's own): `.lua/.luau` files or `.rbxm/.rbxmx` with `Script`s; an allow-listed subset of the Roblox `plugin` API (toolbars/buttons, plugin actions and menus, dock widgets (drawn by the editor's own GUI renderer), settings, `Selection`, `ChangeHistoryService`, `HttpService` requests with per-host asking, `RunService`, `CollectionService`, `Handles/ArcHandles/*HandleAdornment` with input, `plugin:CreateFloatingWidget`, color pickers, `DebuggerManager`).
- **Native plugins** (`plugin.toml` + entry): **Luau** (same sandbox plus an `rbxnative` global: `command`, `notify`, `hasPermission`) or **WebAssembly** under `wasmtime` 49 with a fuel budget per call, a 64 MiB memory cap and one JSON host call (`rbxn.call`) whose methods are gated by permissions; exports `memory`, `rbxn_alloc`, optional `rbxn_start`, `rbxn_command`.
- **One permission model** (`rbx_permissions`): capabilities `dom.read`, `dom.write`, `selection`, `debugger`, `scripts`, `http:<host>`; policy/store; MCP clients and plugins share it; user changes persist.
- A **Manage Plugins** dialog, per-plugin VMs, error listing, example plugins (`examples/plugins/{roblox,native}`).
- An **MCP server** exposing editor tools to AI assistants under the same permission model (upstream states it works with Local Run too).

### 21.2 Plugin kinds in Wavey

| Kind | Runs | Trust | Status |
|---|---|---|---|
| Studio plugin — Roblox-compatible Luau | Studio, per-plugin VM | Permission-gated sandbox | `[UP]` (kept; Roblox-only calls tiered per §11.4) |
| Studio plugin — native Luau | Studio, per-plugin VM | Manifest permissions | `[UP]` |
| Studio plugin — native WASM | Studio, `wasmtime` | Manifest permissions + fuel/memory caps | `[UP]` |
| **Build script** | Wavey Build, sandboxed Luau/WASM | `build.hook` permission | `[NEW]` (M8) |
| **Importer plugin** | Studio/CLI, WASM | `import.provide` permission | `[NEW]` (M8) |
| Game packages (reusable ModuleScripts/assets) | Game runtime | Trusted as part of the game (creator's choice) | `[NEW]` secondary (§21.5) |
| Native dynamic libraries (`.dll/.so/.dylib`) | — | — | **Not supported** (§21.9) |

### 21.3 Discovery, installation, trust

- **Locations:** user plugin directory (`<config>/plugins`, upstream convention, rebranded) and an optional project `plugins/` directory.
- **Project-local plugins are disabled until the user enables them for that project** (a prompt on first open lists each with its requested permissions and a content hash). Opening a project never runs plugin or game code on its own (§5.3, §23.8). A project in **Safe Mode** (`--safe-mode`, or choice in the open dialog) loads with all plugins and Script Sync disabled.
- **Install:** *Install plugin from file/folder*; no online catalog. Upstream's Popular-plugins/Creator Store install flow (fetches from Roblox) is `[REMOVE]`d.
- **Provenance:** plugin id (from manifest), version, SHA-256 of its files; a changed hash re-prompts consent.

### 21.4 Extension points

| Extension | Mechanism | Status |
|---|---|---|
| Menus, commands, shortcuts | `command.register`, plugin actions/toolbars | `[UP]` |
| Panels | Roblox dock widgets + floating widgets (editor-drawn GUI); a native panel API (layout via the GUI renderer) is secondary | `[UP]`/secondary |
| Gizmos/viewport tools | `Handles`/`ArcHandles`/adornments | `[UP]` |
| Property/asset inspectors | secondary | secondary |
| **Asset importers** | WASM host methods: `importer.register {id, version, extensions, detect}`, `importer.read` (read-only access to source bytes/stream), `importer.emit {kind, payload, deps, key}`, `importer.diagnostic`; same determinism and limit rules as built-ins (§6.7) | `[NEW]` M8 |
| **Additional resource types** | importer + runtime access via `Wavey.Data`; engine-level new renderable resource types are **not** pluggable | `[NEW]` |
| **Export/build extensions** | `Wavey.Build` API in build scripts: read graph/assets, add/exclude files, transform payload before packing, run validations, add notices; no network; writes confined to the build workspace | `[NEW]` M8 |
| Workflow automation | Luau/WASM plugins; the `wavey` CLI; MCP (local) | `[UP]`/`[NEW]` |

### 21.5 Packages (reusable modules/assets) `[NEW]`, secondary

Minimal, offline-first package manager: `packages/` plus `wavey.packages.json` lockfile (name, version, source, SHA-256); sources are local paths and Git URLs (explicit user action; Git is invoked as an external tool the user has); offline cache; license metadata surfaced in builds; semantic versions with conflict reporting. No central registry. Upstream's Wally/Argon integrations (`api.wally.run`, Argon sync) are **optional** and off by default in Wavey because they contact external hosts; they remain available through the network policy when the user enables them.

### 21.6 Permissions

Existing capabilities plus: `project.read`, `project.write.assets`, `fs.project` (read project folder), `import.provide`, `build.hook`, `ui.native-panel` (secondary). Rules: least privilege; requested in the manifest, granted per plugin per machine (project-local plugins per project); revocable; shown in Settings › Permissions (upstream's page); permission prompts for script injection and new HTTP hosts as upstream; denied calls return an error, never silently succeed. A permission is never granted by content found inside a project or pack.

### 21.7 Error isolation

One VM per plugin; WASM fuel and memory limits; per-call watchdog for Luau plugins (timeout then terminate that plugin's VM with a visible error); panics and traps are contained at the host boundary; a failing plugin is disabled and listed with its last error; plugin instances are parked outside the place so they never reach saved scenes, Explorer or undo history (upstream behavior).

### 21.8 Versioning

`plugin.toml` adds `wavey_api` (integer level), `min_studio`, and for WASM an exported `wavey_abi_version() -> i32`. Studio refuses incompatible plugins with an explanation. The Studio plugin API level is independent of the runtime API level.

### 21.9 Native plugins: explicitly not supported

Rust has no stable ABI across compiler versions; loading arbitrary native code into the editor gives it full user privileges and defeats the permission model. Wavey will not load native libraries in R1–M9. If a future need justifies it, the design would be a **stable C ABI, out-of-process by default, signed or explicitly trusted per install, with prominent warnings** — and still not "safe".

---

## 22. Roblox project migration

### 22.1 Honest scope

Wavey **preserves useful compatibility** with Roblox content; it does **not** promise perfect conversion or that a Roblox game will run unchanged. Migration imports what can be represented and **reports what cannot**.

### 22.2 What upstream gives (verified)

Binary and XML read/write of `.rbxl/.rbxlx/.rbxm/.rbxmx` with round-trip tests and preserved unknown data; reflection from the public API dump; scripts (Luau sources inside the DOM); scene/instance structures; Roblox `.mesh` v1.00–7.00; voxel terrain; KeyframeSequences; material tables; `SurfaceAppearance`/`MaterialVariant`; GUI objects; sounds; the Local Run API-coverage numbers and a script/remote security audit. Not available offline: the *assets themselves* (`rbxassetid://`), which live on Roblox.

### 22.3 Workflow `[NEW]`

*File › Import Roblox Place/Model into Project…* (or open a Roblox file and choose *Import into project*):

1. **Parse** into a DOM; unknown classes/properties preserved as opaque data (visible, never dropped).
2. **Create/select a project**; the place becomes a scene (`scenes/<Name>.rbxl`), models become model assets; embedded scripts stay in the scene.
3. **Classify** using the coverage matrix (§11.4): per class/property/service → Compatible/Adapted/Unsupported.
4. **Scan scripts** (Luau parser + coverage matrix): unsupported services/members, Roblox-identity/economy/DataStore-live assumptions, `require(<assetId>)`, `loadstring`, HTTP use, `MarketplaceService`, `TeleportService` to other places, `HttpService` to unknown hosts.
5. **Inventory assets**: every `rbxassetid://`, `rbxthumb://`, `rbxasset://` reference by property/class, with counts and what is needed to localize each.
6. **Report**: JSON + an in-editor panel and HTML export listing errors, warnings, info, each with **exact location** (script path:line, instance path, property) and a recommended remediation, plus a summary score of *runnable-as-is* vs *needs changes* (counts, not a marketing percentage).
7. **Open** the migrated project with unsupported content visible and flagged; nothing silently deleted.

### 22.4 Roblox-hosted assets and optional online actions

Default behavior: no Roblox network access (§4.3); Roblox-hosted references render as placeholders and are build errors (§10.4, D-09). To migrate a game with its art, the user has lawful routes: (a) supply their **own source files** and *Replace reference with project asset*; (b) for assets **they own**, explicitly opt in to **Roblox Compatibility Services** (a separate, default-off module) and use their **own** Open Cloud credentials to download specific assets they own into the project, with each download an explicit user action that records provenance; (c) use upstream-style anonymous *viewing* fetches only for in-Studio preview (never packaged, never bulk). Wavey MUST NOT ship tools that bulk-scrape assets owned by others or bundle them into builds; MUST NOT circumvent access controls or terms; and the UI states that the user is responsible for rights to any asset they bring in.

### 22.5 Safe automation

Automatic fixes (e.g. replace `wait()` with `task.wait()`, rewrite `DataStoreService` live assumptions, replace a missing-service call with a stub) are **opt-in**, shown as diffs, applied only after confirmation, and always preceded by a backup in `.wavey/backups/`. **Never silently rewrite gameplay-affecting code.** A later *migration assistant* (M8) may batch these.

### 22.6 Round trip and coexistence

Studio can still save scenes as Roblox files (they *are* Roblox-format files) so a creator can leave. Wavey does not publish to Roblox. The upstream *compat profile* keeps Roblox-flavored behaviors for conformance testing only (§4.2).

### 22.7 Clean-room and legal boundaries

Wavey MUST NOT depend on proprietary Roblox code, leaked sources, decompiled engine code, private protocols or improperly obtained implementations. Permitted: public file-format knowledge (e.g. rbx-dom documentation), the published API dump as *data* (subject to D-18), CC BY 4.0 creator documentation with attribution, Luau (MIT), observation of behavior, and independent tests. Upstream's Local Run clean-room rules (§3.3) are inherited and extended to Wavey contributors (CONTRIBUTING). Specific red flags in upstream that Wavey MUST resolve before public release are in §24.7.

---

## 23. Security and privacy

### 23.1 Principles

Local-first and creator-controlled; no mandatory account, telemetry or remote validation; default-deny capabilities; treat every project, pack, imported file and plugin as potentially hostile input; be honest about what encryption and signing do.

### 23.2 Threat model

| Asset | Threat | Mitigation |
|---|---|---|
| Creator's machine (Studio) | Malicious project/scene/asset/plugin | Parsers hardened and fuzzed (§26.4); opening a project never executes code; plugins project-local disabled until enabled; Safe Mode; importer limits; permission model; OS file operations confined to project/user dirs. |
| Player's machine (Player) | Malicious or buggy game/pack | Luau sandbox, no raw I/O; capability manifest enforced at runtime with first-run consent; save sandbox; brokered file dialogs; pack reader hardening; no native code loading; no auto-update; no network unless declared. |
| Multiplayer participants | Cheating clients, hostile servers, DoS | Server authority; remote validation + rate/size limits; encrypted transport; pack-hash match; client never trusted; hostile-server protections (clients cannot be made to read files or run native code). |
| Creator's IP | Extraction of shipped assets/scripts | **Not preventable on the player's machine.** Packaging confidentiality only (§23.5); server-side secrets stay on the server. |
| Supply chain | Compromised dependency/release | `cargo-deny` policy; locked dependencies; signed releases (minisign); reproducible pack builds; vendored patches documented; template/Player provenance. |
| Privacy | Hidden telemetry/network use | No telemetry; central network gate; visible request log; deny-by-default; CI network-endpoint audits (§26.4). |

### 23.3 Capabilities and runtime consent `[NEW]`

The manifest's `capabilities` block (§5.4) declares what the game may do beyond its sandbox: `network.http` (host allowlist), `network.multiplayer` (listen/connect), `fs.userPickedFiles`, and later others. Everything undeclared is denied by the engine (API raises `[WAVEY_E_PERMISSION]`) and flagged by the build analyzer. At **first launch** the Player shows what the game requests (hosts, multiplayer, file dialogs) and lets the player allow/deny each; choices persist per `gameId` in the config dir and are changeable. Capabilities are an informed-consent and least-privilege mechanism, **not** a defense against a malicious *native executable* — the Player itself is trusted code that the player chose to run.

### 23.4 Hardening untrusted inputs

Applies to: project manifest, scenes (`rbx_binary/xml` — upstream fuzz status unknown, AUD-30), `.wavemeta`, `.wavepack`, importers, plugin manifests, save files.

- Strict size/count/depth limits and decompression-ratio caps; no unbounded allocation from file-declared sizes; bounded recursion; timeouts for importers.
- Path handling: reject absolute paths, `..`, drive letters, device names, backslash and NUL; Unicode normalization; case-collision detection; never extract archives to disk in the Player; extraction tools write only inside a chosen empty directory with the same checks (upstream's `rbx_assets` sanitizer rules are the baseline, verified).
- Never call external programs with untrusted strings (no shell interpolation). Never auto-open or execute dropped files.
- Panics at importer/plugin boundaries are caught; the process survives and reports.
- Fuzz targets for every parser (§26.4).

### 23.5 Integrity, signing, encryption — what they do and don't do

- **Integrity (hashes):** SHA-256 per payload and for the manifest detects corruption and unintended modification. It does not stop an attacker who can rewrite both pack and hashes.
- **Signing (optional):** Ed25519 signatures in **minisign** format (upstream already verifies release signatures this way via `minisign-verify`; signing uses a minisign-compatible tool or a small Wavey helper) over `manifest.json`. A signature proves a pack came from the holder of a private key and has not been altered *relative to a trusted public key*. It does **not** make a game safe and does **not** prevent reverse engineering. **Where does the verifier get the trusted key?** An embedded public key in the Player protects against *swapped packs* (patches/DLC/downloads) but not against an attacker who can also replace the Player. Mechanism for embedding a publisher key is D-23; R1 ships integrity hashes only.
- **Encryption (optional, secondary):** AEAD (AES-256-GCM or XChaCha20-Poly1305 from established RustCrypto crates; do not hand-roll) per payload with a unique random nonce per payload (nonce reuse forbidden by construction), a random salt, and a key derived from a **player- or license-supplied secret** (passphrase via Argon2id with calibrated cost, or an external key file). Use cases: protecting packages in transit/at rest, gating pre-release builds, delivering paid content where the key arrives with the purchase, deterring casual browsing.
- **What it cannot do:** if the game decrypts to run, a motivated owner of the machine can read the key or the decrypted data from memory. **A key or password embedded in the executable (even obfuscated) is not a security measure; Wavey Build MUST refuse `encryption.keySource: "embedded"`**, and the docs MUST NOT describe encryption as DRM, anti-extraction or anti-cheat. Server-side authority and server-held secrets are the only real protection for secret data.
- Keys never live in projects or manifests; signing keys are kept in the OS keyring or an encrypted file; `.gitignore` templates exclude key files.

### 23.6 Script protection

Optional **Luau bytecode** shipping (secondary, D-19) and comment stripping raise the effort of casual reading but are not secrecy: bytecode is decompilable. Options exposed: ship source, ship bytecode, strip comments. Debug symbols/source maps stay with the creator (build report only).

### 23.7 Privacy and network behavior

1. **No telemetry or analytics** in Studio or Player. No installation id, no crash upload, no usage ping.
2. **No mandatory account**; no license/remote validation.
3. **Update checks are opt-in (D-16):** first run asks; default **off**. When on: a single HTTPS GET to a feed the user can see, with minisign-verified, SHA-256-checked packages (upstream's updater verifies exactly this; adapt to Wavey's feed and make it opt-in). Updates are never applied silently while a project is open or a build is running.
4. **The network gate (§4.3)** governs everything else; Settings › Privacy lists hosts and a live request log.
5. **Logs** contain no secrets; paths are redacted of the user's home name when exporting a log bundle (a user action).
6. Crash logs stay local.

### 23.8 Opening projects safely

Never auto-run scripts, plugins, build scripts, importers from plugins or Script Sync on open. **Safe Mode** disables plugins, Script Sync, file watching of external tools and any network feature; it is offered when a project is first opened from an untrusted location (downloaded/zip-extracted: detect "mark of the web"/quarantine attributes where the OS provides them) and always via `--safe-mode`.

### 23.9 Filesystem boundaries

| Process | May read | May write |
|---|---|---|
| Studio | Project folder, user-chosen import sources (read-only), app resources, config | Project folder, `.wavey/`, `build/`, user config/cache, files the user saves via dialogs |
| Importers/plugins | Per permission (`fs.project`), never arbitrary paths | Per permission, within project/build workspace |
| Player | Its install dir (pack), OS-provided system data | Per-user saves/config/logs/cache only (§9.9) |
| Game scripts | Project assets via `Wavey.Assets/Data` | `Wavey.Save` sandbox; user-picked files via `FileDialog` |

### 23.10 Secrets

No secrets in manifests, projects, packs or logs. Wavey holds no Roblox key, cookie or account at all (A-8, D-25): the Open Cloud keyring and Compatibility Services' keyed routes are removed, and only anonymous public routes remain (`wavey_web`).

---

## 24. Licensing and upstream maintenance

> This section records facts verified from the cloned repository and states obligations conservatively. It is **not legal advice**; items marked *legal review* require counsel before the first public release.

### 24.1 Upstream license (verified)

rbx-native is licensed under the **MIT License**, `Copyright (c) 2026 chteau` (`LICENSE`). MIT permits use, modification, merging, publishing, distribution, sublicensing and sale **provided the copyright notice and permission notice are included in all copies or substantial portions of the software.** MIT grants **no trademark, logo or name rights** and does not itself license third-party components bundled in the repository.

### 24.2 Obligations Wavey must meet

1. **Preserve `LICENSE`** (the upstream MIT text and copyright line) in the Wavey repository and in every distribution of Studio, Player and Game Builds (notices folder + `--licenses`). Wavey's own copyright line is *added*, never substituted.
2. **Attribution surface:** in-app About/Credits ("Wavey is based on rbx-native by chteau, MIT-licensed") and README; never remove authorship.
3. **Third-party notices:** keep upstream's mechanism — `assets/credits.toml` → generated `CREDITS.md` + in-app credits (a test keeps them in sync) and `cargo-about`-generated `THIRD-PARTY-LICENSES.html` + embedded-program notices at release (verified in `release.yml`). Extend to Wavey's new dependencies and Core Content. Every distributed package carries `licenses/` (fonts' OFL, Lucide ISC, Twemoji CC BY 4.0, Loren/Promise MIT, csg.js MIT, rbx-dom MIT, luau-lsp/Luau MIT, plus Rapier/parry Apache-2.0 notices, `symphonia` MPL-2.0 (unmodified; source-availability pointer), `wasmtime` license text, etc.).
4. **Dependency license gate:** add `cargo-deny` (or equivalent) with an allowlist; CI fails on unreviewed licenses. Upstream's `PLAN.md` states "no GPL/AGPL anywhere in the tree" for Local Run code; the shipped editor nevertheless **bundles `slirp4netns` (GPL-2.0-or-later) and `cloudflared` (Apache-2.0)** as helper executables for the legacy Play/Presence features (verified in `assets/credits.toml`, `build.rs`). Wavey removes them with those features (§3.7), eliminating GPL redistribution duties.
5. **Wavey's own license for new code (D-11):** recommended **MIT**, matching upstream and imposing no restriction on games built with Wavey. Whatever is chosen MUST be compatible with MIT upstream code, must not restrict the *output* games, and must be stated in `LICENSE` plus per-crate `license` fields.
6. **Game Builds:** MIT permits shipping commercial games built on the Player; the build includes upstream's MIT notice and third-party notices inside the output (`licenses/`, pack `LICENSES/`). Creators' own game licenses are separate and listed via `identity.license`.

### 24.3 Pinning and forking

- Fork with two remotes: `origin` (Wavey) and `upstream` (`chteau/rbx-native`).
- **Pin** the upstream base as a tag + commit in `UPSTREAM.md` (start: v0.3.5 / `d3d9342…`), together with the upstream Rust toolchain requirement and the pinned Roblox API dump timestamp.
- Branches: `main` (Wavey releases), `develop` (integration), `upstream/<tag>` (pristine mirror of upstream tags, never committed to directly), `sync/<tag>` (merge branches), short-lived `feat|fix/*`. Upstream's own flow (default branch `dev`; `main` only gets merges from `dev`) is respected when contributing back.

### 24.4 Tracking upstream (decision D-12)

Upstream is single-maintainer, pre-alpha and extremely active (CHANGELOG ≈ 5,000 lines; `rbx_studio` ≈ 327k lines). Wavey tracks **upstream release tags**, not every `dev` commit:

1. A scheduled CI job merges the newest upstream tag into a throwaway `sync/<tag>` branch, builds, and runs the test suites, reporting conflict files and test deltas, so conflicts are known before anyone starts.
2. Humans/agents resolve conflicts in a fixed cadence per upstream release (not "when it hurts"). Security and correctness fixes are cherry-picked sooner.
3. Keep Wavey's diff small and shaped to merge: **new crates for new functionality**; unchanged upstream crate names; **no mass reformatting or file moves** in upstream files; branding through override layers; seams instead of rewrites.
4. Maintain `docs/wavey/CHANGES.md`: for every modification of an upstream file — why, crates touched, tests, merge-conflict risk, whether it is upstream-offerable.
5. Re-run Wavey's capability-ledger tests (§3.4) after every sync; a regression blocks the sync.

### 24.5 Marking and isolating Wavey changes

- Upstream files edited by Wavey carry a short `// wavey:` marker comment at each change (searchable), kept minimal.
- Feature flags (`roblox-live`, `roblox-services`, `legacy-play`, `team-create`, `presence`) are introduced *in small PRs* so Roblox-coupled code can be compiled out of Player and, over time, Studio (D-04). Offer these upstream where they are generically useful; **do not make Wavey's schedule depend on acceptance.**
- Wavey-only configuration lives in new files (`wavey_*` crates, a `wavey.toml` product profile) rather than in upstream's.

### 24.6 Brand separation

Wavey MUST clearly distinguish itself from both **Roblox** (not affiliated, endorsed or sponsored; no Roblox marks or look-alike assets) and **rbx-native** (a different product built on it; not the upstream project; do not reuse its name or logo; link to it). Upstream's README disclaims Roblox affiliation; Wavey carries an equivalent notice.

### 24.7 Items requiring legal review / removal before first public release

| # | Finding (verified) | Required action |
|---|---|---|
| L1 | `vendor/rustls` is rustls 0.23.44 **patched to send "Roblox's two private ClientHello extensions"** for "Native Team Create" (`rbx_tc`). | **Remove** `rbx_tc` and the vendored patch from Wavey (no need; protocol-impersonation risk). |
| L2 | `rbx_play` runs the **real Roblox client** (Sober/Roséline) and a Cloudflare tunnel sandbox; helper programs bundled (`cloudflared`, `slirp4netns` GPL-2.0+). | **Remove** (legacy Play). |
| L3 | README: lighting/material behavior was reproduced by **studying Roblox's shader sources** (via a client tracker) and "decompiled shaders" language appears in upstream docs. | **D-17:** legal review of renderer lineage; rewrite affected shaders if advised. Clean-room statements in Wavey docs MUST NOT overstate. |
| L4 | `rbx_materials`/`rbx_assets::native` rely on **Roblox-published material textures and content packages**; a local-install fallback reads Roblox files from the machine. | Replace with Core Content (§7.8); disable CDN/local-install fallbacks in the `wavey` profile. |
| L5 | The **Roblox API dump** (`assets/API-Dump.json`) has *no license stated* (upstream CREDITS); rbx-dom's reflection database is MIT. | **D-18:** decide the reflection data source; obtain counsel guidance on shipping the dump; consider generating Wavey's reflection from rbx-dom's MIT database + Wavey overlay. |
| L6 | Upstream's core GUI/loading screen/escape-menu/emotes deliberately **match Roblox's client**. | Restyle to Wavey identity (§9.6). |
| L7 | Brand assets (`rbxnative-logo.svg`, name). | Replace; do not reuse. |
| L8 | Content fetched from Roblox at runtime (avatars, thumbnails, catalog). | Disabled in `wavey` profile; code paths not compiled into the Player. |

---

## 25. Performance and profiling

### 25.1 Existing tools `[UP]`

Local Run: MicroProfiler and ScriptProfiler, Performance Stats overlay in the escape menu, Remote Inspector (rates/sizes), Leak Finder, load-test bots (`rbxlua loadtest`, Load test dock) reporting server step time, memory and DataStore calls; viewer benchmark harness (`scripts/bench.sh`, `BENCHMARKS.md`: load, reload and frame timings); `rbxview --screenshot`; render-fidelity scenes; record/replay with per-frame hashes.

### 25.2 Wavey additions `[NEW]`

- **Baselines first:** in M0 record Wavey's own numbers on a defined machine set (`docs/wavey/BASELINE.md`): editor start time, scene load/save, import throughput, frame time on reference scenes, Player start time and memory, pack open time. Targets are then expressed as **regression thresholds relative to the baseline** (CI fails on a configurable % regression), not as invented absolute numbers.
- **Build metrics:** per-stage time, cook time per asset kind, cache hit rate, pack size and dedup savings, largest assets (the build report, §10.8).
- **Player overlay** (toggle key; dev builds default on): frame time (CPU/GPU if timestamp queries available), simulation step time, physics step/active bodies, script time per script/callback (ScriptProfiler), draw calls/triangles (from `rbx_viewer` counters), asset load queue and decode timings, memory by category (pack mappings, decoded textures, meshes, audio), network bandwidth/ping (M7), audio voice count.
- **Studio profiler dock:** the above plus import and build timelines; capture/save/compare sessions (saved as JSON).
- **GPU debugging:** document RenderDoc/vendor-tool usage with wgpu; add debug labels to passes.
- **Asset budgets:** per-project optional budgets (texture memory, pack size, triangle counts) surfaced as build warnings (`size-budget`).
- **Startup and streaming:** lazy pack reads, asset worker pools, preload groups, mmap for large stored entries.

### 25.3 Representative scenes

A committed set (CC0/original) exercising: empty baseplate; part-heavy sandbox; character course; physics stress; UI-heavy menu; animation/rig showcase; terrain; asset-heavy streaming; multiplayer (M7); large streamed map. A feature is **not done** because it works in a tiny scene — it must hold on these and in a Game Build (§26.5).

---
## 26. Testing and quality

### 26.1 Principles

1. **Tests are the definition of "done."** A feature is complete only when its acceptance criteria (§28) pass in CI, in a **Game Build** on a clean machine, not only in the editor.
2. **Inherit, don't discard.** Upstream's suites (unit tests, `conformance` goldens recorded from the real client, `rbx_viewer` render-fidelity scenes, round-trip tests for binary/XML, Local Run goldens, `rbxlua` conformance runs, credit/CREDITS sync test) keep running. Upstream tests marked `#[ignore]` because they need Roblox files or network are inventoried (AUD-30) and either kept ignored with a reason, rewritten against Wavey fixtures, or removed.
3. **No test may require Roblox network access.** CI runs with outbound network blocked except package registries during dependency fetch (§26.4).
4. **Fixtures are original or permissively licensed**, listed with licenses in `tests/fixtures/LICENSES.md`.

### 26.2 Test layers

| Layer | Content |
|---|---|
| Unit | New crates (`wavey_assets`, `wavey_pack`, `wavey_build`, `wavey_player`, `wavey_import`, `wavey_net`, `wavey_save`, `wavey_apigen`): hashing, path sanitization, `.wavemeta` parse/serialize, GUID derivation, manifest schema validation, profile validation, detection, naming/collision rules, save-file atomicity. |
| Property/golden | Pack writer determinism, importer outputs (golden hashes of cooked payloads per pinned tool version), manifest canonicalization. |
| **Determinism** | Build the same project twice (same machine) and on a second runner → identical pack hashes (R1 requirement: same OS/arch; cross-OS pack identity is a stretch goal because pack contents are platform-independent but runtime templates differ). Re-import of unchanged source → identical `.wavemeta` and cooked bytes. Record/replay (`.rbxnrec`) of Wavey sample games replays with matching per-frame hashes. |
| Integration | Open project → import → build → run Player headless smoke (`--smoke-test`) → verify exit code and log markers; Studio Play vs Player parity on sample scenes (same script output, same physics hash within the documented tolerance). |
| Rendering | Upstream render-fidelity scenes re-baselined with Core Content (screenshots compared with a perceptual threshold, headless `noop` GPU host where possible; real-GPU runs on a hardware lab matrix nightly). |
| Physics | Benchmark suite (§13.5) plus upstream goldens. |
| Multiplayer (M7) | Simulated-network tests, loopback integration, load test (§19.9). |
| UI/editor | Upstream UI tests; Studio command-level tests via MCP/command interface; smoke "open project, drop file, build" scripted run. |
| Docs | Doc-test runner executes every Luau example in the generated API reference and guides against the Player runtime. |

### 26.3 Platform and hardware matrix

Defined in `docs/wavey/SUPPORT.md` per release; minimum R1 rows: Windows 10/11 x86_64 (Intel/AMD/NVIDIA integrated + discrete), Linux x86_64 (Ubuntu LTS + one rolling distro; X11 and Wayland; Mesa and NVIDIA drivers); macOS arm64/x86_64 rows are added in M5. "Supported" means the CI/lab row passes the release suite; everything else is "best effort". Adapter/driver minimums derive from wgpu backend requirements recorded in AUD-27.

### 26.4 Hardening, enforcement and audit tests (required)

| Test | Asserts | Linked requirement |
|---|---|---|
| **Fuzzing** | Targets (cargo-fuzz/libFuzzer, nightly CI with corpus persistence) for: `.wavepack` reader, `manifest.json`, `.wavemeta`, `rbx_binary`/`rbx_xml` readers, each built-in importer (glTF/OBJ/FBX/image/audio/font/zip), save-file reader, WASM plugin manifest. No panics, no unbounded allocation, no hangs (time/memory caps). | §23.4 |
| **No direct HTTP clients** | CI script scans the workspace dependency graph and sources: any use of `reqwest`, `ureq`, `hyper` clients, raw `TcpStream::connect`, DNS resolution, or other network crates outside `rbx_net` (and, later, `wavey_net`) fails the build unless allow-listed in `deny-network.toml` with a reason. | §4.3, AC-N01 |
| **Network gate enforcement** | In the `wavey` profile, a test harness runs Studio/Player under a socket-blocking sandbox (network namespace on Linux CI) with sample projects; any connection attempt fails the test and prints the call site. | AC-N02, AC-N03 |
| **Player binary/dependency audit** | `cargo tree -p wavey_player` contains none of: `gpui*`, `rbx_studio`, `rbx_tc`, `rbx_play`, `rbx_presence`, `rbx_cloud`, `rbx_figma`, `rbx_ugc`, `rustls` Roblox patch, `reqwest`; the release binary's string table contains no `roblox.com`, `rbxcdn`, `robloxlabs`, `apis.roblox.com` endpoints (an allow-list exception file exists only for documentation strings in the compat profile, not in the Player). | AC-N04 |
| **Dependency license gate** | `cargo-deny check licenses bans advisories`. | §24.2 |
| **Reproducible template** | Player runtime templates built twice in CI produce identical hashes on the same toolchain (best-effort; failures reported, not blocking in R1). | §10.9 |
| **Path/zip-slip suite** | Malicious archive and path fixtures (`..`, absolute, drive letters, case collisions, NUL, overlong, Unicode normalization collisions, symlinks) against import, pack read, extraction tools. | §23.4 |

### 26.5 Game Build verification

Every sample game and template is built by CI and verified by the **clean-machine procedure** (§10.12): run the build output under a sterile environment (no Wavey Studio installed, no Rust toolchain, empty user config, network denied, `LD_LIBRARY_PATH`/`PATH` scrubbed; a fresh VM or container for Linux, a clean Windows VM image for Windows), run `--smoke-test`, capture the log, verify the process exits `0`, then run the scripted interaction test (menu → start → save → quit → relaunch → load). Results are archived with the build report.

### 26.6 Regression and release gates

A release candidate requires: all unit/integration/golden/rendering tests green; fuzzers run ≥ N CPU-hours without new crashes (N set per release in `docs/wavey/RELEASE.md`); performance thresholds vs baseline (§25.2) within limits; license gate clean; clean-machine verification passing for each shipped target; the capability-ledger tests (§3.4) unchanged or intentionally updated; `CHANGES.md` and `UPSTREAM.md` current.

---

## 27. Roadmap

### 27.1 How to work (rules for the implementing agent)

1. **Read §3 and Appendix D first.** Execute the *audit* items (AUD-nn) in order of the milestone that needs them; record each outcome in `docs/wavey/AUDIT.md` (question, method, finding with file paths/lines, impact on the spec). If an audit contradicts this document, **stop, record it, and propose a spec amendment**; do not silently improvise.
2. **One milestone at a time**, delivering its listed deliverables and passing its acceptance (§28). Do not begin a later milestone's feature work except where a dependency is stated.
3. **Small, mergeable changes.** Prefer new crates and seams; mark upstream-file edits with `// wavey:`; update `docs/wavey/CHANGES.md` in the same PR.
4. **Decisions** (§29.2): implement the recommended option unless an audit disproves its premise; record the final decision in the register with date and evidence.
5. **Never invent** performance numbers, compatibility claims, legal conclusions or format details. Use "to be measured/verified" markers until evidence exists, and commit the evidence.
6. **Tests first for risk:** parsers, pack writer/reader, path handling, save writer, network gate.
7. **Keep Studio working** at every merge: the upstream test suite stays green; the `compat` profile continues to function.
8. **Ask before** anything that changes the legal posture (§24.7), licenses, or the public name.
9. Relative sizes in this roadmap are **S/M/L/XL** (rough effort bands), not dates.

### 27.2 Tiers

| Tier | Meaning |
|---|---|
| **Core** | Required for release R1: "a creator can make a game in Wavey, import any files, build a standalone game, and ship it to Windows and Linux players with no Wavey Studio, no Roblox access, no Rust toolchain." |
| **Secondary** | Valuable, scheduled after R1; the architecture must not prevent it. |
| **Long-term** | Optional/exploratory; not promised. |

### 27.3 Milestones

#### M0 — Fork, baseline, spikes (size M)
- **Objective:** a pinned, building, tested fork with recorded baselines and answered audit questions that gate M1–M4.
- **Systems:** repo fork and branching (§24.3), CI, baseline tests/benchmarks, audits.
- **Dependencies:** none.
- **Deliverables:** forked repo with `UPSTREAM.md`, `CHANGES.md`, CI building Studio on Windows+Linux; `docs/wavey/BASELINE.md`; `AUDIT.md` with AUD-01, 02, 03, 05, 06, 07, 08, 09, 10, 11, 18, 19, 21, 22, 30 answered; spike notes for D-01 (Player extraction cost), D-10 (transport), D-02 (ZIP64 writer in Rust vs `zip` crate features), D-14/D-15 (single-file and exe resource editing); decision register started.
- **Acceptance:** AC-U01, AC-U02 (fork builds, upstream tests pass in CI), audit file complete for listed AUDs.
- **Completion:** every blocking audit answered with evidence; spec amendments (if any) merged.

#### M1 — Identity, offline hardening, Core Content v0 (size L)
- **Objective:** Wavey-branded product that performs **no Roblox network access** in the `wavey` profile and renders without Roblox CDN content.
- **Systems:** branding (§4.1), product profile (§4.2), network gate (§4.3), removal of Roblox surfaces behind runtime profile (D-04), Core Content crate (§7.8) and `rbxasset://` alias resolution, offline type definitions (§11.6), licensing artifacts (§24).
- **Dependencies:** M0 (AUD-08, 09, 10, 17).
- **Deliverables:** Studio `wavey` profile with Roblox surfaces hidden; `wavey_core_content` with sky, material pack, particle, font, default meshes/sounds sufficient for templates; network audit tests (§26.4); credits/licenses updated; Wavey API reference generator skeleton and `Wavey.d.luau`; legal review requests filed (L1–L8).
- **Acceptance:** AC-N01–N03, AC-E01; templates render with zero blocked fetches.
- **Completion:** all network call sites enumerated (AUD-10) are gated or removed; `compat` profile still passes upstream suite.

#### M2 — Player extraction (size XL)
- **Objective:** `wavey_player` runs a scene in a window **without GPUI or the editor crate**.
- **Systems:** extraction of Local Run host (window/input/audio/GUI composition) from `rbx_studio::shell::local_run` (D-01 option A), Player CLI/lifecycle (§9), per-user dirs, audio output, device handling, headless server flag skeleton.
- **Dependencies:** M0 (AUD-01–05), M1 (offline).
- **Deliverables:** `wavey_player` crate + `waveyplayer` binary; Studio Play continues to work using the shared host; `--smoke-test`; log and crash handling.
- **Acceptance:** AC-P01–P06, AC-N04.
- **Completion:** Player starts from a loose `.rbxl` + Core Content in a dev layout; dependency audit passes.

#### M3 — Project system and universal import (size XL)
- **Objective:** projects (§5) and drag-and-drop import of any file (§6) into versioned, GUID-stable assets.
- **Systems:** project manifest, `.wavemeta`, asset database, import pipeline (two-phase, cancel, progress, dedup, reimport/replace), importers (raw data, images, audio, fonts, glTF, OBJ, FBX-as-available, `.rbxm`, scripts/text, ZIP/folders), Asset Manager, previews, `wavey://` resolution in the runtime, `Wavey.Assets/Data`.
- **Dependencies:** M0 (AUD-08, 11, 14, 15), M2 (runtime resolves from a source tree).
- **Deliverables:** New Project wizard + templates; Asset Manager panel; import dialog; importer trait + built-ins; `Wavey.Assets/Data` API; hashed asset DB; folder watching.
- **Acceptance:** AC-I01–I12, AC-D01–D04.
- **Completion:** a dropped unknown-extension file round-trips byte-for-byte through `Wavey.Data` in Studio Play.

#### M4 — Build MVP, `.wavepack`, `Wavey.Save` v1 → **Release R1** (size XL)
- **Objective:** Windows and Linux standalone builds (folder + archive) running on clean machines.
- **Systems:** build pipeline (§10), profiles, validation analyzer, pack writer/reader (§8), runtime templates, smoke and clean-machine verification, `wavey` CLI, `Wavey.Save` (§20), save sandbox, capability consent (§23.3), packaging notices.
- **Dependencies:** M2, M3.
- **Deliverables:** `wavey build`, Build dialog, build report, `.wavepack` v1, Windows/Linux templates, folder/zip outputs, sample games, docs, license bundle.
- **Acceptance:** AC-B01–B10, AC-S01–S05, AC-D05, AC-R01–R04; R1 gate (§26.6).
- **Completion:** the sample games build, pass clean-machine verification on both OSes, and run offline.

#### M5 — Distribution and platforms (size L) — Secondary
macOS Player/template (Metal) with notarization workflow; single-file executable (D-14); Windows installer and Linux AppImage/Flatpak helpers; icon/version resource editing (D-15); signing of packs (D-23); update-check opt-in (D-16); compression/texture-cooking upgrades (zstd, KTX2/Basis, meshopt as justified by measurements; D-02 follow-ups). **Acceptance:** AC-B11–B16.

#### M6 — Creator-workflow depth (size XL) — Secondary
Asset hot reload and live script reload (§11.10); skeletal animation import (§15.3); streaming audio (§16.3, D-20); HDR environment lighting (§14.2); linked prefabs (§12.4); package manager (§21.5); Input settings/rebinding and gamepad (D-21); UI editor presets; Studio profiler dock; collision/contact visualization; enhanced controller module (§13.4); incremental build cache; asset budgets. **Acceptance:** AC-X01–X08.

#### M7 — Multiplayer (size XL) — Secondary
Transport (D-10), serialization of replication packets (AUD-23), dedicated server (§19.7), direct connect, LAN discovery, limits and disconnect reasons, server test runner, load-test capacity numbers. **Acceptance:** AC-M01–M06.

#### M8 — Plugins and migration assistant (size L) — Secondary
Importer plugins, build scripts, extension API (§21.4), Roblox migration report and assistant (§22), optional Compatibility Services module. **Acceptance:** AC-X09–X14, AC-RB01–RB04.

#### M9 — Hardening and 1.0 (size L)
Fuzz campaign closure, performance pass vs baselines, accessibility pass, documentation completion, legal clearance of L1–L8, support matrix finalization, release engineering. **Acceptance:** AC-H01–H06; every Core AC green on all supported targets.

### 27.4 Secondary and long-term backlog

| Tier | Item |
|---|---|
| Secondary | Asset/script hot reload; skeletal import; streaming audio; HDR IBL; linked prefabs; packages; gamepad & rebinding; macOS; single-file; installers; signing; texture compression; update checks; multiplayer; plugins/importers/build scripts; migration assistant; enhanced controller; profiler dock; incremental builds. |
| Long-term | Relay/join-by-code; host migration; cloud-save adapters; screen-reader support; mobile/console/web targets; VR; in-engine ray tracing/SSR/TAA; soft bodies/destruction; voice chat; Jolt-class physics backend if benchmarks justify; node-based visual scripting; native plugin ABI (out-of-process); asset store. None are promised. |

---

## 28. Acceptance criteria

Each criterion is **objectively testable**. IDs are referenced from milestones. "Clean machine" = §10.12. "Sample games" = the committed set in `samples/`.

### 28.1 Upstream/baseline and identity
- **AC-U01** The fork builds Studio from a clean checkout on Windows x86_64 and Linux x86_64 using the pinned toolchain.
- **AC-U02** The upstream test suite (non-ignored) passes in CI; ignored tests are inventoried (AUD-30).
- **AC-E01** `waveystudio` launches with the `wavey` profile; no Roblox-branded or Roblox-networked surfaces are visible in menus, dialogs or settings (checked by a UI scripted walk and a string/asset audit).

### 28.2 Network and privacy
- **AC-N01** The "no direct HTTP clients" scan (§26.4) passes.
- **AC-N02** Studio and Player run all sample scenarios under a socket-blocking sandbox without error or attempted connection.
- **AC-N03** Sample projects render and play with **zero blocked Roblox fetches** (counter in the network gate log is 0).
- **AC-N04** The Player binary/dependency audit (§26.4) passes.
- **AC-N05** No telemetry endpoints exist in either binary; the update checker is off by default and makes no request until enabled.

### 28.3 Player
- **AC-P01** `waveyplayer` opens a loose project directory (dev) and a built `.wavepack` and renders the first frame.
- **AC-P02** Player dependency tree contains no GPUI/editor crates (§26.4).
- **AC-P03** Exit codes and logs match §9.8; failure to find a pack, unsupported runtime API level, and missing GPU each produce the documented message.
- **AC-P04** Audio plays through the selected device; absence of an audio device does not crash.
- **AC-P05** Window modes (windowed/borderless/fullscreen), resize, vsync and DPI scaling work on supported rows.
- **AC-P06** `--smoke-test` returns 0 on the sample games and non-zero with a clear reason on injected faults.

### 28.4 Projects and import
- **AC-I01** Dragging any file from the OS onto the Asset Manager imports it; unknown extensions become raw data assets with SHA-256 matching the source.
- **AC-I02** Multi-select and folder drops preserve relative structure and complete with a progress UI; Cancel leaves no partial assets.
- **AC-I03** Duplicate names/content follow the documented policies (rename, replace, skip, dedupe) and report conflicts.
- **AC-I04** Reimport preserves GUID and references; Replace keeps references; a source change is detected by the watcher.
- **AC-I05** glTF/GLB, OBJ, PNG/JPG/WebP-class images, WAV/OGG/MP3/FLAC audio, TTF/OTF fonts, `.rbxm/.rbxmx`, Luau/text, JSON/CSV and ZIP/folder inputs import with expected outputs on the golden corpus.
- **AC-I06** A corrupt or hostile file (fuzz corpus + zip-slip suite) fails gracefully with a diagnostic and no crash or escape from the project directory.
- **AC-I07** Stable GUIDs: moving/renaming an asset in the Asset Manager preserves its `wavey://` references; deleting an asset reports dependents.
- **AC-I08** Importers run off the UI thread; the UI stays responsive (frame time budget measured).
- **AC-I09** Unknown imported files appear in the project manifest and in the build's file list per `include` rules.
- **AC-I10** An importer error does not corrupt the asset database; the project reopens cleanly after a forced kill during import.
- **AC-I11** Import metadata (`.wavemeta`) is human-readable JSON and round-trips.
- **AC-I12** Users never need to copy files into the project folder by hand to use them in a scene.
- **AC-D01** `Wavey.Data:ReadBytesAsync` returns the exact original bytes for raw assets, in Studio Play and in a Game Build.
- **AC-D02** `Wavey.Data` on a cooked typed asset without `exposeSource` raises `[WAVEY_E_PERMISSION]`.
- **AC-D03** `Wavey.Assets:ResolveContent` URIs work for textures, meshes, sounds, fonts and animations in Studio Play and Game Builds.
- **AC-D04** Data reads cannot reach the host filesystem (path traversal tests).
- **AC-D05** Asset load failures produce stable error codes and fallbacks (placeholder + warning), per policy.

### 28.5 Build
- **AC-B01** `wavey build --profile <name> --target windows-x86_64` produces a folder output containing the Player runtime, the pack and notices, and a build report.
- **AC-B02** The same for `linux-x86_64`.
- **AC-B03** The output runs on a clean machine (§10.12) with no Wavey Studio, no Rust toolchain, no network.
- **AC-B04** Zip output extracts and runs identically.
- **AC-B05** Validation rules (§10.4) catch injected defects (missing asset, Roblox-hosted reference, unsupported API, oversize asset, path collision, missing capability) with the documented severity and exit codes.
- **AC-B06** Debug and Release profiles differ as specified (diagnostics, script handling, compression) and both pass smoke tests.
- **AC-B07** Two builds of an unchanged project produce identical pack hashes and an identical file list.
- **AC-B08** Build reports list assets, sizes, dedup savings, warnings, license notices and tool versions.
- **AC-B09** Clean-machine verification passes automatically in CI for each shipped target.
- **AC-B10** The build rejects `encryption.keySource: "embedded"` and a pack with a runtime API level above the Player's.
- **AC-B11** (M5) macOS arm64 build runs on a clean macOS machine.
- **AC-B12** (M5) Single-file output runs and extracts nothing to world-readable locations.
- **AC-B13** (M5) Windows installer installs/uninstalls cleanly.
- **AC-B14** (M5) Linux AppImage/Flatpak runs on the matrix.
- **AC-B15** (M5) Icons/version metadata appear on the Windows exe and OS shells.
- **AC-B16** (M5) Signed packs verify and tampering is detected.

### 28.6 Save
- **AC-S01** Save/load round-trips JSON and bytes; schema version returned.
- **AC-S02** Killing the process during a write (fault-injection harness) never leaves a truncated `current`; the previous or new version loads.
- **AC-S03** Corrupt `current` falls back to the newest valid backup with a log line.
- **AC-S04** Saves/config/logs live only in per-user directories; the install directory is never written; works from a read-only install location.
- **AC-S05** `DataStoreService` local backend persists across restarts in the `<saves>` directory and survives forced termination.

### 28.7 Runtime, rendering, physics
- **AC-R01** Sample games run identically (script output, state hash within documented tolerance) in Studio Play and the Player.
- **AC-R02** Rendering of the sample/template scenes matches reference screenshots within the perceptual threshold on the lab matrix.
- **AC-R03** Physics benchmark suite (§13.5) runs in CI and stays within regression thresholds.
- **AC-R04** Unsupported API use errors with `[WAVEY_E_UNSUPPORTED]` and is flagged statically by the build analyzer.
- **AC-RB01–RB04** (M8) The Roblox import report lists unsupported classes/services/scripts with locations for the migration corpus; no silent deletion; automatic fixes are opt-in with backup.

### 28.8 Secondary
- **AC-M01–M06** (M7) Dedicated server starts from a pack; clients connect over the real transport; protocol/pack mismatch is refused with a reason; rate-limit and malformed-packet tests pass; loss/latency tests pass; load test records capacity numbers.
- **AC-X01–X14** (M6/M8) Each secondary feature in §27.3 M6/M8 has a test and documentation entry before being declared complete.
- **AC-H01–H06** (M9) Fuzz closure, performance gates, accessibility checks, docs completeness, legal clearance recorded, support matrix published.

---

## 29. Risks and decisions

### 29.1 Risk register

| ID | Risk | Likelihood / Impact | Mitigation |
|---|---|---|---|
| R-01 | Local Run host is tightly coupled to GPUI and `rbx_studio`; extraction costs far more than planned. | High / High | M0 spike (AUD-01/03); D-01 fallback ordering (option B: thin player over an embedded minimal shell); decide before M2 commits. |
| R-02 | Upstream velocity makes merges painful. | High / Medium | Tag-based tracking, new crates, `// wavey:` markers, scheduled sync CI (§24.4). |
| R-03 | Single-maintainer upstream (bus factor, license/direction change). | Medium / High | Pinned fork, MIT rights, keep ability to diverge; contribute fixes. |
| R-04 | Legal exposure from Roblox-derived behavior/assets/shader lineage/API dump. | Medium / Very high | §24.7 table, D-17/D-18, remove L1/L2, Core Content, counsel review before public release. |
| R-05 | Core Content (CC0) scope balloons; materials/sky/fonts missing → ugly or broken builds. | High / Medium | D-08 minimal v0 targeted at templates; flat-colour fallbacks with warnings; expand later. |
| R-06 | Reflection overlay cannot host a new `Wavey` service. | Medium / Medium | AUD-07; D-05 fallback to injected global with identical shape. |
| R-07 | Replication packets are not serializable as-is. | Medium / High (M7) | AUD-23 early; M7 is secondary so R1 unaffected. |
| R-08 | Roblox API surface is huge; users hit unsupported members. | High / Medium | Coverage matrix, static analyzer, honest tiers, clear errors. |
| R-09 | Cross-platform GPU/driver variability breaks Player on some machines. | High / Medium | Support matrix, graceful adapter errors, software-adapter diagnostics, lab runs. |
| R-10 | Audio full-decode memory pressure. | Medium / Medium | Streaming decode (D-20) in M6; per-asset import hints; budgets. |
| R-11 | Texture/mesh cooking quality or speed disappoints. | Medium / Low | Keep source formats in R1 (decode at load); optimize in M5 with measurements. |
| R-12 | Users expect "encrypted = protected". | High / Medium | Honest docs, refuse embedded keys, UI wording (§23.5). |
| R-13 | Scope creep from the "everything" tool-list of earlier drafts. | High / High | Tiering (§27.2), acceptance gates, §2.3 non-goals. |
| R-14 | Single-file builds trigger antivirus false positives/extraction issues. | Medium / Medium | R1 ships folder/zip first; single-file M5 after testing; documented. |
| R-15 | Wayland/pointer-lock/IME gaps. | Medium / Low | AUD-04; documented limitations. |
| R-16 | Hostile projects exploit parsers/importers. | Medium / High | §23.4, fuzzing, sandboxing, Safe Mode. |
| R-17 | Performance targets unknown until measured. | Medium / Medium | Baselines in M0; regression thresholds only. |

### 29.2 Decision register

Format: **ID — Decision (status). Options. Recommendation / rationale. Revisit trigger.**

- **D-01 Player extraction** (OPEN→A). (A) New `wavey_player` crate extracting the host from `rbx_studio::shell::local_run` into a shared host crate used by both Studio and Player; (B) minimal shell inside Player copying needed code; (C) ship Studio in a "play-only" mode. **Choose A**; B only if M0 spike shows A needs >50% of `local_run` rewritten; C rejected (links GPUI, editor assets, defeats standalone goals). Revisit: M0 spike result.
- **D-02 Container** (DECIDED). Deterministic ZIP64 with manifest + content-addressed entries (§8.2). Alternatives evaluated in §8.1.
- **D-03 Scene format** (DECIDED). Roblox-format DataModel files (`.rbxl/.rbxlx`) kept as scenes.
- **D-04 Roblox-surface removal** (DECIDED). Runtime profile first (hide/disable), compile-time feature flags incrementally; Player never links them.
- **D-05 `Wavey` as service vs global** (OPEN→service). Prefer service via reflection overlay; fallback to global (AUD-06/07).
- **D-06 Script storage** (DECIDED). Scripts live in scenes; Script Sync is an optional mirror.
- **D-07 Content URI** (DECIDED). `wavey://<guid>`.
- **D-08 Core Content scope** (OPEN). Recommend: sky, material PBR set for advertised materials, default particle textures, fonts, baseplate texture, core GUI icons, default sounds, default meshes — sourced CC0/OFL; v0 only what templates need.
- **D-09 Roblox-hosted assets in builds** (DECIDED: error by default; override flag `allowRobloxReferences` produces placeholders + warning).
- **D-10 Multiplayer transport** (OPEN). QUIC (`quinn`) vs UDP game-networking crate; decided by M0/M7 spike per §19.4 criteria.
- **D-11 License for new Wavey code** (OPEN→MIT). Compatible with upstream; no restriction on games. Needs owner confirmation.
- **D-12 Upstream tracking** (DECIDED). Tag-based with sync CI.
- **D-13 First build targets** (DECIDED). Windows x86_64 + Linux x86_64 (R1); macOS M5.
- **D-14 Single-file mechanism** (OPEN, M5). Appended-footer self-reading (`WAVEYPLR`, §10.7) vs extract-to-temp; recommend footer-read with mmap, no extraction.
- **D-15 Windows exe icon/version editing** (OPEN, M5). Evaluate a Rust PE-resource crate vs a templated per-target resource; avoid shelling out to proprietary tools.
- **D-16 Update checks** (DECIDED). Opt-in, default off.
- **D-17 Renderer lineage legal review** (OPEN, blocking public release).
- **D-18 API dump redistribution** (OPEN, blocking public release). Prefer MIT rbx-dom reflection + Wavey overlay.
- **D-19 Script bytecode shipping** (OPEN, secondary). Provide as option with honest labelling.
- **D-20 Audio streaming** (OPEN, M6). Threshold-based streaming decode (§16.3).
- **D-21 Gamepad backend** (OPEN, M6). Candidate `gilrs`; verify license/platform.
- **D-22 Hot reload semantics and Luau version policy** (OPEN, M6). Per §11.10; Luau pinned per Wavey release.
- **D-23 Player trust-anchor for signatures** (OPEN, M5). Embedded publisher key option vs external trust file; must not imply tamper-proofing (§23.5).

---

## 30. References

All facts about upstream were verified against the cloned repository at the pinned commit (§3.1) unless marked *Upstream claim*. Primary sources:

- rbx-native repository (`chteau/rbx-native`) — `README.md`, `LICENSE`, `ROADMAP.md`, `CHANGELOG.md`, `Cargo.toml`/`Cargo.lock`, `assets/credits.toml`, `docs/research/local-run/*` (`PLAN.md`, `COVERAGE.md`, `studio-reach.tsv`), `scripts/bench.sh`, `BENCHMARKS.md`, `.github/workflows/release.yml`, crate sources named in §3.
- Luau (MIT) — https://luau.org ; `luau-lsp` (MIT).
- Rapier / parry (Apache-2.0) — https://rapier.rs
- wgpu — https://wgpu.rs ; winit; cpal; symphonia (MPL-2.0); wasmtime; taffy; cosmic-text.
- `rbx-dom` (MIT) — reflection database and format documentation.
- Roblox Creator Documentation (CC BY 4.0, with attribution) for API behavior descriptions only.
- ZIP APPNOTE (ZIP64), minisign specification, RFC 9000/9001 (QUIC/TLS) for transport candidates, glTF 2.0 specification (Khronos), KTX2 specification (Khronos), Unicode normalization (UAX #15), Argon2 (RFC 9106).

---

## Appendix A — Crate disposition table

| Upstream crate | Disposition | Notes |
|---|---|---|
| `rbx_dom`, `rbx_binary`, `rbx_xml`, `rbx_reflection` | `[UP]` | Foundation; add Wavey overlay (§11.6). |
| `rbx_mesh`, `rbx_terrain`, `rbx_csg`, `rbx_animation`, `rbx_autorig` | `[UP]` | |
| `rbx_lua` | `[UP]`/`[ADAPT]` | `Wavey` service seam (AUD-06); sandbox verification (AUD-22). |
| `rbx_sim` | `[UP]`/`[ADAPT]` | Must not depend on `rbx_cloud/rbx_net` (AUD-02); wire serialization (AUD-23). |
| `rbx_viewer` | `[UP]`/`[ADAPT]` | Core Content, `wavey://` resolution, presentation hooks (AUD-03). |
| `rbx_assets` | `[ADAPT]` | `AssetFetcher` seam → pack/project fetchers; CDN fetcher removed from Player. |
| `rbx_import` | `[UP]`/`[ADAPT]` | Becomes basis for `wavey_import` geometry importers. |
| `rbx_net` | `[ADAPT]` | Becomes deny-by-default policy gate; probe removed. |
| `rbx_permissions`, `rbx_wasm` | `[UP]`/`[ADAPT]` | Add importer/build permissions (§21.6). |
| `rbx_audit` | `[UP]`/`[ADAPT]` | Build preflight. |
| `rbx_studio` | `[UP]`/`[ADAPT]` | Rebrand; host extraction (D-01); new panels (§4.4). |
| `rbx_loren` | `[UP]` | Loren (internal/own IDE services) kept. |
| `rbx_figma` | `[REMOVE]` (done, A-8) | Figma import needs Figma's cloud. |
| `rbx_cloud` | `[REMOVE]` (done, A-8) | Replaced by the anonymous `wavey_web`. |
| `rbx_ugc` | `[ADAPT]` | Local checks and file export only; no upload (A-8). |
| `rbx_play`, `rbx_presence`, `rbx_tc` | `[REMOVE]` | §24.7 L1/L2. `rbx_presence` and `rbx_tc` are gone (A-8); `wavey_play` keeps only dormant client-embed code. |
| New: `wavey_assets`, `wavey_import`, `wavey_pack`, `wavey_build`, `wavey_player`, `wavey_host` (shared play host), `wavey_core_content`, `wavey_save`, `wavey_net`, `wavey_apigen`, `wavey_cli` | `[NEW]` | |

## Appendix B — Reference layouts

**Project (§5.2):** `wavey.project.json`, `assets/`, `scenes/`, `build/`, `plugins/`, `packages/`, `.wavey/` (cache, backups).
**Built game (folder):** `<Game>.exe|<game>`, `data/<gameId>.wavepack`, `licenses/`, `README.txt`, `build-report.json`.
**Pack (§8.2):** `wavepack/manifest.json`, `content/<aa>/<sha256>`, optional `LICENSES/`, `signature.minisig`.
**Per-user data (§9.9):** config, saves, logs, cache under OS directories keyed by `gameId`.

## Appendix C — Glossary

- **Asset** — a project file with a GUID and `.wavemeta`.
- **Cook** — convert a source asset into its runtime payload.
- **Game Build** — standalone output (folder/zip/…) containing the Player and pack.
- **Pack (`.wavepack`)** — the content archive loaded by the Player.
- **Player** — `waveyplayer`, the standalone runtime.
- **Profile** — build configuration JSON.
- **Core Content** — Wavey-supplied replacement for Roblox native content.
- **Compat profile** — product profile retaining Roblox-flavored behavior for conformance.
- **Runtime API level** — integer compatibility number for the Luau API.

## Appendix D — Audit checklist (to be completed in M0 and as milestones require)

Each item: question → method → decision impact. Record answers in `docs/wavey/AUDIT.md`.

| ID | Question |
|---|---|
| AUD-01 | Which responsibilities of `rbx_studio::shell::local_run` (window, input, audio, GUI composition) depend on GPUI/editor types, and what is the minimal extraction seam? |
| AUD-02 | Does `rbx_sim` compile and run without `rbx_cloud`/`rbx_net` in the dependency graph? |
| AUD-03 | Can `rbx_viewer` present to a plain winit surface without GPUI? |
| AUD-04 | Is winit input (keyboard, mouse, IME, cursor lock) fully mappable to `rbx_sim::Input`? Gamepad status? |
| AUD-05 | Can the cpal audio output be moved out of `rbx_studio/src/audio.rs` into the Player? |
| AUD-06 | Which `rbx_lua` seams exist to add a new service/global? |
| AUD-07 | Can the reflection overlay add wholly new classes bound by `rbx_lua`? |
| AUD-08 | Enumerate all Content URI call sites and the `AssetFetcher` seam usage. |
| AUD-09 | Enumerate all `rbxasset://` call sites and templates needing Core Content. |
| AUD-10 | Inventory all network calls (hosts, features, triggers). |
| AUD-11 | How do documents, save, recovery, Script Sync, file watching and OS drop work? |
| AUD-12 | DataStore local file format, location, atomicity. |
| AUD-13 | Teleport/place reload behavior for scene switching. |
| AUD-14 | Does the text stack accept project-asset font faces without temp files? |
| AUD-15 | Mesh/texture upload paths and where `wavey://` resolution must hook. |
| AUD-16 | WASM host API extension points for importers/build hooks. |
| AUD-17 | `luau-lsp` definitions offline; `build.rs` download behavior and mirroring. |
| AUD-18 | `build.rs` downloads and release workflow reuse for Wavey CI. |
| AUD-19 | Full license inventory and shader lineage evidence. |
| AUD-20 | Real Windows/macOS runtime status of upstream (Linux-first?). |
| AUD-21 | Baseline tests/benchmarks and their runtime. |
| AUD-22 | Luau `buffer`, bytecode loading, `require` behavior in the sandbox; per-script connection tracking for hot reload. |
| AUD-23 | Are replication packets/`Pipe` messages serializable as-is? |
| AUD-24 | Integration points for streaming audio in `Clip`/`Voice`. |
| AUD-25 | Coverage of constraints, post effects, audio effects, vehicle seat, shape casts, etc. in the coverage matrix. |
| AUD-26 | Existing log/crash infrastructure reusable by the Player. |
| AUD-27 | GPU/driver/backend requirements of the wgpu configuration. |
| AUD-28 | i18n override layer for branding strings. |
| AUD-29 | Updater reuse for opt-in update checks. |
| AUD-30 | `#[ignore]` tests needing Roblox files/network; fuzz status of parsers. |

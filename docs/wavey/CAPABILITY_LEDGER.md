# Capability ledger

One row per capability Wavey advertises (§3.4). Only **Inherited-verified**, **Modified** or **Wavey-only** rows with passing tests may appear in docs, marketing or release notes.

States: **Inherited-verified**, **Inherited-unverified** (not advertised), **Modified**, **Wavey-only**.

| Capability | Spec § | State | Wavey test | Notes |
|---|---|---|---|---|
| Read/write `.rbxl/.rbxm` (binary) | 3.2 | Inherited-unverified | — | Upstream round-trip tests exist (`rbx_binary`). They count once Wavey CI runs them on the pinned fork. |
| Read/write `.rbxlx/.rbxmx` (XML) | 3.2 | Inherited-unverified | — | As above (`rbx_xml`). |
| Local Run without Roblox client (server + local player) | 3.3 | Inherited-unverified | — | `rbx_sim` tests and `examples/play.rs`. |
| Deny-by-default network policy | 4.3 | Modified | `rbx_net::tests::wavey_*`, `rbx_net/tests/wavey_network_audit.rs`, `rbx_lua` `wavey_refuses_an_outside_websocket` | Outside hosts are refused unless the profile is compat. No allowlist yet. |
| Built-in Core Content (`rbxasset://`) | 4.2 | Wavey-only | `wavey_core_content` tests, `rbx_assets` `wavey_serves_native_paths_from_core_content` | v0 scope in D-08. |
| Studio without Roblox services by default | 4.2 | Modified | `menu_bar::tests::wavey_hides_roblox_services` | Menus, palette and ribbon are filtered. Some deep panels can still be reached from code paths (see AUDIT follow-ups). |
| Script Sync with a directory | 3.7 | Inherited-unverified | — | `rbx_studio::shell::script_sync`. |
| Atomic save, auto-recovery | 4.4 | Inherited-unverified | — | `rbx_studio::{save,recovery}`. |

| `.wavey` scene format, open/save in Studio | 5.5 (A-6) | Wavey-only | `wavey_binary` `wavey::tests`, editor suite | Roblox files still open; saving to them writes Roblox's spelling. |
| Convert Roblox files to `.wavey` and back (`wavey convert`/`export`) | 22 | Wavey-only | `wavey_cli/tests/convert.rs` | Every instance kept; URIs respelled, script literals included. |
| `waveyasset://` and the other Wavey URI schemes | 7.4 | Wavey-only | `wavey_dom` `scheme` tests, `wavey_assets` `wavey_tests` | The engine reads both spellings. |
| Offline script-editor types | 11.6 | Modified | `luau_lsp` tests | Bundled definitions (D-18). |
| Standalone Player, headless smoke test | 9 | Wavey-only | `wavey_player/tests/player.rs` | Window, keyboard, mouse, sound and log file built. |
| Player escape menu (Resume, Reset Character, Leave) | 9.4 | Wavey-only | `wavey_player` `menu::tests` | No settings page yet. |
| Player dependency audit (no editor, GPUI or Roblox services) | 9.1 | Wavey-only | `the_player_depends_on_no_editor_and_no_roblox_service` | Build with `-p wavey_player`. |
| Wavey projects (`wavey.project.json`, `.wavemeta`, reconcile) | 5, 7.3 | Wavey-only | `wavey_project` `project::tests` | New Project in Home and `wavey new`. |
| Universal import: any file, folders, ZIPs (zip-slip safe), two phases, collisions, duplicates | 6 | Wavey-only | `wavey_project` `import::tests` | Drop on a project scene in Studio; `wavey import`. No import dialog yet. |
| `wavey://<guid>` content | 7.4 | Wavey-only | `asset_ref` and `project` tests in `wavey_assets` | Sub-asset keys parse; no importer makes sub-assets yet. |
| 3D model import (glTF/GLB, OBJ, FBX) to meshes, textures and a prefab | 6.9 | Wavey-only | `wavey_project` `model::tests`, `a_dropped_obj_loads_as_a_model` | FBX: geometry only. No skins or animations. One unit is one stud (setting `scale`). |
| Asset Manager Project tab (list, search, copy `wavey://`, insert model, import progress, Cancel, Retry) | 6.5, 7.6 | Wavey-only | `asset_manager` tests | Texture thumbnails only. Rename, move, duplicate, delete to trash, replace, Include, Expose Source, Find references. Collisions use the defaults (keep both, copy). |
| Project templates (Baseplate, Sandbox, Obstacle course, UI + HUD, Save/Load, Raw data) | 5.8 | Wavey-only | `wavey_sim/tests/wavey_templates.rs` | Multiplayer sample waits for M7. |
| `Wavey.Data` and `Wavey.Assets` | 11.7 | Wavey-only | `wavey_lua` `server::wavey::tests`, `wavey_sim/tests/wavey_data.rs` | Reads finish before returning (no yield). |

| `.wavepack` v1 (deterministic, hardened reader, integrity) | 8 | Wavey-only | `wavey_pack` tests (6) | Signing and encryption not built. |
| `wavey build`: project to standalone Windows folder and zip, verified and smoke-tested | 10 | Wavey-only | `wavey_build` tests (12), `wavey_player` `a_built_game_runs_from_its_pack_alone` | Studio Build menu (Ctrl+B, Build and Run, Play Build, Verify); no Cancel; no icon/version resource. |
| A Game Build carries the Roblox content it uses and plays offline | 10, D-24 | Wavey-only | `wavey_build` `roblox::tests`, end-to-end test | Built from content already kept, or `--fetch`. |
| Player `--verify` and pack play | 9.3, 9.7 | Wavey-only | `a_built_game_runs_from_its_pack_alone` | |

| `Wavey.Save` slots (atomic, checked, 3 backups) | 20.2, 20.3 | Wavey-only | `wavey_save` tests, `server::wavey::tests` | Synchronous; no encryption yet. |
| DataStores kept between Player runs | 20.4 | Supported | `wavey_player` `saves_outlive_the_run` | |

The table is seeded from M0 audit findings. Rows move to **Inherited-verified** only when a named Wavey regression test passes in Wavey CI.

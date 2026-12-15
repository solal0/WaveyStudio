# Wavey baseline (M0)

Upstream at the pin (`v0.3.5`, `d3d93423f18a`), built and tested on Windows before any Wavey code change. This answers AUD-21. Per D-13, Windows is the only target, so no Linux or macOS baseline is planned.

## Machine

| | |
|---|---|
| OS | Windows 11 Pro 10.0.26300, x86_64 |
| CPU | AMD Ryzen 5 8600G (12 logical cores) |
| RAM | 15 GB |
| GPU | NVIDIA GeForce RTX 4060; AMD Radeon 760M (iGPU) |
| Toolchain | rustc 1.100.1 / cargo 1.100.1, `stable-x86_64-pc-windows-msvc` |
| Date | 2026-12-09 |

## Build: `cargo build --workspace --all-targets` (dev profile, cold)

- **Result:** success, exit 0. Log: `evidence/build-windows-debug.log`.
- **Wall time:** 11 min 26 s, including the network fetch of `luau-lsp`/`cloudflared` by `rbx_studio/build.rs` (AUD-18).
- **Warnings:** 2, both the same Cargo output-filename collision. The example `replay` exists in both `rbx_tc` and `rbx_sim` (`target/debug/examples/replay.{exe,pdb}`). It goes away when `rbx_tc` is removed (L1). (Removed 2026-12-09: the warning is gone.)

## Tests: `cargo test --workspace --no-fail-fast` (dev profile)

- **Result:** exit 0. Log: `evidence/test-windows-debug.log`.
- **Totals:** 233 test binaries and doc-test groups; **8,246 passed, 0 failed, 96 ignored**. AUD-30 counts 106 `#[ignore]` attributes in source; some sit on tests compiled out on Windows.
- **Wall time:** 25 min 22 s, including the build of the test targets.
- **Slowest binaries:**

| Seconds | Binary |
|---|---|
| 399.8 | `rbx_sim` `tests/conformance.rs` (golden conformance) |
| 318.4 | `rbx_viewer` `tests/fidelity.rs` (render goldens; about one CPU core) |
| 85.0 | `rbx_loren` `tests/loren_specs.rs` |
| 30.2, 24.9 | two crates' `src/lib.rs` unit tests |
| 23.2 | `rbx_sim` `tests/replay.rs` |
| 20.2 | `rbx_presence` `tests/luau.rs` |
| 16.5 | `rbx_sim` `tests/session.rs` |

## Gate for later milestones

A Wavey change keeps Studio working (§27.1 rule 7) only if, on this machine class, `cargo build --workspace --all-targets` and `cargo test --workspace` stay at **0 failed**. A test that a Wavey change makes obsolete, such as a Roblox-only test in a removed crate, is listed in `CHANGES.md` when it goes, never silently dropped.

## Timing-sensitive tests

These fail under CPU contention and pass on an idle machine: `rbx_sim` `tests/conformance.rs` (row `FrameOverrun`), `rbx_parser_cli` `tests/rbxlua.rs` `loadtest_passes_and_reports_json`, and `rbx_sim` `tests/offline_assets.rs`. Before calling one of their failures a regression, re-run it alone. Evidence: `evidence/m1a-verification.md`.

## Not yet measured

- Runtime and performance benchmarks (`scripts/bench.sh`, `BENCHMARKS.md`). These are measured in M2 when the Player exists, so the numbers describe the Player.
- Release-profile build time.

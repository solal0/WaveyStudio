# Product

<!-- impeccable:product-schema 1 -->

## Platform

desktop

<!-- Native Windows desktop app (Rust, gpui, wgpu). None of Impeccable's web/ios/android/adaptive values fits; desktop UI conventions apply (owner's answer, 2026-12-11). -->

## Users

Hobby and indie game makers who already know Roblox Studio and Luau, and want to ship their own standalone Windows game, with no Roblox account.

They work alone or in small groups, often offline. They expect the Studio layout, shortcuts and vocabulary they know (Explorer, Properties, ribbon, Toolbox, Output) and get lost when an editor invents new ones.

## Product Purpose

Wavey Studio does two jobs, weighted equally (owner's answer):

1. **An offline Roblox-compatible Studio.** It opens, edits and saves place and model files (binary and XML), renders them, runs Luau and plays the game on its own runtime, without the Roblox client or the internet.
2. **A standalone game builder.** A Wavey project builds into a game folder with its own `.exe` (Wavey Player, `.wavepack` data) that anyone can run, with no Roblox account.

Success means a creator can go from a Studio template to a running `.exe` without leaving Wavey, and nothing looks or behaves worse than upstream rbx-native.

## Positioning

The workflow and language of Roblox Studio, with the game as your own program. Roblox Studio needs an account and Roblox's cloud, and its games run only on Roblox. Godot and Unity make you relearn everything. Wavey keeps the Studio skills and drops the account, the cloud and the platform lock-in.

## Operating Context

- Windows only (owner decision).
- Fully offline after the first run. Roblox's own content (sky, textures, fonts, sounds) is downloaded anonymously once and kept in `%LOCALAPPDATA%\wavey`. No API keys, Open Cloud, sign-in, relays or tunnels (decision D-25).
- Projects live in folders (`wavey new`, or Home's project templates). Build menu: Build, Build and Run, Play Build, Cancel Build, Build Release, Verify Build.
- Command line: `wavey` (`new`, `build` and others), next to the Studio app `waveystudio`.
- Seven UI languages: en, fr, de, es, pt-br, br and en-x-pirate.

## Capabilities and Constraints

- Fork of rbx-native (MIT). Keep its attribution. Rename "rbx" to "wavey" but keep Roblox file extensions.
- Ask the owner before changing the legal posture, licences or the public name.
- Not affiliated with Roblox Corporation. "Roblox" is their trademark.
- Anything visibly worse than rbx-native counts as a regression. Render goldens (`wavey_viewer` fidelity) and sim conformance tests guard this.
- Undecided: the rest of the M4 build work (profile picker, Inspect Pack, capability consent, editor-only stripping).

## Brand Commitments

- Name: Wavey Studio (the editor), Wavey Player (the runtime), Wavey project and `.wavepack` (the formats).
- The built-in "Roblox Studio Dark" theme follows Studio's own colours. `UX_GUIDELINES.md` sets colours, contrast, spacing and radius.

## Evidence on Hand

- Screenshots: `docs/screenshots/readme/` (editor, Studio Dark theme, script editor, script sync, Home).
- Plan and journal: `Wavey_Idea.md`. Decisions: `docs/wavey/DECISIONS.md`. Change log: `docs/wavey/CHANGES.md`.
- No user testimonials, download numbers or press exist. Don't make any up.

## Product Principles

1. Familiar first: match Studio's layout and words before inventing anything.
2. Offline and account-free: nothing needs Roblox credentials or a cloud service.
3. Your game is yours: a build is a plain folder and `.exe` you can share.
4. Never worse than upstream: fidelity to rbx-native and to Roblox's own look is tested, not hoped for.

## Accessibility & Inclusion

- Follow the contrast rules in `UX_GUIDELINES.md`.
- Seven UI languages. French text needs a no-break space before `: ; ? !`.

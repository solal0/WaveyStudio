<div align="center">
    <img src="assets/Wavey.png" alt="Wavey Studio" width="96">
    <h1>Wavey Studio</h1>
    <p>An independent game editor for Windows, written in Rust.</p>
    <img src="https://img.shields.io/badge/Rust-000000?style=for-the-badge&logo=rust&logoColor=white" alt="Rust" />
    <img src="https://img.shields.io/badge/Windows-0078D4?style=for-the-badge&logo=windows&logoColor=white" alt="Windows" />
    <img src="https://img.shields.io/badge/License-MIT-green?style=for-the-badge" alt="MIT License" />
</div>

<br/>

Wavey Studio opens and saves Roblox place and model files (binary and XML),
edits them in a 3D editor laid out the way people who know Roblox Studio
expect, runs their Luau, plays them on its own runtime and builds them into
standalone Windows games. No Roblox client and no account are needed.

Wavey started as a fork of [rbx-native](https://github.com/chteau/rbx-native)
by chteau and has since gone its own way: projects, game builds, a texture
painter, its own content and its own release line.

Wavey is an unofficial project. It isn't affiliated with or endorsed by
Roblox Corporation, and "Roblox" is their trademark.

![The editor with an obstacle course open: Explorer, Properties, the ribbon and the 3D view](docs/screenshots/readme/editor.webp)

## What it does

- **Edit places.** Explorer, Properties, the ribbon tools, move/scale/rotate
  draggers with snapping, terrain, constraints, the UI editor, the Command
  Bar and an Output that reads like Studio's.
- **Wavey projects.** A project keeps a game's scenes and assets in one
  folder. Assets you import live in the project and are named
  `waveyasset://<guid>`; Roblox's assets keep their `rbxassetid://` names.
  The Asset Manager previews them, imports files or a Roblox asset id, and
  lets you drag an asset onto a part or an Explorer row.
- **Play.** Press Play and the game runs on Wavey's own runtime: server and
  client scripts, physics, characters and replication, inside the 3D view.
- **Build a game.** File › Build packs a project into a standalone Windows
  game with its own `.exe` name, icon, window title and version.
- **Texture Painter.** Paint textures with layers, selections, a magic wand,
  text, blur and filters, brush tips and a full colour picker, over a
  MeshPart's UVs when one is selected.
- **Animation Editor.** Keyframes and curves on a rig, IK, animation graphs,
  and import of published animations.
- **Scripting.** A script editor with luau-lsp behind it (autocomplete,
  hover, Go to Definition, Script Analysis), a debugger, Argon sync, Wally
  packages and the optional [Loren](https://github.com/fabideveloper/Loren-Framework)
  framework.
- **AI assistants.** A local MCP server that lets an assistant read and edit
  the open place, on this machine only.
- **Themes.** Default, Light, High contrast, Studio Dark, Light, Retro and
  Retro Dark, Nord, Solarized Light and Gruvbox, or your own
  ([THEMES.md](THEMES.md)).

| | |
|---|---|
| ![Home, asking on first launch whether to download Roblox content](docs/screenshots/readme/home.webp) | ![The Texture Painter](docs/screenshots/readme/texture-painter.webp) |
| Home, and the first-launch question about Roblox content | The Texture Painter |

## Roblox content, with your say

Wavey ships none of Roblox's files. Places made in Roblox Studio use
Roblox's built-in content (sky, fonts, sounds, default meshes) and assets
from the Creator Store. On first launch Wavey asks whether it may download
them for you from Roblox, the way Roblox Studio does, and keep them on your
computer. Say no and Wavey never contacts Roblox: it uses its own
stand-ins, a sky, bundled fonts, grey parts, silence and its own character
animations. Settings › Account changes the answer any time, and can hold
an Open Cloud key of yours for assets only your account may download. The
key stays in Windows Credential Manager.

A game you build carries the Roblox content it uses, so it plays offline.
Those files are Roblox's: sharing the build shares them, under Roblox's
Terms of Use, and the build says so. Set the build profile's
`contentPolicy.robloxContent` to `"download"` to leave them out.

## Install

Download the latest `Wavey Studio-<version>-x86_64-pc-windows-msvc.zip`
from [Releases](https://github.com/solal0/WaveyStudio/releases), unpack it
anywhere and run `Wavey Studio.exe`. Or in PowerShell:

```powershell
irm https://github.com/solal0/WaveyStudio/releases/latest/download/install.ps1 | iex
```

Wavey updates itself: a new release downloads in the background and is
checked against its minisign-signed checksums before it runs. The build
isn't signed with a paid certificate, so SmartScreen may warn the first
time: More info › Run anyway.

## Build from source

You need Windows, Rust 1.96 or newer from [rustup.rs](https://rustup.rs)
and the Visual Studio C++ build tools (the rustup installer offers them).
From the repository root:

```powershell
cargo build --release -p wavey_studio --bin waveystudio
```

The editor is `target\release\waveystudio.exe`. A plain `cargo build
--release` also builds the command-line tools: `waveydump` (print or
round-trip a place file), `waveylua` (run a script or the place's tests
against a file), `waveyaudit` (security and pre-publish checks) and
`waveyview` (a standalone viewer).

## Tests

```powershell
.\scripts\check.ps1
```

It runs `cargo fmt --check`, clippy with warnings as errors and the whole
test suite. Some tests read Roblox's own files (published animations,
avatar packages, captures of the Roblox client for the render fidelity
tests). Those are never committed: keep them in `roblox-fixtures/` at the
repository root (git ignores it) and the tests use them; without them the
tests skip.

## Repository

| Path | What's there |
|---|---|
| `crates/wavey_studio` | The editor (`waveystudio`) |
| `crates/wavey_dom`, `wavey_binary`, `wavey_xml`, `wavey_reflection` | The instance tree, the file formats and the API database |
| `crates/wavey_viewer` | The wgpu renderer |
| `crates/wavey_sim`, `wavey_lua` | Play's runtime and the Luau host |
| `crates/wavey_assets`, `wavey_web`, `wavey_net` | Asset resolution and caching, Roblox downloads, the network gate |
| `crates/wavey_project`, `wavey_build` | Wavey projects and game builds |
| `crates/wavey_core_content` | Wavey's own built-in content, made in code (CC0) |
| `docs/` | Design notes, research and screenshots |

[ROADMAP.md](ROADMAP.md) tracks what's done and what isn't,
[CONTRIBUTING.md](CONTRIBUTING.md) how to send a change.

## Credits

Wavey is built on [rbx-native](https://github.com/chteau/rbx-native) by
chteau and its contributors (MIT). [CREDITS.md](CREDITS.md) lists every
font, icon, model, data set and program Wavey uses, with their owners and
licences; the app shows it under Help › About Wavey Studio. Among them:
[rbx-dom](https://github.com/rojo-rbx/rbx-dom) for the file format docs and
reflection data, [luau-lsp](https://github.com/JohnnyMorganz/luau-lsp),
[Luau](https://github.com/luau-lang/luau), [csg.js](https://github.com/evanw/csg.js),
[Loren](https://github.com/fabideveloper/Loren-Framework),
[Argon](https://argon.wiki/), [Wally](https://wally.run/) and
[Twemoji](https://github.com/jdecked/twemoji).

## License

MIT, see [LICENSE](LICENSE).

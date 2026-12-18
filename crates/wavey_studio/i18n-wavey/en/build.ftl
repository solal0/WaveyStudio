# The Build menu (spec §10.9, `src/shell/game_build.rs`).

wavey-menubar-build = Build
wavey-menubar-build-build = Build Game (Test)
wavey-menubar-build-and-run = Build and Run Game
wavey-menubar-play-build = Run Last Build
wavey-menubar-build-release = Build Game as .exe…
wavey-menubar-verify-build = Check Last Build
wavey-menubar-open-build-folder = Open Build Folder
wavey-output-build = Build
wavey-shortcuts-build = Build
wavey-shortcuts-build-and-run = Build and Run
wavey-build-busy = A build is already running.
wavey-build-not-saved = The scene couldn’t be saved, so it wasn’t built: { $reason }
wavey-build-started = Building ({ $profile })…
wavey-build-stage = Build: { $stage }…
wavey-build-failed = The build stopped at { $stage }. The last good build is still in place.
wavey-build-done = Built { $folder } ({ $assets } assets, { $size }).
wavey-build-archive = Zipped to { $archive }.
wavey-build-none-yet = There’s no build yet. Build first (Ctrl+B).
wavey-build-verified = The build’s pack is sound: { $files } files checked.
wavey-build-verify-failed = The build’s pack is damaged: { $reason }
wavey-menubar-cancel-build = Cancel Build
wavey-build-cancelling = Cancelling the build…
wavey-build-cancelled = The build was cancelled. The last good build is still in place.
wavey-build-not-running = No build is running.

# Game Settings › Build
wavey-gs-tab-build = Build
wavey-gs-tab-build-subtitle = What the built game is called and looks like.
wavey-gs-build-section = Game build
wavey-gs-build-badge = wavey.project.json
wavey-gs-build-section-line = Used when you build the game (File › Build). Changes here don’t touch the place.
wavey-gs-build-no-project = This place isn't in a Wavey project, so it has no build settings. Make one with File › New Project, or open the project's scene.
wavey-gs-build-title = Game name
wavey-gs-build-title-describe = The game's window title, and its program's name unless one is set below.
wavey-gs-build-exe = Program name
wavey-gs-build-exe-describe = The .exe's name, without .exe. Empty: the game's name.
wavey-gs-build-game-id = Game ID
wavey-gs-build-game-id-describe = Names the folder players' saves go in. Leave it and the first build picks a permanent one. Don't change it once friends play the game.
wavey-gs-build-game-id-bad = A game ID can't be empty or have spaces.
wavey-gs-build-version = Version
wavey-gs-build-version-describe = Shown in the build's README and its zip's name.
wavey-gs-build-publisher = Publisher
wavey-gs-build-publisher-describe = Who makes the game.
wavey-gs-build-icon = Icon
wavey-gs-build-icon-describe = An .ico, .png or .jpg in the project. Empty: Wavey's icon.
wavey-gs-build-icon-choose = Choose…
wavey-gs-build-icon-prompt = Choose the game's icon
wavey-gs-build-multiplayer = Multiplayer
wavey-gs-build-multiplayer-describe = Players can join each other’s game. Saved now; it works in a later version of Wavey.
wavey-gs-build-max-players = Max players
wavey-gs-build-max-players-describe = The most players in one game. Empty: no limit.
wavey-gs-build-max-players-bad = A whole number, 1 or more.
wavey-gs-build-voice = Voice chat
wavey-gs-build-voice-describe = Players can talk to each other. Saved now; voice chat isn't built yet and will ask players before it uses a microphone.
wavey-gs-build-saved = Build settings saved to wavey.project.json.

wavey-content-picker-empty = Nothing of this kind in the project or the place yet.
wavey-content-picker-new = New…

# Asset Manager › Project › Filter
wavey-assets-filter = Filter
wavey-assets-filter-all = All kinds
wavey-assets-filter-problems = Problems only
wavey-assets-filter-unused = Unused in this place
wavey-assets-import = Import…
wavey-assets-open-folder = Open folder
wavey-assets-import-prompt = Import into the project
wavey-gs-build-hide-roblox-ui = Hide Roblox's default interface
wavey-gs-build-hide-roblox-ui-describe = No top bar, chat, player list, health bar, backpack, loading screen or escape menu, and none of their keys. CoreGui stays yours: put your own menus there or in PlayerGui.
wavey-gs-build-hide-roblox-assets = Hide Roblox assets
wavey-gs-build-hide-roblox-assets-describe = Keeps every Roblox asset out of the editor and your built game; Wavey’s stand-ins replace them. Reopen the place to see the change.
wavey-roblox-none = This place uses no Roblox assets.
wavey-roblox-converting = Converting { $count } Roblox assets to Wavey assets…
wavey-roblox-converted = Converted { $done } of { $count } Roblox assets to Wavey assets.
wavey-roblox-not-imported = Nothing was imported.

# Settings pages Wavey adds or reshapes.

# Settings › Account: what is left once Roblox sign-in and keys are gone.
wavey-settings-network = Network

# Settings › Account › Roblox account (D-27)
wavey-account-section = Roblox account
wavey-account-roblox = Open Cloud key
wavey-account-key-placeholder = Paste your API key
wavey-account-connect = Connect
wavey-account-disconnect = Disconnect
wavey-account-describe = Lets Wavey download assets your account may use that aren’t public. Make a key on create.roblox.com › Open Cloud › API Keys with the Legacy Assets "legacy-asset:manage" permission.
wavey-account-checking = Checking the key with Roblox…
wavey-account-failed = Roblox refused the key: { $error }
wavey-account-connected = Connected. Private assets are downloaded with your key.
wavey-account-connected-as = Connected as user { $user } (key "{ $key }"). Private assets are downloaded with it.
wavey-account-connected-key = Connected with key "{ $key }". Private assets are downloaded with it.
wavey-account-no-scope = This key lacks "legacy-asset:manage", so Roblox won't deliver assets with it.

# The first launch's question (`src/roblox_consent.rs`), and its setting.
wavey-roblox-content-title = Download Roblox’s default content?
wavey-roblox-content-body = For a better experience, Wavey uses some assets Roblox owns, like the player character, the sky and the baseplate. Would you like to download them?
wavey-roblox-content-later = You can download them any time in Studio Settings › Account › Roblox default content. Once they’re downloaded, turn on Experience Settings › Build › Hide Roblox assets to keep all of them out of your built game.
wavey-roblox-content-yes = Download (recommended)
wavey-roblox-content-no = Ignore
wavey-roblox-content-setting = Allow Roblox downloads
wavey-roblox-content-describe = Lets Wavey download Roblox assets: by ID when a place uses one, and when you ask (Download below, From Roblox…). Off, places show Wavey’s own stand-ins.
wavey-dev-tools-setting = Online developer tools
wavey-dev-tools-describe = Lets Wally download packages and the script editor download Luau API definitions.
wavey-roblox-defaults-setting = Roblox default content
wavey-roblox-defaults-describe = The sky, materials, character animations and sounds Wavey’s templates and Play use.
wavey-roblox-defaults-download = Download
wavey-roblox-defaults-running = Downloading…
wavey-roblox-defaults-done = { $kept } files on this computer, { $failed } couldn’t be downloaded.
wavey-roblox-downloads-off = Turn on Allow Roblox downloads first.
wavey-updates-setting = Check for updates
wavey-updates-describe = Looks for a newer Wavey Studio on its GitHub releases.
wavey-welcome-title = Welcome to Wavey Studio!
wavey-welcome-body = The go-to Luau game editor for shipping your Roblox games as standalone executables.
wavey-welcome-assets = Wavey isn’t affiliated with Roblox, so you can’t use assets Roblox owns in the games you make. By making a game with Wavey, you confirm that you own its assets or that they’re free to use.
wavey-welcome-license = Depending on each asset’s license, you may be allowed to share your game, but not to sell it or upload it to platforms.
wavey-welcome-continue = Continue

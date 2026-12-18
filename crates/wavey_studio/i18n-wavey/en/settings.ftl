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
wavey-roblox-content-title = Download content from Roblox?
wavey-roblox-content-body = Say yes and Wavey downloads the Roblox content its templates and Play use (sky, materials, character animations and sounds), then fetches a Roblox asset by ID when a place uses one or you ask for it, under Roblox’s Terms of Use.
wavey-roblox-content-later = Not now: places show Wavey’s own stand-ins (a plain sky, bundled fonts, grey parts, silence). Turn downloads on any time in Settings › Account.
wavey-roblox-content-yes = Download from Roblox
wavey-roblox-content-no = Not now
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

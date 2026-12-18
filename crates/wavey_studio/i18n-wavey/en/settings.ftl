# Settings pages Wavey adds or reshapes.

# Settings › Account: what is left once Roblox sign-in and keys are gone.
wavey-settings-network = Network

# Settings › Account › Roblox account (D-27)
wavey-account-section = Roblox account
wavey-account-roblox = Open Cloud key
wavey-account-key-placeholder = Paste your API key
wavey-account-connect = Connect
wavey-account-disconnect = Disconnect
wavey-account-describe = Lets Wavey download assets your account may use that aren't public. Make a key on create.roblox.com › Open Cloud › API Keys with the Legacy Assets "legacy-asset:manage" permission. It is kept in Windows Credential Manager, never in a file.
wavey-account-checking = Checking the key with Roblox…
wavey-account-failed = Roblox refused the key: { $error }
wavey-account-connected = Connected. Private assets are downloaded with your key.
wavey-account-connected-as = Connected as user { $user } (key "{ $key }"). Private assets are downloaded with it.
wavey-account-connected-key = Connected with key "{ $key }". Private assets are downloaded with it.
wavey-account-no-scope = This key lacks "legacy-asset:manage", so Roblox won't deliver assets with it.

# The first launch's question (`src/roblox_consent.rs`), and its setting.
wavey-roblox-content-title = Download content from Roblox?
wavey-roblox-content-body = Wavey doesn’t ship any of Roblox’s files. Places made in Roblox Studio use Roblox’s built-in content (sky, fonts, sounds, default meshes and textures) and assets from the Creator Store. Wavey can download them from Roblox for you, as Roblox Studio does, and keep them on this computer. You download them yourself, under Roblox’s Terms of Use.
wavey-roblox-content-later = Not now: Wavey never contacts Roblox and uses its own stand-ins (a plain sky, bundled fonts, grey parts, silence). You can turn downloads on any time in Settings › Account.
wavey-roblox-content-yes = Download from Roblox
wavey-roblox-content-no = Not now
wavey-roblox-content-setting = Download content from Roblox
wavey-roblox-content-describe = Roblox’s built-in content and the public assets a place uses are downloaded from Roblox and kept on this computer. Off, Wavey never contacts Roblox and uses its own stand-ins instead. Reopen a place to see the change.
wavey-dev-tools-setting = Online developer tools
wavey-dev-tools-describe = Lets Wally download packages and the script editor download Luau API definitions, from GitHub and the Wally registry. Nothing of Roblox's.

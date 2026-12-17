# Publish and export
animation4-publish-no-keys = Nothing to publish: the clip has no keys
animation4-publish-no-rig = No rig was bound, so the poses were not nested under their parent joints; Roblox may not play them. Select the rig and publish again.
animation4-publish-missing-one = { $n } keyed joint the rig doesn’t have ({ $joints }) will not play.
animation4-publish-missing-other = { $n } keyed joints the rig doesn’t have ({ $joints }) will not play.
animation4-export-no-dialog = No save dialog: { $error }
animation4-exported = Exported { $path }
animation4-export-failed = Export failed: { $error }

# Published animations
animation4-published-error = Animation { $id }: { $error }
animation4-published-unplayable = This animation has no published AnimationId or no rig to play on
animation4-published-downloading = Downloading animation { $id }…

# Toast
animation4-toast-dismiss = Dismiss

# Dope sheet
animation4-sheet-face = Face · { $channel }
animation4-sheet-not-in-rig = Not a joint of this rig: it will not play
animation4-sheet-summary = Summary · { $name }
animation4-sheet-fps = { $fps } fps

# Top bar
animation4-undo-tooltip = Undo clip edit (Ctrl+Z)
animation4-redo-tooltip = Redo clip edit (Ctrl+Y)
animation4-skeleton-hide = Hide the skeleton
animation4-skeleton-show = Show the skeleton
animation4-fit-tooltip = Fit the clip to the timeline (F)

# Playback bar
animation4-playback = Playback
animation4-jump-start = Jump to start (Home)
animation4-prev-key = Previous key (Down)
animation4-prev-frame = Previous frame (Left)
animation4-play-pause = Play / pause (Space)
animation4-next-frame = Next frame (Right)
animation4-next-key = Next key (Up)
animation4-jump-end = Jump to end (End)
animation4-frame = Frame
animation4-start = Start
animation4-end = End

# Import and export menus
animation4-import-id = From asset ID…
animation4-import-id-hint = Download a published animation by its AnimationId and open it here, unsaved
animation4-import-file = From file…
animation4-import-file-hint = Open an FBX, glTF or .rbxm animation; FBX and glTF are fitted onto the selected rig
animation4-import-none = No saved animations for this rig
animation4-import-none-hint = Export › Save to place stores the clip in the place; it is listed here after
animation4-import-saved-hint = Open this { $class } saved in the place
animation4-export-file = .rbxm file…
animation4-export-file-hint = Write the clip as a KeyframeSequence (or CurveAnimation from the Curve Editor) model file, like Studio's Save to File
animation4-save-to-rig = Save to place
animation4-save-to-rig-hint = Store the clip in the place, under ServerStorage › RBX_ANIMSAVES › the rig's name, even for the editor's own rig — a CurveAnimation while the Curve Editor has converted it, a KeyframeSequence otherwise (undoable)
animation4-import = Import
animation4-import-tooltip = Bring a clip in: by asset ID, from a file, or one saved in the place
animation4-export = Export
animation4-export-tooltip = Write the clip out: to an .rbxm file, or into the place

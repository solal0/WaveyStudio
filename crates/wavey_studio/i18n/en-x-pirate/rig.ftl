# Auto-rigger
rig-source = Auto-rig
rig-no-cages = This here rig has no body cages, so layered clothing won’t fit it: { $reason }
rig-cache-part-failed = stashin’ { $part }: { $error }
rig-cache-upload-failed = stashin’ the upload: { $error }
rig-pick-prompt = Auto-rig a mesh, arr
rig-rigging = Riggin’ { $name }…
rig-cut-restored = { $error }. The joints went back to the last rig that cut, matey.
rig-no-workspace = The place has no Workspace, arr
rig-rigged-one = Rigged { $name }: 15 parts, { $n } triangle. Trim the joints, then Publish.
rig-rigged-other = Rigged { $name }: 15 parts, { $n } triangles. Trim the joints, then Publish.

# Publish
rig-joint-guarded = { $joint } drops anchor where its limb ends: a joint stays between its neighbours and inside the mesh.

# Model sources
rig-model-read-failed = couldn’t read { $path }: { $error }
rig-model-already-rigged-one = The model be rigged already ({ $n } Bone or Motor6D instance): the auto-rigger takes an unrigged model
rig-model-already-rigged-other = The model be rigged already ({ $n } Bone or Motor6D instances): the auto-rigger takes an unrigged model
rig-model-unions-one = The model holds { $n } union operation, which the auto-rigger can’t read: turn it into a MeshPart first, matey
rig-model-unions-other = The model holds { $n } union operations, which the auto-rigger can’t read: convert ’em to MeshParts first
rig-model-empty = The model be empty: it holds no parts to rig
rig-model-fetch-failed = Couldn’t fetch the model’s meshes (be ye offline?): { $errors }
rig-model-no-geometry = The model has no visible geometry to rig, arr
rig-model-mixed-texture = The model’s parts don’t all share one texture, so the rig comes out without it, matey
rig-model-mixed-surface = The model’s parts don’t all share one SurfaceAppearance, so the rig comes out without it, matey
rig-model-mixed-colour = The model’s parts don’t all share one colour, so the rig comes out without it, matey

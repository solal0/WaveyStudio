# Settings › Beta features: one name and description per feature
beta-luau-exports-name = Luau Exports and Cyclic Requires
beta-luau-exports-describe = export local, export const and export function in a ModuleScript, like Studio's beta of the same name: the module returns a table of what it exports, and two modules that export can require each other. Mixing export with a top-level return is a compile error there too.
beta-orthographic-name = Orthographic Camera
beta-orthographic-describe = The 3D view follows the place camera's ProjectionType, OrthographicSize and OrthographicMode, like Studio's beta of the same name: set workspace.CurrentCamera.ProjectionType to Orthographic and the view goes flat at that size, and zooming writes the size back.
beta-camera-controls-name = New Studio Camera Controls
beta-camera-controls-describe = The edit camera flies like Studio's beta of the same name: Adaptive, FPS and Orbit modes under the View Selector, fly speed that follows the focus distance, wheel zoom towards the cursor, Alt + right drag to dolly, and Focus that glides in and frames the selection at 70% of the view.
beta-draggers-name = Next-Gen Draggers
beta-draggers-describe = Move and Rotate handles in the look of Studio's beta of the same name: its colours, smaller and thinner handles, positive arrows only with a square to drag along each plane, and rings drawn on their near half inside a white view ring, with a trackball inside them for a free turn.
beta-ui-particles-name = UI Particles
beta-ui-particles-describe = Lists ParticleEmitter2D in the Explorer's insert picker and the UI Editor's +, like Studio's beta of the same name. Particles draw on screen, on the UI Editor canvas and on BillboardGuis and SurfaceGuis whether this is on or not, and scripts can Emit and Clear them.
beta-ugc-visual-name = Visualizing UGC Validation
beta-ugc-visual-describe = Click a finding in Check Avatar Item and the 3D view draws where it failed on the item, in Studio's colours: open edges of a mesh that isn't watertight, and the vertices of a cage whose UVs moved off the template. Other checks have no spot to point at and draw nothing, as in Studio.
beta-alpha-mode-name = MaterialVariant Alpha Mode
beta-alpha-mode-describe = Lists AlphaMode on a MaterialVariant and draws each mode the way Studio's beta of the same name does: Overlay shows the part colour where the colour map is clear, TintMask tints only where it is opaque, and Transparency cuts the surface out below half alpha. Off, the alpha is ignored, as in Studio, but the property still saves.
beta-auto-reimport-name = Auto-Reimport
beta-auto-reimport-describe = Reimport for imported 3D models, like Studio's beta of the same name: the Explorer's menu can reimport a model from its file, pick the file, and turn on Auto-Reimport, which reimports whenever the file is saved, for this session. Each reimport uploads the file again, so the meshes get new asset ids.
beta-solid-meshes-name = Solid Modeling On Meshes
beta-solid-meshes-describe = Union, Intersect and Negate take MeshParts, like Studio's beta of the same name: a mesh carves as its own triangles, and one that isn't closed is refused in Studio's words. Studio makes a MeshPart that saves only as a box and can't be separated; this makes a union, so the shape saves and Separate gives the MeshPart back. Off, a MeshPart carves as its box.
beta-if-local-name = If Local/Const Bindings
beta-if-local-describe = if local, if const and while local/while const, like Studio's beta of the same name: a binding scoped to the block that runs only when its value is truthy. One name and one value for now, as in Studio. Script Analysis knows the syntax too.
beta-sample-name = Sample feature
beta-sample-describe = Gates nothing. Listed only when RBX_STUDIO_BETA_SAMPLE is set, to try the page.

# Errors
beta-error-no-config-dir = no config directory for beta.json

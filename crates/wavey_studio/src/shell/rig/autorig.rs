//! The auto-rigger in the editor: an unrigged character mesh becomes an R15
//! rig in the place (`wavey_autorig` fits the skeleton and cuts the 15 body
//! parts). The parts are written into the local asset cache as `version
//! 2.00` meshes and the rig is built from them through the Rig Builder, so
//! the 3D view and the Animation Editor work on it at once, before anything
//! is uploaded. Moving a joint, turning the front or mirroring cuts the
//! parts again and rebuilds the rig in place. Publish uploads the 15 parts
//! as one model, through the same Open Cloud import as Model › Import 3D
//! Model…, and points each part at its real mesh.

use std::path::{Path, PathBuf};

use glam::Vec3;
use gpui_kit::{AppContext as _, Context, PathPromptOptions};
use wavey_autorig::{Body, CageTemplate, Fit, FitOptions, Joint, Mesh, Orientation, Part, Side};
use wavey_dom::{Ref, Variant, WeakDom};

use crate::command_bar::Feedback;
use crate::explorer;
use crate::shell::Shell;
use crate::workspace_view::JointPhase;

use super::autorig_model::{self, Look};
use super::bundle::{Family, Piece, Pieces};
use super::cage_templates;
use super::insert::spawn_top;
use super::{build_rig, BodyColors, BodyScale, BodyShape, JointStyle, RigOptions, RigType};

const SOURCE: &str = key!("rig-source");
/// Where the cut parts live in the local asset cache, under a folder per
/// cut named by its content, so a re-cut never shows a stale mesh.
const CACHE_FOLDER: &str = "wavey-local/autorig";
/// How tall the rig stands: the Classic body's height, which the Animation
/// Editor's example clips are keyed for.
pub(crate) const HEIGHT: f32 = 5.2;

/// A mesh being rigged, and the rig made of it so far.
pub(crate) struct AutoRig {
    pub(crate) source: PathBuf,
    mesh: Mesh,
    /// What the source model's parts wear, for a `.rbxm` source.
    look: Look,
    pub(crate) fit: Fit,
    /// Mirror every joint edit to the other side.
    pub(crate) symmetric: bool,
    /// The joint the panel's fields edit.
    pub(crate) joint: Joint,
    /// The rig built from the last cut.
    pub(crate) model: Option<Ref>,
    pub(crate) warnings: Vec<String>,
    /// A cut is running in the background.
    pub(crate) busy: bool,
    /// Skin each part to its neighbours' bones too, so a bend is smooth
    /// across the joint (Roblox's skinned bodies); otherwise each part
    /// stays rigid.
    pub(crate) smooth: bool,
    /// The fit moved while a cut was running: cut again when it lands.
    stale: bool,
    /// Where the joint a marker drag holds stood when it was grabbed.
    grabbed: Option<Vec3>,
    /// Where the fit's origin stands in the place: the built rig's root
    /// joint less the fit's (the Rig Builder stands the rig on the place).
    origin: Vec3,
    /// The mesh's bounds under the fit, which a moved joint stays inside
    /// (see [`wavey_autorig::guard`]).
    bounds: (Vec3, Vec3),
    /// Each rig built so far, newest last, with the fit it was cut along:
    /// an undo or redo that brings one back brings its fit back with it.
    placed: Vec<Placed>,
}

/// A rig the auto-rigger built, and the fit and origin it stood on.
#[derive(Clone)]
struct Placed {
    model: Ref,
    fit: Fit,
    origin: Vec3,
}

/// How many built rigs [`AutoRig::placed`] remembers: more than the undo
/// history keeps.
const PLACED: usize = 256;

/// One cut's output: the parts, the cache paths their meshes went to, and
/// where the fit it was cut along put the root joint.
struct Cut {
    body: Body,
    uris: Vec<String>,
    root: Vec3,
    /// The fit it was cut along.
    fit: Fit,
}

/// The `rbxasset://` path a part's mesh is cached under.
fn local_uri(folder: &str, part: Part) -> String {
    format!("rbxasset://{CACHE_FOLDER}/{folder}/{}.mesh", part.name())
}

/// What Publish uploads, cached beside the parts' meshes under each cut's
/// folder: so a rig still pointing at those meshes can be published from
/// the model alone, after the auto-rigger was left or the place reopened.
const UPLOAD_FILE: &str = "upload.glb";

/// The same upload without the body cages, cached beside it when it has
/// them: Publish falls back to it should Roblox refuse the caged one, so a
/// cage the importer dislikes never costs the rig its meshes.
const PLAIN_FILE: &str = "upload-plain.glb";

/// Cuts `mesh` along `fit` and writes each part into the local asset cache.
///
/// With `templates` the body also gets outer cages bent onto the fit, for
/// layered clothing; without them (`cage_error` says why) it is warned.
fn cut(
    mesh: &Mesh,
    fit: &Fit,
    smooth: bool,
    templates: Option<&[CageTemplate]>,
    cage_error: Option<String>,
) -> Result<Cut, String> {
    let mut body = wavey_autorig::split(mesh, fit).map_err(|e| e.to_string())?;
    let mut cages = Vec::new();
    let mut reason = cage_error;
    if let Some(templates) = templates {
        match wavey_autorig::fit_cages(&body, templates) {
            Ok(fitted) => cages = fitted,
            Err(e) => reason = Some(e.to_string()),
        }
    }
    if let Some(reason) = reason {
        body.warnings.push(t!("rig-no-cages", reason = reason));
    }
    // A skinned part is a `version 4.00` mesh carrying its bones and
    // weights; a rigid one the plain `version 2.00`.
    let skin = smooth.then(|| wavey_autorig::weights(mesh, fit, &body));
    // Skinned, the upload carries the R15 armature and every part's
    // weights; rigid, just the 15 meshes.
    let write = |cages: &[Mesh]| match &skin {
        Some(skin) => wavey_autorig::gltf_skinned(&body, skin, cages),
        None => wavey_autorig::gltf(&body, cages),
    };
    let upload = write(&cages);
    let plain = (!cages.is_empty()).then(|| write(&[]));
    let meshes: Vec<Vec<u8>> = body
        .parts
        .iter()
        .map(|p| match &skin {
            Some(skin) => wavey_autorig::mesh_v4(&p.mesh, Some(skin.part(p.part))),
            None => wavey_autorig::mesh_v2(&p.mesh),
        })
        .collect();
    let hash = meshes.iter().fold(0u64, |h, bytes| {
        h.rotate_left(7) ^ crate::recovery::fnv1a(bytes)
    });
    let folder = format!("{hash:016x}");
    let cache = wavey_assets::AssetCache::new(None).map_err(|e| e.to_string())?;
    let mut uris = Vec::with_capacity(meshes.len());
    for (part, bytes) in body.parts.iter().zip(&meshes) {
        let uri = local_uri(&folder, part.part);
        let relative = uri.trim_start_matches("rbxasset://");
        cache
            .put_native(relative, bytes)
            .map_err(|e| t!("rig-cache-part-failed", part = part.part.name(), error = e))?;
        uris.push(uri);
    }
    cache
        .put_native(&format!("{CACHE_FOLDER}/{folder}/{UPLOAD_FILE}"), &upload)
        .map_err(|e| t!("rig-cache-upload-failed", error = e))?;
    if let Some(plain) = plain {
        cache
            .put_native(&format!("{CACHE_FOLDER}/{folder}/{PLAIN_FILE}"), &plain)
            .map_err(|e| t!("rig-cache-upload-failed", error = e))?;
    }
    Ok(Cut {
        body,
        uris,
        root: fit.joint(Joint::Root),
        fit: fit.clone(),
    })
}

fn v3(v: Vec3) -> [f32; 3] {
    v.to_array()
}

/// The Rig Builder's body parts for a cut: each part's own size, its
/// local mesh and its rig attachments. `HumanoidRootPart` stays stock.
fn pieces(cut: &Cut, look: &Look, mut stock: Pieces) -> Pieces {
    for (part, uri) in cut.body.parts.iter().zip(&cut.uris) {
        stock.insert(
            part.part.name().to_owned(),
            Piece {
                name: part.part.name().to_owned(),
                family: Family::Classic,
                mesh: 0,
                local: Some(uri.clone()),
                texture: look.texture,
                surface: look.surface,
                face: false,
                init: v3(part.size),
                original: v3(part.size),
                cage: None,
                hsr: Vec::new(),
                rig: part
                    .attachments
                    .iter()
                    .map(|(name, at)| (name.clone(), v3(*at)))
                    .collect(),
                extra: part
                    .accessories
                    .iter()
                    .map(|(name, at)| (name.clone(), v3(*at)))
                    .collect(),
            },
        );
    }
    stock
}

/// The rig's name: the file's own.
fn name_of(path: &Path) -> String {
    path.file_stem()
        .map_or_else(|| "Rig".into(), |s| s.to_string_lossy().into_owned())
}

impl Shell {
    /// Animation Editor › Rigging › Auto-rig a mesh…: the file picker.
    pub(crate) fn choose_autorig(&mut self, cx: &mut Context<Self>) {
        let prompt = crate::file_picker::prompt_for_paths(cx, PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some(t!("rig-pick-prompt").into()),
        });
        cx.spawn(async move |shell, cx| {
            let Ok(Ok(Some(paths))) = prompt.await else {
                return;
            };
            if let Some(path) = paths.into_iter().next() {
                let _ = shell.update(cx, |shell, cx| shell.start_autorig(path, cx));
            }
        })
        .detach();
    }

    /// Reads `path`, fits the skeleton and builds the first rig, in the
    /// background.
    pub(crate) fn start_autorig(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        self.autorig_report(Ok(t!("rig-rigging", name = name_of(&path))), cx);
        let source = path.clone();
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_spawn(async move {
                    let (mesh, look) = if autorig_model::is_model(&path) {
                        autorig_model::read(&path)?
                    } else {
                        let mesh = wavey_autorig::read(&path).map_err(|e| e.to_string())?;
                        (mesh, Look::default())
                    };
                    let fit = wavey_autorig::fit(&mesh, HEIGHT).map_err(|e| e.to_string())?;
                    let cut = match cage_templates::mannequin() {
                        Ok(t) => cut(&mesh, &fit, true, Some(&t), None)?,
                        Err(e) => cut(&mesh, &fit, true, None, Some(e))?,
                    };
                    Ok::<_, String>((mesh, look, fit, cut))
                })
                .await;
            let _ = this.update(cx, |shell, cx| match result {
                Ok((mesh, look, fit, cut)) => {
                    let warnings = fit.warnings.clone();
                    shell.anim_set_autorig(Some(AutoRig {
                        source,
                        symmetric: true,
                        joint: Joint::Neck,
                        model: None,
                        warnings,
                        busy: false,
                        smooth: true,
                        stale: false,
                        grabbed: None,
                        origin: Vec3::ZERO,
                        bounds: wavey_autorig::mesh_bounds(&mesh, &fit),
                        placed: Vec::new(),
                        mesh,
                        look,
                        fit,
                    }));
                    shell.place_autorig(cut, cx);
                }
                Err(err) => shell.autorig_report(Err(err), cx),
            });
        })
        .detach();
    }

    /// Moves one joint (and its mirror, when symmetric), then re-cuts.
    pub(crate) fn autorig_move_joint(&mut self, joint: Joint, to: Vec3, cx: &mut Context<Self>) {
        let guarded = self
            .anim_autorig_mut()
            .is_some_and(|rig| rig.set_joint(joint, to));
        if guarded {
            self.autorig_guarded(joint, cx);
        }
        self.recut_autorig(cx);
    }

    /// A drag on a joint marker in the 3D view (see
    /// `workspace_view::joints`): the press selects the joint, each step
    /// moves it (and its mirror) with the markers following, and the release
    /// cuts again, as a panel edit does, one rebuild, one undo step.
    pub(crate) fn autorig_drag_joint(
        &mut self,
        index: usize,
        to: Vec3,
        phase: JointPhase,
        cx: &mut Context<Self>,
    ) {
        let Some(&joint) = Joint::ALL.get(index) else {
            return;
        };
        let Some(rig) = self.anim_autorig_mut() else {
            return;
        };
        let at = to - rig.origin;
        match phase {
            JointPhase::Press => {
                rig.grabbed = Some(rig.fit.joint(joint));
                rig.joint = joint;
                self.anim_select_joint(joint.part().name());
            }
            JointPhase::Drag => {
                rig.set_joint(joint, at);
            }
            JointPhase::Release => {
                let guarded = rig.set_joint(joint, at);
                // A click on a marker only selects its joint.
                let from = rig.grabbed.take();
                if from.is_none_or(|from| from.distance(at) > 1e-4) {
                    if guarded {
                        self.autorig_guarded(joint, cx);
                    }
                    self.recut_autorig(cx);
                }
            }
        }
        self.sync_autorig_markers(cx);
        cx.notify();
    }

    /// Turns the mesh's front a quarter (or, with `2`, a half) turn and
    /// fits again: Avatar Setup's "Manually Align Front".
    pub(crate) fn autorig_turn(&mut self, quarter_turns: i32, cx: &mut Context<Self>) {
        let Some(rig) = self.anim_autorig_mut() else {
            return;
        };
        let orientation: Orientation = rig.fit.orientation.turned(quarter_turns);
        let options = FitOptions {
            height_studs: HEIGHT,
            orientation: Some(orientation),
            symmetric: rig.symmetric,
            ..FitOptions::default()
        };
        match wavey_autorig::fit_with(&rig.mesh, &options) {
            Ok(fit) => {
                rig.warnings = fit.warnings.clone();
                rig.bounds = wavey_autorig::mesh_bounds(&rig.mesh, &fit);
                rig.fit = fit;
                self.recut_autorig(cx);
            }
            Err(err) => self.autorig_report(Err(err.to_string()), cx),
        }
    }

    /// Cuts the parts again for the current fit, in the background, and
    /// rebuilds the rig.
    pub(crate) fn recut_autorig(&mut self, cx: &mut Context<Self>) {
        let Some(rig) = self.anim_autorig_mut() else {
            return;
        };
        if rig.busy {
            rig.stale = true;
            return;
        }
        rig.busy = true;
        rig.stale = false;
        let (mesh, fit, smooth) = (rig.mesh.clone(), rig.fit.clone(), rig.smooth);
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_spawn(async move {
                    match cage_templates::mannequin() {
                        Ok(t) => cut(&mesh, &fit, smooth, Some(&t), None),
                        Err(e) => cut(&mesh, &fit, smooth, None, Some(e)),
                    }
                })
                .await;
            let _ = this.update(cx, |shell, cx| {
                let stale = shell.anim_autorig_mut().is_some_and(|rig| {
                    rig.busy = false;
                    rig.stale
                });
                match result {
                    Ok(cut) => shell.place_autorig(cut, cx),
                    Err(err) => {
                        // Back to the fit the standing rig was cut along.
                        let restored = shell.anim_autorig_mut().is_some_and(AutoRig::restore);
                        let err = if restored {
                            t!("rig-cut-restored", error = err)
                        } else {
                            err
                        };
                        shell.autorig_report(Err(err), cx);
                        shell.sync_autorig_markers(cx);
                    }
                }
                // An edit made while this cut ran gets a cut of its own.
                if stale {
                    shell.recut_autorig(cx);
                }
            });
        })
        .detach();
    }

    /// Replaces the previous cut's rig (if any) with one built from `cut`,
    /// and binds the Animation Editor to it.
    fn place_autorig(&mut self, cut: Cut, cx: &mut Context<Self>) {
        let Some(workspace) = explorer::find_service(&self.dom, "Workspace") else {
            return self.autorig_report(Err(t!("rig-no-workspace").into()), cx);
        };
        let Some((source, old)) = self.anim_autorig().map(|r| (r.source.clone(), r.model)) else {
            return;
        };
        let joints = JointStyle::of_place(&self.dom);
        let mut options = RigOptions::new(
            RigType::R15,
            BodyShape::Masculine,
            BodyScale::Classic,
            joints,
        );
        options.name = name_of(&source);
        let look = self
            .anim_autorig()
            .map(|rig| rig.look.clone())
            .unwrap_or_default();
        options.pieces = pieces(&cut, &look, std::mem::take(&mut options.pieces));
        if let Some(color) = look.color {
            options.colors = BodyColors {
                head: color,
                torso: color,
                left_arm: color,
                right_arm: color,
                left_leg: color,
                right_leg: color,
            };
        }
        options.feet = spawn_top(&self.dom, workspace);
        self.push_history();
        let replacing = old.is_some_and(|m| self.dom.get(m).is_some());
        if let Some(old) = old.filter(|&m| self.dom.get(m).is_some()) {
            self.unbind_rig_for_replace(old, cx);
            self.dom.remove(old);
        }
        let model = build_rig(&mut self.dom, &options, workspace);
        let origin = root_pivot(&self.dom, model).map(|at| at - cut.root);
        let changes = self.dom.take_changes();
        self.rebuild_explorer(cx);
        self.reselect(vec![model], cx);
        self.reflect_changes(&changes, cx);
        self.record_history_change(changes);
        let mut notes = cut.body.warnings.clone();
        if let Some(rig) = self.anim_autorig_mut() {
            rig.model = Some(model);
            rig.origin = origin.unwrap_or(rig.origin);
            rig.remember(model, cut.fit.clone());
            notes.extend(rig.warnings.iter().cloned());
        }
        for note in notes {
            self.output
                .push(crate::i18n::text(SOURCE), Feedback::Warning(note));
        }
        self.bind_rig_framed(model, !replacing, cx);
        self.resume_debug_steps(cx);
        let triangles = cut.body.triangle_count();
        self.autorig_report(Ok(tn!(triangles, "rig-rigged", name = options.name)), cx);
    }

    /// Leaves the auto-rigger, keeping the rig it made.
    pub(crate) fn finish_autorig(&mut self, cx: &mut Context<Self>) {
        self.anim_set_autorig(None);
        self.sync_autorig_markers(cx);
        cx.notify();
    }

    /// Says a joint stopped short of where it was asked to go.
    fn autorig_guarded(&mut self, joint: Joint, cx: &mut Context<Self>) {
        let note = t!("rig-joint-guarded", joint = joint.name());
        self.output
            .push_once(crate::i18n::text(SOURCE), Feedback::Warning(note));
        cx.notify();
    }

    /// After an undo or redo replaced the place: the auto-rigger takes up
    /// the fit of whichever of its rigs is back (joints, markers and the
    /// panel's fields all read it) and the Animation Editor binds to that
    /// rig. Called by [`Shell::undo`] and [`Shell::redo`].
    pub(crate) fn autorig_follow_history(&mut self, cx: &mut Context<Self>) {
        let dom = &self.dom;
        let Some(rig) = self.anim.autorig.as_mut() else {
            return;
        };
        let Some((old, new)) = rig.follow(|r| dom.get(r).is_some()) else {
            return;
        };
        if let Some(old) = old {
            self.unbind_rig_for_replace(old, cx);
        }
        if let Some(new) = new {
            self.bind_rig_framed(new, false, cx);
        }
        self.sync_autorig_markers(cx);
        cx.notify();
    }

    fn autorig_report(&mut self, result: Result<String, String>, cx: &mut Context<Self>) {
        let feedback = match result {
            Ok(message) => Feedback::Output(message),
            Err(message) => {
                // The Output dock and Command Bar can both be out of sight
                // in the Animation Editor, where a refused file (a .rbxm,
                // say) would otherwise look like nothing happened.
                self.anim.fail(message.clone());
                Feedback::Error(message)
            }
        };
        self.output
            .push_once(crate::i18n::text(SOURCE), feedback.clone());
        self.command_bar.set_feedback(feedback);
        cx.notify();
    }
}

impl AutoRig {
    /// Puts `joint` on `to` (fit space), or as near as the joint guard lets
    /// it (see [`wavey_autorig::guard`]), and its mirror too when symmetric.
    /// Whether the guard moved it off `to`.
    fn set_joint(&mut self, joint: Joint, to: Vec3) -> bool {
        let at = wavey_autorig::guard(&self.fit, joint, to, self.bounds);
        self.fit.set_joint(joint, at);
        if self.symmetric {
            match joint.side() {
                Some(side) => wavey_autorig::mirror(&mut self.fit, side),
                None => wavey_autorig::mirror(&mut self.fit, Side::Left),
            }
        }
        at.distance(to) > 1e-4
    }

    /// Notes that `model` was just built from `fit`, standing on the
    /// current origin.
    fn remember(&mut self, model: Ref, fit: Fit) {
        if self.placed.len() >= PLACED {
            self.placed.remove(0);
        }
        self.placed.push(Placed {
            model,
            fit,
            origin: self.origin,
        });
    }

    /// Puts the fit back to the one the standing rig was cut along, after a
    /// cut failed. Whether there was one.
    fn restore(&mut self) -> bool {
        let Some(placed) = self
            .placed
            .iter()
            .rev()
            .find(|p| Some(p.model) == self.model)
            .cloned()
        else {
            return false;
        };
        self.fit = placed.fit;
        self.origin = placed.origin;
        true
    }

    /// After an undo or redo replaced the place: when the rig the fit
    /// belongs to is gone, takes up the fit of the built rig that is back
    /// (the newest one `exists`), or none. Answers the rig left and the rig
    /// taken up when they differ.
    fn follow(&mut self, exists: impl Fn(Ref) -> bool) -> Option<(Option<Ref>, Option<Ref>)> {
        if self.model.is_some_and(&exists) {
            return None;
        }
        let back = self.placed.iter().rev().find(|p| exists(p.model)).cloned();
        let old = self.model;
        self.grabbed = None;
        match back {
            Some(placed) => {
                self.model = Some(placed.model);
                self.fit = placed.fit;
                self.origin = placed.origin;
            }
            None => self.model = None,
        }
        (old != self.model).then_some((old, self.model))
    }

    /// Where the 3D view draws the joint markers: every joint of the fit,
    /// in `Joint::ALL` order, where it stands in the place, and which one
    /// the panel edits. None before the first rig is built.
    pub(crate) fn markers(&self) -> (Vec<Vec3>, Option<usize>) {
        if self.model.is_none() {
            return (Vec::new(), None);
        }
        let at = Joint::ALL
            .iter()
            .map(|&j| self.fit.joint(j) + self.origin)
            .collect();
        (at, Joint::ALL.iter().position(|&j| j == self.joint))
    }
}

/// Where the built rig's root joint (`LowerTorso`'s) stands in the place.
fn root_pivot(dom: &WeakDom, model: Ref) -> Option<Vec3> {
    let rig = wavey_animation::Rig::read(dom, model);
    let root = match dom.get(rig.root?)?.properties().get("CFrame")? {
        Variant::CFrame(c) => wavey_animation::Frame::from_data(c),
        _ => return None,
    };
    let world = rig.layout(root, &|_| None);
    let joint = rig.joint_for("LowerTorso")?;
    Some(joint.pivot(world.get(&joint.part0)?).position)
}

/// Whether any `MeshId` under `root` still points at the local cache, which
/// Roblox cannot load: the rig has not been published yet.
pub(crate) fn has_local_meshes(dom: &WeakDom, root: Ref) -> bool {
    let mut pending = vec![root];
    while let Some(next) = pending.pop() {
        let Some(instance) = dom.get(next) else {
            continue;
        };
        if let Some(Variant::Content(wavey_dom::Content::Uri(uri))) =
            instance.properties().get("MeshId")
        {
            if uri.contains(CACHE_FOLDER) {
                return true;
            }
        }
        pending.extend(instance.children());
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    use wavey_autorig::test_humanoid::{humanoid, Pose};

    /// The rig the Rig Builder makes of a cut, built at the origin.
    fn rig_of(cut: &Cut) -> (WeakDom, Ref) {
        let mut options = RigOptions::new(
            RigType::R15,
            BodyShape::Masculine,
            BodyScale::Classic,
            JointStyle::Motor6D,
        );
        options.pieces = pieces(cut, &Look::default(), std::mem::take(&mut options.pieces));
        let mut dom = WeakDom::new();
        let workspace = dom.new_instance("Workspace", "Workspace", None);
        let model = build_rig(&mut dom, &options, workspace);
        (dom, model)
    }

    #[test]
    fn the_rig_puts_every_joint_where_the_fit_did() {
        let body = humanoid(Pose::A);
        let fit = wavey_autorig::fit(&body.mesh, HEIGHT).unwrap();
        let cut = Cut {
            body: wavey_autorig::split(&body.mesh, &fit).unwrap(),
            uris: Part::ALL.iter().map(|&p| local_uri("test", p)).collect(),
            root: fit.joint(Joint::Root),
            fit: fit.clone(),
        };
        let (dom, model) = rig_of(&cut);
        let rig = wavey_animation::Rig::read(&dom, model);
        assert_eq!(rig.joints.len(), 15);
        let root = rig
            .root
            .and_then(|r| match dom.get(r)?.properties().get("CFrame")? {
                Variant::CFrame(c) => Some(wavey_animation::Frame::from_data(c)),
                _ => None,
            });
        let world = rig.layout(root.unwrap(), &|_| None);
        // Joint positions agree once both are measured from the root joint
        // (the Rig Builder stands the rig on the place, the fit on y = 0).
        let pivot = |name: &str| {
            let j = rig.joint_for(name).unwrap();
            j.pivot(&world[&j.part0]).position
        };
        let origin = pivot("LowerTorso") - fit.joint(Joint::Root);
        for joint in Joint::ALL {
            let built = pivot(joint.part().name()) - origin;
            let fitted = fit.joint(joint);
            assert!(
                built.distance(fitted) < 1e-3,
                "{}: built at {built}, fitted at {fitted}",
                joint.name()
            );
        }
        // Every part shows its cached mesh.
        let hand = rig.joint_for("LeftHand").unwrap().part1;
        assert_eq!(
            dom.get(hand).unwrap().properties().get("MeshId"),
            Some(&Variant::Content(wavey_dom::Content::Uri(local_uri(
                "test",
                Part::LeftHand
            ))))
        );
        assert!(has_local_meshes(&dom, model));
    }

    fn auto_rig(mesh: Mesh, fit: Fit) -> AutoRig {
        AutoRig {
            source: PathBuf::from("body.obj"),
            bounds: wavey_autorig::mesh_bounds(&mesh, &fit),
            mesh,
            look: Look::default(),
            fit,
            symmetric: true,
            joint: Joint::Neck,
            model: None,
            warnings: Vec::new(),
            busy: false,
            smooth: true,
            stale: false,
            grabbed: None,
            origin: Vec3::ZERO,
            placed: Vec::new(),
        }
    }

    #[test]
    fn undo_and_redo_bring_back_the_fit_of_the_rig_they_bring_back() {
        let body = humanoid(Pose::A);
        let fit = wavey_autorig::fit(&body.mesh, HEIGHT).unwrap();
        let mut rig = auto_rig(body.mesh.clone(), fit.clone());
        let mut dom = WeakDom::new();
        let first = dom.new_instance("Model", "First", None);
        rig.model = Some(first);
        rig.origin = Vec3::new(0., 3., 0.);
        rig.remember(first, fit.clone());
        // A panel edit moves the elbow and the re-cut replaces the rig.
        let elbow = fit.joint(Joint::LeftElbow);
        let moved = elbow + Vec3::new(0., 0.1, 0.05);
        assert!(!rig.set_joint(Joint::LeftElbow, moved));
        dom.remove(first);
        let second = dom.new_instance("Model", "Second", None);
        rig.model = Some(second);
        rig.remember(second, rig.fit.clone());
        assert_eq!(rig.follow(|r| dom.get(r).is_some()), None);

        // Undo: the snapshot brings the first rig back under its own
        // referent, and its elbow with it.
        assert_eq!(
            rig.follow(|r| r == first),
            Some((Some(second), Some(first)))
        );
        assert_eq!(rig.fit.joint(Joint::LeftElbow), elbow);
        assert_eq!(
            rig.markers().0[Joint::ALL
                .iter()
                .position(|&j| j == Joint::LeftElbow)
                .unwrap()],
            elbow + rig.origin
        );
        // Redo: the second rig and the moved elbow.
        assert_eq!(
            rig.follow(|r| r == second),
            Some((Some(first), Some(second)))
        );
        assert!(rig.fit.joint(Joint::LeftElbow).distance(moved) < 1e-6);
        // Undo past the first rig: nothing to show markers for.
        assert_eq!(rig.follow(|_| false), Some((Some(second), None)));
        assert!(rig.markers().0.is_empty());
    }

    #[test]
    fn a_failed_cut_goes_back_to_the_standing_rigs_fit() {
        let body = humanoid(Pose::A);
        let fit = wavey_autorig::fit(&body.mesh, HEIGHT).unwrap();
        let mut rig = auto_rig(body.mesh.clone(), fit.clone());
        let mut dom = WeakDom::new();
        let model = dom.new_instance("Model", "Rig", None);
        rig.model = Some(model);
        rig.remember(model, fit.clone());
        rig.set_joint(Joint::Neck, fit.joint(Joint::Neck) + Vec3::Y * 0.05);
        assert!(rig.restore());
        assert_eq!(rig.fit.joint(Joint::Neck), fit.joint(Joint::Neck));
    }

    #[test]
    fn a_knee_dragged_onto_the_neck_is_held_on_its_leg() {
        let body = humanoid(Pose::A);
        let fit = wavey_autorig::fit(&body.mesh, HEIGHT).unwrap();
        let mut rig = auto_rig(body.mesh.clone(), fit.clone());
        assert!(rig.set_joint(Joint::LeftKnee, fit.joint(Joint::Neck)));
        let knee = rig.fit.joint(Joint::LeftKnee);
        assert!(knee.y < fit.joint(Joint::LeftHip).y, "{knee}");
        // Its mirror followed.
        let right = rig.fit.joint(Joint::RightKnee);
        assert!((right.x + knee.x).abs() < 1e-4 && (right.y - knee.y).abs() < 1e-4);
    }

    #[test]
    fn local_uris_name_the_part_under_the_cut() {
        assert_eq!(
            local_uri("00ff", Part::LeftHand),
            "rbxasset://wavey-local/autorig/00ff/LeftHand.mesh"
        );
    }
}

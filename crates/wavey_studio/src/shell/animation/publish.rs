//! The clip leaving the editor: written to an `.rbxm` file, one
//! `KeyframeSequence` at the root of a model file, which is what Studio's
//! own "Save to File" writes.

use std::path::{Path, PathBuf};

use gpui_kit::*;
use wavey_animation::{Clip, Rig};
use wavey_dom::WeakDom;

use crate::command_bar::Feedback;

use super::Shell;

/// Where the Output lines of a publish or export are filed.
const SOURCE: &str = "Animation";

/// The clip as a model file, and what in it may not play on the rig.
pub(super) struct Packed {
    pub(super) bytes: Vec<u8>,
    pub(super) warning: Option<String>,
}

/// Writes the Curve Editor's animation as the only root of a fresh model
/// file, its joint folders nested along `rig`.
pub(super) fn pack_curves(
    animation: &wavey_animation::curve::file::CurveAnimation,
    rig: Option<&Rig>,
) -> Result<Packed, String> {
    let mut dom = WeakDom::new();
    wavey_animation::curve::file::write(&mut dom, None, animation, rig);
    let bytes = crate::save::Format::Binary.encode(&dom)?;
    Ok(Packed {
        bytes,
        warning: warning(&wavey_animation::curve::file::bake(animation, 30.), rig),
    })
}

/// Writes `clip` as the only root of a fresh place file. Poses nest under
/// their parent joints when `rig` is given, which is what Roblox needs to
/// play them; joints `rig` lacks are written flat.
pub(super) fn pack(clip: &Clip, rig: Option<&Rig>) -> Result<Packed, String> {
    if clip
        .keyframes
        .iter()
        .all(|k| k.poses.is_empty() && k.faces.is_empty())
    {
        return Err(t!("animation4-publish-no-keys").into());
    }
    let mut dom = WeakDom::new();
    wavey_animation::sequence::write(&mut dom, None, clip, rig);
    let bytes = crate::save::Format::Binary.encode(&dom)?;
    Ok(Packed {
        bytes,
        warning: warning(clip, rig),
    })
}

/// What a player of this clip would miss, said in a sentence.
fn warning(clip: &Clip, rig: Option<&Rig>) -> Option<String> {
    let Some(rig) = rig else {
        return Some(t!("animation4-publish-no-rig").into());
    };
    let missing: Vec<String> = clip
        .joints()
        .into_iter()
        .filter(|joint| rig.joint_for(joint).is_none())
        .collect();
    match missing.len() {
        0 => None,
        n => {
            let shown: Vec<&str> = missing.iter().take(4).map(String::as_str).collect();
            let more = if n > 4 { ", \u{2026}" } else { "" };
            Some(tn!(
                n,
                "animation4-publish-missing",
                joints = format!("{}{more}", shown.join(", "))
            ))
        }
    }
}

impl Shell {
    fn anim_rig(&self) -> Option<Rig> {
        self.anim.bound.as_ref().map(|b| b.rig.clone())
    }

    /// Opens whichever dialog was asked for since the last frame.
    pub(in crate::shell) fn realize_animation_dialogs(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match self.anim.dialog_requested.take() {
            Some(super::AnimDialog::ImportId) => self.open_animation_id_prompt(window, cx),
            None => return,
        }
        // A scripted run waiting on the dialog goes on after this frame.
        if self.anim.debug_rest.is_some() {
            cx.spawn(async move |this, cx| {
                let _ = this.update(cx, |shell, cx| shell.resume_debug_steps(cx));
            })
            .detach();
        }
    }

    /// Asks where to write the clip as an `.rbxm` (straight into
    /// `RBX_STUDIO_EXPORT_DIR` when it is set) and writes it there.
    pub(in crate::shell) fn export_animation_rbxm(&mut self, cx: &mut Context<Self>) {
        let suggested = format!("{}.rbxm", file_name(&self.anim.editor.clip.name));
        if let Ok(directory) = std::env::var(crate::shell::export::EXPORT_DIR_VARIABLE) {
            self.write_animation_rbxm(&Path::new(&directory).join(suggested), cx);
            return;
        }
        let directory = self
            .path
            .parent()
            .map(Path::to_path_buf)
            .unwrap_or_else(|| PathBuf::from("."));
        let picked = crate::file_picker::prompt_for_new_path(cx, &directory, Some(&suggested));
        cx.spawn(async move |this, cx| {
            let Ok(picked) = picked.await else {
                return;
            };
            let _ = this.update(cx, |shell, cx| match picked {
                Ok(Some(path)) => shell.write_animation_rbxm(&path, cx),
                Ok(None) => {}
                Err(err) => {
                    shell.anim.fail(t!(
                        "animation4-export-no-dialog",
                        error = format!("{err:#}")
                    ));
                    cx.notify();
                }
            });
        })
        .detach();
    }

    pub(super) fn write_animation_rbxm(&mut self, path: &Path, cx: &mut Context<Self>) {
        let rig = self.anim_rig();
        let packed = match self.anim.editor.curve_animation() {
            Some(curves) => pack_curves(&curves, rig.as_ref()),
            None => pack(&self.anim.editor.clip, rig.as_ref()),
        };
        let written = packed.and_then(|packed| {
            crate::save::write_atomic(path, &packed.bytes).map(|()| packed.warning)
        });
        match written {
            Ok(warning) => {
                let line = t!("animation4-exported", path = path.display());
                self.output
                    .push_once(SOURCE, Feedback::Output(line.clone()));
                match warning {
                    Some(w) => self.anim.warn(format!("{line}. {w}")),
                    None => self.anim.say(line),
                }
            }
            Err(err) => self.anim.fail(t!("animation4-export-failed", error = err)),
        }
        cx.notify();
    }
}

/// `name` without the characters a file name cannot hold.
fn file_name(name: &str) -> String {
    let cleaned: String = name
        .chars()
        .map(|c| if "/\\:*?\"<>|".contains(c) { '_' } else { c })
        .collect();
    match cleaned.trim() {
        "" => "Animation".into(),
        trimmed => trimmed.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use wavey_animation::{Clip, Frame, Keyframe, PoseKey};

    use super::{file_name, pack};

    #[test]
    fn a_packed_clip_reads_back_as_the_same_keys() {
        let mut clip = Clip {
            name: "Wave".into(),
            ..Clip::default()
        };
        let mut first = Keyframe::at(0.0);
        first
            .poses
            .insert("RightUpperArm".into(), PoseKey::new(Frame::IDENTITY));
        clip.keyframes.push(first);
        let mut last = Keyframe::at(0.5);
        last.poses
            .insert("RightUpperArm".into(), PoseKey::new(Frame::IDENTITY));
        clip.keyframes.push(last);
        let packed = pack(&clip, None).expect("packs");
        assert!(packed.warning.is_some(), "no rig: the poses are flat");
        let back = wavey_animation::import::asset::clip_from_model(&packed.bytes, "Wave")
            .expect("reads back");
        assert_eq!(back.keyframes.len(), 2);
        assert_eq!(back.joints(), vec!["RightUpperArm".to_string()]);
        assert!((back.length() - 0.5).abs() < 1e-4);
    }

    #[test]
    fn an_empty_clip_is_refused() {
        assert!(pack(&Clip::default(), None).is_err());
    }

    #[test]
    fn file_names_lose_path_characters() {
        assert_eq!(file_name("Run/Jump"), "Run_Jump");
        assert_eq!(file_name("  "), "Animation");
    }
}

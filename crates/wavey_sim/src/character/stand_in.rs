//! Wavey's own stand-ins for the stock `Animate` animations, played when
//! Roblox's can't be downloaded (the user said no to Roblox downloads, or
//! is offline with nothing kept): plain limb swings made here, so a
//! character still idles, walks, jumps and climbs instead of standing stiff.
//!
//! R15 joints all turn about their own X to swing a limb forward. R6's
//! shoulders and hips turn about Z, and its left joints are mirrored, so
//! "both forward" is opposite angles there (as the old `Animate` script set
//! `DesiredAngle`).

use std::collections::BTreeMap;
use std::f32::consts::{FRAC_PI_2, PI};

use wavey_animation::{Clip, Frame, Keyframe, PoseKey, Priority};

use super::animate::{R15, R6};

/// One key: `(right arm, left arm, right leg, left leg)` swing, forward
/// positive, in radians.
type Swing = (f32, f32, f32, f32);

fn keyframe(time: f32, (ra, la, rl, ll): Swing, r15: bool) -> Keyframe {
    let joint = |angle: f32| match r15 {
        true => Frame::angles(angle, 0., 0.),
        false => Frame::angles(0., 0., angle),
    };
    // R6's left joints face the other way: forward is a negative angle.
    let left = if r15 { 1. } else { -1. };
    let (r_arm, l_arm, r_leg, l_leg) = match r15 {
        true => (
            "RightUpperArm",
            "LeftUpperArm",
            "RightUpperLeg",
            "LeftUpperLeg",
        ),
        false => ("Right Arm", "Left Arm", "Right Leg", "Left Leg"),
    };
    let poses = BTreeMap::from([
        (r_arm.to_owned(), PoseKey::new(joint(ra))),
        (l_arm.to_owned(), PoseKey::new(joint(la * left))),
        (r_leg.to_owned(), PoseKey::new(joint(rl))),
        (l_leg.to_owned(), PoseKey::new(joint(ll * left))),
    ]);
    Keyframe {
        poses,
        ..Keyframe::at(time)
    }
}

/// A clip of `keys`, `(time, swing)`.
fn clip(name: &str, looped: bool, keys: &[(f32, Swing)], r15: bool) -> Clip {
    Clip {
        name: name.to_owned(),
        looped,
        priority: Priority::Core,
        keyframes: keys.iter().map(|&(t, s)| keyframe(t, s, r15)).collect(),
    }
}

/// A stride: limbs swing `a` either way over `period` seconds, arms
/// against their legs.
fn stride(name: &str, a: f32, period: f32, r15: bool) -> Clip {
    let one = (a, -a, -a, a);
    let other = (-a, a, a, -a);
    clip(
        name,
        true,
        &[(0., one), (period / 2., other), (period, one)],
        r15,
    )
}

/// The stand-in for stock `Animate` animation `id`, if it is one.
pub(crate) fn clip_for(id: u64) -> Option<Clip> {
    let (state, r15) = [(R15, true), (R6, false)]
        .into_iter()
        .find_map(|(states, r15)| {
            states
                .iter()
                .find(|(_, entries)| entries.iter().any(|(_, entry, _)| *entry == id))
                .map(|(state, _)| (*state, r15))
        })?;
    let up = PI * 0.9;
    let rest = (0., 0., 0., 0.);
    Some(match state {
        "idle" | "swimidle" => clip(
            state,
            true,
            &[(0., rest), (2., (0.04, 0.04, 0., 0.)), (4., rest)],
            r15,
        ),
        "walk" => stride(state, 0.5, 1.0, r15),
        "run" => stride(state, 0.9, 0.7, r15),
        "swim" => stride(state, 1.2, 1.2, r15),
        "jump" => clip(state, false, &[(0., rest), (0.2, (up, up, 0., 0.))], r15),
        "fall" => clip(
            state,
            true,
            &[(0., (up, up, 0., 0.)), (1., (up, up, 0., 0.))],
            r15,
        ),
        "climb" => clip(
            state,
            true,
            &[
                (0., (up, 2.2, -0.6, 0.)),
                (0.5, (2.2, up, 0., -0.6)),
                (1., (up, 2.2, -0.6, 0.)),
            ],
            r15,
        ),
        "sit" => clip(state, true, &[(0., (0., 0., FRAC_PI_2, FRAC_PI_2))], r15),
        "toolnone" => {
            let mut held = clip(state, true, &[(0., (FRAC_PI_2, 0., 0., 0.))], r15);
            // Only the arm holding the tool, over the walk.
            held.priority = Priority::Idle;
            for k in &mut held.keyframes {
                k.poses
                    .retain(|joint, _| joint.starts_with("Right") && joint.contains("Arm"));
            }
            held
        }
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_stock_states_have_stand_ins_and_others_do_not() {
        let walk = clip_for(super::super::animate::r15_animation("walk").unwrap()).unwrap();
        assert!(walk.looped);
        assert_eq!(walk.keyframes.len(), 3);
        assert!(walk.keyframes[0].poses.contains_key("LeftUpperLeg"));
        // R6 idle (180435571) poses R6's limbs.
        let idle = clip_for(180435571).unwrap();
        assert!(idle.keyframes[0].poses.contains_key("Left Arm"));
        // A dance has no stand-in; an unknown id neither.
        assert!(clip_for(507771019).is_none());
        assert!(clip_for(1).is_none());
        let tool = clip_for(507768375).unwrap();
        assert_eq!(
            tool.keyframes[0].poses.keys().collect::<Vec<_>>(),
            ["RightUpperArm"]
        );
    }
}

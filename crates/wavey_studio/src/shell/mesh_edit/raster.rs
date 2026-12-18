//! wavey: the Mesh Editor's view, drawn on the CPU: an orbit camera, a
//! z-buffered, lit and textured raster of the mesh with a ground grid, and
//! the projection that the overlay and picking share. A mesh someone edits
//! by hand is small enough for this, and it needs nothing of the renderer.

use std::collections::HashMap;

use image::RgbaImage;

/// The vertical field of view, radians.
const FOV: f32 = 0.8;
const NEAR: f32 = 0.01;

type V3 = [f32; 3];

pub(super) fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
pub(super) fn add(a: V3, b: V3) -> V3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
pub(super) fn scale(a: V3, s: f32) -> V3 {
    [a[0] * s, a[1] * s, a[2] * s]
}
pub(super) fn dot(a: V3, b: V3) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
pub(super) fn cross(a: V3, b: V3) -> V3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
pub(super) fn normalize(a: V3) -> V3 {
    let len = dot(a, a).sqrt();
    if len > 1e-12 {
        scale(a, 1.0 / len)
    } else {
        [0.0, 1.0, 0.0]
    }
}

/// `p` turned `angle` radians about the unit `axis` through `pivot`.
pub(super) fn rotate(p: V3, pivot: V3, axis: V3, angle: f32) -> V3 {
    let v = sub(p, pivot);
    let (s, c) = angle.sin_cos();
    let turned = add(
        add(scale(v, c), scale(cross(axis, v), s)),
        scale(axis, dot(axis, v) * (1.0 - c)),
    );
    add(pivot, turned)
}

/// Where the camera is and looks: round `target`, `distance` away.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Orbit {
    pub(super) yaw: f32,
    pub(super) pitch: f32,
    pub(super) distance: f32,
    pub(super) target: V3,
}

impl Default for Orbit {
    fn default() -> Self {
        Orbit { yaw: 0.6, pitch: 0.35, distance: 8.0, target: [0.0; 3] }
    }
}

impl Orbit {
    /// The whole box `min`..`max` in view, from the usual three-quarter angle.
    pub(super) fn framing(min: V3, max: V3, keep: Orbit) -> Orbit {
        let radius = (dot(sub(max, min), sub(max, min)).sqrt() / 2.0).max(0.05);
        Orbit {
            target: scale(add(min, max), 0.5),
            distance: radius / (FOV / 2.0).tan() * 1.15,
            ..keep
        }
    }

    /// Eye, right, up and forward.
    pub(super) fn basis(&self) -> (V3, V3, V3, V3) {
        let (sp, cp) = self.pitch.sin_cos();
        let (sy, cy) = self.yaw.sin_cos();
        let back = [cp * sy, sp, cp * cy];
        let eye = add(self.target, scale(back, self.distance));
        let forward = scale(back, -1.0);
        let right = normalize(cross(forward, [0.0, 1.0, 0.0]));
        let up = cross(right, forward);
        (eye, right, up, forward)
    }

    fn focal(height: f32) -> f32 {
        height / 2.0 / (FOV / 2.0).tan()
    }

    /// `p` on a `w`×`h` screen, with its depth; `None` behind the camera.
    pub(super) fn project(&self, p: V3, w: f32, h: f32) -> Option<V3> {
        let (eye, right, up, forward) = self.basis();
        project_with(eye, right, up, forward, Orbit::focal(h), p, w, h)
    }

    /// A drag of `dx`,`dy` screen pixels as a world move at `depth`.
    pub(super) fn screen_delta(&self, dx: f32, dy: f32, depth: f32, h: f32) -> V3 {
        let (_, right, up, _) = self.basis();
        let k = depth / Orbit::focal(h);
        add(scale(right, dx * k), scale(up, -dy * k))
    }

    pub(super) fn turn(&mut self, dx: f32, dy: f32) {
        self.yaw -= dx * 0.008;
        self.pitch = (self.pitch + dy * 0.008).clamp(-1.55, 1.55);
    }

    pub(super) fn pan(&mut self, dx: f32, dy: f32, h: f32) {
        let delta = self.screen_delta(dx, dy, self.distance, h);
        self.target = sub(self.target, delta);
    }

    pub(super) fn zoom(&mut self, factor: f32) {
        self.distance = (self.distance * factor).clamp(0.01, 1e5);
    }
}

#[allow(clippy::too_many_arguments)]
fn project_with(eye: V3, right: V3, up: V3, forward: V3, focal: f32, p: V3, w: f32, h: f32) -> Option<V3> {
    let v = sub(p, eye);
    let z = dot(v, forward);
    (z > NEAR).then(|| [w / 2.0 + dot(v, right) * focal / z, h / 2.0 - dot(v, up) * focal / z, z])
}

/// The picture and its depth per pixel (infinite where nothing is).
pub(super) struct Frame {
    pub(super) width: u32,
    pub(super) height: u32,
    pub(super) rgba: Vec<u8>,
    pub(super) depth: Vec<f32>,
    /// Each position's screen point and depth.
    pub(super) projected: Vec<Option<V3>>,
}

impl Frame {
    /// Whether a point at `p` (screen and depth) is in front of the surface.
    pub(super) fn visible(&self, p: V3) -> bool {
        let (x, y) = (p[0].floor(), p[1].floor());
        if x < 0.0 || y < 0.0 || x >= self.width as f32 || y >= self.height as f32 {
            return false;
        }
        let i = y as usize * self.width as usize + x as usize;
        // Several pixels round it: a vertex sits on its own triangles' edge.
        let mut nearest = self.depth[i];
        for (ox, oy) in [(-1i32, 0i32), (1, 0), (0, -1), (0, 1)] {
            let (nx, ny) = (x as i32 + ox, y as i32 + oy);
            if nx >= 0 && ny >= 0 && (nx as u32) < self.width && (ny as u32) < self.height {
                nearest = nearest.max(self.depth[ny as usize * self.width as usize + nx as usize]);
            }
        }
        p[2] <= nearest * 1.002 + 1e-4
    }
}

const BACKGROUND_TOP: [f32; 3] = [58.0, 60.0, 66.0];
const BACKGROUND_BOTTOM: [f32; 3] = [30.0, 31.0, 34.0];
const CLAY: [f32; 3] = [182.0, 184.0, 190.0];

/// Draws `triangles` over `positions` (and `uvs` into `texture`, when
/// given) from `orbit`, with a grid on the plane `floor` high.
#[allow(clippy::too_many_arguments)]
pub(super) fn render(
    orbit: &Orbit,
    width: u32,
    height: u32,
    positions: &[V3],
    uvs: &[[f32; 2]],
    triangles: &[[u32; 3]],
    texture: Option<&RgbaImage>,
    floor: f32,
) -> Frame {
    let (w, h) = (width as f32, height as f32);
    let (eye, right, up, forward) = orbit.basis();
    let focal = Orbit::focal(h);
    let mut rgba = Vec::with_capacity((width * height * 4) as usize);
    for y in 0..height {
        let t = y as f32 / h.max(1.0);
        let c: Vec<u8> = (0..3)
            .map(|k| (BACKGROUND_TOP[k] + (BACKGROUND_BOTTOM[k] - BACKGROUND_TOP[k]) * t) as u8)
            .collect();
        for _ in 0..width {
            rgba.extend_from_slice(&[c[0], c[1], c[2], 255]);
        }
    }
    let mut depth = vec![f32::INFINITY; (width * height) as usize];
    let projected: Vec<Option<V3>> = positions
        .iter()
        .map(|&p| project_with(eye, right, up, forward, focal, p, w, h))
        .collect();
    let light = normalize(add(scale(forward, -1.0), add(scale(up, 0.45), scale(right, 0.25))));
    for t in triangles {
        let [a, b, c] = t.map(|i| i as usize);
        if a >= positions.len() || b >= positions.len() || c >= positions.len() {
            continue;
        }
        // shortcut: a triangle crossing the near plane is skipped, not clipped; fine while orbiting outside the mesh.
        let (Some(pa), Some(pb), Some(pc)) = (projected[a], projected[b], projected[c]) else {
            continue;
        };
        let normal = normalize(cross(sub(positions[b], positions[a]), sub(positions[c], positions[a])));
        let shade = 0.28 + 0.72 * dot(normal, light).abs();
        let area = (pb[0] - pa[0]) * (pc[1] - pa[1]) - (pb[1] - pa[1]) * (pc[0] - pa[0]);
        if area.abs() < 1e-9 {
            continue;
        }
        let min_x = pa[0].min(pb[0]).min(pc[0]).floor().max(0.0) as u32;
        let max_x = (pa[0].max(pb[0]).max(pc[0]).ceil().min(w - 1.0)).max(0.0) as u32;
        let min_y = pa[1].min(pb[1]).min(pc[1]).floor().max(0.0) as u32;
        let max_y = (pa[1].max(pb[1]).max(pc[1]).ceil().min(h - 1.0)).max(0.0) as u32;
        if min_x > max_x || min_y > max_y {
            continue;
        }
        let (iza, izb, izc) = (1.0 / pa[2], 1.0 / pb[2], 1.0 / pc[2]);
        let uv = |i: usize| uvs.get(i).copied().unwrap_or([0.0, 0.0]);
        let (ua, ub, uc) = (uv(a), uv(b), uv(c));
        for y in min_y..=max_y {
            let py = y as f32 + 0.5;
            for x in min_x..=max_x {
                let px = x as f32 + 0.5;
                let w0 = ((pb[0] - px) * (pc[1] - py) - (pb[1] - py) * (pc[0] - px)) / area;
                let w1 = ((pc[0] - px) * (pa[1] - py) - (pc[1] - py) * (pa[0] - px)) / area;
                let w2 = 1.0 - w0 - w1;
                if w0 < 0.0 || w1 < 0.0 || w2 < 0.0 {
                    continue;
                }
                let iz = w0 * iza + w1 * izb + w2 * izc;
                let z = 1.0 / iz;
                let i = (y * width + x) as usize;
                if z >= depth[i] {
                    continue;
                }
                depth[i] = z;
                let base = match texture {
                    Some(texture) => {
                        let u = (w0 * ua[0] * iza + w1 * ub[0] * izb + w2 * uc[0] * izc) / iz;
                        let v = (w0 * ua[1] * iza + w1 * ub[1] * izb + w2 * uc[1] * izc) / iz;
                        let (tw, th) = texture.dimensions();
                        let tx = ((u.rem_euclid(1.0) * tw as f32) as u32).min(tw - 1);
                        let ty = ((v.rem_euclid(1.0) * th as f32) as u32).min(th - 1);
                        let p = texture.get_pixel(tx, ty).0;
                        let alpha = p[3] as f32 / 255.0;
                        [0, 1, 2].map(|k| p[k] as f32 * alpha + CLAY[k] * (1.0 - alpha))
                    }
                    None => CLAY,
                };
                let o = i * 4;
                for k in 0..3 {
                    rgba[o + k] = (base[k] * shade).min(255.0) as u8;
                }
            }
        }
    }
    let mut frame = Frame { width, height, rgba, depth, projected };
    grid(&mut frame, eye, right, up, forward, focal, orbit, floor);
    frame
}

/// Grid lines on the floor, a step that suits the distance, faded with it,
/// hidden behind the mesh.
#[allow(clippy::too_many_arguments)]
fn grid(frame: &mut Frame, eye: V3, right: V3, up: V3, forward: V3, focal: f32, orbit: &Orbit, floor: f32) {
    let step = 10f32.powf((orbit.distance / 6.0).log10().floor()).max(0.01);
    let lines = 20;
    let (cx, cz) = ((orbit.target[0] / step).round() * step, (orbit.target[2] / step).round() * step);
    let (w, h) = (frame.width as f32, frame.height as f32);
    for i in -lines..=lines {
        let o = i as f32 * step;
        let reach = lines as f32 * step;
        let axis = i == 0 && cx.abs() < step && cz.abs() < step;
        for (a, b) in [
            ([cx + o, floor, cz - reach], [cx + o, floor, cz + reach]),
            ([cx - reach, floor, cz + o], [cx + reach, floor, cz + o]),
        ] {
            let color = if axis { [120, 120, 130] } else { [78, 80, 86] };
            line(frame, eye, right, up, forward, focal, w, h, a, b, color);
        }
    }
}

/// A depth-tested 3D line, cut where it passes behind the camera.
#[allow(clippy::too_many_arguments)]
fn line(frame: &mut Frame, eye: V3, right: V3, up: V3, forward: V3, focal: f32, w: f32, h: f32, a: V3, b: V3, color: [u8; 3]) {
    let za = dot(sub(a, eye), forward);
    let zb = dot(sub(b, eye), forward);
    if za <= NEAR && zb <= NEAR {
        return;
    }
    let cut = |from: V3, to: V3, zf: f32, zt: f32| -> V3 {
        if zf > NEAR {
            from
        } else {
            let t = (NEAR * 2.0 - zf) / (zt - zf);
            add(from, scale(sub(to, from), t))
        }
    };
    let (a, b) = (cut(a, b, za, zb), cut(b, a, zb, za));
    let (Some(pa), Some(pb)) = (
        project_with(eye, right, up, forward, focal, a, w, h),
        project_with(eye, right, up, forward, focal, b, w, h),
    ) else {
        return;
    };
    let steps = ((pb[0] - pa[0]).abs().max((pb[1] - pa[1]).abs()).ceil() as usize).min(8000);
    for s in 0..=steps {
        let t = s as f32 / steps.max(1) as f32;
        let (x, y) = (pa[0] + (pb[0] - pa[0]) * t, pa[1] + (pb[1] - pa[1]) * t);
        if x < 0.0 || y < 0.0 || x >= w || y >= h {
            continue;
        }
        let z = 1.0 / (1.0 / pa[2] + (1.0 / pb[2] - 1.0 / pa[2]) * t);
        let i = y as usize * frame.width as usize + x as usize;
        if z < frame.depth[i] {
            let o = i * 4;
            frame.rgba[o..o + 3].copy_from_slice(&color);
        }
    }
}

/// Vertices at the same place, as one: each vertex's group, and each
/// group's vertices. A mesh splits a corner where its UVs or normals do;
/// whoever moves the corner means all of it.
pub(super) fn weld(positions: &[V3]) -> (Vec<u32>, Vec<Vec<u32>>) {
    let mut at: HashMap<[i64; 3], u32> = HashMap::new();
    let mut group_of = Vec::with_capacity(positions.len());
    let mut members: Vec<Vec<u32>> = Vec::new();
    for (i, p) in positions.iter().enumerate() {
        let key = p.map(|c| (c * 1e4).round() as i64);
        let g = *at.entry(key).or_insert_with(|| {
            members.push(Vec::new());
            (members.len() - 1) as u32
        });
        members[g as usize].push(i as u32);
        group_of.push(g);
    }
    (group_of, members)
}

/// Each edge between groups once.
pub(super) fn edges(triangles: &[[u32; 3]], group_of: &[u32]) -> Vec<[u32; 2]> {
    let mut seen = std::collections::HashSet::new();
    for t in triangles {
        for k in 0..3 {
            let (a, b) = (group_of[t[k] as usize], group_of[t[(k + 1) % 3] as usize]);
            if a != b {
                seen.insert([a.min(b), a.max(b)]);
            }
        }
    }
    let mut edges: Vec<[u32; 2]> = seen.into_iter().collect();
    edges.sort_unstable();
    edges
}

/// Smooth normals per vertex from the faces each one is in: a split
/// (hard) corner keeps its own faces' normal.
pub(super) fn normals(positions: &[V3], triangles: &[[u32; 3]]) -> Vec<V3> {
    let mut sum = vec![[0.0f32; 3]; positions.len()];
    for t in triangles {
        let [a, b, c] = t.map(|i| i as usize);
        if a >= positions.len() || b >= positions.len() || c >= positions.len() {
            continue;
        }
        let n = cross(sub(positions[b], positions[a]), sub(positions[c], positions[a]));
        for i in [a, b, c] {
            sum[i] = add(sum[i], n);
        }
    }
    sum.into_iter().map(normalize).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_target_projects_to_the_centre_and_turning_keeps_it_there() {
        let mut orbit = Orbit { target: [1.0, 2.0, 3.0], ..Orbit::default() };
        let p = orbit.project([1.0, 2.0, 3.0], 200.0, 100.0).unwrap();
        assert!((p[0] - 100.0).abs() < 1e-3 && (p[1] - 50.0).abs() < 1e-3);
        assert!((p[2] - orbit.distance).abs() < 1e-3);
        orbit.turn(40.0, -25.0);
        let p = orbit.project([1.0, 2.0, 3.0], 200.0, 100.0).unwrap();
        assert!((p[0] - 100.0).abs() < 1e-3 && (p[1] - 50.0).abs() < 1e-3);
        // A screen drag at the target's depth moves a point by that many pixels.
        let moved = add(orbit.target, orbit.screen_delta(10.0, -4.0, orbit.distance, 100.0));
        let q = orbit.project(moved, 200.0, 100.0).unwrap();
        assert!((q[0] - 110.0).abs() < 1e-2 && (q[1] - 46.0).abs() < 1e-2, "{q:?}");
    }

    #[test]
    fn a_quad_covers_the_middle_and_hides_what_is_behind_it() {
        let positions = [[-1.0, -1.0, 0.0], [1.0, -1.0, 0.0], [1.0, 1.0, 0.0], [-1.0, 1.0, 0.0]];
        let triangles = [[0, 1, 2], [0, 2, 3]];
        let orbit = Orbit { yaw: 0.0, pitch: 0.0, distance: 4.0, target: [0.0; 3] };
        let frame = render(&orbit, 64, 64, &positions, &[], &triangles, None, -5.0);
        let middle = (32 * 64 + 32) as usize;
        assert!((frame.depth[middle] - 4.0).abs() < 1e-2);
        assert!(frame.depth[0].is_infinite());
        assert!(frame.visible([32.0, 32.0, 3.9]));
        assert!(!frame.visible([32.0, 32.0, 6.0]));
        // Lit face on: near the clay colour, not the background.
        assert!(frame.rgba[middle * 4] > 150);
    }

    #[test]
    fn welding_joins_split_corners_and_edges_skip_seams() {
        let positions = [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [1.0, 0.0, 0.0]];
        let (group_of, members) = weld(&positions);
        assert_eq!(group_of, [0, 1, 2, 1]);
        assert_eq!(members[1], [1, 3]);
        assert_eq!(edges(&[[0, 1, 2], [0, 3, 2]], &group_of), [[0, 1], [0, 2], [1, 2]]);
        let n = normals(&positions, &[[0, 1, 2]]);
        assert!((n[0][2] - 1.0).abs() < 1e-6);
        let turned = rotate([1.0, 0.0, 0.0], [0.0; 3], [0.0, 1.0, 0.0], std::f32::consts::FRAC_PI_2);
        assert!((turned[2] + 1.0).abs() < 1e-6 && turned[0].abs() < 1e-6);
    }
}

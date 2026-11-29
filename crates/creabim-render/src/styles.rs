//! ModelDesk BIM's own drawing styles, beside the ones in [`crate::look`]:
//! Illustration, Ink, Marker, Comic, Blueprint and Balsa model. Each reads
//! the same G-buffer: what the camera sees, its normal and material, the
//! sun's shadow and how closed in it is. Patterns on the paper (strokes,
//! dots, the grid) are sized by the picture's height, so a small preview
//! and a large render of a view look alike.

use crate::look::{Look, G};
use crate::scene::Scene;
use crate::sky::Sky;
use crate::util::*;
use glam::{Vec2, Vec3};

/// One sample to draw: what is seen there, and where on the paper.
pub struct Spot<'a> {
    pub scene: &'a Scene,
    pub sky: &'a Sky,
    pub g: &'a G,
    /// How much of an outline runs here, 0..1.
    pub edge: f32,
    /// Where on the picture, in pixels of one 1000 high.
    pub q: Vec2,
    /// Across and down the picture, 0..1.
    pub uv: Vec2,
}

/// Is it one of the styles drawn here?
pub fn is_ours(look: Look) -> bool {
    matches!(
        look,
        Look::Illustration
            | Look::Ink
            | Look::Marker
            | Look::Comic
            | Look::Blueprint
            | Look::Balsa
            | Look::PenWash
            | Look::Kraft
    )
}

/// How many samples an outline is thickened by.
pub fn line_weight(look: Look, samples_high: usize) -> usize {
    // an outline is two samples wide of itself: one is a pixel at the
    // usual two samples a pixel
    let k = samples_high as f32 / 2000.0;
    let w = match look {
        Look::Comic => 1.6,
        Look::Ink => 1.2,
        Look::Illustration | Look::PenWash => 1.0,
        Look::Kraft => 1.3,
        Look::Marker => 0.8,
        _ => 0.0,
    };
    (w * k).round() as usize
}

pub fn draw(look: Look, s: &Spot) -> Vec3 {
    match look {
        Look::Illustration => illustration(s),
        Look::Ink => ink(s),
        Look::Marker => marker(s),
        Look::Comic => comic(s),
        Look::Blueprint => blueprint(s),
        Look::PenWash => pen_wash(s),
        Look::Kraft => kraft(s),
        _ => balsa(s),
    }
}

/// How far a hand's line strays here, in pixels of a picture 1000 high.
pub fn wobble(look: Look, q: Vec2) -> Vec2 {
    let k = match look {
        Look::Ink | Look::PenWash => 2.6,
        Look::Kraft => 3.4,
        Look::Marker => 1.6,
        _ => return Vec2::ZERO,
    };
    Vec2::new(fbm(q / 24.0, 2, 101) - 0.5, fbm(q / 24.0, 2, 113) - 0.5) * k
}

/// The outlines made `by` samples thicker.
pub fn thicken(edge: &[f32], w: usize, h: usize, by: usize) -> Vec<f32> {
    let mut e = edge.to_vec();
    for _ in 0..by {
        let was = e;
        e = par_rows(w, h, 0f32, |y, row| {
            for (x, out) in row.iter_mut().enumerate() {
                let at = |x: usize, y: usize| was[y * w + x];
                let mut m = at(x, y);
                if x > 0 {
                    m = m.max(at(x - 1, y));
                }
                if x + 1 < w {
                    m = m.max(at(x + 1, y));
                }
                if y > 0 {
                    m = m.max(at(x, y - 1));
                }
                if y + 1 < h {
                    m = m.max(at(x, y + 1));
                }
                *out = m;
            }
        });
    }
    e
}

impl Spot<'_> {
    fn foliage(&self) -> bool {
        self.g.hit && self.scene.material(self.g.tri).foliage
    }

    /// Its material's colour, as displayed.
    fn base(&self) -> Vec3 {
        to_srgb(self.scene.material_at(self.g.tri, self.g.u, self.g.v).base)
    }

    /// How squarely the sun meets it, leaves softer, its shadow left out.
    fn facing(&self) -> f32 {
        let d = self.g.n.dot(self.sky.sun);
        if self.foliage() {
            (d * 0.6 + 0.4).max(0.0)
        } else {
            d.max(0.0)
        }
    }

    /// Sunlit or in shade, with a crisp edge between.
    fn sunlit(&self) -> f32 {
        smoothstep(0.40, 0.60, self.g.sun) * smoothstep(0.02, 0.07, self.facing())
    }

    /// Where it is on its own surface, in metres: patterns that belong to
    /// a thing stay on it as the view turns.
    fn on_surface(&self) -> Vec2 {
        let (p, n) = (self.g.p, self.g.n.abs());
        if n.z > n.x && n.z > n.y {
            Vec2::new(p.x, p.y)
        } else if n.x > n.y {
            Vec2::new(p.y, p.z)
        } else {
            Vec2::new(p.x, p.z)
        }
    }

    /// A clump of leaves: a patchy number about 0..1 for each place in it.
    fn clump(&self) -> f32 {
        let p = self.g.p;
        let at = Vec2::new(p.x + p.y * 0.73, p.z * 1.2 - p.y * 0.41);
        0.65 * fbm(at * 2.6, 2, 7) + 0.35 * noise(at * 9.0, 19)
    }

    /// Parallel strokes across the paper at `angle`, `gap` apart and
    /// `width` of it inked; 1 on a stroke.
    fn strokes(&self, angle: f32, gap: f32, width: f32, seed: u32) -> f32 {
        let (sn, cs) = angle.to_radians().sin_cos();
        let along = self.q.x * cs + self.q.y * sn;
        let across = -self.q.x * sn + self.q.y * cs;
        let wob = (noise(Vec2::new(along / 45.0, across / 11.0), seed) - 0.5) * gap * 0.28;
        let f = (((across + wob) / gap).rem_euclid(1.0) - 0.5).abs() * 2.0;
        let soft = 0.9 / gap;
        smoothstep(width + soft, width - soft, f)
    }
}

/// Colour strengthened (above 1) or greyed (below).
fn vivid(c: Vec3, k: f32) -> Vec3 {
    (Vec3::splat(luminance(c)) + (c - Vec3::splat(luminance(c))) * k).clamp(Vec3::ZERO, Vec3::ONE)
}

/// A printed picture-book plate: flat colour on every surface, one crisp
/// shadow, leaves in three flat tones, fine ink lines, a pale warm sky.
fn illustration(s: &Spot) -> Vec3 {
    let sky = Vec3::new(0.905, 0.900, 0.870);
    let line = Vec3::new(0.075, 0.090, 0.085);
    let g = s.g;
    let mut c = if !g.hit {
        sky * (1.0 - 0.03 * smoothstep(0.5, 0.0, s.uv.y))
    } else if s.foliage() {
        let base = s.base();
        let light = s.facing() * (0.35 + 0.65 * g.sun) * (0.55 + 0.45 * g.ao);
        let t = light + (s.clump() - 0.5) * 0.75;
        let dark = base.lerp(Vec3::new(0.055, 0.215, 0.200), 0.82);
        let mid = base.lerp(Vec3::new(0.330, 0.440, 0.300), 0.60);
        let pale = base.lerp(Vec3::new(0.640, 0.650, 0.400), 0.70);
        if t > 0.52 {
            pale
        } else if t > 0.30 {
            mid
        } else {
            dark
        }
    } else {
        // the inks: warm and a little muted, as on uncoated paper
        let c = vivid(s.base(), 0.92) * Vec3::new(1.02, 0.985, 0.93) * 0.98 + Vec3::splat(0.02);
        let lit = s.sunlit();
        let glancing = if s.facing() < 0.32 { 0.94 } else { 1.0 };
        let shade = c * Vec3::new(0.62, 0.69, 0.66);
        let mut c = shade.lerp(c * glancing, lit);
        // corners and recesses take one more flat tone
        c *= 1.0 - 0.13 * smoothstep(0.50, 0.40, g.ao);
        c
    };
    if g.glass > 0 {
        // panes: what is behind, paler, with a slanting band of reflection
        let band = (s.q.x * 0.5 + s.q.y).rem_euclid(330.0) < 70.0;
        let film = Vec3::new(0.80, 0.83, 0.78);
        c = c.lerp(film, if band { 0.42 } else { 0.20 });
    }
    let weight = if s.foliage() { 0.55 } else { 1.0 };
    c.lerp(line, s.edge.min(1.0) * weight)
}

/// Brush and pen in black ink on white paper: shade hatched or solid,
/// leaves scribbled, lawns left white with a tuft of grass here and there.
fn ink(s: &Spot) -> Vec3 {
    let paper = Vec3::new(0.990, 0.988, 0.980);
    let black = Vec3::new(0.045, 0.045, 0.050);
    let g = s.g;
    let mut a = 0f32;
    if g.hit {
        let albedo = luminance(s.base());
        if s.foliage() {
            let t = s.leaf_light();
            if t < 0.16 {
                // solid, with a few leaves of paper left in it
                a = 1.0 - leaves(s.q, 0.10, 8.0, 73) * 0.9;
            } else {
                a = leaves(s.q, smoothstep(0.66, 0.18, t), 8.5, 71);
            }
        } else if s.lawn() {
            a = s.strokes(3.0, 6.0, 0.62, 3) * (1.0 - s.sunlit());
            a = a.max(tufts(s.q, g.t, 91));
        } else {
            let lit = s.sunlit();
            // cast shadows and faces turned from the sun; pale surfaces
            // keep some paper in them, dark ones go solid
            let density = 0.70 - 0.38 * smoothstep(0.30, 0.85, albedo);
            let angle = if g.n.z.abs() > 0.7 { 4.0 } else { 60.0 };
            a = s.strokes(angle, 6.5, density, 3) * (1.0 - lit);
            // dark materials in the light
            if albedo < 0.30 {
                a = a.max(s.strokes(angle, 6.0, 0.46, 4));
            }
            if albedo < 0.14 {
                a = 1.0;
            }
            // a deep corner, hatched across
            if g.ao < 0.45 {
                a = a.max(s.strokes(-34.0, 6.5, 0.36, 5));
            }
        }
    }
    if g.glass > 0 && !g.hit {
        a = a.max(s.strokes(60.0, 9.0, 0.25, 8));
    }
    paper.lerp(black, a.max(s.edge).min(1.0))
}

/// Felt markers on layout paper: strokes laid side by side that darken
/// where they overlap, highlights left as paper, a thin pen line.
fn marker(s: &Spot) -> Vec3 {
    let paper = Vec3::new(0.985, 0.983, 0.975);
    let pen = Vec3::new(0.14, 0.14, 0.16);
    let g = s.g;
    // the strokes follow the surface's lean: level on the ground, upright
    // on a wall, slanted on a roof
    let angle: f32 = if !g.hit {
        -7.0
    } else if g.n.z > 0.95 {
        3.0
    } else if g.n.z > 0.2 {
        -24.0
    } else if g.n.x.abs() > g.n.y.abs() {
        84.0
    } else {
        72.0
    };
    let (sn, cs) = angle.to_radians().sin_cos();
    let along = s.q.x * cs + s.q.y * sn;
    let across = -s.q.x * sn + s.q.y * cs;
    let wide = 21.0;
    let wob = (noise(Vec2::new(along / 120.0, across / wide), 5) - 0.5) * 9.0;
    let f = ((across + wob) / wide).rem_euclid(1.0);
    let which = ((across + wob) / wide).floor();
    // strokes overlap along a narrow strip, and no two are quite as full
    let overlap = smoothstep(0.80, 0.88, f);
    let full = 0.90 + 0.10 * noise(Vec2::new(which * 3.7, along / 260.0), 11);
    let streak = noise(Vec2::new(along / 90.0, across / 1.7), 17) - 0.5;
    let lay = |c: Vec3| -> Vec3 {
        let c = paper.lerp(c, full);
        c * (1.0 - 0.13 * overlap) + Vec3::splat(streak * 0.030)
    };
    let mut c = if !g.hit {
        // a few loose strokes of sky, high up only
        let rag = fbm(Vec2::new(which * 1.3, along / 380.0), 2, 29);
        let here = smoothstep(0.02, 0.10, rag * 0.75 - s.uv.y * 0.85);
        paper.lerp(lay(Vec3::new(0.66, 0.80, 0.90)), here)
    } else {
        let base = vivid(s.base(), 1.28);
        if s.foliage() {
            let t = s.facing() * (0.35 + 0.65 * g.sun) + (s.clump() - 0.5) * 0.7;
            let tone = if t > 0.50 {
                1.14
            } else if t > 0.26 {
                0.86
            } else {
                0.56
            };
            lay((base * tone).min(Vec3::ONE))
        } else {
            let lit = s.sunlit();
            let warm = base.lerp(paper, 0.22);
            let cool = base * Vec3::new(0.60, 0.62, 0.72);
            let mut c = lay(cool.lerp(warm, lit));
            // highlight: paper showing through between strokes
            let gap = noise(Vec2::new(along / 170.0, which * 2.1), 23);
            if lit > 0.9 && gap > 0.74 && s.facing() > 0.35 {
                c = c.lerp(paper, 0.55);
            }
            c * (1.0 - 0.22 * smoothstep(0.75, 0.35, g.ao))
        }
    };
    if g.glass > 0 {
        let streaky = smoothstep(0.35, 0.75, noise(Vec2::new(which * 1.9, along / 150.0), 31));
        c = c.lerp(Vec3::new(0.50, 0.68, 0.80), 0.40 + 0.25 * streaky);
    }
    c.clamp(Vec3::ZERO, Vec3::ONE)
        .lerp(pen, s.edge.min(1.0) * 0.88)
}

/// A comic page: strong flat colour, halftone dots for shade, heavy lines.
fn comic(s: &Spot) -> Vec3 {
    let line = Vec3::new(0.04, 0.04, 0.06);
    let g = s.g;
    // dots on a 45 degree screen, their size the depth of the shade
    let dots = |depth: f32| -> f32 {
        let cell = 8.5;
        let r = Vec2::new(s.q.x + s.q.y, s.q.y - s.q.x) * std::f32::consts::FRAC_1_SQRT_2 / cell;
        let d = (r - r.floor() - Vec2::splat(0.5)).length();
        let rad = (depth.clamp(0.0, 1.0) * 0.50).sqrt() * 0.80;
        smoothstep(rad + 0.07, rad - 0.07, d)
    };
    let mut c = if !g.hit {
        let top = Vec3::new(0.36, 0.67, 0.90);
        let pale = Vec3::new(0.86, 0.94, 0.97);
        pale.lerp(top, dots(1.05 - s.uv.y * 1.75))
    } else {
        let base = vivid(s.base(), 1.5);
        // a printer's few steps of each colour
        let base = (base * 7.0).round() / 7.0;
        let shade = base * Vec3::new(0.50, 0.50, 0.64);
        if s.foliage() {
            let t = s.facing() * (0.35 + 0.65 * g.sun) + (s.clump() - 0.5) * 0.7;
            let pale = base.lerp(Vec3::new(0.80, 0.88, 0.35), 0.28);
            if t > 0.46 {
                pale
            } else if t > 0.22 {
                base.lerp(shade, dots(0.55))
            } else {
                shade
            }
        } else {
            let lit = s.sunlit();
            let turned = smoothstep(0.55, 0.15, s.facing()) * 0.30;
            let depth = (1.0 - lit) * 0.62 + lit * turned + 0.25 * smoothstep(0.7, 0.3, g.ao);
            base.lerp(shade, dots(depth))
        }
    };
    if g.glass > 0 {
        let k = (s.q.x * 0.62 + s.q.y).rem_euclid(230.0);
        let flash = (k < 42.0) || (k > 62.0 && k < 74.0);
        let pane = Vec3::new(0.46, 0.76, 0.92);
        c = c.lerp(pane, 0.55);
        if flash {
            c = c.lerp(Vec3::ONE, 0.45);
        }
    }
    c.lerp(line, s.edge.min(1.0))
}

/// A cyanotype: white lines on blue, a faint grid, shade as fine hatching.
fn blueprint(s: &Spot) -> Vec3 {
    let white = Vec3::new(0.92, 0.96, 1.0);
    let g = s.g;
    // the print's uneven blue
    let mottle = fbm(s.q / 210.0, 4, 3) - 0.5;
    let grain = noise(s.q / 1.6, 13) - 0.5;
    let blue = Vec3::new(0.070, 0.225, 0.455) * (1.0 + 0.22 * mottle + 0.05 * grain);
    let mut c = blue;
    let on = |v: f32, step: f32| ((v + step * 0.5).rem_euclid(step) - step * 0.5).abs();
    let fine = on(s.q.x, 20.0).min(on(s.q.y, 20.0));
    let bold = on(s.q.x, 100.0).min(on(s.q.y, 100.0));
    if !g.hit {
        c = c.lerp(white, 0.065 * smoothstep(0.9, 0.2, fine));
        c = c.lerp(white, 0.10 * smoothstep(1.0, 0.3, bold));
    } else {
        // lit faces lift off the blue a little; shade is hatched
        let lit = s.sunlit();
        c = c.lerp(white, 0.05 + 0.11 * lit * (0.4 + 0.6 * s.facing()));
        if s.foliage() {
            let t = s.facing() * (0.35 + 0.65 * g.sun) + (s.clump() - 0.5) * 0.8;
            c = c.lerp(white, if t > 0.45 { 0.17 } else { 0.0 });
        } else {
            let shade = s.strokes(45.0, 8.0, 0.17, 5) * (1.0 - lit);
            c = c.lerp(white, 0.32 * shade);
            if g.ao < 0.5 {
                c = c.lerp(white, 0.18 * s.strokes(-45.0, 8.0, 0.16, 6));
            }
        }
    }
    if g.glass > 0 {
        c = c.lerp(Vec3::new(0.40, 0.62, 0.85), 0.24);
    }
    c.lerp(
        white,
        s.edge.min(1.0) * if s.foliage() { 0.45 } else { 0.92 },
    )
}

/// A model cut from balsa and card on a workbench: one wood, its grain,
/// soft light, cork ground, sponge trees, acrylic panes.
fn balsa(s: &Spot) -> Vec3 {
    let g = s.g;
    let studio = Vec3::new(0.90, 0.885, 0.865);
    if !g.hit {
        let k = (g.dir.z * 1.8).clamp(0.0, 1.0);
        let c = studio.lerp(Vec3::new(0.80, 0.785, 0.77), k);
        return if g.glass > 0 {
            c.lerp(Vec3::new(0.86, 0.90, 0.92), 0.35)
        } else {
            c
        };
    }
    let m = &s.scene.material_at(g.tri, g.u, g.v);
    let at = s.on_surface();
    let albedo = if m.foliage {
        // sponge: pale olive, pitted
        Vec3::new(0.60, 0.61, 0.43) * (0.82 + 0.36 * s.clump())
    } else if g.n.z > 0.9 && m.base.y > m.base.x * 1.12 && m.base.y > m.base.z * 1.12 {
        // grass and planting beds are the cork base
        let speck = noise(at * 26.0, 5);
        let coarse = noise(at * 8.0, 9);
        Vec3::new(0.74, 0.585, 0.415) * (0.80 + 0.24 * speck + 0.16 * coarse)
    } else {
        // balsa: grain along the sheet, the odd darker year
        let wander = (fbm(at * 0.45, 2, 21) - 0.5) * 0.5;
        let across = at.y + wander;
        let grain = fbm(Vec2::new(at.x * 0.9, across * 34.0), 3, 3) - 0.5;
        let fleck = smoothstep(0.80, 0.95, noise(Vec2::new(at.x * 2.4, across * 90.0), 8));
        // darker materials are a darker wood, so the parts still read
        let tone = luminance(to_srgb(m.base)).clamp(0.15, 0.95);
        let wood = Vec3::new(0.58, 0.40, 0.255)
            .lerp(Vec3::new(0.90, 0.775, 0.595), smoothstep(0.10, 0.62, tone));
        wood * (1.0 + 0.16 * grain - 0.10 * fleck)
    };
    let nz = if m.foliage { 0.5 + 0.5 * g.n.z } else { g.n.z };
    let light = 0.62 * s.facing() * g.sun + 0.50 * (0.62 + 0.38 * nz) * g.ao.powf(1.2);
    let warm = Vec3::new(1.03, 1.0, 0.955);
    let mut c = (albedo * warm * (0.20 + light * 1.04)).clamp(Vec3::ZERO, Vec3::ONE);
    if g.glass > 0 {
        c = c.lerp(Vec3::new(0.86, 0.90, 0.92), 0.30);
    }
    // the cut edges of the sheets, burnt a little by the laser
    c.lerp(
        Vec3::new(0.30, 0.20, 0.13),
        s.edge.min(1.0) * if m.foliage { 0.10 } else { 0.42 },
    )
}

/// Dark scribbled leaves: short pen strokes lying every way, as many as
/// `density` (0..1) asks for; 1 on a stroke.
fn leaves(q: Vec2, density: f32, size: f32, seed: u32) -> f32 {
    let p = q / size;
    let c = p.floor();
    let mut ink = 0f32;
    for dy in -1..=1 {
        for dx in -1..=1 {
            let k = c + Vec2::new(dx as f32, dy as f32);
            let r = |n: u32| noise(k * 1.618 + Vec2::splat(n as f32 * 17.3 + 0.37), seed + n);
            if r(1) > density * 0.92 + 0.02 {
                continue;
            }
            let at = k + Vec2::new(0.2 + 0.6 * r(2), 0.2 + 0.6 * r(3));
            let (sn, cs) = (r(4) * 6.5).sin_cos();
            let d = p - at;
            let (along, across) = (d.x * cs + d.y * sn, -d.x * sn + d.y * cs);
            // a leaf's two bent edges
            let bend = 0.30 * (1.0 - (along / 0.52).powi(2)).max(0.0);
            if along.abs() < 0.52 {
                let off = (across.abs() - bend).abs();
                ink = ink.max(smoothstep(0.17, 0.07, off));
            }
        }
    }
    ink
}

/// Tufts of grass here and there: a few blades each.
fn tufts(q: Vec2, depth: f32, seed: u32) -> f32 {
    let size = (900.0 / depth.max(6.0)).clamp(18.0, 64.0);
    let p = q / size;
    let c = p.floor();
    let r = |n: u32| noise(c * 1.37 + Vec2::splat(n as f32 * 9.1 + 0.5), seed + n);
    if r(1) > 0.43 {
        return 0.0;
    }
    let at = Vec2::new(0.3 + 0.4 * r(2), 0.55 + 0.2 * r(3));
    let d = p - at;
    let mut ink = 0f32;
    for b in 0..5 {
        let lean = (b as f32 - 2.0) * 0.16;
        let tall = 0.26 - 0.03 * (b as f32 - 2.0).abs();
        let t = -d.y / tall;
        if (0.0..1.0).contains(&t) {
            let x = d.x - (b as f32 - 2.0) * 0.055 - lean * t * t * 0.5;
            ink = ink.max(smoothstep(0.034, 0.014, x.abs()) * (1.0 - 0.4 * t));
        }
    }
    ink
}

impl Spot<'_> {
    /// Grass, as far as it can be told: level and green.
    fn lawn(&self) -> bool {
        if !self.g.hit {
            return false;
        }
        let m = self.scene.material(self.g.tri);
        self.g.n.z > 0.85 && !m.foliage && m.base.y > m.base.x * 1.05 && m.base.y > m.base.z * 1.25
    }

    /// How light the leaves are here, about 0..1.
    fn leaf_light(&self) -> f32 {
        self.facing() * (0.35 + 0.65 * self.g.sun) * (0.5 + 0.5 * self.g.ao)
            + (self.clump() - 0.5) * 0.8
    }

    /// How far inside the sheet's ragged edge: 0 on bare paper, 1 within.
    fn inside(&self, margin: f32, rag: f32, seed: u32) -> f32 {
        let d = self
            .uv
            .x
            .min(1.0 - self.uv.x)
            .min((self.uv.y).min(1.0 - self.uv.y));
        let r = fbm(self.q / 26.0, 3, seed) * rag;
        smoothstep(0.0, 0.004, d - margin - r + rag * 0.5)
    }
}

/// Pen and wash: a fine wobbling pen line and scribbled leaves over flat
/// muted washes, on cream paper left bare round the edge.
fn pen_wash(s: &Spot) -> Vec3 {
    let paper = Vec3::new(0.990, 0.980, 0.915);
    let pen = Vec3::new(0.105, 0.095, 0.085);
    let g = s.g;
    let mottle = 1.0 + 0.05 * (fbm(s.q / 70.0, 3, 51) - 0.5);
    let mut line = s.edge;
    let mut c = if !g.hit {
        Vec3::new(0.795, 0.845, 0.865)
    } else if s.foliage() {
        let t = s.leaf_light();
        let base = s.base();
        let lit = base.lerp(Vec3::new(0.735, 0.720, 0.530), 0.72);
        let dim = base.lerp(Vec3::new(0.575, 0.560, 0.395), 0.72);
        let deep = base.lerp(Vec3::new(0.330, 0.320, 0.220), 0.72);
        line = line
            .max(leaves(s.q, smoothstep(0.62, 0.05, t), 9.0, 71))
            .min(0.92);
        if t > 0.44 {
            lit
        } else if t > 0.18 {
            dim
        } else {
            deep
        }
    } else if s.lawn() {
        let wash = s.base().lerp(Vec3::new(0.840, 0.815, 0.640), 0.80);
        line = line.max(tufts(s.q, g.t, 91) * 0.85);
        (wash * Vec3::new(0.73, 0.725, 0.70)).lerp(wash, s.sunlit())
    } else {
        let base = vivid(s.base(), 0.88);
        let wash = base.lerp(paper, 0.20) * Vec3::new(1.0, 0.985, 0.945);
        let lit = s.sunlit();
        let shade = wash * Vec3::new(0.70, 0.675, 0.645);
        // the pen darkens the shade a little, and dark things more
        let dark = 1.0 - smoothstep(0.10, 0.42, luminance(base));
        let angle = if g.n.z.abs() > 0.7 { 6.0 } else { 84.0 };
        let hatch = s.strokes(angle, 6.5, 0.20, 31);
        let deep = 0.36 * (1.0 - lit) * smoothstep(0.75, 0.35, g.ao);
        line = line.max(hatch * deep.max(0.42 * dark));
        shade.lerp(wash, lit)
    };
    if g.glass > 0 {
        c = c.lerp(Vec3::new(0.80, 0.80, 0.74), 0.14);
    }
    c *= mottle;
    c = c.lerp(pen, line.min(1.0) * 0.94);
    paper.lerp(c, s.inside(0.018, 0.016, 61))
}

/// Markers on kraft paper: two pens, vermilion and violet, with the paper
/// for the light and a little white for the highlights.
fn kraft(s: &Spot) -> Vec3 {
    let fibre = smoothstep(0.80, 0.90, noise(Vec2::new(s.q.x / 9.0, s.q.y / 2.6), 5))
        * noise(s.q / 60.0, 6);
    let grain = noise(s.q / 1.5, 7) - 0.5;
    let paper = Vec3::new(0.872, 0.798, 0.672) * (1.0 - 0.10 * fibre + 0.035 * grain);
    let violet = Vec3::new(0.445, 0.310, 0.500);
    let vermilion = Vec3::new(0.865, 0.345, 0.180);
    let khaki = Vec3::new(0.665, 0.605, 0.440);
    let pen = Vec3::new(0.085, 0.070, 0.080);
    let g = s.g;
    // broad strokes, a little uneven, ending raggedly
    let angle: f32 = if s.lawn() { 3.0 } else { 52.0 };
    let (sn, cs) = angle.to_radians().sin_cos();
    let (al, ac) = (s.q.x * cs + s.q.y * sn, -s.q.x * sn + s.q.y * cs);
    let band = (ac / 13.0 + (noise(Vec2::new(al / 90.0, ac / 13.0), 9) - 0.5) * 0.5).floor();
    let stroke = 0.90 + 0.10 * noise(Vec2::new(band * 3.1, al / 130.0), 11);
    let ragged = (noise(Vec2::new(band * 1.7, al / 34.0), 13) - 0.5) * 0.30;
    let lay = |under: Vec3, ink: Vec3, k: f32| under.lerp(ink * stroke, k.clamp(0.0, 1.0) * 0.92);
    let mut line = s.edge;
    let mut c = if !g.hit {
        paper
    } else if s.foliage() {
        let t = s.leaf_light() + ragged * 0.5;
        line *= 0.9;
        if t > 0.30 {
            lay(paper, khaki, 0.92)
        } else {
            lay(paper, violet, 0.94)
        }
    } else {
        let base = s.base();
        let l = luminance(base);
        let warm = (base.x - base.z).max(0.0) * 1.2 + (base.x - base.y).max(0.0);
        let lit = smoothstep(0.35, 0.62, s.sunlit() + ragged * 0.8);
        let local = if s.lawn() {
            line = line.max(tufts(s.q, g.t, 97));
            lay(paper, khaki, 0.62)
        } else if warm > 0.17 && l > 0.10 {
            // timber, brick, leather: the vermilion pen
            let ink = vermilion.lerp(khaki, smoothstep(0.50, 0.78, l) * 0.5);
            lay(paper, ink, 0.90)
        } else if l < 0.34 {
            lay(paper, Vec3::new(0.455, 0.400, 0.335), 0.95)
        } else if base.z > base.x + 0.03 {
            lay(paper, Vec3::new(0.665, 0.555, 0.690), 0.85)
        } else {
            let pale = paper * Vec3::new(1.02, 1.0, 0.97);
            lay(paper, pale, smoothstep(0.35, 0.8, l))
        };
        // shade: the violet pen over it, see-through
        let shade = local * Vec3::new(0.665, 0.520, 0.690) * (0.94 + 0.06 * stroke);
        let mut c = shade.lerp(local, lit);
        // gouache where the sun is strongest, sparingly
        let dab = noise(Vec2::new(band * 2.3, al / 46.0), 17);
        if lit > 0.95 && s.facing() > 0.45 && dab > 0.93 && l > 0.25 && !s.lawn() {
            c = c.lerp(Vec3::new(0.985, 0.975, 0.955), 0.85);
        }
        // a few pen strokes in the deepest shade
        let hatch = s.strokes(64.0, 8.0, 0.16, 37) * (1.0 - lit) * smoothstep(0.60, 0.35, g.ao);
        line = line.max(hatch * 0.75);
        c
    };
    if g.glass > 0 {
        c = c.lerp(Vec3::new(0.760, 0.630, 0.715), 0.34);
    }
    c = c.lerp(pen, line.min(1.0) * 0.95);
    paper.lerp(c, s.inside(0.006, 0.030, 63))
}

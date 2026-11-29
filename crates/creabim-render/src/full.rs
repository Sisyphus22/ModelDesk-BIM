//! Full shapes in renders: a catalogue object's textured triangles in
//! place of the light parts drawings use.

use creabim_geom::fullshape::Detail;
use glam::{Mat4, Vec3};
use std::sync::Arc;

/// A texture, its colours linear.
pub struct Picture {
    pub w: usize,
    pub h: usize,
    pub px: Vec<[u8; 4]>,
}

/// A full shape with its pictures ready to read.
pub struct Full {
    pub detail: Detail,
    pub pictures: Vec<Arc<Picture>>,
}

impl Full {
    pub fn new(detail: Detail) -> Full {
        let pictures = detail
            .pictures
            .iter()
            .map(|b| {
                let img = image::load_from_memory(b).map(|i| i.to_rgba8());
                Arc::new(match img {
                    Ok(i) => Picture {
                        w: i.width().max(1) as usize,
                        h: i.height().max(1) as usize,
                        px: i.pixels().map(|p| p.0).collect(),
                    },
                    Err(_) => Picture {
                        w: 1,
                        h: 1,
                        px: vec![[204, 204, 200, 255]],
                    },
                })
            })
            .collect();
        Full { detail, pictures }
    }
}

/// Where a full shape stands, and the element it is.
#[derive(Clone)]
pub struct Placed {
    pub id: creabim_core::ElementId,
    pub full: Arc<Full>,
    pub at: Mat4,
}

fn linear(c: u8) -> f32 {
    let c = c as f32 / 255.0;
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

impl Picture {
    /// Its colour at `uv`, repeating, smoothed between its pixels; and how
    /// solid it is there.
    pub fn at(&self, uv: [f32; 2]) -> (Vec3, f32) {
        let x = uv[0].rem_euclid(1.0) * self.w as f32 - 0.5;
        // a picture's first row is its top, and v runs up
        let y = (1.0 - uv[1].rem_euclid(1.0)) * self.h as f32 - 0.5;
        let (x0, y0) = (x.floor(), y.floor());
        let (fx, fy) = (x - x0, y - y0);
        let (mut c, mut a) = (Vec3::ZERO, 0.0);
        for (dx, dy, k) in [
            (0, 0, (1.0 - fx) * (1.0 - fy)),
            (1, 0, fx * (1.0 - fy)),
            (0, 1, (1.0 - fx) * fy),
            (1, 1, fx * fy),
        ] {
            let i = (x0 as i64 + dx).rem_euclid(self.w as i64) as usize;
            let j = (y0 as i64 + dy).rem_euclid(self.h as i64) as usize;
            let p = self
                .px
                .get(j * self.w + i)
                .copied()
                .unwrap_or([0, 0, 0, 255]);
            c += Vec3::new(linear(p[0]), linear(p[1]), linear(p[2])) * k;
            a += p[3] as f32 / 255.0 * k;
        }
        (c, a)
    }
}

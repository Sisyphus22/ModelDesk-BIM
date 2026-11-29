//! A plan symbol for a full shape: what is seen of it from above. Each
//! piece of it (a cushion, a table top, a leaf) that shows from above is
//! outlined where it shows, as a draughtsman would draw it.

use creabim_core::objects::SymbolItem;
use creabim_geom::fullshape::Detail;
use glam::DVec2;
use std::collections::HashMap;

/// Cells along the longer side.
const CELLS: f64 = 420.0;
/// The most corners a symbol has; the smallest outlines go first.
const MOST: usize = 900;

pub fn symbol(d: &Detail) -> Vec<SymbolItem> {
    let Some((lo, hi)) = d.bounds() else {
        return vec![];
    };
    let size = DVec2::new((hi[0] - lo[0]) as f64, (hi[1] - lo[1]) as f64);
    let cell = (size.max_element() / CELLS).max(0.002);
    let (w, h) = (
        (size.x / cell).ceil() as usize + 3,
        (size.y / cell).ceil() as usize + 3,
    );
    let at = |p: [f32; 3]| {
        [
            ((p[0] - lo[0]) as f64 / cell) + 1.0,
            ((p[1] - lo[1]) as f64 / cell) + 1.0,
            p[2] as f64,
        ]
    };
    let piece = pieces(d);
    // what is on top at each cell: how high, and which piece
    let mut top = vec![f64::MIN; w * h];
    let mut label = vec![0u32; w * h];
    for (t, tri) in d.triangles.iter().enumerate() {
        let [a, b, c] = tri.map(|i| at(d.positions[i as usize]));
        let area = (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]);
        if area.abs() < 1e-12 {
            continue;
        }
        let range = |k: usize, n: usize| {
            let lo = a[k].min(b[k]).min(c[k]).floor().max(0.0) as usize;
            let hi = a[k].max(b[k]).max(c[k]).ceil().min(n as f64 - 1.0) as usize;
            lo..=hi
        };
        for y in range(1, h) {
            for x in range(0, w) {
                let (px, py) = (x as f64 + 0.5, y as f64 + 0.5);
                let u = ((px - a[0]) * (c[1] - a[1]) - (py - a[1]) * (c[0] - a[0])) / area;
                let v = ((b[0] - a[0]) * (py - a[1]) - (b[1] - a[1]) * (px - a[0])) / area;
                if u < -1e-9 || v < -1e-9 || u + v > 1.0 + 1e-9 {
                    continue;
                }
                let z = a[2] + u * (b[2] - a[2]) + v * (c[2] - a[2]);
                if z > top[y * w + x] {
                    top[y * w + x] = z;
                    label[y * w + x] = piece[t] + 1;
                }
            }
        }
    }
    let mut loops = outlines(&label, w, h);
    // the biggest first, specks (stitches, screws) left out
    loops.retain(|l| l.1 > 14.0);
    loops.sort_by(|a, b| b.1.total_cmp(&a.1));
    let mut left = MOST;
    let mut out = vec![];
    for (pts, _) in loops {
        let pts = thin(&pts, 1.05);
        if pts.len() < 3 || pts.len() > left {
            continue;
        }
        left -= pts.len();
        out.push(SymbolItem::Loop(
            pts.into_iter()
                .map(|p| DVec2::new(lo[0] as f64, lo[1] as f64) + (p - DVec2::ONE) * cell)
                .collect(),
        ));
    }
    out
}

/// Which piece each triangle is part of: those that share a corner.
fn pieces(d: &Detail) -> Vec<u32> {
    let mut at: HashMap<[i32; 3], u32> = HashMap::new();
    let mut parent: Vec<u32> = vec![];
    fn root(parent: &mut [u32], mut i: u32) -> u32 {
        while parent[i as usize] != i {
            parent[i as usize] = parent[parent[i as usize] as usize];
            i = parent[i as usize];
        }
        i
    }
    let place: Vec<u32> = d
        .positions
        .iter()
        .map(|p| {
            let key = p.map(|c| (c * 2000.0).round() as i32);
            *at.entry(key).or_insert_with(|| {
                parent.push(parent.len() as u32);
                parent.len() as u32 - 1
            })
        })
        .collect();
    for t in &d.triangles {
        let a = root(&mut parent, place[t[0] as usize]);
        for i in &t[1..] {
            let b = root(&mut parent, place[*i as usize]);
            parent[b as usize] = a;
        }
    }
    d.triangles
        .iter()
        .map(|t| root(&mut parent, place[t[0] as usize]))
        .collect()
}

/// Round each area of one label, its edge as corners of cells, and how
/// many cells it holds.
fn outlines(label: &[u32], w: usize, h: usize) -> Vec<(Vec<DVec2>, f64)> {
    let of = |x: i64, y: i64| {
        if x < 0 || y < 0 || x >= w as i64 || y >= h as i64 {
            0
        } else {
            label[y as usize * w + x as usize]
        }
    };
    // each cell's side against another label, the cell on its left
    type Side = ((i64, i64), (i64, i64));
    let mut sides: HashMap<u32, Vec<Side>> = HashMap::new();
    for y in 0..h as i64 {
        for x in 0..w as i64 {
            let l = of(x, y);
            if l == 0 {
                continue;
            }
            let s = sides.entry(l).or_default();
            if of(x, y - 1) != l {
                s.push(((x, y), (x + 1, y)));
            }
            if of(x + 1, y) != l {
                s.push(((x + 1, y), (x + 1, y + 1)));
            }
            if of(x, y + 1) != l {
                s.push(((x + 1, y + 1), (x, y + 1)));
            }
            if of(x - 1, y) != l {
                s.push(((x, y + 1), (x, y)));
            }
        }
    }
    let mut out = vec![];
    let mut labels: Vec<_> = sides.into_iter().collect();
    labels.sort_by_key(|l| l.0);
    for (_, s) in labels {
        let mut from: HashMap<(i64, i64), Vec<(i64, i64)>> = HashMap::new();
        for (a, b) in &s {
            from.entry(*a).or_default().push(*b);
        }
        for (a, _) in &s {
            let mut at = *a;
            let mut pts = vec![];
            let mut dir = (0, 0);
            while let Some(next) = from.get_mut(&at).filter(|n| !n.is_empty()) {
                // where two areas meet corner to corner, keep to this one
                let turn = |n: &(i64, i64)| {
                    let d = (n.0 - at.0, n.1 - at.1);
                    dir.0 * d.1 - dir.1 * d.0
                };
                let k = (0..next.len()).max_by_key(|i| turn(&next[*i])).unwrap_or(0);
                let to = next.swap_remove(k);
                dir = (to.0 - at.0, to.1 - at.1);
                pts.push(DVec2::new(at.0 as f64, at.1 as f64));
                at = to;
            }
            if pts.len() >= 4 {
                let area: f64 = pts
                    .iter()
                    .zip(pts.iter().cycle().skip(1))
                    .map(|(a, b)| a.perp_dot(*b))
                    .sum::<f64>()
                    / 2.0;
                out.push((pts, area.abs()));
            }
        }
    }
    out
}

/// A closed outline with the corners that make no difference left out.
fn thin(pts: &[DVec2], by: f64) -> Vec<DVec2> {
    if pts.len() < 4 {
        return pts.to_vec();
    }
    // from its two farthest corners, each half on its own
    let first = pts[0];
    let far = (0..pts.len())
        .max_by(|a, b| {
            pts[*a]
                .distance_squared(first)
                .total_cmp(&pts[*b].distance_squared(first))
        })
        .unwrap_or(0);
    let mut back: Vec<DVec2> = pts[far..].to_vec();
    back.push(first);
    let mut out = line(&pts[..=far], by);
    out.pop();
    out.extend(line(&back, by));
    out.pop();
    out
}

fn line(p: &[DVec2], by: f64) -> Vec<DVec2> {
    let (a, b) = (p[0], p[p.len() - 1]);
    let off = |q: DVec2| {
        let d = b - a;
        let t = ((q - a).dot(d) / d.length_squared().max(1e-12)).clamp(0.0, 1.0);
        q.distance(a + d * t)
    };
    let worst = (1..p.len().saturating_sub(1)).max_by(|i, j| off(p[*i]).total_cmp(&off(p[*j])));
    match worst {
        Some(k) if off(p[k]) > by => {
            let mut out = line(&p[..=k], by);
            out.pop();
            out.extend(line(&p[k..], by));
            out
        }
        _ => vec![a, b],
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use creabim_geom::fullshape::Surface;

    fn block(d: &mut Detail, lo: [f32; 2], hi: [f32; 2], z: f32) {
        let n = d.positions.len() as u32;
        for (x, y) in [
            (lo[0], lo[1]),
            (hi[0], lo[1]),
            (hi[0], hi[1]),
            (lo[0], hi[1]),
        ] {
            d.positions.push([x, y, z]);
            d.normals.push([0.0, 0.0, 1.0]);
            d.uvs.push([0.0; 2]);
        }
        d.triangles.extend([[n, n + 1, n + 2], [n, n + 2, n + 3]]);
        d.of.extend([0, 0]);
    }

    #[test]
    fn a_table_over_a_rug_is_drawn_as_both_and_what_is_under_it_is_not() {
        let mut d = Detail {
            surfaces: vec![Surface {
                name: "x".into(),
                color: [0.5; 3],
                surface: [0.8, 0.0, 1.0],
                picture: None,
            }],
            ..Detail::default()
        };
        block(&mut d, [-1.5, -2.0], [1.5, 0.0], 0.01); // the rug
        block(&mut d, [-0.2, -1.2], [0.2, -0.8], 0.3); // a box under the table
        block(&mut d, [-0.6, -1.5], [0.6, -0.5], 0.45); // the table
        let s = symbol(&d);
        let loops: Vec<&Vec<DVec2>> = s
            .iter()
            .map(|i| match i {
                SymbolItem::Loop(p) => p,
                _ => panic!("a line"),
            })
            .collect();
        let size = |p: &[DVec2]| {
            let (a, b) = p
                .iter()
                .fold((p[0], p[0]), |(a, b), q| (a.min(*q), b.max(*q)));
            b - a
        };
        // the rug's edge, the hole the table leaves in it, and the table
        assert_eq!(loops.len(), 3, "{loops:?}");
        assert!((size(loops[0]) - DVec2::new(3.0, 2.0)).length() < 0.03);
        assert!(loops[0].len() <= 6, "{} corners", loops[0].len());
        for l in &loops[1..] {
            assert!((size(l) - DVec2::new(1.2, 1.0)).length() < 0.03, "{l:?}");
        }
    }
}

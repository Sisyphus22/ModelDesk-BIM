//! The full shape of a catalogue object, for renders: its triangles with
//! their own normals, and the pictures (textures) on them. Drawings, the
//! shaded 3D view and IFC use the object's lighter parts, made from this;
//! it is kept beside the object in the catalogue, not in projects.

use serde::{Deserialize, Serialize};

/// One look of a detail: a plain colour, or a picture in it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Surface {
    pub name: String,
    /// sRGB 0..1: a picture's average when it has one.
    pub color: [f32; 3],
    /// Roughness, metallic and opacity.
    pub surface: [f32; 3],
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub picture: Option<u32>,
}

/// An object's full shape, in its own axes, metres.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Detail {
    pub positions: Vec<[f32; 3]>,
    pub normals: Vec<[f32; 3]>,
    /// Across and up its picture, 0..1 and repeating.
    pub uvs: Vec<[f32; 2]>,
    pub triangles: Vec<[u32; 3]>,
    /// Which surface each triangle has.
    pub of: Vec<u32>,
    pub surfaces: Vec<Surface>,
    /// JPEG or PNG files.
    pub pictures: Vec<Vec<u8>>,
}

#[derive(Serialize, Deserialize)]
struct Head {
    surfaces: Vec<Surface>,
    vertices: usize,
    triangles: usize,
    /// How long the packed shape and then each picture is.
    shape: usize,
    pictures: Vec<usize>,
}

const MAGIC: &[u8; 8] = b"MDBIMD01";
/// More than any object needs: a file that says more is not one of ours.
const MOST: usize = 20_000_000;

impl Detail {
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut raw = Vec::with_capacity(self.positions.len() * 32 + self.triangles.len() * 16);
        for c in self.positions.iter().chain(&self.normals).flatten() {
            raw.extend(c.to_le_bytes());
        }
        for c in self.uvs.iter().flatten() {
            raw.extend(c.to_le_bytes());
        }
        for i in self.triangles.iter().flatten().chain(&self.of) {
            raw.extend(i.to_le_bytes());
        }
        let shape = miniz_oxide::deflate::compress_to_vec(&raw, 6);
        let head = serde_json::to_vec(&Head {
            surfaces: self.surfaces.clone(),
            vertices: self.positions.len(),
            triangles: self.triangles.len(),
            shape: shape.len(),
            pictures: self.pictures.iter().map(|p| p.len()).collect(),
        })
        .unwrap_or_default();
        let mut out = MAGIC.to_vec();
        out.extend((head.len() as u32).to_le_bytes());
        out.extend(head);
        out.extend(shape);
        for p in &self.pictures {
            out.extend(p);
        }
        out
    }

    /// None when it is not a whole detail file.
    pub fn from_bytes(b: &[u8]) -> Option<Detail> {
        let rest = b.strip_prefix(MAGIC)?;
        let n = u32::from_le_bytes(rest.get(..4)?.try_into().ok()?) as usize;
        let head: Head = serde_json::from_slice(rest.get(4..4usize.checked_add(n)?)?).ok()?;
        if head.vertices > MOST || head.triangles > MOST {
            return None;
        }
        let mut rest = rest.get(4 + n..)?;
        let size = head.vertices * 32 + head.triangles * 16;
        let raw = miniz_oxide::inflate::decompress_to_vec_with_limit(rest.get(..head.shape)?, size)
            .ok()?;
        if raw.len() != size {
            return None;
        }
        rest = rest.get(head.shape..)?;
        let mut pictures = vec![];
        for len in head.pictures {
            pictures.push(rest.get(..len)?.to_vec());
            rest = rest.get(len..)?;
        }
        let word = |i: usize| [raw[i * 4], raw[i * 4 + 1], raw[i * 4 + 2], raw[i * 4 + 3]];
        let f = |i: usize| f32::from_le_bytes(word(i));
        let u = |i: usize| u32::from_le_bytes(word(i));
        let (v, t) = (head.vertices, head.triangles);
        let d = Detail {
            positions: (0..v).map(|i| [0, 1, 2].map(|k| f(i * 3 + k))).collect(),
            normals: (0..v)
                .map(|i| [0, 1, 2].map(|k| f((v + i) * 3 + k)))
                .collect(),
            uvs: (0..v)
                .map(|i| [0, 1].map(|k| f(v * 6 + i * 2 + k)))
                .collect(),
            triangles: (0..t)
                .map(|i| [0, 1, 2].map(|k| u(v * 8 + i * 3 + k)))
                .collect(),
            of: (0..t).map(|i| u(v * 8 + t * 3 + i)).collect(),
            surfaces: head.surfaces,
            pictures,
        };
        let whole = d.triangles.iter().flatten().all(|i| (*i as usize) < v)
            && d.of.iter().all(|s| (*s as usize) < d.surfaces.len())
            && d.positions.iter().flatten().all(|c| c.is_finite())
            && d.surfaces
                .iter()
                .all(|s| s.picture.is_none_or(|p| (p as usize) < d.pictures.len()));
        whole.then_some(d)
    }

    pub fn bounds(&self) -> Option<([f32; 3], [f32; 3])> {
        let first = *self.positions.first()?;
        Some(self.positions.iter().fold((first, first), |(lo, hi), p| {
            (
                [0, 1, 2].map(|k| lo[k].min(p[k])),
                [0, 1, 2].map(|k| hi[k].max(p[k])),
            )
        }))
    }

    pub fn shift(&mut self, by: [f32; 3]) {
        for p in &mut self.positions {
            *p = [0, 1, 2].map(|k| p[k] + by[k]);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_detail_comes_back_as_it_was_and_a_broken_one_is_refused() {
        let d = Detail {
            positions: vec![[0.0; 3], [1.0, 0.0, 0.0], [0.0, 1.0, 0.5]],
            normals: vec![[0.0, 0.0, 1.0]; 3],
            uvs: vec![[0.0, 0.0], [2.5, 0.0], [0.0, 1.0]],
            triangles: vec![[0, 1, 2]],
            of: vec![0],
            surfaces: vec![Surface {
                name: "Oak".into(),
                color: [0.6, 0.4, 0.2],
                surface: [0.5, 0.0, 1.0],
                picture: Some(0),
            }],
            pictures: vec![vec![1, 2, 3, 4, 5]],
        };
        let b = d.to_bytes();
        assert_eq!(Detail::from_bytes(&b), Some(d.clone()));
        for cut in [0, 5, 11, 40, b.len() - 1] {
            assert_eq!(Detail::from_bytes(&b[..cut]), None, "cut at {cut}");
        }
        // a triangle of corners it doesn't have
        let mut bad = d;
        bad.triangles[0] = [0, 1, 9];
        assert_eq!(Detail::from_bytes(&bad.to_bytes()), None);
    }
}

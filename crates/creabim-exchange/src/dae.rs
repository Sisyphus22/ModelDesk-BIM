//! COLLADA (`.dae`) files, as SketchUp and others write them, read as full
//! shapes: every triangle with its normals and texture coordinates, and
//! the pictures (textures) beside the file. [`light_parts`] makes the much
//! lighter parts that drawings and the shaded 3D view use.

use crate::ExchangeError;
use creabim_core::objects::ObjectPart;
use creabim_core::{EditMesh, Hatch, Material};
use creabim_geom::fullshape::{Detail, Surface};
use glam::{DMat4, DVec3, DVec4, Vec3};
use roxmltree::{Document, Node};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// The most triangles kept for renders, and for drawings.
pub const FULL: usize = 420_000;
pub const LIGHT: usize = 16_000;
/// The longest side of a kept picture, pixels.
const PICTURE: u32 = 1024;
/// How deep nodes may nest: a file that points round in a circle ends here.
const DEPTH: usize = 64;

fn other(s: impl Into<String>) -> ExchangeError {
    ExchangeError::Other(s.into())
}

/// One thing in the file: the whole of it, or a piece of it.
pub struct Piece {
    pub name: String,
    pub detail: Detail,
}

struct Reader<'a> {
    by_id: HashMap<&'a str, Node<'a, 'a>>,
    geometry: HashMap<String, Option<Mesh<'a>>>,
    looks: HashMap<String, usize>,
    surfaces: Vec<Surface>,
    pictures: Vec<Vec<u8>>,
    read: HashMap<PathBuf, Option<(u32, [f32; 3], f32)>>,
    folder: PathBuf,
    middles: HashMap<roxmltree::NodeId, Option<(DVec3, f64)>>,
}

/// A geometry's triangles, by the symbol of their material.
struct Mesh<'a> {
    groups: Vec<Group<'a>>,
}

struct Group<'a> {
    symbol: &'a str,
    pos: Vec<DVec3>,
    nrm: Vec<Option<DVec3>>,
    uv: Vec<[f32; 2]>,
}

fn child<'a>(n: Node<'a, 'a>, tag: &str) -> Option<Node<'a, 'a>> {
    n.children().find(|c| c.has_tag_name(tag))
}

fn named<'a>(n: Node<'a, 'a>, tag: &str) -> Option<Node<'a, 'a>> {
    n.descendants().find(|c| c.has_tag_name(tag))
}

fn floats(n: Node) -> Vec<f64> {
    n.text()
        .unwrap_or("")
        .split_ascii_whitespace()
        .filter_map(|t| t.parse().ok())
        .collect()
}

fn refers<'a>(n: Node<'a, 'a>, attr: &str) -> Option<&'a str> {
    n.attribute(attr)?.strip_prefix('#')
}

impl<'a> Reader<'a> {
    /// A source's numbers, and how many each of its entries has.
    fn source(&self, id: &str) -> Option<(Vec<f64>, usize)> {
        let s = *self.by_id.get(id)?;
        let stride = named(s, "accessor")
            .and_then(|a| a.attribute("stride")?.parse().ok())
            .unwrap_or(3);
        Some((floats(child(s, "float_array")?), stride))
    }

    fn mesh(&self, id: &str) -> Option<Mesh<'a>> {
        let m = child(*self.by_id.get(id)?, "mesh")?;
        let mut groups = vec![];
        for t in m.children().filter(|c| {
            c.has_tag_name("triangles") || c.has_tag_name("polylist") || c.has_tag_name("polygons")
        }) {
            if let Some(g) = self.group(t) {
                groups.push(g);
            }
        }
        Some(Mesh { groups })
    }

    fn group(&self, t: Node<'a, 'a>) -> Option<Group<'a>> {
        let mut stride = 1;
        let (mut pos, mut nrm, mut uv) = (None, None, None);
        for i in t.children().filter(|c| c.has_tag_name("input")) {
            let off: usize = i.attribute("offset").and_then(|o| o.parse().ok())?;
            stride = stride.max(off + 1);
            let src = refers(i, "source")?;
            match i.attribute("semantic")? {
                "VERTEX" => {
                    for v in self
                        .by_id
                        .get(src)?
                        .children()
                        .filter(|c| c.has_tag_name("input"))
                    {
                        let s = self.source(refers(v, "source")?);
                        match v.attribute("semantic") {
                            Some("POSITION") => pos = s.map(|s| (s, off)),
                            Some("NORMAL") => nrm = s.map(|s| (s, off)),
                            Some("TEXCOORD") => uv = s.map(|s| (s, off)),
                            _ => {}
                        }
                    }
                }
                "NORMAL" => nrm = self.source(src).map(|s| (s, off)),
                // the first set is the one its picture is laid by
                "TEXCOORD" if uv.is_none() => uv = self.source(src).map(|s| (s, off)),
                _ => {}
            }
        }
        let pos = pos?;
        let mut g = Group {
            symbol: t.attribute("material").unwrap_or(""),
            pos: vec![],
            nrm: vec![],
            uv: vec![],
        };
        let counts: Vec<usize> = child(t, "vcount")
            .map(|v| floats(v).into_iter().map(|c| c as usize).collect())
            .unwrap_or_default();
        for p in t.children().filter(|c| c.has_tag_name("p")) {
            let idx: Vec<usize> = p
                .text()
                .unwrap_or("")
                .split_ascii_whitespace()
                .map(|t| t.parse().unwrap_or(usize::MAX))
                .collect();
            let corners = idx.len() / stride;
            let polys: Vec<usize> = if t.has_tag_name("triangles") {
                vec![3; corners / 3]
            } else if t.has_tag_name("polylist") {
                counts.clone()
            } else {
                vec![corners]
            };
            let mut at = 0;
            for n in polys {
                // a face of more corners as a fan
                for k in 1..n.saturating_sub(1) {
                    for c in [at, at + k, at + k + 1] {
                        let get = |s: &((Vec<f64>, usize), usize), n: usize| -> Option<Vec<f64>> {
                            let i = *idx.get(c * stride + s.1)?;
                            let from = i.checked_mul(s.0 .1)?;
                            s.0 .0.get(from..from.checked_add(n)?).map(|v| v.to_vec())
                        };
                        let v = get(&pos, 3)?;
                        g.pos.push(DVec3::new(v[0], v[1], v[2]));
                        g.nrm.push(
                            nrm.as_ref()
                                .and_then(|n| get(n, 3))
                                .map(|v| DVec3::new(v[0], v[1], v[2])),
                        );
                        g.uv.push(
                            uv.as_ref()
                                .and_then(|u| get(u, 2))
                                .map_or([0.0; 2], |v| [v[0] as f32, v[1] as f32]),
                        );
                    }
                }
                at += n;
            }
        }
        Some(g)
    }

    /// A picture file, made no bigger than renders need. Its number, its
    /// average colour and how much of it is opaque.
    fn picture(&mut self, path: PathBuf) -> Option<(u32, [f32; 3], f32)> {
        if let Some(known) = self.read.get(&path) {
            return *known;
        }
        let made = (|| {
            let bytes = std::fs::read(&path).ok()?;
            // a picture is what its bytes say, whatever its name ends in
            let img = image::load_from_memory(&bytes).ok()?;
            let img = if img.width().max(img.height()) > PICTURE {
                img.resize(PICTURE, PICTURE, image::imageops::FilterType::Triangle)
            } else {
                img
            };
            let rgba = img.to_rgba8();
            let (mut sum, mut cover) = ([0f64; 3], 0f64);
            for p in rgba.pixels() {
                let a = p[3] as f64 / 255.0;
                for k in 0..3 {
                    sum[k] += p[k] as f64 / 255.0 * a;
                }
                cover += a;
            }
            let n = (rgba.width() * rgba.height()).max(1) as f64;
            let mean = sum.map(|s| (s / cover.max(1e-6)) as f32);
            let opaque = (cover / n) as f32;
            let mut out = std::io::Cursor::new(vec![]);
            if opaque < 0.995 {
                img.write_to(&mut out, image::ImageFormat::Png).ok()?;
            } else {
                let enc = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 86);
                img.to_rgb8().write_with_encoder(enc).ok()?;
            }
            self.pictures.push(out.into_inner());
            Some((self.pictures.len() as u32 - 1, mean, opaque))
        })();
        self.read.insert(path, made);
        made
    }

    /// The look of the material called `id`.
    fn look(&mut self, id: &str) -> usize {
        if let Some(i) = self.looks.get(id) {
            return *i;
        }
        let node = self.by_id.get(id).copied();
        let name = node
            .and_then(|m| m.attribute("name"))
            .unwrap_or(id)
            .trim_matches('_')
            .replace('_', " ");
        let mut s = Surface {
            name: if name.trim().is_empty() {
                "Material".into()
            } else {
                name.trim().to_string()
            },
            color: [0.8, 0.8, 0.78],
            surface: [0.75, 0.0, 1.0],
            picture: None,
        };
        let effect = node
            .and_then(|m| named(m, "instance_effect"))
            .and_then(|e| refers(e, "url"))
            .and_then(|e| self.by_id.get(e).copied());
        if let Some(e) = effect {
            let param = |sid: &str| {
                e.descendants()
                    .find(|n| n.has_tag_name("newparam") && n.attribute("sid") == Some(sid))
            };
            let mut opaque = 1.0;
            if let Some(d) = named(e, "diffuse") {
                if let Some(c) = child(d, "color").map(floats).filter(|c| c.len() >= 3) {
                    s.color = [c[0] as f32, c[1] as f32, c[2] as f32];
                }
                // texture → sampler → surface → image → file
                let file = child(d, "texture")
                    .and_then(|t| t.attribute("texture"))
                    .and_then(|sid| {
                        let image = param(sid)
                            .and_then(|p| named(p, "source"))
                            .and_then(|n| n.text())
                            .and_then(|s| param(s.trim()))
                            .and_then(|p| named(p, "init_from"))
                            .and_then(|n| n.text())
                            .map_or(sid, str::trim);
                        let from = named(*self.by_id.get(image)?, "init_from")?.text()?;
                        Some(unescape(from.trim()))
                    });
                if let Some(path) = file.and_then(|f| beside(&self.folder, &f)) {
                    if let Some((n, mean, cover)) = self.picture(path) {
                        s.picture = Some(n);
                        s.color = mean;
                        opaque = cover;
                    }
                }
            }
            if s.picture.is_none() {
                let clear = named(e, "transparent");
                let alpha = clear
                    .and_then(|t| child(t, "color"))
                    .map(floats)
                    .and_then(|c| c.get(3).copied())
                    .unwrap_or(1.0);
                let amount = named(e, "transparency")
                    .and_then(|t| child(t, "float"))
                    .map(floats)
                    .and_then(|f| f.first().copied())
                    .unwrap_or(1.0);
                if clear.is_some() {
                    opaque = (alpha * amount) as f32;
                }
            }
            s.surface[2] = if opaque < 0.02 {
                1.0
            } else {
                opaque.clamp(0.1, 1.0)
            };
        }
        // a picture with holes in it (leaves) is not a pane of glass
        if s.picture.is_some() {
            s.surface[2] = 1.0;
        }
        let words = s.name.to_ascii_lowercase();
        let has = |w: &[&str]| w.iter().any(|w| words.contains(w));
        if has(&[
            "chrome", "steel", "metal", "alumin", "inox", "brass", "gold",
        ]) {
            s.surface[0] = 0.28;
            s.surface[1] = 1.0;
        } else if has(&[
            "glass",
            "vidro",
            "ceramic",
            "porcelain",
            "marble",
            "gloss",
            "mirror",
        ]) {
            s.surface[0] = 0.18;
        } else if has(&["wood", "veneer", "madeira", "leather", "polished"]) {
            s.surface[0] = 0.5;
        }
        self.surfaces.push(s);
        self.looks.insert(id.to_string(), self.surfaces.len() - 1);
        self.surfaces.len() - 1
    }

    fn matrix(n: Node) -> DMat4 {
        let mut m = DMat4::IDENTITY;
        for c in n.children().filter(|c| c.is_element()) {
            let v = floats(c);
            let step = match (c.tag_name().name(), v.len()) {
                ("matrix", 16) => DMat4::from_cols_slice(&v).transpose(),
                ("translate", 3) => DMat4::from_translation(DVec3::new(v[0], v[1], v[2])),
                ("scale", 3) => DMat4::from_scale(DVec3::new(v[0], v[1], v[2])),
                ("rotate", 4) => {
                    let axis = DVec3::new(v[0], v[1], v[2]).normalize_or_zero();
                    if axis == DVec3::ZERO {
                        continue;
                    }
                    DMat4::from_axis_angle(axis, v[3].to_radians())
                }
                _ => continue,
            };
            m *= step;
        }
        m
    }

    /// Everything in `n`, placed by `at`, into `out`.
    fn walk(
        &mut self,
        n: Node<'a, 'a>,
        at: DMat4,
        out: &mut Build,
        within: &mut Vec<DVec3>,
        depth: usize,
    ) {
        if depth > DEPTH {
            return;
        }
        let at = at * Self::matrix(n);
        let middle = self.middle(n, 0).map(|m| at.transform_point3(m.0 / m.1));
        within.extend(middle);
        for c in n.children().filter(|c| c.is_element()) {
            match c.tag_name().name() {
                "node" => self.walk(c, at, out, within, depth + 1),
                "instance_node" => {
                    if let Some(t) = refers(c, "url").and_then(|u| self.by_id.get(u).copied()) {
                        self.walk(t, at, out, within, depth + 1);
                    }
                }
                "instance_geometry" => self.place(c, at, out, within),
                _ => {}
            }
        }
        if middle.is_some() {
            within.pop();
        }
    }

    /// The sum of the corners in `n`, in its own axes, and how many.
    fn middle(&mut self, n: Node<'a, 'a>, depth: usize) -> Option<(DVec3, f64)> {
        if let Some(m) = self.middles.get(&n.id()) {
            return *m;
        }
        let (mut sum, mut count) = (DVec3::ZERO, 0.0);
        if depth <= DEPTH {
            for c in n.children().filter(|c| c.is_element()) {
                let name = c.tag_name().name();
                let got = match name {
                    "instance_geometry" => refers(c, "url").and_then(|id| {
                        if !self.geometry.contains_key(id) {
                            let m = self.mesh(id);
                            self.geometry.insert(id.to_string(), m);
                        }
                        let m = self.geometry.get(id)?.as_ref()?;
                        let mut t = (DVec3::ZERO, 0.0);
                        for p in m.groups.iter().flat_map(|g| &g.pos) {
                            t = (t.0 + *p, t.1 + 1.0);
                        }
                        (t.1 > 0.0).then_some(t)
                    }),
                    "node" | "instance_node" => {
                        let t = if name == "node" {
                            Some(c)
                        } else {
                            refers(c, "url").and_then(|u| self.by_id.get(u).copied())
                        };
                        t.and_then(|t| {
                            let (s, k) = self.middle(t, depth + 1)?;
                            Some((Self::matrix(t).transform_point3(s / k) * k, k))
                        })
                    }
                    _ => None,
                };
                if let Some((s, k)) = got {
                    sum += s;
                    count += k;
                }
            }
        }
        let m = (count > 0.0).then_some((sum, count));
        self.middles.insert(n.id(), m);
        m
    }

    fn place(&mut self, inst: Node<'a, 'a>, at: DMat4, out: &mut Build, within: &[DVec3]) {
        let Some(id) = refers(inst, "url") else {
            return;
        };
        if !self.geometry.contains_key(id) {
            let m = self.mesh(id);
            self.geometry.insert(id.to_string(), m);
        }
        let mut bound: HashMap<&str, &str> = HashMap::new();
        for b in inst
            .descendants()
            .filter(|d| d.has_tag_name("instance_material"))
        {
            if let (Some(s), Some(t)) = (b.attribute("symbol"), refers(b, "target")) {
                bound.insert(s, t);
            }
        }
        let Some(Some(mesh)) = self.geometry.remove(id) else {
            return;
        };
        let turn = at.inverse().transpose();
        let mirrored = at.determinant() < 0.0;
        // the middle of it, to tell its outside from its inside
        let (mut sum, mut n) = (DVec3::ZERO, 0.0);
        for p in mesh.groups.iter().flat_map(|g| &g.pos) {
            sum += *p;
            n += 1.0;
        }
        let middle = at.transform_point3(sum / f64::max(n, 1.0));
        let reach = mesh
            .groups
            .iter()
            .flat_map(|g| &g.pos)
            .map(|p| at.transform_point3(*p).distance(middle))
            .fold(0.0, f64::max);
        for g in &mesh.groups {
            let look = self.look(bound.get(g.symbol).copied().unwrap_or(g.symbol));
            let textured = self.surfaces[look].picture.is_some();
            for t in 0..g.pos.len() / 3 {
                let c = if mirrored {
                    [t * 3, t * 3 + 2, t * 3 + 1]
                } else {
                    [t * 3, t * 3 + 1, t * 3 + 2]
                };
                let p = c.map(|i| at.transform_point3(g.pos[i]));
                let face = (p[1] - p[0]).cross(p[2] - p[0]);
                if face.length_squared() < 1e-18 || !face.is_finite() {
                    continue;
                }
                let face = face.normalize();
                let n = c.map(|i| {
                    g.nrm[i]
                        .map(|n| (turn * DVec4::from((n, 0.0))).truncate().normalize_or(face))
                        .unwrap_or(face)
                });
                // a face can have a look on each side: the one to keep is
                // the one with a picture, and of two the outer one. But on
                // a flat panel the outer one, whatever is on its back.
                let mid = (p[0] + p[1] + p[2]) / 3.0;
                // the flat face's own direction, on the side its normals are
                let up = if (n[0] + n[1] + n[2]).dot(face) < 0.0 {
                    -face
                } else {
                    face
                };
                let away = (mid - middle).dot(up);
                let rank = if away.abs() > 1e-3 * reach {
                    textured as u8 * 2 + (away > 0.0) as u8
                } else {
                    let out_of = within
                        .iter()
                        .rev()
                        .map(|m| (mid - *m).dot(up))
                        .find(|d| d.abs() > 1e-2 * reach)
                        .unwrap_or(0.0);
                    (out_of > 0.0) as u8 * 2 + textured as u8
                };
                out.add(p, n, c.map(|i| g.uv[i]), look as u32, rank);
            }
        }
        self.geometry.insert(id.to_string(), Some(mesh));
    }
}

/// A `%20` and the like in a file's name, and `file://` before it.
fn unescape(s: &str) -> String {
    let s = s.strip_prefix("file://").unwrap_or(s);
    let b = s.as_bytes();
    let mut out = vec![];
    let mut i = 0;
    while i < b.len() {
        let hex = (b[i] == b'%')
            .then(|| std::str::from_utf8(b.get(i + 1..i + 3)?).ok())
            .flatten()
            .and_then(|h| u8::from_str_radix(h, 16).ok());
        match hex {
            Some(c) => {
                out.push(c);
                i += 3;
            }
            None => {
                out.push(b[i]);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// A file named in the `.dae`, only if it is in the `.dae`'s own folder or
/// below it: a file from elsewhere can't make us read the rest of the disk.
fn beside(folder: &Path, name: &str) -> Option<PathBuf> {
    let name = name.replace('\\', "/");
    let mut path = folder.to_path_buf();
    for part in name.trim_start_matches("./").split('/') {
        if part.is_empty() || part == ".." || part.contains(':') {
            return None;
        }
        path.push(part);
    }
    path.is_file().then_some(path)
}

/// A shape being put together: one triangle for each place, though
/// SketchUp writes both sides of every face.
#[derive(Default)]
struct Build {
    pos: Vec<[DVec3; 3]>,
    nrm: Vec<[DVec3; 3]>,
    uv: Vec<[[f32; 2]; 3]>,
    look: Vec<u32>,
    rank: Vec<u8>,
    seen: HashMap<[[i64; 3]; 3], usize>,
}

impl Build {
    fn add(&mut self, p: [DVec3; 3], n: [DVec3; 3], uv: [[f32; 2]; 3], look: u32, rank: u8) {
        let mut key = p.map(|p| [p.x, p.y, p.z].map(|c| (c * 2000.0).round() as i64));
        key.sort_unstable();
        let next = self.pos.len();
        match self.seen.get(&key) {
            // the other side of a face already here: the side with the
            // picture is the one meant to be seen, then the outside
            Some(&i) => {
                if rank > self.rank[i] {
                    (self.pos[i], self.nrm[i], self.uv[i]) = (p, n, uv);
                    (self.look[i], self.rank[i]) = (look, rank);
                }
            }
            None => {
                self.seen.insert(key, next);
                self.pos.push(p);
                self.nrm.push(n);
                self.uv.push(uv);
                self.look.push(look);
                self.rank.push(rank);
            }
        }
    }

    /// The shape in metres, Z up, its looks and pictures only those used.
    fn finish(self, to_metres: DMat4, surfaces: &[Surface], pictures: &[Vec<u8>]) -> Detail {
        let mut d = Detail::default();
        let mut corner: HashMap<[u32; 8], u32> = HashMap::new();
        let mut looks: HashMap<u32, u32> = HashMap::new();
        let mut pics: HashMap<u32, u32> = HashMap::new();
        for t in 0..self.pos.len() {
            let tri = [0, 1, 2].map(|k| {
                let p = to_metres.transform_point3(self.pos[t][k]).as_vec3();
                let n = to_metres
                    .transform_vector3(self.nrm[t][k])
                    .normalize_or(DVec3::Z)
                    .as_vec3();
                let uv = self.uv[t][k];
                let key = [p.x, p.y, p.z, n.x, n.y, n.z, uv[0], uv[1]].map(f32::to_bits);
                *corner.entry(key).or_insert_with(|| {
                    d.positions.push(p.to_array());
                    d.normals.push(n.to_array());
                    d.uvs.push(uv);
                    d.positions.len() as u32 - 1
                })
            });
            let look = self.look[t];
            let s = *looks.entry(look).or_insert_with(|| {
                let mut s = surfaces[look as usize].clone();
                s.picture = s.picture.map(|p| {
                    *pics.entry(p).or_insert_with(|| {
                        d.pictures.push(pictures[p as usize].clone());
                        d.pictures.len() as u32 - 1
                    })
                });
                d.surfaces.push(s);
                d.surfaces.len() as u32 - 1
            });
            d.triangles.push(tri);
            d.of.push(s);
        }
        d
    }
}

/// Read the file: the whole of it as one piece, or, when `apart`, each
/// thing in it as its own.
pub fn read_file(path: &Path, apart: bool) -> Result<Vec<Piece>, ExchangeError> {
    let text = std::fs::read_to_string(path).map_err(|e| other(e.to_string()))?;
    let doc = Document::parse(&text).map_err(|e| other(format!("not a COLLADA file: {e}")))?;
    let root = doc.root_element();
    if !root.has_tag_name("COLLADA") {
        return Err(other("not a COLLADA file"));
    }
    let asset = child(root, "asset");
    let unit: f64 = asset
        .and_then(|a| child(a, "unit"))
        .and_then(|u| u.attribute("meter")?.parse().ok())
        .filter(|u: &f64| u.is_finite() && *u > 0.0)
        .unwrap_or(1.0);
    let up = match asset
        .and_then(|a| child(a, "up_axis"))
        .and_then(|u| u.text())
    {
        Some("Z_UP") => DMat4::IDENTITY,
        Some("X_UP") => DMat4::from_rotation_y(-std::f64::consts::FRAC_PI_2),
        _ => DMat4::from_rotation_x(std::f64::consts::FRAC_PI_2),
    };
    let to_metres = up * DMat4::from_scale(DVec3::splat(unit));
    let mut r = Reader {
        by_id: doc
            .descendants()
            .filter_map(|n| Some((n.attribute("id")?, n)))
            .collect(),
        geometry: HashMap::new(),
        looks: HashMap::new(),
        surfaces: vec![],
        pictures: vec![],
        read: HashMap::new(),
        folder: path.parent().unwrap_or(Path::new(".")).to_path_buf(),
        middles: HashMap::new(),
    };
    let scene = named(root, "instance_visual_scene")
        .and_then(|s| refers(s, "url"))
        .and_then(|u| r.by_id.get(u).copied())
        .or_else(|| named(root, "visual_scene"))
        .ok_or_else(|| other("the file shows nothing"))?;
    let mut out = vec![];
    if apart {
        // down past the nodes that only hold one other
        let mut at = DMat4::IDENTITY;
        let mut node = scene;
        for _ in 0..DEPTH {
            let kids = parts_of(&r, node);
            if kids.len() != 1 {
                break;
            }
            at *= Reader::matrix(node);
            node = kids[0];
        }
        at *= Reader::matrix(node);
        for k in parts_of(&r, node) {
            let mut b = Build::default();
            r.walk(k, at, &mut b, &mut vec![], 0);
            if !b.pos.is_empty() {
                let name = label(&r, k);
                out.push((name, b));
            }
        }
    } else {
        let mut b = Build::default();
        r.walk(scene, DMat4::IDENTITY, &mut b, &mut vec![], 0);
        if !b.pos.is_empty() {
            out.push((String::new(), b));
        }
    }
    if out.is_empty() {
        return Err(other("the file has no shapes in it"));
    }
    Ok(out
        .into_iter()
        .map(|(name, b)| Piece {
            name,
            detail: b.finish(to_metres, &r.surfaces, &r.pictures),
        })
        .collect())
}

/// The nodes in `n`, and the ones it stands for, that have shapes.
fn parts_of<'a>(r: &Reader<'a>, n: Node<'a, 'a>) -> Vec<Node<'a, 'a>> {
    fn solid<'a>(r: &Reader<'a>, n: Node<'a, 'a>, depth: usize) -> bool {
        depth < DEPTH
            && n.children().any(|c| match c.tag_name().name() {
                "instance_geometry" => true,
                "node" => solid(r, c, depth + 1),
                "instance_node" => refers(c, "url")
                    .and_then(|u| r.by_id.get(u))
                    .is_some_and(|t| solid(r, *t, depth + 1)),
                _ => false,
            })
    }
    if n.children().any(|c| c.has_tag_name("instance_geometry")) {
        // it has a shape of its own: it is one thing
        return vec![];
    }
    n.children()
        .filter_map(|c| match c.tag_name().name() {
            "node" => Some(c),
            "instance_node" => refers(c, "url").and_then(|u| r.by_id.get(u).copied()),
            _ => None,
        })
        .filter(|c| solid(r, *c, 0))
        .collect()
}

/// What a node is called, or what it stands for is.
fn label<'a>(r: &Reader<'a>, n: Node<'a, 'a>) -> String {
    let stands_for = n
        .children()
        .find(|c| c.has_tag_name("instance_node"))
        .and_then(|c| refers(c, "url"))
        .and_then(|u| r.by_id.get(u))
        .and_then(|t| t.attribute("name"));
    stands_for
        .or(n.attribute("name"))
        .unwrap_or("")
        .replace('_', " ")
        .trim()
        .to_string()
}

/// `d` with about `most` triangles at the most, its looks kept apart.
pub fn lighter(d: &Detail, most: usize) -> Detail {
    if d.triangles.len() <= most {
        return d.clone();
    }
    let k = most as f64 / d.triangles.len() as f64;
    let mut out = Detail {
        surfaces: d.surfaces.clone(),
        pictures: d.pictures.clone(),
        ..Detail::default()
    };
    for s in 0..d.surfaces.len() as u32 {
        let idx: Vec<u32> = d
            .triangles
            .iter()
            .zip(&d.of)
            .filter(|(_, of)| **of == s)
            .flat_map(|(t, _)| *t)
            .collect();
        for t in reduce(&idx, &d.positions, k).chunks_exact(3) {
            let tri = [0, 1, 2].map(|c| {
                let i = t[c] as usize;
                out.positions.push(d.positions[i]);
                out.normals.push(d.normals[i]);
                out.uvs.push(d.uvs[i]);
                out.positions.len() as u32 - 1
            });
            out.triangles.push(tri);
            out.of.push(s);
        }
    }
    out
}

/// A share `k` of a shape's triangles, as near the same shape as it can be.
fn reduce(idx: &[u32], pos: &[[f32; 3]], k: f64) -> Vec<u32> {
    let want = ((idx.len() as f64 * k) as usize / 3).max(12) * 3;
    if idx.len() <= want {
        return idx.to_vec();
    }
    // only the corners used, the same place being the same corner
    let mut at: HashMap<[u32; 3], u32> = HashMap::new();
    let (mut own, mut from) = (vec![], vec![]);
    let local: Vec<u32> = idx
        .iter()
        .map(|i| {
            let p = pos[*i as usize];
            *at.entry(p.map(f32::to_bits)).or_insert_with(|| {
                own.push(p);
                from.push(*i);
                own.len() as u32 - 1
            })
        })
        .collect();
    let mut got = meshopt::simplify_decoder(
        &local,
        &own,
        want,
        0.05,
        meshopt::SimplifyOptions::None,
        None,
    );
    // loose scraps that share no edges (leaves, tassels) need the rougher way
    if got.len() > want * 2 {
        let rough = meshopt::simplify_sloppy_decoder(&local, &own, want, 0.1, None);
        if !rough.is_empty() {
            got = rough;
        }
    }
    got.into_iter().map(|i| from[i as usize]).collect()
}

/// The parts drawings use, one for each look, with the looks' materials.
pub fn light_parts(d: &Detail) -> (Vec<ObjectPart>, Vec<Option<(String, Material)>>) {
    let light = lighter(d, LIGHT);
    let (mut parts, mut materials) = (vec![], vec![]);
    for (s, look) in light.surfaces.iter().enumerate() {
        let mut at: HashMap<[i32; 3], u32> = HashMap::new();
        let mut mesh = EditMesh::default();
        for (t, _) in light
            .triangles
            .iter()
            .zip(&light.of)
            .filter(|(_, of)| **of as usize == s)
        {
            let c = t.map(|i| {
                let p = Vec3::from(light.positions[i as usize]);
                let key = [p.x, p.y, p.z].map(|c| (c * 10_000.0).round() as i32);
                *at.entry(key).or_insert_with(|| {
                    mesh.vertices.push(p.as_dvec3());
                    mesh.vertices.len() as u32 - 1
                })
            });
            if c[0] != c[1] && c[1] != c[2] && c[0] != c[2] {
                mesh.faces.push(c.to_vec());
            }
        }
        if mesh.faces.is_empty() {
            continue;
        }
        let mut m = Material::new(Hatch::Empty, look.color);
        m.roughness = look.surface[0];
        m.metallic = look.surface[1];
        m.opacity = look.surface[2];
        parts.push(ObjectPart {
            name: look.name.clone(),
            mesh,
            material: None,
        });
        materials.push(Some((look.name.clone(), m)));
    }
    (parts, materials)
}

#[cfg(test)]
mod tests {
    use super::*;

    const HEAD: &str = r##"<COLLADA xmlns="http://www.collada.org/2005/11/COLLADASchema" version="1.4.1"><asset><unit meter="0.0254" name="inch"/><up_axis>Z_UP</up_axis></asset>
<library_images><image id="I"><init_from>pics/a%20b.png</init_from></image></library_images>
<library_effects><effect id="E"><profile_COMMON><newparam sid="sf"><surface type="2D"><init_from>I</init_from></surface></newparam><newparam sid="sm"><sampler2D><source>sf</source></sampler2D></newparam><technique sid="C"><lambert><diffuse><texture texture="sm" texcoord="UV"/></diffuse></lambert></technique></profile_COMMON></effect>
<effect id="F"><profile_COMMON><technique sid="C"><lambert><diffuse><color>0.2 0.3 0.4 1</color></diffuse></lambert></technique></profile_COMMON></effect></library_effects>
<library_materials><material id="MA" name="Oak"><instance_effect url="#E"/></material><material id="MB" name="_Back_"><instance_effect url="#F"/></material></library_materials>
<library_geometries><geometry id="G"><mesh><source id="P"><float_array id="Pa" count="12">0 0 0 100 0 0 100 0 50 0 0 50</float_array><technique_common><accessor source="#Pa" count="4" stride="3"/></technique_common></source>
<source id="U"><float_array id="Ua" count="8">0 0 1 0 1 1 0 1</float_array><technique_common><accessor source="#Ua" count="4" stride="2"/></technique_common></source>
<vertices id="V"><input semantic="POSITION" source="#P"/></vertices>
<triangles count="2" material="back"><input semantic="VERTEX" source="#V" offset="0"/><p>2 1 0 3 2 0</p></triangles>
<triangles count="2" material="front"><input semantic="VERTEX" source="#V" offset="0"/><input semantic="TEXCOORD" source="#U" offset="1"/><p>0 0 1 1 2 2 0 0 2 2 3 3</p></triangles></mesh></geometry></library_geometries>
"##;
    const BIND: &str = r##"<instance_geometry url="#G"><bind_material><technique_common><instance_material symbol="front" target="#MA"/><instance_material symbol="back" target="#MB"/></technique_common></bind_material></instance_geometry>"##;

    fn file(scene: &str) -> tempdir::Dir {
        let d = tempdir::Dir::new();
        std::fs::create_dir_all(d.0.join("pics")).unwrap();
        image::RgbImage::from_pixel(2048, 4, image::Rgb([200, 100, 50]))
            .save(d.0.join("pics/a b.png"))
            .unwrap();
        std::fs::write(
            d.0.join("t.dae"),
            format!("{HEAD}<library_nodes><node id=\"C\" name=\"Chair_one\">{BIND}</node></library_nodes><library_visual_scenes><visual_scene id=\"S\">{scene}</visual_scene></library_visual_scenes><scene><instance_visual_scene url=\"#S\"/></scene></COLLADA>"),
        )
        .unwrap();
        d
    }

    mod tempdir {
        pub struct Dir(pub std::path::PathBuf);
        impl Dir {
            pub fn new() -> Dir {
                use std::sync::atomic::{AtomicU32, Ordering};
                static N: AtomicU32 = AtomicU32::new(0);
                let n = N.fetch_add(1, Ordering::Relaxed);
                let d =
                    std::env::temp_dir().join(format!("modeldesk-dae-{}-{n}", std::process::id()));
                std::fs::create_dir_all(&d).unwrap();
                Dir(d)
            }
        }
        impl Drop for Dir {
            fn drop(&mut self) {
                let _ = std::fs::remove_dir_all(&self.0);
            }
        }
    }

    #[test]
    fn a_face_with_two_sides_is_read_once_by_its_pictured_side_in_metres() {
        let d = file(&format!(
            "<node><matrix>1 0 0 10 0 1 0 0 0 0 1 0 0 0 0 1</matrix>{BIND}</node>"
        ));
        let p = read_file(&d.0.join("t.dae"), false).unwrap();
        assert_eq!(p.len(), 1);
        let x = &p[0].detail;
        assert_eq!(x.triangles.len(), 2);
        let (lo, hi) = x.bounds().unwrap();
        assert!(
            (lo[0] - 0.254).abs() < 1e-5 && (hi[0] - 2.794).abs() < 1e-5,
            "{lo:?} {hi:?}"
        );
        assert!((hi[2] - 1.27).abs() < 1e-5);
        // its one look: oak, the picture made smaller, its average its colour
        assert_eq!(x.surfaces.len(), 1);
        assert_eq!(x.surfaces[0].name, "Oak");
        assert!((x.surfaces[0].color[0] - 200.0 / 255.0).abs() < 0.01);
        let img = image::load_from_memory(&x.pictures[0]).unwrap();
        assert_eq!(img.width(), PICTURE);
        assert!(x.uvs.iter().any(|u| *u == [1.0, 1.0]));
        // and it comes back from its file
        assert_eq!(Detail::from_bytes(&x.to_bytes()).as_ref(), Some(x));
        let (parts, looks) = light_parts(x);
        assert_eq!((parts.len(), looks.len()), (1, 1));
        assert_eq!(parts[0].mesh.faces.len(), 2);
    }

    #[test]
    fn the_things_in_a_file_come_apart_and_a_loop_of_nodes_ends() {
        let d = file("<node name=\"all\"><node name=\"a\"><instance_node url=\"#C\"/></node><node name=\"b\"><translate>0 50 0</translate><instance_node url=\"#C\"/></node></node>");
        let p = read_file(&d.0.join("t.dae"), true).unwrap();
        assert_eq!(p.len(), 2);
        assert_eq!(p[0].name, "Chair one");
        let y = p[1].detail.bounds().unwrap().0[1];
        assert!((y - 1.27).abs() < 1e-5, "{y}");
        let d = file("<node id=\"L\"><instance_node url=\"#L\"/></node>");
        assert!(read_file(&d.0.join("t.dae"), false).is_err());
        assert!(read_file(&d.0.join("t.dae"), true).is_err());
    }

    #[test]
    fn a_picture_is_only_read_from_beside_the_file() {
        let d = file("");
        assert!(beside(&d.0, "pics/a b.png").is_some());
        for bad in [
            "../x.png",
            "/etc/passwd",
            "C:/x.png",
            "pics/../../x.png",
            "pics",
        ] {
            assert!(beside(&d.0, bad).is_none(), "{bad}");
        }
        assert_eq!(unescape("file://a%20b%zz%C3%A9"), "a b%zzé");
    }

    #[test]
    fn a_heavy_shape_is_made_lighter_and_keeps_its_size() {
        // a bumpy sheet of 20 000 triangles
        let n = 100usize;
        let mut d = Detail {
            surfaces: vec![Surface {
                name: "Cloth".into(),
                color: [0.5; 3],
                surface: [0.8, 0.0, 1.0],
                picture: None,
            }],
            ..Detail::default()
        };
        for y in 0..=n {
            for x in 0..=n {
                let (u, v) = (x as f32 / n as f32, y as f32 / n as f32);
                d.positions.push([u, v, (u * 9.0).sin() * 0.05]);
                d.normals.push([0.0, 0.0, 1.0]);
                d.uvs.push([u, v]);
            }
        }
        let at = |x: usize, y: usize| (y * (n + 1) + x) as u32;
        for y in 0..n {
            for x in 0..n {
                d.triangles.push([at(x, y), at(x + 1, y), at(x + 1, y + 1)]);
                d.triangles.push([at(x, y), at(x + 1, y + 1), at(x, y + 1)]);
                d.of.extend([0, 0]);
            }
        }
        let l = lighter(&d, 2000);
        assert!(
            l.triangles.len() <= 2400 && l.triangles.len() > 100,
            "{}",
            l.triangles.len()
        );
        let (lo, hi) = l.bounds().unwrap();
        assert!(
            lo[0] < 0.02 && hi[0] > 0.98 && hi[1] > 0.98,
            "{lo:?} {hi:?}"
        );
    }
}

//! Pictures of catalogue objects' full shapes, on a pale floor:
//!     cargo run --release -p creabim-render --example full_picture -- <out-dir> <WxH> <look> <file.full>...
use creabim_core::ElementId;
use creabim_geom::fullshape::Detail;
use creabim_geom::mesh::TriMesh;
use creabim_geom::scene::SceneItem;
use creabim_render::full::{Full, Placed};
use creabim_render::job::{self, Mode, Request};
use creabim_render::look::Look;
use creabim_render::scene::Scene;
use creabim_render::sky::{sun_direction, Sky};
use creabim_render::util::Camera;
use glam::{Mat4, Vec3};
use std::sync::{atomic::AtomicBool, Arc};

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let out = std::path::PathBuf::from(&args[1]);
    std::fs::create_dir_all(&out).unwrap();
    let (w, h) = args[2].split_once('x').unwrap();
    let (w, h): (usize, usize) = (w.parse().unwrap(), h.parse().unwrap());
    let all = [
        Look::Realtime { traced: true },
        Look::Illustration,
        Look::Ink,
        Look::Marker,
        Look::Comic,
        Look::Blueprint,
        Look::Balsa,
        Look::PenWash,
        Look::Kraft,
    ];
    let mode = match args[3].as_str() {
        "path" => Mode::Path { samples: 96 },
        n => Mode::Look(*all.iter().find(|l| l.name() == n).expect("a look")),
    };
    for f in &args[4..] {
        let bytes = std::fs::read(f).unwrap();
        let d = Detail::from_bytes(&bytes).expect("a full shape");
        let (lo, hi) = d.bounds().unwrap();
        let (lo, hi) = (Vec3::from(lo), Vec3::from(hi));
        let id = ElementId::new();
        let item = SceneItem {
            id,
            mesh: TriMesh::default(),
            color: [0.8; 3],
            surface: [0.8, 0.0, 1.0],
            ghost: false,
            layer: None,
            finish: None,
        };
        let scene = Scene::with_full(
            &[item],
            Some((-0.002, [0.86, 0.85, 0.83])),
            &[Placed {
                id,
                full: Arc::new(Full::new(d)),
                at: Mat4::IDENTITY,
            }],
        );
        let c = (lo + hi) * 0.5;
        let r = (hi - lo).length() * 0.5;
        let eye = c + Vec3::new(0.62, -1.0, 0.55).normalize() * r * 2.75;
        let vp = Mat4::perspective_rh(45f32.to_radians(), w as f32 / h as f32, 0.02, 500.0)
            * Mat4::look_at_rh(eye, c, Vec3::Z);
        let req = Request {
            scene: Arc::new(scene),
            camera: Camera::from_view_proj(vp, eye, c),
            sky: Sky::new(sun_direction(40.0, 172.0, 10.5, 150.0)),
            width: w,
            height: h,
            mode,
            exposure: 1.0,
        };
        let mut last = None;
        let t = std::time::Instant::now();
        job::run(&req, Arc::new(AtomicBool::new(false)), |p| {
            last = Some(p.image)
        });
        let stem = std::path::Path::new(f)
            .file_stem()
            .unwrap()
            .to_string_lossy();
        last.unwrap()
            .save_png(&out.join(format!("{stem}-{}.png", args[3])))
            .unwrap();
        println!("{stem} {:.1}s", t.elapsed().as_secs_f32());
    }
}

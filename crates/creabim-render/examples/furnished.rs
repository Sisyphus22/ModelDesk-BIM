//! The starter house furnished from a catalogue folder, drawn every way:
//!     cargo run --release -p creabim-render --example furnished -- <catalogue-dir> <out-dir>
use creabim_core::objects::{self, CatalogueObject};
use creabim_core::{Document, ElementKind, Transaction};
use creabim_geom::fullshape::Detail;
use creabim_render::full::{Full, Placed};
use creabim_render::job::{self, Mode, Request};
use creabim_render::look::Look;
use creabim_render::scene::Scene;
use creabim_render::sky::{sun_direction, Sky};
use creabim_render::util::Camera;
use glam::{DVec2, DVec3, Mat4, Vec3};
use std::sync::{atomic::AtomicBool, Arc};
use std::time::Instant;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let (dir, out) = (
        std::path::Path::new(&args[1]),
        std::path::Path::new(&args[2]),
    );
    std::fs::create_dir_all(out).unwrap();
    let mut doc = Document::from_model(creabim_core::starter::starter_house());
    let level = doc
        .model()
        .iter()
        .find(|e| e.name == "Ground Floor")
        .unwrap()
        .id;
    let before = Instant::now();
    let a = creabim_geom::section::view_drawing(
        doc.model(),
        doc.model()
            .iter()
            .find(|e| e.name == "Section A-A")
            .unwrap()
            .id,
    );
    println!(
        "Section A-A before: {:.2}s, {:?}",
        before.elapsed().as_secs_f32(),
        a.map(|d| d.to_svg(50.0).len())
    );
    // the house's own living room goes
    let old: Vec<_> = doc
        .model()
        .iter()
        .filter(|e| matches!(&e.kind, ElementKind::Object(o) if o.level == level && o.position.x > 4.0 && o.position.x < 10.5 && o.position.y > 4.6))
        .map(|e| e.id)
        .collect();
    for id in old {
        let _ = doc.commit(Transaction::new("clear").remove_cascade(doc.model(), id));
    }
    let mut placed = vec![];
    for (key, x, y, turn) in [
        ("living-room-set", 6.9, 8.6, 0.0),
        ("dining-table-8-chairs", 19.0, 9.5, 0.0),
        ("sofa-blue", 15.5, 14.5, 180.0),
        ("banana-plant", 13.2, 13.0, 0.0),
        ("lounge-chair-rose", 17.2, 12.6, 60.0),
    ] {
        let c = CatalogueObject::from_json(
            &std::fs::read_to_string(dir.join(format!("{key}.json"))).unwrap(),
        )
        .unwrap();
        let (tx, ty) = objects::add_to_model(doc.model(), &c);
        doc.commit(tx).unwrap();
        let e = objects::instance(ty, &c.name, level, DVec2::new(x, y), turn);
        let id = e.id;
        doc.commit(Transaction::new("place").insert(e)).unwrap();
        let full = Arc::new(Full::new(
            Detail::from_bytes(&std::fs::read(dir.join(format!("{key}.full"))).unwrap()).unwrap(),
        ));
        let m = doc.model();
        let e = m.get(id).unwrap();
        let ElementKind::Object(o) = &e.kind else {
            unreachable!()
        };
        let z = objects::base_z_of(m, o, objects::type_of(m, e).unwrap());
        let at = |x, y, h| o.to_model(DVec3::new(x, y, h), z);
        let o0 = at(0.0, 0.0, 0.0);
        let axis = |p: DVec3| (p - o0).as_vec3().extend(0.0);
        placed.push(Placed {
            id,
            full,
            at: Mat4::from_cols(
                axis(at(1.0, 0.0, 0.0)),
                axis(at(0.0, 1.0, 0.0)),
                axis(at(0.0, 0.0, 1.0)),
                o0.as_vec3().extend(1.0),
            ),
        });
    }
    let m = doc.model();
    std::fs::write(out.join("furnished.modeldesk.json"), m.to_json()).unwrap();
    for name in ["Section A-A", "Section B-B", "Ground Floor plan"] {
        let t = Instant::now();
        let Some(v) = m.iter().find(|e| e.name == name) else {
            continue;
        };
        if let Some(d) = creabim_geom::section::view_drawing(m, v.id) {
            let svg = d.to_svg(50.0);
            println!(
                "{name}: {:.2}s, {} KB",
                t.elapsed().as_secs_f32(),
                svg.len() / 1024
            );
            std::fs::write(out.join(format!("{}.svg", name.replace(' ', "-"))), svg).unwrap();
        }
    }
    let t = Instant::now();
    let items = creabim_geom::scene::build_scene(m);
    println!("3D scene: {:.2}s", t.elapsed().as_secs_f32());
    let t = Instant::now();
    let scene = Arc::new(Scene::with_full(
        &items,
        Some((-0.15, [0.36, 0.49, 0.25])),
        &placed,
    ));
    println!(
        "render scene: {:.2}s, {} triangles",
        t.elapsed().as_secs_f32(),
        scene.triangles()
    );
    let (w, h) = (1200usize, 720usize);
    let eye = Vec3::new(22.5, 20.5, 1.7);
    let target = Vec3::new(13.0, 9.0, 1.5);
    let vp = Mat4::perspective_rh(40f32.to_radians(), w as f32 / h as f32, 0.05, 2000.0)
        * Mat4::look_at_rh(eye, target, Vec3::Z);
    for (name, mode) in [
        ("photoreal", Mode::Path { samples: 96 }),
        ("illustration", Mode::Look(Look::Illustration)),
        ("ink", Mode::Look(Look::Ink)),
        ("pen-wash", Mode::Look(Look::PenWash)),
        ("kraft", Mode::Look(Look::Kraft)),
        ("marker", Mode::Look(Look::Marker)),
    ] {
        let t = Instant::now();
        let req = Request {
            scene: scene.clone(),
            camera: Camera::from_view_proj(vp, eye, target),
            sky: Sky::new(sun_direction(40.0, 172.0, 16.0, 0.0)),
            width: w,
            height: h,
            mode,
            exposure: 1.0,
        };
        let mut last = None;
        job::run(&req, Arc::new(AtomicBool::new(false)), |p| {
            last = Some(p.image)
        });
        last.unwrap()
            .save_png(&out.join(format!("{name}.png")))
            .unwrap();
        println!("{name}: {:.1}s", t.elapsed().as_secs_f32());
    }
}

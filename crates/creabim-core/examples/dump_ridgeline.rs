//! Writes the American starter house, and the same in metric:
//!     cargo run -p creabim-core --example dump_ridgeline -- <imperial.json> <metric.json>
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let m = creabim_core::ridgeline::ridgeline_house();
    std::fs::write(&a[1], m.to_json()).unwrap();
    std::fs::write(&a[2], creabim_core::metric::converted(m).to_json()).unwrap();
}

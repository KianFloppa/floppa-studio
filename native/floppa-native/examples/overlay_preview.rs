//! cargo run --release --example overlay_preview -- out_folder
use floppa_native::overlay::{Overlay, Pressed};
fn main() {
    let out = std::env::args().nth(1).unwrap_or_else(|| ".".into());
    for (name, layout, mouse, color) in [("yours", 0, 0, 0), ("mouse", 0, 2, 0), ("numbers_blue", 4, 3, 3), ("red", 1, 1, 1)] {
        let o = Overlay::load(layout, mouse, color).expect("layout loads");
        // W, A, left shift and the left mouse button held
        let down = o.keys_down(|k| [0x57, 0x41, 0xA0, 0x01].contains(&k));
        let p = Pressed { down, dot: (60, -40), arrow: 45, wheel: 1 };
        let pm = o.draw(&p).expect("draws");
        let px: Vec<u8> = pm.pixels().iter().flat_map(|c| { let c = c.demultiply(); [c.red(), c.green(), c.blue(), c.alpha()] }).collect();
        image::save_buffer(format!("{out}/{name}.png"), &px, pm.width(), pm.height(), image::ColorType::Rgba8).expect("saves");
    }
}

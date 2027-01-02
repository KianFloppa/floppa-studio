//! Writes the stream delay card as PNG: cargo run --release --example delay_preview -- folder
use floppa_native::{banner::Look, delay::Setup};
fn main() {
    let dir = std::env::args().nth(1).unwrap_or_else(|| ".".into());
    for look in [Look::Dark, Look::Color, Look::Light, Look::Text] { for s in [0, 15] {
        let pm = Setup { look, color: std::env::args().nth(2).map_or(0, |c| c.parse().unwrap_or(0)), ..Default::default() }.picture(s).unwrap();
        let px = pm.pixels().iter().flat_map(|p| { let c = p.demultiply(); [c.red(), c.green(), c.blue(), c.alpha()] }).collect();
        image::RgbaImage::from_raw(pm.width(), pm.height(), px).unwrap().save(format!("{dir}/{look:?}-{s}.png")).unwrap()
    } }
}

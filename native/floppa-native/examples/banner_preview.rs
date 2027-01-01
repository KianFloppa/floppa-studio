//! Writes the banner's messages in every look and frames of every transition as PNG: cargo run --example banner_preview -- folder
use floppa_native::banner::{between, card, cards, examples, Look, Shape, CHANGES};
fn save(pm: &tiny_skia::Pixmap, file: String) {
    let px = pm.pixels().iter().flat_map(|p| { let c = p.demultiply(); [c.red(), c.green(), c.blue(), c.alpha()] }).collect();
    image::RgbaImage::from_raw(pm.width(), pm.height(), px).unwrap().save(file).unwrap()
}
fn main() {
    let dir = std::env::args().nth(1).unwrap_or_else(|| ".".into());
    let e = examples();
    for (n, look) in [("dark", Look::Dark), ("color", Look::Color), ("light", Look::Light), ("text", Look::Text)] {
        for (i, m) in e.iter().enumerate() { save(&card(m, look, "AD", 640, 1.0).unwrap(), format!("{dir}/card-{n}-{i}.png")) }
    }
    for (n, shape) in [("wide", Shape::Wide), ("fit", Shape::Fit), ("compact", Shape::Compact), ("tall", Shape::Tall)] {
        for (l, look) in [("dark", Look::Dark), ("light", Look::Light), ("color", Look::Color)] {
            for (i, c) in cards(&e, look, "AD", 640, shape, 0.5, 1.0, true).iter().enumerate() { save(c, format!("{dir}/shape-{n}-{l}-{i}.png")) }
        }
    }
    let (a, b) = (card(&e[0], Look::Dark, "AD", 640, 1.0).unwrap(), card(&e[1], Look::Dark, "", 640, 1.0).unwrap());
    for (k, (_, how)) in CHANGES.iter().enumerate() {
        for f in 0..=20 { save(&between(Some(&a), Some(&b), *how, f as f32 / 20.0).unwrap(), format!("{dir}/change-{k}-{f:02}.png")) }
    }
}

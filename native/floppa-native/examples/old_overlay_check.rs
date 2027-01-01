//! Loads every layout of the old input-overlay plugin's presets folder: cargo run --release --example old_overlay_check -- presets out
use floppa_native::overlay::{Files, Overlay, Pressed};
fn walk(d: &std::path::Path, out: &mut Vec<std::path::PathBuf>) { for e in std::fs::read_dir(d).unwrap().flatten() { let p = e.path(); if p.is_dir() { walk(&p, out) } else if p.extension().is_some_and(|x| x == "json") { out.push(p) } } }
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let mut all = Vec::new();
    walk(a[1].as_ref(), &mut all);
    all.sort();
    for j in all {
        let pngs: Vec<_> = std::fs::read_dir(j.parent().unwrap()).unwrap().flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "png")).collect();
        let stem = j.file_stem().unwrap().to_string_lossy().to_string();
        let Some(png) = pngs.iter().max_by_key(|p| { let s = p.file_stem().unwrap().to_string_lossy().to_string(); s.chars().zip(stem.chars()).take_while(|(a, b)| a == b).count() }) else { println!("{stem}: no picture"); continue };
        match Overlay::from_files(&Files { picture: png.to_string_lossy().into(), layout: j.to_string_lossy().into() }) {
            Some(o) => {
                let n = o.keys_down(|_| true);
                let pm = o.draw(&Pressed { down: n.clone(), ..Default::default() }).unwrap();
                let px = pm.pixels().iter().flat_map(|p| { let c = p.demultiply(); [c.red(), c.green(), c.blue(), c.alpha()] }).collect();
                image::RgbaImage::from_raw(pm.width(), pm.height(), px).unwrap().save(format!("{}/{}.png", a[2], stem.replace(' ', "_"))).unwrap();
                println!("{stem}: {:?}, {} parts, {} react, mouse {}", o.size(), n.len(), n.iter().filter(|d| **d).count(), o.needs_mouse());
            }
            None => println!("{stem}: FAILED"),
        }
    }
}

//! Writes the music card in its shapes and looks as PNG: cargo run --release --example music_preview -- folder [cover.png]
//! With "--listen": prints what plays on this PC for 10 seconds. Prints how long one picture takes.
use floppa_native::{music::{example, Card, Setup, Look, Shape, LOOKS, SHAPES}, songs};
use std::time::{Duration, Instant};
fn save(pm: &tiny_skia::Pixmap, file: String) {
    let px = pm.pixels().iter().flat_map(|p| { let c = p.demultiply(); [c.red(), c.green(), c.blue(), c.alpha()] }).collect();
    image::RgbaImage::from_raw(pm.width(), pm.height(), px).unwrap().save(file).unwrap()
}
fn main() {
    let dir = std::env::args().nth(1).unwrap_or_else(|| ".".into());
    if dir == "--listen" {
        let (w, mut seen) = (songs::watch(), u64::MAX);
        for _ in 0..100 {
            let n = w.news.load(std::sync::atomic::Ordering::Acquire);
            if n != seen { seen = n; println!("-- {n}"); for s in w.songs() { println!("{} | {} | {} | {} | playing {} | {:.1}/{:.1} | cover {:?}", s.app, s.site, s.title, s.artist, s.playing, s.pos, s.len, s.cover.as_ref().map(|c| c.width())) } }
            std::thread::sleep(Duration::from_millis(100));
        }
        return;
    }
    let now = Instant::now();
    let mut s = example(now);
    (s.title, s.artist) = ("Midnight Signal".into(), "Paper Lanterns".into());
    s.cover = std::env::args().nth(2).and_then(|f| songs::cover(&std::fs::read(f).ok()?)).map(std::sync::Arc::new);
    for (_, shape) in SHAPES { for (_, look) in LOOKS {
        let o = Setup { shape, look, ..Default::default() };
        save(&Card::new(&s, &o).unwrap().frame(&s, now, 1.3, 1.0, 1.0, None).unwrap(), format!("{dir}/{shape:?}-{look:?}.png"));
    } }
    let o = Setup { record: true, time: true, solid: 0.4, ..Default::default() };
    save(&Card::new(&s, &o).unwrap().frame(&s, now, 1.3, 1.0, 1.0, Some(0.5)).unwrap(), format!("{dir}/extra-record.png"));
    let mut l = s.clone();
    l.title = "A very long song title that does not fit in here at all (Extended Mix)".into();
    save(&Card::new(&l, &Setup { look: Look::Cover, shape: Shape::Wide, ..Default::default() }).unwrap().frame(&l, now, 4.5, 1.0, 1.0, None).unwrap(), format!("{dir}/extra-long.png"));
    let c = Card::new(&s, &Setup::default()).unwrap();
    let t = Instant::now();
    for i in 0..500 { std::hint::black_box(c.frame(&s, now, i as f32 / 30.0, 1.0, 1.0, None)); }
    println!("one picture: {:.3} ms", t.elapsed().as_secs_f64() * 2.0);
}

//! Writes alert cards as PNG (cargo run --example alert_preview -- out_dir)
use floppa_native::alerts::{card, Alert};
fn main() {
    let dir = std::env::args().nth(1).unwrap_or_else(|| ".".into());
    let list = [
        r##"{"kind":"sub","platform":"TW","color":"#9146ff","name":"FloppaFan","title":"FloppaFan subscribed at Tier 1. They've subscribed for 3 months!","text":"love the streams, keep going"}"##,
        r##"{"kind":"raid","platform":"TW","color":"#9146ff","name":"SomeStreamer","title":"SomeStreamer is raiding with 42 viewers!","text":""}"##,
        r##"{"kind":"gift","platform":"TT","color":"#25f4ee","name":"sa_m3r1","title":"sa_m3r1 sent Rose x5","text":""}"##,
        r##"{"kind":"superchat","platform":"YT","color":"#ff0000","name":"adem","title":"5,00 € Super Chat","text":"first the finals instagram streamer worldwide?"}"##,
    ];
    for (i, j) in list.iter().enumerate() {
        let a = Alert::from_json(&serde_json::from_str(j).unwrap()).unwrap();
        let pm = card(&a, 1.0, 1.0, None, std::env::args().nth(2).and_then(|f| f.parse().ok()).unwrap_or(0)).unwrap();
        // premultiplied to straight alpha, then PNG through the image crate
        let mut px = pm.data().to_vec();
        for c in px.chunks_mut(4) {
            let a = c[3] as f32 / 255.0;
            if a > 0.0 {
                for k in 0..3 {
                    c[k] = (c[k] as f32 / a).round().min(255.0) as u8;
                }
            }
        }
        image::RgbaImage::from_raw(pm.width(), pm.height(), px).unwrap().save(format!("{dir}/alert{i}.png")).unwrap();
    }
}

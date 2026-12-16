//! Draws the native chat's example messages like the source would (cargo run --example chat_preview -- out.png)
use floppa_native::chat::{draw_row, examples, layout, Look, MARGIN};
use tiny_skia::{Pixmap, PixmapPaint, Transform};

fn main() {
    let out = std::env::args().nth(1).unwrap_or_else(|| "chat.png".into());
    let look = Look::default();
    let mut pm = Pixmap::new(look.width, look.height).unwrap();
    // a busy game-like background, to see the shadow
    for (i, px) in pm.data_mut().chunks_exact_mut(4).enumerate() {
        let (x, y) = ((i as u32 % look.width) as f32, (i as u32 / look.width) as f32);
        px.copy_from_slice(&[(90.0 + 60.0 * (x / 60.0).sin()) as u8, (120.0 + 50.0 * (y / 45.0).cos()) as u8, (150.0 + 40.0 * ((x + y) / 80.0).sin()) as u8, 255]);
    }
    let mut msgs = examples();
    msgs.push(serde_json::json!({"sys": "pixel_otter subscribed at Tier 1. They've subscribed for 3 months!", "name": "pixel_otter", "color": "#ff7f50", "tag": "TW", "tagBg": "#9146ff", "tagFg": "#ffffff",
        "parts": [{"t": "three"}, {"t": "months"}, {"t": "already,"}, {"t": "this"}, {"t": "stream"}, {"t": "keeps"}, {"t": "getting"}, {"t": "better"}]}));
    let mut y = look.height as f32 - 10.0;
    for m in msgs.iter().rev() {
        let row = layout(m, &look);
        y -= row.h;
        let r = draw_row(&row, &look, None).unwrap();
        pm.draw_pixmap((-MARGIN) as i32, (y - MARGIN).round() as i32, r.as_ref(), &PixmapPaint::default(), Transform::identity(), None);
    }
    // premultiplied to straight alpha (the background is opaque, so it is the same here)
    image::RgbaImage::from_raw(pm.width(), pm.height(), pm.data().to_vec()).unwrap().save(out).unwrap();
}

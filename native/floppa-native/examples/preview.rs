//! Draws the FINALS DATA demo pop-ups (the same examples as popups-bridge.js ?demo=1) and a lobby panel in all three
//! looks into preview.png, to compare the native drawing with the browser page. `cargo run --example preview <leagues dir>`
use floppa_native::{draw, events};
use serde_json::json;

fn main() {
    let dir = std::env::args().nth(1).unwrap_or_else(|| "../../../kianfloppa/finals-data-app/assets/leagues".into());
    for n in ["diamond-2", "gold-3", "platinum-1", "ruby"] {
        if let Ok(i) = image::open(format!("{dir}/{n}.webp")) {
            let i = i.to_rgba8();
            events::insert_icon(n, events::Icon { w: i.width(), h: i.height(), rgba: i.into_raw() });
        }
    }
    let s = 1.0;
    let still = draw::ToastAnim { shine: None, icon_scale: 1.0, icon_alpha: 1.0, count: None };
    let shine = draw::ToastAnim { shine: Some(0.45), icon_scale: 1.0, icon_alpha: 1.0, count: None };
    let t1 = json!({ "cls": "up", "kicker": "RANKED", "big": "#1,980", "side": "up 160 places", "from": 2140, "lines": ["+412 RS, now 31,240", "Promoted to Diamond 2"], "league": "diamond-2", "sound": "up" });
    let t2 = json!({ "cls": "down", "kicker": "TEAM DEATHMATCH", "big": "#1,562", "side": "down 24 places", "from": 1538, "lines": ["Other players moved you"], "league": "", "sound": "down" });
    let p = json!({ "title": "LOBBY RANKS", "players": [
        { "name": "TTVKianFloppaYT", "rank": 1980, "league": "diamond-2", "leagueName": "Diamond 2", "score": 31240, "club": "FLOPP", "me": true },
        { "name": "SomeLongPlayerNameThatGoesOnAndOn", "rank": 412, "league": "ruby", "leagueName": "Ruby", "score": 48110, "club": "" },
        { "name": "Мария_ПРО", "rank": 9120, "league": "gold-3", "leagueName": "Gold 3", "score": 21000, "best": true, "board": "World Tour" }
    ]});
    let mut pics = vec![
        draw::toast(&t1, s, 1.0, &still).unwrap(),
        draw::toast(&t2, s, 1.0, &shine).unwrap(),
        draw::toast(&t1, 1.5, 1.0, &still).unwrap(),
    ];
    for look in ["full", "compact", "minimal"] {
        pics.push(draw::panel(&p, &json!({ "look": look }), s, 1.0).unwrap());
    }
    let w = pics.iter().map(|p| p.width()).max().unwrap() * 2;
    let h: u32 = pics.iter().map(|p| p.height()).sum();
    let mut out = tiny_skia::Pixmap::new(w, h).unwrap();
    // a game-like grey-blue background, like the stream behind the pop-ups
    out.fill(tiny_skia::Color::from_rgba8(70, 110, 140, 255));
    let mut y = 0;
    for p in &pics {
        out.draw_pixmap(0, y, p.as_ref(), &tiny_skia::PixmapPaint::default(), tiny_skia::Transform::identity(), None);
        y += p.height() as i32;
    }
    // un-premultiply for the PNG (opaque here anyway)
    image::RgbaImage::from_raw(w, h, out.data().to_vec()).unwrap().save("preview.png").unwrap();
    println!("preview.png {w}x{h}");
}

//! The picture under the mouse while clips are dragged out of Clipper: the clip itself as a
//! rounded card with a play button (a small pile of the clips themselves for several, with how
//! many on top), instead of a file icon. The page flies the cards to the mouse first and then
//! hands over to this picture, so both have the same sizes (`CARD`, `STEP`, `hot`).
//! Drawn here for both systems, as premultiplied BGRA (cairo's ARGB32 and a Windows DIB).

use std::path::Path;

pub struct Pic {
    pub w: i32,
    pub h: i32,
    pub px: Vec<u8>,
    /// Where the mouse holds the picture.
    pub hot: (i32, i32),
}

/// Card size, room for the shadow, and how far a card peeks out behind the one before it.
const CARD: (f64, f64) = (224.0, 126.0);
const PAD: f64 = 12.0;
const STEP: f64 = 7.0;
const RADIUS: f64 = 12.0;
/// The count's circle, and how far its middle sits inside the card's corner.
const BADGE: f64 = 24.0;
const BADGE_IN: f64 = 3.0;

struct Canvas { w: i32, px: Vec<[f64; 4]> }

impl Canvas {
    /// Paints `rgb` over what is there, `cover` (0-1) of it.
    fn over(&mut self, x: i32, y: i32, rgb: [f64; 3], cover: f64) {
        let p = &mut self.px[(y * self.w + x) as usize];
        for (c, new) in p.iter_mut().zip([rgb[0], rgb[1], rgb[2], 1.0]) {
            *c = new * cover + *c * (1.0 - cover);
        }
    }
}

/// Distance from a point to the edge of a rounded box (negative inside), box centre at 0,0.
fn rounded(x: f64, y: f64, half: (f64, f64), r: f64) -> f64 {
    let (dx, dy) = (x.abs() - half.0 + r, y.abs() - half.1 + r);
    dx.max(dy).min(0.0) + dx.max(0.0).hypot(dy.max(0.0)) - r
}

/// The middle of a still, filling a card of `cw`×`ch` (a dark card without one).
fn card_picture(still: Option<&Path>, cw: f64, ch: f64) -> image::RgbImage {
    let img = still
        .and_then(|f| image::ImageReader::open(f).ok()?.with_guessed_format().ok()?.decode().ok())
        .map(|i| i.into_rgb8())
        .unwrap_or_else(|| image::RgbImage::from_pixel(16, 9, image::Rgb([44, 46, 54])));
    let (iw, ih) = (img.width() as f64, img.height() as f64);
    let k = (iw / cw).min(ih / ch);
    let (vw, vh) = ((cw * k).max(1.0) as u32, (ch * k).max(1.0) as u32);
    let part = image::imageops::crop_imm(&img, (img.width().saturating_sub(vw)) / 2, (img.height().saturating_sub(vh)) / 2, vw, vh);
    image::imageops::thumbnail(&*part, cw as u32, ch as u32)
}

/// `stills`: the stills of the first clips, front card first (a clip's still or a screenshot; `None` = a dark card, e.g. before ffmpeg is there);
/// `count`: how many files are dragged; `video`: show the play button; `scale`: the screen's scaling; `edge`: the line around the card,
/// the app's accent colour; `badge`: the page's picture of how many, for several (square, any size), on the front card's corner.
pub fn draw(stills: &[Option<&Path>], count: usize, video: bool, scale: f64, edge: [u8; 3], badge: Option<&image::RgbaImage>) -> Pic {
    let scale = scale.clamp(1.0, 3.0);
    let edge = edge.map(|v| v as f64 / 255.0);
    let (cw, ch) = ((CARD.0 * scale).round(), (CARD.1 * scale).round());
    let behind = count.saturating_sub(1).min(2);
    let pics: Vec<image::RgbImage> = (0..=behind).map(|i| card_picture(stills.get(i).copied().flatten(), cw, ch)).collect();
    let (pad, step) = (PAD * scale, (STEP * scale).round());
    let more = step * behind as f64;
    let (w, h) = ((cw + 2.0 * pad + more).ceil() as i32, (ch + 2.0 * pad + more).ceil() as i32);
    let mut c = Canvas { w, px: vec![[0.0; 4]; (w * h) as usize] };
    let (half, r, line) = ((cw / 2.0, ch / 2.0), RADIUS * scale, 2.0 * scale);
    let inside = |d: f64| (0.5 - d).clamp(0.0, 1.0);
    // From the back to the front card; the front one sits at the bottom right.
    for i in (0..=behind).rev() {
        let (left, top) = (pad.round() + more - step * i as f64, pad.round() + more - step * i as f64);
        let (cx, cy) = (left + half.0, top + half.1);
        for y in 0..h {
            for x in 0..w {
                let (dx, dy) = (x as f64 + 0.5 - cx, y as f64 + 0.5 - cy);
                let shadow = rounded(dx, dy - 3.0 * scale, half, r);
                let d = rounded(dx, dy, half, r);
                c.over(x, y, [0.0; 3], 0.34 * (1.0 - shadow.max(0.0) / (pad * 0.72)).clamp(0.0, 1.0).powi(2));
                if d >= 0.5 { continue; }
                // The edge first, the picture on top of it: nothing shines through the corners.
                c.over(x, y, edge, inside(d));
                let fill = inside(d + line);
                if fill <= 0.0 { continue; }
                let at = |v: f64, max: f64| v.clamp(0.0, max - 1.0) as u32;
                let p = pics[i].get_pixel(at(x as f64 - left, cw), at(y as f64 - top, ch)).0;
                // The cards behind are a little darker, as on the page.
                let dim = if i > 0 { 0.72 } else { 1.0 };
                c.over(x, y, p.map(|v| v as f64 / 255.0 * dim), fill);
                if video && i == 0 {
                    c.over(x, y, [0.05; 3], 0.62 * inside(dx.hypot(dy) - 21.0 * scale));
                    // A triangle pointing right, a bit right of the middle, softly rounded.
                    let (tx, ty) = (dx / scale + 5.0, dy.abs() / scale);
                    let tri = (-tx).max((tx - 15.0) * 0.5 + ty * 0.866) - 1.2;
                    c.over(x, y, [1.0; 3], inside(tri * scale));
                }
            }
        }
    }
    // How many, on the front card's top right corner.
    if let Some(b) = badge.filter(|_| count > 1) {
        let size = (BADGE * scale).round() as u32;
        let b = image::imageops::resize(b, size, size, image::imageops::FilterType::Triangle);
        let (bx, by) = ((pad + more + cw - size as f64 / 2.0 - BADGE_IN * scale).round() as i32, (pad + more - size as f64 / 2.0 + BADGE_IN * scale).round() as i32);
        for (x, y, p) in b.enumerate_pixels() {
            let (x, y) = (bx + x as i32, by + y as i32);
            if x >= 0 && y >= 0 && x < w && y < h && p.0[3] > 0 {
                c.over(x, y, [p.0[0], p.0[1], p.0[2]].map(|v| v as f64 / 255.0), p.0[3] as f64 / 255.0);
            }
        }
    }
    // A little see-through, so the place to drop it stays visible.
    let px = c.px.iter().flat_map(|p| [p[2], p[1], p[0], p[3]]).map(|v| (v * 0.92 * 255.0).round().clamp(0.0, 255.0) as u8).collect();
    Pic { w, h, px, hot: ((pad + more + half.0) as i32, (pad + more + ch * 0.82) as i32) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_card_with_see_through_corners() {
        let dir = std::env::temp_dir().join(format!("clipper-dragpic-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let f = dir.join("still.png");
        image::RgbImage::from_fn(640, 360, |x, _| image::Rgb([(x / 3) as u8, 120, 40])).save(&f).unwrap();
        for (n, scale) in [(1, 1.0), (3, 1.5)] {
            let badge = image::RgbaImage::from_pixel(8, 8, image::Rgba([255, 0, 0, 255]));
            let p = draw(&[Some(&f), Some(&f)], n, true, scale, [0x60, 0xcd, 0xff], Some(&badge));
            assert_eq!(p.px.len(), (p.w * p.h * 4) as usize);
            assert!(p.hot.0 < p.w && p.hot.1 < p.h);
            assert_eq!(p.px[3], 0, "the corner is empty");
            // The front card's left edge, halfway up: the accent colour (BGRA, a little see-through).
            let (x, y) = (p.w as f64 - (PAD + CARD.0) * scale + scale, p.h as f64 - (PAD + CARD.1 / 2.0) * scale);
            let at = ((y as i32 * p.w + x as i32) * 4) as usize;
            assert!(p.px[at..at + 3].iter().zip([0xff, 0xcd, 0x60]).all(|(v, want)| (*v as f64 - want as f64 * 0.92).abs() < 3.0), "{:?}", &p.px[at..at + 4]);
            // Premultiplied: no colour is stronger than its alpha.
            assert!(p.px.chunks(4).all(|c| c[..3].iter().all(|v| *v <= c[3])));
            if let Some(out) = std::env::var_os("CLIPPER_DRAGPIC_OUT") {
                let rgba = p.px.chunks(4).flat_map(|c| { let a = c[3].max(1) as u32; let u = |v: u8| (v as u32 * 255 / a) as u8; [u(c[2]), u(c[1]), u(c[0]), c[3]] }).collect();
                image::RgbaImage::from_raw(p.w as u32, p.h as u32, rgba).unwrap().save(Path::new(&out).join(format!("{n}.png"))).unwrap();
            }
        }
        // No still, or a broken one: a plain card, never a file icon.
        let (plain, gone) = (draw(&[None], 1, true, 1.0, [255; 3], None), draw(&[Some(&dir.join("none.jpg"))], 1, true, 1.0, [255; 3], None));
        assert_eq!((plain.w, plain.px.len()), (gone.w, gone.px.len()));
        let _ = std::fs::remove_dir_all(dir);
    }
}

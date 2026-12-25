//! Transitions (0.11): the ffmpeg filters that turn two clips into one. ui/effects.js shows them
//! in the preview with the same sums (`fxAt`): change the two together.
//! t = seconds in the piece, n = its frames, p = t * 60 / n goes from 0 to 1.

/// Both clips are in view at once: extra picture is read past the cut, the sound crosses over.
pub const OVERLAPS: [&str; 7] = ["fade", "blur", "slide", "cover", "wipe", "whip", "circle"];
/// These cut halfway, in the middle of the movement. The sound cuts there too.
pub const CUTS: [&str; 4] = ["zoom", "spin", "flash", "glitch"];
/// A fade out to a color and a fade in from it.
pub const DIPS: [&str; 3] = ["black", "white", "color"];

/// All clips say the same about their colors, or ffmpeg changes one of a pair to match the other.
pub const SAME: &str = "setsar=1,format=yuv420p,setparams=colorspace=bt709:range=tv";
/// To RGB and back with the colors of HD video, or a color comes out a little different.
pub const RGB: &str = "scale=in_color_matrix=bt709:in_range=tv,format=gbrp";
pub const YUV: &str = "scale=out_color_matrix=bt709:out_range=tv,format=yuv420p";

/// `c=` of ffmpeg's fade for a dip; None for every other kind.
pub fn dip(kind: &str, color: &str) -> Option<String> {
    match kind {
        "black" => Some("c=black".into()),
        "white" => Some("c=white".into()),
        // Nothing but six digits gets into the filter.
        "color" => match color.strip_prefix('#').filter(|c| c.len() == 6 && c.bytes().all(|b| b.is_ascii_hexdigit())) {
            Some(c) => Some(format!("c=0x{c}")),
            None => Some("c=black".into()),
        },
        _ => None,
    }
}

fn ease(p: &str) -> String { format!("(st(0,clip({p},0,1))*ld(0)*(3-2*ld(0)))") }
fn swing(p: &str) -> String { format!("(st(0,clip({p},0,1))*0+if(lt(ld(0),0.5),4*pow(ld(0),3),1-4*pow(1-ld(0),3)))") }
fn even(v: f64) -> i64 { (v / 2.0).round() as i64 * 2 }

/// A blur that changes per frame: gblur takes its strength as a command. `f(p)` = x and y in px.
/// The color planes are half the size, so they get half of it.
fn blurs(n: i64, f: impl Fn(f64) -> (f64, f64)) -> String {
    let one = |id: &str, planes: i64, m: f64| {
        let list: Vec<String> = (0..n).map(|k| {
            let (x, y) = f(k as f64 / n as f64);
            format!("{:.5} gblur@{id} sigma {:.3},gblur@{id} sigmaV {:.3}", (k as f64 - 0.5).max(0.0) / 60.0, (x * m).max(0.01), (y * m).max(0.01))
        }).collect();
        (list.join(";"), format!("gblur@{id}=sigma=0.01:sigmaV=0.01:steps=2:planes={planes}"))
    };
    let ((a, b), (c, d)) = (one("fx", 1, 1.0), one("fxc", 6, 0.5));
    format!("sendcmd=c='{a};{c}',{b},{d}")
}

/// [a] and [b] (n frames each), or for `CUTS` [a] and [b] of n / 2 frames, become [v0].
pub fn joined(kind: &str, dir: Option<&str>, w: i64, h: i64, n: i64) -> Vec<String> {
    let (dx, dy) = match dir { Some("right") => (1, 0), Some("up") => (0, -1), Some("down") => (0, 1), _ => (-1, 0) };
    let (wf, hf, nf, s) = (w as f64, h as f64, n as f64, dx + dy);
    let p = format!("(t*60/{n})");
    let pre = "[a]settb=1/960000[a1];[b]settb=1/960000[b1]";
    if CUTS.contains(&kind) {
        return vec![format!("{pre};[a1][b1]concat=n=2[ab]"), cut(kind, dx, w, h, n)];
    }
    vec![match kind {
        "blur" => {
            // xfade shows the first picture of [b] at the offset, so the pictures before it go. Half a frame
            // earlier, or a rounded time falls just behind the frame it means.
            let o = (n as f64 * 0.2).round().max(1.0);
            format!("{pre};[b1]trim=start_frame={o},setpts=PTS-STARTPTS[b2];[a1][b2]xfade=transition=fade:duration={:.5}:offset={:.5},format=yuv420p,{}[v0]", nf * 0.6 / 60.0, (o - 0.5) / 60.0,
                blurs(n, |q| { let s = 0.03 * 4.0 * q * (1.0 - q) * hf; (s, s) }))
        }
        "slide" | "whip" => {
            // The two next to each other, and a window that moves over them.
            let e = if kind == "whip" { swing(&p) } else if dir.is_some() { ease(&p) } else { p };
            let (pair, c) = if s < 0 { ("[a][b]", e) } else { ("[b][a]", format!("(1-{e})")) };
            let (stack, at) = if dx != 0 { ("hstack", format!("x='{w}*{c}':y=0")) } else { ("vstack", format!("x=0:y='{h}*{c}'")) };
            let soft = if kind == "whip" {
                format!(",{}", blurs(n, |q| { let v = 4.0 * q.min(1.0 - q).powi(2); if dx != 0 { (0.07 * v * wf, 0.0) } else { (0.0, 0.05 * v * hf) } }))
            } else { String::new() };
            format!("{pair}{stack},crop={w}:{h}:{at}{soft}[v0]")
        }
        "cover" => {
            let (e, z, x) = (ease(&p), if dx != 0 { w } else { h }, if dx != 0 { "x" } else { "y" });
            format!("color=black:s={w}x{h}:r=60,trim=end_frame={n},{SAME}[k];[k][a]overlay={x}='{:.3}*{e}'[ka];[ka][b]overlay={x}='{}*({e}-1)'[v0]", z as f64 * 0.3 * s as f64, z * s)
        }
        "wipe" => {
            // xfade goes at one speed; with eased clocks it eases. Always a little later than the frame before.
            let e = if dir.is_some() { ease(&p) } else { p }.replace("t*60", "N");
            let clock = format!("({e}*{:.6}+N*0.000001)/TB", nf / 60.0);
            let to = match (dx, dy) { (1, _) => "wiperight", (_, -1) => "wipeup", (_, 1) => "wipedown", _ => "wipeleft" };
            format!("{pre};[a1]setpts='{clock}'[a2];[b1]setpts='{clock}'[b2];[a2][b2]xfade=transition={to}:duration={:.5}:offset=0,setpts='N/(60*TB)',format=yuv420p[v0]", nf / 60.0)
        }
        "circle" => {
            // A quarter of the size is enough for a soft disc, and much faster.
            let q = 4.0;
            let (mw, mh, soft, r) = ((wf / q).ceil(), (hf / q).ceil(), hf * 0.005 / q, (wf.hypot(hf) / 2.0 + hf * 0.01) / q);
            format!("color=black:s={mw}x{mh}:r=60,trim=end_frame={n},format=gray,geq=lum='255*clip(({r:.3}*{}-hypot(X+0.5-{:.3},Y+0.5-{:.3}))/{:.4}+0.5,0,1)',scale={w}:{h}:flags=bilinear[m];[b]format=yuva420p[b1];[b1][m]alphamerge[bm];[a][bm]overlay[v0]",
                ease(&format!("T*60/{n}")), wf / q / 2.0, hf / q / 2.0, 2.0 * soft)
        }
        // "fade", and a kind this version doesn't know.
        _ => format!("{pre};[a1][b1]xfade=transition=fade:duration={:.5}:offset=0[v0]", nf / 60.0),
    }]
}

fn cut(kind: &str, dx: i64, w: i64, h: i64, n: i64) -> String {
    let (wf, hf, nf) = (w as f64, h as f64, n as f64);
    match kind {
        "flash" => format!("[ab]fade=t=out:st={:.5}:d={:.5}:c=white:enable='lt(t,{m:.5})',fade=t=in:st={:.5}:d={:.5}:c=white:enable='gte(t,{m:.5})'[v0]",
            nf * 0.3 / 60.0, nf * 0.2 / 60.0, nf / 2.0 / 60.0, nf * 0.35 / 60.0, m = (nf / 2.0 - 0.5) / 60.0),
        "glitch" => {
            // Four strips shift sideways and red and blue come apart: something new every 3 frames.
            let bands = [0.05, 0.08, 0.03, 0.06];
            let rnd = |j: usize| format!("mod(abs(sin({j}*12.9898+floor((t*60+0.01)/3)*78.233)*43758.5453),1)");
            let mut c = String::from("[ab]split=5[g0][c0][c1][c2][c3]");
            for (j, b) in bands.iter().enumerate() { c += &format!(";[c{j}]crop={w}:{}:0:'trunc({}*0.9*{h}/2)*2'[d{j}]", even(b * hf), rnd(j + 1)) }
            for j in 0..bands.len() { c += &format!(";[g{j}][d{j}]overlay=x='({}-0.5)*0.2*(1-abs(2*(t*60)/{n}-1))*{w}':y='trunc({}*0.9*{h}/2)*2'[g{}]", rnd(j + 11), rnd(j + 1), j + 1) }
            let cmd: Vec<String> = (0..n).map(|f| {
                let way = if (f / 3) % 2 == 1 { -1.0 } else { 1.0 };
                let v = 0.008 * (1.0 - (2.0 * f as f64 / nf - 1.0).abs()) * way * wf;
                // As JavaScript rounds: halves go up.
                let s = (v + 0.5).floor() as i64;
                format!("{:.5} rgbashift rh {s},rgbashift bh {}", (f as f64 - 0.5).max(0.0) / 60.0, -s)
            }).collect();
            format!("{c};[g4]{RGB},sendcmd=c='{}',rgbashift,{YUV}[v0]", cmd.join(";"))
        }
        // "zoom" and "spin": one turn and size about the middle, as the four corners.
        _ => {
            let spin = kind == "spin";
            let turn = if spin { 50f64.to_radians() } else { 0.0 };
            let (cover, soft, way) = ((wf / hf).max(hf / wf), if spin { 0.006 } else { 0.008 }, if dx > 0 { 1 } else { -1 });
            let size = if spin { format!("st(3,cos(ld(2))+{cover:.6}*sin(abs(ld(2))))") } else { "st(3,1+1.6*ld(1))".into() };
            let all = format!("0*st(1,pow(1-abs(2*(on-1)/{n}-1),3))+0*st(2,{turn:.6}*ld(1)*{way}*if(lt((on-1)/{n},0.5),1,-1))+0*{size}");
            let mut c = vec![];
            for (j, (u, v)) in [(-wf / 2.0, -hf / 2.0), (wf / 2.0, -hf / 2.0), (-wf / 2.0, hf / 2.0), (wf / 2.0, hf / 2.0)].iter().enumerate() {
                c.push(format!("x{j}='{}+{all}+({u}*cos(ld(2))+{v}*sin(ld(2)))/ld(3)':y{j}='{}+{all}+({v}*cos(ld(2))-({u})*sin(ld(2)))/ld(3)'", wf / 2.0, hf / 2.0));
            }
            format!("[ab]{},perspective={}:interpolation=linear:eval=frame[v0]", blurs(n, |p| { let s = soft * (1.0 - (2.0 * p - 1.0).abs()).powi(3) * hf; (s, s) }), c.join(":"))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_blur_doesnt_hold_up_the_next_clip() {
        let v = joined("blur", None, 1720, 720, 40).join(";");
        assert!(v.contains("trim=start_frame=8,") && v.contains("offset=0.12500"), "{v}");
    }

    /// The texts in testdata/fx went through the real ffmpeg and were compared with the preview.
    #[test]
    fn filters_are_the_tested_ones() {
        for (name, kind, dir) in [("fade", "fade", None), ("blur", "blur", None), ("slide", "slide", None), ("slide-right", "slide", Some("right")), ("cover-up", "cover", Some("up")),
            ("wipe", "wipe", None), ("wipe-down", "wipe", Some("down")), ("whip-left", "whip", Some("left")), ("circle", "circle", None), ("zoom", "zoom", None),
            ("spin-right", "spin", Some("right")), ("flash", "flash", None), ("glitch", "glitch", None)] {
            let want = std::fs::read_to_string(format!("{}/testdata/fx/{name}.txt", env!("CARGO_MANIFEST_DIR"))).unwrap();
            assert_eq!(joined(kind, dir, 1720, 720, 40).join(";\n"), want.trim_end().replace("\r\n", "\n"), "{name}");
        }
    }

    #[test]
    fn only_real_colors_reach_ffmpeg() {
        assert_eq!(dip("color", "#b16cea").as_deref(), Some("c=0xb16cea"));
        assert_eq!(dip("color", "red;movie=x").as_deref(), Some("c=black"));
        assert_eq!(dip("fade", ""), None);
    }
}

//! Effects on a clip (0.10): color, dark edges, sharper, a shake; and the box that hides something.
//! ui/look.js and ui/hide.js show them in the preview with the same sums: change them together.

use serde::Deserialize;

#[derive(Deserialize, Clone, Debug, Default)]
#[serde(default)]
pub struct Fx {
    look: String,
    /// How much of the look; None = all of it.
    la: Option<f64>,
    bri: f64,
    con: f64,
    sat: f64,
    warm: f64,
    sharp: f64,
    vig: f64,
    /// Film bars: each this part of the height.
    pub bars: f64,
    /// They slide in and out in this many frames; 0 = they are always there.
    #[serde(rename = "barsGo")]
    pub bars_go: i64,
    shakes: Vec<Shake>,
}

#[derive(Deserialize, Clone, Debug, Default)]
#[serde(default)]
pub struct Shake {
    /// Seconds in the file, so it stays with its moment.
    t: f64,
    len: i64,
    s: f64,
}

/// Where a hiding box is, `t` frames after its start.
#[derive(Deserialize, Clone, Debug, Default)]
#[serde(default)]
pub struct Point {
    pub t: i64,
    pub x: f64,
    pub y: f64,
}

/// One table for all of the color: rows for red, green and blue, each [r, g, b, plus].
fn matrix(fx: &Fx) -> Option<[[f64; 4]; 3]> {
    // warm, con, sat, bri: as LOOKS in ui/look.js
    let l = match fx.look.as_str() {
        "warm" => [0.55, 0.04, 0.08, 0.0],
        "cold" => [-0.55, 0.05, 0.02, 0.0],
        "vivid" => [0.0, 0.12, 0.38, 0.0],
        "movie" => [0.18, 0.18, -0.18, -0.02],
        "old" => [0.75, -0.1, -0.55, 0.03],
        "gray" => [0.0, 0.1, -1.0, 0.0],
        _ => [0.0; 4],
    };
    let a = fx.la.unwrap_or(1.0).clamp(0.0, 2.0);
    let (warm, con, sat, bri) = (l[0] * a + fx.warm, 1.0 + (l[1] * a + fx.con), (1.0 + (l[2] * a + fx.sat)).max(0.0), l[3] * a + fx.bri);
    if bri == 0.0 && con == 1.0 && sat == 1.0 && warm == 0.0 { return None }
    let gain: [f64; 3] = [1.0 + 0.16 * warm, 1.0 + 0.02 * warm, 1.0 - 0.2 * warm];
    let lum: [f64; 3] = [0.2126, 0.7152, 0.0722];
    let mut m = [[0.0f64; 4]; 3];
    for r in 0..3 {
        for c in 0..3 { m[r][c] = (gain[r] * con * (lum[c] * (1.0 - sat) + if r == c { sat } else { 0.0 })).clamp(-2.0, 2.0) }
        m[r][3] = (gain[r] * (0.5 - 0.5 * con + 0.3 * bri)).clamp(-2.0, 2.0);
    }
    Some(m)
}

/// What is done to the picture once it has its size: starts with a comma, or is empty.
pub fn chain(fx: Option<&Fx>, flip: bool, image: bool) -> String {
    let mut c = String::from(if flip { ",hflip" } else { "" });
    let Some(fx) = fx else { return c };
    // A photo can be see-through and has its own colors; a clip is HD video.
    let to = if image { "" } else { "scale=in_color_matrix=bt709:in_range=tv:flags=bicubic+accurate_rnd+full_chroma_int," };
    let back = if image { "format=yuva420p" } else { "scale=out_color_matrix=bt709:out_range=tv,format=yuv420p" };
    let m = matrix(fx);
    if let Some(m) = &m {
        // The last number goes with the opaque alpha: that adds the same to every pixel.
        let v: Vec<String> = m.iter().zip(["r", "g", "b"]).flat_map(|(row, r)| row.iter().zip(["r", "g", "b", "a"]).map(move |(x, k)| format!("{r}{k}={x:.5}"))).collect();
        c += &format!(",{to}format=gbrap,colorchannelmixer={}", v.join(":"));
    }
    if fx.vig > 0.0 { c += &format!(",{}format=rgb24,vignette=angle={:.5}:dither=0", if m.is_some() { "" } else { to }, 1.1 * fx.vig.min(1.0)) }
    if m.is_some() || fx.vig > 0.0 { c += &format!(",{back}") }
    if fx.sharp > 0.0 { c += &format!(",unsharp=13:13:{:.3}:13:13:0", 1.5 * fx.sharp.min(1.0)) }
    c
}

impl Fx {
    /// A freeze frame plays `by` times as fast as the page says: its shakes keep their moment on the timeline.
    pub fn still(&mut self, from: f64, by: f64) {
        for s in &mut self.shakes { s.t = from + (s.t - from) * by }
    }
}

/// The shakes in a piece of `n` frames from the clip's frame `first` on, as one `perspective`.
pub fn shake(fx: &Fx, from: f64, speed: f64, first: i64, n: i64, w: i64, h: i64) -> String {
    let (mut a, mut x, mut y) = (String::from("0"), String::from("0"), String::from("0"));
    for s in &fx.shakes {
        let at = (s.t - from) / speed * 60.0 - first as f64;
        if s.len < 1 || !at.is_finite() || at >= n as f64 || at + s.len as f64 <= 0.0 { continue }
        let k = format!("(on-1-({at:.3}))"); // `on` counts from 1
        let on = format!("gte({k},0)*lt({k},{})", s.len);
        a += &format!("+{on}*{:.5}*pow(1-{k}/{},2)", 0.03 * s.s.clamp(0.0, 3.0), s.len);
        x += &format!("+{on}*(0.6*sin({k}*0.9)+0.4*sin({k}*1.7+1))");
        y += &format!("+{on}*(0.6*sin({k}*1.1+2)+0.4*sin({k}*2.1))");
    }
    if a == "0" { return String::new() }
    // A little bigger while it shakes, so no edge comes into view.
    let one = |c: f64, half: f64, v: &str| format!("st(1,{a})*0+{half}+({c}-{h}*ld(1)*({v}))/(1+2*ld(1))");
    let (hw, hh) = (w as f64 / 2.0, h as f64 / 2.0);
    let c: Vec<String> = [(-hw, -hh), (hw, -hh), (-hw, hh), (hw, hh)].iter().enumerate()
        .map(|(j, (u, v))| format!("x{j}='{}':y{j}='{}'", one(*u, hw, &x), one(*v, hh, &y))).collect();
    format!(",perspective={}:interpolation=linear:eval=frame", c.join(":"))
}

/// The same knock for a layer: only its place, as (x, y) in pixels. `f`: the layer's frame.
pub fn knock(fx: &Fx, from: f64, speed: f64, f: &str, h: i64) -> Option<(String, String)> {
    let (mut x, mut y) = (vec![], vec![]);
    for s in fx.shakes.iter().filter(|s| s.len > 0 && s.t.is_finite()) {
        let k = format!("(({f})-({:.3}))", (s.t - from) / speed * 60.0);
        let a = format!("gte({k},0)*lt({k},{})*{:.5}*pow(1-{k}/{},2)", s.len, 0.03 * s.s.clamp(0.0, 3.0) * h as f64, s.len);
        x.push(format!("{a}*(0.6*sin({k}*0.9)+0.4*sin({k}*1.7+1))"));
        y.push(format!("{a}*(0.6*sin({k}*1.1+2)+0.4*sin({k}*2.1))"));
    }
    (!x.is_empty()).then(|| (x.join("+"), y.join("+")))
}

/// The box that hides a name or the chat: `at` = its start in this piece, in frames.
pub struct Hide<'a> {
    pub how: &'a str,
    pub at: i64,
    pub len: i64,
    pub size: (f64, f64),
    pub amount: f64,
    pub path: &'a [Point],
}

/// Takes [v{k}] and gives [v{k+1}].
pub fn hidden(b: &Hide, w: i64, h: i64, k: usize) -> String {
    let even = |v: f64| (v / 2.0).round() as i64 * 2;
    let (bw, bh) = (even(b.size.0 * w as f64).clamp(8, w), even(b.size.1 * h as f64).clamp(8, h));
    // Straight lines between the points, on even places.
    let line = |at: &dyn Fn(&Point) -> f64, size: i64, own: i64| {
        let t = format!("(t*60+{})", -b.at);
        let v: Vec<f64> = b.path.iter().map(|q| at(q) * size as f64 - own as f64 / 2.0).collect();
        let mut e = format!("{:.3}", v.last().copied().unwrap_or(0.0));
        for j in (0..v.len().saturating_sub(1)).rev() {
            let (p, q) = (&b.path[j], &b.path[j + 1]);
            e = format!("if(lt({t},{}),{:.3}+({:.3})*({t}-({}))/{},{e})", q.t, v[j], v[j + 1] - v[j], p.t, (q.t - p.t).max(1));
        }
        if v.len() > 1 { e = format!("if(lt({t},{}),{:.3},{e})", b.path[0].t, v[0]) }
        format!("clip(2*round(({e})/2),0,{})", size - own)
    };
    let (x, y) = (line(&|q: &Point| q.x, w, bw), line(&|q: &Point| q.y, h, bh));
    let amount = b.amount.clamp(0.005, 0.2);
    let how = match b.how {
        "soft" => format!("gblur=sigma={:.3}:steps=2:planes=1,gblur=sigma={:.3}:steps=2:planes=6", amount * h as f64, amount * h as f64 / 2.0),
        "blocks" => { let s = (even(amount * 1.6 * h as f64)).max(4); format!("pixelize=w={s}:h={s}:mode=avg") }
        // Also for a kind this version doesn't know: what must be hidden never shows.
        _ => "drawbox=color=black:t=fill".into(),
    };
    format!("[v{k}]split[ha{k}][hb{k}];[hb{k}]crop={bw}:{bh}:x='{x}':y='{y}',{how}[hc{k}];[ha{k}][hc{k}]overlay=x='{x}':y='{y}':enable='between(n,{},{})'[v{}]", b.at, b.at + b.len - 1, k + 1)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// These texts went through the real ffmpeg and were compared with the preview.
    fn tested(name: &str, got: String) {
        let want = std::fs::read_to_string(format!("{}/testdata/fx/{name}.txt", env!("CARGO_MANIFEST_DIR"))).unwrap();
        assert_eq!(got, want.trim_end(), "{name}");
    }

    #[test]
    fn filters_are_the_tested_ones() {
        let fx = |v: serde_json::Value| serde_json::from_value::<Fx>(v).unwrap();
        tested("look-all", chain(Some(&fx(json!({ "look": "vivid", "vig": 0.6, "sharp": 0.4, "bars": 0.08 }))), true, false));
        tested("look-old", chain(Some(&fx(json!({ "look": "old", "la": 0.5, "bri": 0.1 }))), false, false));
        tested("look-vig", chain(Some(&fx(json!({ "vig": 0.6 }))), false, false));
        tested("look-image", chain(Some(&fx(json!({ "look": "gray" }))), false, true));
        tested("shake", shake(&fx(json!({ "shakes": [{ "t": 3.2, "len": 45, "s": 1 }] })), 3.0, 1.0, 0, 100, 1720, 720));
        let at = |t, x, y| Point { t, x, y };
        tested("hide-path", hidden(&Hide { how: "soft", at: 2, len: 100, size: (0.3, 0.25), amount: 0.03, path: &[at(0, 0.25, 0.1), at(20, 0.3, 0.5), at(50, 0.6, 0.8)] }, 1720, 720, 0));
        tested("hide-blocks", hidden(&Hide { how: "blocks", at: 2, len: 100, size: (0.3, 0.25), amount: 0.03, path: &[at(0, 0.25, 0.12)] }, 1720, 720, 2));
    }

    #[test]
    fn a_freeze_frame_keeps_its_shakes() {
        let shakes = json!({ "shakes": [{ "t": 3.5, "len": 45, "s": 1 }] });
        let mut fx: Fx = serde_json::from_value(shakes).unwrap();
        let moving = shake(&fx, 3.0, 1.0, 0, 100, 1720, 720);
        fx.still(3.0, 0.0001);
        assert!(!moving.is_empty());
        assert_eq!(shake(&fx, 3.0, 0.0001, 0, 100, 1720, 720), moving);
    }

    #[test]
    fn nothing_to_do_adds_nothing() {
        assert_eq!(chain(None, false, false), "");
        assert_eq!(chain(Some(&Fx::default()), false, false), "");
        assert_eq!(shake(&Fx::default(), 0.0, 1.0, 0, 60, 1720, 720), "");
    }
}

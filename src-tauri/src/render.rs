//! Turns a project of the editor (project.rs, ui/studio.js) into a video.
//!
//! The timeline is cut into pieces: the body of each clip, and each transition between two
//! clips. A piece needs one or two clips at a time, so a month with 60 clips asks no more
//! of the PC than one with 3. All pieces have the same settings and are joined without
//! encoding again. The sound is made in one go for the whole video, so it has no seams.
//!
//! Every place and length on the timeline is in frames (60 a second). The page draws the
//! preview with the same sums (`place`, `zoom`, transitions): change both together.

use crate::{editor::{self, run_with_progress, to_sdr, video_args, Rate}, tools::{command, Tools}};
use crate::{effects, look, moves};
use anyhow::{bail, ensure, Context, Result};
use futures_util::StreamExt;
use serde::Deserialize;
use std::{
    collections::{BTreeMap, HashMap},
    path::{Path, PathBuf},
    sync::atomic::{AtomicI64, Ordering},
};

const FPS: i64 = 60;
/// Samples per frame at 48 kHz.
const SPF: i64 = 800;
/// Sounds in one ffmpeg.
const BATCH: usize = 32;

#[derive(Deserialize, Clone, Debug, Default)]
#[serde(default)]
pub struct Media {
    path: String,
    kind: String,
    dur: f64,
    w: f64,
    h: f64,
    hdr: bool,
    tracks: Vec<String>,
}

#[derive(Deserialize, Clone, Debug)]
pub struct Zoom {
    at: i64,
    len: i64,
    /// How far in: 2 = twice as big.
    s: f64,
    /// The point that stays where it is (0..1).
    x: f64,
    y: f64,
    /// Frames to go in, and the same to go out.
    ease: i64,
    /// A little too far, and back.
    #[serde(default)]
    bounce: bool,
    /// Where a zoom that moves ends up.
    to: Option<ZoomEnd>,
}

#[derive(Deserialize, Clone, Debug)]
struct ZoomEnd {
    s: f64,
    x: f64,
    y: f64,
}

#[derive(Deserialize, Clone, Debug)]
pub struct Transition {
    kind: String,
    len: i64,
    /// Which way it moves; without one it is from an older version.
    dir: Option<String>,
    color: Option<String>,
}

#[derive(Deserialize, Clone, Debug)]
#[serde(default)]
pub struct Item {
    /// Its media; a text has none.
    m: String,
    #[serde(rename = "in")]
    from: f64,
    len: i64,
    speed: f64,
    vol: f64,
    /// Volume per sound track, instead of the clip's own mix.
    tv: Option<BTreeMap<usize, f64>>,
    /// Louder and softer along the item (ui/sound.js `auEnv`): second in the item and the square
    /// root of the volume, straight lines between them.
    env: Vec<(f64, f64)>,
    x: f64,
    y: f64,
    s: f64,
    rot: f64,
    /// Cut off: left, top, right, bottom (0..1).
    crop: [f64; 4],
    op: f64,
    fin: i64,
    fout: i64,
    zooms: Vec<Zoom>,
    /// How the clip before goes over into this one.
    trans: Option<Transition>,
    // Layers only.
    at: i64,
    lane: i64,
    /// A drawn text: file and its place in the video.
    png: Option<(String, f64, f64)>,
    /// Color, dark edges and so on (look.rs), and mirrored.
    fx: Option<look::Fx>,
    flip: bool,
    /// One picture that stands still: the one at `from`.
    still: bool,
    /// A box that hides what is under it: "soft", "blocks" or "black", its size, and where it is.
    hide: String,
    w: f64,
    h: f64,
    amount: f64,
    path: Vec<look::Point>,
    /// How a layer comes in, moves and goes (moves.rs).
    #[serde(rename = "fxIn")]
    fx_in: String,
    #[serde(rename = "fxOut")]
    fx_out: String,
    #[serde(rename = "fxLoop")]
    fx_loop: String,
    #[serde(rename = "moveAt")]
    move_at: i64,
    /// A camera's border: what stays visible, and the line, as pictures.
    #[serde(rename = "framePng")]
    frame_png: Option<(String, String)>,
}

impl Default for Item {
    fn default() -> Self {
        Self { m: String::new(), from: 0.0, len: 0, speed: 1.0, vol: 1.0, tv: None, env: vec![], x: 0.5, y: 0.5, s: 1.0, rot: 0.0, crop: [0.0; 4], op: 1.0,
            fin: 0, fout: 0, zooms: vec![], trans: None, at: 0, lane: 0, png: None,
            fx: None, flip: false, still: false, hide: String::new(), w: 0.0, h: 0.0, amount: 0.05, path: vec![],
            fx_in: String::new(), fx_out: String::new(), fx_loop: String::new(), move_at: 0, frame_png: None }
    }
}

#[derive(Deserialize, Clone, Debug)]
pub struct Project {
    w: i64,
    h: i64,
    media: HashMap<String, Media>,
    items: Vec<Item>,
    #[serde(default)]
    layers: Vec<Item>,
}

/// Reads the page's document and refuses what can't be rendered.
pub fn parse(v: &serde_json::Value) -> Result<Project> {
    let mut p = Project::deserialize(v).context("the project is damaged")?;
    ensure!((16..=7680).contains(&p.w) && (16..=4320).contains(&p.h) && p.w % 2 == 0 && p.h % 2 == 0, "bad size");
    for i in p.items.iter_mut().chain(p.layers.iter_mut()) {
        ensure!(i.m.is_empty() || p.media.contains_key(&i.m), "a clip without a file");
        ensure!(i.len > 0 && i.at >= 0 && [i.from, i.speed, i.vol, i.x, i.y, i.s, i.rot, i.op, i.w, i.h, i.amount].iter().all(|n| n.is_finite()), "bad numbers");
        // Standing still is playing so slowly that the next picture never comes.
        let speed = i.speed.clamp(0.1, 10.0);
        i.speed = if i.still { 0.0001 } else { speed };
        // Its shakes are at the page's speed.
        if let (true, Some(fx)) = (i.still, &mut i.fx) { fx.still(i.from, 0.0001 / speed) }
        if i.still { i.vol = 0.0 }
        i.vol = i.vol.clamp(0.0, 10.0);
        ensure!(i.env.len() <= 4000 && i.env.iter().all(|p| p.0.is_finite() && (0.0..=10.0).contains(&p.1)) && i.env.windows(2).all(|w| w[0].0 <= w[1].0), "bad volume line");
        i.s = i.s.clamp(0.02, 20.0);
        i.from = i.from.max(0.0);
        for c in &mut i.crop { *c = c.clamp(0.0, 0.95) }
    }
    ensure!(p.items.iter().all(|i| !i.m.is_empty()), "a clip without a file");
    p.layers.sort_by_key(|l| l.lane);
    Ok(p)
}

/// One piece of the timeline.
#[derive(Debug, PartialEq)]
struct Piece {
    at: i64,
    len: i64,
    /// The clip (and the one it goes over into).
    a: Option<usize>,
    b: Option<usize>,
}

impl Project {
    pub fn media_used(&self) -> impl Iterator<Item = &str> {
        self.items.iter().chain(&self.layers).filter_map(|i| self.media.get(&i.m)).map(|m| m.path.as_str())
    }

    /// The transition into clip `k`: kind and an even length both clips can carry.
    fn trans(&self, k: usize) -> Option<(&str, i64)> {
        let (a, b) = (self.items.get(k.checked_sub(1)?)?, self.items.get(k)?);
        let t = b.trans.as_ref()?;
        let len = t.len.min(a.len).min(b.len) / 2 * 2;
        (len >= 2).then_some((t.kind.as_str(), len))
    }

    /// Only these show both clips at once, and their sounds cross over.
    fn overlap(&self, k: usize) -> i64 {
        self.trans(k).filter(|(k, _)| effects::OVERLAPS.contains(k)).map_or(0, |(_, l)| l)
    }

    /// Frames of transition `k` that are a piece of their own: also the kinds that cut halfway.
    fn joined(&self, k: usize) -> i64 {
        self.trans(k).filter(|(k, _)| effects::OVERLAPS.contains(k) || effects::CUTS.contains(k)).map_or(0, |(_, l)| l)
    }

    fn pieces(&self) -> Vec<Piece> {
        let (mut v, mut at) = (vec![], 0);
        for (k, i) in self.items.iter().enumerate() {
            let (before, after) = (self.joined(k) / 2, self.joined(k + 1) / 2);
            if before > 0 { v.push(Piece { at: at - before, len: before * 2, a: Some(k - 1), b: Some(k) }) }
            if i.len > before + after { v.push(Piece { at: at + before, len: i.len - before - after, a: Some(k), b: None }) }
            at += i.len;
        }
        let end = self.layers.iter().map(|l| l.at + l.len).max().unwrap_or(0);
        if end > at { v.push(Piece { at, len: end - at, a: None, b: None }) }
        v
    }

    fn len(&self) -> i64 {
        self.pieces().iter().map(|p| p.len).sum()
    }

    fn start(&self, k: usize) -> i64 {
        self.items[..k].iter().map(|i| i.len).sum()
    }
}

/// Where the picture goes: the part of the source that is used, and its place in the video.
#[derive(Debug, PartialEq)]
struct Place {
    src: [i64; 4],
    dst: [i64; 4],
}

fn even(v: f64) -> i64 {
    (v / 2.0).round() as i64 * 2
}

/// `s` = 1 fits the picture in the video. None: it is entirely outside.
fn place(i: &Item, m: &Media, w: f64, h: f64, whole: bool) -> Option<Place> {
    let [l, t, r, b] = i.crop;
    let (sx, sy, sw, sh) = (m.w * l, m.h * t, m.w * (1.0 - l - r).max(0.02), m.h * (1.0 - t - b).max(0.02));
    let f = (w / sw).min(h / sh) * i.s;
    let (dw, dh) = (sw * f, sh * f);
    let (x, y) = (i.x * w - dw / 2.0, i.y * h - dh / 2.0);
    // Only what is in the video is scaled: a big zoom costs nothing extra. (Turned or moving: all of it.)
    let (x0, y0, x1, y1) = if whole || i.rot.abs() > 0.01 { (x, y, x + dw, y + dh) } else { (x.max(0.0), y.max(0.0), (x + dw).min(w), (y + dh).min(h)) };
    if x1 - x0 < 2.0 || y1 - y0 < 2.0 { return None }
    // Mirrored, what falls off on the left is on the right of the file.
    let off = if i.flip { x + dw - x1 } else { x0 - x };
    let src = [(sx + off / f).round() as i64, (sy + (y0 - y) / f).round() as i64, (((x1 - x0) / f).round() as i64).max(2), (((y1 - y0) / f).round() as i64).max(2)];
    let dst = [even(x0), even(y0), even(x1 - x0).max(2), even(y1 - y0).max(2)];
    Some(Place { src, dst })
}

/// The zooms as one `perspective`: corners of the part that fills the video, per frame.
fn zoom(zs: &[Zoom], first: i64, w: i64, h: i64) -> Option<String> {
    if zs.is_empty() { return None }
    let (mut x0, mut x1, mut y0, mut y1) = (String::new(), format!("{w}"), String::new(), format!("{h}"));
    for z in zs {
        let e = z.ease.clamp(1, (z.len / 2).max(1));
        let (a, b) = (z.at - first + 1, z.at + z.len - first + 1); // `on` counts from 1
        // 0..1 with a soft start and end, then what is cut off of the full size.
        // One that moves goes from its own values to those of `to`, also with a soft start and end.
        let go = |from: f64, to: f64| if (to - from).abs() < 1e-6 { format!("{from:.5}") } else {
            format!("({from:.5}+{:.5}*(st(1,clip((on-{a})/{},0,1))*ld(1)*(3-2*ld(1))))", to - from, (z.len - 1).max(1))
        };
        let end = z.to.as_ref().map_or((z.s, z.x, z.y), |t| (t.s, t.x, t.y));
        let s = go(z.s.clamp(1.0, 10.0) - 1.0, end.0.clamp(1.0, 10.0) - 1.0);
        let p = format!("st(0,clip(min((on-{a})/{e},({b}-on)/{e}),0,1))");
        let soft = if z.bounce { format!("({p}*0+1+2.70158*pow(ld(0)-1,3)+1.70158*pow(ld(0)-1,2))") } else { format!("({p}*ld(0)*(3-2*ld(0)))") };
        let k = format!("(1-1/(1+{s}*{soft}))");
        let (x, y) = (go(z.x.clamp(0.0, 1.0), end.1.clamp(0.0, 1.0)), go(z.y.clamp(0.0, 1.0), end.2.clamp(0.0, 1.0)));
        x0 += &format!("+{w}*{x}*{k}");
        x1 += &format!("-{w}*(1-{x})*{k}");
        y0 += &format!("+{h}*{y}*{k}");
        y1 += &format!("-{h}*(1-{y})*{k}");
    }
    Some(format!("perspective=x0='{x0}':y0='{y0}':x1='{x1}':y1='{y0}':x2='{x0}':y2='{y1}':x3='{x1}':y3='{y1}':interpolation=linear:eval=frame"))
}

/// Later by whole frames; rounded, or a frame can land one too early.
fn shift(frames: i64) -> String {
    format!("setpts='round(PTS+({frames})/(60*TB))'")
}

/// Fades of a stream whose first frame is frame `first` of the item.
fn fades(i: &[(bool, i64, i64, &str)], first: i64) -> String {
    // Inside a transition a clip starts before its own begin, and ffmpeg's fade makes everything
    // before time 0 black (or doesn't fade at all): then all times go up.
    let up = (-first).max(0);
    let on: Vec<String> = i.iter().filter(|f| f.2 > 0)
        .map(|(into, st, len, how)| format!("fade=t={}:st={:.5}:d={:.5}:{how}", if *into { "in" } else { "out" }, (st + up) as f64 / 60.0, *len as f64 / 60.0)).collect();
    if on.is_empty() { return String::new() }
    format!(",{},{},{}", shift(first + up), on.join(","), shift(-first - up))
}

/// ffmpeg inputs and filters of one piece.
#[derive(Default)]
struct Graph {
    inputs: Vec<Vec<String>>,
    chains: Vec<String>,
}

impl Graph {
    fn input(&mut self, a: Vec<String>) -> usize {
        self.inputs.push(a);
        self.inputs.len() - 1
    }

    /// `n` frames of an item's file, starting at its frame `first` (before 0 or past the end: the
    /// first or last picture stands still). No label at the end yet.
    fn frames(&mut self, i: &Item, m: &Media, first: i64, n: i64) -> String {
        if m.kind == "image" {
            let k = self.input(["-loop", "1", "-framerate", "60", "-pattern_type", "none", "-f", "image2", "-i", &m.path].map(String::from).to_vec());
            return format!("[{k}:v:0]trim=end_frame={n},setpts='round(N/(60*TB))'");
        }
        let want = i.from + first as f64 / 60.0 * i.speed;
        let still = if want < 0.0 { ((-want / i.speed * 60.0).round() as i64).min(n - 1) } else { 0 };
        let ss = want.clamp(0.0, (m.dur - 0.1).max(0.0));
        let read = (n - still) as f64 / 60.0 * i.speed + 0.2;
        let k = self.input(vec!["-hwaccel".into(), "auto".into(), "-ss".into(), format!("{ss:.5}"), "-t".into(), format!("{read:.5}"), "-i".into(), m.path.clone()]);
        let speed = if (i.speed - 1.0).abs() > 1e-6 { format!("setpts=PTS/{:.5},", i.speed) } else { String::new() };
        format!("[{k}:v:0]{speed}fps=60:start_time=0,tpad=start={still}:start_mode=clone:stop=-1:stop_mode=clone,trim=end_frame={n},setpts=PTS-STARTPTS,{}setsar=1", to_sdr(m.hdr))
    }

    /// A clip as full pictures of the video, with its zooms and fades.
    fn clip(&mut self, p: &Project, k: usize, first: i64, n: i64, out: &str) {
        let (i, m) = (&p.items[k], &p.media[&p.items[k].m]);
        let (w, h) = (p.w, p.h);
        let fx = look::chain(i.fx.as_ref(), i.flip, m.kind == "image");
        let mut c = match place(i, m, w as f64, h as f64, false) {
            None => format!("color=black:s={w}x{h}:r=60,trim=end_frame={n}"),
            Some(pl) if i.rot.abs() > 0.01 => {
                let f = self.frames(i, m, first, n);
                self.chains.push(format!("{f},{}[{out}t]", turned(&pl, i.rot, &fx)));
                self.chains.push(format!("color=black:s={w}x{h}:r=60,trim=end_frame={n}[{out}k]"));
                let [x, y, dw, dh] = pl.dst;
                format!("[{out}k][{out}t]overlay=x={}-w/2:y={}-h/2:eof_action=repeat", x + dw / 2, y + dh / 2)
            }
            Some(Place { src: [sx, sy, sw, sh], dst: [x, y, dw, dh] }) => {
                let mut f = self.frames(i, m, first, n);
                if (sx, sy, sw, sh) != (0, 0, m.w as i64, m.h as i64) { f += &format!(",crop={sw}:{sh}:{sx}:{sy}:exact=1") }
                if (sw, sh) != (dw, dh) { f += &format!(",scale={dw}:{dh}:flags=bicubic") }
                f += &fx;
                if (dw, dh) != (w, h) { f += &format!(",pad={w}:{h}:{x}:{y}:black") }
                f
            }
        };
        c += ",setsar=1,format=yuv420p";
        if let Some(fx) = &i.fx { c += &look::shake(fx, i.from, i.speed, first, n, w, h) }
        if let Some(z) = zoom(&i.zooms, first, w, h) { c += &format!(",{z}") }
        // The bars stay where they are while the picture zooms.
        if let Some(b) = i.fx.as_ref().map(|f| (f.bars.clamp(0.0, 0.45) * h as f64).round() as i64).filter(|b| *b > 0) {
            let go = i.fx.as_ref().map_or(0, |f| f.bars_go);
            if go > 0 {
                // They slide in at the start of the clip and out at its end.
                let p = format!("st(0,clip(min((n+{first})/{go},({}-n)/{go}),0,1))*ld(0)*(3-2*ld(0))", i.len - first);
                self.chains.push(format!("{c}[{out}z]"));
                self.chains.push(format!("color=black:s={w}x{b}:r=60,trim=end_frame={n},format=yuv420p,split[{out}u][{out}v]"));
                self.chains.push(format!("[{out}z][{out}u]overlay=0:'{b}*({p})-{b}':eof_action=repeat[{out}y]"));
                c = format!("[{out}y][{out}v]overlay=0:'{h}-{b}*({p})':eof_action=repeat,format=yuv420p");
            } else {
                c += &format!(",drawbox=0:0:{w}:{b}:black:fill,drawbox=0:{}:{w}:{b}:black:fill", h - b);
            }
        }
        // "Through a color" is half on each side of the cut.
        let half = |k: usize| p.trans(k).and_then(|(kind, l)| {
            let color = p.items[k].trans.as_ref().and_then(|t| t.color.as_deref()).unwrap_or("");
            Some((effects::dip(kind, color)?, l / 2))
        }).unwrap_or_default();
        let (before, after) = (half(k), half(k + 1));
        let list = fades(&[(true, 0, i.fin, "c=black"), (false, i.len - i.fout, i.fout, "c=black"), (true, 0, before.1, before.0.as_str()), (false, i.len - after.1, after.1, after.0.as_str())], first);
        // ffmpeg mixes a color of your own right only in RGB.
        c += &if [&before.0, &after.0].iter().any(|c| c.starts_with("c=0x")) { format!(",{}{list},{}", effects::RGB, effects::YUV) } else { list };
        self.chains.push(format!("{c},{}[{out}]", effects::SAME));
    }
}

/// Middle and size of a picture of `dw` by `dh` after ffmpeg turned it.
fn spun(x: i64, y: i64, dw: i64, dh: i64, deg: f64) -> [i64; 4] {
    let (sin, cos) = (deg.to_radians().sin().abs(), deg.to_radians().cos().abs());
    let (w, h) = (dw as f64, dh as f64);
    [x + dw / 2, y + dh / 2, (w * cos + h * sin) as i64, (w * sin + h * cos) as i64]
}

fn turned(p: &Place, deg: f64, fx: &str) -> String {
    let ([sx, sy, sw, sh], [_, _, dw, dh]) = (p.src, p.dst);
    let a = deg.to_radians();
    format!("crop={sw}:{sh}:{sx}:{sy}:exact=1,scale={dw}:{dh}:flags=bicubic{fx},format=yuva420p,rotate={a:.6}:ow='rotw({a:.6})':oh='roth({a:.6})':c=black@0")
}

/// Everything of one piece except the encoder.
fn graph(p: &Project, s: &Piece, height: i64) -> Graph {
    let mut g = Graph::default();
    let (w, h, n) = (p.w, p.h, s.len);
    match (s.a, s.b) {
        (Some(a), Some(b)) => {
            let kind = p.trans(b).map_or("fade", |t| t.0);
            let dir = p.items[b].trans.as_ref().and_then(|t| t.dir.as_deref());
            if effects::CUTS.contains(&kind) {
                g.clip(p, a, s.at - p.start(a), n / 2, "a");
                g.clip(p, b, 0, n / 2, "b");
            } else {
                g.clip(p, a, s.at - p.start(a), n, "a");
                g.clip(p, b, s.at - p.start(b), n, "b");
            }
            g.chains.extend(effects::joined(kind, dir, w, h, n));
        }
        (Some(a), None) => g.clip(p, a, s.at - p.start(a), n, "v0"),
        _ => g.chains.push(format!("color=black:s={w}x{h}:r=60,trim=end_frame={n},format=yuv420p[v0]")),
    }
    let mut k = 0;
    for l in &p.layers {
        let (a, b) = (l.at.max(s.at), (l.at + l.len).min(s.at + n));
        let m = p.media.get(&l.m);
        if a >= b || m.is_some_and(|m| m.kind == "audio") { continue }
        if !l.hide.is_empty() {
            let here = [look::Point { t: 0, x: l.x, y: l.y }];
            let path = if l.path.is_empty() { &here[..] } else { &l.path[..] };
            g.chains.push(look::hidden(&look::Hide { how: &l.hide, at: l.at - s.at, len: l.len, size: (l.w, l.h), amount: l.amount, path }, w, h, k));
            k += 1;
            continue
        }
        let (first, count) = (a - l.at, b - a);
        let mv = moves::Move { into: &l.fx_in, out: &l.fx_out, during: &l.fx_loop, fin: l.fin, fout: l.fout, len: l.len, before: l.move_at };
        let bars = l.fx.as_ref().map_or(0.0, |f| f.bars.clamp(0.0, 0.45));
        let knocks = l.fx.as_ref().is_some_and(|f| look::knock(f, l.from, l.speed, "0", h).is_some());
        // The filters, and the picture's place and size: [x, y, w, h].
        let (mut c, at) = if let Some((file, x, y)) = &l.png {
            let still = Media { path: file.clone(), kind: "image".into(), ..Default::default() };
            let fx = look::chain(l.fx.as_ref(), l.flip, true);
            let (pw, ph) = moves::png_size(file).unwrap_or((2, 2));
            (format!("{}{fx},scale=out_color_matrix=bt709:out_range=tv,format=yuva444p", g.frames(l, &still, first, count)), [x.round() as i64, y.round() as i64, pw, ph])
        } else {
            let Some(m) = m else { continue };
            let Some(pl) = place(l, m, w as f64, h as f64, mv.any() || knocks || bars > 0.0 || l.frame_png.is_some()) else { continue };
            let f = g.frames(l, m, first, count);
            let f = if m.kind == "image" { format!("{f},format=rgba") } else { f };
            let mut fx = look::chain(l.fx.as_ref(), l.flip, m.kind == "image");
            let [sx, sy, sw, sh] = pl.src;
            let [x, y, dw, dh] = pl.dst;
            if bars > 0.0 {
                let b = (bars * dh as f64).round() as i64;
                fx += &format!(",drawbox=0:0:{dw}:{b}:black:fill,drawbox=0:{}:{dw}:{b}:black:fill", dh - b);
            }
            let turn = l.rot.abs() > 0.01;
            if let Some((mask, line)) = &l.frame_png {
                let pic = |file: &str| Media { path: file.into(), kind: "image".into(), ..Default::default() };
                let (mask, line) = (g.frames(l, &pic(mask), first, count), g.frames(l, &pic(line), first, count));
                g.chains.push(format!("{f},crop={sw}:{sh}:{sx}:{sy}:exact=1,scale={dw}:{dh}:flags=bicubic:out_color_matrix=bt709:out_range=tv{fx},format=yuva444p[q{k}]"));
                g.chains.push(format!("{mask},scale={dw}:{dh},format=gray[m{k}]"));
                g.chains.push(format!("{line},scale={dw}:{dh}:out_color_matrix=bt709:out_range=tv,format=yuva444p[f{k}]"));
                // The line first, then the shape: so the corners of the line are cut off as well.
                g.chains.push(format!("[q{k}][f{k}]overlay=0:0:format=yuv444:eof_action=repeat,format=yuva444p[r{k}]"));
                let a = l.rot.to_radians();
                let turned = if turn { format!(",rotate={a:.6}:ow='rotw({a:.6})':oh='roth({a:.6})':c=black@0") } else { String::new() };
                (format!("[r{k}][m{k}]alphamerge{turned}"), if turn { spun(x, y, dw, dh, l.rot) } else { [x, y, dw, dh] })
            } else if turn {
                (format!("{f},{}", turned(&pl, l.rot, &fx)), spun(x, y, dw, dh, l.rot))
            } else {
                (format!("{f},crop={sw}:{sh}:{sx}:{sy}:exact=1,scale={dw}:{dh}:flags=bicubic:out_color_matrix=bt709:out_range=tv{fx},format=yuva420p"), [x, y, dw, dh])
            }
        };
        if l.op < 0.999 { c += &format!(",colorchannelmixer=aa={:.3}", l.op.max(0.0)) }
        let (fin, fout) = mv.fades();
        c += &fades(&[(true, 0, fin, "alpha=1"), (false, l.len - fout, fout, "alpha=1")], first);
        let [x, y, dw, dh] = at;
        let turn = l.png.is_none() && l.rot.abs() > 0.01;
        let (mut px, mut py) = if turn { (format!("{x}-w/2"), format!("{y}-h/2")) } else { (x.to_string(), y.to_string()) };
        if mv.any() || knocks {
            // `t*60` and not `n`: in scale and overlay that starts at 1. The size is worked out again
            // in the overlay, for its own `w` is one frame behind.
            let (video, own) = ((w as f64, h as f64), if l.png.is_none() { place(l, m.unwrap(), w as f64, h as f64, true).map_or((0.0, 0.0), |p| (p.dst[2] as f64, p.dst[3] as f64)) } else { (dw as f64, dh as f64) });
            let (inside, over) = (mv.sums(&format!("(t*60+{first})"), video, own), mv.sums(&format!("(t*60+{})", s.at - l.at), video, own));
            let (cx, cy) = if turn { (x as f64, y as f64) } else { (x as f64 + dw as f64 / 2.0, y as f64 + dh as f64 / 2.0) };
            let (mut tw, mut th) = (dw, dh);
            if let Some(r) = &inside.r {
                let d = even((dw as f64).hypot(dh as f64) + 2.0);
                c += &format!(",rotate=a='({r})*PI/180':ow={d}:oh={d}:c=black@0");
                (tw, th) = (d, d);
            }
            let side = |n: i64, s: &str| format!("max(2,trunc({n}*({s})/2)*2)");
            if let Some(z) = &inside.s { c += &format!(",scale=w='{}':h='{}':eval=frame:flags=bicubic", side(tw, z), side(th, z)) }
            let (sx, sy) = over.s.as_ref().map_or((tw.to_string(), th.to_string()), |z| (side(tw, z), side(th, z)));
            let knock = l.fx.as_ref().and_then(|f| look::knock(f, l.from, l.speed, &format!("(t*60+{})", s.at - l.at), h)).unwrap_or_default();
            let sum = |c: f64, own: String, a: &str, b: &str| format!("'{c}-{own}/2+({})+({})'", if a.is_empty() { "0" } else { a }, if b.is_empty() { "0" } else { b });
            px = sum(cx, sx, &over.dx, &knock.0);
            py = sum(cy, sy, &over.dy, &knock.1);
        }
        g.chains.push(format!("{c},{}[l{k}]", shift(a - s.at)));
        g.chains.push(format!("[v{k}][l{k}]overlay=x={px}:y={py}:eof_action=pass[v{}]", k + 1));
        k += 1;
    }
    let small = if height != h { format!("scale={}:{height}:flags=bicubic,", even(w as f64 * height as f64 / h as f64)) } else { String::new() };
    g.chains.push(format!("[v{k}]{small}format=yuv420p,trim=end_frame={n}[out]"));
    g
}

// ---------- sound ----------

#[derive(Debug)]
struct Sound {
    path: String,
    /// Seconds in the file, and how long.
    from: f64,
    speed: f64,
    /// Track and volume.
    tracks: Vec<(usize, f64)>,
    /// Volume along the time, and how many frames this sound starts before its item.
    env: Vec<(f64, f64)>,
    lead: i64,
    at: i64,
    len: i64,
    fin: i64,
    fout: i64,
}

fn sounds(p: &Project) -> Vec<Sound> {
    let mut v = vec![];
    let mut add = |i: &Item, at: i64, before: i64, after: i64, edge: (i64, i64)| {
        let Some(m) = p.media.get(&i.m).filter(|m| m.kind != "image" && !m.tracks.is_empty()) else { return };
        let tracks: Vec<(usize, f64)> = match &i.tv {
            Some(t) => t.iter().filter(|(k, _)| **k < m.tracks.len()).map(|(k, x)| (*k, x * i.vol)).collect(),
            None => vec![(0, i.vol)],
        }.into_iter().filter(|t| t.1 > 0.001).collect();
        // The part before its start that isn't in the file is silent.
        let short = ((before as f64 - i.from / i.speed * 60.0).ceil() as i64).clamp(0, before);
        let before = before - short;
        if !tracks.is_empty() {
            v.push(Sound { path: m.path.clone(), from: (i.from - before as f64 / 60.0 * i.speed).max(0.0), speed: i.speed, tracks, env: i.env.clone(), lead: before, at: at - before, len: i.len + before + after,
                fin: i.fin.max(edge.0), fout: i.fout.max(edge.1) });
        }
    };
    for (k, i) in p.items.iter().enumerate() {
        // A hard cut goes over in two frames: no tick, and where a clip was only split you hear nothing.
        let soft = |k: usize| if k > 0 && k < p.items.len() && p.trans(k).is_none() { 2 } else { p.overlap(k) };
        let (a, b) = (soft(k), soft(k + 1));
        let half = |k: usize| p.trans(k).filter(|(t, _)| effects::DIPS.contains(t)).map_or(0, |t| t.1 / 2);
        add(i, p.start(k), a / 2, b / 2, (a.max(half(k)), b.max(half(k + 1))));
    }
    for l in &p.layers { add(l, l.at, 0, 0, (0, 0)) }
    v
}

fn tempo(mut s: f64) -> String {
    let mut v = String::new();
    while s < 0.5 { v += "atempo=0.5,"; s /= 0.5; }
    if (s - 1.0).abs() > 1e-6 { v += &format!("atempo={s:.5},") }
    v
}

/// Two channels. One channel (a microphone, the camera) goes to both as it is, as in the preview;
/// ffmpeg by itself makes it 3 dB softer.
pub const STEREO: &str = "aformat=sample_fmts=fltp:channel_layouts=mono|stereo,pan=stereo|FL=FL+FC|FR=FR+FC";

/// The volume line as a filter, for a sound that starts `lead` seconds before its item. In small
/// frames, or the volume goes up in steps that you hear.
fn volume_line(env: &[(f64, f64)], lead: f64) -> String {
    // Halved again and again: ffmpeg refuses a sum of more than about a hundred parts.
    fn part(p: &[(f64, f64)], lead: f64) -> String {
        if p.len() > 2 {
            let m = p.len() / 2;
            return format!("if(lt(t,{:.4}),{},{})", p[m].0 + lead, part(&p[..=m], lead), part(&p[m..], lead));
        }
        let ((t0, a), (t1, b)) = (p[0], p[p.len() - 1]);
        if (b - a).abs() < 1e-5 { return format!("{a:.4}") }
        format!("{a:.4}{:+.4}*clip((t-{:.4})/{:.4},0,1)", b - a, t0 + lead, (t1 - t0).max(0.001))
    }
    if env.is_empty() { return String::new() }
    format!(",asetnsamples=n=128:p=0,volume='pow({},2)':eval=frame", part(env, lead))
}

fn sound_graph(list: &[Sound], total: i64) -> Graph {
    let mut g = Graph::default();
    for (k, s) in list.iter().enumerate() {
        // Starts a little early: the first packet after a jump isn't whole.
        let ss = (s.from - 0.2).max(0.0);
        let long = s.len as f64 / 60.0 * s.speed;
        g.input(vec!["-vn".into(), "-ss".into(), format!("{ss:.5}"), "-t".into(), format!("{:.5}", long + 0.5), "-i".into(), s.path.clone()]);
        let mut ins = String::new();
        for (j, (t, vol)) in s.tracks.iter().enumerate() {
            g.chains.push(format!("[{k}:a:{t}]aresample=48000:async=1:first_pts=0,{STEREO},volume={vol:.4}[t{k}_{j}]"));
            ins += &format!("[t{k}_{j}]");
        }
        let mix = if s.tracks.len() > 1 { format!("{ins}amix=inputs={}:normalize=0:dropout_transition=0,", s.tracks.len()) } else { ins };
        let (samples, secs) = (s.len * SPF, |f: i64| f as f64 / 60.0);
        let mut f = String::new();
        if s.fin > 0 { f += &format!(",afade=t=in:st=0:d={:.5}:curve=tri", secs(s.fin)) }
        if s.fout > 0 { f += &format!(",afade=t=out:st={:.5}:d={:.5}:curve=tri", secs(s.len - s.fout), secs(s.fout)) }
        g.chains.push(format!("{mix}atrim=start={:.5}:duration={long:.5},asetpts=PTS-STARTPTS,{}apad=whole_len={samples},atrim=end_sample={samples}{}{f},adelay={}S:all=1[s{k}]", s.from - ss, tempo(s.speed), volume_line(&s.env, secs(s.lead)), s.at * SPF));
    }
    let ins: String = (0..list.len()).map(|k| format!("[s{k}]")).collect();
    let all = total * SPF;
    g.chains.push(format!("{ins}amix=inputs={}:normalize=0:dropout_transition=0,apad=whole_len={all},atrim=end_sample={all}[out]", list.len().max(1)));
    g
}

// ---------- running ----------

fn ffmpeg(tools: &Tools, g: &Graph, script: &Path) -> Result<tokio::process::Command> {
    let mut c = command(&tools.ffmpeg);
    c.args(["-hide_banner", "-v", "error", "-y", "-progress", "pipe:1", "-nostats"]);
    for i in &g.inputs { c.args(i); }
    // In a file: Windows limits how long a command may be.
    std::fs::write(script, g.chains.join(";\n"))?;
    c.arg("-/filter_complex").arg(script).args(["-map", "[out]"]);
    Ok(c)
}

/// Whether this encoder works here, before a long export counts on it.
async fn works(tools: &Tools, encoder: &'static str, w: i64, h: i64) -> bool {
    let mut c = command(&tools.ffmpeg);
    c.args(["-v", "error", "-f", "lavfi", "-i", &format!("color=black:s={w}x{h}:r=60"), "-frames:v", "10"]).args(video_args(encoder, Rate::Quality))
        .args(["-pix_fmt", "yuv420p", "-f", "null", "-"]);
    editor::run(c).await.is_ok()
}

pub async fn export(tools: &Tools, p: &Project, work: &Path, out: &Path, height: u32, progress: impl Fn(u32) + Send + Sync) -> Result<()> {
    let pieces = p.pieces();
    ensure!(!pieces.is_empty(), "{}", crate::i18n::t("There is nothing on the timeline yet"));
    std::fs::create_dir_all(work)?;
    let (total, h) = (p.len(), if height == 0 { p.h } else { height as i64 & !1 });
    let w = even(p.w as f64 * h as f64 / p.h as f64);
    let t0 = std::time::Instant::now();
    // Twice the video for a moment, at about 60 Mbit/s: the pieces in `work`, the result in `out`.
    let (once, to) = ((total / FPS) as u64 * 7_500_000, out.parent().unwrap_or(work));
    let need = if crate::inbox::same_drive(work, to) { once * 2 } else { once };
    if [work, to].into_iter().any(|d| crate::inbox::free_space(d).is_some_and(|f| f < need)) {
        bail!("{}", crate::i18n::t("There is not enough room on your drive. Delete something first."));
    }
    let gpu = crate::gpu::detect().ffmpeg_encoder();
    let first = if gpu != "libx264" && works(tools, gpu, w, h).await { gpu } else { "libx264" };
    let mut encoders = vec![first];
    if first != "libx264" { encoders.push("libx264") }
    let done = AtomicI64::new(0);
    let tell = |more: i64| progress((done.fetch_add(more, Ordering::Relaxed) + more).clamp(0, total) as u32 * 95 / total.max(1) as u32);

    let mut result = None;
    for encoder in encoders {
        done.store(0, Ordering::Relaxed);
        let cores = std::thread::available_parallelism().map_or(2, |n| n.get());
        let at_once = if encoder == "libx264" || cores < 8 { 1 } else if cores < 16 { 2 } else { 3 };
        let mut jobs: Vec<futures_util::future::BoxFuture<'_, Result<PathBuf>>> = vec![];
        for (k, s) in pieces.iter().enumerate() {
            let tell = &tell;
            jobs.push(Box::pin(async move {
                let file = work.join(format!("{k:04}.mp4"));
                let mut c = ffmpeg(tools, &graph(p, s, h), &work.join(format!("{k:04}.txt")))?;
                c.args(video_args(encoder, Rate::Quality)).args(["-pix_fmt", "yuv420p", "-color_primaries", "bt709", "-color_trc", "bt709", "-colorspace", "bt709",
                    "-color_range", "tv", "-frames:v", &s.len.to_string(), "-r", "60", "-video_track_timescale", "60000",
                    // Or its length is kept in whole milliseconds, and the picture runs ahead of the sound a little more after every cut.
                    "-movie_timescale", "60000", "-f", "mp4"]).arg(&file);
                let had = AtomicI64::new(0);
                let r = run_with_progress(c, s.len as f64 / 60.0, &|pct| {
                    let now = s.len * pct as i64 / 100;
                    tell(now - had.swap(now, Ordering::Relaxed));
                }).await?;
                if let Some(err) = r { bail!("{err}") }
                tell(s.len - had.load(Ordering::Relaxed));
                Ok(file)
            }));
        }
        let mut files = vec![];
        let mut s = futures_util::stream::iter(jobs).buffered(at_once);
        let mut failed = None;
        while let Some(r) = s.next().await {
            match r { Ok(f) => files.push(f), Err(e) => { failed = Some(e); break } }
        }
        drop(s);
        match failed {
            None => { result = Some((encoder, files)); break }
            Some(e) => { crate::clog!("project export with {encoder} failed: {e:#}"); result = None; if encoder == "libx264" { return Err(e) } }
        }
    }
    let (encoder, files) = result.context("no encoder")?;

    let all = sounds(p);
    let mut wavs = vec![];
    for (k, b) in all.chunks(BATCH).enumerate() {
        let f = work.join(format!("sound{k}.wav"));
        let mut c = ffmpeg(tools, &sound_graph(b, total), &work.join(format!("sound{k}.txt")))?;
        c.args(["-c:a", "pcm_f32le", "-rf64", "auto", "-f", "wav"]).arg(&f);
        if let Some(e) = run_with_progress(c, total as f64 / 60.0, &|_| {}).await? { bail!("{e}") }
        wavs.push(f);
    }
    progress(97);

    let list = work.join("list.txt");
    std::fs::write(&list, files.iter().map(|f| format!("file '{}'\n", f.to_string_lossy().replace('\\', "/").replace('\'', "'\\''"))).collect::<String>())?;
    let part = out.with_extension("part.mp4");
    let mut c = command(&tools.ffmpeg);
    c.args(["-hide_banner", "-v", "error", "-y", "-progress", "pipe:1", "-nostats", "-f", "concat", "-safe", "0", "-i"]).arg(&list);
    for f in &wavs { c.arg("-i").arg(f); }
    if wavs.is_empty() {
        c.args(["-f", "lavfi", "-t", &format!("{:.5}", total as f64 / 60.0), "-i", "anullsrc=r=48000:cl=stereo"]);
    }
    let n = wavs.len().max(1);
    let ins: String = (1..=n).map(|k| format!("[{k}:a]")).collect();
    c.args(["-filter_complex", &format!("{ins}amix=inputs={n}:normalize=0,alimiter=limit=0.97:level=0[a]"), "-map", "0:v", "-map", "[a]", "-c:v", "copy", "-c:a", "aac", "-b:a", "320k",
        "-movflags", "+faststart", "-f", "mp4"]).arg(&part);
    if let Some(e) = run_with_progress(c, total as f64 / 60.0, &|_| {}).await? {
        let _ = std::fs::remove_file(&part);
        bail!("{e}")
    }
    std::fs::rename(&part, out)?;
    progress(100);
    crate::clog!("project exported: {} s of video in {:.0} s ({encoder}, {} pieces, {} sounds)", total / FPS, t0.elapsed().as_secs_f64(), pieces.len(), all.len());
    Ok(())
}

/// Frame `t` of the video as a PNG, exactly as the export makes it.
pub async fn still(tools: &Tools, p: &Project, t: i64, work: &Path, out: &Path) -> Result<()> {
    std::fs::create_dir_all(work)?;
    let t = t.max(0);
    let s = match p.pieces().into_iter().find(|s| (s.at..s.at + s.len).contains(&t)) {
        // A transition counts its own frames, so it is made whole.
        Some(s) if s.b.is_some() => s,
        Some(s) => Piece { at: t, len: 1, ..s },
        None => Piece { at: t, len: 1, a: None, b: None },
    };
    let (mut g, n) = (graph(p, &s, p.h), t - s.at);
    let last = g.chains.last_mut().context("an empty picture")?;
    *last = last.replace("[out]", &format!(",trim=start_frame={n}:end_frame={},scale=in_color_matrix=bt709:in_range=tv:out_range=pc,format=rgb24[out]", n + 1));
    let part = out.with_extension("part.png");
    let mut c = ffmpeg(tools, &g, &work.join("still.txt"))?;
    c.args(["-frames:v", "1", "-update", "1", "-f", "image2", "-c:v", "png"]).arg(&part);
    let r = editor::run(c).await.and_then(|_| Ok(std::fs::rename(&part, out)?));
    if r.is_err() { let _ = std::fs::remove_file(&part); }
    r
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn project(items: serde_json::Value, layers: serde_json::Value) -> Project {
        parse(&json!({ "w": 860, "h": 360, "items": items, "layers": layers, "media": {
            "a": { "path": "a.mp4", "kind": "video", "dur": 4.0, "w": 640, "h": 360, "tracks": ["Mix"] },
            "b": { "path": "b.mp4", "kind": "video", "dur": 4.0, "w": 860, "h": 360, "tracks": ["Mix"] },
            "p": { "path": "p.png", "kind": "image", "w": 100, "h": 100 } } })).unwrap()
    }

    #[test]
    fn fades_never_start_before_zero() {
        let out = [(false, 100, 20, "c=black")];
        assert!(fades(&out, 0).contains("fade=t=out:st=1.66667:d=0.33333:c=black"));
        let v = fades(&out, -20);
        assert!(v.contains("fade=t=out:st=2.00000:d=0.33333:c=black") && !v.contains("-20"), "{v}");
        assert!(fades(&out, 30).contains(&shift(30)));
    }

    #[test]
    fn pieces_cover_every_frame_once() {
        let p = project(json!([
            { "m": "a", "len": 120 }, { "m": "b", "len": 60, "trans": { "kind": "fade", "len": 30 } },
            { "m": "a", "len": 20, "trans": { "kind": "slide", "len": 500 } },   // longer than the clips: shortened
            { "m": "b", "len": 40, "trans": { "kind": "black", "len": 20 } }]), json!([{ "m": "p", "at": 230, "len": 30 }]));
        let v = p.pieces();
        let mut at = 0;
        for s in &v { assert_eq!(s.at, at); at += s.len; }
        assert_eq!(at, 260);
        assert_eq!(p.trans(2), Some(("slide", 20)));
        assert_eq!(v.iter().filter(|s| s.b.is_some()).count(), 2);
        assert_eq!(v.last().unwrap(), &Piece { at: 240, len: 20, a: None, b: None });
    }

    #[test]
    fn sound_follows_its_line_and_cuts_are_soft() {
        assert_eq!(volume_line(&[], 0.0), "");
        assert_eq!(volume_line(&[(1.0, 1.0), (1.5, 0.5)], 0.5), ",asetnsamples=n=128:p=0,volume='pow(1.0000-0.5000*clip((t-1.5000)/0.5000,0,1),2)':eval=frame");
        assert!(volume_line(&[(0.0, 1.0), (1.0, 0.5), (2.0, 0.5)], 0.0).contains("pow(if(lt(t,1.0000),1.0000-0.5000*clip((t-0.0000)/1.0000,0,1),0.5000),2)"));
        let p = project(json!([{ "m": "a", "len": 60 }, { "m": "a", "in": 1.0, "len": 60, "env": [[0.0, 1.0], [1.0, 0.0]] }]), json!([]));
        let v = sounds(&p);
        assert_eq!((v[0].at, v[0].len, v[0].fin, v[0].fout), (0, 61, 0, 2));
        assert_eq!((v[1].at, v[1].len, v[1].lead, v[1].fin, v[1].fout), (59, 61, 1, 2, 0));
        for bad in [json!([[1.0, 1.0], [0.0, 1.0]]), json!([[0.0, 99.0]])] {
            assert!(parse(&json!({ "w": 100, "h": 100, "media": { "a": { "path": "a", "kind": "video", "dur": 4.0, "w": 9, "h": 9 } }, "items": [{ "m": "a", "len": 9, "env": bad }] })).is_err());
        }
    }

    #[test]
    fn pictures_are_placed_like_the_page_does() {
        let m = |w, h| Media { w, h, ..Default::default() };
        let i = Item::default();
        // 16:9 in 21:9: bars left and right.
        assert_eq!(place(&i, &m(1920.0, 1080.0), 3440.0, 1440.0, false).unwrap(), Place { src: [0, 0, 1920, 1080], dst: [440, 0, 2560, 1440] });
        // Twice as big: only the middle is used.
        let big = Item { s: 2.0, ..Item::default() };
        assert_eq!(place(&big, &m(3440.0, 1440.0), 3440.0, 1440.0, false).unwrap(), Place { src: [860, 360, 1720, 720], dst: [0, 0, 3440, 1440] });
        assert!(place(&Item { x: 3.0, ..Item::default() }, &m(100.0, 100.0), 3440.0, 1440.0, false).is_none());
    }

    #[test]
    fn damaged_projects_are_refused() {
        for v in [json!({}), json!({ "w": 100, "h": 100, "media": {}, "items": [{ "m": "x", "len": 9 }] }), json!({ "w": 100, "h": 100, "media": {}, "items": [{ "len": 9 }] })] {
            assert!(parse(&v).is_err());
        }
    }

    /// Everything at once through the real ffmpeg.
    /// CLIPPER_TEST_OUT = a folder (made if needed): out.mp4 stays there to look at.
    #[cfg(not(windows))]
    #[tokio::test]
    async fn render_real() {
        let tmp = crate::testutil::TempDir::new("render-real");
        let d = std::env::var("CLIPPER_TEST_OUT").map_or(tmp.to_path_buf(), PathBuf::from);
        std::fs::create_dir_all(&d).unwrap();
        let tools = crate::tools::ensure(&d, |_| {}).await.unwrap();
        let mk = |args: &str, name: &str| { let mut c = std::process::Command::new(&tools.ffmpeg); c.args(["-v", "error", "-y"]).args(args.split(' ')).arg(d.join(name)); assert!(c.status().unwrap().success()) };
        mk("-f lavfi -i color=red:s=640x360:r=60:d=4 -f lavfi -i sine=440:d=4:r=48000 -c:v libx264 -pix_fmt yuv420p -c:a aac", "a.mp4");
        mk("-f lavfi -i color=blue:s=860x360:r=30:d=4 -f lavfi -i sine=880:d=4:r=48000 -c:v libx264 -pix_fmt yuv420p -c:a aac", "b.mp4");
        mk("-f lavfi -i color=lime:s=100x100 -frames:v 1", "p.png");
        let f = |n: &str| d.join(n).to_string_lossy().into_owned();
        let p = parse(&json!({ "w": 860, "h": 360, "media": {
            "a": { "path": f("a.mp4"), "kind": "video", "dur": 4.0, "w": 640, "h": 360, "tracks": ["Mix"] },
            "b": { "path": f("b.mp4"), "kind": "video", "dur": 4.0, "w": 860, "h": 360, "tracks": ["Mix"] },
            "p": { "path": f("p.png"), "kind": "image", "w": 100, "h": 100 } },
          "items": [
            { "m": "a", "in": 1.0, "len": 60 },
            { "m": "b", "in": 0.0, "len": 60, "trans": { "kind": "fade", "len": 20 } },            // no spare picture before it
            { "m": "a", "in": 0.0, "len": 60, "speed": 2.0, "zooms": [{ "at": 10, "len": 40, "ease": 10, "s": 2.0, "x": 0.0, "y": 0.5 }] },
            { "m": "b", "in": 1.0, "len": 60, "trans": { "kind": "black", "len": 20 }, "rot": 20.0, "s": 0.5 },
            { "m": "a", "in": 2.0, "len": 60, "trans": { "kind": "slide", "len": 20 } }],
          "layers": [{ "m": "p", "at": 20, "len": 20, "s": 0.2, "x": 0.5, "y": 0.5 }, { "png": [f("p.png"), 0, 0], "at": 290, "len": 40, "fin": 5 }] })).unwrap();
        let out = d.join("out.mp4");
        export(&tools, &p, &d.join("work"), &out, 0, |_| {}).await.unwrap();
        let mut c = command(&tools.ffmpeg);
        c.args(["-v", "error", "-i"]).arg(&out).args(["-vf", "scale=out_range=pc,format=rgb24", "-f", "rawvideo", "-"]);
        let raw = editor::run(c).await.unwrap().stdout;
        let size = 860 * 360 * 3;
        assert_eq!(raw.len() / size, 330, "frames");
        let px = |n: usize, x: usize, y: usize| { let o = n * size + (y * 860 + x) * 3; (raw[o] as i32, raw[o + 1] as i32, raw[o + 2] as i32) };
        let is = |n, x, y, want: (i32, i32, i32), what: &str| { let g = px(n, x, y); assert!([(g.0, want.0), (g.1, want.1), (g.2, want.2)].iter().all(|(a, b)| (a - b).abs() < 45), "{what}: frame {n} at {x},{y} is {g:?}, not {want:?}") };
        let (red, blue, green, black) = ((254, 0, 0), (0, 0, 254), (0, 254, 0), (0, 0, 0));
        is(5, 430, 100, red, "first clip"); is(5, 20, 100, black, "bar of a 16:9 clip");
        is(19, 430, 180, red, "before the photo"); is(20, 430, 180, green, "photo's first frame"); is(39, 430, 180, green, "photo's last frame"); is(40, 430, 180, red, "after the photo");
        is(60, 430, 100, (127, 0, 127), "middle of the fade"); is(71, 430, 100, blue, "after the fade");
        is(119, 430, 100, blue, "last frame before a hard cut"); is(120, 430, 100, red, "first after it");
        is(125, 200, 100, red, "not zoomed yet"); is(150, 200, 100, black, "zoomed at the left edge: the bar is twice as wide"); is(150, 240, 100, red, "next to it"); is(172, 200, 100, (203, 0, 0), "zoomed out again");
        is(179, 430, 180, (13, 0, 0), "through black"); is(230, 430, 180, blue, "turned"); is(230, 60, 30, black, "around the turned clip");
        is(299, 5, 5, green, "text layer at the very end"); is(325, 430, 200, black, "after the clips");
        // A saved picture is the same as that frame of the video: plain, with a layer, in a transition, zoomed, turned, at the end.
        for n in [5usize, 30, 60, 64, 150, 179, 230, 299, 325] {
            let png = d.join(format!("still{n}.png"));
            still(&tools, &p, n as i64, &d.join("work-still"), &png).await.unwrap();
            let mut c = command(&tools.ffmpeg);
            c.args(["-v", "error", "-i"]).arg(&png).args(["-vf", "format=rgb24", "-f", "rawvideo", "-"]);
            let one = editor::run(c).await.unwrap().stdout;
            assert_eq!(one.len(), size);
            let off = one.iter().zip(&raw[n * size..]).map(|(a, b)| (*a as i64 - *b as i64).abs()).sum::<i64>() as f64 / size as f64;
            assert!(off < 6.0, "still {n} differs {off:.1} from the video");
        }
        // Bars that slide in and out, and a zoom that goes a little too far and back.
        let p = parse(&json!({ "w": 860, "h": 360, "media": { "a": { "path": f("a.mp4"), "kind": "video", "dur": 4.0, "w": 640, "h": 360, "tracks": [] } },
            "items": [{ "m": "a", "len": 60, "fx": { "bars": 0.2, "barsGo": 20 }, "zooms": [{ "at": 0, "len": 60, "ease": 18, "s": 1.2, "x": 0.5, "y": 0.5, "bounce": true }] }], "layers": [] })).unwrap();
        for (n, x, y, want, what) in [(0, 430, 2, red, "no bar yet"), (30, 430, 66, black, "the bar at the top"), (30, 430, 294, black, "and below"), (30, 430, 80, red, "under the bar"), (5, 430, 5, black, "on its way"), (5, 430, 20, red, "not further"),
            (58, 430, 10, red, "nearly gone again"), (10, 43, 180, red, "too far"), (30, 43, 180, black, "and back"), (30, 52, 180, red, "1.2 times as big")] {
            let png = d.join("bars.png");
            still(&tools, &p, n, &d.join("work-still"), &png).await.unwrap();
            let mut c = command(&tools.ffmpeg);
            c.args(["-v", "error", "-i"]).arg(&png).args(["-vf", "format=rgb24", "-f", "rawvideo", "-"]);
            let one = editor::run(c).await.unwrap().stdout;
            let o = (y * 860 + x) * 3;
            assert!((one[o] as i32 - want.0).abs() < 60, "{what}: frame {n} at {x},{y} is {}", one[o]);
        }
        // The sound is exactly as long, and is there from the first to the last clip.
        let mut c = command(&tools.ffmpeg);
        c.args(["-v", "error", "-i"]).arg(&out).args(["-ac", "1", "-f", "s16le", "-"]);
        let a = editor::run(c).await.unwrap().stdout;
        let s: Vec<i16> = a.chunks_exact(2).map(|b| i16::from_le_bytes([b[0], b[1]])).collect();
        assert!((s.len() as i64 - 330 * SPF).abs() < 2048, "{} samples", s.len());
        let loud = |f: usize| s[f * 800..(f + 4) * 800].iter().map(|x| x.unsigned_abs() as u32).max().unwrap();
        for f in [2, 60, 90, 117, 121, 150, 230, 290] { assert!(loud(f) > 800, "silent at frame {f}: {}", loud(f)) }
        assert!(loud(315) < 50, "sound after the end");
    }

    /// A saved project.json as a video, for speed and for comparing with the preview:
    /// CLIPPER_TEST_PROJECT=… CLIPPER_TEST_OUT=… cargo test --lib render_file -- --ignored --nocapture
    #[tokio::test]
    #[ignore]
    async fn render_file() {
        let (f, d) = (std::env::var("CLIPPER_TEST_PROJECT").unwrap(), PathBuf::from(std::env::var("CLIPPER_TEST_OUT").unwrap()));
        std::fs::create_dir_all(&d).unwrap();
        let p = parse(&serde_json::from_slice(&std::fs::read(f).unwrap()).unwrap()).unwrap();
        let tools = crate::tools::ensure(&d, |_| {}).await.unwrap();
        let t = std::time::Instant::now();
        export(&tools, &p, &d.join("work-file"), &d.join("file.mp4"), 0, |_| {}).await.unwrap();
        println!("{:.1} s of video in {:.1} s", p.len() as f64 / 60.0, t.elapsed().as_secs_f64());
    }
}

//! How a text, photo or camera comes in, moves and goes (0.10). ui/move.js shows it in the
//! preview with the same sums (`moveOf`, `loopOf`): change the two together.

/// How a layer moves; all numbers in frames.
pub struct Move<'a> {
    pub into: &'a str,
    pub out: &'a str,
    pub during: &'a str,
    pub fin: i64,
    pub fout: i64,
    pub len: i64,
    /// Frames of `during` that were gone at its start.
    pub before: i64,
}

/// ffmpeg expressions. dx, dy in pixels, s = size, r = degrees.
#[derive(Debug, Default, PartialEq)]
pub struct Sums {
    pub dx: String,
    pub dy: String,
    pub s: Option<String>,
    pub r: Option<String>,
}

const KINDS: [&str; 7] = ["zoom", "pop", "left", "right", "up", "down", "spin"];

impl Move<'_> {
    fn moving(kind: &str, len: i64) -> bool { len > 0 && KINDS.contains(&kind) }

    pub fn any(&self) -> bool {
        Self::moving(self.into, self.fin) || Self::moving(self.out, self.fout) || ["float", "pulse", "shake", "wobble", "slow"].contains(&self.during)
    }

    /// How long the fades at both ends are: a slide has none, and a pop is solid at 60 %.
    pub fn fades(&self) -> (i64, i64) {
        let one = |kind: &str, n: i64| match kind {
            "left" | "right" | "up" | "down" => 0,
            "pop" => (n as f64 * 0.6).round() as i64,
            _ => n,
        };
        (one(self.into, self.fin), one(self.out, self.fout))
    }

    /// `f`: the layer's frame as an expression. `video` and `own`: the size of both in pixels.
    pub fn sums(&self, f: &str, video: (f64, f64), own: (f64, f64)) -> Sums {
        let (mut dx, mut dy, mut s, mut r) = (vec![], vec![], vec![], vec![]);
        for (kind, n, q) in [(self.into, self.fin, format!("clip(({f})/{},0,1)", self.fin.max(1))), (self.out, self.fout, format!("clip(({}-({f}))/{},0,1)", self.len, self.fout.max(1)))] {
            if !Self::moving(kind, n) { continue }
            let left = format!("pow(1-{q},3)"); // 1 - e
            match kind {
                "zoom" => s.push(format!("(1-0.7*{left})")),
                "pop" => s.push(format!("if(lt({q},0.6),0.2+0.98*{q}/0.6,if(lt({q},0.8),1.18-1.2*({q}-0.6),0.94+0.3*({q}-0.8)))")),
                "left" => dx.push(format!("-{}*{left}", video.0)),
                "right" => dx.push(format!("{}*{left}", video.0)),
                "up" => dy.push(format!("{}*{left}", video.1)),
                "down" => dy.push(format!("-{}*{left}", video.1)),
                _ => { s.push(format!("(1-0.8*{left})")); r.push(format!("-270*{left}")) }
            }
        }
        let w = |n: i64| format!("2*PI*({f}+{})/{n}", self.before);
        match self.during {
            "float" => dy.push(format!("-{:.4}*cos({})", 0.04 * own.1, w(156))),
            "pulse" => s.push(format!("(1.04-0.04*cos({}))", w(66))),
            "shake" => { dx.push(format!("{:.4}*sin({})", 0.02 * own.0, w(20))); dy.push(format!("{:.4}*sin(2*{})", 0.01 * own.1, w(20))) }
            "wobble" => r.push(format!("-3*cos({})", w(84))),
            "slow" => s.push(format!("(1.09-0.09*cos({}))", w(480))),
            _ => {}
        }
        let some = |v: Vec<String>, by: &str| (!v.is_empty()).then(|| v.join(by));
        Sums { dx: some(dx, "+").unwrap_or_default(), dy: some(dy, "+").unwrap_or_default(), s: some(s, "*"), r: some(r, "+") }
    }
}

/// Width and height of a picture file (PNG), for a drawn text.
pub fn png_size(path: &str) -> Option<(i64, i64)> {
    use std::io::Read;
    let mut b = [0u8; 24];
    std::fs::File::open(path).ok()?.read_exact(&mut b).ok()?;
    let n = |k: usize| u32::from_be_bytes([b[k], b[k + 1], b[k + 2], b[k + 3]]) as i64;
    (&b[1..4] == b"PNG").then(|| (n(16), n(20)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_what_moves_has_sums() {
        let m = |into, out, during| Move { into, out, during, fin: 30, fout: 30, len: 100, before: 0 };
        assert!(!m("", "fade", "").any());
        assert_eq!(m("", "fade", "").sums("t", (100.0, 50.0), (10.0, 10.0)), Sums::default());
        assert_eq!(m("pop", "left", "").fades(), (18, 0));
        assert!(m("pop", "", "").sums("t", (100.0, 50.0), (10.0, 10.0)).s.is_some());
        assert!(!Move { fin: 0, ..m("pop", "", "") }.any(), "no time to come in");
        assert!(m("", "", "wobble").sums("t", (100.0, 50.0), (10.0, 10.0)).r.is_some());
    }
}

//! One side of the test between two PCs over the real internet (`scripts/p2p-test.py` runs both,
//! also with Windows in the VM). The queue, the inbox and the connection are Clipper's own; only the
//! clicks are lines on stdin, and what the page would show is printed as "P2P ..." lines.

use crate::{inbox::Inbox, outbox::{Helpers, Outbox, State}, share_p2p::{self, Gate, Node, Offer}};
use std::{io::BufRead, path::{Path, PathBuf}, sync::Arc, time::Duration};

macro_rules! say { ($($a:tt)*) => {{ use std::io::Write; println!("P2P {}", format!($($a)*)); let _ = std::io::stdout().flush(); }} }

/// Prints what is new since the last look.
#[derive(Default)]
struct News(std::collections::HashSet<String>);
impl News { fn tell(&mut self, s: String) { if self.0.insert(s.clone()) { say!("{s}") } } }

/// A file no other run has, so nothing is "there already".
fn made(dir: &Path, name: &str, kb: usize) -> PathBuf {
    let p = dir.join(name);
    let mut b = vec![0u8; kb << 10];
    rand::Rng::fill(&mut rand::rng(), &mut b[..]);
    std::fs::write(&p, b).unwrap();
    p
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "run by scripts/p2p-test.py"]
async fn side() {
    let env = |k: &str| std::env::var(k).unwrap_or_default();
    let (role, dir, code) = (env("P2P_ROLE"), PathBuf::from(env("P2P_DIR")), env("P2P_CODE"));
    let (editor, v) = (role == "editor", dir.join("videos"));
    std::fs::create_dir_all(&v).unwrap();
    let help = || Helpers { changed: Box::new(|| {}), icon: Box::new(|_| None), find: Box::new(|_, _| None) };
    let (inbox, vin) = (Inbox::new(&dir, dir.join("in"), editor, |_| {}), Inbox::new(&v, dir.join("yt"), false, |_| {}));
    let (out, vout) = (Outbox::new(&dir, help()), Outbox::new(&v, help()));
    let node = Node::new(&dir, inbox.clone(), vin.clone()).unwrap();
    if role == "stranger" { return stranger(&node, &dir, &code).await }
    let o = vout.clone();
    let _ = node.uploaded.set(Box::new(move |s| o.mark_uploaded(&s)));
    if !editor {
        if out.view().editor.is_none() { out.pair(code.clone(), "Test friend") }
        vin.trust(&code);
    }
    node.open().await.unwrap();
    assert!(node.online().await, "no server answers");
    for q in [&out, &vout] { tokio::spawn(q.clone().run(node.clone())); }
    say!("ME {}", node.code());

    let (tx, mut orders) = tokio::sync::mpsc::unbounded_channel();
    std::thread::spawn(move || for l in std::io::stdin().lock().lines().map_while(Result::ok) { let _ = tx.send(l); });
    let mut news = News::default();
    loop {
        tokio::select! {
            l = orders.recv() => {
                let Some(l) = l else { return }; // the script is gone
                match l.split_whitespace().collect::<Vec<_>>()[..] {
                    ["allow", id, digits] => say!("ANSWER {:?}", inbox.set_friend(id, true, digits)),
                    ["refuse", id] => say!("ANSWER {:?}", inbox.set_friend(id, false, "")),
                    ["clip", name, kb] => {
                        let (p, cam) = (made(&dir, &format!("{name}.mp4"), kb.parse().unwrap()), made(&dir, &format!("{name}-cam.mp4"), 200));
                        say!("MADE {name} {} {}", share_p2p::sha_of(&p).unwrap(), share_p2p::sha_of(&cam).unwrap());
                        out.add_with(&p, "Portal".into(), 1_793_707_200, Some(crate::camera::Cam { file: cam, offset: 0.25, place: None })).unwrap();
                    }
                    ["video", to] => {
                        let p = made(&dir, "video.mp4", 500);
                        say!("MADE video {}", share_p2p::sha_of(&p).unwrap());
                        vout.pair(to.into(), "Friend");
                        vout.add(&p, "Compilation".into(), 1_793_707_200).unwrap();
                    }
                    ["uploaded", sha] => out.tell_uploaded(sha),
                    ["poke"] => out.poke(),
                    _ => panic!("what is {l:?}?"),
                }
            }
            _ = tokio::time::sleep(Duration::from_millis(100)) => {}
        }
        let got = inbox.view();
        for f in got.friends { news.tell(format!("FRIEND {} {:?}", f.id, f.state)) }
        for c in got.coming { if c.got > c.size / 10 { news.tell(format!("COMING {}", c.size >> 10)) } }
        for c in got.clips.iter().filter(|c| !c.camera_path.is_empty()) {
            let k = format!("CLIP {}", c.clip.id);
            if news.0.contains(&k) { continue }
            // What is on the disk, not what was promised.
            assert_eq!(share_p2p::sha_of(Path::new(&c.path)).unwrap(), c.clip.id);
            say!("CAMERA {}", share_p2p::sha_of(Path::new(&c.camera_path)).unwrap());
            news.tell(k);
        }
        for c in vin.view().clips { news.tell(format!("VIDEO {}", share_p2p::sha_of(Path::new(&c.path)).unwrap())) }
        let o = out.view();
        if let Some(e) = o.editor { news.tell(format!("GATE {:?} {}", e.gate, e.check)) }
        if !o.live.route.is_empty() { news.tell(format!("ROUTE {}", o.live.route)) }
        for i in o.items.iter().filter(|i| i.state == State::Sent) { news.tell(format!("SENT {}", i.sha)) }
        for i in vout.view().items { news.tell(format!("VIDEO-IS {:?} {}", i.state, i.why)) }
    }
}

/// Knows the code but was never allowed.
async fn stranger(node: &Arc<Node>, dir: &Path, code: &str) {
    let id = share_p2p::parse_code(code).unwrap();
    let p = made(dir, "bad.mp4", 1024);
    let offer = Offer { sha: share_p2p::sha_of(&p).unwrap(), size: 1 << 20, ext: "mp4".into(), game: "Bad".into(), made: 5, ..Default::default() };
    for video in [false, true] {
        let c = node.connect(id).await.unwrap();
        let gate = share_p2p::greet(&c, "Test friend", "000000", video, vec![]).await.unwrap();
        assert_ne!(gate, Gate::Allowed);
        let r = tokio::time::timeout(Duration::from_secs(5), share_p2p::give(&c, &offer, &p, || true, |_| {})).await;
        assert!(!matches!(r, Ok(Ok(_))), "{r:?}");
    }
    say!("REFUSED");
}

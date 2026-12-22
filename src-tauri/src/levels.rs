//! Linux: the level meters (Settings, bottom bar, setup guide). gsr has none, so
//! while someone looks at them `parec` listens to the microphone and the output.

use crate::{obs::setup::{DISCORD, GAME_AUDIO, MIC}, recorder::Event, settings::GameAudioMode, AppState};
use std::{process::Stdio, sync::{atomic::Ordering, Arc, Mutex}, time::Duration};
use tauri::{AppHandle, Manager};
use tokio::io::AsyncReadExt;

/// Stands for Discord's own streams instead of a parec device.
const DISCORD_STREAMS: &str = "@DISCORD@";

/// What to listen to: (source name, parec device, boost in dB).
fn wanted(app: &AppHandle) -> Vec<(&'static str, String, f64)> {
    let st = app.state::<AppState>();
    if !st.meters.load(Ordering::SeqCst) {
        return vec![];
    }
    let a = st.obs.settings.lock().unwrap().audio.clone();
    let mut v = vec![];
    // parec would quietly listen to another microphone when the chosen one is gone.
    let gone = st.status.try_lock().map(|s| s.mic_missing).unwrap_or(false);
    if a.mic_enabled && !gone {
        let d = if a.mic_device.is_empty() || a.mic_device == "default" { "@DEFAULT_SOURCE@".into() } else { a.mic_device.clone() };
        v.push((MIC, d, a.mic_boost_db as f64));
    }
    if a.game_mode != GameAudioMode::Off {
        v.push((GAME_AUDIO, "@DEFAULT_MONITOR@".into(), 0.0));
    }
    if a.discord_enabled {
        v.push((DISCORD, DISCORD_STREAMS.into(), 0.0));
    }
    v
}

pub async fn run(app: AppHandle) {
    loop {
        let list = wanted(&app);
        if list.is_empty() {
            tokio::time::sleep(Duration::from_millis(500)).await;
            continue;
        }
        let mut tasks = tokio::task::JoinSet::new();
        // Loudest since the last event, per source.
        let peaks = Arc::new(Mutex::new(vec![-100.0f64; list.len()]));
        for (i, (_, device, boost)) in list.clone().into_iter().enumerate() {
            if device == DISCORD_STREAMS {
                tasks.spawn(listen_discord(peaks.clone(), i));
            } else {
                tasks.spawn(listen(peaks.clone(), i, vec!["-d".into(), device], boost));
            }
        }
        // Until something else is wanted; dropping the tasks stops parec.
        while wanted(&app) == list && !tasks.is_empty() {
            tokio::time::sleep(Duration::from_millis(110)).await;
            while tasks.try_join_next().is_some() {}
            let now: Vec<f64> = peaks.lock().unwrap().iter_mut().map(|p| std::mem::replace(p, -100.0)).collect();
            app.state::<AppState>().obs.gsr.emit(Event::Levels(list.iter().zip(now).map(|(l, db)| (l.0.to_string(), db)).collect()));
        }
        drop(tasks);
        tokio::time::sleep(Duration::from_millis(700)).await;
    }
}

/// Discord plays through streams that come and go (a call, a stream, a sound):
/// listen to each one while it exists.
async fn listen_discord(peaks: Arc<Mutex<Vec<f64>>>, i: usize) {
    let mut on: std::collections::HashMap<u64, tokio::task::JoinSet<()>> = Default::default();
    loop {
        let out = tokio::process::Command::new("pactl").args(["-f", "json", "list", "sink-inputs"])
            .stdin(Stdio::null()).stderr(Stdio::null()).kill_on_drop(true).output().await;
        let ids = out.map(|o| discord_streams(&o.stdout)).unwrap_or_default();
        on.retain(|id, _| ids.contains(id)); // dropping its task stops parec
        for id in ids {
            on.entry(id).or_insert_with(|| {
                let mut t = tokio::task::JoinSet::new();
                t.spawn(listen(peaks.clone(), i, vec![format!("--monitor-stream={id}")], 0.0));
                t
            });
        }
        tokio::time::sleep(Duration::from_secs(2)).await;
    }
}

/// The playing streams of Discord in `pactl -f json list sink-inputs`.
fn discord_streams(json: &[u8]) -> Vec<u64> {
    let list: Vec<serde_json::Value> = serde_json::from_slice(json).unwrap_or_default();
    list.iter()
        .filter(|s| s["corked"] != true)
        .filter(|s| {
            let name = s["properties"]["application.name"].as_str().unwrap_or_default();
            crate::gsr::DISCORD_APPS.iter().any(|d| d.eq_ignore_ascii_case(name))
        })
        .filter_map(|s| s["index"].as_u64())
        .collect()
}

async fn listen(peaks: Arc<Mutex<Vec<f64>>>, i: usize, source: Vec<String>, boost: f64) {
    let child = tokio::process::Command::new("parec")
        .args(&source)
        .args(["--raw", "--format=s16le", "--rate=16000", "--channels=1", "--latency-msec=60", "--client-name=Clipper meters"])
        .stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null())
        .kill_on_drop(true)
        .spawn();
    let Ok(mut child) = child else {
        crate::log::once("meters", "no level meters: parec is not installed");
        return;
    };
    let Some(mut out) = child.stdout.take() else { return };
    let mut buf = [0u8; 3200]; // 0.1 s
    while out.read_exact(&mut buf).await.is_ok() {
        let db = peak_db(&buf, boost);
        let mut p = peaks.lock().unwrap();
        p[i] = p[i].max(db);
    }
}

fn peak_db(pcm: &[u8], boost: f64) -> f64 {
    let peak = pcm.chunks_exact(2).map(|b| i16::from_le_bytes([b[0], b[1]]).unsigned_abs()).max().unwrap_or(0);
    if peak == 0 { -100.0 } else { (20.0 * (peak as f64 / 32768.0).log10() + boost).min(0.0) }
}

#[cfg(test)]
mod tests {
    #[test]
    fn finds_discord() {
        let j = br#"[{"index":1,"corked":false,"properties":{"application.name":"vesktop"}},
            {"index":2,"corked":true,"properties":{"application.name":"vesktop"}},
            {"index":3,"corked":false,"properties":{"application.name":"Firefox"}},
            {"index":4,"corked":false,"properties":{"application.name":"WEBRTC VoiceEngine"}},
            {"index":5,"corked":false,"properties":{"application.name":"Discord"}}]"#;
        assert_eq!(super::discord_streams(j), [1, 4, 5]); // Vesktop, and the normal client's two names
        assert!(super::discord_streams(b"").is_empty());
    }
    #[test]
    fn peaks() {
        assert_eq!(super::peak_db(&[0, 0, 0, 0], 20.0), -100.0);
        assert!((super::peak_db(&16384i16.to_le_bytes(), 0.0) + 6.02).abs() < 0.01);
        assert_eq!(super::peak_db(&i16::MIN.to_le_bytes(), 10.0), 0.0);
    }
}

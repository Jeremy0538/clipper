//! The recorder layer (Linux trial, 2026-12-21): what Clipper asks of the program
//! that records, in Clipper's own words. On Windows OBS does the work (`obs/`,
//! `recorder/windows.rs`), on Linux gpu-screen-recorder (`gsr.rs`,
//! `recorder/linux.rs`), with the same functions and events. Scene building and app-sound inputs (`screen.rs`,
//! `soundapps.rs`) stay OBS's own business.

use crate::obs::ws::DISCONNECTED;
use serde_json::Value;
use std::path::PathBuf;

/// The state of an output (the buffer or a recording).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Output {
    Starting,
    Started,
    Stopping,
    Stopped,
    Other,
}

impl Output {
    fn from_obs(s: &str) -> Self {
        match s {
            "OBS_WEBSOCKET_OUTPUT_STARTING" => Output::Starting,
            "OBS_WEBSOCKET_OUTPUT_STARTED" => Output::Started,
            "OBS_WEBSOCKET_OUTPUT_STOPPING" => Output::Stopping,
            "OBS_WEBSOCKET_OUTPUT_STOPPED" => Output::Stopped,
            _ => Output::Other,
        }
    }

    /// For the log: "started", "stopping", …
    pub fn name(self) -> &'static str {
        match self {
            Output::Starting => "starting",
            Output::Started => "started",
            Output::Stopping => "stopping",
            Output::Stopped => "stopped",
            Output::Other => "?",
        }
    }
}

/// What the recorder tells Clipper.
#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    Buffer { active: bool, state: Output },
    /// The buffer was written to this file.
    BufferSaved(PathBuf),
    /// `path` is the finished file when a recording stops.
    Record { active: bool, state: Output, path: Option<PathBuf> },
    /// Peak level per audio source (Mic, Game Audio, Discord, …) in dB, -100 = silent.
    Levels(Vec<(String, f64)>),
    /// The connection to the recorder is gone (it stopped or restarts).
    Disconnected,
}

/// One OBS websocket message as an event (None: not one Clipper follows).
#[cfg_attr(not(windows), allow(dead_code))]
pub fn event(ev: &Value) -> Option<Event> {
    let d = &ev["eventData"];
    let active = d["outputActive"].as_bool().unwrap_or(false);
    let state = Output::from_obs(d["outputState"].as_str().unwrap_or_default());
    match ev["eventType"].as_str().unwrap_or_default() {
        "ReplayBufferStateChanged" => Some(Event::Buffer { active, state }),
        "ReplayBufferSaved" => d["savedReplayPath"].as_str().map(|p| Event::BufferSaved(PathBuf::from(p))),
        "RecordStateChanged" => Some(Event::Record { active, state, path: d["outputPath"].as_str().map(PathBuf::from) }),
        "InputVolumeMeters" => Some(Event::Levels(
            d["inputs"].as_array().into_iter().flatten().filter_map(|i| {
                let name = i["inputName"].as_str()?;
                // inputLevelsMul: per channel [magnitude, peak, input peak]; use the peak.
                let peak = i["inputLevelsMul"].as_array().into_iter().flatten()
                    .filter_map(|c| c[1].as_f64()).fold(0.0f64, f64::max);
                Some((name.to_string(), if peak > 0.0 { 20.0 * peak.log10() } else { -100.0 }))
            }).collect(),
        )),
        DISCONNECTED => Some(Event::Disconnected),
        _ => None,
    }
}

#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub use windows::*;
#[cfg(not(windows))]
mod linux;
#[cfg(not(windows))]
pub use linux::*;

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn obs_messages_become_events() {
        let ev = json!({ "eventType": "ReplayBufferStateChanged",
            "eventData": { "outputActive": true, "outputState": "OBS_WEBSOCKET_OUTPUT_STARTED" } });
        assert_eq!(event(&ev), Some(Event::Buffer { active: true, state: Output::Started }));
        let ev = json!({ "eventType": "RecordStateChanged",
            "eventData": { "outputActive": false, "outputState": "OBS_WEBSOCKET_OUTPUT_STOPPED", "outputPath": "C:/x.mp4" } });
        assert_eq!(event(&ev), Some(Event::Record { active: false, state: Output::Stopped, path: Some("C:/x.mp4".into()) }));
        let ev = json!({ "eventType": "InputVolumeMeters", "eventData": { "inputs": [
            { "inputName": "Mic", "inputLevelsMul": [[0.0, 0.5, 0.5], [0.0, 0.1, 0.1]] },
            { "inputName": "Discord", "inputLevelsMul": [] } ] } });
        let Some(Event::Levels(l)) = event(&ev) else { panic!("levels") };
        assert_eq!(l[0].0, "Mic");
        assert!((l[0].1 - 20.0 * 0.5f64.log10()).abs() < 1e-9);
        assert_eq!(l[1], ("Discord".to_string(), -100.0));
        assert_eq!(event(&json!({ "eventType": DISCONNECTED })), Some(Event::Disconnected));
        assert_eq!(event(&json!({ "eventType": "SceneItemEnableStateChanged" })), None);
    }
}

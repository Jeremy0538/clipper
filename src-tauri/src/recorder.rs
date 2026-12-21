//! The recorder layer (Linux trial, 2026-12-21): what Clipper asks of the program
//! that records, in Clipper's own words. On Windows OBS does the work (`obs/`);
//! a Linux recorder (gpu-screen-recorder) will implement the same functions and
//! send the same events. Scene building and app-sound inputs (`screen.rs`,
//! `soundapps.rs`) stay OBS's own business.

use crate::obs::{ws::DISCONNECTED, ObsManager};
use anyhow::Result;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use tokio::sync::broadcast;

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

/// The recorder's events, in order.
pub struct Events(broadcast::Receiver<Value>);

impl Events {
    /// The next event; None when the recorder is gone for good.
    pub async fn next(&mut self) -> Option<Event> {
        loop {
            match self.0.recv().await {
                Ok(v) => {
                    if let Some(e) = event(&v) {
                        return Some(e);
                    }
                }
                Err(broadcast::error::RecvError::Lagged(n)) => crate::clog!("WARN: {n} recorder events were missed"),
                Err(_) => return None,
            }
        }
    }
}

pub fn events(rec: &ObsManager) -> Events {
    Events(rec.client.subscribe())
}

pub async fn connected(rec: &ObsManager) -> bool {
    rec.client.is_connected().await
}

async fn call(rec: &ObsManager, request: &str, data: Value) -> Result<Value> {
    rec.client.call(request, data).await
}

fn output_active(v: &Value) -> bool {
    v["outputActive"] == true
}

pub async fn start_buffer(rec: &ObsManager) -> Result<()> {
    call(rec, "StartReplayBuffer", json!({})).await.map(drop)
}

pub async fn stop_buffer(rec: &ObsManager) -> Result<()> {
    call(rec, "StopReplayBuffer", json!({})).await.map(drop)
}

pub async fn buffer_active(rec: &ObsManager) -> Result<bool> {
    call(rec, "GetReplayBufferStatus", json!({})).await.map(|v| output_active(&v))
}

/// Write the buffer to a file; `Event::BufferSaved` follows.
pub async fn save_buffer(rec: &ObsManager) -> Result<()> {
    call(rec, "SaveReplayBuffer", json!({})).await.map(drop)
}

/// How long the buffer runs; applies the next time it starts.
pub async fn set_buffer_len(rec: &ObsManager, secs: u32) -> Result<()> {
    call(rec, "SetProfileParameter", json!({
        "parameterCategory": "AdvOut", "parameterName": "RecRBTime", "parameterValue": crate::obs::config::rb_time(secs).to_string(),
    }))
    .await
    .map(drop)
}

pub async fn start_record(rec: &ObsManager) -> Result<()> {
    call(rec, "StartRecord", json!({})).await.map(drop)
}

/// Stop the recording; `Event::Record` with the file follows.
pub async fn stop_record(rec: &ObsManager) -> Result<()> {
    call(rec, "StopRecord", json!({})).await.map(drop)
}

pub async fn record_active(rec: &ObsManager) -> Result<bool> {
    call(rec, "GetRecordStatus", json!({})).await.map(|v| output_active(&v))
}

/// Where new clips and recordings are written.
pub async fn set_record_dir(rec: &ObsManager, dir: &Path) -> Result<()> {
    call(rec, "SetRecordDirectory", json!({ "recordDirectory": dir.to_string_lossy() })).await.map(drop)
}

/// A PNG of what is being recorded now.
pub async fn screenshot(rec: &ObsManager, file: &Path) -> Result<()> {
    let scene = call(rec, "GetCurrentProgramScene", json!({})).await?;
    call(rec, "SaveSourceScreenshot", json!({
        "sourceName": scene["currentProgramSceneName"], "imageFormat": "png",
        "imageFilePath": file.to_string_lossy(),
    }))
    .await
    .map(drop)
}

/// Whether the screen is recorded now instead of the game.
pub async fn showing_screen(rec: &ObsManager) -> Result<bool> {
    call(rec, "GetCurrentProgramScene", json!({})).await
        .map(|v| v["currentProgramSceneName"] == crate::screen::SCREEN_SCENE)
}

#[cfg(test)]
mod tests {
    use super::*;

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

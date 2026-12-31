//! The recorder functions on Windows: OBS over its websocket.

use super::{event, Event};
use crate::obs::ObsManager;
use anyhow::Result;
use serde_json::{json, Value};
use std::path::Path;
use tokio::sync::broadcast;

/// When saves were asked for (clock time), until their file is there.
static ASKED: std::sync::Mutex<Vec<f64>> = std::sync::Mutex::new(vec![]);

/// The recorder's events, in order.
pub struct Events(broadcast::Receiver<Value>);

impl Events {
    /// The next event; None when the recorder is gone for good.
    pub async fn next(&mut self) -> Option<Event> {
        loop {
            match self.0.recv().await {
                Ok(v) => {
                    if let Some(e) = event(&v) {
                        if let Event::BufferSaved(f) = &e {
                            // Oldest first; one that never got a file doesn't count any more.
                            let now = crate::camera::clock();
                            let mut a = ASKED.lock().unwrap();
                            a.retain(|t| now - t < 60.0);
                            if !a.is_empty() { crate::camera::saved_at(f, a.remove(0)) }
                        }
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
    // OBS cuts the buffer off when it is asked: the camera of the clip ends there too.
    let t = crate::camera::clock();
    ASKED.lock().unwrap().push(t);
    let r = call(rec, "SaveReplayBuffer", json!({})).await;
    if r.is_err() { ASKED.lock().unwrap().retain(|x| *x != t) }
    r.map(drop)
}

/// Can the recorder keep up? Pictures it missed since it started: with a game that takes the whole
/// graphics card the clip stands still, and saving waits for the pictures that are behind.
pub async fn keeping_up(rec: &ObsManager) -> Option<String> {
    let v = call(rec, "GetStats", json!({})).await.ok()?;
    Some(format!("missed {}/{} pictures (graphics card busy), {}/{} (encoder behind), {:.1} ms a picture, {:.0} fps",
        v["renderSkippedFrames"], v["renderTotalFrames"], v["outputSkippedFrames"], v["outputTotalFrames"],
        v["averageFrameRenderTime"].as_f64().unwrap_or(0.0), v["activeFps"].as_f64().unwrap_or(0.0)))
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

/// Whether these audio settings need the recorder to start again (OBS reads its
/// track mask only when it starts).
pub fn sources_differ(a: &crate::settings::AudioSettings, b: &crate::settings::AudioSettings) -> bool {
    crate::obs::setup::track_mask(a) != crate::obs::setup::track_mask(b)
}

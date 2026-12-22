//! The recorder functions on Linux: gpu-screen-recorder (`gsr.rs`).

use super::Event;
use crate::obs::ObsManager;
use anyhow::Result;
use std::path::Path;
use tokio::sync::broadcast;

pub struct Events(broadcast::Receiver<Event>);

impl Events {
    pub async fn next(&mut self) -> Option<Event> {
        loop {
            match self.0.recv().await {
                Ok(e) => return Some(e),
                Err(broadcast::error::RecvError::Lagged(n)) => crate::clog!("WARN: {n} recorder events were missed"),
                Err(_) => return None,
            }
        }
    }
}

pub fn events(rec: &ObsManager) -> Events {
    Events(rec.gsr.subscribe())
}

pub async fn connected(rec: &ObsManager) -> bool {
    rec.is_ready()
}

pub async fn start_buffer(rec: &ObsManager) -> Result<()> {
    rec.gsr.start_buffer(rec.gsr_setup()?).await
}

pub async fn stop_buffer(rec: &ObsManager) -> Result<()> {
    rec.gsr.stop_buffer().await
}

pub async fn buffer_active(rec: &ObsManager) -> Result<bool> {
    Ok(rec.gsr.buffer_active())
}

pub async fn save_buffer(rec: &ObsManager) -> Result<()> {
    { let (audio, secs) = { let s = rec.settings.lock().unwrap(); (s.audio.clone(), s.buffer_secs) }; rec.gsr.set_mix(audio, rec.noise_model()); rec.gsr.save(secs).await }
}

pub async fn set_buffer_len(rec: &ObsManager, secs: u32) -> Result<()> {
    { let _ = (rec, secs); Ok(()) } // read when the buffer starts
}

pub async fn start_record(rec: &ObsManager) -> Result<()> {
    rec.gsr.start_record(rec.gsr_setup()?).await
}

pub async fn stop_record(rec: &ObsManager) -> Result<()> {
    { let audio = rec.settings.lock().unwrap().audio.clone(); rec.gsr.set_mix(audio, rec.noise_model()); rec.gsr.stop_record().await }
}

pub async fn record_active(rec: &ObsManager) -> Result<bool> {
    Ok(rec.gsr.recording())
}

pub async fn set_record_dir(rec: &ObsManager, dir: &Path) -> Result<()> {
    { let _ = (rec, dir); Ok(()) } // read when the buffer starts
}

pub async fn screenshot(rec: &ObsManager, file: &Path) -> Result<()> {
    rec.gsr_screenshot(file).await
}

pub async fn showing_screen(rec: &ObsManager) -> Result<bool> {
    Ok(rec.on_screen())
}

/// Whether these audio settings need the recorder to start again.
pub fn sources_differ(a: &crate::settings::AudioSettings, b: &crate::settings::AudioSettings) -> bool {
    crate::gsr::sources(a) != crate::gsr::sources(b)
}

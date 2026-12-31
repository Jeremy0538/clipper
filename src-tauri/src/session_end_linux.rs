//! The PC is going off, or the user signs out (Windows: session_end.rs).

/// Asked to stop, as everything is when the PC goes off: quit in the normal way, so a clip
/// that is being saved gets its place and the recorder closes its file.
pub fn watch(app: tauri::AppHandle) {
    tauri::async_runtime::spawn(async move {
        use tokio::signal::unix::{signal, SignalKind};
        match signal(SignalKind::terminate()) {
            Ok(mut s) => if s.recv().await.is_some() {
                crate::clog!("asked to quit: Linux is shutting down or signing out");
                app.exit(0);
            },
            Err(e) => crate::clog!("ERROR can't listen for the PC going off: {e}"),
        }
    });
}

/// Does logind say so? From the moment someone asks for it, also while a program holds it up.
pub fn ending() -> bool {
    std::process::Command::new("busctl")
        .args(["get-property", "org.freedesktop.login1", "/org/freedesktop/login1", "org.freedesktop.login1.Manager", "PreparingForShutdown"])
        .output().is_ok_and(|o| o.stdout.starts_with(b"b true"))
}

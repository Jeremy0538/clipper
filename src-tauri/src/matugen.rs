//! The "Matugen" theme (Linux): Clipper in the colours of the wallpaper. Matugen writes them
//! into the user's GTK stylesheet (`@define-color`), so nothing has to be added to its config;
//! any other tool that sets the same GTK colours works too. `watch` tells the page when they
//! change. What each colour becomes in Clipper: `ACCENT.palette` in ui/accent.js.

use serde::Serialize;
use std::path::PathBuf;
use std::time::Duration;
use tauri::{AppHandle, Emitter};

#[derive(Serialize, Clone, PartialEq, Debug)]
pub struct Colors {
    bg: String,
    fg: String,
    accent: String,
    error: Option<String>,
    success: Option<String>,
    warning: Option<String>,
}

fn parse(css: &str) -> Option<Colors> {
    // The last one counts, like in GTK.
    let get = |name: &str| {
        css.lines().rev().find_map(|l| {
            let (n, v) = l.trim().strip_prefix("@define-color")?.trim().split_once(char::is_whitespace)?;
            (n == name).then(|| crate::hex_color(v.split(';').next()?)).flatten()
        })
    };
    Some(Colors {
        bg: get("window_bg_color")?,
        fg: get("window_fg_color")?,
        accent: get("accent_color").or_else(|| get("accent_bg_color"))?,
        error: get("error_color"),
        success: get("success_color"),
        warning: get("warning_color"),
    })
}

fn files() -> Vec<PathBuf> {
    let Some(dir) = std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from).filter(|p| p.is_absolute())
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config"))) else { return Vec::new() };
    ["gtk-4.0", "gtk-3.0"].map(|d| dir.join(d).join("gtk.css")).to_vec()
}

/// None: no such colours on this PC, so the theme isn't offered.
pub fn colors() -> Option<Colors> {
    files().iter().find_map(|f| parse(&std::fs::read_to_string(f).ok()?))
}

/// Looks at the files' dates once a second and reads them only when those change.
pub async fn watch(app: AppHandle) {
    let dates = || files().iter().map(|f| std::fs::metadata(f).and_then(|m| m.modified()).ok()).collect::<Vec<_>>();
    let (mut seen, mut last) = (dates(), colors());
    loop {
        tokio::time::sleep(Duration::from_secs(1)).await;
        let now = dates();
        if now == seen {
            continue;
        }
        // Being written: an empty or half file keeps the colours, and is read again next time.
        let Some(c) = colors() else { continue };
        seen = now;
        if last.as_ref() != Some(&c) {
            let _ = app.emit("matugen", &c);
            last = Some(c);
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn reads_the_gtk_colours() {
        let css = "/* x */\n@define-color accent_color #C4A7E7;\n@define-color window_bg_color #191724;\n@define-color window_fg_color #e0def4;\n@define-color error_color rgba(0, 0, 0, 0.4);\n";
        let c = super::parse(css).unwrap();
        assert_eq!((c.bg.as_str(), c.accent.as_str(), c.error), ("#191724", "#c4a7e7", None));
        assert!(super::parse("@define-color window_bg_color #191724;").is_none());
        assert!(super::parse("").is_none());
    }
}

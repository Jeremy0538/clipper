//! What Clipper asks of Hyprland (Linux): screens, the active window and which
//! screen a game is on. Read only, through `hyprctl -j`.

use serde_json::Value;

#[derive(Debug, Clone, PartialEq)]
pub struct Screen {
    pub name: String,
    pub about: String,
    pub id: i64,
    pub x: i32,
    pub y: i32,
    pub w: u32,
    pub h: u32,
    pub focused: bool,
}

fn ask(what: &str) -> Option<Value> {
    let out = std::process::Command::new("hyprctl").args(["-j", what]).output().ok()?;
    serde_json::from_slice(&out.stdout).ok()
}

pub fn screens() -> Vec<Screen> {
    ask("monitors").map(|v| parse_screens(&v)).unwrap_or_default()
}

fn parse_screens(v: &Value) -> Vec<Screen> {
    v.as_array().into_iter().flatten().filter_map(|m| Some(Screen {
        name: m["name"].as_str()?.into(),
        about: m["model"].as_str().unwrap_or_default().trim().into(),
        id: m["id"].as_i64()?,
        x: m["x"].as_i64()? as i32,
        y: m["y"].as_i64()? as i32,
        w: m["width"].as_u64()? as u32,
        h: m["height"].as_u64()? as u32,
        focused: m["focused"] == true,
    })).collect()
}

pub struct Window {
    pub pid: u32,
    pub class: String,
    pub area: i64,
}

/// The open windows; None when this isn't Hyprland.
pub fn windows() -> Option<Vec<Window>> {
    Some(ask("clients")?.as_array()?.iter().filter_map(|c| Some(Window {
        pid: c["pid"].as_u64()? as u32,
        class: c["class"].as_str().unwrap_or_default().into(),
        area: c["size"][0].as_i64().unwrap_or(0) * c["size"][1].as_i64().unwrap_or(0),
    })).collect())
}

/// Where the mouse is over one of Clipper's own windows, as parts of its width and height.
pub fn cursor_in_own() -> Option<(f64, f64)> {
    in_own(&ask("cursorpos")?, &ask("clients")?, std::process::id())
}

fn in_own(cursor: &Value, clients: &Value, pid: u32) -> Option<(f64, f64)> {
    let (x, y) = (cursor["x"].as_f64()?, cursor["y"].as_f64()?);
    clients.as_array()?.iter().filter(|c| c["pid"].as_u64() == Some(pid as u64)).find_map(|c| {
        let n = |k: &str, i: usize| c[k][i].as_f64();
        let at = ((x - n("at", 0)?) / n("size", 0)?, (y - n("at", 1)?) / n("size", 1)?);
        ((0.0..1.0).contains(&at.0) && (0.0..1.0).contains(&at.1)).then_some(at)
    })
}

/// Go to Clipper's window, also on another workspace.
pub fn focus_own() {
    let _ = std::process::Command::new("hyprctl").args(["dispatch", &format!("hl.dsp.focus({{ window = \"pid:{}\" }})", std::process::id())]).output();
}

/// The screen with the biggest window of one of these processes.
pub fn screen_of(pids: &[u32]) -> Option<String> {
    let clients = ask("clients")?;
    let id = clients.as_array()?.iter()
        .filter(|c| c["pid"].as_u64().is_some_and(|p| pids.contains(&(p as u32))))
        .max_by_key(|c| c["size"][0].as_i64().unwrap_or(0) * c["size"][1].as_i64().unwrap_or(0))?["monitor"].as_i64()?;
    screens().into_iter().find(|s| s.id == id).map(|s| s.name)
}

/// The screen to record for a choice in Settings ("primary", "focused", a name).
/// A screen picked by name that is gone gives None: never record another one instead.
pub fn pick(screens: &[Screen], choice: &str) -> Option<String> {
    let main = || screens.iter().find(|s| s.x == 0 && s.y == 0).or(screens.first());
    match choice {
        // gsr records one screen: "all" and "window" are the screen in use.
        "focused" | "window" | "all" => screens.iter().find(|s| s.focused).or_else(main),
        "" | "primary" => main(),
        name => screens.iter().find(|s| s.name == name),
    }
    .map(|s| s.name.clone())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_mouse_in_clippers_window() {
        let c = serde_json::json!([{ "pid": 7, "at": [0, 0], "size": [500, 500] }, { "pid": 9, "at": [100, 200], "size": [800, 400] }]);
        let at = |x: f64, y: f64| in_own(&serde_json::json!({ "x": x, "y": y }), &c, 9);
        assert_eq!(at(300.0, 300.0), Some((0.25, 0.25)));
        assert_eq!(at(50.0, 50.0), None);
        assert_eq!(at(900.0, 300.0), None);
    }

    #[test]
    fn picks_the_screen() {
        let s = parse_screens(&serde_json::json!([
            { "id": 1, "name": "DP-5", "model": "EDGE", "x": 440, "y": 1440, "width": 2560, "height": 720, "focused": true },
            { "id": 0, "name": "DP-1", "model": "AW", "x": 0, "y": 0, "width": 3440, "height": 1440, "focused": false }]));
        assert_eq!(pick(&s, "primary").as_deref(), Some("DP-1"));
        assert_eq!(pick(&s, "focused").as_deref(), Some("DP-5"));
        assert_eq!(pick(&s, "DP-5").as_deref(), Some("DP-5"));
        assert_eq!(pick(&s, "HDMI-A-1"), None);
        assert_eq!(pick(&[], "primary"), None);
    }
}

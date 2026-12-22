//! Linux: a program's icon, from its .desktop file.

use std::{fs, path::{Path, PathBuf}};

struct Entry {
    /// What the program may be known as: file name, window class, program, name (lower case).
    names: Vec<String>,
    icon: String,
}

fn data_dirs() -> Vec<PathBuf> {
    let home = PathBuf::from(std::env::var_os("HOME").unwrap_or_default());
    let mut out = vec![home.join(".local/share"), home.join(".local/share/flatpak/exports/share"), "/var/lib/flatpak/exports/share".into()];
    let dirs = std::env::var("XDG_DATA_DIRS").ok().filter(|d| !d.is_empty()).unwrap_or("/usr/local/share:/usr/share".into());
    for d in dirs.split(':').chain(["/usr/share"]) {
        if !out.iter().any(|o| o == Path::new(d)) {
            out.push(d.into());
        }
    }
    out
}

fn parse(stem: &str, text: &str) -> Option<Entry> {
    let main = text.split("\n[").find(|s| s.trim_start_matches('[').starts_with("Desktop Entry]"))?;
    let get = |k: &str| main.lines().find_map(|l| l.strip_prefix(k)?.trim_start().strip_prefix('=').map(|v| v.trim().to_string()));
    let program = get("Exec").and_then(|e| {
        let word = e.split_whitespace().find(|w| *w != "env" && !w.contains('='))?.trim_matches('"').to_string();
        Path::new(&word).file_name().map(|n| n.to_string_lossy().into_owned())
    });
    // Starters of many programs name none of them.
    let program = program.filter(|p| !["sh", "bash", "flatpak", "steam", "python3", "electron", "gtk-launch", "xdg-open"].contains(&p.as_str()));
    let names = [Some(stem.to_string()), stem.rsplit('.').next().map(String::from), get("StartupWMClass"), program, get("Name")];
    Some(Entry { names: names.into_iter().flatten().filter(|n| !n.is_empty()).map(|n| n.to_lowercase()).collect(), icon: get("Icon").filter(|i| !i.is_empty())? })
}

pub struct Icons(Vec<Entry>);

impl Icons {
    pub fn load() -> Self {
        let mut out = vec![];
        for d in data_dirs() {
            for e in fs::read_dir(d.join("applications")).into_iter().flatten().flatten() {
                let p = e.path();
                if p.extension().is_some_and(|x| x == "desktop") {
                    let stem = p.file_stem().unwrap_or_default().to_string_lossy();
                    out.extend(fs::read_to_string(&p).ok().and_then(|t| parse(&stem, &t)));
                }
            }
        }
        Self(out)
    }

    /// Everything the programs with one of these names are known as.
    pub fn names_with(&self, names: &[String]) -> Vec<String> {
        self.0.iter().filter(|e| e.names.iter().any(|n| names.iter().any(|m| m.eq_ignore_ascii_case(n)))).flat_map(|e| e.names.clone()).collect()
    }

    /// The icon of the first of these names (window class, program) that has one, as PNG.
    pub fn png(&self, names: &[&str]) -> Option<Vec<u8>> {
        let e = names.iter().filter(|n| !n.is_empty()).find_map(|n| {
            let n = n.to_lowercase();
            // The kernel cuts a program's name at 15 characters.
            self.0.iter().find(|e| e.names.contains(&n)).or_else(|| self.0.iter().find(|e| n.len() == 15 && e.names.iter().any(|m| m.starts_with(&n))))
        })?;
        let pic = gtk::gdk_pixbuf::Pixbuf::from_file_at_size(icon_file(&e.icon)?, 128, 128).ok()?;
        pic.save_to_bufferv("png", &[]).ok()
    }
}

/// The program's own picture (hicolor) first, then a theme's, then the loose ones.
fn icon_file(icon: &str) -> Option<PathBuf> {
    if icon.starts_with('/') {
        return Some(icon.into()).filter(|p: &PathBuf| p.is_file());
    }
    let dirs = data_dirs();
    for theme in ["hicolor", "Papirus", "breeze", "Adwaita"] {
        for size in ["256x256", "512x512", "128x128", "scalable", "96x96", "64x64", "64", "48x48"] {
            for d in &dirs {
                for ext in ["png", "svg"] {
                    let p = d.join("icons").join(theme).join(size).join("apps").join(format!("{icon}.{ext}"));
                    if p.is_file() {
                        return Some(p);
                    }
                }
            }
        }
    }
    dirs.iter().flat_map(|d| ["png", "svg"].map(|x| d.join("pixmaps").join(format!("{icon}.{x}")))).find(|p| p.is_file())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn desktop_entries() {
        let e = parse("dev.vencord.Vesktop", "[Desktop Entry]\nName=Vesktop\nExec=env A=1 /usr/bin/vesktop %U\nIcon=vesktop\n[Desktop Action x]\nIcon=no\n").unwrap();
        assert_eq!(e.icon, "vesktop");
        assert_eq!(e.names, ["dev.vencord.vesktop", "vesktop", "vesktop", "vesktop"]);
        let e = parse("game", "[Desktop Entry]\nName=A Game\nExec=steam steam://rungameid/1\nIcon=steam_icon_1\n").unwrap();
        assert!(!e.names.contains(&"steam".to_string()));
        assert!(parse("x", "[Desktop Entry]\nName=X\n").is_none());
    }
}

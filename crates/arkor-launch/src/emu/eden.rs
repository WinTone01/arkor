//! Eden (Switch): its updates and DLC load from "external content" folders without being
//! installed to its NAND. Arkor adds the folder of the game it starts to that list, so
//! the update and DLC files beside a game work with nothing to set up.

use std::path::{Path, PathBuf};

const SECTION: &str = "[UI]";
const KEY: &str = "Paths\\external_content_dirs\\";

/// Eden's settings file.
pub fn config_file() -> PathBuf {
    ::dirs::config_dir()
        .unwrap_or_default()
        .join("eden")
        .join("qt-config.ini")
}

/// The game folders the user added in Eden (its own NAND and SD card left out).
pub fn game_dirs(ini: &Path) -> Vec<PathBuf> {
    let text = std::fs::read_to_string(ini).unwrap_or_default();
    let mut in_ui = false;
    let mut out = Vec::new();
    for line in text.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            in_ui = line == SECTION;
            continue;
        }
        let Some(rest) = line.strip_prefix("Paths\\gamedirs\\").filter(|_| in_ui) else {
            continue;
        };
        let Some((key, value)) = rest.split_once('=') else {
            continue;
        };
        let value = value.trim();
        if key.ends_with("\\path")
            && !key.contains("\\default")
            && value.starts_with('/')
            && !out.iter().any(|p: &PathBuf| p == Path::new(value))
        {
            out.push(PathBuf::from(value));
        }
    }
    out
}

/// Adds `dir` to the external content folders in Eden's settings file `ini` (created if
/// there is none). True when it was added; false when it was there already.
pub fn add_content_dir(ini: &Path, dir: &Path) -> anyhow::Result<bool> {
    let text = std::fs::read_to_string(ini).unwrap_or_default();
    let Some(new) = with_content_dir(&text, &dir.display().to_string()) else {
        return Ok(false);
    };
    if let Some(parent) = ini.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(ini, new)?;
    Ok(true)
}

/// `text` (Eden's settings) with `dir` among the external content folders, or `None` when
/// it is there already. Eden keeps the list in its `[UI]` section as
/// `Paths\external_content_dirs\size=n` and `Paths\external_content_dirs\1\path=…`.
fn with_content_dir(text: &str, dir: &str) -> Option<String> {
    let mut lines: Vec<String> = text.lines().map(str::to_string).collect();
    let start = lines.iter().position(|l| l.trim() == SECTION);
    let Some(start) = start else {
        if !lines.is_empty() && !lines.last().is_some_and(|l| l.trim().is_empty()) {
            lines.push(String::new());
        }
        lines.push(SECTION.to_string());
        lines.push(format!("{KEY}1\\path={dir}"));
        lines.push(format!("{KEY}size=1"));
        return Some(lines.join("\n") + "\n");
    };
    let end = lines[start + 1..]
        .iter()
        .position(|l| l.trim_start().starts_with('['))
        .map_or(lines.len(), |i| start + 1 + i);
    let mut size = 0usize;
    let mut size_line = None;
    for (i, line) in lines.iter().enumerate().take(end).skip(start + 1) {
        let Some(rest) = line.strip_prefix(KEY) else {
            continue;
        };
        let Some((key, value)) = rest.split_once('=') else {
            continue;
        };
        if key == "size" {
            size = value.trim().parse().unwrap_or(0);
            size_line = Some(i);
        } else if key.ends_with("\\path") && value.trim() == dir {
            return None;
        }
    }
    let n = size + 1;
    let entry = format!("{KEY}{n}\\path={dir}");
    let size_text = format!("{KEY}size={n}");
    match size_line {
        Some(i) => {
            lines[i] = size_text;
            lines.insert(i, entry);
        }
        None => {
            lines.insert(end, size_text);
            lines.insert(end, entry);
        }
    }
    Some(lines.join("\n") + "\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_game_folders_added_in_eden() {
        let dir = tempfile::tempdir().unwrap();
        let ini = dir.path().join("qt-config.ini");
        std::fs::write(
            &ini,
            "[UI]\nPaths\\gamedirs\\size=2\nPaths\\gamedirs\\1\\path=SDMC\nPaths\\gamedirs\\1\\deep_scan=false\n[Core]\nx=1\n[UI]\nPaths\\gamedirs\\2\\path=/home/me/Downloads/Zelda\nPaths\\gamedirs\\2\\expanded\\default=true\n",
        )
        .unwrap();
        assert_eq!(game_dirs(&ini), [PathBuf::from("/home/me/Downloads/Zelda")]);
        assert!(game_dirs(&dir.path().join("none.ini")).is_empty());
    }

    #[test]
    fn adds_the_folder_once_to_eden_settings() {
        let dir = tempfile::tempdir().unwrap();
        let ini = dir.path().join("eden/qt-config.ini");
        // No settings yet.
        assert!(add_content_dir(&ini, Path::new("/roms/switch")).unwrap());
        assert_eq!(
            std::fs::read_to_string(&ini).unwrap(),
            "[UI]\nPaths\\external_content_dirs\\1\\path=/roms/switch\nPaths\\external_content_dirs\\size=1\n"
        );
        assert!(!add_content_dir(&ini, Path::new("/roms/switch")).unwrap());

        // Eden's own file: the list grows inside its section, the rest stays.
        let eden = "[UI]\ntheme=dark\nPaths\\external_content_dirs\\1\\path=/a\nPaths\\external_content_dirs\\size=1\n\n[Core]\nuse_multi_core=true\n";
        std::fs::write(&ini, eden).unwrap();
        assert!(add_content_dir(&ini, Path::new("/b")).unwrap());
        assert_eq!(
            std::fs::read_to_string(&ini).unwrap(),
            "[UI]\ntheme=dark\nPaths\\external_content_dirs\\1\\path=/a\nPaths\\external_content_dirs\\2\\path=/b\nPaths\\external_content_dirs\\size=2\n\n[Core]\nuse_multi_core=true\n"
        );

        // A section without the list.
        let eden = "[UI]\ntheme=dark\n[Core]\nuse_multi_core=true\n";
        assert_eq!(
            with_content_dir(eden, "/c").unwrap(),
            "[UI]\ntheme=dark\nPaths\\external_content_dirs\\1\\path=/c\nPaths\\external_content_dirs\\size=1\n[Core]\nuse_multi_core=true\n"
        );
    }
}

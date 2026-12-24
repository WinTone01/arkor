//! What games take on each disk, and the leftovers that can go: prefixes of games no longer
//! in the library, the installers Arkor kept, sandbox folders of removed games. Read only;
//! deleting is asked for one leftover at a time.

use std::path::{Path, PathBuf};

use arkor_core::Global;
use arkor_core::library::{GameKind, Library, LibraryGame};

/// A disk: where it is mounted, its size and what is free (bytes).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Disk {
    pub mount: PathBuf,
    pub size: u64,
    pub free: u64,
}

/// The disks that hold the home folder and the games (from `df`).
pub fn disks(paths: &[PathBuf]) -> Vec<Disk> {
    let mut out: Vec<Disk> = Vec::new();
    for p in paths.iter().filter(|p| p.exists()) {
        let Ok(o) = std::process::Command::new("df")
            .args(["-B1", "--output=target,size,avail"])
            .arg(p)
            .output()
        else {
            continue;
        };
        let text = String::from_utf8_lossy(&o.stdout);
        if let Some(line) = text.lines().nth(1) {
            let parts: Vec<&str> = line.split_whitespace().collect();
            if parts.len() >= 3 {
                let n = parts.len();
                let disk = Disk {
                    mount: PathBuf::from(parts[..n - 2].join(" ")),
                    size: parts[n - 2].parse().unwrap_or(0),
                    free: parts[n - 1].parse().unwrap_or(0),
                };
                if !out.iter().any(|d| d.mount == disk.mount) {
                    out.push(disk);
                }
            }
        }
    }
    out
}

/// The disk `path` is on: of the mounts it lies under, the nearest.
pub fn disk_of<'a>(disks: &'a [Disk], path: &Path) -> Option<&'a Disk> {
    disks
        .iter()
        .filter(|d| path.starts_with(&d.mount))
        .max_by_key(|d| d.mount.components().count())
}

/// Bytes under `path` (links not followed).
pub fn size_of(path: &Path) -> u64 {
    size_without(path, &[])
}

/// Bytes under `path`, leaving out the folders `not`.
fn size_without(path: &Path, not: &[PathBuf]) -> u64 {
    let Ok(meta) = std::fs::symlink_metadata(path) else {
        return 0;
    };
    if !meta.is_dir() {
        return meta.len();
    }
    let mut total = 0;
    let mut stack = vec![path.to_path_buf()];
    while let Some(dir) = stack.pop() {
        for e in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
            let Ok(m) = e.metadata() else { continue };
            if m.is_dir() && !e.file_type().is_ok_and(|t| t.is_symlink()) {
                let sub = e.path();
                if !not.contains(&sub) {
                    stack.push(sub);
                }
            } else if m.is_file() {
                total += m.len();
            }
        }
    }
    total
}

/// Folders that hold many things: never one game's own.
pub fn is_shared(dir: &Path) -> bool {
    let name = dir
        .file_name()
        .map(|n| n.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    dir.components().count() <= 3
        || [
            "desktop",
            "documents",
            "downloads",
            "games",
            "common",
            "drive_c",
            "program files",
            "program files (x86)",
        ]
        .contains(&name.as_str())
        || [
            dirs::home_dir(),
            dirs::desktop_dir(),
            dirs::document_dir(),
            dirs::download_dir(),
        ]
        .iter()
        .flatten()
        .any(|d| d == dir)
}

/// The folder `game` is in: its own, not the one its program or shortcut happens to lie in.
/// Reads files (a prefix's registry for Ubisoft's shortcuts).
pub fn game_folder(game: &LibraryGame, prefixes_dir: &Path) -> Option<PathBuf> {
    if game.exe.as_os_str().is_empty() {
        return None;
    }
    match &game.kind {
        GameKind::Steam { appid } => {
            arkor_stores::steam::app_dir(appid).or_else(|| Some(game.exe.clone()))
        }
        GameKind::Epic { .. } | GameKind::Amazon { .. } => Some(game.exe.clone()),
        GameKind::Emulated { .. } if game.exe.is_dir() => Some(game.exe.clone()),
        GameKind::Emulated { .. } => game.exe.parent().map(Path::to_path_buf),
        GameKind::Windows | GameKind::Linux => {
            let shortcut = game
                .exe
                .extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("url") || e.eq_ignore_ascii_case("lnk"));
            if shortcut {
                let prefix = game.effective_prefix(prefixes_dir);
                match arkor_stores::clients::shortcut_target(&prefix, &game.exe) {
                    Some(dir) if dir.is_dir() => return Some(dir),
                    Some(exe) => return Some(crate::mods::link::game_root(&exe)),
                    None => {}
                }
            }
            Some(crate::mods::link::game_root(&game.exe))
        }
    }
}

/// What `game` takes: its folder without the games of `others` in it, or only its own files
/// when the folder holds other things too (a ROM folder, the desktop).
pub fn game_size(game: &LibraryGame, others: &[LibraryGame], prefixes_dir: &Path) -> u64 {
    if matches!(game.kind, GameKind::Emulated { .. }) && !game.exe.is_dir() {
        return rom_files(&game.exe).iter().map(|f| size_of(f)).sum();
    }
    let Some(dir) = game_folder(game, prefixes_dir) else {
        return 0;
    };
    if is_shared(&dir) {
        return size_of(&game.exe);
    }
    let inside: Vec<PathBuf> = others
        .iter()
        .filter(|o| o.id != game.id)
        .filter_map(|o| game_folder(o, prefixes_dir))
        .filter(|d| *d != dir && d.starts_with(&dir))
        .collect();
    size_without(&dir, &inside)
}

/// The Switch title id in a file's name (`Game [01007EF00011E000][v0].nsp`), as a number.
pub(crate) fn switch_title(file: &Path) -> Option<u64> {
    let name = file.file_name()?.to_str()?;
    name.split('[')
        .filter_map(|p| p.split_once(']'))
        .map(|(id, _)| id)
        .find(|id| id.len() == 16 && id.starts_with("01"))
        .and_then(|id| u64::from_str_radix(id, 16).ok())
}

/// The game an id belongs to: updates and DLC count up from the game's own id.
pub(crate) fn switch_base(id: u64) -> u64 {
    id & !0x1fff
}

/// The files of a game an emulator plays: the ROM, and beside it the tracks of its disc
/// (`Game.cue` and `Game (Track 1).bin`) or a Switch game's updates and DLC.
fn rom_files(rom: &Path) -> Vec<PathBuf> {
    let title = switch_title(rom).map(switch_base);
    let disc = rom
        .extension()
        .is_some_and(|e| ["cue", "gdi", "m3u", "ccd"].iter().any(|d| e.eq_ignore_ascii_case(d)));
    let stem = rom
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    let mut out = vec![rom.to_path_buf()];
    if title.is_none() && !disc {
        return out;
    }
    for e in rom
        .parent()
        .and_then(|d| std::fs::read_dir(d).ok())
        .into_iter()
        .flatten()
        .flatten()
    {
        let path = e.path();
        let mine = match title {
            Some(t) => switch_title(&path).map(switch_base) == Some(t),
            None => e.file_name().to_string_lossy().starts_with(&stem),
        };
        if mine && path != rom && path.is_file() {
            out.push(path);
        }
    }
    out
}

/// Each library game's folder and size, biggest first.
pub fn game_sizes() -> Vec<(String, PathBuf, u64)> {
    let (Ok(lib), Ok(global)) = (Library::load(), Global::load_or_import()) else {
        return Vec::new();
    };
    let prefixes = global.prefixes_dir();
    let mut out: Vec<(String, PathBuf, u64)> = lib
        .games
        .iter()
        .filter_map(|g| {
            let dir = game_folder(g, &prefixes)?;
            Some((g.name.clone(), dir, game_size(g, &lib.games, &prefixes)))
        })
        .filter(|(_, _, s)| *s > 0)
        .collect();
    out.sort_by_key(|g| std::cmp::Reverse(g.2));
    out
}

/// Something that can be deleted: what it is, where, how big.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Leftover {
    /// `prefix`, `installers`, `sandbox`.
    pub kind: &'static str,
    pub path: PathBuf,
    pub bytes: u64,
}

/// Leftovers in Arkor's own folders.
pub fn leftovers() -> Vec<Leftover> {
    let (Ok(lib), Ok(global)) = (Library::load(), Global::load_or_import()) else {
        return Vec::new();
    };
    let prefixes_dir = global.prefixes_dir();
    let used: Vec<PathBuf> = lib
        .games
        .iter()
        .map(|g| g.effective_prefix(&prefixes_dir))
        .collect();
    let mut out = Vec::new();
    // Prefixes Arkor made for games that are gone.
    for e in std::fs::read_dir(&prefixes_dir)
        .into_iter()
        .flatten()
        .flatten()
    {
        let p = e.path();
        if p.join("drive_c").is_dir() && !used.contains(&p) {
            out.push(Leftover {
                kind: "prefix",
                bytes: size_of(&p),
                path: p,
            });
        }
    }
    // Installers of store launchers, kept after they ran.
    if let Some(dir) = dirs::cache_dir().map(|c| c.join("arkor/installers"))
        && dir.is_dir()
    {
        let bytes = size_of(&dir);
        if bytes > 0 {
            out.push(Leftover {
                kind: "installers",
                path: dir,
                bytes,
            });
        }
    }
    // Sandbox folders of games no longer in the library.
    let stems: Vec<String> = lib.games.iter().map(|g| g.game_id().file_stem()).collect();
    if let Some(dir) = dirs::data_dir().map(|d| d.join("arkor/sandbox")) {
        for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            if !stems.contains(&name) {
                out.push(Leftover {
                    kind: "sandbox",
                    bytes: size_of(&e.path()),
                    path: e.path(),
                });
            }
        }
    }
    out.sort_by_key(|l| std::cmp::Reverse(l.bytes));
    out
}

/// Deletes a leftover, only inside the folders `leftovers` looks in.
pub fn remove(l: &Leftover) -> anyhow::Result<()> {
    let global = Global::load_or_import()?;
    let allowed = [
        Some(global.prefixes_dir()),
        dirs::cache_dir().map(|c| c.join("arkor")),
        dirs::data_dir().map(|d| d.join("arkor/sandbox")),
    ];
    anyhow::ensure!(
        allowed
            .iter()
            .flatten()
            .any(|a| l.path.starts_with(a) && l.path != *a),
        "{} is not one of Arkor's folders",
        l.path.display()
    );
    std::fs::remove_dir_all(&l.path)?;
    Ok(())
}

/// "12.4 GB", "830 MB".
pub fn human(bytes: u64) -> String {
    let b = bytes as f64;
    if b >= 1e12 {
        format!("{:.1} TB", b / 1e12)
    } else if b >= 1e9 {
        format!("{:.1} GB", b / 1e9)
    } else if b >= 1e6 {
        format!("{:.0} MB", b / 1e6)
    } else {
        format!("{:.0} KB", b / 1e3)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_folders_without_following_links() {
        let tmp = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(tmp.path().join("a/b")).unwrap();
        std::fs::write(tmp.path().join("a/b/f"), vec![0u8; 1000]).unwrap();
        std::fs::write(tmp.path().join("a/g"), vec![0u8; 24]).unwrap();
        std::os::unix::fs::symlink("/usr", tmp.path().join("a/link")).unwrap();
        assert_eq!(size_of(&tmp.path().join("a")), 1024);
        assert_eq!(human(12_400_000_000), "12.4 GB");
        assert_eq!(human(830_000_000), "830 MB");
    }

    /// Measures the real library (nothing is written).
    #[test]
    #[ignore]
    fn measures_this_computers_games() {
        for (name, dir, bytes) in game_sizes() {
            println!("{:>9}  {name}  {}", human(bytes), dir.display());
        }
    }

    fn game(id: &str, kind: GameKind, exe: PathBuf) -> LibraryGame {
        let mut lib = Library::default();
        let mut new = arkor_core::library::NewGame::windows(id, exe);
        new.kind = kind;
        lib.add(new);
        lib.games.remove(0)
    }

    fn file(path: PathBuf, size: usize) -> PathBuf {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, vec![0u8; size]).unwrap();
        path
    }

    #[test]
    fn a_path_is_on_the_nearest_mount() {
        let disk = |m: &str| Disk {
            mount: m.into(),
            size: 1,
            free: 1,
        };
        let disks = [disk("/"), disk("/home"), disk("/run/media/me/Games")];
        let of = |p: &str| disk_of(&disks, Path::new(p)).unwrap().mount.clone();
        assert_eq!(of("/run/media/me/Games/Owl"), Path::new("/run/media/me/Games"));
        assert_eq!(of("/home/me/Games"), Path::new("/home"));
        assert_eq!(of("/opt/x"), Path::new("/"));
    }

    #[test]
    fn a_ubisoft_shortcut_is_measured_where_the_game_is() {
        let tmp = tempfile::tempdir().unwrap();
        let prefix = tmp.path().join("Ubisoft");
        let ubi = prefix.join("drive_c/Program Files (x86)/Ubisoft/Launcher");
        file(ubi.join("games/Far Cry 5/bin/FarCry5.exe"), 5000);
        file(ubi.join("games/Far Cry 6/bin/FarCry6.exe"), 6000);
        file(ubi.join("UbisoftConnect.exe"), 70);
        let desktop = prefix.join("drive_c/users/steamuser/Desktop");
        let reg = |id: &str, name: &str| {
            format!(
                "[Software\\\\Wow6432Node\\\\Ubisoft\\\\Launcher\\\\Installs\\\\{id}] 1\n\"InstallDir\"=\"C:/Program Files (x86)/Ubisoft/Launcher/games/{name}/\"\n\n"
            )
        };
        std::fs::write(
            prefix.join("system.reg"),
            reg("1803", "Far Cry 5") + &reg("5266", "Far Cry 6"),
        )
        .unwrap();
        let url = |name: &str, id: &str| {
            let p = file(desktop.join(name), 0);
            std::fs::write(&p, format!("[InternetShortcut]\nURL=uplay://launch/{id}/0")).unwrap();
            p
        };
        let five = game("five", GameKind::Windows, url("Far Cry 5.url", "1803"));
        let six = game("six", GameKind::Windows, url("Far Cry 6.url", "5266"));
        let lnk = file(desktop.join("Ubisoft Connect.lnk"), 0);
        std::fs::write(
            &lnk,
            b"L\0\x01#C:\\\0\0\x01C:\\Program Files (x86)\\Ubisoft\\Launcher\\UbisoftConnect.exe\0rest",
        )
        .unwrap();
        let launcher = game("launcher", GameKind::Windows, lnk);
        let all = [five.clone(), six.clone(), launcher.clone()];
        assert_eq!(game_size(&five, &all, tmp.path()), 5000);
        assert_eq!(game_size(&six, &all, tmp.path()), 6000);
        // The launcher without the games in its folder.
        assert_eq!(game_size(&launcher, &all, tmp.path()), 70);
    }

    #[test]
    fn a_program_in_a_part_of_the_game_counts_the_whole_game() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("drive_c/users/me/Desktop/Hades II");
        file(dir.join("Content/pack.bin"), 9000);
        let exe = file(dir.join("Ship/Hades2.exe"), 100);
        let g = game("hades", GameKind::Windows, exe);
        assert_eq!(game_folder(&g, tmp.path()).unwrap(), dir);
        assert_eq!(game_size(&g, &[], tmp.path()), 9100);
        // A lone program on the desktop is not the whole desktop.
        let lone = file(tmp.path().join("drive_c/users/me/Desktop/tool.exe"), 7);
        let g = game("tool", GameKind::Windows, lone);
        assert_eq!(game_size(&g, &[], tmp.path()), 7);
    }

    #[test]
    fn a_rom_counts_its_own_files() {
        let tmp = tempfile::tempdir().unwrap();
        let roms = tmp.path().join("a/b/roms");
        let kind = || GameKind::Emulated {
            system: "switch".into(),
            emulator: None,
        };
        let rom = file(roms.join("Zelda [01007EF00011E000][v0].nsp"), 1000);
        file(roms.join("Zelda [01007EF00011E800][v786432].nsp"), 200);
        file(roms.join("Zelda [DLC 1] [01007EF00011F001][v1].nsp"), 30);
        file(roms.join("Mario [0100000000010000][v0].nsp"), 5000);
        assert_eq!(game_size(&game("z", kind(), rom), &[], tmp.path()), 1230);
        let cue = file(roms.join("Crash.cue"), 1);
        file(roms.join("Crash (Track 1).bin"), 600);
        assert_eq!(game_size(&game("c", kind(), cue), &[], tmp.path()), 601);
    }
}

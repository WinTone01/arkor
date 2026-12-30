//! Running a game it is better not to trust in a sandbox (bubblewrap): no network, no home
//! folder and no other disks. Inside, `$HOME` is a private folder of the game
//! (`~/.local/share/arkor/sandbox/<game>`, kept between runs, so its saves and caches stay);
//! only what the launch needs from the real home shows through: the folders named on the
//! command line and in the launch's variables (the prefix, the game, Proton, Arkor's own
//! files), umu's runtime, the user's Vulkan layers (frame generation and the like; read only),
//! and the display and sound sockets. The session bus is cut off.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use anyhow::Context;
use arkor_core::GameId;

/// The private home folder of a game's sandbox.
pub fn home_of(id: &GameId) -> anyhow::Result<PathBuf> {
    Ok(dirs::data_dir()
        .context("no data folder")?
        .join("arkor/sandbox")
        .join(id.file_stem()))
}

/// Where other disks are mounted; hidden like the home folder.
const DISKS: [&str; 3] = ["/run/media", "/media", "/mnt"];

/// The folder to show for a program: its own, or the game's when the program is further down
/// in it (`<Game>/<Project>/Binaries/Win64`, `<Game>/bin/x64`). Never one right under
/// `top`, such as `~/Downloads`: more than the game is in there.
fn program_folder(file: &Path, top: &Path) -> Option<PathBuf> {
    let own = file.parent()?;
    let name = |p: &Path| {
        p.file_name()
            .map(|n| n.to_string_lossy().to_lowercase())
            .unwrap_or_default()
    };
    let mut dir = own;
    let mut unreal = false;
    while ["binaries", "bin", "bin64", "bin32", "win64", "win32", "x64", "x86"]
        .contains(&name(dir).as_str())
    {
        unreal |= name(dir) == "binaries";
        dir = dir.parent()?;
    }
    // Unreal's engine folder is beside the project's.
    if unreal
        && let Some(up) = dir.parent()
        && up.join("Engine").is_dir()
    {
        dir = up;
    }
    let small = dir.starts_with(top) && dir != top && dir.parent() != Some(top);
    Some(if small { dir } else { own }.to_path_buf())
}

/// The user's own Vulkan layers: the folders of their descriptions and the libraries those
/// name. The loader finds them under the home folder, which the sandbox hides; without them
/// frame generation (lsfg-vk, MAKO…) would silently not be there.
fn vulkan_layers(data: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    for kind in ["implicit_layer.d", "explicit_layer.d"] {
        let dir = data.join("vulkan").join(kind);
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for e in entries.flatten() {
            let library = std::fs::read_to_string(e.path())
                .ok()
                .and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok())
                .and_then(|j| {
                    let one = j["layer"]["library_path"].as_str();
                    one.or_else(|| j["layers"][0]["library_path"].as_str())
                        .map(str::to_string)
                });
            // A bare name is one of the system's libraries.
            if let Some(library) = library.filter(|l| l.contains('/'))
                && let Ok(file) = std::fs::canonicalize(dir.join(library))
                && file.is_file()
                && !out.contains(&file)
            {
                out.push(file);
            }
        }
        out.push(dir);
    }
    out.sort();
    out
}

/// Folders of the hidden places (`hidden`: the home folder and other disks) a launch needs:
/// those of the absolute paths in `argv` and `env` (a file gives its folder), and umu's.
/// Never a hidden place itself: of a file right in one, only the file.
fn needed(
    argv: &[String],
    env: &BTreeMap<String, String>,
    home: &Path,
    hidden: &[PathBuf],
) -> Vec<PathBuf> {
    let top_of = |p: &Path| hidden.iter().find(|h| p.starts_with(h));
    let skip_vars = [
        "PATH",
        "LD_LIBRARY_PATH",
        "XDG_DATA_DIRS",
        "XDG_CONFIG_DIRS",
        "HOME",
    ];
    let mut candidates: Vec<PathBuf> = argv
        .iter()
        .filter(|a| a.starts_with('/'))
        .map(PathBuf::from)
        .map(|p| match top_of(&p) {
            Some(top) if p.is_file() => match program_folder(&p, top) {
                Some(dir) if dir != *top => dir,
                _ => p,
            },
            _ => p,
        })
        .collect();
    for (k, v) in env {
        if skip_vars.contains(&k.as_str()) {
            continue;
        }
        candidates.extend(
            v.split(':')
                .filter(|p| p.starts_with('/'))
                .map(PathBuf::from),
        );
    }
    candidates.push(home.join(".local/share/umu"));
    candidates.push(home.join(".local/share/Steam/compatibilitytools.d"));
    let mut out: Vec<PathBuf> = Vec::new();
    for c in candidates {
        let Some(top) = top_of(&c) else { continue };
        let dir = if c.is_dir() {
            c.clone()
        } else if c.exists() {
            match c.parent() {
                Some(p) if p != top => p.to_path_buf(),
                _ => c.clone(),
            }
        } else {
            continue;
        };
        if dir == *top {
            continue;
        }
        // Not when an outer folder is already there.
        if out.iter().any(|o| dir.starts_with(o)) {
            continue;
        }
        out.retain(|o| !o.starts_with(&dir));
        out.push(dir);
    }
    out.sort();
    out
}

/// `argv` started in the game's sandbox. What `read_only` holds can be read there, not
/// changed.
pub fn wrap(
    id: &GameId,
    argv: Vec<String>,
    env: &BTreeMap<String, String>,
    network: bool,
    read_only: Option<&Path>,
) -> anyhow::Result<Vec<String>> {
    let bwrap = crate::start::find_in_path("bwrap")
        .context("the sandbox needs bubblewrap (the bwrap program); install it")?;
    let home = dirs::home_dir().context("no home folder")?;
    let private = home_of(id)?;
    std::fs::create_dir_all(&private)?;
    let s = |p: &Path| p.display().to_string();
    let mut a: Vec<String> = vec![s(&bwrap), "--die-with-parent".into()];
    if !network {
        a.push("--unshare-net".into());
    }
    a.extend(["--dev-bind", "/", "/"].map(String::from));
    // A private /tmp, with the X11 sockets still there.
    a.extend(
        [
            "--tmpfs",
            "/tmp",
            "--ro-bind-try",
            "/tmp/.X11-unix",
            "/tmp/.X11-unix",
        ]
        .map(String::from),
    );
    let mut hidden = vec![home.clone()];
    for disk in DISKS.map(PathBuf::from) {
        if disk.is_dir() && !home.starts_with(&disk) {
            a.extend(["--tmpfs".into(), s(&disk)]);
            hidden.push(disk);
        }
    }
    a.extend(["--bind".into(), s(&private), s(&home)]);
    // A store's client starts Arkor with the prefix and Proton in its variables.
    let mut env = env.clone();
    for key in ["WINEPREFIX", "PROTONPATH"] {
        if let Ok(v) = std::env::var(key) {
            env.entry(key.into()).or_insert(v);
        }
    }
    // The layers first: a folder the game may write to stays writable.
    if let Some(data) = dirs::data_dir() {
        for path in vulkan_layers(&data) {
            if hidden.iter().any(|h| path.starts_with(h)) {
                a.extend(["--ro-bind".into(), s(&path), s(&path)]);
            }
        }
    }
    for dir in needed(&argv, &env, &home, &hidden) {
        let how = match read_only {
            Some(ro) if dir.starts_with(ro) => "--ro-bind",
            _ => "--bind",
        };
        a.extend([how.into(), s(&dir), s(&dir)]);
    }
    // The session bus lets a program start others outside; it is cut off.
    if let Some(run) = dirs::runtime_dir() {
        let bus = run.join("bus");
        if bus.exists() {
            a.extend(["--ro-bind".into(), "/dev/null".into(), s(&bus)]);
        }
    }
    a.extend(["--unsetenv", "DBUS_SESSION_BUS_ADDRESS"].map(String::from));
    if !network {
        // umu would look for runtime updates first and wait for the network.
        a.extend(["--setenv", "UMU_RUNTIME_UPDATE", "0"].map(String::from));
    }
    a.push("--".into());
    a.extend(argv);
    Ok(a)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shows_only_the_folders_the_launch_names() {
        let tmp = tempfile::tempdir().unwrap();
        let home = tmp.path();
        let prefix = home.join("Games/Arkor/Prefixes/game");
        let game = home.join("Games/Game");
        let proton = home.join(".local/share/Steam/compatibilitytools.d/GE-Proton");
        for d in [&prefix, &game, &proton] {
            std::fs::create_dir_all(d).unwrap();
        }
        std::fs::write(game.join("game.exe"), "").unwrap();
        let argv = vec![
            "/usr/bin/umu-run".to_string(),
            game.join("game.exe").display().to_string(),
        ];
        let env: BTreeMap<String, String> = [
            ("WINEPREFIX".to_string(), prefix.display().to_string()),
            ("PROTONPATH".to_string(), proton.display().to_string()),
            ("HOME".to_string(), home.display().to_string()),
            ("PATH".to_string(), home.join("bin").display().to_string()),
        ]
        .into();
        let dirs = needed(&argv, &env, home, &[home.to_path_buf()]);
        assert!(dirs.contains(&prefix) && dirs.contains(&game));
        assert!(
            dirs.contains(&home.join(".local/share/Steam/compatibilitytools.d")),
            "Proton's folder is inside compatibilitytools.d, shown once"
        );
        assert!(!dirs.contains(&home.to_path_buf()), "never the whole home");
        assert!(
            !dirs.iter().any(|d| d.ends_with("bin")),
            "PATH is not followed"
        );
    }

    #[test]
    fn shows_the_whole_game_but_not_what_is_beside_it() {
        let tmp = tempfile::tempdir().unwrap();
        let home = tmp.path();
        let file = |p: &str| {
            let p = home.join(p);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(&p, "").unwrap();
            p
        };
        let shown = |p: &Path| {
            let argv = [p.display().to_string()];
            needed(&argv, &BTreeMap::new(), home, &[home.to_path_buf()])
        };
        let unreal = file("Games/Robo/Robo/Binaries/Win64/Robo.exe");
        std::fs::create_dir_all(home.join("Games/Robo/Engine")).unwrap();
        assert_eq!(shown(&unreal), [home.join("Games/Robo")]);
        let bin = file("Games/Cyber/bin/x64/Cyber.exe");
        assert_eq!(shown(&bin), [home.join("Games/Cyber")]);
        // `Downloads` holds more than the game.
        let loose = file("Downloads/x64/Game.exe");
        assert_eq!(shown(&loose), [home.join("Downloads/x64")]);
        // Right in the home folder: only the file.
        let setup = file("setup.exe");
        assert_eq!(shown(&setup), [setup.clone()]);
    }

    #[test]
    fn finds_the_users_vulkan_layers_and_their_libraries() {
        let tmp = tempfile::tempdir().unwrap();
        let home = tmp.path().canonicalize().unwrap();
        let data = home.join(".local/share");
        let layers = data.join("vulkan/implicit_layer.d");
        std::fs::create_dir_all(&layers).unwrap();
        std::fs::create_dir_all(home.join(".local/lib")).unwrap();
        let library = home.join(".local/lib/liblsfg-vk-layer.so");
        std::fs::write(&library, "").unwrap();
        for (name, path) in [
            ("lsfg", "../../../lib/liblsfg-vk-layer.so"),
            ("gone", "/nowhere/lib.so"),
            ("system", "libsystem.so"),
        ] {
            std::fs::write(
                layers.join(format!("{name}.json")),
                format!(r#"{{"layer": {{"library_path": "{path}"}}}}"#),
            )
            .unwrap();
        }
        std::fs::write(layers.join("broken.json"), "{").unwrap();
        assert_eq!(vulkan_layers(&data), [library, layers]);
    }
}

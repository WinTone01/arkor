//! Running a game it is better not to trust in a sandbox (bubblewrap): no network, no home
//! folder and no other disks. Inside, `$HOME` is a private folder of the game
//! (`~/.local/share/arkor/sandbox/<game>`, kept between runs, so its saves and caches stay);
//! only what the launch needs from the real home shows through: the folders named on the
//! command line and in the launch's variables (the prefix, the game, Proton, Arkor's own
//! files), umu's runtime, the user's Vulkan layers (frame generation and the like; read only),
//! and the display and sound sockets. The session bus is cut off. The user can show it more
//! folders, but none that hold logins or decide what runs (see `shareable`).
//!
//! The isolation goes further than hiding files. The game runs in its own process and
//! host-name namespaces (and, without an X11 display, a shared memory one, see `own_memory`),
//! so it cannot see or signal anything Arkor or the rest of the session is running. The root is built up read-only from the system folders a game needs
//! rather than the whole `/`, and only the graphics, sound and controller devices are shared.
//! The shared umu and Proton folders are shown so that a write cannot escape to other games:
//! Proton read-only, umu through a throwaway overlay. Arkor's own folder (store logins, save
//! backups) stays hidden but for the files a launch names. Finally the environment is rebuilt from
//! an allow-list, so Arkor's own variables (tokens, keys) never leak into an untrusted game.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use anyhow::Context;
use arkor_core::GameId;
use arkor_core::profile::{Sandbox, SharedFolder};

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
    while [
        "binaries", "bin", "bin64", "bin32", "win64", "win32", "x64", "x86",
    ]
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

/// What the sandbox has of its own or shows anyway (see `system_root`).
const SYSTEM: [&str; 14] = [
    "/usr", "/etc", "/opt", "/sys", "/proc", "/dev", "/tmp", "/run", "/var", "/bin", "/sbin",
    "/lib", "/lib64", "/lib32",
];

/// The place `path` is in: one of `hidden`, or the folder at the root it is under (`/games`,
/// `/data`), which the sandbox does not have either. `None` for the system's own folders.
fn place_of(path: &Path, hidden: &[PathBuf]) -> Option<PathBuf> {
    if let Some(top) = hidden.iter().find(|h| path.starts_with(h)) {
        return Some(top.clone());
    }
    if SYSTEM.iter().any(|s| path.starts_with(s)) {
        return None;
    }
    let first = path.components().nth(1)?;
    Some(Path::new("/").join(first))
}

/// Why a folder cannot be shown to a sandboxed game.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refused {
    /// It is not there, or no folder.
    Gone,
    /// The home folder, a whole root of disks or one of the system's.
    TooMuch,
    /// It holds (or is in) logins, keys, or files that decide what runs outside the sandbox.
    Private,
}

/// Folders of the home folder that are never shown, nor what is around or in them.
const PRIVATE: [&str; 38] = [
    ".ssh",
    ".gnupg",
    ".pki",
    ".aws",
    ".azure",
    ".kube",
    ".docker",
    ".password-store",
    ".mozilla",
    ".librewolf",
    ".waterfox",
    ".floorp",
    ".zen",
    ".thunderbird",
    ".var/app",
    ".claude",
    ".cargo",
    ".local/bin",
    ".local/lib",
    ".local/share/applications",
    ".local/share/keyrings",
    ".local/share/kwalletd",
    ".local/share/vulkan",
    ".local/share/umu",
    ".local/share/Steam/compatibilitytools.d",
    ".local/share/Steam/config",
    ".config/autostart",
    ".config/systemd",
    ".config/environment.d",
    ".config/google-chrome",
    ".config/chromium",
    ".config/BraveSoftware",
    ".config/vivaldi",
    ".config/microsoft-edge",
    ".config/opera",
    ".config/mozilla",
    ".config/gh",
    ".config/discord",
];

/// Whether `path` may be shown to a sandboxed game: the folder with its links followed, which
/// is what is kept in the settings.
pub fn shareable(path: &Path) -> Result<PathBuf, Refused> {
    let real = std::fs::canonicalize(path).map_err(|_| Refused::Gone)?;
    if !real.is_dir() {
        return Err(Refused::Gone);
    }
    let home = dirs::home_dir().ok_or(Refused::TooMuch)?;
    let home = std::fs::canonicalize(&home).unwrap_or(home);
    let own = [
        dirs::data_dir(),
        dirs::config_dir(),
        dirs::state_dir(),
        dirs::cache_dir(),
    ];
    let own: Vec<PathBuf> = own
        .into_iter()
        .flatten()
        .map(|d| d.join("arkor"))
        .collect();
    judge(&real, &home, &own)?;
    Ok(real)
}

/// The rules for a folder without links. `own`: Arkor's folders.
fn judge(path: &Path, home: &Path, own: &[PathBuf]) -> Result<(), Refused> {
    if home.starts_with(path) || DISKS.iter().any(|d| Path::new(d).starts_with(path)) {
        return Err(Refused::TooMuch);
    }
    // Other disks are under `/run`, and some systems have the home folders under `/var`.
    let on_disk = DISKS.iter().any(|d| path.starts_with(d)) || path.starts_with(home);
    if !on_disk && (path.starts_with("/boot") || place_of(path, &[]).is_none()) {
        return Err(Refused::TooMuch);
    }
    let private = PRIVATE.iter().map(|p| home.join(p)).chain(own.iter().cloned());
    for p in private {
        // A dotfiles manager may have put it somewhere else.
        let real = std::fs::canonicalize(&p).unwrap_or_else(|_| p.clone());
        if [p, real]
            .iter()
            .any(|p| path.starts_with(p) || p.starts_with(path))
        {
            return Err(Refused::Private);
        }
    }
    Ok(())
}

/// The folders of the settings that are shown at this start. Judged again: the settings may
/// come from elsewhere, and a game that may write to one folder could have put a link where
/// another one was.
fn shown(folders: &[SharedFolder]) -> Vec<&SharedFolder> {
    folders
        .iter()
        .filter(|f| {
            let ok = shareable(&f.path).is_ok_and(|real| real == f.path);
            if !ok {
                eprintln!(
                    "arkor: the sandbox does not show {} (gone, or not allowed)",
                    f.path.display()
                );
            }
            ok
        })
        .collect()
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
    let top_of = |p: &Path| place_of(p, hidden);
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
            Some(top) if p.is_file() => match program_folder(&p, &top) {
                Some(dir) if dir != top => dir,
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
        if dir == top {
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

/// Only the read-only system folders a sandboxed game needs, built onto an otherwise empty
/// root. Where the system merges `/bin`, `/lib`… into `/usr` (a symlink), the same symlink is
/// made; where they are real folders they are bound read-only.
fn system_root(a: &mut Vec<String>) {
    a.extend(["--ro-bind", "/usr", "/usr"].map(String::from));
    for dir in ["/etc", "/opt", "/sys"] {
        a.extend(["--ro-bind-try".into(), dir.into(), dir.into()]);
    }
    for link in ["/bin", "/sbin", "/lib", "/lib64", "/lib32", "/libx32"] {
        match std::fs::symlink_metadata(link) {
            Ok(m) if m.file_type().is_symlink() => {
                if let Ok(target) = std::fs::read_link(link) {
                    a.extend([
                        "--symlink".into(),
                        target.to_string_lossy().into_owned(),
                        link.into(),
                    ]);
                }
            }
            Ok(m) if m.is_dir() => a.extend(["--ro-bind".into(), link.into(), link.into()]),
            _ => {}
        }
    }
    a.extend(["--proc", "/proc", "--dev", "/dev"].map(String::from));
    // A writable place programs expect to find, kept inside the sandbox.
    a.extend(["--dir", "/var"].map(String::from));
}

/// The device files a game may need: graphics cards, sound and controllers.
fn devices() -> Vec<String> {
    let mut out: Vec<String> = [
        "/dev/dri",
        "/dev/nvidia0",
        "/dev/nvidia1",
        "/dev/nvidiactl",
        "/dev/nvidia-modeset",
        "/dev/nvidia-uvm",
        "/dev/nvidia-uvm-tools",
        "/dev/snd",
        "/dev/input",
        "/dev/uinput",
        "/dev/ntsync",
    ]
    .map(String::from)
    .to_vec();
    out.extend((0..16).map(|n| format!("/dev/hidraw{n}")));
    out
}

/// Whether a variable set outside Arkor may reach the game: the display, sound, locale,
/// Steam/Proton and graphics-driver families. Names that might carry a secret (tokens, keys,
/// agent sockets) are not on the list and never pass.
fn ambient_allowed(name: &str) -> bool {
    const NAMES: [&str; 12] = [
        "DISPLAY",
        "WAYLAND_DISPLAY",
        "XAUTHORITY",
        "USER",
        "LOGNAME",
        "LANG",
        "LANGUAGE",
        "TERM",
        "HOME",
        "PATH",
        "HOSTNAME",
        "TZ",
    ];
    const PREFIXES: [&str; 40] = [
        "STEAM",
        "PROTON",
        "UMU_",
        "SLR_",
        "PRESSURE_VESSEL_",
        "CONTAINER_",
        "DXVK",
        "VKD3D",
        "D3D",
        "WINE",
        "MANGOHUD",
        "LSFG",
        "VK_",
        "VULKAN",
        "__",
        "LC_",
        "MESA",
        "NV_",
        "NVD_",
        "AMD_",
        "RADV",
        "ANV_",
        "GALLIUM",
        "GAMESCOPE",
        "SDL_",
        "LIBVA",
        "VDPAU",
        "DRI",
        "PIPEWIRE",
        "PULSE",
        "XDG_",
        "QT_",
        "GTK",
        "GDK",
        "FREETYPE",
        "ENABLE_",
        "DISABLE_",
        "AFMF",
        "GST",
        "ESPEAK",
    ];
    NAMES.contains(&name) || PREFIXES.iter().any(|p| name.starts_with(p))
}

/// Whether bubblewrap can put this kind of overlay over a folder here (`--tmp-overlay`, or
/// `--overlay` with its two folders on the disk): the kernel and the file system decide.
fn overlay_works(kind: &[String]) -> bool {
    let Some(bwrap) = crate::start::find_in_path("bwrap") else {
        return false;
    };
    // The same root a real launch builds, so the test binary's loader is present, plus the
    // overlay. A static `true` would not prove it mounted; a dynamic one run to success does.
    let mut args = Vec::new();
    system_root(&mut args);
    args.extend(["--dir", "/mnt", "--overlay-src", "/usr"].map(String::from));
    args.extend_from_slice(kind);
    args.extend(["/mnt", "--", "/usr/bin/true"].map(String::from));
    std::process::Command::new(bwrap)
        .args(&args)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .is_ok_and(|status| status.success())
}

/// Where what a sandboxed game's start writes to umu's folder is kept, one folder for each
/// start. Not in the sandbox's home: the game could put a link there that leads elsewhere.
fn layers_of(id: &GameId) -> anyhow::Result<PathBuf> {
    Ok(dirs::cache_dir()
        .context("no cache folder")?
        .join("arkor/umu-var")
        .join(id.file_stem()))
}

/// The folder of this start.
fn own_layer(id: &GameId) -> anyhow::Result<PathBuf> {
    Ok(layers_of(id)?.join(std::process::id().to_string()))
}

/// Held while a sandboxed game runs; what its start wrote goes when it ends.
pub struct Layer(PathBuf);

/// Makes the folder of this start, and clears away those of starts that were cut short.
pub fn hold_layer(id: &GameId) -> anyhow::Result<Layer> {
    let own = own_layer(id)?;
    clear_ended(&layers_of(id)?);
    std::fs::create_dir_all(&own)?;
    Ok(Layer(own))
}

fn clear_ended(all: &Path) {
    let me = std::process::id();
    for e in std::fs::read_dir(all).into_iter().flatten().flatten() {
        let pid = e.file_name().to_str().and_then(|n| n.parse::<u32>().ok());
        let runs = pid.is_some_and(|p| p != me && Path::new("/proc").join(p.to_string()).exists());
        if !runs {
            clear(&e.path());
        }
    }
}

/// Removes a folder, also when there are some in it nobody may read (the overlay's own is so).
fn clear(dir: &Path) {
    if std::fs::remove_dir_all(dir).is_err() && dir.exists() {
        let _ = std::process::Command::new("chmod")
            .args(["-R", "u+rwX", "--"])
            .arg(dir)
            .stderr(std::process::Stdio::null())
            .status();
        let _ = std::fs::remove_dir_all(dir);
    }
}

impl Drop for Layer {
    fn drop(&mut self) {
        clear(&self.0);
    }
}

/// Shows umu's folder, which all games share, so that nothing written there stays: umu and
/// the runtime put the container's files together in it, which goes to a layer above.
///
/// The layer is on the disk. In memory its entries are listed in another order, the Vulkan
/// layers get loaded in that order, and with MangoHud above lsfg-vk frame generation fell to
/// 30 fps. It also covers the whole folder: with only the runtime's `var` on the disk, the
/// runtime (some 600 MB) was copied at every start instead of linked.
fn show_umu(a: &mut Vec<String>, umu: &Path, id: &GameId) -> anyhow::Result<()> {
    let s = |p: &Path| p.display().to_string();
    let own = own_layer(id)?;
    let (upper, work) = (own.join("upper"), own.join("work"));
    std::fs::create_dir_all(&upper)?;
    std::fs::create_dir_all(&work)?;
    let on_disk = ["--overlay".to_string(), s(&upper), s(&work)];
    if overlay_works(&on_disk) {
        a.extend(["--overlay-src".into(), s(umu)]);
        a.extend(on_disk);
        a.push(s(umu));
        return Ok(());
    }
    // Some file systems cannot hold the layer.
    if !overlay_works(&["--tmp-overlay".into()]) {
        a.extend(["--bind".into(), s(umu), s(umu)]);
        return Ok(());
    }
    a.extend(["--overlay-src", &s(umu), "--tmp-overlay", &s(umu)].map(String::from));
    for entry in std::fs::read_dir(umu)?.flatten() {
        let runtime = entry.path();
        if runtime.join("_v2-entry-point").is_file() {
            let var = own.join(entry.file_name());
            std::fs::create_dir_all(&var)?;
            a.extend(["--bind".into(), s(&var), s(&runtime.join("var"))]);
        }
    }
    Ok(())
}

/// What is shown, outer folders first, so that one in another keeps its own rule: the game's
/// folder stays writable in a read-only `/mnt/Games`.
fn arrange(launch: Vec<(PathBuf, bool)>, extra: &[&SharedFolder]) -> Vec<(PathBuf, bool)> {
    let mut all: BTreeMap<PathBuf, bool> = extra
        .iter()
        .map(|f| (f.path.clone(), f.write))
        .collect();
    // The launch's own rule wins: Proton stays read-only, the game's folder writable.
    all.extend(launch);
    all.into_iter().collect()
}

/// Whether the game gets shared memory numbers (System V) of its own: only without an X11
/// display. The X server looks the numbers a program sends it up outside the sandbox. When
/// another program's memory has the same number there, a GTK program takes X11's shared
/// memory for working and is ended by the next, failing request. Keeping them apart would not
/// protect that memory either: whoever reaches the X server can have it read there.
fn own_memory(display: Option<&str>) -> bool {
    display.is_none_or(str::is_empty)
}

/// `argv` started in the game's sandbox. What `read_only` holds can be read there, not
/// changed.
pub fn wrap(
    id: &GameId,
    argv: Vec<String>,
    env: &BTreeMap<String, String>,
    sandbox: &Sandbox,
    read_only: Option<&Path>,
) -> anyhow::Result<Vec<String>> {
    let network = sandbox.network;
    let bwrap = crate::start::find_in_path("bwrap")
        .context("the sandbox needs bubblewrap (the bwrap program); install it")?;
    let home = dirs::home_dir().context("no home folder")?;
    let private = home_of(id)?;
    std::fs::create_dir_all(&private)?;
    let s = |p: &Path| p.display().to_string();
    let mut a: Vec<String> = vec![
        s(&bwrap),
        "--die-with-parent".into(),
        // The game sees none of Arkor's processes and its own host name: it cannot
        // watch or signal anything outside.
        "--unshare-pid".into(),
        "--unshare-uts".into(),
    ];
    if own_memory(std::env::var("DISPLAY").ok().as_deref()) {
        a.push("--unshare-ipc".into());
    }
    if !network {
        a.push("--unshare-net".into());
    }
    // A fresh, nearly empty root instead of the whole system: only the read-only
    // system folders a game needs, never a writable `/`.
    system_root(&mut a);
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
    // Only the devices a game needs: graphics, sound and controllers. Not the
    // rest of /dev (disks, other terminals…).
    for dev in devices() {
        a.extend(["--dev-bind-try".into(), dev.clone(), dev]);
    }
    // Only the display, sound and device-info sockets from the session's runtime
    // folder; not the session bus or systemd's own sockets.
    if let Some(run) = dirs::runtime_dir() {
        a.extend(["--perms".into(), "0700".into(), "--dir".into(), s(&run)]);
        // An empty name would show the whole folder.
        let wayland = std::env::var("WAYLAND_DISPLAY")
            .ok()
            .filter(|w| !w.is_empty())
            .unwrap_or_else(|| "wayland-0".into());
        for name in [wayland.as_str(), "pipewire-0", "pulse"] {
            let sock = run.join(name);
            a.extend(["--ro-bind-try".into(), s(&sock), s(&sock)]);
        }
    }
    a.extend(["--ro-bind-try", "/run/udev", "/run/udev"].map(String::from));
    // Set but empty in some sessions; bubblewrap refuses an empty path.
    if let Ok(xauth) = std::env::var("XAUTHORITY")
        && xauth.starts_with('/')
    {
        a.extend(["--ro-bind-try".into(), xauth.clone(), xauth]);
    }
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
    // Arkor's own folder holds store logins, save backups and the umu-run every game starts
    // with: never shown whole, only what the launch names in it, and that read-only.
    let mut places = hidden.clone();
    let arkor = dirs::data_dir().map(|d| d.join("arkor"));
    places.splice(0..0, arkor.clone());
    // Shared with other games, so not to be changed by one that is not trusted.
    let shared: Vec<PathBuf> = [
        arkor.clone(),
        Some(home.join(".local/share/Steam/compatibilitytools.d")),
        env.get("PROTONPATH").map(PathBuf::from),
        env.get("LSFGVK_DLL_PATH")
            .and_then(|p| Some(Path::new(p).parent()?.to_path_buf())),
        read_only.map(Path::to_path_buf),
    ]
    .into_iter()
    .flatten()
    .filter(|p| p.is_absolute())
    .collect();
    let umu = home.join(".local/share/umu");
    let mut binds: Vec<(PathBuf, bool)> = Vec::new();
    for dir in needed(&argv, &env, &home, &places) {
        if dir == umu {
            show_umu(&mut a, &dir, id)?;
            continue;
        }
        let write = !shared.iter().any(|p| dir.starts_with(p));
        binds.push((dir, write));
    }
    let extra = shown(&sandbox.folders);
    for dir in arrange(binds, &extra) {
        let how = if dir.1 { "--bind" } else { "--ro-bind" };
        a.extend([how.into(), s(&dir.0), s(&dir.0)]);
    }
    // The runtime's own container shows what it is told to; what may be written to was
    // settled above.
    if !extra.is_empty() {
        let list = env
            .entry("PRESSURE_VESSEL_FILESYSTEMS_RW".into())
            .or_default();
        for f in &extra {
            if !list.is_empty() {
                list.push(':');
            }
            list.push_str(&s(&f.path));
        }
    }
    // MangoHud writes its benchmark logs there.
    if let Some(dir) = arkor_core::bench::default_dir() {
        std::fs::create_dir_all(&dir)?;
        a.extend(["--bind".into(), s(&dir), s(&dir)]);
    }
    // Every variable the game gets is chosen: the launch's own, and the display,
    // sound, locale, Steam/Proton and graphics-driver ones from the session.
    // Nothing else of Arkor's reaches it, so tokens and keys never leak in.
    let mut pass = env.clone();
    pass.entry("HOME".into()).or_insert_with(|| s(&home));
    pass.entry("PATH".into())
        .or_insert_with(|| "/usr/bin:/bin:/usr/local/bin".into());
    if !network {
        // umu would look for runtime updates first and wait for the network.
        pass.insert("UMU_RUNTIME_UPDATE".into(), "0".into());
    }
    for (name, value) in std::env::vars_os() {
        if let (Some(name), Some(value)) = (name.to_str(), value.to_str())
            && ambient_allowed(name)
        {
            pass.entry(name.to_string())
                .or_insert_with(|| value.to_string());
        }
    }
    a.push("--clearenv".into());
    for (name, value) in &pass {
        a.extend(["--setenv".into(), name.clone(), value.clone()]);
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
    fn arkors_own_folder_is_never_shown_whole() {
        let tmp = tempfile::tempdir().unwrap();
        let home = tmp.path();
        let arkor = home.join(".local/share/arkor");
        std::fs::create_dir_all(arkor.join("stores")).unwrap();
        std::fs::create_dir_all(arkor.join("components/eac")).unwrap();
        let umu_run = arkor.join("umu-run");
        std::fs::write(&umu_run, "").unwrap();
        let eac = arkor.join("components/eac");
        let env = [("PROTON_EAC_RUNTIME".to_string(), eac.display().to_string())].into();
        let argv = [umu_run.display().to_string()];
        assert_eq!(
            needed(&argv, &env, home, &[arkor, home.to_path_buf()]),
            [eac, umu_run]
        );
    }

    #[test]
    fn memory_numbers_are_shared_with_an_x_server() {
        assert!(!own_memory(Some(":0")));
        assert!(own_memory(Some("")) && own_memory(None));
    }

    #[test]
    fn folders_at_the_root_are_shown_but_not_the_systems() {
        let place = |p: &str| place_of(Path::new(p), &[PathBuf::from("/home/me")]);
        assert_eq!(place("/games/Robo/Robo.exe"), Some("/games".into()));
        assert_eq!(place("/home/me/Games/x"), Some("/home/me".into()));
        assert_eq!(place("/usr/bin/umu-run"), None);
        assert_eq!(place("/"), None);
    }

    #[test]
    fn what_a_start_wrote_goes_when_it_ends() {
        use std::os::unix::fs::PermissionsExt;
        let tmp = tempfile::tempdir().unwrap();
        let all = tmp.path().join("game");
        let shut = |name: &str| {
            let dir = all.join(name).join("work/work");
            std::fs::create_dir_all(dir.join("x")).unwrap();
            std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o000)).unwrap();
        };
        // One left behind (no such process), one of an earlier Arkor, one still running.
        for name in ["4999999", "steamrt4", "1"] {
            shut(name);
        }
        clear_ended(&all);
        let left: Vec<_> = std::fs::read_dir(&all)
            .unwrap()
            .flatten()
            .map(|e| e.file_name())
            .collect();
        assert_eq!(left, ["1"]);
        drop(Layer(all.join("1")));
        assert!(!all.join("1").exists());
        // A link in it is not followed.
        let other = tmp.path().join("other");
        std::fs::create_dir_all(other.join("kept")).unwrap();
        std::fs::create_dir_all(all.join("2")).unwrap();
        std::os::unix::fs::symlink(&other, all.join("2/link")).unwrap();
        clear(&all.join("2"));
        assert!(other.join("kept").is_dir() && !all.join("2").exists());
    }

    #[test]
    fn folders_that_can_be_shown() {
        let home = Path::new("/home/me");
        let own = [home.join(".local/share/arkor")];
        let ok = |p: &str| judge(Path::new(p), home, &own);
        for p in [
            "/home/me/Games",
            "/home/me/.local/share/Steam/steamapps/common/Game",
            "/home/me/.config/some-emulator",
            "/mnt/Games",
            "/run/media/me/Disk",
            "/games/x",
            "/games",
        ] {
            assert_eq!(ok(p), Ok(()), "{p}");
        }
        for p in [
            "/", "/home", "/home/me", "/mnt", "/run", "/run/media", "/media", "/usr/share",
            "/etc", "/var/lib", "/boot", "/tmp/x",
        ] {
            assert_eq!(ok(p), Err(Refused::TooMuch), "{p}");
        }
        for p in [
            "/home/me/.ssh",
            "/home/me/.ssh/keys",
            "/home/me/.config",
            "/home/me/.local",
            "/home/me/.local/share",
            "/home/me/.local/share/arkor/stores",
            "/home/me/.local/share/Steam",
            "/home/me/.mozilla/firefox",
            "/home/me/.var/app/org.mozilla.firefox",
        ] {
            assert_eq!(ok(p), Err(Refused::Private), "{p}");
        }
    }

    #[test]
    fn a_link_put_in_place_of_a_folder_is_not_followed() {
        let tmp = tempfile::Builder::new()
            .prefix("arkor-share")
            .tempdir_in(env!("CARGO_MANIFEST_DIR"))
            .unwrap();
        let base = tmp.path().canonicalize().unwrap();
        let (saves, other) = (base.join("saves"), base.join("other"));
        std::fs::create_dir_all(&saves).unwrap();
        std::fs::create_dir_all(&other).unwrap();
        if shareable(&saves).is_err() {
            return; // Built somewhere the sandbox never shows.
        }
        let folder = SharedFolder {
            path: saves.clone(),
            write: true,
        };
        assert_eq!(shown(std::slice::from_ref(&folder)).len(), 1);
        std::fs::remove_dir(&saves).unwrap();
        std::os::unix::fs::symlink(&other, &saves).unwrap();
        assert!(shown(&[folder]).is_empty());
        assert_eq!(shareable(&base.join("gone")), Err(Refused::Gone));
    }

    #[test]
    fn a_folder_in_another_keeps_its_own_rule() {
        let extra = [
            SharedFolder {
                path: "/mnt/Games".into(),
                write: false,
            },
            SharedFolder {
                path: "/mnt/Games/Saves".into(),
                write: true,
            },
        ];
        let extra: Vec<&SharedFolder> = extra.iter().collect();
        let launch = vec![(PathBuf::from("/mnt/Games/Robo"), true)];
        let order: Vec<(String, bool)> = arrange(launch, &extra)
            .into_iter()
            .map(|(p, w)| (p.display().to_string(), w))
            .collect();
        assert_eq!(
            order,
            [
                ("/mnt/Games".to_string(), false),
                ("/mnt/Games/Robo".to_string(), true),
                ("/mnt/Games/Saves".to_string(), true),
            ]
        );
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

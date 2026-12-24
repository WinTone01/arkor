//! Steam without its client (experimental, off unless asked for): the account's games,
//! installing, updating and starting them through [Aurelia](https://github.com/Drackrath/Aurelia),
//! an unofficial program that speaks Steam's own protocols, as legendary does for Epic.
//!
//! What keeps this careful:
//! - A game with an anti-cheat or Steam's DRM always starts through the real client, whatever
//!   was chosen. One that only uses Steam's programming interface does so too, unless the
//!   user wants to try it without.
//! - While the client runs, it installs and updates: two programs never write its files.
//! - Aurelia's Steam Cloud sync stays off; the client syncs the saves when it starts next.
//! - Each command logs on by itself; no background process of Aurelia's stays behind.

use std::io::{BufRead, BufReader, Read, Write};
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::time::Duration;

use anyhow::Context;
use arkor_core::{GameId, Global, Profile};
use arkor_stores::steam_library as lib;
use serde::Deserialize;
use serde_json::Value;

use super::{Installed, Owned, Shop, check, helper, shop_dir, vault};
use crate::{steam_link, tools};

/// The C library Aurelia's program was built for.
const GLIBC: (u32, u32) = (2, 39);

/// What an error says when this computer cannot run Aurelia.
pub const TOO_OLD: &str = "needs glibc 2.39 or newer";

/// Whether Aurelia can run on this computer.
pub fn supported() -> bool {
    // Tests put a script in its place.
    if std::env::var_os("ARKOR_STORE_HELPERS").is_some() {
        return true;
    }
    // SAFETY: returns a static string.
    let version = unsafe { std::ffi::CStr::from_ptr(libc::gnu_get_libc_version()) };
    cfg!(target_arch = "x86_64") && at_least(&version.to_string_lossy(), GLIBC)
}

fn at_least(version: &str, (major, minor): (u32, u32)) -> bool {
    let mut parts = version.split('.').map(|p| p.parse::<u32>().unwrap_or(0));
    (parts.next().unwrap_or(0), parts.next().unwrap_or(0)) >= (major, minor)
}

/// Whether there is a login for it. Reads files only.
pub fn signed_in() -> bool {
    vault::kept(Shop::Steam) != vault::Kept::Nothing
}

/// The name of the account signed in to it.
pub fn account() -> Option<String> {
    let path = arkor_core::paths::stores_dir().ok()?.join("steam/account");
    let name = std::fs::read_to_string(path).ok()?;
    Some(name.trim().to_string()).filter(|n| signed_in() && !n.is_empty())
}

/// Switched on, and signed in.
pub fn on() -> bool {
    signed_in() && Global::load_or_import().is_ok_and(|g| g.steam_free)
}

/// Whether installing and updating the game go this way now: it is the signed-in account's
/// (the client may be signed in to another one), and no client runs beside.
pub(super) fn installs(id: &str) -> bool {
    on() && owns(id) && !steam_link::steam_running()
}

/// Whether the signed-in account has the game, as its list said last. Reads a file only.
fn owns(id: &str) -> bool {
    #[derive(Deserialize)]
    struct Game {
        app_id: u32,
    }
    #[derive(Deserialize)]
    struct Cache {
        games: Vec<Game>,
    }
    arkor_core::paths::stores_dir()
        .and_then(|d| super::read_json::<Cache>(&d.join("steam/library_cache.json")))
        .is_ok_and(|c| c.games.iter().any(|g| g.app_id.to_string() == id))
}

// ---- Signing in ----

/// How far a sign-in is.
#[derive(Debug, Clone, PartialEq)]
pub enum Step {
    /// The address to show as a QR code for the Steam app on the phone. It changes now and
    /// then.
    Code(String),
    /// The phone has read it; it asks its owner now.
    Scanned,
}

/// A line of the sign-in's report.
#[derive(Debug, PartialEq)]
enum Line {
    Step(Step),
    Done(String),
    Failed(String),
    Other,
}

fn read_line(line: &str) -> Line {
    let Ok(v) = serde_json::from_str::<Value>(line) else {
        return Line::Other;
    };
    match v["event"].as_str() {
        Some("qr_challenge") => v["url"]
            .as_str()
            // Nothing else is shown to a phone.
            .filter(|u| u.starts_with("https://s.team/"))
            .map_or(Line::Other, |u| Line::Step(Step::Code(u.into()))),
        Some("qr_scanned") => Line::Step(Step::Scanned),
        Some("result") if v["ok"] == true => {
            Line::Done(v["account"].as_str().unwrap_or_default().to_string())
        }
        _ => match v["error"].as_str() {
            Some(e) => Line::Failed(match v["type"].as_str() {
                Some(kind) => format!("{kind}: {e}"),
                None => e.to_string(),
            }),
            None => Line::Other,
        },
    }
}

/// Signs in with the Steam app on the phone; no password is typed. Blocking, until it was
/// approved, refused, or `stop` is set.
pub fn sign_in(mut on_step: impl FnMut(Step), stop: &AtomicBool) -> anyhow::Result<()> {
    anyhow::ensure!(supported(), TOO_OLD);
    let mut cmd = helper::command(Shop::Steam)?;
    vault::prepare(Shop::Steam);
    cmd.args(["login", "--qr", "--json", "--timeout", "600"])
        .args(["--device-name", "Arkor"])
        // Its end would end the sign-in.
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .process_group(0);
    let mut child = cmd.spawn().context("starting the store helper")?;
    let group = -(child.id() as i32);
    let mut stdin = child.stdin.take();
    let (tx, rx) = mpsc::channel::<String>();
    let pipes: [Option<Box<dyn Read + Send>>; 2] = [
        child.stdout.take().map(|p| Box::new(p) as _),
        child.stderr.take().map(|p| Box::new(p) as _),
    ];
    for pipe in pipes.into_iter().flatten() {
        let tx = tx.clone();
        std::thread::spawn(move || {
            for line in BufReader::new(pipe).lines().map_while(Result::ok) {
                let _ = tx.send(line);
            }
        });
    }
    drop(tx);
    let mut account = None;
    let mut failed = None;
    let mut asked_to_stop = None;
    loop {
        match rx.recv_timeout(Duration::from_millis(200)) {
            Ok(line) => match read_line(&line) {
                Line::Step(s) => on_step(s),
                Line::Done(name) => account = Some(name),
                Line::Failed(e) => failed = Some(e),
                Line::Other => {}
            },
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
            Err(mpsc::RecvTimeoutError::Timeout) => {}
        }
        if stop.load(Ordering::Relaxed) {
            let since = asked_to_stop.get_or_insert_with(|| {
                if let Some(pipe) = stdin.as_mut() {
                    let _ = pipe.write_all(b"cancel\n");
                }
                std::time::Instant::now()
            });
            if since.elapsed() > Duration::from_secs(5) {
                // SAFETY: plain syscall on the helper's own process group.
                unsafe { libc::kill(group, libc::SIGKILL) };
            }
        }
    }
    let status = child.wait()?;
    vault::settle(Shop::Steam);
    if asked_to_stop.is_some() && account.is_none() {
        anyhow::bail!(tools::STOPPED);
    }
    let Some(name) = account.filter(|_| status.success() && signed_in()) else {
        anyhow::bail!(failed.unwrap_or_else(|| "the store helper failed".into()));
    };
    let _ = super::save_account(Shop::Steam, &name);
    // Saves stay with the real client's sync.
    ask(&["config", "cloud-sync", "off"])?;
    Ok(())
}

/// Signs out here; the real client keeps its login. Blocking.
pub fn sign_out() -> anyhow::Result<()> {
    let _ = ask(&["logout"]);
    vault::forget(Shop::Steam);
    let dir = shop_dir(Shop::Steam)?;
    for f in ["account", "session.json", "machine_tokens.json"] {
        let _ = std::fs::remove_file(dir.join(f));
    }
    Ok(())
}

// ---- Asking ----

/// Runs one short command and gives its answer. Blocking.
fn ask(args: &[&str]) -> anyhow::Result<helper::Output> {
    let mut cmd = helper::command(Shop::Steam)?;
    cmd.args(args).arg("--json");
    let out = helper::output_within(cmd, Duration::from_secs(120), &AtomicBool::new(false))?;
    check(&out)?;
    Ok(out)
}

#[derive(Debug, Deserialize)]
struct Entry {
    app_id: u32,
    #[serde(default)]
    name: String,
    #[serde(default)]
    is_owned: bool,
    /// `game`, `dlc`, `tool`… when known.
    #[serde(default, rename = "type")]
    kind: Option<String>,
    /// The build on the disk: `windows` or `linux`.
    #[serde(default)]
    platform: Option<String>,
}

/// The account's games, those never installed here included. Blocking.
pub(super) fn owned() -> anyhow::Result<Vec<Owned>> {
    let list: Vec<Entry> = ask(&["list"])?.json()?;
    let games: Vec<Owned> = list
        .into_iter()
        .filter(|g| g.is_owned && !g.name.is_empty())
        .filter(|g| g.kind.as_ref().is_none_or(|k| k.eq_ignore_ascii_case("game")))
        .map(|g| super::steam::owned_game(g.app_id, g.name))
        .collect();
    // An empty answer would empty the library: more likely Steam did not say.
    anyhow::ensure!(!games.is_empty(), "Steam gave no games");
    Ok(games)
}

/// What installing a game takes: (download, on the disk). Blocking.
pub(super) fn sizes(id: &str) -> anyhow::Result<(Option<u64>, Option<u64>)> {
    let platform = platform_for(number(id)?);
    let v: Value = ask(&["install", id, "--dry-run", "--platform", platform])?.json()?;
    Ok((v["download_size"].as_u64(), v["disk_size"].as_u64()))
}

fn number(id: &str) -> anyhow::Result<u32> {
    id.parse().context("not a Steam app")
}

/// The build Steam itself would take: Linux's when there is one and no Proton was chosen.
fn platform_for(appid: u32) -> &'static str {
    let linux = lib::root()
        .and_then(|r| lib::app_infos(&r, &[appid].into()).ok())
        .and_then(|i| i.get(&appid).map(|i| i.linux))
        .unwrap_or(false);
    if linux && steam_link::compat_tool(&appid.to_string()).is_none() {
        "linux"
    } else {
        "windows"
    }
}

// ---- Installing ----

fn transfer(args: &[&str], title: &str) -> anyhow::Result<()> {
    let mut cmd = helper::command(Shop::Steam)?;
    cmd.args(args).arg("--json");
    check(&helper::run(cmd, title, None)?)
}

/// Installs a game into the Steam library `library`. What was downloaded before is used
/// again. Blocking.
pub(super) fn install(id: &str, title: &str, library: &Path) -> anyhow::Result<()> {
    let appid = number(id)?;
    let library = library.to_str().context("the folder's name is no text")?;
    transfer(
        &["install", id, "--platform", platform_for(appid), "--library", library],
        title,
    )
}

pub(super) fn update(id: &str, title: &str) -> anyhow::Result<()> {
    number(id)?;
    transfer(&["update", id], title)
}

pub(super) fn verify(id: &str, title: &str) -> anyhow::Result<()> {
    number(id)?;
    transfer(&["verify", id], title)
}

/// Installed games with an update waiting. Blocking.
pub(super) fn updates(games: &[Installed]) -> anyhow::Result<Vec<(Installed, String)>> {
    let v: Value = ask(&["update"])?.json()?;
    // A list, or one of several kinds.
    let list = v["updates"].as_array().or(v.as_array()).cloned();
    Ok(list
        .unwrap_or_default()
        .iter()
        .filter_map(|u| {
            let id = u["app_id"].as_u64()?.to_string();
            let game = games.iter().find(|g| g.id == id && owns(&id))?;
            Some((game.clone(), "Steam".to_string()))
        })
        .collect())
}

// ---- Starting ----

/// How a Steam game is started.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Way {
    Free,
    Client(Why),
}

/// Why a game goes through the real client.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Why {
    /// Steam without its client is not switched on.
    Off,
    /// It has this anti-cheat: always the client.
    AntiCheat(String),
    /// Steam's DRM is around its program: it does not start without the client.
    Drm,
    /// It uses Steam's programming interface; the user may try it without.
    Steamworks,
    /// The signed-in account does not have it (the client's may).
    OtherAccount,
    /// Its files are not there to look at.
    Unknown,
}

/// What a game's folder tells.
#[derive(Debug, Default, PartialEq)]
struct Found {
    anticheat: Option<&'static str>,
    drm: bool,
    steamworks: bool,
}

const ANTICHEATS: [(&str, &str); 8] = [
    ("easyanticheat", "Easy Anti-Cheat"),
    ("easy anti-cheat", "Easy Anti-Cheat"),
    ("battleye", "BattlEye"),
    ("beclient", "BattlEye"),
    ("gameguard", "nProtect GameGuard"),
    ("xigncode", "XIGNCODE3"),
    ("anticheatexpert", "Anti-Cheat Expert"),
    ("equ8", "EQU8"),
];

fn look(dir: &Path) -> Found {
    let mut found = Found::default();
    let mut stack = vec![(dir.to_path_buf(), 0)];
    let mut left = 100_000;
    while let Some((at, depth)) = stack.pop() {
        for e in std::fs::read_dir(&at).into_iter().flatten().flatten() {
            left -= 1;
            if left == 0 {
                return found;
            }
            let name = e.file_name().to_string_lossy().to_lowercase();
            if let Some((_, known)) = ANTICHEATS.iter().find(|(n, _)| name.contains(n)) {
                found.anticheat = Some(known);
            }
            if e.file_type().is_ok_and(|t| t.is_dir()) {
                if depth < 7 {
                    stack.push((e.path(), depth + 1));
                }
            } else if ["steam_api.dll", "steam_api64.dll", "libsteam_api.so"]
                .contains(&name.as_str())
            {
                found.steamworks = true;
            } else if name.ends_with(".exe") && !found.drm {
                found.drm = steam_drm(&e.path());
            }
        }
    }
    found
}

/// Whether a Windows program is wrapped in Steam's DRM (SteamStub adds a `.bind` section).
fn steam_drm(exe: &Path) -> bool {
    let mut head = Vec::new();
    let Ok(f) = std::fs::File::open(exe) else {
        return false;
    };
    if f.take(8192).read_to_end(&mut head).is_err() {
        return false;
    }
    let u16_at = |at: usize| Some(u16::from_le_bytes(head.get(at..at + 2)?.try_into().ok()?));
    let u32_at = |at: usize| Some(u32::from_le_bytes(head.get(at..at + 4)?.try_into().ok()?));
    (|| {
        let pe = u32_at(0x3c)? as usize;
        (head.get(pe..pe.checked_add(4)?)? == b"PE\0\0").then_some(())?;
        let sections = usize::from(u16_at(pe + 6)?);
        let table = pe + 24 + usize::from(u16_at(pe + 20)?);
        (0..sections)
            .any(|n| {
                let at = table + n * 40;
                head.get(at..at + 8) == Some(b".bind\0\0\0")
            })
            .then_some(())
    })()
    .is_some()
}

/// `wanted`: the user's choice for the game (`None`: none).
fn choose(found: &Found, vac: bool, listed: Option<String>, wanted: Option<bool>) -> Way {
    let anticheat = found
        .anticheat
        .map(str::to_string)
        .or(vac.then(|| "VAC".to_string()))
        .or(listed);
    if let Some(name) = anticheat {
        return Way::Client(Why::AntiCheat(name));
    }
    if found.drm {
        return Way::Client(Why::Drm);
    }
    if found.steamworks && wanted != Some(true) {
        return Way::Client(Why::Steamworks);
    }
    Way::Free
}

/// How the installed Steam game `appid` starts with these settings. Looks through its folder.
pub fn way(appid: &str, name: &str, profile: &Profile) -> Way {
    if !on() {
        return Way::Client(Why::Off);
    }
    if !owns(appid) {
        return Way::Client(Why::OtherAccount);
    }
    let Some(dir) = arkor_stores::steam::app_dir(appid) else {
        return Way::Client(Why::Unknown);
    };
    let info = appid.parse().ok().and_then(|n: u32| {
        lib::app_infos(&lib::root()?, &[n].into())
            .ok()?
            .remove(&n)
    });
    // Without it nobody knows whether the game uses Valve's own anti-cheat.
    let Some(info) = info else {
        return Way::Client(Why::Unknown);
    };
    choose(
        &look(&dir),
        info.vac,
        crate::compat::known_anticheat(appid, name),
        profile.steam.without_client,
    )
}

/// `arkor run <id> -- <the game's command>`, as Aurelia's launch script: so MangoHud,
/// Gamescope and the rest apply as when Steam starts the game.
const SCRIPT: &str = "#!/bin/sh\nexec \"$ARKOR_PROGRAM\" run \"$ARKOR_GAME\" -- \"$@\"\n";

/// The Proton for a Steam game: the one chosen for it here or in Steam when it is a build of
/// its own, else Arkor's default.
fn proton(appid: &str, profile: &Profile) -> String {
    profile
        .steam
        .compat_tool
        .clone()
        .or_else(|| steam_link::compat_tool(appid))
        .filter(|t| !t.is_empty())
        .and_then(|t| tools::resolve_proton(&t))
        .or_else(|| {
            let wanted = Global::load_or_import().ok()?.defaults.proton?;
            match crate::components::Latest::from_value(&wanted) {
                Some(latest) => latest.path().ok(),
                None => tools::resolve_proton(&wanted),
            }
        })
        .map(|p| p.display().to_string())
        .unwrap_or_else(crate::start::default_proton)
}

/// The command that starts the game without the client.
fn play_command(appid: &str, id: &GameId, profile: &Profile, linux: bool) -> anyhow::Result<Command> {
    use std::os::unix::fs::PermissionsExt;
    let script = shop_dir(Shop::Steam)?.join("run.sh");
    std::fs::write(&script, SCRIPT)?;
    std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o700))?;
    let mut cmd = helper::command(Shop::Steam)?;
    cmd.args(["play", appid, "--steam-mode", "none", "--no-update", "--skip-shaders"])
        .arg("--script")
        .arg(&script)
        .env("ARKOR_PROGRAM", std::env::current_exe()?)
        .env("ARKOR_GAME", id.to_string());
    if linux {
        cmd.args(["--platform", "linux"]);
        return Ok(cmd);
    }
    // Where Steam keeps the game's prefix, so its saves are the same either way.
    let dir = arkor_stores::steam::app_dir(appid).context("the game is not installed")?;
    let prefix = dir
        .parent()
        .and_then(Path::parent)
        .context("no library folder")?
        .join("compatdata")
        .join(appid)
        .join("pfx");
    std::fs::create_dir_all(&prefix)?;
    cmd.args(["--platform", "windows"])
        .arg("--umu-run")
        .arg(PathBuf::from(crate::start::umu_run()?))
        .arg("--umu-env")
        .arg(format!("PROTONPATH={}", proton(appid, profile)))
        .arg("--umu-env")
        .arg(format!("WINEPREFIX={}", prefix.display()));
    Ok(cmd)
}

/// Starts the game without the client and waits for it. Blocking.
pub(crate) fn play(appid: &str, id: &GameId, profile: &Profile) -> anyhow::Result<i32> {
    // Works without a connection: what is on the disk.
    let list: Vec<Entry> = ask(&["list", "--installed"])?.json()?;
    let linux = list
        .iter()
        .find(|g| g.app_id.to_string() == appid)
        .is_some_and(|g| g.platform.as_deref() == Some("linux"));
    let mut cmd = play_command(appid, id, profile, linux)?;
    eprintln!("arkor: starting without the Steam client");
    crate::start::wait_for_game(&mut cmd).context("failed to start the store helper")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_are_compared_as_numbers() {
        assert!(at_least("2.39", GLIBC) && at_least("2.42", GLIBC) && at_least("3.0", GLIBC));
        assert!(!at_least("2.35", GLIBC) && !at_least("2.4", GLIBC) && !at_least("", GLIBC));
    }

    #[test]
    fn reads_the_sign_in() {
        let code = r#"{"event":"qr_challenge","url":"https://s.team/q/1/137"}"#;
        assert_eq!(
            read_line(code),
            Line::Step(Step::Code("https://s.team/q/1/137".into()))
        );
        let elsewhere = r#"{"event":"qr_challenge","url":"https://evil.example/q"}"#;
        assert_eq!(read_line(elsewhere), Line::Other);
        assert_eq!(
            read_line(r#"{"event":"qr_scanned"}"#),
            Line::Step(Step::Scanned)
        );
        assert_eq!(
            read_line(r#"{"event":"result","ok":true,"type":"approved","account":"me"}"#),
            Line::Done("me".into())
        );
        assert_eq!(
            read_line(r#"{"error":"declined","event":"result","ok":false,"type":"login_denied"}"#),
            Line::Failed("login_denied: declined".into())
        );
        assert_eq!(read_line("Login method awaited"), Line::Other);
    }

    /// A Windows program with one section of this name.
    fn exe(section: &[u8; 8]) -> Vec<u8> {
        let mut b = vec![0u8; 0x200];
        b[..2].copy_from_slice(b"MZ");
        b[0x3c] = 0x80;
        b[0x80..0x84].copy_from_slice(b"PE\0\0");
        b[0x86] = 1;
        b[0x94] = 0x10;
        b[0x80 + 24 + 0x10..][..8].copy_from_slice(section);
        b
    }

    #[test]
    fn a_games_folder_tells_what_it_needs() {
        let tmp = tempfile::tempdir().unwrap();
        let put = |rel: &str, data: &[u8]| {
            let p = tmp.path().join(rel);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, data).unwrap();
        };
        put("game/plain.exe", &exe(b".text\0\0\0"));
        put("game/broken.exe", b"MZ");
        let dir = tmp.path().join("game");
        assert_eq!(look(&dir), Found::default());
        put("game/bin/steam_api64.dll", b"x");
        assert!(look(&dir).steamworks && !look(&dir).drm);
        put("game/bin/wrapped.exe", &exe(b".bind\0\0\0"));
        assert!(look(&dir).drm);
        put("game/EasyAntiCheat/Settings.json", b"{}");
        assert_eq!(look(&dir).anticheat, Some("Easy Anti-Cheat"));
    }

    #[test]
    fn anticheat_and_drm_are_not_up_to_the_user() {
        let found = |anticheat, drm, steamworks| Found {
            anticheat,
            drm,
            steamworks,
        };
        for wanted in [None, Some(true), Some(false)] {
            assert_eq!(
                choose(&found(Some("BattlEye"), false, false), false, None, wanted),
                Way::Client(Why::AntiCheat("BattlEye".into()))
            );
            assert_eq!(
                choose(&Found::default(), true, None, wanted),
                Way::Client(Why::AntiCheat("VAC".into()))
            );
            assert_eq!(
                choose(&Found::default(), false, Some("EAC".into()), wanted),
                Way::Client(Why::AntiCheat("EAC".into()))
            );
            assert_eq!(
                choose(&found(None, true, true), false, None, wanted),
                Way::Client(Why::Drm)
            );
            assert_eq!(choose(&Found::default(), false, None, wanted), Way::Free);
        }
        let api = found(None, false, true);
        assert_eq!(choose(&api, false, None, None), Way::Client(Why::Steamworks));
        assert_eq!(choose(&api, false, None, Some(true)), Way::Free);
    }

    /// Looks at the Steam games of this computer (nothing is started or written).
    #[test]
    #[ignore]
    fn looks_at_this_computers_games() {
        let root = lib::root().unwrap();
        for g in arkor_stores::steam::installed_games().0 {
            let n: u32 = g.id.id.parse().unwrap();
            let info = lib::app_infos(&root, &[n].into()).unwrap().remove(&n);
            let dir = arkor_stores::steam::app_dir(&g.id.id).unwrap();
            let began = std::time::Instant::now();
            let found = look(&dir);
            println!(
                "{} linux={:?} vac={:?} {found:?} → {:?} ({} ms)",
                g.name,
                info.as_ref().map(|i| i.linux),
                info.as_ref().map(|i| i.vac),
                choose(
                    &found,
                    info.is_some_and(|i| i.vac),
                    crate::compat::known_anticheat(&g.id.id, &g.name),
                    None
                ),
                began.elapsed().as_millis()
            );
        }
    }
}

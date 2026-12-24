//! The Steam account's games, read from what the Steam client keeps on disk: the library's
//! picture cache (one folder per game in the library) and what it knows about apps (names,
//! kinds, install folders): `appcache/appinfo/appinfo_00.vdf` … `appinfo_ff.vdf`, or the one
//! `appcache/appinfo.vdf` of clients before December 2026. No login of Arkor's own and no
//! Web API key are needed.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use anyhow::Context;

use crate::steam::{library_folders, steam_roots};
use crate::vdf;

/// What Steam's app info says about an app.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct AppInfo {
    pub name: String,
    /// `game`, `application`, `tool`, `demo`, `dlc`, … (lowercase).
    pub kind: String,
    pub installdir: String,
    /// There is a build for Linux.
    pub linux: bool,
    /// It uses Valve's own anti-cheat (VAC).
    pub vac: bool,
}

/// A small reader of Valve's binary key-values.
struct Reader<'a> {
    data: &'a [u8],
    at: usize,
}

impl Reader<'_> {
    fn u8(&mut self) -> Option<u8> {
        let b = *self.data.get(self.at)?;
        self.at += 1;
        Some(b)
    }
    fn u32(&mut self) -> Option<u32> {
        let b = self.data.get(self.at..self.at + 4)?;
        self.at += 4;
        Some(u32::from_le_bytes(b.try_into().ok()?))
    }
    fn skip(&mut self, n: usize) -> Option<()> {
        (self.at + n <= self.data.len()).then(|| self.at += n)
    }
    fn cstr(&mut self) -> Option<String> {
        let rest = self.data.get(self.at..)?;
        let end = rest.iter().position(|b| *b == 0)?;
        let s = String::from_utf8_lossy(&rest[..end]).into_owned();
        self.at += end + 1;
        Some(s)
    }
}

/// Key-values as nested maps; only strings are kept (enough for names and folders).
#[derive(Debug, Default)]
struct Kv(HashMap<String, KvValue>);

#[derive(Debug)]
enum KvValue {
    Map(Kv),
    Str(String),
    Other,
}

impl Kv {
    /// Whether there is a value of any kind at `path`.
    fn has(&self, path: &[&str]) -> bool {
        let Some((last, first)) = path.split_last() else {
            return false;
        };
        let mut map = self;
        for k in first {
            match map.0.get(*k) {
                Some(KvValue::Map(m)) => map = m,
                _ => return false,
            }
        }
        map.0.contains_key(*last)
    }

    fn get(&self, path: &[&str]) -> Option<&str> {
        let (last, first) = path.split_last()?;
        let mut map = self;
        for k in first {
            match map.0.get(*k)? {
                KvValue::Map(m) => map = m,
                _ => return None,
            }
        }
        match map.0.get(*last)? {
            KvValue::Str(s) => Some(s),
            _ => None,
        }
    }
}

fn read_kv(r: &mut Reader, strings: Option<&[String]>, depth: usize) -> Option<Kv> {
    if depth > 64 {
        return None;
    }
    let mut out = Kv::default();
    loop {
        let kind = r.u8()?;
        if kind == 0x08 {
            return Some(out);
        }
        let key = match strings {
            Some(table) => table.get(r.u32()? as usize)?.to_lowercase(),
            None => r.cstr()?.to_lowercase(),
        };
        let value = match kind {
            0x00 => KvValue::Map(read_kv(r, strings, depth + 1)?),
            0x01 => KvValue::Str(r.cstr()?),
            0x02 | 0x03 | 0x04 | 0x06 => {
                r.skip(4)?;
                KvValue::Other
            }
            0x07 | 0x0A => {
                r.skip(8)?;
                KvValue::Other
            }
            _ => return None,
        };
        out.0.insert(key, value);
    }
}

/// Reads appinfo.vdf (formats 28 and 29) for the apps in `wanted` (all when empty).
pub fn parse_appinfo(data: &[u8], wanted: &HashSet<u32>) -> anyhow::Result<HashMap<u32, AppInfo>> {
    let mut r = Reader { data, at: 0 };
    let magic = r.u32().context("empty appinfo")?;
    r.u32().context("short appinfo")?;
    let strings: Option<Vec<String>> = match magic {
        0x0756_4429 => {
            let offset = u64::from_le_bytes(
                data.get(8..16)
                    .context("short appinfo")?
                    .try_into()
                    .context("short appinfo")?,
            ) as usize;
            r.at = 16;
            let mut t = Reader { data, at: offset };
            let count = t.u32().context("bad string table")? as usize;
            let mut table = Vec::with_capacity(count.min(1 << 20));
            for _ in 0..count {
                table.push(t.cstr().context("bad string table")?);
            }
            Some(table)
        }
        0x0756_4428 => None,
        other => anyhow::bail!("unknown appinfo format {other:#x}"),
    };
    let mut out = HashMap::new();
    while let Some(appid) = r.u32() {
        if appid == 0 {
            break;
        }
        let size = r.u32().context("cut appinfo")? as usize;
        let start = r.at;
        let end = start + size;
        if end > data.len() {
            break;
        }
        if wanted.is_empty() || wanted.contains(&appid) {
            let mut e = Reader {
                data: &data[..end],
                at: start + 60,
            };
            if let Some(info) = read_app(&mut e, strings.as_deref()) {
                out.insert(appid, info);
            }
        }
        r.at = end;
    }
    Ok(out)
}

/// One app's key-values: the root holds one map, "appinfo".
fn read_app(r: &mut Reader, strings: Option<&[String]>) -> Option<AppInfo> {
    if r.u8()? != 0x00 {
        return None;
    }
    match strings {
        Some(_) => {
            r.u32()?;
        }
        None => {
            r.cstr()?;
        }
    }
    let kv = read_kv(r, strings, 0)?;
    let text = |path: &[&str]| kv.get(path).unwrap_or_default().to_string();
    Some(AppInfo {
        name: text(&["common", "name"]),
        kind: text(&["common", "type"]).to_lowercase(),
        installdir: text(&["config", "installdir"]),
        linux: text(&["common", "oslist"]).split(',').any(|o| o == "linux"),
        // The store's category "Valve Anti-Cheat enabled".
        vac: kv.has(&["common", "category", "category_8"]),
    })
}

const SHARD_MAGIC: u32 = 0x0756_442a;
const SHARD_HEADER: usize = 44;
const SHARD_ENTRY: usize = 80;
/// The checksum before each app's key-values.
const SHARD_SUM: usize = 20;

/// Reads one file of the `appinfo` folder (format 42): a header, one 80-byte entry per app
/// (its id, where its part is and how long it is), the key names, then each app's part: a
/// checksum and its key-values.
fn parse_shard(data: &[u8], wanted: &HashSet<u32>) -> anyhow::Result<HashMap<u32, AppInfo>> {
    let at = |offset: usize| {
        Reader { data, at: offset }
            .u32()
            .map(|v| v as usize)
            .context("short appinfo")
    };
    let magic = at(0)? as u32;
    anyhow::ensure!(magic == SHARD_MAGIC, "unknown appinfo format {magic:#x}");
    let (apps, index, names, names_len) = (at(16)?, at(20)?, at(24)?, at(28)?);
    anyhow::ensure!(
        apps.checked_mul(SHARD_ENTRY) == Some(index) && SHARD_HEADER + index <= data.len(),
        "bad appinfo index"
    );
    let entries: Vec<(u32, usize, usize)> = data[SHARD_HEADER..SHARD_HEADER + index]
        .chunks_exact(SHARD_ENTRY)
        .filter_map(|e| {
            let mut r = Reader { data: e, at: 0 };
            Some((r.u32()?, r.u32()? as usize, r.u32()? as usize))
        })
        .filter(|(id, _, _)| wanted.is_empty() || wanted.contains(id))
        .collect();
    if entries.is_empty() {
        return Ok(HashMap::new());
    }
    let mut t = Reader {
        data,
        at: SHARD_HEADER + index,
    };
    let mut table = Vec::with_capacity(names.min(1 << 16));
    for _ in 0..names {
        table.push(t.cstr().context("bad string table")?);
    }
    let body = data
        .get(SHARD_HEADER + index + names_len..)
        .context("cut appinfo")?;
    let infos: HashMap<u32, AppInfo> = entries
        .into_iter()
        .filter_map(|(id, from, len)| {
            let data = body.get(from..from.checked_add(len)?)?;
            let mut r = Reader {
                data,
                at: SHARD_SUM,
            };
            Some((id, read_app(&mut r, Some(&table))?))
        })
        .collect();
    // Apps that are there but not understood are a new format, not an empty library.
    anyhow::ensure!(!infos.is_empty(), "no app in it could be read");
    Ok(infos)
}

/// What the Steam in `root` knows about the apps in `wanted` (all when empty). A file that
/// cannot be read costs only its own apps; an error when none could be.
pub fn app_infos(root: &Path, wanted: &HashSet<u32>) -> anyhow::Result<HashMap<u32, AppInfo>> {
    let cache = root.join("appcache");
    let mut out = HashMap::new();
    let (mut read, mut problem) = (false, None);
    for e in std::fs::read_dir(cache.join("appinfo"))
        .into_iter()
        .flatten()
        .flatten()
    {
        let path = e.path();
        if path.extension().is_none_or(|x| x != "vdf") {
            continue;
        }
        let parsed = std::fs::read(&path)
            .map_err(Into::into)
            .and_then(|d| parse_shard(&d, wanted));
        match parsed {
            Ok(infos) => {
                read = true;
                out.extend(infos);
            }
            Err(e) => problem = Some(e),
        }
    }
    if read {
        return Ok(out);
    }
    match std::fs::read(cache.join("appinfo.vdf")) {
        Ok(data) => parse_appinfo(&data, wanted),
        Err(e) => Err(problem.unwrap_or_else(|| e.into())),
    }
    .context(UNREADABLE)
}

/// Takes out what Steam says is a program, a soundtrack or a video, not a game. An app
/// Steam's app info does not know stays.
pub(crate) fn drop_programs(games: &mut Vec<arkor_core::Game>) {
    let ids: HashSet<u32> = games.iter().filter_map(|g| g.id.id.parse().ok()).collect();
    if ids.is_empty() {
        return;
    }
    let mut kinds: HashMap<u32, String> = HashMap::new();
    for root in steam_roots() {
        for (id, info) in app_infos(&root, &ids).unwrap_or_default() {
            kinds.entry(id).or_insert(info.kind);
        }
    }
    games.retain(|g| {
        g.id.id
            .parse()
            .ok()
            .and_then(|id: u32| kinds.get(&id))
            .is_none_or(|kind| is_playable(kind))
    });
}

fn is_playable(kind: &str) -> bool {
    !matches!(
        kind,
        "application" | "tool" | "config" | "music" | "video" | "series" | "episode" | "hardware"
    )
}

/// What an error says when Steam's app info could not be read.
pub const UNREADABLE: &str = "Steam's list of games could not be read";

/// The Steam folder in use (the first one found).
pub fn root() -> Option<PathBuf> {
    steam_roots().into_iter().next()
}

/// The account Steam logs in with: (SteamID64, its name), from `config/loginusers.vdf`.
pub fn account() -> Option<(String, String)> {
    let text = std::fs::read_to_string(root()?.join("config/loginusers.vdf")).ok()?;
    let doc = vdf::parse(&text).ok()?;
    let users = doc.obj("users")?;
    let mut best: Option<(String, String, u64)> = None;
    for (id, v) in &users.0 {
        if let vdf::Value::Obj(u) = v {
            let recent = u.str("mostrecent") == Some("1");
            let time: u64 = u.str("timestamp").and_then(|t| t.parse().ok()).unwrap_or(0);
            let rank = if recent { u64::MAX } else { time };
            if best.as_ref().is_none_or(|b| rank > b.2) {
                best = Some((
                    id.clone(),
                    u.str("personaname").unwrap_or_default().to_string(),
                    rank,
                ));
            }
        }
    }
    best.map(|(id, name, _)| (id, name))
}

/// The games in the account's library: the apps Steam keeps library pictures for, that
/// its app info calls games. Sorted by name.
pub fn games() -> anyhow::Result<Vec<(u32, AppInfo)>> {
    games_in(&root().context("Steam is not installed")?)
}

fn games_in(root: &Path) -> anyhow::Result<Vec<(u32, AppInfo)>> {
    let ids: HashSet<u32> = std::fs::read_dir(root.join("appcache/librarycache"))
        .context("Steam has no library cache yet (open Steam once)")?
        .flatten()
        .filter_map(|e| e.file_name().to_str()?.parse().ok())
        .collect();
    // `app_infos` takes no ids as all of them.
    if ids.is_empty() {
        return Ok(Vec::new());
    }
    let mut out: Vec<(u32, AppInfo)> = app_infos(root, &ids)?
        .into_iter()
        .filter(|(id, i)| i.kind == "game" && !i.name.is_empty() && !is_runtime(*id, &i.name))
        .collect();
    out.sort_by_key(|(_, i)| i.name.to_lowercase());
    Ok(out)
}

fn is_runtime(appid: u32, name: &str) -> bool {
    [228980, 1070560, 1391110, 1628350, 4183110].contains(&appid)
        || name.starts_with("Proton")
        || name.starts_with("Steam Linux Runtime")
}

/// What an installation stands at, from its `appmanifest_<id>.acf`.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Progress {
    pub state: u32,
    pub done: u64,
    pub total: u64,
    /// What is put together of the files so far, and all of it.
    pub staged: u64,
    pub to_stage: u64,
}

impl Progress {
    /// Installed, but Steam wants to update it before it is played.
    pub fn needs_update(&self) -> bool {
        self.state & 4 != 0 && self.state & 2 != 0
    }

    /// The user paused it: Steam leaves it alone until it is told to go on.
    pub fn held(&self) -> bool {
        self.state & 512 != 0
    }

    /// Something is left to do: an installation or an update.
    pub fn unfinished(&self) -> bool {
        self.state & 2 != 0
    }

    /// Fully installed and up to date.
    pub fn installed(&self) -> bool {
        self.state & 4 != 0 && self.state & 2 == 0
    }
}

/// The manifest of `appid` in any library folder.
pub fn manifest(appid: u32) -> Option<PathBuf> {
    let root = root()?;
    library_folders(&root)
        .ok()?
        .into_iter()
        .map(|l| l.join(format!("steamapps/appmanifest_{appid}.acf")))
        .find(|p| p.is_file())
}

/// Whether another game's manifest beside `manifest` names the same install folder.
pub fn folder_shared(manifest: &Path, installdir: &str) -> bool {
    let Some(dir) = manifest.parent() else {
        return true;
    };
    std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .any(|e| {
            let path = e.path();
            path != manifest
                && path.extension().is_some_and(|x| x == "acf")
                && std::fs::read_to_string(&path)
                    .ok()
                    .and_then(|t| vdf::parse(&t).ok())
                    .and_then(|d| Some(d.obj("appstate")?.str("installdir")?.to_string()))
                    .is_some_and(|d| d.eq_ignore_ascii_case(installdir))
        })
}

/// One app's `appmanifest_<id>.acf`.
#[derive(Debug, Clone, PartialEq)]
pub struct Manifest {
    pub appid: u32,
    pub name: String,
    pub path: PathBuf,
    /// The name of its folder in the library's `common` folder.
    pub folder: String,
    pub progress: Progress,
    /// Proton, a runtime: part of Steam, not a game.
    pub runtime: bool,
}

pub fn read_manifest(path: PathBuf) -> Option<Manifest> {
    let text = std::fs::read_to_string(&path).ok()?;
    let doc = vdf::parse(&text).ok()?;
    let app = doc.obj("appstate")?;
    let num = |k: &str| app.str(k).and_then(|v| v.parse::<u64>().ok()).unwrap_or(0);
    let appid = num("appid") as u32;
    let name = app.str("name").unwrap_or_default().to_string();
    Some(Manifest {
        appid,
        runtime: is_runtime(appid, &name),
        name,
        path,
        folder: app.str("installdir").unwrap_or_default().to_string(),
        progress: Progress {
            state: num("stateflags") as u32,
            done: num("bytesdownloaded"),
            total: num("bytestodownload"),
            staged: num("bytesstaged"),
            to_stage: num("bytestostage"),
        },
    })
}

/// Every app in Steam's library folders.
pub fn manifests() -> Vec<Manifest> {
    let folders = root()
        .and_then(|r| library_folders(&r).ok())
        .unwrap_or_default();
    let mut out: Vec<Manifest> = Vec::new();
    for folder in folders {
        let files = std::fs::read_dir(folder.join("steamapps"));
        for e in files.into_iter().flatten().flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            if name.starts_with("appmanifest_")
                && name.ends_with(".acf")
                && let Some(m) = read_manifest(e.path())
                && !out.iter().any(|o| o.appid == m.appid)
            {
                out.push(m);
            }
        }
    }
    out
}

pub fn progress(appid: u32) -> Option<Progress> {
    read_manifest(manifest(appid)?).map(|m| m.progress)
}

/// A manifest that tells Steam, when it starts, to install the app into `library`
/// (Steam then downloads it without asking). Written only when none exists.
pub fn write_install_manifest(
    library: &Path,
    appid: u32,
    info: &AppInfo,
    owner: &str,
) -> anyhow::Result<PathBuf> {
    let dir = library.join("steamapps");
    std::fs::create_dir_all(&dir)?;
    let path = dir.join(format!("appmanifest_{appid}.acf"));
    anyhow::ensure!(!path.exists(), "Steam already knows this game");
    let installdir = if info.installdir.is_empty() {
        info.name.clone()
    } else {
        info.installdir.clone()
    };
    let clean = |s: &str| s.replace(['"', '\\'], "");
    let text = format!(
        "\"AppState\"\n{{\n\t\"appid\"\t\t\"{appid}\"\n\t\"Universe\"\t\t\"1\"\n\t\"name\"\t\t\"{}\"\n\t\"StateFlags\"\t\t\"1026\"\n\t\"installdir\"\t\t\"{}\"\n\t\"LastUpdated\"\t\t\"0\"\n\t\"SizeOnDisk\"\t\t\"0\"\n\t\"buildid\"\t\t\"0\"\n\t\"LastOwner\"\t\t\"{}\"\n\t\"BytesToDownload\"\t\t\"0\"\n\t\"BytesDownloaded\"\t\t\"0\"\n\t\"AutoUpdateBehavior\"\t\t\"0\"\n\t\"AllowOtherDownloadsWhileRunning\"\t\t\"0\"\n\t\"ScheduledAutoUpdate\"\t\t\"0\"\n}}\n",
        clean(&info.name),
        clean(&installdir),
        clean(owner),
    );
    std::fs::write(&path, text)?;
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A v29 appinfo with one app, built by hand.
    fn sample() -> Vec<u8> {
        let strings = ["appinfo", "common", "name", "type", "config", "installdir"];
        let mut kv = Vec::new();
        let key = |kv: &mut Vec<u8>, i: u32| kv.extend(i.to_le_bytes());
        kv.push(0x00);
        key(&mut kv, 0);
        kv.push(0x00);
        key(&mut kv, 1);
        kv.push(0x01);
        key(&mut kv, 2);
        kv.extend(b"Portal 2\0");
        kv.push(0x01);
        key(&mut kv, 3);
        kv.extend(b"Game\0");
        kv.push(0x02);
        key(&mut kv, 5);
        kv.extend(7u32.to_le_bytes());
        kv.push(0x08);
        kv.push(0x00);
        key(&mut kv, 4);
        kv.push(0x01);
        key(&mut kv, 5);
        kv.extend(b"Portal 2\0");
        kv.push(0x08);
        kv.push(0x08);
        kv.push(0x08);
        let mut entry = vec![0u8; 60];
        entry.extend(&kv);
        let mut out = Vec::new();
        out.extend(0x0756_4429u32.to_le_bytes());
        out.extend(1u32.to_le_bytes());
        out.extend(0u64.to_le_bytes());
        out.extend(620u32.to_le_bytes());
        out.extend((entry.len() as u32).to_le_bytes());
        out.extend(&entry);
        out.extend(0u32.to_le_bytes());
        let table = out.len() as u64;
        out[8..16].copy_from_slice(&table.to_le_bytes());
        out.extend((strings.len() as u32).to_le_bytes());
        for s in strings {
            out.extend(s.as_bytes());
            out.push(0);
        }
        out
    }

    #[test]
    fn reads_names_kinds_and_folders() {
        let infos = parse_appinfo(&sample(), &HashSet::new()).unwrap();
        let p = &infos[&620];
        assert_eq!(
            (p.name.as_str(), p.kind.as_str(), p.installdir.as_str()),
            ("Portal 2", "game", "Portal 2")
        );
        assert!(parse_appinfo(&sample(), &[1u32].into()).unwrap().is_empty());
    }

    #[test]
    fn programs_are_not_games() {
        for kind in ["game", "demo", "beta", "mod", ""] {
            assert!(is_playable(kind), "{kind}");
        }
        for kind in ["application", "tool", "music"] {
            assert!(!is_playable(kind), "{kind}");
        }
    }

    /// The same app as a file of the `appinfo` folder.
    fn shard() -> Vec<u8> {
        let old = sample();
        let table = u64::from_le_bytes(old[8..16].try_into().unwrap()) as usize;
        // Past the file's header and the app's: up to the closing zero id.
        let kv = &old[16 + 8 + 60..table - 4];
        let names = &old[table + 4..];
        let mut out = Vec::new();
        for v in [SHARD_MAGIC, 1, 0x6c, 256, 1, 80, 6, names.len() as u32] {
            out.extend(v.to_le_bytes());
        }
        out.resize(SHARD_HEADER, 0);
        for v in [620, 0, (SHARD_SUM + kv.len()) as u32] {
            out.extend(v.to_le_bytes());
        }
        out.resize(SHARD_HEADER + SHARD_ENTRY, 0);
        out.extend(names);
        out.extend([0xab; SHARD_SUM]);
        out.extend(kv);
        out
    }

    #[test]
    fn reads_the_folder_and_the_old_file() {
        let tmp = tempfile::tempdir().unwrap();
        let cache = tmp.path().join("appcache");
        std::fs::create_dir_all(cache.join("librarycache/620")).unwrap();
        let names = || -> Vec<String> {
            games_in(tmp.path())
                .unwrap()
                .into_iter()
                .map(|(_, i)| i.name)
                .collect()
        };
        let error = games_in(tmp.path()).unwrap_err();
        assert!(format!("{error:#}").contains(UNREADABLE));
        std::fs::write(cache.join("appinfo.vdf"), sample()).unwrap();
        assert_eq!(names(), ["Portal 2"]);
        std::fs::remove_file(cache.join("appinfo.vdf")).unwrap();
        std::fs::create_dir(cache.join("appinfo")).unwrap();
        std::fs::write(cache.join("appinfo/appinfo_6c.vdf"), shard()).unwrap();
        // One broken file does not take the others with it.
        std::fs::write(cache.join("appinfo/appinfo_00.vdf"), b"broken").unwrap();
        assert_eq!(names(), ["Portal 2"]);
    }

    #[test]
    fn a_cut_file_is_an_error_not_a_crash() {
        let whole = shard();
        for n in 0..whole.len() {
            let _ = parse_shard(&whole[..n], &HashSet::new());
        }
        assert_eq!(parse_shard(&whole, &HashSet::new()).unwrap().len(), 1);
    }

    #[test]
    fn writes_a_manifest_once() {
        let tmp = tempfile::tempdir().unwrap();
        let info = AppInfo {
            name: "Portal \"2\"".into(),
            kind: "game".into(),
            ..Default::default()
        };
        let p = write_install_manifest(tmp.path(), 620, &info, "765").unwrap();
        let text = std::fs::read_to_string(&p).unwrap();
        assert!(text.contains("\"StateFlags\"\t\t\"1026\"") && text.contains("\"Portal 2\""));
        assert!(write_install_manifest(tmp.path(), 620, &info, "765").is_err());
    }

    /// Reads the real Steam folder (nothing is written).
    #[test]
    #[ignore]
    fn reads_this_computers_library() {
        let games = games().unwrap();
        println!(
            "{} games, e.g. {:?}",
            games.len(),
            games.iter().take(5).collect::<Vec<_>>()
        );
        println!("account known: {}", account().is_some());
        assert!(!games.is_empty());
    }
}

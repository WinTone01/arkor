//! Which name a game-folder mod should load under. Mods such as OptiScaler are a DLL that
//! poses as one of Windows' own (`dxgi.dll`, `winmm.dll`, `version.dll`…); it only works when
//! the game loads that name and nothing else in its folder uses it. Arkor reads the import
//! tables of the game's program (and of the DLLs beside it that it loads) to tell which
//! graphics API it uses and which names it surely loads, and suggests one.

use std::collections::BTreeSet;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

use anyhow::Context;
use arkor_core::GameId;

use crate::optiscaler::{Manifest, Mod};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Api {
    D3d9,
    D3d10,
    D3d11,
    D3d12,
    Vulkan,
    OpenGl,
}

impl Api {
    fn of(dll: &str) -> Option<Self> {
        Some(match dll {
            "d3d9.dll" => Api::D3d9,
            "d3d10.dll" | "d3d10_1.dll" | "d3d10core.dll" => Api::D3d10,
            "d3d11.dll" => Api::D3d11,
            "d3d12.dll" => Api::D3d12,
            "vulkan-1.dll" => Api::Vulkan,
            "opengl32.dll" => Api::OpenGl,
            _ => return None,
        })
    }

    pub fn name(self) -> &'static str {
        match self {
            Api::D3d9 => "DirectX 9",
            Api::D3d10 => "DirectX 10",
            Api::D3d11 => "DirectX 11",
            Api::D3d12 => "DirectX 12",
            Api::Vulkan => "Vulkan",
            Api::OpenGl => "OpenGL",
        }
    }
}

/// What the program in a game folder looks like.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Look {
    pub exe: Option<PathBuf>,
    pub bits32: bool,
    pub apis: BTreeSet<Api>,
    /// It names DXGI, the part of DirectX 10 and later that shows the picture.
    dxgi: bool,
    /// DLL names (lower case, with `.dll`) the program loads at its start.
    imports: BTreeSet<String>,
}

impl Look {
    fn has(&self, api: Api) -> bool {
        self.apis.contains(&api)
    }

    /// DirectX 10, 11 or 12.
    fn new_directx(&self) -> bool {
        self.dxgi || self.has(Api::D3d10) || self.has(Api::D3d11) || self.has(Api::D3d12)
    }

    /// Vulkan, and never DXGI: a mod called `dxgi.dll` would not be loaded.
    pub fn vulkan_only(&self) -> bool {
        self.has(Api::Vulkan) && !self.new_directx()
    }

    /// An old game (DirectX 9, OpenGL) the frame generation mods do nothing in.
    pub fn too_old(&self) -> bool {
        !self.apis.is_empty() && !self.new_directx() && !self.has(Api::Vulkan)
    }

    /// The newest graphics API it uses.
    pub fn api(&self) -> Option<Api> {
        [Api::D3d12, Api::D3d11, Api::D3d10, Api::Vulkan, Api::D3d9, Api::OpenGl]
            .into_iter()
            .find(|a| self.has(*a))
    }

    fn note(&mut self, dll: &str) {
        self.apis.extend(Api::of(dll));
        self.dxgi |= dll == "dxgi.dll";
    }
}

/// The DLL names in a Windows program's import and delayed import tables, in lower case, and
/// whether it is a 32-bit one. Only its headers and tables are read.
fn imports(file: &Path) -> Option<(Vec<String>, bool)> {
    let mut f = std::fs::File::open(file).ok()?;
    let mut read = |at: u64, len: usize| -> Option<Vec<u8>> {
        f.seek(SeekFrom::Start(at)).ok()?;
        let mut b = Vec::with_capacity(len);
        (&mut f).take(len as u64).read_to_end(&mut b).ok()?;
        Some(b)
    };
    let u16_at = |b: &[u8], at: usize| {
        Some(u16::from_le_bytes(b.get(at..at + 2)?.try_into().ok()?))
    };
    let u32_at = |b: &[u8], at: usize| {
        Some(u32::from_le_bytes(b.get(at..at + 4)?.try_into().ok()?))
    };
    let mz = read(0, 64)?;
    if mz.get(..2)? != b"MZ" {
        return None;
    }
    let pe = u64::from(u32_at(&mz, 60)?);
    let coff = read(pe, 24)?;
    if coff.get(..4)? != b"PE\0\0" {
        return None;
    }
    let sections = usize::from(u16_at(&coff, 6)?);
    let opt_size = usize::from(u16_at(&coff, 20)?);
    let opt = read(pe + 24, opt_size)?;
    let bits32 = u16_at(&opt, 0)? == 0x10b;
    let tables = if bits32 { 96 } else { 112 };
    let table = read(pe + 24 + opt_size as u64, sections * 40)?;
    // Where a virtual address is in the file.
    let place = |rva: u32| -> Option<u64> {
        (0..sections).find_map(|n| {
            let s = n * 40;
            let start = u32_at(&table, s + 12)?;
            let size = u32_at(&table, s + 16)?;
            let inside = rva.checked_sub(start)?;
            (inside < size).then_some(u64::from(u32_at(&table, s + 20)?) + u64::from(inside))
        })
    };
    let mut names = Vec::new();
    // (data directory, size of one entry, where its name's address is)
    for (dir, step, name_at) in [(1usize, 20usize, 12usize), (13, 32, 4)] {
        let Some(at) = u32_at(&opt, tables + dir * 8).filter(|a| *a != 0).and_then(place) else {
            continue;
        };
        for n in 0..512 {
            let Some(name) = read(at + (n * step) as u64, step)
                .and_then(|e| u32_at(&e, name_at))
                .filter(|a| *a != 0)
                .and_then(place)
                .and_then(|p| read(p, 128))
            else {
                break;
            };
            let end = name.iter().position(|b| *b == 0).unwrap_or(name.len());
            names.push(String::from_utf8_lossy(&name[..end]).to_ascii_lowercase());
        }
    }
    Some((names, bits32))
}

/// DLL names of graphics APIs written anywhere in a program (ASCII or UTF-16): games often
/// load them by name only once they run.
fn named_in(bytes: &[u8]) -> BTreeSet<String> {
    let text: Vec<u8> = bytes.iter().copied().filter(|b| *b != 0).collect();
    let re = regex::bytes::Regex::new(
        r"(?i-u)(dxgi|d3d9|d3d10|d3d10_1|d3d11|d3d12|vulkan-1|opengl32)\.dll",
    )
    .expect("a valid pattern");
    re.find_iter(&text)
        .map(|m| String::from_utf8_lossy(m.as_bytes()).to_ascii_lowercase())
        .collect()
}

/// Looks at the program in `dir` (its largest `.exe` that is no helper). Blocking: may read the whole program.
pub fn look(dir: &Path) -> Look {
    // The folder's files by their lower-case names.
    let files: std::collections::BTreeMap<String, PathBuf> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| (e.file_name().to_string_lossy().to_lowercase(), e.path()))
        .collect();
    let mut look = Look::default();
    let Some(exe) = files
        .iter()
        .filter(|(n, _)| n.ends_with(".exe"))
        // Beside a Unity game these are larger than its own small program.
        .filter(|(n, _)| !["crash", "unins", "setup"].iter().any(|x| n.contains(x)))
        .map(|(_, p)| p.clone())
        .max_by_key(|p| std::fs::metadata(p).map(|m| m.len()).unwrap_or(0))
    else {
        return look;
    };
    look.exe = Some(exe.clone());
    let mut seen = BTreeSet::new();
    let mut todo = vec![exe.clone()];
    while let Some(file) = todo.pop() {
        let Some((names, bits32)) = imports(&file) else {
            continue;
        };
        if file == exe {
            look.bits32 = bits32;
        }
        for name in names {
            look.note(&name);
            // One of the game's own DLLs (Unity keeps everything in UnityPlayer.dll).
            if let Some(own) = files.get(&name)
                && seen.insert(name.clone())
            {
                todo.push(own.clone());
            }
            look.imports.insert(name);
        }
    }
    if look.apis.is_empty() && !look.dxgi {
        // Its picture may come from a part it loads only once it runs (`directx.hdll`).
        for (_, file) in files.iter().filter(|(n, _)| n.ends_with("dll")) {
            for name in imports(file).map(|(names, _)| names).unwrap_or_default() {
                look.note(&name);
            }
        }
    }
    if !look.new_directx()
        && let Ok(bytes) = std::fs::read(&exe)
    {
        for name in named_in(&bytes) {
            look.note(&name);
        }
    }
    look
}

/// Who uses a name already.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum By {
    /// A mod Arkor installed.
    Mod(&'static str),
    /// A file in the game folder that is not Arkor's.
    File,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Why {
    /// The mod's usual name, and the game is a DirectX one.
    Usual,
    /// A Vulkan game, which never loads `dxgi.dll`.
    Vulkan,
    /// The first choice is in use.
    InUse(&'static str, By),
    /// The game's program did not say; the mod's usual name.
    Unknown,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Advice {
    /// The name to use, without `.dll`; `None` when every one is in use.
    pub name: Option<&'static str>,
    pub why: Why,
    /// The program itself loads this name at its start.
    pub sure: bool,
    /// Names in use, with who uses them.
    pub taken: Vec<(&'static str, By)>,
}

/// Which of `names` are in use in `dir`; `mods` are Arkor's mods of the game with their DLLs.
pub fn taken(
    dir: &Path,
    names: &[&'static str],
    mods: &[(&'static str, &str)],
) -> Vec<(&'static str, By)> {
    names
        .iter()
        .filter_map(|n| {
            let dll = format!("{n}.dll");
            let by = mods
                .iter()
                .find(|(_, d)| d.eq_ignore_ascii_case(&dll))
                .map(|(m, _)| By::Mod(m))
                .or_else(|| dir.join(&dll).exists().then_some(By::File))?;
            Some((*n, by))
        })
        .collect()
}

/// The best of `names` (the mod's usual one first) for a game that looks like `look`.
pub fn advise(look: &Look, names: &[&'static str], taken: Vec<(&'static str, By)>) -> Advice {
    let loads = |n: &str| look.imports.contains(&format!("{n}.dll"));
    let vulkan = look.vulkan_only() && names.contains(&"dxgi");
    let mut order = names.to_vec();
    if vulkan {
        order.retain(|n| *n != "dxgi");
        order.sort_by_key(|n| !loads(n));
        order.push("dxgi");
    } else if let Some(rest) = order.get_mut(1..) {
        rest.sort_by_key(|n| !loads(n));
    }
    let user = |n: &str| taken.iter().find(|(t, _)| *t == n).map(|(_, by)| by.clone());
    let name = order.iter().copied().find(|n| user(n).is_none());
    let why = match order.first().and_then(|n| Some((*n, user(n)?))) {
        Some((first, by)) => Why::InUse(first, by),
        None if vulkan => Why::Vulkan,
        None if look.apis.is_empty() && !look.dxgi => Why::Unknown,
        None => Why::Usual,
    };
    Advice {
        name,
        why,
        sure: name.is_some_and(loads),
        taken,
    }
}

/// ReShade's names for such a game, the best first: it poses as the graphics API itself.
pub fn reshade_names(look: &Look) -> Vec<&'static str> {
    let mut names = Vec::new();
    if look.new_directx() {
        names.push("dxgi");
        for (api, name) in [(Api::D3d12, "d3d12"), (Api::D3d11, "d3d11")] {
            if look.has(api) {
                names.push(name);
            }
        }
    } else if look.has(Api::D3d9) {
        names.push("d3d9");
    } else if look.has(Api::OpenGl) {
        names.push("opengl32");
    } else {
        names.push("dxgi");
    }
    names
}

/// The name for `id`'s mod in `dir`: looks at the game and at what is there. Blocking.
pub fn suggest(
    id: &GameId,
    dir: &Path,
    names: &[&'static str],
) -> anyhow::Result<&'static str> {
    let mods: Vec<(&'static str, String)> = Mod::ALL
        .into_iter()
        .filter_map(|m| Some((m.name(), Manifest::load_mod(m, id).ok()??.dll)))
        .collect();
    let mods: Vec<(&'static str, &str)> = mods.iter().map(|(n, d)| (*n, d.as_str())).collect();
    advise(&look(dir), names, taken(dir, names, &mods))
        .name
        .context("every name this mod can load as is in use in the game folder")
}

#[cfg(test)]
mod tests {
    use super::*;

    const NAMES: [&str; 4] = ["dxgi", "winmm", "version", "dbghelp"];

    /// A small 64-bit program that imports `dlls` (and `delayed` ones), then holds `text`.
    fn program(dlls: &[&str], delayed: &[&str], text: &[u8]) -> Vec<u8> {
        const BASE: u32 = 0x1000;
        let mut body = vec![0u8; (dlls.len() + 1) * 20 + (delayed.len() + 1) * 32];
        let delay_at = (dlls.len() + 1) * 20;
        for (n, dll) in dlls.iter().enumerate() {
            let at = BASE + body.len() as u32;
            body[n * 20 + 12..n * 20 + 16].copy_from_slice(&at.to_le_bytes());
            body.extend(dll.as_bytes());
            body.push(0);
        }
        for (n, dll) in delayed.iter().enumerate() {
            let at = BASE + body.len() as u32;
            let e = delay_at + n * 32 + 4;
            body[e..e + 4].copy_from_slice(&at.to_le_bytes());
            body.extend(dll.as_bytes());
            body.push(0);
        }
        body.extend(text);
        let mut b = vec![0u8; 0x400];
        b[..2].copy_from_slice(b"MZ");
        b[60] = 0x80;
        b[0x80..0x84].copy_from_slice(b"PE\0\0");
        b[0x84..0x86].copy_from_slice(&0x8664u16.to_le_bytes());
        b[0x86] = 1;
        b[0x94] = 240;
        let opt = 0x98;
        b[opt..opt + 2].copy_from_slice(&0x20bu16.to_le_bytes());
        b[opt + 112 + 8..opt + 112 + 12].copy_from_slice(&BASE.to_le_bytes());
        let delay = BASE + delay_at as u32;
        b[opt + 112 + 104..opt + 112 + 108].copy_from_slice(&delay.to_le_bytes());
        let sec = opt + 240;
        b[sec + 12..sec + 16].copy_from_slice(&BASE.to_le_bytes());
        b[sec + 16..sec + 20].copy_from_slice(&(body.len() as u32).to_le_bytes());
        b[sec + 20..sec + 24].copy_from_slice(&0x400u32.to_le_bytes());
        b.extend(body);
        b
    }

    fn game(files: &[(&str, Vec<u8>)]) -> tempfile::TempDir {
        let tmp = tempfile::tempdir().unwrap();
        for (name, bytes) in files {
            std::fs::write(tmp.path().join(name), bytes).unwrap();
        }
        tmp
    }

    fn advice(dir: &Path, mods: &[(&'static str, &str)]) -> Advice {
        advise(&look(dir), &NAMES, taken(dir, &NAMES, mods))
    }

    #[test]
    fn a_directx_game_gets_dxgi_unless_it_is_in_use() {
        let g = game(&[("Game.exe", program(&["KERNEL32.dll", "VERSION.dll"], &["d3d11.dll"], b""))]);
        let a = advice(g.path(), &[]);
        assert_eq!((a.name, &a.why, a.sure), (Some("dxgi"), &Why::Usual, false));
        // Another mod has it: a name the game loads itself comes before `winmm`.
        let a = advice(g.path(), &[("ReShade", "dxgi.dll")]);
        assert_eq!(a.name, Some("version"));
        assert_eq!(a.why, Why::InUse("dxgi", By::Mod("ReShade")));
        assert!(a.sure);
        // A file that is not Arkor's.
        std::fs::write(g.path().join("dxgi.dll"), "x").unwrap();
        std::fs::write(g.path().join("version.dll"), "x").unwrap();
        let a = advice(g.path(), &[]);
        assert_eq!((a.name, a.why), (Some("winmm"), Why::InUse("dxgi", By::File)));
    }

    #[test]
    fn a_vulkan_game_does_not_get_dxgi() {
        let g = game(&[("Game.exe", program(&["vulkan-1.dll", "WINMM.dll"], &[], b""))]);
        let a = advice(g.path(), &[]);
        assert_eq!((a.name, a.why, a.sure), (Some("winmm"), Why::Vulkan, true));
        // One that can also start DirectX 12, by a name in its text (UTF-16).
        let wide: Vec<u8> = b"D3D12.dll".iter().flat_map(|b| [*b, 0]).collect();
        let g = game(&[("Game.exe", program(&["vulkan-1.dll"], &[], &wide))]);
        assert_eq!(advice(g.path(), &[]).name, Some("dxgi"));
    }

    #[test]
    fn follows_the_games_own_dlls() {
        let g = game(&[
            ("Game.exe", program(&["UnityPlayer.dll"], &[], b"")),
            ("UnityCrashHandler64.exe", program(&["d3d9.dll"], &[], &[1; 4096])),
            ("UnityPlayer.dll", program(&["opengl32.dll", "winmm.dll"], &["d3d12.dll"], b"")),
        ]);
        let l = look(g.path());
        assert_eq!(l.api(), Some(Api::D3d12));
        assert!(l.imports.contains("winmm.dll") && !l.bits32 && !l.too_old());
        assert_eq!(reshade_names(&l), ["dxgi", "d3d12"]);
    }

    #[test]
    fn looks_into_parts_loaded_later() {
        let g = game(&[
            ("Game.exe", program(&["libhl.dll"], &[], b"")),
            ("directx.hdll", program(&["D3D11.dll"], &[], b"")),
        ]);
        assert_eq!(look(g.path()).api(), Some(Api::D3d11));
    }

    #[test]
    fn old_and_unreadable_programs() {
        let g = game(&[("Game.exe", program(&["d3d9.dll"], &[], b""))]);
        let l = look(g.path());
        assert!(l.too_old());
        assert_eq!(reshade_names(&l), ["d3d9"]);
        let g = game(&[("Game.exe", b"MZ but no more".to_vec())]);
        let a = advice(g.path(), &[]);
        assert_eq!((a.name, a.why), (Some("dxgi"), Why::Unknown));
        assert_eq!(look(Path::new("/nonexistent")), Look::default());
    }
}

//! Where a Linux game runs best when the choice is left to Arkor: in Steam Runtime 4, or
//! directly when it needs libraries only this system has. Read from the game's files each
//! time (nothing is saved), so an update of the game or the runtime is taken into account.
//!
//! It says nothing about the sandbox: that is a setting of its own and stays as it is.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use arkor_core::profile::{DEFAULT_RUNTIME, NO_RUNTIME};

use crate::elf::{self, Elf};

/// The runtimes to choose from, as `linux_runtime` names them.
pub const RUNTIMES: [&str; 4] = [DEFAULT_RUNTIME, "umu-sniper", "umu-soldier", "umu-scout"];

/// The start of the line in a launch log that says where the game ran.
pub const RAN_IN: &str = "arkor: the Linux game runs in ";

/// A runtime's name; `None` for running directly.
pub fn label(value: &str) -> Option<&'static str> {
    Some(match value {
        DEFAULT_RUNTIME => "Steam Runtime 4",
        "umu-sniper" => "Steam Runtime 3 (Sniper)",
        "umu-soldier" => "Steam Runtime 2 (Soldier)",
        "umu-scout" => "Steam Runtime 1 (Scout)",
        _ => return None,
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Why {
    /// Everything it needs is in there.
    Complete,
    /// A script or an AppImage: its needs are not in its file.
    Unreadable,
    /// The runtime lacks some, and this system has them all.
    OnlyHere,
    /// Neither has everything: the default.
    Missing,
    /// The runtime is not there to look at.
    NoRuntime,
}

/// Something the game needs and the default runtime does not have.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Lack {
    /// `libgtk-3.so.0`, or a version (`GLIBC_2.44`).
    pub name: String,
    /// This system has it.
    pub here: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Choice {
    /// One of `RUNTIMES`, or `NO_RUNTIME` to run directly.
    pub value: &'static str,
    pub why: Why,
    pub lacks: Vec<Lack>,
}

/// The libraries of one place, for one kind of program.
#[derive(Debug, Default, Clone)]
struct Libs {
    names: BTreeSet<String>,
    /// The newest `GLIBC_` and `GLIBCXX_` versions; `None`: not known, so not judged.
    glibc: Option<Version>,
    glibcxx: Option<Version>,
}

type Version = Vec<u32>;

fn version(text: &str) -> Option<Version> {
    text.split('.').map(|p| p.parse().ok()).collect()
}

impl Libs {
    fn has_version(&self, name: &str) -> bool {
        let (max, wanted) = if let Some(v) = name.strip_prefix("GLIBC_") {
            (&self.glibc, v)
        } else if let Some(v) = name.strip_prefix("GLIBCXX_") {
            (&self.glibcxx, v)
        } else {
            return true;
        };
        match (max, version(wanted)) {
            (Some(max), Some(wanted)) => *max >= wanted,
            // `GLIBC_PRIVATE` and the like.
            _ => true,
        }
    }

    fn has(&self, name: &str) -> bool {
        match name.starts_with("GLIBC") {
            true => self.has_version(name),
            false => self.names.contains(name),
        }
    }
}

/// The graphics drivers' libraries, which every runtime takes from this system.
fn driver(name: &str) -> bool {
    [
        "libGL.",
        "libGLX",
        "libGLES",
        "libGLdispatch",
        "libOpenGL.",
        "libEGL",
        "libOpenCL.",
        "libnvidia",
        "libcuda",
        "libnvcuvid",
        "libnvoptix",
        "libdrm",
        "libgbm.",
        "libva.",
        "libva-",
        "libvdpau.",
        "libvulkan.",
    ]
    .iter()
    .any(|p| name.starts_with(p))
}

// ---- What the game needs ----

/// What is not found beside the game: library names and symbol versions.
#[derive(Debug, Default, PartialEq, Eq)]
struct Needs {
    bits64: bool,
    names: BTreeSet<String>,
    /// Found only through the program's own paths into this system's folders.
    by_path: BTreeSet<String>,
}

/// Folders that are the runtime's own inside it, whatever this system has there.
fn of_system(dir: &Path) -> bool {
    ["/usr", "/lib", "/lib32", "/lib64", "/bin", "/sbin", "/etc"]
        .iter()
        .any(|s| dir.starts_with(s))
}

/// A path of `RPATH`, `RUNPATH` or `LD_LIBRARY_PATH` for a file in `origin`.
fn expand(path: &str, origin: &Path, bits64: bool) -> PathBuf {
    let origin = origin.to_string_lossy();
    let lib = if bits64 { "lib64" } else { "lib" };
    let platform = if bits64 { "x86_64" } else { "i686" };
    let mut out = path.to_string();
    for (name, value) in [("ORIGIN", &*origin), ("LIB", lib), ("PLATFORM", platform)] {
        out = out
            .replace(&format!("${{{name}}}"), value)
            .replace(&format!("${name}"), value);
    }
    PathBuf::from(out)
}

/// Follows the program and the libraries it brings along as the loader would.
fn needs(exe: &Path, program: Elf, library_path: &[String]) -> Needs {
    let bits64 = program.bits64;
    let mut out = Needs {
        bits64,
        ..Needs::default()
    };
    let origin = |file: &Path| file.parent().unwrap_or(Path::new("/")).to_path_buf();
    let mut seen: BTreeSet<String> = BTreeSet::new();
    // A file, and the RPATHs it inherits.
    let mut open = vec![(exe.to_path_buf(), program, Vec::<PathBuf>::new())];
    while let Some((file, elf, inherited)) = open.pop() {
        let dir = origin(&file);
        let own = |paths: &[String]| -> Vec<PathBuf> {
            paths.iter().map(|p| expand(p, &dir, bits64)).collect()
        };
        out.names.extend(
            elf.versions
                .iter()
                .filter(|v| v.starts_with("GLIBC_") || v.starts_with("GLIBCXX_"))
                .cloned(),
        );
        let mut rpaths = own(&elf.rpath);
        rpaths.extend(inherited);
        let mut places = match elf.runpath.is_empty() {
            true => rpaths.clone(),
            false => Vec::new(),
        };
        places.extend(library_path.iter().map(|p| expand(p, &origin(exe), bits64)));
        places.extend(own(&elf.runpath));
        for name in elf.needed {
            // One library of a name is loaded once.
            if seen.len() > 2000 || !seen.insert(name.clone()) {
                continue;
            }
            let found = match name.contains('/') {
                true => Some(PathBuf::from(&name)),
                false => places.iter().map(|d| d.join(&name)).find(|f| {
                    f.is_absolute() && elf::read(f).is_some_and(|e| e.x86 && e.bits64 == bits64)
                }),
            };
            match found {
                Some(f) if of_system(&f) => {
                    out.by_path.insert(name.clone());
                    out.names.insert(name);
                }
                Some(f) => match elf::read(&f) {
                    Some(e) => open.push((f, e, rpaths.clone())),
                    None => {
                        out.names.insert(name);
                    }
                },
                None => {
                    out.names.insert(name);
                }
            }
        }
    }
    out
}

/// The loader itself, and what the kernel provides.
fn always(name: &str) -> bool {
    name.starts_with("ld-linux") || name.starts_with("linux-vdso") || name.starts_with("linux-gate")
}

fn decide(needs: &Needs, runtimes: &[(&'static str, Libs)], here: &Libs) -> Choice {
    let on_system = |n: &str| here.has(n) || needs.by_path.contains(n) || always(n);
    let in_runtime = |libs: &Libs, n: &str| {
        // A runtime uses this system's C library when it is the newer one.
        let version = n.starts_with("GLIBC") && here.has(n);
        libs.has(n) || version || always(n) || (driver(n) && here.has(n))
    };
    let lacks = |libs: &Libs| -> Vec<Lack> {
        needs
            .names
            .iter()
            .filter(|n| !in_runtime(libs, n))
            .map(|n| Lack {
                name: n.clone(),
                here: on_system(n),
            })
            .collect()
    };
    let all_here = needs.names.iter().all(|n| on_system(n));
    let Some((_, first)) = runtimes.iter().find(|(r, _)| *r == DEFAULT_RUNTIME) else {
        return Choice {
            // Could not be downloaded: maybe it goes without.
            value: if all_here {
                NO_RUNTIME
            } else {
                DEFAULT_RUNTIME
            },
            why: Why::NoRuntime,
            lacks: Vec::new(),
        };
    };
    let lacking = lacks(first);
    let (value, why) = if lacking.is_empty() {
        (DEFAULT_RUNTIME, Why::Complete)
    } else if all_here {
        (NO_RUNTIME, Why::OnlyHere)
    } else if let Some((other, _)) = runtimes.iter().find(|(_, l)| lacks(l).is_empty()) {
        (*other, Why::Complete)
    } else {
        (DEFAULT_RUNTIME, Why::Missing)
    };
    Choice {
        value,
        why,
        lacks: lacking,
    }
}

// ---- What there is ----

/// The newest version named `prefix` in a library's file (`GLIBC_2.41`).
fn newest(file: &Path, prefix: &str) -> Option<Version> {
    let bytes = std::fs::read(file).ok()?;
    let p = prefix.as_bytes();
    let mut best = None;
    let mut at = 0;
    while let Some(i) = bytes[at..].iter().position(|b| *b == p[0]) {
        at += i;
        if bytes[at..].starts_with(p) {
            let rest = &bytes[at + p.len()..];
            let end = rest
                .iter()
                .position(|b| !(b.is_ascii_digit() || *b == b'.'))
                .unwrap_or(0);
            // A whole name, not one with something after it (`GLIBC_2.2.5@`).
            if rest.get(end) == Some(&0) {
                let v = std::str::from_utf8(&rest[..end]).ok().and_then(version);
                best = best.max(v);
            }
        }
        at += 1;
    }
    best
}

fn folder_of(bits64: bool) -> &'static str {
    match bits64 {
        true => "x86_64-linux-gnu",
        false => "i386-linux-gnu",
    }
}

fn umu_dir() -> Option<PathBuf> {
    Some(dirs::data_dir()?.join("umu"))
}

/// The folder umu keeps a runtime in; `None` when it is not (completely) there.
pub fn installed(value: &str) -> Option<PathBuf> {
    installed_in(&umu_dir()?, value)
}

fn installed_in(umu: &Path, value: &str) -> Option<PathBuf> {
    let folder = match value {
        DEFAULT_RUNTIME => "steamrt4",
        "umu-sniper" => "steamrt3",
        // Both run in Soldier's container.
        "umu-soldier" | "umu-scout" => "steamrt2",
        _ => return None,
    };
    let dir = umu.join(folder);
    dir.join("_v2-entry-point").is_file().then_some(dir)
}

/// The runtime's files under `usr`, from the list that comes with it.
fn listing(runtime: &Path) -> Option<(PathBuf, String)> {
    use std::io::Read;
    let platform = std::fs::read_dir(runtime)
        .ok()?
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.join("usr-mtree.txt.gz").is_file())
        .max()?;
    let file = std::fs::File::open(platform.join("usr-mtree.txt.gz")).ok()?;
    let mut text = String::new();
    flate2::read::GzDecoder::new(file)
        .take(64 * 1024 * 1024)
        .read_to_string(&mut text)
        .ok()?;
    Some((platform.join("files"), text))
}

/// The names right in `folder` of a listing.
fn names_in(listing: &str, folder: &str) -> BTreeSet<String> {
    let start = format!("./{folder}/");
    listing
        .lines()
        .filter_map(|l| l.strip_prefix(&start)?.split(' ').next())
        .filter(|n| !n.contains('/'))
        .map(String::from)
        .collect()
}

/// What the program wants of a runtime: libraries of each kind, and its commands.
struct Runtime {
    libs64: Libs,
    libs32: Libs,
    commands: BTreeSet<String>,
}

/// Read once for each version of a runtime.
fn runtime(value: &str) -> Option<Arc<Runtime>> {
    static KEPT: Mutex<BTreeMap<PathBuf, Arc<Runtime>>> = Mutex::new(BTreeMap::new());
    let dir = installed(value)?;
    let (files, list) = {
        let platform = std::fs::read_dir(&dir)
            .ok()?
            .flatten()
            .map(|e| e.path().join("files"))
            .filter(|p| p.is_dir())
            .max()?;
        if let Some(r) = KEPT
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(&platform)
        {
            return Some(r.clone());
        }
        listing(&dir)?
    };
    let libs = |bits64: bool| {
        let folder = format!("lib/{}", folder_of(bits64));
        let names = names_in(&list, &folder);
        let cxx = names
            .iter()
            .filter(|n| n.starts_with("libstdc++.so.6."))
            .filter(|n| files.join(&folder).join(n).is_file())
            .max()
            .and_then(|n| newest(&files.join(&folder).join(n), "GLIBCXX_"));
        Libs {
            glibc: newest(&files.join(&folder).join("libc.so.6"), "GLIBC_"),
            glibcxx: cxx,
            names,
        }
    };
    let r = Arc::new(Runtime {
        libs64: libs(true),
        libs32: libs(false),
        commands: names_in(&list, "bin"),
    });
    if r.libs64.names.is_empty() {
        return None;
    }
    KEPT.lock()
        .unwrap_or_else(|e| e.into_inner())
        .insert(files, r.clone());
    Some(r)
}

/// This system's libraries, as its loader knows them.
fn system(bits64: bool) -> Libs {
    let mut found: BTreeMap<String, PathBuf> = BTreeMap::new();
    for program in ["/usr/sbin/ldconfig", "/sbin/ldconfig", "/usr/bin/ldconfig"] {
        if let Ok(out) = std::process::Command::new(program).arg("-p").output()
            && out.status.success()
        {
            found = cache_lines(&String::from_utf8_lossy(&out.stdout), bits64);
            break;
        }
    }
    if found.is_empty() {
        let dirs: &[&str] = match bits64 {
            true => &["/usr/lib64", "/usr/lib/x86_64-linux-gnu", "/usr/lib"],
            false => &["/usr/lib32", "/usr/lib/i386-linux-gnu"],
        };
        for e in dirs
            .iter()
            .filter_map(|d| std::fs::read_dir(d).ok())
            .flatten()
            .flatten()
        {
            let name = e.file_name().to_string_lossy().into_owned();
            if name.contains(".so") {
                found.entry(name).or_insert(e.path());
            }
        }
    }
    let of = |lib: &str, prefix: &str| found.get(lib).and_then(|f| newest(f, prefix));
    Libs {
        glibc: of("libc.so.6", "GLIBC_"),
        glibcxx: of("libstdc++.so.6", "GLIBCXX_"),
        names: found.into_keys().collect(),
    }
}

/// The lines of `ldconfig -p` for one kind of program.
fn cache_lines(text: &str, bits64: bool) -> BTreeMap<String, PathBuf> {
    let mut out = BTreeMap::new();
    for l in text.lines() {
        let Some((name, rest)) = l.trim().split_once(" (") else {
            continue;
        };
        let Some((kind, path)) = rest.split_once(") => ") else {
            continue;
        };
        if kind.starts_with("libc6")
            && kind.contains("x86-64") == bits64
            && !kind.contains("AArch64")
        {
            out.entry(name.to_string())
                .or_insert_with(|| PathBuf::from(path));
        }
    }
    out
}

/// Chooses for `exe`. `library_path` is the game's own `LD_LIBRARY_PATH`. Blocking (a few
/// tens of milliseconds); needs no network.
pub fn choose(exe: &Path, library_path: Option<&str>) -> Choice {
    let plain = |why| Choice {
        value: DEFAULT_RUNTIME,
        why,
        lacks: Vec::new(),
    };
    let file = std::fs::canonicalize(exe).unwrap_or_else(|_| exe.to_path_buf());
    let Some(program) = elf::read(&file).filter(|e| e.x86 && !appimage(&file)) else {
        return plain(Why::Unreadable);
    };
    let paths: Vec<String> = library_path
        .unwrap_or_default()
        .split(':')
        .filter(|p| !p.is_empty())
        .map(String::from)
        .collect();
    let needs = needs(&file, program, &paths);
    // Scout runs in Soldier's container.
    let runtimes: Vec<(&'static str, Libs)> = RUNTIMES[..3]
        .iter()
        .filter_map(|r| {
            let there = runtime(r)?;
            let libs = if needs.bits64 {
                &there.libs64
            } else {
                &there.libs32
            };
            Some((*r, libs.clone()))
        })
        .collect();
    decide(&needs, &runtimes, &system(needs.bits64))
}

fn appimage(file: &Path) -> bool {
    use std::io::Read;
    let mut head = [0; 11];
    std::fs::File::open(file)
        .and_then(|mut f| f.read_exact(&mut head))
        .is_ok_and(|_| head[8..10] == *b"AI")
}

/// Of these libraries and commands, those this system has and the runtime `value` lacks.
pub fn only_here(value: &str, names: &BTreeSet<String>) -> BTreeSet<String> {
    let Some(there) = runtime(value) else {
        return BTreeSet::new();
    };
    let here = [system(true), system(false)];
    names
        .iter()
        .filter(|n| match n.contains(".so") {
            true => {
                here.iter().any(|l| l.names.contains(*n))
                    && !there.libs64.names.contains(*n)
                    && !there.libs32.names.contains(*n)
                    && !driver(n)
            }
            false => !there.commands.contains(*n) && crate::start::find_in_path(n).is_some(),
        })
        .cloned()
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn libs(names: &[&str], glibc: &str) -> Libs {
        Libs {
            names: names.iter().map(|n| n.to_string()).collect(),
            glibc: version(glibc),
            glibcxx: version("3.4.33"),
        }
    }

    fn need(names: &[&str]) -> Needs {
        Needs {
            bits64: true,
            names: names.iter().map(|n| n.to_string()).collect(),
            by_path: BTreeSet::new(),
        }
    }

    fn lack(name: &str, here: bool) -> Lack {
        Lack {
            name: name.into(),
            here,
        }
    }

    #[test]
    fn the_runtime_unless_only_this_system_has_it_all() {
        let rt4 = libs(&["libc.so.6", "libSDL2-2.0.so.0"], "2.41");
        let old = libs(&["libc.so.6", "libssl.so.1.1"], "2.31");
        let here = libs(&["libc.so.6", "libgtk-3.so.0", "libGL.so.1"], "2.44");
        let all = [(DEFAULT_RUNTIME, rt4), ("umu-soldier", old)];
        let choose = |n: &[&str]| decide(&need(n), &all, &here);

        let sdl = choose(&["libc.so.6", "libSDL2-2.0.so.0", "ld-linux-x86-64.so.2"]);
        assert_eq!((sdl.value, sdl.why), (DEFAULT_RUNTIME, Why::Complete));

        let gtk = choose(&["libc.so.6", "libgtk-3.so.0"]);
        assert_eq!((gtk.value, gtk.why), (NO_RUNTIME, Why::OnlyHere));
        assert_eq!(gtk.lacks, [lack("libgtk-3.so.0", true)]);

        // One in the runtime, one here: neither has both.
        let both = choose(&["libSDL2-2.0.so.0", "libgtk-3.so.0"]);
        assert_eq!((both.value, both.why), (DEFAULT_RUNTIME, Why::Missing));

        let ssl = choose(&["libc.so.6", "libssl.so.1.1"]);
        assert_eq!((ssl.value, ssl.why), ("umu-soldier", Why::Complete));
        assert_eq!(ssl.lacks, [lack("libssl.so.1.1", false)]);

        assert_eq!(choose(&["libGL.so.1"]).why, Why::Complete, "the drivers'");
        let none = decide(&need(&["libc.so.6"]), &[], &here);
        assert_eq!(none.why, Why::NoRuntime);
    }

    #[test]
    fn the_newer_c_library_of_the_two_counts() {
        let decide = |wanted: &str, there: &str, here: &str| {
            let r = [(DEFAULT_RUNTIME, libs(&["libc.so.6"], there))];
            decide(
                &need(&["libc.so.6", wanted]),
                &r,
                &libs(&["libc.so.6"], here),
            )
            .why
        };
        assert_eq!(decide("GLIBC_2.43", "2.41", "2.44"), Why::Complete);
        assert_eq!(decide("GLIBC_2.41", "2.41", "2.36"), Why::Complete);
        assert_eq!(decide("GLIBC_2.45", "2.41", "2.44"), Why::Missing);
        assert_eq!(decide("GLIBC_2.9", "2.41", "2.44"), Why::Complete, "9 < 41");
        assert_eq!(decide("GLIBC_PRIVATE", "2.41", "2.44"), Why::Complete);
    }

    #[test]
    fn libraries_the_game_brings_are_not_missing() {
        let tmp = tempfile::tempdir().unwrap();
        let game = tmp.path().join("game");
        let own = game.join("lib");
        std::fs::create_dir_all(&own).unwrap();
        // Any real library will do for the one it brings.
        std::fs::copy(std::env::current_exe().unwrap(), own.join("libown.so")).unwrap();
        std::fs::write(own.join("libbroken.so"), "not a library").unwrap();
        let program = |runpath: &str| Elf {
            bits64: cfg!(target_pointer_width = "64"),
            x86: true,
            needed: vec!["libown.so".into(), "libbroken.so".into()],
            runpath: vec![runpath.into()],
            ..Elf::default()
        };
        for path in ["$ORIGIN/lib", "${ORIGIN}/../game/lib"] {
            let n = needs(&game.join("start"), program(path), &[]);
            assert!(!n.names.contains("libown.so"), "{path}");
            assert!(n.names.contains("libbroken.so"));
            assert!(n.names.contains("libc.so.6"), "what the library needs, too");
        }
        let n = needs(&game.join("start"), program("/nowhere"), &[]);
        assert!(n.names.contains("libown.so"));
        let given = [own.display().to_string()];
        let n = needs(&game.join("start"), program("/nowhere"), &given);
        assert!(!n.names.contains("libown.so"), "LD_LIBRARY_PATH");
    }

    #[test]
    fn a_script_gives_no_answer() {
        let tmp = tempfile::tempdir().unwrap();
        let file = tmp.path().join("start.sh");
        std::fs::write(&file, "#!/bin/sh\n").unwrap();
        let c = choose(&file, None);
        assert_eq!((c.value, c.why), (DEFAULT_RUNTIME, Why::Unreadable));
    }

    #[test]
    fn finds_the_runtimes_where_umu_puts_them() {
        let tmp = tempfile::tempdir().unwrap();
        let umu = tmp.path();
        for d in ["steamrt3", "steamrt2"] {
            std::fs::create_dir_all(umu.join(d)).unwrap();
            std::fs::write(umu.join(d).join("_v2-entry-point"), "").unwrap();
        }
        assert_eq!(installed_in(umu, "umu-sniper"), Some(umu.join("steamrt3")));
        assert_eq!(installed_in(umu, "umu-soldier"), Some(umu.join("steamrt2")));
        assert_eq!(installed_in(umu, "umu-steamrt4"), None);
        assert_eq!(installed_in(umu, "umu-scout"), Some(umu.join("steamrt2")));
    }

    #[test]
    fn reads_the_lists() {
        let cache = "2 libs found in cache\n\tlibz.so.1 (libc6,x86-64) => /usr/lib/libz.so.1\n\tlibz.so.1 (libc6) => /usr/lib32/libz.so.1\n";
        assert_eq!(
            cache_lines(cache, true)["libz.so.1"],
            Path::new("/usr/lib/libz.so.1")
        );
        assert_eq!(
            cache_lines(cache, false)["libz.so.1"],
            Path::new("/usr/lib32/libz.so.1")
        );
        let list = "./lib/x86_64-linux-gnu type=dir\n./lib/x86_64-linux-gnu/libz.so.1 type=link link=x\n./lib/x86_64-linux-gnu/sub/liby.so type=file\n";
        let names = names_in(list, "lib/x86_64-linux-gnu");
        assert_eq!(names.into_iter().collect::<Vec<_>>(), ["libz.so.1"]);
    }

    /// `ARKOR_EXE=/usr/bin/x cargo test -p arkor-launch real_choice -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn real_choice() {
        for exe in std::env::var("ARKOR_EXE").unwrap().split(':') {
            let t = std::time::Instant::now();
            println!(
                "{exe}: {:?} ({:?})",
                choose(Path::new(exe), None),
                t.elapsed()
            );
        }
    }
}

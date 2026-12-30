//! What a Linux program needs, read from its file. The program is never run for it (`ldd` may
//! do that), so one that is not trusted can be looked at, too.

use std::fs::File;
use std::os::unix::fs::FileExt;
use std::path::Path;

/// What the dynamic loader reads of a program or library.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Elf {
    pub bits64: bool,
    /// An x86 program (the runtimes and most games).
    pub x86: bool,
    /// Libraries it is linked to (`DT_NEEDED`).
    pub needed: Vec<String>,
    /// `DT_RPATH`, which its libraries inherit; unset when there is a `RUNPATH`.
    pub rpath: Vec<String>,
    pub runpath: Vec<String>,
    /// Symbol versions it asks for (`GLIBC_2.38`, `GLIBCXX_3.4.32`).
    pub versions: Vec<String>,
}

/// More than any real file has; keeps a broken one from being read for long.
const TABLE: u64 = 64 * 1024 * 1024;
const ENTRIES: usize = 4096;

struct Reader {
    file: File,
    bits64: bool,
}

impl Reader {
    fn bytes(&self, at: u64, len: u64) -> Option<Vec<u8>> {
        if len > TABLE {
            return None;
        }
        let mut buf = vec![0; len as usize];
        self.file.read_exact_at(&mut buf, at).ok()?;
        Some(buf)
    }
}

fn num(b: &[u8], at: usize, len: usize) -> Option<u64> {
    let part = b.get(at..at.checked_add(len)?)?;
    Some(part.iter().rev().fold(0, |n, b| n << 8 | u64::from(*b)))
}

fn text(table: &[u8], at: u64) -> Option<String> {
    let rest = table.get(usize::try_from(at).ok()?..)?;
    let end = rest.iter().position(|b| *b == 0)?;
    Some(String::from_utf8_lossy(&rest[..end]).into_owned())
}

/// Reads `path`; `None` when it is not a (little-endian) ELF file or a broken one.
pub fn read(path: &Path) -> Option<Elf> {
    let file = File::open(path).ok()?;
    if !file.metadata().ok()?.is_file() {
        return None;
    }
    let mut r = Reader { file, bits64: true };
    let head = r.bytes(0, 52)?;
    if head[..4] != *b"\x7fELF" || head[5] != 1 {
        return None;
    }
    r.bits64 = match head[4] {
        1 => false,
        2 => true,
        _ => return None,
    };
    let machine = num(&head, 18, 2)?;
    let mut out = Elf {
        bits64: r.bits64,
        x86: machine == 62 || machine == 3,
        ..Elf::default()
    };
    let head = r.bytes(0, if r.bits64 { 64 } else { 52 })?;
    let (table, size, count) = match r.bits64 {
        true => (num(&head, 32, 8)?, num(&head, 54, 2)?, num(&head, 56, 2)?),
        false => (num(&head, 28, 4)?, num(&head, 42, 2)?, num(&head, 44, 2)?),
    };
    if size < if r.bits64 { 56 } else { 32 } {
        return None;
    }
    // Program headers: where the file's parts are in memory, and the dynamic section.
    let mut loads = Vec::new();
    let mut dynamic = None;
    let headers = r.bytes(table, size * count)?;
    for h in headers.chunks_exact(size as usize) {
        let (offset, addr, len) = match r.bits64 {
            true => (num(h, 8, 8)?, num(h, 16, 8)?, num(h, 32, 8)?),
            false => (num(h, 4, 4)?, num(h, 8, 4)?, num(h, 16, 4)?),
        };
        match num(h, 0, 4)? {
            1 => loads.push((addr, offset, len)),
            2 => dynamic = Some((offset, len)),
            _ => {}
        }
    }
    // Linked statically: it needs nothing.
    let Some((at, len)) = dynamic else {
        return Some(out);
    };
    let place = |addr: u64| {
        loads
            .iter()
            .find(|(a, _, len)| addr >= *a && addr - a < *len)
            .and_then(|(a, offset, _)| offset.checked_add(addr - a))
    };
    let word = if r.bits64 { 8 } else { 4 };
    let section = r.bytes(at, len)?;
    let mut tags = Vec::new();
    for e in section.chunks_exact(word * 2) {
        let (tag, value) = (num(e, 0, word)?, num(e, word, word)?);
        if tag == 0 {
            break;
        }
        tags.push((tag, value));
    }
    let one = |t: u64| tags.iter().find(|(tag, _)| *tag == t).map(|(_, v)| *v);
    let (Some(strings), Some(size)) = (one(5).and_then(place), one(10)) else {
        return Some(out);
    };
    let strings = r.bytes(strings, size)?;
    let paths = |t: u64| -> Vec<String> {
        one(t)
            .and_then(|v| text(&strings, v))
            .map(|p| {
                p.split(':')
                    .filter(|p| !p.is_empty())
                    .map(String::from)
                    .collect()
            })
            .unwrap_or_default()
    };
    out.needed = tags
        .iter()
        .filter(|(t, _)| *t == 1)
        .take(ENTRIES)
        .filter_map(|(_, v)| text(&strings, *v))
        .collect();
    out.runpath = paths(29);
    if out.runpath.is_empty() {
        out.rpath = paths(15);
    }
    if let (Some(at), Some(count)) = (one(0x6fff_fffe).and_then(place), one(0x6fff_ffff)) {
        out.versions = versions(&r, at, count, &strings).unwrap_or_default();
    }
    Some(out)
}

/// The version needs: a chain of libraries, each with a chain of names.
fn versions(r: &Reader, mut at: u64, count: u64, strings: &[u8]) -> Option<Vec<String>> {
    let mut out = Vec::new();
    for _ in 0..count.min(ENTRIES as u64) {
        let need = r.bytes(at, 16)?;
        let mut aux_at = at.checked_add(num(&need, 8, 4)?)?;
        for _ in 0..num(&need, 2, 2)?.min(ENTRIES as u64) {
            let aux = r.bytes(aux_at, 16)?;
            // Weak ones may be missing.
            if num(&aux, 4, 2)? & 2 == 0
                && let Some(name) = text(strings, num(&aux, 8, 4)?)
            {
                out.push(name);
            }
            match num(&aux, 12, 4)? {
                0 => break,
                next => aux_at = aux_at.checked_add(next)?,
            }
        }
        match num(&need, 12, 4)? {
            0 => break,
            next => at = at.checked_add(next)?,
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_this_programs_needs() {
        let me = read(&std::env::current_exe().unwrap()).unwrap();
        assert!(me.needed.iter().any(|l| l == "libc.so.6"), "{me:?}");
        assert!(me.versions.iter().any(|v| v.starts_with("GLIBC_2.")));
        assert_eq!(me.bits64, cfg!(target_pointer_width = "64"));
    }

    #[test]
    fn a_broken_file_is_no_program() {
        let tmp = tempfile::tempdir().unwrap();
        let file = tmp.path().join("game");
        std::fs::write(&file, "#!/bin/sh\nexec ./game.x86_64\n").unwrap();
        assert_eq!(read(&file), None);
        // Cut off, and with every byte of its headers damaged in turn: no panic.
        let whole = std::fs::read(std::env::current_exe().unwrap()).unwrap();
        std::fs::write(&file, &whole[..40]).unwrap();
        assert_eq!(read(&file), None);
        let start = &whole[..whole.len().min(4096)];
        for at in 4..256 {
            let mut bad = start.to_vec();
            bad[at] = 0xff;
            std::fs::write(&file, &bad).unwrap();
            let _ = read(&file);
        }
        assert_eq!(read(tmp.path()), None, "a folder");
    }
}

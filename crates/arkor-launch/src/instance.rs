//! One Arkor at a time: a second start (from the menu, a shortcut or an `arkor://` link)
//! asks the Arkor that already runs, maybe only in the tray, to show its window.
//! The page asked for is a file in `$XDG_RUNTIME_DIR`; the running Arkor takes it.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// How long a running Arkor has to answer. One that is just quitting (an update restarts
/// Arkor), hangs or is too old to know about this does not; this start then goes on itself.
const PATIENCE: Duration = Duration::from_secs(3);

fn request() -> Option<PathBuf> {
    Some(
        dirs::runtime_dir()
            .or_else(dirs::cache_dir)?
            .join("arkor-show"),
    )
}

/// What a start has to do.
pub enum Start {
    /// Go on. The lock is held until it is dropped; `None` if it could not be had.
    Here(Option<std::fs::File>),
    /// Another Arkor runs and shows itself (or stays in the tray, for `quiet`).
    There,
}

/// Decides between starting here and leaving it to the running Arkor. `quiet`: the start
/// with the desktop session, which has nothing to show.
pub fn start(open: Option<&str>, quiet: bool) -> Start {
    use crate::mods::nexus::{hold_window_lock, window_running};
    let file = request().filter(|_| !quiet);
    settle(
        file.as_deref(),
        open,
        quiet,
        PATIENCE,
        hold_window_lock,
        window_running,
    )
}

fn settle(
    file: Option<&Path>,
    open: Option<&str>,
    quiet: bool,
    patience: Duration,
    hold: impl Fn() -> Option<std::fs::File>,
    running: impl Fn() -> bool,
) -> Start {
    if let Some(lock) = hold() {
        // A request nobody took must not open a page now.
        if let Some(f) = file {
            let _ = std::fs::remove_file(f);
        }
        return Start::Here(Some(lock));
    }
    if !running() {
        return Start::Here(None);
    }
    let asked = file.filter(|f| ask(f, open).is_ok());
    let since = Instant::now();
    while since.elapsed() < patience {
        if asked.is_some_and(|f| !f.exists()) {
            return Start::There;
        }
        if let Some(lock) = hold() {
            if let Some(f) = asked {
                let _ = std::fs::remove_file(f);
            }
            return Start::Here(Some(lock));
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    match asked {
        // Taken in the last moment.
        Some(f) if std::fs::remove_file(f).is_err() => Start::There,
        _ if quiet => Start::There,
        _ => Start::Here(None),
    }
}

fn ask(file: &Path, open: Option<&str>) -> std::io::Result<()> {
    let part = file.with_extension(format!("{}.part", std::process::id()));
    std::fs::write(&part, open.unwrap_or_default())?;
    std::fs::rename(&part, file)
}

/// The page another start asked for, if one did (`Some(None)`: only the window).
pub fn take() -> Option<Option<String>> {
    take_from(&request()?)
}

fn take_from(file: &Path) -> Option<Option<String>> {
    let text = std::fs::read_to_string(file).ok()?;
    std::fs::remove_file(file).ok()?;
    let page = text.trim();
    Some((!page.is_empty()).then(|| page.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn place(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("arkor-instance-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        dir.join(name)
    }

    #[test]
    fn the_running_arkor_takes_the_page() {
        let file = place("taken");
        let other = file.clone();
        let taker = std::thread::spawn(move || {
            loop {
                if let Some(page) = take_from(&other) {
                    return page;
                }
                std::thread::sleep(Duration::from_millis(5));
            }
        });
        let long = Duration::from_secs(10);
        let s = settle(Some(&file), Some("add"), false, long, || None, || true);
        assert!(matches!(s, Start::There));
        assert_eq!(taker.join().unwrap().as_deref(), Some("add"));
    }

    #[test]
    fn without_an_answer_it_starts_itself() {
        let file = place("silent");
        let short = Duration::from_millis(120);
        let s = settle(Some(&file), None, false, short, || None, || true);
        assert!(matches!(s, Start::Here(None)));
        assert!(!file.exists(), "the request is withdrawn");
        // With the desktop session: the running one is enough.
        assert!(matches!(
            settle(None, None, true, short, || None, || true),
            Start::There
        ));
    }

    #[test]
    fn a_quitting_arkor_makes_room() {
        let file = place("restart");
        let tries = std::cell::Cell::new(0);
        let hold = || {
            tries.set(tries.get() + 1);
            (tries.get() > 3).then(|| std::fs::File::open("/dev/null").unwrap())
        };
        let long = Duration::from_secs(10);
        let s = settle(Some(&file), None, false, long, hold, || true);
        assert!(matches!(s, Start::Here(Some(_))));
        assert!(!file.exists());
    }
}

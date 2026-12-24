//! Starting a game: updates first, the launch screen, what went wrong.

use super::*;

impl Library {
    // ---- Doing ----

    /// Starts a game; a disk it needs is mounted first.
    pub(in crate::ui) fn console_play(&mut self, id: &str, cx: &mut Context<Self>) {
        let Some(ix) = self.games.iter().position(|g| g.id.to_string() == id) else {
            return;
        };
        if let Some(drive) = self.game_disk(&self.games[ix].id) {
            self.status = Some(
                self.tr(
                    "The game is on a disk that has to be mounted first.",
                    "Oyun, önce bağlanması gereken bir diskte.",
                )
                .into(),
            );
            return self.console_mount_drive(drive, AfterDisk::Play(id.to_string()), cx);
        }
        let steam = match self.library.get(&self.games[ix].id.id).map(|g| &g.kind) {
            Some(arkor_core::library::GameKind::Steam { appid }) => Some(appid.clone()),
            _ => None,
        };
        // Steam would update it first, behind a window of its own: said here instead.
        if let Some(appid) = steam.as_ref().and_then(|a| a.parse::<u32>().ok())
            && self
                .console
                .after_update
                .as_ref()
                .is_none_or(|(i, ..)| i != id)
            && !cfg!(test)
            && let Some(item) = steam_downloads::pending(appid)
        {
            return self.console_update_first(id.to_string(), item, cx);
        }
        self.console.after_update.take_if(|(i, ..)| i == id);
        self.console.steam_shown = None;
        self.cue(Cue::Launch);
        self.select(Selection::Game(ix), cx);
        let entry = self.games[ix].id.id.clone();
        // The same screen goes on when its saves were looked at.
        let waited = self
            .console
            .launching
            .as_ref()
            .is_some_and(|l| l.id == entry);
        if !waited {
            self.console_launch_screen(&entry);
        }
        if let Some(l) = self.console.launching.as_mut() {
            l.at = Instant::now();
            l.steam = steam;
        }
        self.play(cx);
        if !waited {
            self.launch_over_soon(cx);
        }
    }

    /// The screen of a game that starts.
    pub(in crate::ui) fn console_launch_screen(&mut self, entry: &str) {
        self.console.launching = Some(Launch {
            id: entry.to_string(),
            at: Instant::now(),
            playing: false,
            dismissed: false,
            steam: None,
            came: false,
            updating: false,
        });
    }

    /// A game Steam has to update first: Steam does it in the background, the game starts
    /// when it is done.
    pub(in crate::ui) fn console_update_first(
        &mut self,
        id: String,
        item: steam_downloads::Item,
        cx: &mut Context<Self>,
    ) {
        self.console.after_update = Some((id, item.appid, Instant::now()));
        self.console_say_update(&item.name, item.left(), true);
        // Steam updates by itself when it starts.
        // (A Steam that was closed needs a moment to begin.)
        let patience = match let_steam_update() {
            Ok(true) => 40,
            Ok(false) => 8,
            Err(e) => {
                self.status = Some(format!("{e:#}").into());
                0
            }
        };
        self.watch_progress(cx);
        cx.notify();
        let timer = cx.background_executor().clone();
        let appid = item.appid;
        cx.spawn(async move |this, cx| {
            loop {
                timer.timer(Duration::from_millis(1500)).await;
                let state = timer
                    .spawn(async move { steam_downloads::pending(appid) })
                    .await;
                let go_on = this.update(cx, |this, cx| {
                    let Some((id, waiting, since)) = this.console.after_update.clone() else {
                        return false;
                    };
                    if waiting != appid || !this.console.on {
                        return false;
                    }
                    if state.is_some() {
                        // Steam does not go on by itself (paused, or told to update only when
                        // the game starts): starting the game makes it.
                        let idle = since.elapsed() > Duration::from_secs(patience)
                            && steam_downloads::items()
                                .iter()
                                .any(|i| i.appid == appid && !i.running);
                        if !idle {
                            return true;
                        }
                    }
                    // Over another game nothing starts by itself.
                    if this.running.is_empty() {
                        this.console.overlay = None;
                        this.console_play(&id, cx);
                    } else {
                        this.console.after_update = None;
                        this.status =
                            Some(this.tr("The update is ready.", "Güncelleme hazır.").into());
                    }
                    cx.notify();
                    false
                });
                if !matches!(go_on, Ok(true)) {
                    return;
                }
            }
        })
        .detach();
    }

    /// Says that Steam updates a game. `ours`: Arkor starts it afterwards (else Steam does).
    pub(super) fn console_say_update(&mut self, name: &str, left: u64, ours: bool) {
        let size = match left {
            0 => String::new(),
            n => format!(" ({})", progress::human_bytes(n)),
        };
        let title = match self.global.language {
            arkor_core::Language::Tr => {
                format!("{name} güncelleniyor{size}. Bitince oyun kendiliğinden başlar.")
            }
            arkor_core::Language::En => {
                format!("{name} is being updated{size}. The game starts when it is done.")
            }
        };
        let mut options = vec![
            (
                self.tr("Go on in Arkor", "Arkor'da devam et").to_string(),
                Act::Close,
                false,
            ),
            (
                self.tr("Show the downloads", "İndirilenler'i göster")
                    .to_string(),
                Act::SeeDownloads,
                false,
            ),
        ];
        if ours {
            options.push((
                self.tr(
                    "Only update, do not start it",
                    "Yalnızca güncelle, başlatma",
                )
                .to_string(),
                Act::DoNotStart,
                false,
            ));
        }
        self.cue(Cue::Open);
        self.console_overlay(Overlay::Pick(title, options));
    }

    /// Brings Steam's windows to the front, for what only they can answer.
    pub(in crate::ui) fn console_show_steam(
        &mut self,
        page: Option<&'static str>,
        cx: &mut Context<Self>,
    ) {
        self.console.steam_shown = Some(Instant::now());
        self.console.overlay = None;
        let bg = cx.background_executor().clone();
        bg.spawn(async move {
            if !cfg!(test) {
                crate::ui::desk::show_steam();
                if let Some(page) = page {
                    let _ = arkor_launch::steam_link::open_url(page);
                }
            }
        })
        .detach();
        cx.notify();
    }

    /// The black screen stays while the game runs (its window lies on top of it); when the
    /// game ends, or does not start, console mode is back.
    pub(in crate::ui) fn launch_over_soon(&mut self, cx: &mut Context<Self>) {
        let timer = cx.background_executor().clone();
        let steam = self
            .console
            .launching
            .as_ref()
            .and_then(|l| l.steam.clone());
        cx.spawn(async move |this, cx| {
            loop {
                timer.timer(Duration::from_millis(400)).await;
                let waits = this
                    .update(cx, |this, _| {
                        let l = this.console.launching.as_ref();
                        l.is_some_and(|l| l.waits_for_steam() && l.steam == steam)
                    })
                    .unwrap_or(false);
                // Where Steam is with it.
                if waits && let Some(appid) = steam.clone() {
                    let (came, update) = timer
                        .spawn(async move {
                            let came = !arkor_launch::steam_link::game_pids(&appid).is_empty();
                            let update = match appid.parse() {
                                Ok(id) if !came => steam_downloads::pending(id),
                                _ => None,
                            };
                            (came, update)
                        })
                        .await;
                    let _ = this.update(cx, |this, cx| this.steam_launch_step(came, update, cx));
                }
                let go_on = this.update(cx, |this, cx| {
                    let Some(l) = &this.console.launching else {
                        return false;
                    };
                    let id = l.id.clone();
                    let running = this
                        .running
                        .keys()
                        .any(|k| k.split_once(':').is_some_and(|(_, i)| i == id));
                    if !running && !this.saves.starting(&id) {
                        this.console.launching = None;
                        cx.notify();
                        return false;
                    }
                    true
                });
                if !matches!(go_on, Ok(true)) {
                    return;
                }
            }
        })
        .detach();
    }

    /// Steam started the game, or turned out to update it first.
    pub(in crate::ui) fn steam_launch_step(
        &mut self,
        came: bool,
        update: Option<steam_downloads::Item>,
        cx: &mut Context<Self>,
    ) {
        let Some(l) = self.console.launching.as_mut() else {
            return;
        };
        if came {
            l.came = true;
            // The screen it left comes back.
            if std::mem::take(&mut l.updating) {
                l.dismissed = false;
                l.at = Instant::now();
                self.console.overlay = None;
            }
            cx.notify();
        } else if let Some(item) = update
            && !l.updating
        {
            l.updating = true;
            l.dismissed = true;
            self.console_say_update(&item.name, item.left(), false);
            self.watch_progress(cx);
            cx.notify();
        } else if l.steam_may_ask() {
            cx.notify();
        }
    }

    /// A game ended badly: the console says so over everything, with the end of its log.
    pub(in crate::ui) fn console_failed(
        &mut self,
        id: &arkor_core::GameId,
        name: &str,
        why: &str,
        log: &std::path::Path,
    ) {
        let mut tail = crate::ui::game_page::log_tail(log, 8);
        if tail.is_empty() {
            tail.push(why.to_string());
        }
        self.console.launching = None;
        self.cue(Cue::Error);
        self.console_overlay(Overlay::Failed(id.id.clone(), name.to_string(), tail));
    }
}

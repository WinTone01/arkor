//! Entering and leaving console mode and its screens, the window and the pointer.

use super::*;

impl Library {
    // ---- Moving about ----

    /// Opened with console mode, on a screen (`console#library`, `console#game/<id>`).
    pub(in crate::ui) fn console_start(&mut self, screen: Option<&str>) {
        self.console.on = true;
        let stack = match screen {
            Some("library") => vec![Screen::Library],
            Some("stores") => vec![Screen::Stores],
            Some("downloads") => vec![Screen::Downloads],
            Some("settings") => vec![Screen::Settings],
            Some("proton") => vec![
                Screen::Settings,
                Screen::SettingsCat(crate::ui::console_settings::AppCat::Proton),
            ],
            Some("system") => vec![
                Screen::Settings,
                Screen::SettingsCat(crate::ui::console_settings::AppCat::System),
            ],
            Some("tools") => vec![
                Screen::Settings,
                Screen::SettingsCat(crate::ui::console_settings::AppCat::Tools),
            ],
            Some("add") => vec![Screen::Library, Screen::AddGames],
            Some("gamepads") => vec![
                Screen::Settings,
                Screen::SettingsCat(crate::ui::console_settings::AppCat::Controllers),
            ],
            Some("padtest") => vec![
                Screen::Settings,
                Screen::SettingsCat(crate::ui::console_settings::AppCat::Controllers),
                Screen::PadTest,
            ],
            Some(c @ ("network" | "bluetooth" | "sound" | "screen" | "power")) => {
                use crate::ui::console_settings::AppCat;
                let cat = match c {
                    "network" => AppCat::Network,
                    "bluetooth" => AppCat::Bluetooth,
                    "sound" => AppCat::Sound,
                    "screen" => AppCat::Display,
                    _ => AppCat::Power,
                };
                vec![Screen::Settings, Screen::SettingsCat(cat)]
            }
            Some("updates") => vec![
                Screen::Settings,
                Screen::SettingsCat(crate::ui::console_settings::AppCat::Arkor),
            ],
            Some("general") => vec![
                Screen::Settings,
                Screen::SettingsCat(crate::ui::console_settings::AppCat::General),
            ],
            Some("looks") => vec![
                Screen::Settings,
                Screen::SettingsCat(crate::ui::console_settings::AppCat::Looks),
            ],
            Some("accounts") => vec![
                Screen::Settings,
                Screen::SettingsCat(crate::ui::console_settings::AppCat::Stores),
            ],
            Some("games") => vec![
                Screen::Settings,
                Screen::SettingsCat(crate::ui::console_settings::AppCat::Games),
            ],
            Some("emulators") => vec![
                Screen::Settings,
                Screen::SettingsCat(crate::ui::console_settings::AppCat::Emulators),
            ],
            Some("folder") => {
                let home = dirs::home_dir().unwrap_or_default();
                self.console_overlay(Overlay::Folder(FolderFor::Games, home));
                vec![Screen::Settings]
            }
            Some("menu") => {
                self.console_overlay(Overlay::Menu);
                vec![Screen::Home]
            }
            Some("search") => {
                self.console_overlay(Overlay::Keyboard);
                vec![Screen::Library]
            }
            Some(s) => match s.split_once('/') {
                Some(("downloads", tab)) => {
                    self.console.dl_view = match tab {
                        "updates" => 1,
                        "installed" => 2,
                        _ => 0,
                    };
                    vec![Screen::Downloads]
                }
                Some(("game", id)) => vec![Screen::Library, Screen::Game(id.into())],
                Some(("trouble", id)) => vec![
                    Screen::Library,
                    Screen::Game(id.into()),
                    Screen::Trouble(id.into()),
                ],
                Some(("saves", id)) => vec![
                    Screen::Library,
                    Screen::Game(id.into()),
                    Screen::Saves(id.into()),
                ],
                Some(("mods", id)) => vec![
                    Screen::Library,
                    Screen::Game(id.into()),
                    Screen::Mods(id.into()),
                ],
                Some(("login", shop)) => {
                    self.shops.on_open = Some(("login".into(), shop.into()));
                    vec![Screen::Stores]
                }
                Some(("settings", rest)) => {
                    use crate::ui::console_settings::GameCat;
                    // `settings/<id>/<category>` opens one of the game's categories.
                    let (id, cat) = match rest.split_once('/') {
                        Some((id, c)) => (
                            id,
                            match c {
                                "smooth" | "performance" => Some(GameCat::Smooth),
                                "picture" => Some(GameCat::Picture),
                                "overlay" | "mangohud" => Some(GameCat::Overlay),
                                "compatibility" | "proton" => Some(GameCat::Compatibility),
                                "starting" | "launch" => Some(GameCat::Starting),
                                "game" => Some(GameCat::Game),
                                _ => None,
                            },
                        ),
                        None => (rest, None),
                    };
                    let mut v = vec![
                        Screen::Library,
                        Screen::Game(id.into()),
                        Screen::GameSettings(id.into()),
                    ];
                    v.extend(cat.map(|c| Screen::GameCat(id.into(), c)));
                    v
                }
                Some((shop, id)) if Shop::from_key(shop).is_some() => vec![
                    Screen::Stores,
                    Screen::ShopGame(Shop::from_key(shop).expect("checked"), id.into()),
                ],
                _ => vec![Screen::Home],
            },
            None => vec![Screen::Home],
        };
        // Settings is no section of its own (the gear opens it): it sits on the home screen.
        let mut stack = stack;
        if stack.first() == Some(&Screen::Settings) {
            stack.insert(0, Screen::Home);
        }
        self.console.stack = stack;
    }

    /// What a screen that was opened at the start still needs.
    pub(in crate::ui) fn console_first(&mut self, cx: &mut Context<Self>) {
        match self.console.screen() {
            s @ (Screen::SettingsCat(_) | Screen::Settings) => self.console_open(s, cx),
            Screen::Game(id)
            | Screen::GameSettings(id)
            | Screen::GameCat(id, _)
            | Screen::Saves(id)
            | Screen::Mods(id)
            | Screen::Trouble(id) => {
                if let Some(ix) = self.games.iter().position(|g| g.id.id == id) {
                    self.select(Selection::Game(ix), cx);
                }
                if matches!(self.console.screen(), Screen::GameSettings(_) | Screen::GameCat(..)) {
                    self.runtime_look(cx);
                }
                if matches!(self.console.screen(), Screen::Mods(_)) {
                    self.mods_opened(cx);
                }
                if matches!(self.console.screen(), Screen::Saves(_)) {
                    self.saves_local_lookup(cx);
                }
                if matches!(self.console.screen(), Screen::Trouble(_))
                    && let Some(id) = self.selected_id()
                {
                    self.trouble_load(&id, cx);
                }
            }
            Screen::ShopGame(shop, id) if self.shops.game.is_none() => {
                self.shop_open_game(shop, &id, cx)
            }
            _ => {}
        }
        self.shops_opened(cx);
        self.guard_steam(cx);
        self.console_look_for_arkor(cx);
    }

    /// A game is gone: so are its screens.
    pub(in crate::ui) fn console_left_by(&mut self, (shop, id): &crate::ui::shops::ShopGame) {
        if !self.console.on {
            return;
        }
        let entry = self.shop_entry(*shop, id);
        let of_it = |s: &Screen| match s {
            Screen::ShopGame(sh, i) => sh == shop && i == id,
            Screen::Game(e)
            | Screen::GameSettings(e)
            | Screen::GameCat(e, _)
            | Screen::Saves(e)
            | Screen::Mods(e)
            | Screen::Quick(e)
            | Screen::Covers(e)
            | Screen::Trouble(e) => entry.as_deref() == Some(e.as_str()),
            _ => false,
        };
        if self.console.stack.iter().any(of_it) {
            self.console.stack.truncate(1);
            self.console.entered = Some(Instant::now());
            self.shops.game = None;
        }
    }

    /// A newer Arkor is looked for once a session (not when that is switched off).
    pub(super) fn console_look_for_arkor(&mut self, cx: &mut Context<Self>) {
        let never = self.global.update_interval() == arkor_core::profile::UpdateInterval::Never;
        if !cfg!(test) && !never && !std::mem::replace(&mut self.console.looked, true) {
            self.check_app_update(true, cx);
        }
    }

    /// The note at the bottom goes after some seconds.
    pub(in crate::ui) fn console_note(&mut self, cx: &mut Context<Self>) {
        let now = self.status.clone();
        let Some(text) = now else {
            self.console.said = None;
            return;
        };
        if self.console.said.as_ref().is_some_and(|(t, _)| *t == text) {
            return;
        }
        self.console.said = Some((text.clone(), Instant::now()));
        let timer = cx.background_executor().clone();
        cx.spawn(async move |this, cx| {
            timer.timer(Duration::from_secs(7)).await;
            let _ = this.update(cx, |this, cx| {
                let old = this.console.said.as_ref().is_some_and(|(t, at)| {
                    *t == text && at.elapsed() > Duration::from_millis(6500)
                });
                if this.console.on && old && this.status.as_ref() == Some(&text) {
                    this.status = None;
                    this.console.said = None;
                    cx.notify();
                }
            });
        })
        .detach();
    }

    pub(in crate::ui) fn toggle_console(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let on = !self.console.on;
        self.set_console(on, cx);
        // Fullscreen follows the mode.
        if window.is_fullscreen() != on {
            window.toggle_fullscreen();
        }
        if !on {
            self.fit_window(window, cx);
        }
    }

    /// Out of full screen: a window that was never anything else has no size to go back to
    /// and would stay as large as the screen, partly below the panel. It is maximised then,
    /// which leaves the panel its room.
    pub(super) fn fit_window(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if std::mem::take(&mut self.console.opened_full) {
            window.zoom_window();
            return;
        }
        let Some(screen) = window.display(cx).map(|d| d.bounds().size) else {
            return;
        };
        cx.spawn_in(window, async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(400))
                .await;
            let _ = this.update_in(cx, |this, window, _| {
                let size = window.viewport_size();
                let covers =
                    size.width >= screen.width && size.height >= screen.height - gpui::px(60.);
                if !this.console.on && covers && !window.is_fullscreen() && !window.is_maximized() {
                    window.zoom_window();
                }
            });
        })
        .detach();
    }

    /// The mouse was moved: its pointer is there again.
    pub(in crate::ui) fn pointer_moved(&mut self) {
        self.console.pointer = Some(Instant::now());
        self.idle_input();
    }

    /// The pointer goes when the mouse rests, and at once when a gamepad is used.
    pub(in crate::ui) fn watch_pointer(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if std::mem::replace(&mut self.console.pointer_watched, true) {
            return;
        }
        self.console.pointer = Some(Instant::now());
        cx.spawn_in(window, async move |this, cx| {
            loop {
                cx.background_executor().timer(Duration::from_secs(1)).await;
                let go_on = this.update_in(cx, |this, window, cx| {
                    if !this.console.on {
                        this.console.pointer_watched = false;
                        return false;
                    }
                    let rests = this
                        .console
                        .pointer
                        .is_none_or(|t| t.elapsed() > Duration::from_millis(2500));
                    if rests {
                        hide_pointer(window, cx);
                    }
                    this.idle_tick(window, cx);
                    true
                });
                if !go_on.unwrap_or(false) {
                    return;
                }
            }
        })
        .detach();
    }

    /// Whether a game of Steam's runs or starts.
    pub(super) fn steam_plays(&self) -> bool {
        let steam = |id: &str| {
            self.library
                .get(id)
                .is_some_and(|g| matches!(g.kind, GameKind::Steam { .. }))
        };
        self.running
            .keys()
            .any(|k| k.split_once(':').is_none_or(|(_, id)| steam(id)))
            || self
                .console
                .launching
                .as_ref()
                .is_some_and(|l| l.steam.is_some() || steam(&l.id))
    }

    /// While console mode is on: Steam is told what the pad's middle button does, and (KDE)
    /// its own windows are put away whenever no game runs, so nothing of Steam stays over
    /// the console.
    pub(super) fn guard_steam(&mut self, cx: &mut Context<Self>) {
        if cfg!(test) || self.console.guarding {
            return;
        }
        self.console.guarding = true;
        cx.on_app_quit(|_, cx| {
            cx.background_executor()
                .spawn(async { crate::ui::desk::unguard() })
        })
        .detach();
        let bg = cx.background_executor().clone();
        cx.spawn(async move |this, cx| {
            let mut on = false;
            loop {
                let go = this.update(cx, |this, _| {
                    // A game Steam has not started yet is no reason to let its windows out
                    // (they would push Arkor aside).
                    let waits = this
                        .console
                        .launching
                        .as_ref()
                        .is_some_and(|l| l.waits_for_steam());
                    // Other games have no use for Steam's windows either (the pad's middle
                    // button would put Steam over them).
                    let playing = match waits {
                        true => this.running.len() > 1,
                        false => this.steam_plays(),
                    };
                    let shown = this
                        .console
                        .steam_shown
                        .is_some_and(|t| t.elapsed() < Duration::from_secs(180));
                    let login = this.shops.login.is_some();
                    // Steam is being logged in to: its window is wanted.
                    let wanted = this
                        .console
                        .steam_wanted
                        .is_some_and(|t| t.elapsed() < Duration::from_secs(300))
                        && !this.shops.logged_in(Shop::Steam);
                    (this.console.on, !playing && !login && !wanted && !shown)
                });
                // Steam is told once what the pad's middle button does.
                let tell = this
                    .update(cx, |this, _| {
                        let due = this.console.on
                            && !this.console.guide_told
                            && arkor_launch::steam_control::on();
                        this.console.guide_told |= due;
                        due.then_some(this.global.guide_opens_steam)
                    })
                    .ok()
                    .flatten();
                if let Some(on) = tell {
                    let told = bg
                        .spawn(async move { arkor_launch::steam_api::set_guide_focus(on) })
                        .await;
                    if told.is_err() {
                        let _ = this.update(cx, |this, _| this.console.guide_told = false);
                    }
                }
                let (console, guard) = go.unwrap_or((false, false));
                let guard = console && guard && crate::ui::desk::guards_steam();
                if guard != on {
                    on = guard;
                    bg.spawn(async move {
                        if on {
                            crate::ui::desk::guard()
                        } else {
                            crate::ui::desk::unguard()
                        }
                    })
                    .await;
                }
                let over = |this: &mut Self, _: &mut Context<Self>| {
                    this.console.guarding = this.console.on;
                    !this.console.on
                };
                // Turned on again while the guard was taken down: go on.
                if !console && this.update(cx, over).unwrap_or(true) {
                    return;
                }
                bg.timer(Duration::from_millis(700)).await;
            }
        })
        .detach();
    }

    pub(in crate::ui) fn set_console(&mut self, on: bool, cx: &mut Context<Self>) {
        if self.console.on && !on {
            self.cue(Cue::Bye);
            self.console.intro = None;
        }
        self.console.on = on;
        // Leave any focused text field so the keys reach the console.
        self.refocus = true;
        self.console.overlay = None;
        self.console.launching = None;
        self.console.entered = Some(Instant::now());
        self.shops.game = None;
        if on {
            // The desktop's start-up animation, if it still plays, gives way to the console's.
            self.intro = None;
            crate::ui::console_sound::warm();
            self.start_console_intro();
            self.guard_steam(cx);
            self.console_look_for_arkor(cx);
            if self.console.stack.is_empty() {
                self.console.stack = vec![Screen::Home];
            }
            self.shops_opened(cx);
        }
        cx.notify();
    }

    /// Opens a screen: a section, or something on top of the one that is open.
    pub(in crate::ui) fn console_open(&mut self, screen: Screen, cx: &mut Context<Self>) {
        self.console.top = None;
        let same = self.console.screen() == screen;
        if Screen::TABS.contains(&screen) {
            self.console.stack = vec![screen.clone()];
        } else if !same {
            self.console.stack.push(screen.clone());
        }
        if !same {
            self.console.entered = Some(Instant::now());
            self.console.left = None;
        }
        match &screen {
            Screen::Stores => self.shops_opened(cx),
            Screen::SettingsCat(crate::ui::console_settings::AppCat::Proton) => {
                let v = self.protons.variant;
                if !self.protons.releases.contains_key(v.label()) && !self.protons.loading {
                    self.load_releases(v, cx);
                }
            }
            Screen::SettingsCat(
                crate::ui::console_settings::AppCat::System | crate::ui::console_settings::AppCat::Tools,
            ) => {
                if self.system.info.is_none() {
                    self.scan_system(cx);
                }
            }
            Screen::Game(id) | Screen::GameSettings(id) | Screen::GameCat(id, _) => {
                if let Some(ix) = self.games.iter().position(|g| g.id.id == *id) {
                    self.select(Selection::Game(ix), cx);
                }
                self.emu_game_opened(id, cx);
                if !matches!(screen, Screen::Game(_)) {
                    self.runtime_look(cx);
                }
                self.console.focus.remove(&screen);
            }
            Screen::ShopGame(shop, id) => {
                self.console.focus.remove(&screen);
                self.shop_open_game(*shop, id, cx);
                if *shop == Shop::Steam {
                    self.steam_look_folders(cx);
                }
            }
            Screen::SettingsCat(c) if crate::ui::console_system::sys_cat(*c) => {
                self.sys_opened(*c, cx);
            }
            // Its list says how they stand, and a look at each shows its lines.
            Screen::Settings => {
                use crate::ui::console_settings::AppCat;
                for c in [
                    AppCat::Network,
                    AppCat::Bluetooth,
                    AppCat::Sound,
                    AppCat::Display,
                    AppCat::Power,
                ] {
                    if c != AppCat::Display || arkor_launch::system::has("kscreen-doctor") {
                        self.sys_load(c, cx);
                    }
                }
            }
            // Something downloads: the focus starts on it, not on the tabs above.
            Screen::Downloads if !same && self.console.dl_view == 0 => {
                let rows = self.console_rows();
                let busy = rows.get(1).and_then(|r| r.items.first()).is_some_and(|i| {
                    matches!(i.act, Act::DownloadMenu(_) | Act::SteamDownload(_))
                });
                if busy {
                    let focus = self.console.focus.entry(screen.clone()).or_default();
                    if focus.row == 0 {
                        focus.set(1, 0);
                    }
                }
            }
            Screen::AddGames => self.add_opened(cx),
            Screen::Covers(id) => self.covers_opened(id, cx),
            Screen::Saves(_) => self.saves_local_lookup(cx),
            Screen::Mods(id) => {
                self.console.focus.remove(&screen);
                if let Some(ix) = self.games.iter().position(|g| g.id.id == *id)
                    && self.selected_id().is_none_or(|g| g.id != *id)
                {
                    self.select(Selection::Game(ix), cx);
                }
                self.mods_opened(cx);
            }
            Screen::Trouble(id) => {
                self.console.focus.remove(&screen);
                if let Some(ix) = self.games.iter().position(|g| g.id.id == *id) {
                    if self.selected_id().is_none_or(|g| g.id != *id) {
                        self.select(Selection::Game(ix), cx);
                    }
                    let id = self.games[ix].id.clone();
                    self.trouble_load(&id, cx);
                }
            }
            Screen::Steam(app, page) => {
                self.console.focus.remove(&screen);
                self.steam_page_load(*app, *page, cx);
            }
            _ => {}
        }
        cx.notify();
    }

    pub(in crate::ui) fn console_back(&mut self, cx: &mut Context<Self>) {
        self.console.top = None;
        if self.shops.login.is_some() {
            self.close_shop_windows(cx);
            return;
        }
        if let Some(l) = self.console.launching.as_mut()
            && !l.dismissed
        {
            l.dismissed = true;
            cx.notify();
            return;
        }
        // A screen setting that is not kept goes back at once.
        if matches!(
            &self.console.overlay,
            Some(Overlay::Ask(_, _, Act::DisplayKeep))
        ) {
            self.sys_revert(cx);
            return;
        }
        if let Some(Overlay::Folder(what, dir)) = self.console.overlay.clone()
            && let Some(up) = dir.parent()
        {
            self.console_overlay(Overlay::Folder(what, up.to_path_buf()));
            cx.notify();
            return;
        }
        // Leaving a licence is no answer but "no".
        if let Some(Overlay::Read(_, _, options)) = &self.console.overlay
            && let Some((_, Act::SteamCancelAction(id))) = options.last().cloned()
        {
            return self.steam_cancel_action(id, cx);
        }
        if matches!(&self.console.overlay, Some(Overlay::Read(..))) {
            arkor_launch::steam_api::answer_licence(false);
        }
        if let Some(Overlay::Pick(_, options)) = &self.console.overlay
            && let Some((_, Act::SteamCancelAction(id), _)) = options.last().cloned()
        {
            return self.steam_cancel_action(id, cx);
        }
        if self.console.overlay.take().is_some() {
            self.console.edit = None;
            // No password, no disk: back to the folders it was wanted for.
            if let Some((NeedsPassword::Mount(_, then), _)) = self.console.secret.take() {
                self.console_disk_not_mounted(&then);
            }
            cx.notify();
            return;
        }
        if self.console.stack.len() > 1 {
            if matches!(self.console.screen(), Screen::ShopGame(..)) {
                self.shops.game = None;
            }
            self.console.stack.pop();
            self.console.entered = Some(Instant::now());
            // Back on a game's screen: its profile is the selected one again.
            if let Screen::Game(id) = self.console.screen()
                && let Some(ix) = self.games.iter().position(|g| g.id.id == id)
            {
                self.select(Selection::Game(ix), cx);
            }
        } else if self.console.screen() != Screen::Home {
            self.console_open(Screen::Home, cx);
        } else {
            self.console_overlay(Overlay::Menu);
        }
        cx.notify();
    }

    pub(in crate::ui) fn console_overlay(&mut self, overlay: Overlay) {
        let mut focus = Focus::default();
        // A choice starts at what is chosen; the keyboard in its middle.
        match &overlay {
            Overlay::Pick(_, options) => {
                focus.row = options.iter().position(|(_, _, on)| *on).unwrap_or(0);
            }
            Overlay::Keyboard => {
                focus.set(1, 4);
                self.console.found_shown = false;
            }
            // The menu's power buttons are at its top; "Go on" is under them.
            Overlay::Menu => focus.set(1, 0),
            _ => {}
        }
        self.console.over_focus = focus;
        self.console.typed = false;
        self.console.overlay = Some(overlay);
        self.console.moved = Some(Instant::now());
    }
}

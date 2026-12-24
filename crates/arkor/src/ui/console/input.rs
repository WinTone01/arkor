//! The gamepad and the keyboard: moving the focus, holding, typing.

use super::*;

impl Library {
    pub(super) fn step_tab(&mut self, delta: i32, cx: &mut Context<Self>) {
        let tabs = Screen::TABS;
        let at = tabs
            .iter()
            .position(|t| *t == self.console.tab())
            .unwrap_or(0) as i32;
        let next = (at + delta).rem_euclid(tabs.len() as i32) as usize;
        self.shops.game = None;
        self.console_open(tabs[next].clone(), cx);
    }

    /// Input from a gamepad. It only counts while Arkor's window is in use: a game that
    /// runs must not be steering Arkor, too.
    pub(in crate::ui) fn pad(&mut self, nav: Nav, window: &mut Window, cx: &mut Context<Self>) {
        // The mod browser, like the login window below, is the console's while it is open.
        if self.console.on
            && let Some(pad) = self.mods.browser.as_ref().and_then(|b| b.pad.clone())
        {
            let word = match nav {
                Nav::Up => "up",
                Nav::Down => "down",
                Nav::Left => "left",
                Nav::Right => "right",
                Nav::Accept => "accept",
                Nav::Back => "back",
                Nav::Extra => "extra",
                Nav::Search => "search",
                Nav::Menu | Nav::Toggle => "menu",
                _ => return,
            };
            if let Ok(mut stdin) = pad.lock() {
                use std::io::Write;
                let _ = writeln!(stdin, "{word}");
            }
            return;
        }
        // The login window is the console's for now: its buttons go there.
        if self.console.on
            && let Some(l) = &self.shops.login
            && let crate::ui::shops::LoginMode::Window(_) = l.mode
            && let Some(pad) = &l.pad
        {
            let word = match nav {
                Nav::Up => "up",
                Nav::Down => "down",
                Nav::Left => "left",
                Nav::Right => "right",
                Nav::Accept => "accept",
                Nav::Back => "back",
                Nav::Extra => "extra",
                Nav::Search => "search",
                Nav::Menu | Nav::Toggle => "menu",
                _ => return,
            };
            if let Ok(mut stdin) = pad.lock() {
                use std::io::Write;
                let _ = writeln!(stdin, "{word}");
            }
            return;
        }
        // A login that ended may leave the focus nowhere: its message still answers.
        let login = self.console.on && self.shops.login.is_some() && self.running.is_empty();
        if !window.is_window_active() && !login {
            if nav == Nav::Toggle {
                // Over a game: the quick menu. Else Arkor comes forward.
                let quick = if self.console.on {
                    self.quick_open(window, cx)
                } else {
                    self.quick_open_from_desktop(window, cx)
                };
                if !quick && self.running.is_empty() {
                    window.activate_window();
                }
            }
            return;
        }
        if nav == Nav::Toggle {
            if self.console.on && matches!(self.console.screen(), Screen::Quick(_)) {
                self.quick_back(window, cx);
            } else if self.console.on {
                self.nav(Nav::Menu, window, cx);
            } else {
                self.toggle_console(window, cx);
            }
            return;
        }
        if self.console.on {
            self.console.pad = true;
            hide_pointer(window, cx);
        }
        self.nav(nav, window, cx);
    }

    /// One step of navigation, from a gamepad or the keyboard.
    pub(in crate::ui) fn nav(&mut self, nav: Nav, window: &mut Window, cx: &mut Context<Self>) {
        if !self.console.on {
            return;
        }
        // A let go before what is held to be sure was done: nothing happens.
        if nav == Nav::Release {
            if self.console.hold.take().is_some() {
                self.cue(Cue::Back);
                cx.notify();
            }
            return;
        }
        // Anything else pressed meanwhile: what was held is let go.
        if nav != Nav::Accept {
            self.console.hold = None;
        }
        // A dark screen only wakes.
        if self.idle_input() {
            return cx.notify();
        }
        // The start-up animation ends with the first input.
        self.skip_intro(cx);
        if self.skip_console_intro(cx) {
            return;
        }
        // Trying the buttons: they do nothing else; B twice leaves.
        if self.console.screen() == Screen::PadTest && self.console.overlay.is_none() {
            if nav == Nav::Back && self.pad_test_leave() {
                self.console_back(cx);
            }
            return;
        }
        // B in the quick menu: back to the game.
        if nav == Nav::Back
            && self.console.overlay.is_none()
            && matches!(self.console.screen(), Screen::Quick(_))
        {
            return self.quick_back(window, cx);
        }
        if self.shops.login.is_some() {
            let rows = self.login_rows();
            let focus = &mut self.console.over_focus;
            focus.clamp(&rows);
            match nav {
                Nav::Left | Nav::Up => {
                    let moved = focus.step(&rows, -1, 0);
                    self.cue_step(moved, 0.);
                }
                Nav::Right | Nav::Down => {
                    let moved = focus.step(&rows, 1, 0);
                    self.cue_step(moved, 0.);
                }
                Nav::Accept => {
                    let act = rows[0].items.get(focus.col()).map(|i| i.act.clone());
                    if let Some(act) = act {
                        self.console_do(act, window, cx);
                    }
                }
                Nav::Back => {
                    self.cue(Cue::Back);
                    self.console_back(cx)
                }
                _ => {}
            }
            cx.notify();
            return;
        }
        // Starting or playing: only the buttons of that screen.
        if let Some(l) = self.console.launching.clone()
            && !l.dismissed
        {
            // Waiting for its saves: the game starts without them.
            if self.saves.starting(&l.id) {
                if nav == Nav::Back {
                    self.saves_skip();
                }
                return;
            }
            match nav {
                Nav::Back | Nav::Accept => self.console_back(cx),
                Nav::Search if l.steam_may_ask() => self.console_show_steam(None, cx),
                Nav::Extra if l.playing => {
                    if let Some(g) = self.library.get(&l.id) {
                        let gid = g.game_id().to_string();
                        self.console_do(Act::Stop(gid), window, cx);
                    }
                }
                _ => {}
            }
            return;
        }
        // Up on the top bar: search and the settings.
        if self.console.overlay.is_none()
            && let Some(at) = self.console.top
        {
            match nav {
                Nav::Left | Nav::Right => {
                    let to = usize::from(nav == Nav::Right);
                    self.cue_step(to != at, 0.);
                    self.console.top = Some(to);
                }
                Nav::Down | Nav::Back => {
                    self.cue_step(true, 0.);
                    self.console.top = None;
                    self.console.moved = Some(Instant::now());
                }
                Nav::Up => {}
                Nav::Accept => {
                    self.console.top = None;
                    if at == 0 {
                        return self.nav(Nav::Search, window, cx);
                    }
                    self.cue(Cue::Open);
                    self.shops.game = None;
                    self.console_open(Screen::Settings, cx);
                }
                // Anything else is as without it.
                _ => {
                    self.console.top = None;
                    return self.nav(nav, window, cx);
                }
            }
            cx.notify();
            return;
        }
        self.keyboard_found_sync();
        let over = self.console.overlay.clone();
        let rows = match &over {
            Some(o) => self.overlay_rows(o),
            None => self.console_rows(),
        };
        let (dx, dy) = match nav {
            Nav::Left => (-1, 0),
            Nav::Right => (1, 0),
            Nav::Up => (0, -1),
            Nav::Down => (0, 1),
            Nav::PageUp => (0, -3),
            Nav::PageDown => (0, 3),
            _ => (0, 0),
        };
        // Left and right turn a choice.
        if dy == 0
            && dx != 0
            && over.is_none()
            && let Some(Item {
                act: Act::Opt(o), ..
            }) = self.focused_item(&rows)
            && self.opt_turn(&o, dx)
        {
            self.cue(Cue::Turn);
            cx.notify();
            return;
        }
        // The spotlight home: right from its last button goes to the grid at the right,
        // left from the grid's first column comes back to the buttons.
        if over.is_none()
            && dy == 0
            && dx != 0
            && self.console.screen() == Screen::Home
            && self.home_style() == HomeStyle::Spotlight
            && rows.len() > 1
        {
            let focus = self.console_focus(&rows).clone();
            let (row, col) = (focus.row, focus.col());
            let last = rows[0].items.len().saturating_sub(1);
            let to = if dx > 0 && row == 0 && col >= last {
                Some((1, 0))
            } else if dx < 0 && row > 0 && col == 0 {
                Some((0, last))
            } else {
                None
            };
            if let Some((r, c)) = to {
                self.console.left = Some((row, col));
                self.console_focus(&rows).set(r, c);
                self.console.moved = Some(Instant::now());
                self.cue_step(true, 0.);
                cx.notify();
                return;
            }
        }
        // The settings: right on a category goes into it, left from its settings back out.
        if over.is_none() && dy == 0 && dx != 0 {
            use crate::ui::console_view::Side;
            match self.side_kind() {
                Side::List if dx > 0 => {
                    if let Some(Item {
                        act: act @ Act::Screen(_),
                        ..
                    }) = self.focused_item(&rows)
                    {
                        self.cue(Cue::Open);
                        self.console_do(act, window, cx);
                        cx.notify();
                        return;
                    }
                }
                Side::Inside if dx < 0 => {
                    let focus = self.console_focus(&rows).clone();
                    let wide = rows.get(focus.row).map_or(1, |r| r.items.len());
                    if wide <= 1 || focus.col() == 0 {
                        self.cue(Cue::Back);
                        self.console_back(cx);
                        cx.notify();
                        return;
                    }
                }
                _ => {}
            }
        }
        // A long text moves.
        if dy != 0 && matches!(over, Some(Overlay::Read(..))) {
            self.console.read_at = (self.console.read_at + dy as f32).max(0.);
            cx.notify();
            return;
        }
        if (dx, dy) != (0, 0) {
            self.console.typed = false;
            let focus = match over {
                Some(_) => &mut self.console.over_focus,
                None => self.console_focus(&rows),
            };
            focus.clamp(&rows);
            let before = (focus.row, focus.col());
            let moved = focus.step(&rows, dx, dy);
            let (row, col) = (focus.row, focus.col());
            // Up from the first row: to the top bar's buttons.
            if !moved
                && nav == Nav::Up
                && row == 0
                && over.is_none()
                && !matches!(self.console.screen(), Screen::Quick(_))
            {
                self.console.top = Some(0);
                self.cue_step(true, 0.);
                cx.notify();
                return;
            }
            if moved {
                if over.is_none() {
                    self.console.left = Some(before);
                }
                self.console.moved = Some(Instant::now());
            }
            // Heard from where it is.
            let wide = rows.get(row).map_or(1, |r| r.items.len().max(1)) as f32;
            let pan = (col as f32 + 0.5) / wide - 0.5;
            self.cue_step(moved, pan);
            cx.notify();
            return;
        }
        let keyboard = over == Some(Overlay::Keyboard);
        match nav {
            Nav::Accept if keyboard && self.console.typed => self.console_do(Act::Done, window, cx),
            Nav::Accept => {
                let focus = match over {
                    Some(_) => &mut self.console.over_focus,
                    None => self.console_focus(&rows),
                };
                focus.clamp(&rows);
                let (row, col) = (focus.row, focus.col());
                if let Some(item) = rows.get(row).and_then(|r| r.items.get(col)) {
                    // Shutting down, restarting or closing the game: A is held to be sure.
                    if self.needs_hold(&item.act) {
                        self.console.hold = Some((item.act.clone(), Instant::now()));
                        cx.notify();
                        return;
                    }
                    self.console_do(item.act.clone(), window, cx);
                }
            }
            Nav::Back => {
                self.cue(Cue::Back);
                self.console_back(cx)
            }
            Nav::Extra if keyboard => self.console_do(Act::Backspace, window, cx),
            Nav::Extra if matches!(over, Some(Overlay::Folder(..))) => {
                self.console_do(Act::FolderPick, window, cx)
            }
            Nav::Search if keyboard => self.console_do(Act::Key(' '), window, cx),
            Nav::Menu if keyboard => self.console_do(Act::Done, window, cx),
            Nav::Menu => {
                if matches!(over, Some(Overlay::Menu | Overlay::Folder(..))) {
                    self.cue(Cue::Back);
                    self.console.overlay = None;
                } else if over.is_none() {
                    self.cue(Cue::Open);
                    self.console_overlay(Overlay::Menu);
                }
            }
            _ if over.is_some() => {}
            Nav::PrevTab => {
                self.cue(Cue::Tab);
                self.step_tab(-1, cx)
            }
            Nav::NextTab => {
                self.cue(Cue::Tab);
                self.step_tab(1, cx)
            }
            Nav::Search => {
                self.cue(Cue::Open);
                if !matches!(self.console.screen(), Screen::Library | Screen::Stores) {
                    self.console_open(Screen::Library, cx);
                }
                self.console_overlay(Overlay::Keyboard);
            }
            Nav::Extra => {
                if let Some(act) = self.focused_item(&rows).and_then(|i| self.extra(&i)) {
                    self.console_do(act, window, cx);
                }
            }
            _ => {}
        }
        cx.notify();
    }

    /// The library's games that match what is typed on the keyboard (when searching it).
    pub(in crate::ui) fn keyboard_found(&self) -> Vec<&LibraryGame> {
        if self.console.secret.is_some()
            || self.console.edit.is_some()
            || self.console.screen() != Screen::Library
        {
            return Vec::new();
        }
        let typed = self.console.query.trim();
        if typed.is_empty() {
            return Vec::new();
        }
        self.library
            .games
            .iter()
            .filter(|g| !g.hidden && arkor_core::fuzzy::matches(typed, &g.name))
            .collect()
    }

    /// The keyboard's focus stays on its key when the row of games comes or goes.
    pub(in crate::ui) fn keyboard_found_sync(&mut self) {
        let now =
            self.console.overlay == Some(Overlay::Keyboard) && !self.keyboard_found().is_empty();
        if now == self.console.found_shown {
            return;
        }
        let f = &mut self.console.over_focus;
        let (row, col) = (f.row, f.col());
        if now {
            f.set(row + 1, col);
        } else if row > 0 {
            f.set(row - 1, col);
        } else {
            f.set(0, 0);
        }
        self.console.found_shown = now;
    }

    /// Reads what a settings category shows, when it is not known yet: the list shows the
    /// focused one whole, so it is wanted before going in (asked again after a while).
    pub(in crate::ui) fn console_warm(
        &mut self,
        c: crate::ui::console_settings::AppCat,
        cx: &mut Context<Self>,
    ) {
        use crate::ui::console_settings::AppCat;
        if cfg!(test)
            || self
                .console
                .warmed
                .get(&c)
                .is_some_and(|t| t.elapsed() < Duration::from_secs(8))
        {
            return;
        }
        let need = match c {
            AppCat::System | AppCat::Tools => self.system.info.is_none(),
            AppCat::Proton => {
                let v = self.protons.variant;
                !self.protons.releases.contains_key(v.label()) && !self.protons.loading
            }
            AppCat::Display if !arkor_launch::system::has("kscreen-doctor") => false,
            c => self.sys_missing(c),
        };
        if !need {
            return;
        }
        self.console.warmed.insert(c, Instant::now());
        match c {
            AppCat::System | AppCat::Tools => self.scan_system(cx),
            AppCat::Proton => {
                let v = self.protons.variant;
                self.load_releases(v, cx);
            }
            c => self.sys_load(c, cx),
        }
    }

    /// What the pad's A is held for (the mouse and the keyboard do it at once).
    pub(in crate::ui) fn needs_hold(&self, act: &Act) -> bool {
        self.console.pad
            && match act {
                Act::Power(Power::Off | Power::Restart) => true,
                Act::Stop(_) => {
                    self.console.overlay.is_none()
                        && matches!(self.console.screen(), Screen::Quick(_))
                }
                _ => false,
            }
    }

    /// How long A is held to be sure.
    pub(in crate::ui) const HOLD: Duration = Duration::from_millis(1100);

    /// A held long enough: it is done.
    pub(in crate::ui) fn hold_step(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some((act, at)) = self.console.hold.clone() else {
            return;
        };
        self.console.unsettled = true;
        if at.elapsed() >= Self::HOLD {
            self.console.hold = None;
            self.cue(Cue::Open);
            self.console_do(act, window, cx);
        }
    }

    /// The second action of an item (X): a game plays at once, a download is cancelled.
    pub(in crate::ui) fn extra(&self, item: &Item) -> Option<Act> {
        match &item.act {
            Act::Screen(Screen::Game(id)) => {
                let gid = self.library.get(id)?.game_id().to_string();
                Some(if self.running.contains_key(&gid) {
                    Act::Stop(gid)
                } else {
                    Act::Play(gid)
                })
            }
            Act::Screen(Screen::ShopGame(shop, id)) if self.shops.is_installed(*shop, id) => {
                Some(Act::ShopPlay(*shop, id.clone()))
            }
            Act::Download(key) | Act::DownloadMenu(key)
                if downloads::items().iter().any(|i| i.key == *key) =>
            {
                Some(Act::CancelDownload(key.clone()))
            }
            Act::ModsToggle(name) => Some(Act::ModsMenu(name.clone())),
            _ => None,
        }
    }

    /// What the keyboard writes into: a text being edited, or the search.
    pub(super) fn typing(&mut self) -> &mut String {
        if let Some((_, text)) = &mut self.console.secret {
            return text;
        }
        match &mut self.console.edit {
            Some((_, text)) => text,
            None => &mut self.console.query,
        }
    }

    pub(super) fn typed_into(&mut self, cx: &mut Context<Self>) {
        if self.console.edit.is_none() && self.console.secret.is_none() {
            self.search_changed(cx);
        } else {
            cx.notify();
        }
    }

    /// A key typed on a real keyboard, for the search. `true` when it was used.
    pub(in crate::ui) fn console_type(
        &mut self,
        key: &str,
        text: Option<&str>,
        cx: &mut Context<Self>,
    ) -> bool {
        if !self.console.on || self.console.overlay != Some(Overlay::Keyboard) {
            return false;
        }
        if key == "backspace" {
            self.typing().pop();
        } else if let Some(t) = text.filter(|t| t.chars().all(|c| !c.is_control())) {
            self.typing().push_str(t);
        } else {
            return false;
        }
        self.console.typed = true;
        self.typed_into(cx);
        true
    }

    pub(super) fn search_changed(&mut self, cx: &mut Context<Self>) {
        self.shops.query = self.console.query.clone();
        // The desktop page's field shows the same search.
        self.fields.remove("shop-search");
        let focus = self.console.focus_mut();
        focus.set(0, 0);
        focus.scroll = 0.;
        cx.notify();
    }
}

//! What stands around every screen: the picture behind, the top bar, the hints at the foot.

use super::*;

impl Library {
    // ---- Behind everything ----

    /// Decodes the pictures of what is next to the focus, so they are there when it moves.
    pub(super) fn warm_behind(&mut self, rows: &[Row]) {
        if !matches!(
            self.console.screen(),
            Screen::Home | Screen::Library | Screen::Stores
        ) {
            return;
        }
        let f = self.console.focus();
        let mut near = Vec::new();
        for (dr, dc) in [(0i32, -1i32), (0, 1), (-1, 0), (1, 0), (0, 2)] {
            let r = f.row as i32 + dr;
            let Some(row) = usize::try_from(r).ok().and_then(|r| rows.get(r)) else {
                continue;
            };
            let col = if dr == 0 {
                f.col() as i32 + dc
            } else {
                // Another row remembers its own column; near enough.
                f.col() as i32
            };
            if let Some(Item {
                look: Look::Cover(art),
                ..
            }) = usize::try_from(col).ok().and_then(|c| row.items.get(c))
            {
                near.push(art.clone());
            }
        }
        // Only a decode is started here, no download (`shop_wide` fetches when missing).
        let mut cx_free = Vec::new();
        for art in near {
            let path = match &art {
                Art::Game(id) => match self.library.get(id).map(|g| g.kind.clone()) {
                    Some(arkor_core::library::GameKind::Steam { appid }) => {
                        self.steam_hero(&appid).map(|p| (p, Size::Wide))
                    }
                    _ => None,
                },
                Art::File(..) => None,
                Art::Shop(shop, id) => {
                    arkor_launch::shops::covers::wide(*shop, id).map(|p| (p, Size::Wide))
                }
            };
            cx_free.extend(path);
        }
        for (path, size) in cx_free {
            cover_art::backdrop_ready(&path, size);
        }
    }

    /// Follows the focus with the picture behind the screen, when it rests.
    pub(super) fn step_behind(&mut self, item: &Option<Item>, f: Frame, cx: &mut Context<Self>) {
        let art = match self.console.screen() {
            Screen::Game(id)
            | Screen::GameSettings(id)
            | Screen::GameCat(id, _)
            | Screen::Saves(id)
            | Screen::Mods(id)
            | Screen::Quick(id)
            | Screen::Covers(id)
            | Screen::Trouble(id) => Some(Art::Game(id)),
            Screen::ShopGame(shop, id) => Some(Art::Shop(shop, id)),
            Screen::Steam(app, _) => Some(Art::Shop(Shop::Steam, app.to_string())),
            _ => match item.as_ref().map(|i| &i.look) {
                Some(Look::Cover(art)) => Some(art.clone()),
                // Over buttons and lines the last picture stays.
                _ => None,
            },
        };
        let now = Instant::now();
        if let Some(art) = art
            && self
                .console
                .behind_art
                .as_ref()
                .is_none_or(|(a, _)| *a != art)
        {
            self.console.behind_art = Some((art, now));
        }
        let Some((art, at)) = self.console.behind_art.clone() else {
            return;
        };
        // Resting on a store game: its store answer is asked for already.
        if let Art::Shop(shop, id) = &art
            && at.elapsed() > Duration::from_millis(600)
        {
            self.shop_prefetch_info(*shop, id, cx);
        }
        if at.elapsed() < REST && self.console.behind.is_some() && !f.still {
            self.console.unsettled = true;
            return;
        }
        let wanted = self.console_behind(&art, cx);
        if wanted == self.console.behind {
            return;
        }
        // One fade at a time, and only to what can be drawn.
        if let Some(b) = &wanted
            && !cover_art::backdrop_ready(&b.path, b.size)
        {
            self.console.unsettled = true;
            return;
        }
        if since(self.console.behind_at, FADE_TIME) < 1. && !f.still {
            return;
        }
        self.console.behind_before = self.console.behind.take();
        self.console.behind = wanted;
        self.console.behind_at = Some(now);
    }

    pub(super) fn render_behind(&self, f: Frame, spotlight: bool) -> Div {
        let t = if f.still {
            1.
        } else {
            since(self.console.behind_at, FADE_TIME)
        };
        let strength = if spotlight { 1. } else { 0.5 };
        let picture = |b: &crate::ui::console::Behind, opacity: f32| {
            // The game's picture fills the screen; the scrims below keep the writing readable.
            let (h, o) = match b.size {
                Size::Blur => (f.vh, 0.55),
                _ => (f.vh, 1.),
            };
            // No wide picture: the cover's colours, softened, fill the room.
            if b.size == Size::Cover {
                return div()
                    .absolute()
                    .inset_0()
                    .opacity((opacity * strength * 0.9).max(0.001))
                    .child(cover_art::backdrop(b.path.clone(), Size::Blur, 0.).size_full());
            }
            div()
                .absolute()
                .top_0()
                .left_0()
                .w(px(f.vw))
                .h(px(h))
                .opacity((opacity * o * strength).max(0.001))
                .child(cover_art::backdrop(b.path.clone(), b.size, 0.).size_full())
        };
        let mut out = div().absolute().inset_0().bg(cpal::bg());
        // The minimal home: a plain room, no picture.
        if self.console.screen() == Screen::Home && self.home_style() == HomeStyle::Minimal {
            return out;
        }
        if self.console.behind.is_none() {
            out = out.child(crate::ui::backdrop::glow(
                0.78,
                -0.06,
                1100. * f.u,
                420. * f.u,
                260. * f.u,
                pal::accent().opacity(0.28),
            ));
        }
        if t < 1.
            && let Some(b) = &self.console.behind_before
        {
            out = out.child(picture(b, 1. - t));
        }
        if let Some(b) = &self.console.behind {
            out = out.child(picture(b, t));
        }
        // Text stays readable: darker to the left, at the top and towards the bottom.
        let room = cpal::bg();
        out.child(div().absolute().inset_0().bg(linear_gradient(
            90.,
            linear_color_stop(room.opacity(0.88), 0.),
            linear_color_stop(room.opacity(0.), 0.62),
        )))
        .child(
            div()
                .absolute()
                .left_0()
                .right_0()
                .bottom_0()
                .h(px(f.vh * 0.48))
                .bg(linear_gradient(
                    180.,
                    linear_color_stop(room.opacity(0.), 0.),
                    linear_color_stop(room.opacity(0.95), 1.),
                )),
        )
        .child(
            div()
                .absolute()
                .top_0()
                .left_0()
                .right_0()
                .h(px(240. * f.u))
                .bg(linear_gradient(
                    180.,
                    linear_color_stop(room.opacity(0.6), 0.),
                    linear_color_stop(room.opacity(0.), 1.),
                )),
        )
    }

    // ---- The top and the bottom ----

    /// The middle of the logo at the top (the tabs beside it are a little taller).
    pub(super) fn logo_y(&self, u: f32) -> f32 {
        40. * u + 10. * u + 25. * u * 1.618 / 2.
    }

    pub(super) fn console_top(&self, f: Frame, cx: &mut Context<Self>) -> Div {
        let u = f.u;
        let tab = self.console.tab();
        // The tabs are words; the chosen one is white with a short line under it.
        let mut tabs = div().flex().items_start().gap(px(36. * u));
        for (ix, screen) in Screen::TABS.into_iter().enumerate() {
            let label = match screen {
                Screen::Home => self.tr("Home", "Ana sayfa"),
                Screen::Library => self.tr("Library", "Kütüphane"),
                Screen::Stores => self.tr("Stores", "Mağazalar"),
                _ => self.tr("Downloads", "İndirilenler"),
            };
            let on = tab == screen;
            tabs = tabs.child(
                div()
                    .id(("console-tab", ix))
                    .flex()
                    .flex_col()
                    // The short line sits under the middle of the word, as in the design.
                    .items_center()
                    .gap(px(6. * u))
                    .text_size(px(28. * u))
                    .font_weight(if on {
                        FontWeight::SEMIBOLD
                    } else {
                        FontWeight::MEDIUM
                    })
                    .cursor_pointer()
                    .text_color(if on { cpal::text() } else { cpal::muted() })
                    .when(!on, |d| d.hover(|h| h.text_color(cpal::text_soft())))
                    .child(label)
                    .child(div().w(px(28. * u)).h(px(3. * u)).rounded_full().bg(if on {
                        cpal::text()
                    } else {
                        gpui::transparent_black()
                    }))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.shops.game = None;
                        this.console_open(screen.clone(), cx)
                    })),
            );
        }
        // A round glass button; white when the focus is up on it.
        let top = self.console.top;
        let round = |id: &'static str, icon: &'static str, n: usize| {
            let focused = top == Some(n);
            div()
                .id(id)
                .size(px(52. * u))
                .flex()
                .items_center()
                .justify_center()
                .rounded_full()
                .border_1()
                .cursor_pointer()
                .map(|d| {
                    if focused {
                        d.bg(cpal::focus())
                            .border_color(gpui::transparent_black())
                            .shadow(vec![BoxShadow {
                                color: cpal::focus().opacity(0.3),
                                offset: point(px(0.), px(0.)),
                                blur_radius: px(24. * u),
                                spread_radius: px(0.),
                                inset: false,
                            }])
                    } else {
                        d.bg(cpal::glass())
                            .border_color(cpal::glass_line())
                            .hover(|h| h.bg(cpal::glass_hi()))
                    }
                })
                .child(style::icon(
                    icon,
                    22. * u,
                    if focused {
                        cpal::on_focus()
                    } else {
                        cpal::text()
                    },
                ))
        };
        let mut right = div()
            .flex()
            .items_center()
            .gap(px(18. * u))
            .text_size(px(23. * u))
            .text_color(cpal::text_soft())
            .child(
                round("console-find", "search", 0).on_click(cx.listener(|this, _, w, cx| {
                    this.console.pad = false;
                    this.nav(Nav::Search, w, cx)
                })),
            )
            .child(
                round("console-settings", "settings", 1).on_click(cx.listener(|this, _, _, cx| {
                    this.shops.game = None;
                    this.console_open(Screen::Settings, cx)
                })),
            );
        // A newer Arkor.
        if let Some(r) = &self.app_update.available
            && !self.app_update.installing
        {
            right = right.child(
                div()
                    .id("console-arkor")
                    .flex()
                    .items_center()
                    .gap(px(8. * u))
                    .cursor_pointer()
                    .text_color(pal::accent_light())
                    .child(style::icon("sparkles", 22. * u, pal::accent_light()))
                    .child(format!("Arkor {}", r.version))
                    .on_click(cx.listener(|this, _, w, cx| {
                        this.console_do(crate::ui::console::Act::AskArkor, w, cx)
                    })),
            );
        }
        // What is downloading.
        let active = arkor_launch::progress::list();
        if let Some(e) = active.iter().find(|e| e.fraction().is_some()) {
            right = right.child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8. * u))
                    .child(style::icon("download", 22. * u, pal::accent_light()))
                    .child(self.percent(e.fraction().unwrap_or(0.))),
            );
        }
        if let Some(pad) = gamepad::pad()
            && let Some((percent, charging)) = pad.battery
        {
            let icon = match (charging, percent) {
                (true, _) => "battery-charging",
                (_, 70..) => "battery-full",
                (_, 30..) => "battery-medium",
                _ => "battery-low",
            };
            let color = if percent < 20 && !charging {
                pal::warning()
            } else {
                cpal::text_soft()
            };
            right = right.child(
                div()
                    .h(px(52. * u))
                    .px(px(18. * u))
                    .flex()
                    .items_center()
                    .gap(px(12. * u))
                    .rounded_full()
                    .bg(cpal::glass())
                    .border_1()
                    .border_color(cpal::glass_line())
                    .child(style::icon("gamepad-2", 22. * u, color))
                    .child(style::icon(icon, 22. * u, color)),
            );
        }
        right = right.child(
            div()
                .text_size(px(28. * u))
                .text_color(cpal::text())
                .font_weight(FontWeight::SEMIBOLD)
                .child(clock()),
        );
        let hint = |pad: &'static str, key: &'static str| {
            self.console_glyph(if self.console.pad { pad } else { key }, f)
        };
        div()
            .absolute()
            .top(px(40. * u))
            .left(px(f.margin))
            .right(px(f.margin))
            .flex()
            .items_center()
            .justify_between()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(20. * u))
                    .child(
                        // The start-up animation brings it.
                        div()
                            .opacity(if self.console.intro.is_some() { 0. } else { 1. })
                            .child(style::logo(48. * u)),
                    )
                    .child(hint("LB", "⇧Tab").opacity(0.8))
                    .child(tabs)
                    .child(hint("RB", "Tab").opacity(0.8)),
            )
            .child(right)
    }

    /// A button or key as drawn in hints, as in the design's signs: the pad's buttons as
    /// black discs (PlayStation's shapes, Xbox's letters), its shoulders, the menu button
    /// and the cross; the keyboard's keys as black keys with their names or signs.
    pub(super) fn console_glyph(&self, text: &'static str, f: Frame) -> Div {
        let u = f.u;
        let sign = |name: &str, w: f32, color: gpui::Hsla| {
            svg()
                .path(gpui::SharedString::from(format!("arkor/pad-{name}.svg")))
                .w(px(w * u))
                .h(px(32. * u))
                .flex_none()
                .text_color(color)
        };
        let white = gpui::white();
        let black = gpui::black();
        // A black key (or disc) with what is on it.
        let cap = |round: bool| {
            div()
                .flex_none()
                .h(px(32. * u))
                .min_w(px(32. * u))
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(if round { 16. } else { 8. } * u))
                .bg(black)
                .text_color(white)
                .font_weight(FontWeight::BOLD)
        };
        let word = |w: &str| {
            cap(false)
                .px(px(6. * u))
                .text_size(px(16. * u))
                .child(w.to_uppercase())
        };
        if !self.console.pad {
            return match text {
                "↵" => cap(false).child(sign("kb-enter", 40., white)),
                "⌫" => cap(false).child(sign("kb-backspace", 40., white)),
                "◀ ▶" => div()
                    .flex()
                    .gap(px(4. * u))
                    .child(cap(false).child(sign("kb-left", 32., white)))
                    .child(cap(false).child(sign("kb-right", 32., white))),
                t if t.contains(' ') || t.starts_with('⇧') => {
                    // Keys pressed together: one after the other.
                    let parts: Vec<String> = match t.strip_prefix('⇧') {
                        Some(rest) => vec!["Shift".into(), rest.into()],
                        None => t.split(' ').map(String::from).collect(),
                    };
                    let mut row = div().flex().gap(px(4. * u));
                    for p in parts {
                        row = row.child(word(&p));
                    }
                    row
                }
                t => word(t),
            };
        }
        let kind = self.pad_kind();
        let ps = kind == gamepad::Kind::PlayStation;
        match text {
            "A" | "B" | "X" | "Y" if ps => cap(true).child(sign(
                match text {
                    "A" => "ps-a",
                    "B" => "ps-b",
                    "X" => "ps-x",
                    _ => "ps-y",
                },
                32.,
                white,
            )),
            "A" | "B" | "X" | "Y" => cap(true).text_size(px(18. * u)).child(kind.glyph(text)),
            // The shoulders: their own shape, the name on it.
            "LB" | "RB" => div()
                .relative()
                .size(px(32. * u))
                .flex_none()
                .child(div().absolute().inset_0().child(sign("bumper", 32., black)))
                .child(
                    div()
                        .absolute()
                        .inset_0()
                        .pt(px(6. * u))
                        .flex()
                        .items_center()
                        .justify_center()
                        .text_size(px(15. * u))
                        .font_weight(FontWeight::BOLD)
                        .text_color(white)
                        .child(kind.glyph(text)),
                ),
            "Menu" if ps => cap(false)
                .rounded(px(3. * u))
                .child(sign("ps-menu", 32., white)),
            "Menu" if kind == gamepad::Kind::Xbox => cap(true).child(sign("xbox-menu", 32., white)),
            "◀ ▶" => div()
                .relative()
                .size(px(32. * u))
                .flex_none()
                .child(
                    div()
                        .absolute()
                        .inset_0()
                        .child(sign("dpad-rest", 32., black)),
                )
                .child(
                    div()
                        .absolute()
                        .inset_0()
                        .child(sign("dpad-top", 32., white)),
                ),
            t => cap(true)
                .px(px(8. * u))
                .text_size(px(16. * u))
                .child(kind.glyph(t)),
        }
    }

    pub(super) fn console_footer(&self, item: &Option<Item>, f: Frame, cx: &mut Context<Self>) -> Div {
        if !self.console_theme().hints {
            return div();
        }
        let u = f.u;
        let pad = self.console.pad;
        let mut hints: Vec<(&'static str, &'static str, Nav)> = Vec::new();
        let keyboard = self.console.overlay == Some(Overlay::Keyboard);
        let login = self.shops.login.is_some();
        // What A does with the focused thing.
        let accept = match item {
            _ if self.console.overlay.is_some() || login => self.tr("Choose", "Seç"),
            Some(Item {
                act: Act::Play(_), ..
            }) => self.tr("Play", "Oyna"),
            Some(Item {
                look:
                    Look::Line {
                        value: Value::Switch(_),
                        ..
                    },
                ..
            }) => self.tr("Change", "Değiştir"),
            _ => self.tr("Choose", "Seç"),
        };
        hints.push((if pad { "A" } else { "↵" }, accept, Nav::Accept));
        if self.console.overlay.is_none()
            && !login
            && let Some(Item {
                look:
                    Look::Line {
                        value: Value::Choice(_),
                        ..
                    },
                ..
            }) = item
        {
            hints.push(("◀ ▶", self.tr("Change", "Değiştir"), Nav::Right));
        }
        let folder = matches!(self.console.overlay, Some(Overlay::Folder(..)));
        if folder {
            hints.push((
                if pad { "X" } else { "Del" },
                self.tr("Choose this folder", "Bu klasörü seç"),
                Nav::Extra,
            ));
        }
        if keyboard {
            hints.push((
                if pad { "X" } else { "⌫" },
                self.tr("Delete", "Sil"),
                Nav::Extra,
            ));
            if pad {
                hints.push(("Y", self.tr("Space", "Boşluk"), Nav::Search));
            }
        } else if self.console.overlay.is_none() && !login {
            let extra = item.as_ref().and_then(|i| self.extra(i)).map(|a| match a {
                Act::Stop(_) => self.tr("Stop", "Durdur"),
                Act::CancelDownload(_) => self.tr("Cancel", "İptal et"),
                Act::ModsMenu(_) => self.tr("More", "Diğer"),
                _ => self.tr("Play", "Oyna"),
            });
            if let Some(text) = extra
                && !matches!(
                    item,
                    Some(Item {
                        act: Act::Play(_),
                        ..
                    })
                )
            {
                hints.push((if pad { "X" } else { "Del" }, text, Nav::Extra));
            }
            // Searching is where the games are.
            if matches!(
                self.console.screen(),
                Screen::Home | Screen::Library | Screen::Stores
            ) {
                hints.push((
                    if pad { "Y" } else { "Ctrl F" },
                    self.tr("Search", "Ara"),
                    Nav::Search,
                ));
            }
        }
        // The home has nothing behind it.
        let home = self.console.screen() == Screen::Home && self.console.overlay.is_none();
        let ask = matches!(self.console.overlay, Some(Overlay::Ask(..)));
        if !home {
            hints.push((
                if pad { "B" } else { "Esc" },
                if folder {
                    self.tr("Up", "Üst klasör")
                } else if ask {
                    self.tr("Cancel", "Vazgeç")
                } else {
                    self.tr("Back", "Geri")
                },
                Nav::Back,
            ));
        }
        if !login && !ask {
            hints.push((
                if pad { "Menu" } else { "F10" },
                if keyboard {
                    self.tr("Done", "Tamam")
                } else if folder {
                    self.tr("Cancel", "Vazgeç")
                } else if self.console.overlay == Some(Overlay::Menu) {
                    self.tr("Close", "Kapat")
                } else {
                    self.tr("Menu", "Menü")
                },
                Nav::Menu,
            ));
        }
        // The hints sit in a smoked-glass capsule at the bottom right.
        let mut right = div()
            .h(px(56. * u))
            .px(px(24. * u))
            .flex()
            .items_center()
            .gap(px(28. * u))
            .rounded_full()
            .bg(cpal::glass_dark())
            .border_1()
            .border_color(cpal::glass_line());
        for (ix, (glyph, text, nav)) in hints.into_iter().enumerate() {
            right = right.child(
                div()
                    .id(("console-hint", ix))
                    .flex()
                    .items_center()
                    .gap(px(10. * u))
                    .cursor_pointer()
                    .child(self.console_glyph(glyph, f))
                    .child(div().text_color(cpal::text_soft()).child(text))
                    .on_click(cx.listener(move |this, _, w, cx| this.nav(nav, w, cx))),
            );
        }
        div()
            .absolute()
            .bottom(px(36. * u))
            .left(px(f.margin))
            .right(px(f.margin))
            .h(px(56. * u))
            .flex()
            .items_center()
            .justify_between()
            .gap(px(40. * u))
            .text_size(px(20. * u))
            .font_weight(FontWeight::MEDIUM)
            .child(
                div()
                    .min_w_0()
                    .truncate()
                    .text_color(cpal::muted())
                    .children(self.status.clone()),
            )
            .child(right.flex_none())
    }
}

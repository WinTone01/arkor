//! The chosen game in large: its name, facts and buttons, and the rail under it.

use super::*;

impl Library {
    // ---- The focused game, large ----

    pub(super) fn spotlight(&self, item: &Option<Item>, f: Frame) -> Option<Div> {
        let home = self.console.screen() == Screen::Home && self.home_pick().is_some();
        if f.rail || self.game_glass() || home {
            return self.hero(f);
        }
        let u = f.u;
        let (title, mut meta): (String, Vec<String>) = match self.console.screen() {
            Screen::Home => match item.as_ref().map(|i| &i.act)? {
                Act::Screen(Screen::Game(id)) => self.spotlight_game(id)?,
                Act::Screen(Screen::ShopGame(shop, _)) => {
                    (item.as_ref()?.label.clone(), vec![shop.name().to_string()])
                }
                _ => ("Arkor".into(), Vec::new()),
            },
            Screen::Trouble(id) => {
                let (title, _) = self.spotlight_game(&id)?;
                (
                    title,
                    vec![
                        self.tr("Why did it not start?", "Neden açılmadı?")
                            .to_string(),
                    ],
                )
            }
            Screen::Covers(id) => {
                let (title, _) = self.spotlight_game(&id)?;
                (title, vec![self.tr("Cover", "Kapak").to_string()])
            }
            Screen::AddGames => (
                self.tr("Add games", "Oyun ekle").to_string(),
                vec![self.tr("Library", "Kütüphane").to_string()],
            ),
            Screen::Quick(id) => {
                let (title, _) = self.spotlight_game(&id)?;
                (title, vec![self.tr("Playing", "Oynanıyor").to_string()])
            }
            Screen::Saves(id) => {
                let (title, _) = self.spotlight_game(&id)?;
                (title, vec![self.tr("Saves", "Oyun kayıtları").to_string()])
            }
            Screen::Mods(id) => {
                let (title, _) = self.spotlight_game(&id)?;
                (title, vec![self.tr("Mods", "Modlar").to_string()])
            }
            Screen::Steam(app, page) => (
                self.steam_name(app),
                vec!["Steam".to_string(), self.steam_page_name(page).to_string()],
            ),
            Screen::ShopGame(shop, id) => {
                let title = self
                    .shops
                    .find(shop, &id)
                    .map(|g| g.title.clone())
                    .or_else(|| self.shops.installed(shop, &id).map(|g| g.title.clone()))
                    .unwrap_or_default();
                let mut meta = vec![shop.name().to_string()];
                if let Some(g) = self.shops.installed(shop, &id) {
                    meta.push(self.tr("Installed", "Kurulu").into());
                    if let Some(s) = g.size {
                        meta.push(arkor_launch::progress::human_bytes(s));
                    }
                }
                (title, meta)
            }
            _ => return None,
        };
        meta.retain(|m| !m.is_empty());
        let long = title.chars().count() > 34;
        Some(
            div()
                .absolute()
                .left(px(f.margin))
                .top(px(150. * u))
                .w(px((1180. * u).min(f.width)))
                .h(px(286. * u))
                .flex()
                .flex_col()
                .justify_end()
                .gap(px(14. * u))
                .child(
                    div()
                        .text_size(px(if long { 60. } else { 96. } * u))
                        .line_height(relative(1.1))
                        .font_weight(FontWeight::BOLD)
                        .text_color(cpal::text())
                        .line_clamp(2)
                        .child(title),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(14. * u))
                        .text_size(px(22. * u))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(cpal::text_soft())
                        .child(meta.join("  ·  ")),
                ),
        )
    }

    pub(super) fn spotlight_game(&self, id: &str) -> Option<(String, Vec<String>)> {
        let g = self.library.get(id)?;
        let gid = g.game_id();
        let (played, last) = self.playtime(&gid);
        let mut meta = vec![self.kind_label(g).to_string()];
        if self.running.contains_key(&gid.to_string()) {
            meta.push(self.tr("Running", "Çalışıyor").into());
        } else if let Some(last) = last {
            meta.push(crate::ui::game_page::ago(
                arkor_core::stats::now().saturating_sub(last),
                self.global.language,
            ));
        }
        if played > 0 {
            meta.push(self.played_short(played));
        }
        Some((g.name.clone(), meta))
    }

    /// A game's page in the glass look: its buttons under its large title.
    pub(in crate::ui) fn game_glass(&self) -> bool {
        matches!(self.console.screen(), Screen::Game(_))
    }

    /// What a game is, in a word on a small white label: its store, or the system.
    pub(in crate::ui) fn store_badge(&self, g: &arkor_core::library::LibraryGame) -> String {
        use arkor_core::library::GameKind;
        match (&g.kind, self.entry_shop(g)) {
            (GameKind::Steam { .. }, _) => "STEAM".into(),
            (_, Some((Shop::Epic, _))) => "EPIC".into(),
            (_, Some((Shop::Gog, _))) => "GOG".into(),
            (_, Some((Shop::Amazon, _))) => "AMAZON".into(),
            (_, Some((Shop::Steam, _))) => "STEAM".into(),
            (GameKind::Windows, _) => "WINDOWS".into(),
            (GameKind::Linux, _) => "LINUX".into(),
            (GameKind::Emulated { system, .. }, _) => system.to_uppercase(),
            _ => self.kind_label(g).to_uppercase(),
        }
    }

    pub(super) fn badge(&self, text: String, f: Frame) -> Div {
        let u = f.u;
        div()
            .flex_none()
            .px(px(10. * u))
            .py(px(4. * u))
            .rounded(px(8. * u))
            .bg(cpal::focus())
            .text_size(px(14. * u))
            .font_weight(FontWeight::BOLD)
            .text_color(cpal::on_focus())
            .child(text)
    }

    /// How long a game was played, when last, how big it is: (icon, words).
    pub(super) fn hero_meta(&self, id: &str) -> Vec<(&'static str, String)> {
        let Some(g) = self.library.get(id) else {
            return Vec::new();
        };
        let gid = g.game_id();
        let (played, last) = self.playtime(&gid);
        let mut out = Vec::new();
        if played > 0 {
            let hours = played / 3600;
            let text = if hours > 0 {
                format!("{hours} {}", self.tr("h played", "sa oynandı"))
            } else {
                format!(
                    "{} {}",
                    (played / 60).max(1),
                    self.tr("min played", "dk oynandı")
                )
            };
            out.push(("clock", text));
        }
        if self.running.contains_key(&gid.to_string()) {
            out.push(("circle-play", self.tr("Running", "Çalışıyor").into()));
        } else if let Some(last) = last {
            out.push((
                "rotate-ccw",
                crate::ui::game_page::ago(
                    arkor_core::stats::now().saturating_sub(last),
                    self.global.language,
                ),
            ));
        }
        if let Some(bytes) = self.game_size(g) {
            out.push(("hard-drive", arkor_launch::progress::human_bytes(bytes)));
        }
        out
    }

    /// The glass home's and a game page's large part: the game's name and what it is.
    pub(super) fn hero(&self, f: Frame) -> Option<Div> {
        let u = f.u;
        let (g, home) = match self.console.screen() {
            Screen::Home => (self.home_pick()?, true),
            Screen::Game(id) => (self.library.get(&id)?, false),
            _ => return None,
        };
        let mut out = div().absolute().inset_0();
        let style = if home { Some(self.home_style()) } else { None };
        // Larger covers push what is under the rail down.
        let grew = 192. * (f.scale - 1.);
        // The home: under the rail, the name of the game it rests on.
        if style == Some(HomeStyle::Rail) {
            out = out.child(
                div()
                    .absolute()
                    .left(px(f.margin))
                    .top(px((390. + grew) * u))
                    .flex()
                    .items_center()
                    .gap(px(12. * u))
                    .child(self.badge(self.store_badge(g), f))
                    .child(
                        div()
                            .text_size(px(24. * u))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(g.name.clone()),
                    ),
            );
        }
        // Over the name: "continue playing", or the store and Proton on a game's page.
        let over: Option<AnyElement> = if home {
            self.console_recent()
                .first()
                .is_some_and(|r| r.id == g.id)
                .then(|| {
                    spaced(
                        self.tr("CONTINUE PLAYING", "OYNAMAYA DEVAM ET"),
                        16. * u,
                        0.14,
                    )
                    .text_size(px(16. * u))
                    .font_weight(FontWeight::BOLD)
                    .text_color(cpal::text_soft())
                    .into_any_element()
                })
        } else {
            use arkor_core::library::GameKind;
            let proton = matches!(
                g.kind,
                GameKind::Windows | GameKind::Epic { .. } | GameKind::Amazon { .. }
            ) && self.entry().is_some_and(|e| e.id == g.id);
            let what = proton.then(|| {
                let p = crate::ui::console::Opt::Game(crate::ui::console_settings::GameOpt::Proton);
                match self.opt_value(&p) {
                    Value::Choice(t) | Value::Text(t) => format!("Proton · {t}"),
                    _ => "Proton".into(),
                }
            });
            Some(
                div()
                    .flex()
                    .items_center()
                    .gap(px(12. * u))
                    .child(self.badge(self.store_badge(g), f))
                    .children(what.map(|w| {
                        div()
                            .text_size(px(20. * u))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(cpal::text_soft())
                            .child(w)
                    }))
                    .into_any_element(),
            )
        };
        let long = g.name.chars().count() > 22;
        // The size of the name, and whether it is kept to one line (the small headers).
        let (title, one_line) = match style {
            Some(HomeStyle::Compact | HomeStyle::Minimal) => (56., true),
            Some(HomeStyle::Grid) => (64., true),
            Some(HomeStyle::Spotlight) => (if long { 56. } else { 80. }, false),
            _ => (if long { 72. } else { 104. }, false),
        };
        let mut meta = div().flex().items_center().gap(px(22. * u));
        for (icon, text) in self.hero_meta(&g.id) {
            meta = meta.child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8. * u))
                    .child(style::icon(icon, 20. * u, cpal::text_soft()))
                    .child(text),
            );
        }
        // The block grows upwards from where its buttons are.
        let (top, bottom) = match style {
            Some(HomeStyle::Rail) => (430. + grew, 764. + grew),
            Some(HomeStyle::Cinema) => (120., 470.),
            Some(HomeStyle::Compact | HomeStyle::Grid | HomeStyle::Minimal) => (100., 276.),
            // In the spotlight's card, over its buttons.
            Some(HomeStyle::Spotlight) => (160., 800.),
            None => (120., 598.),
        };
        let left = if style == Some(HomeStyle::Spotlight) {
            144.
        } else {
            f.margin / u
        };
        let block = div()
            .absolute()
            .left(px(left * u))
            .top(px(top * u))
            .w(px((1040. * u).min(f.width)))
            .h(px((bottom - top) * u))
            .flex()
            .flex_col()
            .justify_end()
            .gap(px(16. * u))
            .children(over)
            .child(
                div()
                    .text_size(px(title * u))
                    .line_height(relative(1.2))
                    .font_weight(FontWeight::EXTRA_BOLD)
                    .text_color(cpal::text())
                    .map(|d| {
                        if one_line {
                            d.truncate()
                        } else {
                            d.line_clamp(2)
                        }
                    })
                    .child(g.name.clone()),
            )
            .child(
                meta.text_size(px(22. * u))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(cpal::text_soft()),
            );
        if style == Some(HomeStyle::Spotlight) {
            out = out.child(self.spotlight_card(f));
        }
        Some(out.child(block))
    }

    /// The spotlight home's card: the game's picture in a large frame lit by the focus
    /// colour; its name and buttons lie on it.
    pub(super) fn spotlight_card(&self, f: Frame) -> Div {
        let u = f.u;
        let ring = self.console_focus_color();
        let radius = f.corners * u;
        let room = gpui::Hsla::from(gpui::rgb(0x05080d));
        div()
            .absolute()
            .left(px(96. * u))
            .top(px(128. * u))
            .w(px(1130. * u))
            .h(px(820. * u))
            .rounded(px(radius))
            .bg(room)
            .border(px(4. * u))
            .border_color(ring)
            .shadow(vec![BoxShadow {
                color: ring.opacity(0.25),
                offset: point(px(0.), px(0.)),
                blur_radius: px(48. * u),
                spread_radius: px(0.),
                inset: false,
            }])
            .overflow_hidden()
            .children(self.console.card.as_ref().map(|b| {
                div()
                    .absolute()
                    .inset_0()
                    .child(cover_art::backdrop(b.path.clone(), b.size, radius).size_full())
            }))
            .child(
                div()
                    .absolute()
                    .left_0()
                    .right_0()
                    .bottom_0()
                    .h(px(560. * u))
                    .bg(linear_gradient(
                        180.,
                        linear_color_stop(room.opacity(0.), 0.),
                        linear_color_stop(room.opacity(0.95), 1.),
                    )),
            )
    }

    /// One cover of the glass home's rail; `big` is how far it has grown (the game the
    /// home is about is larger), `glow` how much of the focus ring it has.
    pub(super) fn rail_tile(
        &mut self,
        item: &Item,
        (row, col): (usize, usize),
        (x, y): (f32, f32),
        (big, glow): (f32, f32),
        f: Frame,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let u = f.u;
        let (w, h) = f.shelf_tile();
        let (cw, ch) = (w + 32. * u * big, h + 48. * u * big);
        let pad = 8. * u * big;
        // The theme's corners (14 is the design's 21.3 on the rail's covers).
        let radius = (f.corners * 1.524 + 2.67 * big) * u;
        let focused = glow > 0.5;
        let picture = match &item.look {
            Look::Cover(art) => self.console_art(art, &item.label, (cw, ch, radius), cx),
            // The way to every game: a glass tile with its sign.
            Look::Pill { icon, .. } => div()
                .w(px(cw))
                .h(px(ch))
                .rounded(px(26.67 * u))
                .flex()
                .items_center()
                .justify_center()
                .map(|d| {
                    if focused {
                        d.bg(cpal::focus())
                    } else {
                        d.bg(cpal::glass_hi())
                            .border_1()
                            .border_color(cpal::glass_line())
                    }
                })
                .child(style::icon(
                    icon,
                    48. * u,
                    if focused {
                        cpal::on_focus()
                    } else {
                        cpal::text()
                    },
                ))
                .into_any_element(),
            _ => div().into_any_element(),
        };
        let ring = self.console_focus_color();
        let act = item.act.clone();
        div()
            .id(("console-rail", row * 1000 + col))
            .absolute()
            .left(px(x))
            .top(px(y))
            .w(px(cw + pad * 2.))
            .h(px(ch + pad * 2.))
            .cursor_pointer()
            .when(glow > 0.01, |d| {
                d.child(
                    div()
                        .absolute()
                        .inset_0()
                        .rounded(px(32. * u))
                        .border(px(3. * u))
                        .border_color(ring.opacity(glow))
                        .shadow(vec![BoxShadow {
                            color: ring.opacity(0.22 * glow),
                            offset: point(px(0.), px(0.)),
                            blur_radius: px(48. * u),
                            spread_radius: px(0.),
                            inset: false,
                        }]),
                )
            })
            .child(
                div()
                    .absolute()
                    .left(px(pad))
                    .top(px(pad))
                    .child(picture)
                    .children(item.mark.map(|icon| {
                        div()
                            .absolute()
                            .top(px(8. * u))
                            .left(px(8. * u))
                            .size(px(30. * u))
                            .rounded_full()
                            .bg(cpal::glass_dark())
                            .border_1()
                            .border_color(cpal::glass_line())
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(style::icon(icon, 16. * u, pal::success()))
                    })),
            )
            .on_click(cx.listener(move |this, _, w, cx| {
                this.console.pad = false;
                this.console.focus_mut().set(row, col);
                this.console_do(act.clone(), w, cx);
            }))
            .into_any_element()
    }

    /// A game's quick switches: a line, their name, and small buttons that show whether
    /// each is on.
    pub(super) fn quick_chips(
        &self,
        row: &Row,
        ix: usize,
        glows: &[f32],
        f: Frame,
        cx: &mut Context<Self>,
    ) -> Div {
        let u = f.u;
        let mut chips = div().flex().items_center().gap(px(10. * u));
        for (col, item) in row.items.iter().enumerate() {
            let (icon, on) = match &item.look {
                Look::Pill { icon, on, .. } => (*icon, *on),
                _ => ("circle", false),
            };
            let focused = glows[col] > 0.5;
            let color = if focused {
                cpal::on_focus()
            } else if on {
                cpal::text()
            } else {
                cpal::text_soft()
            };
            let act = item.act.clone();
            chips = chips.child(
                div()
                    .id(("console-quick", ix * 1000 + col))
                    .h(px(44. * u))
                    .pl(px(14. * u))
                    .pr(px(16. * u))
                    .flex()
                    .items_center()
                    .gap(px(8. * u))
                    .rounded_full()
                    .cursor_pointer()
                    .text_size(px(18. * u))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(color)
                    .map(|d| {
                        if focused {
                            d.bg(cpal::focus())
                        } else if on {
                            d.bg(pal::accent().opacity(0.3))
                                .border_1()
                                .border_color(pal::accent())
                        } else {
                            d.bg(cpal::glass()).hover(|h| h.bg(cpal::glass_hi()))
                        }
                    })
                    .child(style::icon(icon, 18. * u, color))
                    .child(item.label.clone())
                    .child(div().size(px(7. * u)).rounded_full().bg(if on {
                        gpui::rgb(0x34d399).into()
                    } else if focused {
                        cpal::on_focus().opacity(0.3)
                    } else {
                        cpal::text().opacity(0.3)
                    }))
                    .on_click(cx.listener(move |this, _, w, cx| {
                        this.console_click(false, (ix, col), act.clone(), w, cx)
                    })),
            );
        }
        div()
            .absolute()
            .left(px(f.margin))
            .top_0()
            .flex()
            .flex_col()
            .gap(px(16. * u))
            .child(div().w(px(760. * u)).h(px(1.)).bg(cpal::glass_line()))
            .child(
                spaced(
                    &row.title.clone().unwrap_or_default().to_uppercase(),
                    15. * u,
                    0.12,
                )
                .text_size(px(15. * u))
                .font_weight(FontWeight::BOLD)
                .text_color(cpal::muted()),
            )
            .child(chips)
    }
}

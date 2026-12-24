//! Library page: search, sorting and filters on top, cover tiles of the matching games below.

use gpui::prelude::FluentBuilder;
use gpui::{Context, Div, FontWeight, SharedString, div, prelude::*, px};

use super::style::{self, pal};
use super::{Library, cover_art, widgets};

impl Library {
    /// A cover image, or a placeholder tile with the game's initial.
    pub(super) fn cover_tile(&self, id: &str, name: &str, w: f32, h: f32) -> gpui::AnyElement {
        let radius = px((w * 0.06).clamp(4., 12.));
        match self.covers.get(id).cloned().flatten() {
            // Tiny covers (the sidebar) stay still.
            Some(path) => cover_art::cover(path, f32::from(radius), w >= 80. && self.moving())
                .w(px(w))
                .h(px(h))
                .flex_none()
                .into_any_element(),
            None => div()
                .w(px(w))
                .h(px(h))
                .flex_none()
                .rounded(radius)
                .bg(style::accent_gradient())
                .opacity(0.85)
                .flex()
                .items_center()
                .justify_center()
                .text_size(px(w * 0.38))
                .font_weight(FontWeight::BOLD)
                .text_color(pal::on_accent())
                .child(
                    name.chars()
                        .next()
                        .map(|c| c.to_uppercase().to_string())
                        .unwrap_or_default(),
                )
                .into_any_element(),
        }
    }

    /// A cover that fills its tile's width (2:3), animated covers playing.
    fn cover_fill(&self, id: &str, name: &str, h: f32) -> gpui::AnyElement {
        match self.covers.get(id).cloned().flatten() {
            Some(path) => {
                let radius = 12.;
                // While the start-up animation carries this cover, its place stays empty.
                let shown = !self.intro_carries(id);
                let slot = self.intro_slot(id);
                let animate = self.moving();
                gpui::canvas(
                    move |bounds, window, _| {
                        if let Some(slot) = slot {
                            slot(bounds, window.content_mask().bounds);
                        }
                    },
                    move |bounds, _, window, _| {
                        if shown {
                            let animate = animate && window.is_window_active();
                            cover_art::paint(&path, bounds, radius, animate, false, window);
                        }
                    },
                )
                .w(px(h / 1.5))
                .h(px(h))
                .into_any_element()
            }
            None => div()
                .w(px(h / 1.5))
                .h(px(h))
                .rounded(px(12.))
                .bg(style::accent_gradient())
                .opacity(0.85)
                .flex()
                .items_center()
                .justify_center()
                .text_size(px(56.))
                .font_weight(FontWeight::BOLD)
                .text_color(pal::on_accent())
                .child(
                    name.chars()
                        .next()
                        .map(|c| c.to_uppercase().to_string())
                        .unwrap_or_default(),
                )
                .into_any_element(),
        }
    }

    fn render_empty_library(&self, cx: &mut Context<Self>) -> Div {
        div()
            .flex()
            .flex_col()
            .items_center()
            .gap_3()
            .py(px(80.))
            .child(div().size(px(64.)).rounded(px(18.)).bg(pal::raised()).flex().items_center().justify_center().child(style::icon("gamepad-2", 30., pal::accent_light())))
            .child(div().text_lg().font_weight(FontWeight::SEMIBOLD).child(self.tr("Your library is empty", "Kütüphanen boş")))
            .child(div().text_sm().text_color(pal::muted()).child(self.tr(
                "Add a game by hand, or pick one Arkor found in Steam, Heroic, Lutris and other launchers.",
                "Bir oyunu elle ekle ya da Arkor'un Steam, Heroic, Lutris ve diğer başlatıcılarda bulduklarından birini seç.",
            )))
            .child(
                widgets::primary_button("empty-add", self.tr("Add game", "Oyun ekle"))
                    .on_click(cx.listener(|this, _, _, cx| this.go(super::shell::Nav::Add, cx))),
            )
    }

    pub(super) fn render_grid(&mut self, cx: &mut Context<Self>) -> Div {
        if let Some(panel) = self.render_lib_panel(cx) {
            return panel;
        }
        if self.games.is_empty() {
            return div()
                .flex()
                .flex_col()
                .gap_5()
                .child(Self::header(self.tr("My games", "Oyunlarım"), ""))
                .child(self.store_strip(cx))
                .child(self.render_empty_library(cx));
        }
        // The stores are asked for what is owned (once), for the "Not installed" games.
        self.shops_opened(cx);
        let top = self.library_top(cx);
        let stores = (!self.lib.picking).then(|| self.store_strip(cx));
        let bar = self.picked_bar(cx);
        let offer = self.render_copies_offer(cx);
        let undo = self.undo_bar(cx);
        let pin = self.pin_card(cx);
        let page = div()
            .flex()
            .flex_col()
            .gap(px(24.))
            .child(top)
            .children(stores)
            .children(undo)
            .children(pin)
            .children(offer)
            .children(bar);
        if self.global.library_list {
            let list = if self.visible.is_empty() {
                self.no_match()
            } else {
                self.render_library_list(cx)
            };
            return page.child(list);
        }
        // As many columns of about the chosen cover size as fit (covers get a little bigger
        // on large windows); the covers then grow to fill the row, so nothing is left empty.
        let scale = (self.viewport_w / 1440.).clamp(1., 1.45);
        let preferred = self.global.appearance.grid_size.cover_width() * scale;
        // Around the grid: the sidebar and the page's margins.
        let around = 244. + 80. + 4.;
        let available = (self.viewport_w - around).max(preferred);
        let gap = 18.;
        let cols = (((available + gap) / (preferred + gap)).floor() as u16).max(2);
        let tile_w = ((available - gap * f32::from(cols - 1)) / f32::from(cols)).floor();
        let cover_h = (tile_w * 1.5).floor();
        // Picking games: small cards with a box to tick, three to a row on a wide window.
        let picking = self.lib.picking;
        let pick_cols = ((available + 12.) / (300. + 12.)).floor().clamp(1., 4.);
        let pick_w = ((available - 12. * (pick_cols - 1.)) / pick_cols).floor();
        let mut sections = div().flex().flex_col().gap(px(29.));
        for (gix, (gtitle, gixs)) in self.library_groups().into_iter().enumerate() {
            let mut tiles = div()
                .flex()
                .flex_wrap()
                .gap_x(px(if picking { 12. } else { gap }))
                .gap_y(px(if picking { 12. } else { 29. }));
            for &ix in &gixs {
                tiles = tiles.child(if picking {
                    self.pick_card(ix, pick_w, cx)
                } else {
                    self.game_tile(ix, tile_w, cover_h, cx)
                });
            }
            let header = gtitle.map(|t| self.group_header(gix, &t, gixs.len(), cx));
            sections = sections.child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(14.))
                    .children(header)
                    .child(tiles),
            );
        }
        // The store games owned but not installed come after, grey, as in Heroic.
        let rest = self.owned_rest();
        if self.visible.is_empty() && rest.is_empty() {
            sections = sections.child(self.no_match());
        }
        if !rest.is_empty() {
            let mut tiles = div().flex().flex_wrap().gap_x(px(gap)).gap_y(px(29.));
            for &(shop, i) in &rest {
                tiles = tiles.child(self.owned_tile(shop, i, tile_w, cover_h, cx));
            }
            sections = sections.child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(14.))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(10.))
                            .child(
                                div()
                                    .text_size(px(18.))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(pal::text())
                                    .child(self.tr("Not installed", "Kurulu değil")),
                            )
                            .child(style::tag(rest.len().to_string(), pal::muted()))
                            .child(div().flex_1())
                            .child(
                                style::button("owned-accounts", SharedString::default(), false)
                                    .gap(px(8.))
                                    .child(style::icon("link", 15., pal::text()))
                                    .child(self.tr("Store accounts", "Mağaza hesapları"))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.go(super::shell::Nav::Shops, cx)
                                    })),
                            ),
                    )
                    .child(tiles),
            );
        }
        page.child(sections)
    }

    /// Store games owned but not installed (and not in the library), for the library's own
    /// filters: none when a filter other than a store's is on.
    pub(super) fn owned_rest(&self) -> Vec<(arkor_launch::shops::Shop, usize)> {
        use super::library_views::Smart;
        use arkor_launch::shops::Shop;
        let f = &self.filter;
        if self.lib.picking
            || f.category.is_some()
            || f.genre.is_some()
            || f.status.is_some()
            || f.only.is_some()
        {
            return Vec::new();
        }
        let only_shop = match f.smart {
            None => None,
            Some(Smart::Steam) => Some(Shop::Steam),
            Some(Smart::Epic) => Some(Shop::Epic),
            Some(Smart::Gog) => Some(Shop::Gog),
            Some(Smart::Amazon) => Some(Shop::Amazon),
            Some(_) => return Vec::new(),
        };
        let needle = self.search_text.trim().to_lowercase();
        self.owned_missing(only_shop, &needle)
    }

    /// Everything owned: the games in My games and the store games not installed.
    pub(super) fn owned_total(&self) -> usize {
        self.library.games.iter().filter(|g| !g.hidden).count() + self.owned_missing(None, "").len()
    }

    /// Store games owned but not installed nor in the library, matching `needle`.
    fn owned_missing(
        &self,
        only_shop: Option<arkor_launch::shops::Shop>,
        needle: &str,
    ) -> Vec<(arkor_launch::shops::Shop, usize)> {
        use arkor_launch::shops::Shop;
        let steam_ids: std::collections::HashSet<&str> = self
            .library
            .games
            .iter()
            .filter_map(|g| match &g.kind {
                arkor_core::library::GameKind::Steam { appid } => Some(appid.as_str()),
                _ => None,
            })
            .collect();
        let mut out: Vec<(Shop, usize)> = Vec::new();
        for shop in Shop::ALL {
            if only_shop.is_some_and(|s| s != shop) {
                continue;
            }
            for (i, g) in self.shops.owned(shop).iter().enumerate() {
                let have = self.shops.is_installed(shop, &g.id)
                    || self.shop_entry(shop, &g.id).is_some()
                    || (shop == Shop::Steam && steam_ids.contains(g.id.as_str()));
                if !have && (needle.is_empty() || arkor_core::fuzzy::matches(needle, &g.title)) {
                    out.push((shop, i));
                }
            }
        }
        out.sort_by_cached_key(|(s, i)| self.shops.owned(*s)[*i].title.to_lowercase());
        out
    }

    /// An owned store game that is not installed: its cover without colour, its name, the
    /// store, and a button to install it (the store game's window).
    fn owned_tile(
        &mut self,
        shop: arkor_launch::shops::Shop,
        i: usize,
        tile_w: f32,
        cover_h: f32,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        let Some(game) = self.shops.owned(shop).get(i).cloned() else {
            return div().into_any_element();
        };
        let job = self.shop_job(shop, &game.id);
        let art: gpui::AnyElement = match self.shop_cover(shop, &game.id, cx) {
            Some(path) => super::cover_art::cover_gray(path, 12.)
                .w(px(tile_w))
                .h(px(cover_h))
                .into_any_element(),
            None => div()
                .w(px(tile_w))
                .h(px(cover_h))
                .rounded(px(12.))
                .bg(pal::raised())
                .flex()
                .items_center()
                .justify_center()
                .p_3()
                .text_center()
                .text_color(pal::muted())
                .child(game.title.clone())
                .into_any_element(),
        };
        let meta: SharedString = match &job {
            Some((_, Some(f))) => format!("{}  ·  %{}", shop.name(), (f * 100.).round() as u32).into(),
            Some((_, None)) => format!("{}  ·  {}", shop.name(), self.tr("In queue", "Sırada")).into(),
            // They stand under "Not installed" already.
            None => shop.name().into(),
        };
        let id = game.id.clone();
        let hover_id = game.id.clone();
        let open_id = game.id.clone();
        div()
            .id((shop.key(), i))
            .w(px(tile_w))
            .flex_none()
            .flex()
            .flex_col()
            .gap(px(14.))
            .cursor_pointer()
            .group("owned")
            .child(
                div()
                    .relative()
                    .rounded(px(12.))
                    .opacity(0.8)
                    .group_hover("owned", |s| s.opacity(1.))
                    .child(art)
                    .child(
                        div()
                            .absolute()
                            .inset_0()
                            .rounded(px(12.))
                            .border_2()
                            .border_color(gpui::transparent_black())
                            .group_hover("owned", |s| s.border_color(pal::accent().opacity(0.7))),
                    )
                    .child(
                        Self::cover_button(("owned-get", i), "download", false)
                            .group_hover("owned", |s| s.opacity(1.))
                            .tooltip({
                                let t: SharedString = self.tr("Install", "Kur").into();
                                move |_, cx| super::widgets::tip(t.clone(), cx)
                            })
                            .on_click(cx.listener(move |this, _, _, cx| {
                                cx.stop_propagation();
                                this.shop_open_game(shop, &open_id, cx)
                            })),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap(px(3.))
                            .child(
                                div()
                                    .truncate()
                                    .text_size(px(15.))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(pal::muted())
                                    .child(game.title.clone()),
                            )
                            .child(
                                div()
                                    .truncate()
                                    .text_size(px(13.))
                                    .text_color(pal::faint())
                                    .child(meta),
                            ),
                    ),
            )
            .on_hover(cx.listener(move |this, over: &bool, _, cx| {
                if *over {
                    this.shop_prefetch_info(shop, &hover_id, cx);
                }
            }))
            .on_click(cx.listener(move |this, _, _, cx| this.shop_open_game(shop, &id, cx)))
            .into_any_element()
    }

    /// A game while picking: a small cover, its name and where it is from, and a box to tick.
    fn pick_card(&self, ix: usize, w: f32, cx: &mut Context<Self>) -> gpui::Stateful<Div> {
        let game = &self.games[ix];
        let picked = self.is_picked(ix);
        let source = self
            .library
            .get(&game.id.id)
            .map(|g| self.short_kind(g))
            .unwrap_or_default();
        div()
            .id(("pick", ix))
            .w(px(w))
            .flex_none()
            .flex()
            .items_center()
            .gap(px(14.))
            .p(px(12.))
            .rounded(px(12.))
            .border_1()
            .border_color(if picked { pal::accent() } else { pal::border() })
            .bg(if picked { pal::accent_soft() } else { pal::bg() })
            .cursor_pointer()
            .hover(|s| s.border_color(pal::accent().opacity(0.7)))
            .on_click(cx.listener(move |this, e, _, cx| this.library_click(ix, e, cx)))
            .child(
                div()
                    .w(px(42.))
                    .flex_none()
                    .rounded(px(6.))
                    .overflow_hidden()
                    .child(self.cover_fill(&game.id.id, &game.name, 56.)),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(3.))
                    .child(
                        div()
                            .truncate()
                            .text_size(px(15.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(pal::text())
                            .child(game.name.clone()),
                    )
                    .child(div().text_sm().text_color(pal::muted()).child(source)),
            )
            .child(
                div()
                    .size(px(20.))
                    .flex_none()
                    .rounded(px(5.))
                    .border_1()
                    .border_color(if picked { pal::accent() } else { pal::border_strong() })
                    .when(picked, |d| d.bg(pal::accent()))
                    .flex()
                    .items_center()
                    .justify_center()
                    .when(picked, |d| d.child(style::icon("check", 13., pal::on_accent()))),
            )
    }

    /// Where a game is from, in a word (under its cover).
    fn short_kind(&self, game: &arkor_core::library::LibraryGame) -> &'static str {
        use arkor_core::library::GameKind;
        match game.kind {
            GameKind::Windows => "Windows",
            GameKind::Linux => "Linux",
            GameKind::Steam { .. } => "Steam",
            GameKind::Epic { .. } => "Epic",
            GameKind::Amazon { .. } => "Amazon",
            GameKind::Emulated { .. } => self.tr("Emulator", "Emülatör"),
        }
    }

    fn no_match(&self) -> Div {
        div().py_8().text_color(pal::muted()).child(self.tr(
            "No game matches the search or filter.",
            "Aramaya ya da filtreye uyan oyun yok.",
        ))
    }

    /// The round button in a cover's corner: there while the pointer is over the game (and
    /// all along while it runs), so the name under the cover has the whole width.
    fn cover_button(
        id: impl Into<gpui::ElementId>,
        icon: &'static str,
        shown: bool,
    ) -> gpui::Stateful<Div> {
        div()
            .id(id)
            .absolute()
            .bottom(px(10.))
            .right(px(10.))
            .size(px(38.))
            .rounded_full()
            .bg(pal::accent())
            .shadow_lg()
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .opacity(if shown { 1. } else { 0. })
            .hover(|s| s.bg(pal::accent_hi()))
            .child(style::icon(icon, 15., pal::on_accent()))
    }

    /// A game in the grid: its cover, name, where it is from and how long it was played, and
    /// a button to play it.
    fn game_tile(&self, ix: usize, tile_w: f32, cover_h: f32, cx: &mut Context<Self>) -> gpui::Stateful<Div> {
        let game = &self.games[ix];
        let played = self.playtime(&game.id).0;
        let running = self.running.contains_key(&game.id.to_string());
        let source = self
            .library
            .get(&game.id.id)
            .map(|g| self.short_kind(g))
            .unwrap_or_default();
        let hidden = self.library.get(&game.id.id).is_some_and(|g| g.hidden);
        let picked = self.is_picked(ix);
        let hours = if played > 0 {
            self.duration(played)
        } else {
            self.tr("Not played", "Oynanmadı").to_string()
        };
        div()
            .id(("tile", ix))
            .w(px(tile_w))
            .flex_none()
            .flex()
            .flex_col()
            .gap(px(14.))
            .cursor_pointer()
            .group("tile")
            .when(hidden, |d| d.opacity(0.55))
            .on_click(cx.listener(move |this, e, _, cx| this.library_click(ix, e, cx)))
            .child(
                div()
                    .relative()
                    .rounded(px(12.))
                    .child(self.cover_fill(&game.id.id, &game.name, cover_h))
                    .child(
                        div()
                            .absolute()
                            .inset_0()
                            .rounded(px(12.))
                            .border_2()
                            .border_color(if picked {
                                pal::accent()
                            } else if running {
                                pal::success()
                            } else {
                                gpui::transparent_black()
                            })
                            .group_hover("tile", |s| {
                                if picked || running {
                                    s
                                } else {
                                    s.border_color(pal::accent().opacity(0.7))
                                }
                            }),
                    )
                    .when(picked, |d| {
                        d.child(
                            div()
                                .absolute()
                                .top(px(10.))
                                .left(px(10.))
                                .size(px(26.))
                                .rounded_full()
                                .bg(pal::accent())
                                .flex()
                                .items_center()
                                .justify_center()
                                .child(style::icon("check", 15., pal::on_accent())),
                        )
                    })
                    .when(running, |d| {
                        d.child(
                            div().absolute().top(px(10.)).right(px(10.)).child(
                                style::tag(self.tr("Running", "Çalışıyor"), pal::success())
                                    .bg(pal::bg().opacity(0.92)),
                            ),
                        )
                    })
                    .child(
                        Self::cover_button(
                            ("tile-play", ix),
                            if running { "square" } else { "play" },
                            running,
                        )
                        .group_hover("tile", |s| s.opacity(1.))
                        .tooltip({
                            let t: SharedString = if running {
                                self.tr("Stop", "Durdur")
                            } else {
                                self.tr("Play", "Oyna")
                            }
                            .into();
                            move |_, cx| super::widgets::tip(t.clone(), cx)
                        })
                        .on_click(cx.listener(move |this, _, _, cx| {
                            cx.stop_propagation();
                            this.select(super::Selection::Game(ix), cx);
                            this.toggle_play(cx);
                        })),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap(px(3.))
                            .child(
                                div()
                                    .truncate()
                                    .text_size(px(15.))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(pal::text())
                                    .child(game.name.clone()),
                            )
                            .child(
                                div()
                                    .min_w_0()
                                    .truncate()
                                    .text_size(px(13.))
                                    .text_color(pal::muted())
                                    .child(format!("{source}  ·  {hours}")),
                            ),
                    ),
            )
    }
}

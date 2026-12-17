//! Library page: search, sorting and filters on top, cover tiles of the matching games below.

use gpui::prelude::FluentBuilder;
use gpui::{Context, Div, FontWeight, div, prelude::*, px};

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
                .child(self.render_empty_library(cx));
        }
        let top = self.library_top(cx);
        let bar = self.picked_bar(cx);
        let offer = self.render_copies_offer(cx);
        let undo = self.undo_bar(cx);
        let pin = self.pin_card(cx);
        let page = div()
            .flex()
            .flex_col()
            .gap(px(24.))
            .child(top)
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
        if self.visible.is_empty() {
            sections = sections.child(self.no_match());
        }
        page.child(sections)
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
            GameKind::Epic { .. } => "Epic Games",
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
            arkor_core::stats::format_duration(played)
        } else {
            self.tr("Not played yet", "Henüz oynanmadı").to_string()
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
                    }),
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
                    )
                    .child(
                        div()
                            .id(("tile-play", ix))
                            .size(px(32.))
                            .flex_none()
                            .rounded_full()
                            .border(px(1.5))
                            .border_color(if running { pal::accent() } else { pal::text() })
                            .when(running, |d| d.bg(pal::accent_soft()))
                            .flex()
                            .items_center()
                            .justify_center()
                            .cursor_pointer()
                            .hover(|s| s.bg(pal::raised()))
                            .child(style::icon(
                                if running { "square" } else { "play" },
                                13.,
                                if running { pal::accent_light() } else { pal::text() },
                            ))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                cx.stop_propagation();
                                this.select(super::Selection::Game(ix), cx);
                                this.toggle_play(cx);
                            })),
                    ),
            )
    }
}

//! The library page: its title with the everyday actions, a row of what is shown (and how it
//! is sorted), and the games. Filtering, grouping and saved filters each have their own page,
//! opened from that row, so the library itself stays calm.

use arkor_core::library::PlayStatus;
use gpui::prelude::FluentBuilder;
use gpui::{AnyElement, Context, Div, FontWeight, SharedString, div, prelude::*, px};

use super::library_groups::Facet;
use super::library_views::Smart;
use super::style::{self, pal};
use super::{Library, Sort, widgets};

/// A page of the library opened from its row of actions.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum LibPanel {
    Filter,
    Group,
    Saved,
}

/// The library page's own state.
#[derive(Default)]
pub(super) struct LibUi {
    pub panel: Option<LibPanel>,
    /// Clicks pick games (as Ctrl+click does) instead of opening them.
    pub picking: bool,
    /// The sort menu is open.
    pub sort_open: bool,
}

impl Library {
    fn sort_name(&self, s: Sort) -> &'static str {
        match s {
            Sort::Name => self.tr("Name", "Ada göre"),
            Sort::Recent => self.tr("Last played", "Son oynanan"),
            Sort::Playtime => self.tr("Most played", "En çok oynanan"),
        }
    }

    /// The library's title: the shelf picked in the sidebar, or "My games".
    fn library_title(&self) -> &'static str {
        match self.filter.smart {
            Some(s @ (Smart::Favorites | Smart::Steam | Smart::Epic | Smart::Gog | Smart::Amazon)) => {
                self.smart_name(s)
            }
            _ => self.tr("My games", "Oyunlarım"),
        }
    }

    fn open_panel(&mut self, panel: Option<LibPanel>, cx: &mut Context<Self>) {
        self.lib.panel = panel;
        self.lib.sort_open = false;
        cx.notify();
    }

    /// A quiet button with an icon in front of its label.
    fn quiet(id: &'static str, icon: &'static str, label: impl Into<SharedString>) -> gpui::Stateful<Div> {
        style::button(id, SharedString::default(), false)
            .child(style::icon(icon, 16., pal::text()))
            .child(label.into())
    }

    /// Title, count and the page's actions.
    fn library_head(&mut self, cx: &mut Context<Self>) -> Div {
        let picking = self.lib.picking;
        if picking {
            return self.picking_head(cx);
        }
        div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(12.))
            .child(
                div()
                    .text_size(px(32.))
                    .line_height(px(44.))
                    .font_weight(FontWeight::BOLD)
                    .child(self.library_title()),
            )
            .child(
                div()
                    .px(px(8.))
                    .py(px(3.))
                    .rounded(px(6.))
                    .bg(pal::raised())
                    .text_xs()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(pal::muted())
                    .child(
                        // Everything owned when nothing is filtered, else what is shown.
                        if self.active_filters().is_empty() && self.search_text.trim().is_empty() {
                            self.owned_total()
                        } else {
                            self.visible.len() + self.owned_rest().len()
                        }
                        .to_string(),
                    ),
            )
            .child(div().flex_1())
            .child(
                Self::quiet("saved-filters", "folder-open", self.tr("Saved filters", "Kayıtlı filtreler"))
                    .on_click(cx.listener(|this, _, _, cx| this.open_panel(Some(LibPanel::Saved), cx))),
            )
            .child(
                style::button("pick-games", SharedString::default(), picking)
                    .child(style::icon(
                        "check",
                        16.,
                        if picking { pal::on_accent() } else { pal::text() },
                    ))
                    .child(if picking {
                        self.tr("Done", "Bitti")
                    } else {
                        self.tr("Pick games", "Oyun seç")
                    })
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.lib.picking = !this.lib.picking;
                        if !this.lib.picking {
                            this.picked.clear();
                        }
                        cx.notify();
                    })),
            )
            .child(
                div()
                    .id("library-keys")
                    .size(px(32.))
                    .rounded_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .hover(|s| s.bg(pal::raised()))
                    .child(style::icon("circle-question-mark", 20., pal::muted()))
                    .tooltip({
                        let text: SharedString = self
                            .tr("Keyboard shortcuts", "Klavye kısayolları")
                            .into();
                        move |_, cx| widgets::tip(text.clone(), cx)
                    })
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.open_settings(super::global_page::SettingsTab::Shortcuts, cx)
                    })),
            )
    }

    fn stop_picking(&mut self, cx: &mut Context<Self>) {
        self.lib.picking = false;
        self.picked.clear();
        cx.notify();
    }

    /// While picking games: how many are picked, and pick all / done.
    fn picking_head(&mut self, cx: &mut Context<Self>) -> Div {
        let n = self.picked.len();
        let all = self.visible.len();
        div()
            .flex()
            .flex_col()
            .gap(px(10.))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap(px(12.))
                    .child(
                        div()
                            .text_size(px(32.))
                            .line_height(px(44.))
                            .font_weight(FontWeight::BOLD)
                            .child(self.tr("Pick games", "Oyun seç")),
                    )
                    .child(
                        div()
                            .px(px(8.))
                            .py(px(3.))
                            .rounded(px(6.))
                            .bg(pal::raised())
                            .text_xs()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(pal::muted())
                            .child(format!("{n} / {all}")),
                    )
                    .child(div().flex_1())
                    .child(
                        Self::quiet(
                            "pick-all",
                            "check-check",
                            if n == all && all > 0 {
                                self.tr("Pick none", "Seçimi kaldır")
                            } else {
                                self.tr("Pick all", "Tümünü seç")
                            },
                        )
                        .on_click(cx.listener(|this, _, _, cx| this.library_pick_all(cx))),
                    )
                    .child(
                        Self::quiet("pick-done", "x", self.tr("Done", "Bitti"))
                            .on_click(cx.listener(|this, _, _, cx| this.stop_picking(cx))),
                    ),
            )
            .child(div().text_sm().text_color(pal::muted()).child(self.tr(
                "Click games to pick them. Ctrl picks one by one, Shift the games in between too. What to do with them appears above the games.",
                "Oyunlara tıklayarak seç. Ctrl ile tek tek, Shift ile aradaki oyunları da seçebilirsin. Seçtiklerine ne yapılacağı oyunların üstünde çıkar.",
            )))
    }

    /// What is chosen, each one a chip that takes it away.
    fn active_filters(&self) -> Vec<(SharedString, fn(&mut Library))> {
        let mut out: Vec<(SharedString, fn(&mut Library))> = Vec::new();
        if let Some(s) = self.filter.smart
            && !matches!(s, Smart::Favorites | Smart::Steam | Smart::Epic | Smart::Gog | Smart::Amazon)
        {
            out.push((self.smart_name(s).into(), |l| l.filter.smart = None));
        }
        if let Some(g) = &self.filter.genre {
            out.push((g.clone().into(), |l| l.filter.genre = None));
        }
        if let Some(s) = self.filter.status {
            out.push((self.status_name(s).into(), |l| l.filter.status = None));
        }
        if let Some(c) = &self.filter.category {
            out.push((c.clone().into(), |l| l.filter.category = None));
        }
        if let Some((f, v)) = &self.filter.only {
            out.push((
                format!("{}: {v}", self.facet_name(*f)).into(),
                |l| l.filter.only = None,
            ));
        }
        if self.filter.show_hidden {
            out.push((
                self.tr("Hidden games shown", "Gizli oyunlar dahil").into(),
                |l| l.filter.show_hidden = false,
            ));
        }
        out
    }

    /// "All", the filters in use, Filter and Group; the order and covers or list on the right.
    fn library_row(&mut self, cx: &mut Context<Self>) -> Div {
        let filters = self.active_filters();
        let shelf_only = filters.is_empty();
        let mut row = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(9.))
            .child(
                widgets::chip("lib-all", self.tr("All", "Tümü"), shelf_only)
                    .h(px(36.))
                    .px(px(15.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.clear_filters();
                        cx.notify();
                    })),
            );
        for (ix, (label, clear)) in filters.into_iter().enumerate() {
            row = row.child(
                widgets::chip(("lib-filter", ix), label, true)
                    .h(px(36.))
                    .px(px(15.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(style::icon("x", 14., pal::bg().opacity(1.)))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        clear(this);
                        this.apply_filter();
                        cx.notify();
                    })),
            );
        }
        let group = self
            .library_group()
            .map(|f| format!("{}: {}", self.tr("Group", "Grupla"), self.facet_name(f)))
            .unwrap_or_else(|| self.tr("Group", "Grupla").to_string());
        row = row
            .child(
                Self::quiet("lib-filter-open", "sliders-horizontal", self.tr("Filter", "Filtrele"))
                    .on_click(cx.listener(|this, _, _, cx| this.open_panel(Some(LibPanel::Filter), cx))),
            )
            .child(
                Self::quiet("lib-group-open", "layout-grid", group)
                    .on_click(cx.listener(|this, _, _, cx| this.open_panel(Some(LibPanel::Group), cx))),
            )
            .child({
                let on = self.filter.smart == Some(Smart::Favorites);
                style::button("lib-favorites", SharedString::default(), on)
                    .child(style::icon(
                        "heart",
                        16.,
                        if on { pal::on_accent() } else { pal::text() },
                    ))
                    .child(self.tr("Favourites", "Favoriler"))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.filter.smart = (!on).then_some(Smart::Favorites);
                        this.apply_filter();
                        cx.notify();
                    }))
            })
            .child(div().flex_1())
            .child(self.sort_menu(cx))
            .child(self.view_switch(cx));
        row
    }

    /// The order of the games, as a small menu.
    fn sort_menu(&mut self, cx: &mut Context<Self>) -> Div {
        let open = self.lib.sort_open;
        let mut menu = div().relative().child(
            div()
                .id("sort-open")
                .flex()
                .items_center()
                .gap(px(8.))
                .h(px(36.))
                .px(px(6.))
                .rounded(px(8.))
                .cursor_pointer()
                .text_sm()
                .font_weight(FontWeight::MEDIUM)
                .hover(|s| s.bg(pal::raised()))
                .child(style::icon("arrow-down-wide-narrow", 17., pal::muted()))
                .child(self.sort_name(self.filter.sort))
                .child(style::icon("chevron-down", 15., pal::muted()))
                .on_click(cx.listener(|this, _, _, cx| {
                    this.lib.sort_open = !this.lib.sort_open;
                    cx.notify();
                })),
        );
        if open {
            let mut list = style::card()
                .absolute()
                .top(px(40.))
                .right_0()
                .w(px(200.))
                .p(px(6.))
                .flex()
                .flex_col()
                .gap(px(2.))
                .shadow_lg();
            for (ix, s) in [Sort::Recent, Sort::Playtime, Sort::Name].into_iter().enumerate() {
                let on = self.filter.sort == s;
                list = list.child(
                    div()
                        .id(("sort", ix))
                        .flex()
                        .items_center()
                        .justify_between()
                        .h(px(36.))
                        .px(px(10.))
                        .rounded(px(8.))
                        .cursor_pointer()
                        .text_sm()
                        .font_weight(if on { FontWeight::SEMIBOLD } else { FontWeight::MEDIUM })
                        .when(on, |d| d.text_color(pal::accent_light()))
                        .hover(|d| d.bg(pal::raised()))
                        .child(self.sort_name(s))
                        .when(on, |d| d.child(style::icon("check", 15., pal::accent_light())))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.filter.sort = s;
                            this.lib.sort_open = false;
                            this.apply_filter();
                            cx.notify();
                        })),
                );
            }
            menu = menu.child(gpui::deferred(list).with_priority(1));
        }
        menu
    }

    /// Covers or a list.
    fn view_switch(&mut self, cx: &mut Context<Self>) -> Div {
        let list = self.global.library_list;
        let view = |id: &'static str, icon: &'static str, on: bool| {
            div()
                .id(id)
                .size(px(30.))
                .rounded(px(7.))
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .when(on, |d| d.bg(pal::card()).shadow_sm())
                .child(style::icon(icon, 17., if on { pal::text() } else { pal::muted() }))
        };
        div()
            .flex()
            .gap(px(2.))
            .p(px(3.))
            .rounded(px(9.))
            .bg(pal::raised())
            .child(
                view("view-grid", "layout-grid", !list)
                    .on_click(cx.listener(|this, _, _, cx| this.set_library_list(false, cx))),
            )
            .child(
                view("view-list", "list", list)
                    .on_click(cx.listener(|this, _, _, cx| this.set_library_list(true, cx))),
            )
    }

    /// Every filter off (the sidebar's store or favourites stay: that is the page you are on).
    pub(super) fn clear_filters(&mut self) {
        if !self
            .filter
            .smart
            .is_some_and(|s| matches!(s, Smart::Favorites | Smart::Steam | Smart::Epic | Smart::Gog | Smart::Amazon))
        {
            self.filter.smart = None;
        }
        self.filter.genre = None;
        self.filter.status = None;
        self.filter.category = None;
        self.filter.only = None;
        self.apply_filter();
    }

    /// The top of the library: title, the row, and the bars that come and go.
    pub(super) fn library_top(&mut self, cx: &mut Context<Self>) -> Div {
        let head = self.library_head(cx);
        let row = self.library_row(cx);
        div()
            .flex()
            .flex_col()
            .gap(px(24.))
            .child(head)
            .child(row)
    }

    /// One row of a filter page: a name on the left, its choices on the right.
    fn panel_row(label: &'static str, choices: Div) -> Div {
        div()
            .flex()
            .items_start()
            .gap(px(16.))
            .py(px(6.))
            .child(
                div()
                    .w(px(150.))
                    .flex_none()
                    .pt(px(6.))
                    .text_sm()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(label),
            )
            .child(div().flex_1().flex().flex_wrap().gap(px(8.)).child(choices))
    }

    fn panel_line() -> Div {
        div().h(px(1.)).my(px(8.)).bg(pal::border())
    }

    fn smart_chips(&self, id: &'static str, shelves: &[Smart], cx: &mut Context<Self>) -> Div {
        let mut out = div().flex().flex_wrap().gap(px(8.));
        for (ix, s) in shelves.iter().copied().enumerate() {
            let on = self.filter.smart == Some(s);
            out = out.child(widgets::chip((id, ix), self.smart_name(s), on).on_click(cx.listener(
                move |this, _, _, cx| {
                    this.filter.smart = (!on).then_some(s);
                    this.apply_filter();
                    cx.notify();
                },
            )));
        }
        out
    }

    /// The Filter page: every way to narrow the library down, by subject.
    fn render_filter_panel(&mut self, cx: &mut Context<Self>) -> Div {
        let has = |this: &Self, s: Smart| this.library.games.iter().any(|g| this.smart_matches(s, g));
        let time: Vec<Smart> = [Smart::Recent, Smart::NeverPlayed, Smart::LongPlayed]
            .into_iter()
            .filter(|s| has(self, *s))
            .collect();
        let stores: Vec<Smart> = [Smart::Steam, Smart::Epic, Smart::Gog, Smart::Amazon]
            .into_iter()
            .filter(|s| has(self, *s))
            .collect();
        let others: Vec<Smart> = [Smart::Programs, Smart::Emulated]
            .into_iter()
            .filter(|s| has(self, *s))
            .collect();
        let mut card = style::card().p(px(22.)).flex().flex_col();
        if !time.is_empty() {
            card = card.child(Self::panel_row(
                self.tr("Play time", "Oynama süresi"),
                self.smart_chips("f-time", &time, cx),
            ));
            card = card.child(Self::panel_line());
        }
        if !stores.is_empty() {
            card = card.child(Self::panel_row(
                self.tr("Where it's from", "Nereden aldım?"),
                self.smart_chips("f-store", &stores, cx),
            ));
        }
        if !others.is_empty() {
            card = card.child(Self::panel_row(
                self.tr("Other sources", "Diğer kaynaklar"),
                self.smart_chips("f-other", &others, cx),
            ));
        }
        if !stores.is_empty() || !others.is_empty() {
            card = card.child(Self::panel_line());
        }
        // Where the user is with games.
        let mut status = div().flex().flex_wrap().gap(px(8.));
        for (ix, s) in PlayStatus::ALL.into_iter().enumerate() {
            let on = self.filter.status == Some(s);
            status = status.child(
                widgets::chip(("f-status", ix), self.status_name(s), on).on_click(cx.listener(
                    move |this, _, _, cx| {
                        this.filter.status = (!on).then_some(s);
                        this.apply_filter();
                        cx.notify();
                    },
                )),
            );
        }
        card = card.child(Self::panel_row(self.tr("My progress", "İlerlemem"), status));
        let genres = self.library_genres();
        if !genres.is_empty() || self.filter.genre.is_some() {
            let current = self.filter.genre.clone();
            let mut names = genres;
            if let Some(c) = &current
                && !names.contains(c)
            {
                names.insert(0, c.clone());
            }
            let mut row = div().flex().flex_wrap().gap(px(8.));
            for (ix, g) in names.into_iter().take(24).enumerate() {
                let on = current.as_ref() == Some(&g);
                row = row.child(widgets::chip(("f-genre", ix), g.clone(), on).on_click(
                    cx.listener(move |this, _, _, cx| {
                        this.filter.genre = (!on).then(|| g.clone());
                        this.apply_filter();
                        cx.notify();
                    }),
                ));
            }
            card = card.child(Self::panel_row(self.tr("Genre", "Tür"), row));
        }
        let categories = self.categories();
        if !categories.is_empty() {
            let mut row = div().flex().flex_wrap().gap(px(8.));
            for (ix, c) in categories.into_iter().enumerate() {
                let on = self.filter.category.as_ref() == Some(&c);
                row = row.child(widgets::chip(("f-cat", ix), c.clone(), on).on_click(
                    cx.listener(move |this, _, _, cx| {
                        this.filter.category = (!on).then(|| c.clone());
                        this.apply_filter();
                        cx.notify();
                    }),
                ));
            }
            card = card.child(Self::panel_row(self.tr("My categories", "Kategorim"), row));
        }
        let favorites = self.filter.smart == Some(Smart::Favorites);
        card = card.child(Self::panel_line()).child(
            div()
                .flex()
                .flex_wrap()
                .gap(px(8.))
                .pt(px(4.))
                .child(
                    Self::quiet("f-group", "layout-grid", self.tr("Group", "Grupla"))
                        .on_click(cx.listener(|this, _, _, cx| this.open_panel(Some(LibPanel::Group), cx))),
                )
                .child(
                    style::button("f-fav", SharedString::default(), favorites)
                        .child(style::icon(
                            "heart",
                            16.,
                            if favorites { pal::on_accent() } else { pal::text() },
                        ))
                        .child(self.tr("Favourites", "Favoriler"))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.filter.smart = (!favorites).then_some(Smart::Favorites);
                            this.apply_filter();
                            cx.notify();
                        })),
                )
                .child(div().flex_1())
                .child(
                    Self::quiet("f-clear", "x", self.tr("Clear filters", "Filtreleri temizle"))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.clear_filters();
                            cx.notify();
                        })),
                ),
        );
        let hidden = self.filter.show_hidden;
        let any_hidden = hidden || self.library.games.iter().any(|g| g.hidden);
        div()
            .flex()
            .flex_col()
            .gap(px(24.))
            .child(self.panel_head(
                self.tr("Filter", "Filtrele"),
                div()
                    .flex()
                    .gap(px(10.))
                    .child(
                        Self::quiet("f-saved", "folder-open", self.tr("Saved filters", "Kayıtlı filtreler"))
                            .on_click(cx.listener(|this, _, _, cx| this.open_panel(Some(LibPanel::Saved), cx))),
                    )
                    .when(any_hidden, |d| {
                        d.child(
                            style::button("f-hidden", SharedString::default(), hidden)
                                .child(style::icon(
                                    "check",
                                    16.,
                                    if hidden { pal::on_accent() } else { pal::text() },
                                ))
                                .child(self.tr("Show hidden games", "Gizli oyunları göster"))
                                .on_click(cx.listener(|this, _, _, cx| this.toggle_hidden(cx))),
                        )
                    }),
                cx,
            ))
            .child(card)
            .child(
                div()
                    .text_sm()
                    .text_color(pal::muted())
                    .child(self.tr(
                        "The games that match show up as you choose. Save the choices you use often.",
                        "Bir filtre seçtiğinde eşleşen oyunlar görünür. Sık kullandığın seçimleri kaydedebilirsin.",
                    )),
            )
            .child(div().flex().pt(px(8.)).child(self.panel_results(cx)))
    }

    /// Under a filter page: how many games match, and the way back to them.
    fn panel_results(&mut self, cx: &mut Context<Self>) -> gpui::Stateful<Div> {
        style::button(
            "panel-show",
            format!(
                "{} {} {}",
                self.tr("Show", "Göster:"),
                self.visible.len(),
                self.tr("games", "oyun")
            ),
            true,
        )
        .h(px(42.))
        .px(px(18.))
        .on_click(cx.listener(|this, _, _, cx| this.open_panel(None, cx)))
    }

    /// Back link, title and the page's buttons on the right.
    fn panel_head(&self, title: &'static str, right: Div, cx: &mut Context<Self>) -> Div {
        div()
            .flex()
            .flex_col()
            .gap(px(14.))
            .child(
                div().flex().child(
                    style::back_link("panel-back", self.tr("My games", "Oyunlarım"))
                        .on_click(cx.listener(|this, _, _, cx| this.open_panel(None, cx))),
                ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(12.))
                    .child(
                        div()
                            .text_size(px(32.))
                            .line_height(px(44.))
                            .font_weight(FontWeight::BOLD)
                            .child(title),
                    )
                    .child(right),
            )
    }

    /// The Group page: what the library can be gathered under.
    fn render_group_panel(&mut self, cx: &mut Context<Self>) -> Div {
        let current = self.library_group();
        let chips = |this: &Self, facets: &[Facet], id: &'static str, cx: &mut Context<Self>| {
            let mut row = div().flex().flex_wrap().gap(px(8.));
            for (ix, f) in facets.iter().copied().enumerate() {
                let on = current == Some(f);
                row = row.child(widgets::chip((id, ix), this.facet_name(f), on).on_click(
                    cx.listener(move |this, _, _, cx| {
                        this.global.library_group = (!on).then(|| f.key().to_string());
                        let r = this.global.save();
                        this.report(r);
                        cx.notify();
                    }),
                ));
            }
            row
        };
        let info = chips(
            self,
            &[Facet::Store, Facet::Genre, Facet::Series, Facet::Year, Facet::Tag],
            "g-info",
            cx,
        );
        let mine = chips(self, &[Facet::Status, Facet::Category], "g-mine", cx);
        div()
            .flex()
            .flex_col()
            .gap(px(24.))
            .child(self.panel_head(self.tr("Group games", "Oyunları grupla"), div(), cx))
            .child(
                style::card()
                    .p(px(22.))
                    .flex()
                    .flex_col()
                    .gap(px(6.))
                    .child(
                        div()
                            .pb(px(6.))
                            .text_sm()
                            .text_color(pal::muted())
                            .child(self.tr(
                                "Gather similar games under one heading. Nothing moves on your computer.",
                                "Benzer oyunları aynı başlık altında topla. Oyunların yeri bilgisayarında değişmez.",
                            )),
                    )
                    .child(Self::panel_row(self.tr("Game details", "Oyun bilgisi"), info))
                    .child(Self::panel_row(self.tr("My lists", "Benim listelerim"), mine))
                    .child(Self::panel_line())
                    .child(
                        div().flex().pt(px(4.)).child(
                            Self::quiet("g-none", "x", self.tr("No grouping", "Gruplamayı kaldır"))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.global.library_group = None;
                                    this.filter.only = None;
                                    let r = this.global.save();
                                    this.report(r);
                                    this.apply_filter();
                                    cx.notify();
                                })),
                        ),
                    ),
            )
            .child(div().flex().child(self.panel_results(cx)))
    }

    /// The Saved filters page.
    fn render_saved_panel(&mut self, cx: &mut Context<Self>) -> Div {
        let views = self.global.views.clone();
        let mut card = style::card().p(px(22.)).flex().flex_col().gap(px(4.));
        if views.is_empty() {
            card = card.child(div().text_sm().text_color(pal::muted()).child(self.tr(
                "Nothing saved yet. Choose filters, then save them here with a name.",
                "Henüz kayıtlı filtre yok. Filtre seç, sonra burada bir adla kaydet.",
            )));
        }
        for (ix, v) in views.into_iter().enumerate() {
            let on = self.current_view(&v.name) == v;
            let open = v.clone();
            let name = v.name.clone();
            card = card.child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(12.))
                    .py(px(8.))
                    .when(ix > 0, |d| d.border_t_1().border_color(pal::border()))
                    .child(style::icon("folder-open", 18., pal::accent_light()))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_sm()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(v.name.clone()),
                    )
                    .when(on, |d| d.child(style::tag(self.tr("In use", "Kullanılıyor"), pal::accent_light())))
                    .child(
                        style::button(("saved-open", ix), self.tr("Open", "Aç"), false).on_click(
                            cx.listener(move |this, _, _, cx| {
                                this.open_view(&open, cx);
                                this.open_panel(None, cx);
                            }),
                        ),
                    )
                    .child(
                        style::icon_button(("saved-del", ix), "trash-2", false).on_click(
                            cx.listener(move |this, _, _, cx| {
                                this.global.views.retain(|x| x.name != name);
                                let r = this.global.save();
                                this.report(r);
                                cx.notify();
                            }),
                        ),
                    ),
            );
        }
        let save: AnyElement = if !self.any_filter() {
            div()
                .text_sm()
                .text_color(pal::muted())
                .child(self.tr(
                    "No filter is in use to save.",
                    "Kaydedilecek bir filtre seçili değil.",
                ))
                .into_any_element()
        } else if self.views_naming {
            let input = self.submit_field(
                "view-name",
                self.tr("Name of the filter, then Enter", "Filtrenin adı, sonra Enter"),
                cx,
                |this, text, cx| {
                    let name = text.trim().to_string();
                    if !name.is_empty() {
                        let v = this.current_view(&name);
                        this.global.views.retain(|x| x.name != name);
                        this.global.views.push(v);
                        let r = this.global.save();
                        this.report(r);
                    }
                    this.views_naming = false;
                    this.fields.remove("view-name");
                    cx.notify();
                },
            );
            div().w(px(320.)).child(input).into_any_element()
        } else {
            Self::quiet("saved-new", "plus", self.tr("Save the filter in use", "Seçili filtreyi kaydet"))
                .on_click(cx.listener(|this, _, _, cx| {
                    this.views_naming = true;
                    cx.notify();
                }))
                .into_any_element()
        };
        div()
            .flex()
            .flex_col()
            .gap(px(24.))
            .child(self.panel_head(self.tr("Saved filters", "Kayıtlı filtreler"), div(), cx))
            .child(card)
            .child(div().flex().child(save))
    }

    /// The library's own page in place of the games, when one is open.
    pub(super) fn render_lib_panel(&mut self, cx: &mut Context<Self>) -> Option<Div> {
        Some(match self.lib.panel? {
            LibPanel::Filter => self.render_filter_panel(cx),
            LibPanel::Group => self.render_group_panel(cx),
            LibPanel::Saved => self.render_saved_panel(cx),
        })
    }
}

//! The window frame: background, the sidebar (navigation, recently played, running games),
//! the top bar (where you are, status) and the content panel the pages draw into.

use gpui::prelude::FluentBuilder;
use gpui::*;

use super::console::ToggleConsole;
use super::style::{self, pal};
use super::{Library, Selection};

actions!(
    shell,
    [
        FocusSearch,
        GoLibrary,
        GoSettings,
        GoBack,
        NextTab,
        PrevTab,
        PlayGame,
        PickAll,
        UndoLibrary,
        ZoomIn,
        ZoomOut,
        ZoomReset
    ]
);

/// Window-wide shortcuts. Text fields keep their own keys (their context is more specific).
pub(super) fn bind_keys(cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new("ctrl-f", FocusSearch, Some("Arkor")),
        KeyBinding::new("ctrl-l", GoLibrary, Some("Arkor")),
        KeyBinding::new("ctrl-,", GoSettings, Some("Arkor")),
        KeyBinding::new("escape", GoBack, Some("Arkor")),
        KeyBinding::new("ctrl-tab", NextTab, Some("Arkor")),
        KeyBinding::new("ctrl-shift-tab", PrevTab, Some("Arkor")),
        KeyBinding::new("ctrl-enter", PlayGame, Some("Arkor")),
        KeyBinding::new("ctrl-a", PickAll, Some("Arkor")),
        KeyBinding::new("ctrl-z", UndoLibrary, Some("Arkor")),
        KeyBinding::new("ctrl-=", ZoomIn, Some("Arkor")),
        KeyBinding::new("ctrl-+", ZoomIn, Some("Arkor")),
        KeyBinding::new("ctrl-shift-=", ZoomIn, Some("Arkor")),
        KeyBinding::new("ctrl--", ZoomOut, Some("Arkor")),
        KeyBinding::new("ctrl-0", ZoomReset, Some("Arkor")),
    ]);
}

/// Shortcut list for the Settings page: (keys, English, Turkish).
pub(super) const SHORTCUTS: [(&str, &str, &str); 12] = [
    (
        "Ctrl+F",
        "Search the library, or the open game's settings",
        "Kütüphanede ya da açık oyunun ayarlarında ara",
    ),
    ("Ctrl+L", "Library", "Kütüphane"),
    (
        "Ctrl+  +  −  0",
        "Bigger, smaller, usual size",
        "Büyüt, küçült, olağan boyut",
    ),
    (
        "Ctrl+K",
        "Command palette: a page, a game, play…",
        "Komut paleti: bir sayfa, bir oyun, oyna…",
    ),
    (
        "Ctrl+A · Ctrl/Shift+click",
        "Pick games in the library, for actions on all of them",
        "Kütüphanede oyun seç, hepsine birden işlem yap",
    ),
    ("Ctrl+,", "Settings", "Ayarlar"),
    (
        "Esc",
        "Back from a game's page or Add game to the library",
        "Oyun sayfasından ya da Oyun ekle'den kütüphaneye dön",
    ),
    (
        "Ctrl+Tab",
        "Next tab of the game page",
        "Oyun sayfasında sonraki sekme",
    ),
    (
        "Ctrl+Shift+Tab",
        "Previous tab of the game page",
        "Oyun sayfasında önceki sekme",
    ),
    (
        "Ctrl+Enter",
        "Play or stop the open game",
        "Açık oyunu başlat ya da durdur",
    ),
    (
        "Ctrl+H",
        "Show or hide hidden games",
        "Gizli oyunları göster ya da gizle",
    ),
    ("F11", "Console mode (gamepad)", "Konsol modu (oyun kolu)"),
];

/// Sidebar entries and the places pages lead to. Overlay and Settings share the global
/// settings page (different tabs).
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Nav {
    Library,
    Add,
    Shops,
    Protons,
    Emulators,
    Stats,
    Overlay,
    Bench,
    Downloads,
    System,
    Settings,
    /// The Backups page (backups and sync).
    Backups,
}

impl Library {
    fn in_library(&self) -> bool {
        matches!(
            self.selection,
            None | Some(Selection::Grid | Selection::Game(_) | Selection::Add | Selection::Shops)
        )
    }

    fn nav_active(&self, nav: Nav) -> bool {
        match nav {
            Nav::Library => self.in_library(),
            Nav::Downloads => self.selection == Some(Selection::Downloads),
            Nav::Stats => self.selection == Some(Selection::Stats),
            Nav::Emulators => self.selection == Some(Selection::Emulators),
            Nav::Bench => self.selection == Some(Selection::Bench),
            Nav::Backups => self.selection == Some(Selection::Backups),
            Nav::Protons => self.selection == Some(Selection::Protons),
            Nav::Overlay => self.selection == Some(Selection::Global) && self.global_hud_tab,
            Nav::Settings => {
                self.selection == Some(Selection::SettingsHome)
                    || (self.selection == Some(Selection::Global) && !self.global_hud_tab)
            }
            _ => false,
        }
    }

    pub(super) fn go(&mut self, nav: Nav, cx: &mut Context<Self>) {
        let selection = match nav {
            Nav::Library => Selection::Grid,
            Nav::Add => {
                self.add.open = false;
                Selection::Add
            }
            Nav::Shops => Selection::Shops,
            Nav::Protons => Selection::Protons,
            Nav::Emulators => Selection::Emulators,
            Nav::Stats => {
                self.stats_ui.journal = false;
                Selection::Stats
            }
            Nav::Bench => Selection::Bench,
            Nav::Downloads => Selection::Downloads,
            Nav::System => Selection::System,
            Nav::Backups => Selection::Backups,
            Nav::Settings => Selection::SettingsHome,
            Nav::Overlay => Selection::Global,
        };
        if nav == Nav::Library {
            self.apply_filter();
        }
        self.global_hud_tab = nav == Nav::Overlay;
        self.select(selection, cx);
        if nav == Nav::Shops {
            self.shops_opened(cx);
        }
    }

    /// One settings page (General, Appearance…), from the Settings overview or elsewhere.
    pub(super) fn open_settings(
        &mut self,
        tab: super::global_page::SettingsTab,
        cx: &mut Context<Self>,
    ) {
        self.settings_tab = tab;
        self.global_hud_tab = false;
        self.select(Selection::Global, cx);
    }

    pub(super) fn nav_title(&self, nav: Nav) -> &'static str {
        match nav {
            Nav::Library => self.tr("My games", "Oyunlarım"),
            Nav::Add => self.tr("Add game", "Oyun ekle"),
            Nav::Shops => self.tr("Store accounts", "Mağaza hesapları"),
            Nav::Protons => self.tr("Compatibility versions", "Uyumluluk sürümleri"),
            Nav::Emulators => self.tr("Retro console games", "Eski konsol oyunları"),
            Nav::Stats => self.tr("Play history", "Oyun geçmişi"),
            Nav::Overlay => self.tr("In-game overlays", "Oyun içi göstergeler"),
            Nav::Bench => self.tr("Performance measurements", "Performans ölçümü"),
            Nav::Downloads => self.tr("Downloads", "İndirmeler"),
            Nav::System => self.tr("My computer", "Bilgisayarım"),
            Nav::Settings => self.tr("Settings", "Ayarlar"),
            Nav::Backups => self.tr("Backups", "Yedekler"),
        }
    }

    /// One sidebar row: an icon, its name and an optional count on the right.
    fn side_row(
        id: impl Into<ElementId>,
        active: bool,
        lead: AnyElement,
        title: SharedString,
        count: Option<String>,
    ) -> Stateful<Div> {
        div()
            .id(id)
            .flex()
            .flex_none()
            .gap(px(12.))
            .h(px(44.))
            .px(px(13.))
            .rounded(px(10.))
            .items_center()
            .text_size(px(15.))
            .font_weight(FontWeight::SEMIBOLD)
            .cursor_pointer()
            .when(active, |s| {
                s.bg(pal::accent_soft()).text_color(pal::accent_light())
            })
            .when(!active, |s| {
                s.text_color(pal::text())
                    .hover(|h| h.bg(pal::raised()))
            })
            .child(lead)
            .child(div().flex_1().min_w_0().truncate().child(title))
            .children(count.map(|b| {
                div()
                    .text_size(px(13.))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(if active {
                        pal::accent_light()
                    } else {
                        pal::muted()
                    })
                    .child(b)
            }))
    }

    fn nav_item(
        &self,
        nav: Nav,
        icon: &'static str,
        count: Option<usize>,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let active = self.nav_active(nav);
        let lead = style::icon(
            icon,
            19.,
            if active {
                pal::accent_light()
            } else {
                pal::muted()
            },
        )
        .into_any_element();
        Self::side_row(
            ("nav", nav as usize),
            active,
            lead,
            self.nav_title(nav).into(),
            count.filter(|c| *c > 0).map(|c| c.to_string()),
        )
        .on_click(cx.listener(move |this, _, _, cx| this.go(nav, cx)))
    }

    /// The last played games, for one-click access (the sidebar and the command palette).
    pub(super) fn recent_games(&self) -> Vec<usize> {
        let mut played: Vec<(u64, usize)> = self
            .games
            .iter()
            .enumerate()
            .filter_map(|(ix, g)| self.playtime(&g.id).1.map(|last| (last, ix)))
            .collect();
        played.sort_by_key(|(last, _)| std::cmp::Reverse(*last));
        played.into_iter().take(4).map(|(_, ix)| ix).collect()
    }

    /// The name shown at the foot of the sidebar: Steam's for this computer, or the user's.
    pub(super) fn user_name(&self) -> String {
        std::env::var("USER")
            .ok()
            .filter(|u| !u.is_empty())
            .unwrap_or_else(|| "Arkor".into())
    }

    fn render_sidebar(&mut self, cx: &mut Context<Self>) -> Div {
        let separator = || div().h(px(1.)).flex_none().my(px(10.)).bg(pal::border());
        // Every game owned: the library's and the stores' not installed yet.
        let all = self.owned_total();
        let downloading = arkor_launch::progress::list()
            .iter()
            .filter(|e| e.phase != arkor_launch::progress::Phase::Preparing)
            .count();
        // The logo at the top and Settings with the user at the foot stay put; only the
        // part between them scrolls when the window is short.
        let head = div()
            .flex_none()
            .pt(px(24.))
            .px(px(16.))
            .flex()
            .flex_col()
            .child(
                div()
                    .flex()
                    .flex_none()
                    .gap(px(11.))
                    .px(px(12.))
                    .h(px(48.))
                    .items_center()
                    .child(self.sidebar_logo())
                    .child(
                        div()
                            .text_size(px(24.))
                            .font_weight(FontWeight::BOLD)
                            .text_color(pal::text())
                            .child("Arkor"),
                    ),
            )
            .child(div().h(px(20.)).flex_none());
        let mut side = div()
            .w_full()
            .px(px(16.))
            .pt(px(4.))
            .pb(px(8.))
            .flex()
            .flex_col()
            .gap(px(4.))
            .child(self.nav_item(Nav::Library, "library-big", Some(all), cx))
            .child(self.nav_item(Nav::Downloads, "download", Some(downloading), cx))
            .child(self.nav_item(Nav::Stats, "clock", None, cx))
            .child(self.nav_item(Nav::Emulators, "joystick", None, cx));
        // The tools, console mode and the last played games; it grows so that Settings stays
        // at the foot when there is room.
        let mut mid = div()
            .flex_none()
            .flex()
            .flex_col()
            .gap(px(4.))
            .child(self.nav_item(Nav::Protons, "layers", None, cx))
            .child(self.nav_item(Nav::Overlay, "gauge", None, cx))
            .child(self.nav_item(Nav::Bench, "chart-column", None, cx))
            .child(self.nav_item(Nav::Backups, "archive", None, cx));
        mid = mid.child(
            Self::side_row(
                "to-console",
                false,
                style::icon("gamepad-2", 19., pal::muted()).into_any_element(),
                self.tr("Console mode", "Konsol modu").into(),
                None,
            )
            .on_click(cx.listener(|this, _, w, cx| this.toggle_console(w, cx))),
        );
        // The last played games, a click away.
        let recent = self.recent_games();
        if !recent.is_empty() {
            mid = mid.child(separator()).child(
                div()
                    .px(px(13.))
                    .py(px(7.))
                    .text_xs()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(pal::muted())
                    .child(self.tr("Continue playing", "Oynamaya devam et")),
            );
            for ix in recent.into_iter().take(3) {
                let game = &self.games[ix];
                let active = self.selection == Some(Selection::Game(ix));
                let running = self.running.contains_key(&game.id.to_string());
                mid = mid.child(
                    div()
                        .id(("recent", ix))
                        .flex()
                        .flex_none()
                        .items_center()
                        .gap(px(12.))
                        .h(px(40.))
                        .px(px(13.))
                        .rounded(px(10.))
                        .cursor_pointer()
                        .when(active, |s| s.bg(pal::accent_soft()))
                        .when(!active, |s| s.hover(|h| h.bg(pal::raised())))
                        .child(self.cover_tile(&game.id.id, &game.name, 21., 28.))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .truncate()
                                .text_size(px(14.))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(if active {
                                    pal::accent_light()
                                } else {
                                    pal::text()
                                })
                                .child(game.name.clone()),
                        )
                        .when(running, |s| {
                            s.child(div().size(px(7.)).rounded_full().bg(pal::success()))
                        })
                        .on_click(
                            cx.listener(move |this, _, _, cx| this.select(Selection::Game(ix), cx)),
                        ),
                );
            }
        }
        side = side.child(mid);
        if let Some(note) = self.render_update_note(cx) {
            side = side.child(note);
        }
        if let Some(card) = self.render_download_card(cx) {
            side = side.child(card);
        }
        if !self.running.is_empty() {
            let n = self.running.len();
            side = side.child(
                style::card()
                    .mt_2()
                    .p_3()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(div().size(px(8.)).rounded_full().bg(pal::success()))
                            .child(
                                div()
                                    .text_sm()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(format!("{n} {}", self.tr("running", "çalışıyor"))),
                            ),
                    )
                    .child(
                        style::button("stop-all", self.tr("Stop all", "Hepsini durdur"), false)
                            .child(style::icon("square", 12., pal::danger()))
                            .on_click(cx.listener(|this, _, _, cx| this.stop_all(cx))),
                    ),
            );
        }
        side = side.children(self.warnings.first().map(|w| {
            div()
                .mt_2()
                .px_2()
                .text_xs()
                .text_color(pal::warning())
                .child(format!("⚠ {w}"))
        }));
        let foot = div()
            .flex_none()
            .px(px(16.))
            .pt(px(8.))
            .pb(px(16.))
            .flex()
            .flex_col()
            .gap(px(4.))
            .border_t_1()
            .border_color(pal::border())
            .child(self.nav_item(Nav::Settings, "settings-2", None, cx))
            .child(div().h(px(1.)).flex_none().my(px(6.)).bg(pal::border()))
            .child(self.render_user_row(cx));
        style::panel()
            .w(px(244.))
            .h_full()
            .flex_none()
            .flex()
            .flex_col()
            .child(head)
            .child(
                div()
                    .id("side-middle")
                    .flex_1()
                    .min_h(px(60.))
                    .overflow_y_scroll()
                    .child(side),
            )
            .child(foot)
    }

    /// The foot of the sidebar: who uses Arkor on this computer.
    fn render_user_row(&mut self, cx: &mut Context<Self>) -> Stateful<Div> {
        let name = self.user_name();
        let initial = name
            .chars()
            .next()
            .map(|c| c.to_uppercase().to_string())
            .unwrap_or_default();
        div()
            .id("user-row")
            .flex()
            .flex_none()
            .items_center()
            .gap(px(10.))
            .px(px(9.))
            .py(px(6.))
            .rounded(px(10.))
            .cursor_pointer()
            .when(self.selection == Some(Selection::System), |d| d.bg(pal::accent_soft()))
            .hover(|h| h.bg(pal::raised()))
            // Who and what this computer is: the system information page.
            .on_click(cx.listener(|this, _, _, cx| this.select(Selection::System, cx)))
            .child(
                div()
                    .size(px(36.))
                    .flex_none()
                    .rounded_full()
                    .bg(pal::text())
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_size(px(15.))
                    .font_weight(FontWeight::BOLD)
                    .text_color(pal::bg().opacity(1.))
                    .child(initial),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .min_w_0()
                    .child(
                        div()
                            .truncate()
                            .text_size(px(14.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(name),
                    )
                    .child(
                        div()
                            .text_xs()
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(pal::muted())
                            .child(self.tr("On this computer", "Bu bilgisayarda")),
                    ),
            )
    }

    /// Downloads in progress, like a store's download bar; opens the Downloads page.
    fn render_download_card(&mut self, cx: &mut Context<Self>) -> Option<Stateful<Div>> {
        let active = arkor_launch::progress::list();
        if active.is_empty() {
            return None;
        }
        // Jobs still looking up their release are only being checked; once bytes flow (or
        // the download is being unpacked) it is a download.
        let downloading = active
            .iter()
            .filter(|e| e.phase != arkor_launch::progress::Phase::Preparing)
            .count();
        let checking = downloading == 0;
        let mut card = style::card()
            .id("downloads-progress")
            .mt_2()
            .p(px(14.))
            .flex()
            .flex_col()
            .gap(px(10.))
            .cursor_pointer()
            .hover(|s| s.border_color(pal::accent().opacity(0.5)))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .text_sm()
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(pal::accent_light())
                    .child(style::icon(
                        if checking { "refresh-cw" } else { "download" },
                        15.,
                        pal::accent_light(),
                    ))
                    .child(div().flex_1().child(if checking {
                        self.tr("Checking for updates", "Güncellemeler denetleniyor")
                    } else {
                        self.tr("Downloading", "İndiriliyor")
                    }))
                    .when(downloading > 1, |d| {
                        d.child(
                            div()
                                .text_color(pal::muted())
                                .child(downloading.to_string()),
                        )
                    }),
            );
        // Downloads first, then what is only being checked.
        let mut shown: Vec<_> = active.iter().collect();
        shown.sort_by_key(|e| e.phase == arkor_launch::progress::Phase::Preparing);
        for e in shown.into_iter().take(2) {
            card = card.child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(10.))
                    .child(
                        div()
                            .flex()
                            .justify_between()
                            .gap_2()
                            .text_size(px(14.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(div().min_w_0().truncate().child(e.label.clone()))
                            .children(e.fraction().map(|f| {
                                div()
                                    .text_size(px(13.))
                                    .child(format!("%{:.0}", f * 100.))
                            })),
                    )
                    .when(e.phase != arkor_launch::progress::Phase::Preparing, |d| {
                        d.child(super::downloads_page::progress_bar(e.fraction()))
                    }),
            );
        }
        Some(card.on_click(cx.listener(|this, _, _, cx| this.go(Nav::Downloads, cx))))
    }

    /// The bar over every page: search and the two everyday buttons; on a game, where you
    /// are and its settings.
    fn render_topbar(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let bar = div()
            .h(px(94.))
            .flex_none()
            .px(px(40.))
            .flex()
            .items_center()
            .gap(px(18.))
            .border_b_1()
            .border_color(pal::border());
        let status = self.status.clone().map(|s| {
            div()
                .flex()
                .items_center()
                .gap_2()
                .min_w_0()
                .max_w(px(360.))
                .px_3()
                .py(px(7.))
                .rounded_full()
                .bg(pal::raised())
                .text_xs()
                .text_color(pal::text_soft())
                .child(style::icon("info", 13., pal::accent_light()))
                .child(div().truncate().child(s))
        });
        if let Some(Selection::Game(ix)) = self.selection {
            let name: SharedString = self
                .games
                .get(ix)
                .map(|g| g.name.clone().into())
                .unwrap_or_default();
            // On the game's page its own Play is in the banner; in its settings, Play here.
            let on_page = !self.game_ui.hub
                && !self.game_ui.settings
                && self.game_tab == super::features::GameTab::Overview
                && self.feature_query.trim().is_empty();
            // In its settings: "← <game> › Game settings", back to the game's page.
            let (back_label, here): (SharedString, SharedString) = if on_page {
                (self.nav_title(Nav::Library).into(), name)
            } else {
                (name, self.tr("Game settings", "Oyun ayarları").into())
            };
            let crumbs = div()
                .flex()
                .items_center()
                .gap(px(12.))
                .text_size(px(15.))
                .min_w_0()
                .child(
                    div()
                        .id("crumb-back")
                        .flex()
                        .items_center()
                        .gap(px(12.))
                        .min_w_0()
                        .cursor_pointer()
                        .font_weight(FontWeight::SEMIBOLD)
                        .hover(|s| s.text_color(pal::accent_light()))
                        .child(style::icon("arrow-left", 17., pal::text()))
                        .child(div().truncate().child(back_label))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if on_page {
                                this.go(Nav::Library, cx)
                            } else {
                                this.open_game_hub(false, cx)
                            }
                        })),
                )
                .child(style::icon("chevron-right", 15., pal::muted()))
                .child(
                    div()
                        .flex_none()
                        .text_color(pal::muted())
                        .child(here),
                );
            let search = self.settings_search_box(window, cx);
            let action = (!on_page).then(|| {
                let running = self
                    .selected_id()
                    .is_some_and(|id| self.running.contains_key(&id.to_string()));
                style::button("bar-play", SharedString::default(), true)
                    .h(px(42.))
                    .px(px(18.))
                    .gap(px(9.))
                    .child(style::icon(
                        if running { "square" } else { "play" },
                        17.,
                        pal::on_accent(),
                    ))
                    .child(if running {
                        self.tr("Stop", "Durdur")
                    } else {
                        self.tr("Play", "Oyna")
                    })
                    .on_click(cx.listener(|this, _, _, cx| this.toggle_play(cx)))
            });
            return bar
                .child(crumbs)
                .child(div().flex_1())
                .children(status)
                .child(search)
                .children(action);
        }
        // A page with a list of its own: a search in it, and the quick actions beside.
        if let Some(page_search) = self.page_search_box(cx) {
            let quick = style::icon_button("quick-actions", "command", false)
                .h(px(42.))
                .w(px(42.))
                .on_click(cx.listener(|this, _, w, cx| this.open_palette(w, cx)));
            return bar
                .child(page_search)
                .child(div().flex_1())
                .children(status)
                .child(quick)
                .child(
                    style::button("add-game", SharedString::default(), true)
                        .h(px(42.))
                        .px(px(16.))
                        .gap(px(9.))
                        .child(style::icon("plus", 17., pal::on_accent()))
                        .child(self.tr("Add game", "Oyun ekle"))
                        .on_click(cx.listener(|this, _, _, cx| this.go(Nav::Add, cx))),
                );
        }
        // Away from the library: the quick actions (Ctrl+K) and Add game.
        if !matches!(self.selection, None | Some(Selection::Grid)) {
            let quick = div()
                .id("quick-actions")
                .w(px(260.))
                .h(px(42.))
                .px(px(14.))
                .rounded(px(11.))
                .bg(pal::raised())
                .flex()
                .items_center()
                .gap(px(11.))
                .cursor_pointer()
                .hover(|s| s.bg(pal::border()))
                .child(style::icon("search", 18., pal::muted()))
                .child(
                    div()
                        .flex_1()
                        .text_sm()
                        .text_color(pal::muted())
                        .child(self.tr("Quick actions", "Hızlı işlemler")),
                )
                .child(
                    div()
                        .px(px(8.))
                        .py(px(3.))
                        .rounded(px(6.))
                        .bg(pal::card())
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(pal::muted())
                        .child("Ctrl K"),
                )
                .on_click(cx.listener(|this, _, w, cx| this.open_palette(w, cx)));
            return bar
                .child(div().flex_1())
                .children(status)
                .child(quick)
                .child(
                    style::button("add-game", SharedString::default(), true)
                        .h(px(42.))
                        .px(px(16.))
                        .gap(px(9.))
                        .child(style::icon("plus", 17., pal::on_accent()))
                        .child(self.tr("Add game", "Oyun ekle"))
                        .on_click(cx.listener(|this, _, _, cx| this.go(Nav::Add, cx))),
                );
        }
        let search = self.search_box(cx);
        bar.child(search)
            .child(div().flex_1())
            .children(status)
            .child(
                style::button("add-game", SharedString::default(), true)
                    .h(px(42.))
                    .px(px(16.))
                    .gap(px(9.))
                    .child(style::icon("plus", 17., pal::on_accent()))
                    .child(self.tr("Add game", "Oyun ekle"))
                    .on_click(cx.listener(|this, _, _, cx| this.go(Nav::Add, cx))),
            )
    }

    /// The library search, as the design's field: a magnifier, the text and its shortcut.
    fn search_box(&mut self, cx: &mut Context<Self>) -> Div {
        let input = self.search_input(cx);
        input.update(cx, |i, _| i.bare = true);
        Self::field_box(input.into_any_element(), 416.)
    }

    /// The page's own search: which one (its key) and what it says, when the page has a list.
    fn page_search_kind(&self) -> Option<(&'static str, &'static str)> {
        match self.selection {
            Some(Selection::Emulators) => Some((
                "emulators",
                self.tr("Search emulators or consoles", "Emülatör veya konsol ara"),
            )),
            Some(Selection::Protons) => {
                Some(("protons", self.tr("Search Proton builds", "Proton sürümlerinde ara")))
            }
            Some(Selection::Downloads)
                if self.downloads.tab == super::downloads_page::DlTab::Tools =>
            {
                Some(("tools", self.tr("Search tools", "Araçlarda ara")))
            }
            _ => None,
        }
    }

    /// Whether `text` holds every word typed into the `page` search (none typed: yes).
    pub(super) fn page_matches(&self, page: &str, text: &str) -> bool {
        let Some(q) = self.page_query.get(page) else {
            return true;
        };
        let text = super::palette::fold(text);
        super::palette::fold(q)
            .split_whitespace()
            .all(|w| text.contains(w))
    }

    fn page_search_input(&mut self, cx: &mut Context<Self>) -> Option<gpui::Entity<super::text_input::TextInput>> {
        let (page, placeholder) = self.page_search_kind()?;
        let input = self.field(
            format!("page-search-{page}"),
            move |this| this.page_query.get(page).cloned().unwrap_or_default(),
            placeholder,
            cx,
            move |this, text| {
                this.page_query.insert(page, text.to_string());
                // Typed on the emulators' overview: show the list of emulators.
                if page == "emulators" && !text.trim().is_empty() {
                    this.emu.open = true;
                    this.emu.page = 0;
                }
            },
        );
        input.update(cx, |i, _| i.bare = true);
        Some(input)
    }

    fn page_search_box(&mut self, cx: &mut Context<Self>) -> Option<Div> {
        let input = self.page_search_input(cx)?;
        Some(Self::field_box(input.into_any_element(), 360.))
    }

    /// On a game's page: search in that game's settings.
    fn settings_search_box(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> Div {
        let placeholder = self.tr("Search this game's settings", "Bu oyunun ayarlarında ara");
        let input = self.field(
            "feature-search",
            |this| this.feature_query.clone(),
            placeholder,
            cx,
            |this, text| {
                this.feature_query = text.to_string();
            },
        );
        input.update(cx, |i, _| i.bare = true);
        Self::field_box(input.into_any_element(), 310.)
    }

    fn field_box(input: AnyElement, w: f32) -> Div {
        div()
            .w(px(w))
            .flex_shrink(1.)
            .min_w(px(180.))
            .h(px(42.))
            .px(px(14.))
            .rounded(px(11.))
            .bg(pal::raised())
            .flex()
            .items_center()
            .gap(px(11.))
            .child(style::icon("search", 18., pal::muted()))
            .child(div().flex_1().min_w_0().child(input))
            .child(
                div()
                    .flex_none()
                    .px(px(8.))
                    .py(px(3.))
                    .rounded(px(6.))
                    .bg(pal::card())
                    .text_xs()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(pal::muted())
                    .child("Ctrl F"),
            )
    }
}

impl Library {
    /// Ctrl+F: the game page's settings search, otherwise the library search.
    fn focus_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let input = if matches!(self.selection, Some(Selection::Game(_))) {
            let placeholder = self.tr("Search settings…", "Ayarlarda ara…");
            self.field(
                "feature-search",
                |this| this.feature_query.clone(),
                placeholder,
                cx,
                |this, text| {
                    this.feature_query = text.to_string();
                },
            )
        } else if let Some(input) = self.page_search_input(cx) {
            input
        } else {
            if !matches!(self.selection, None | Some(Selection::Grid)) {
                self.go(Nav::Library, cx);
            }
            self.search_input(cx)
        };
        // The page change above must not take the focus back from the field.
        self.refocus = false;
        let handle = input.read(cx).focus_handle(cx);
        window.focus(&handle, cx);
        cx.notify();
    }

    /// Ctrl++ / Ctrl+- / Ctrl+0: the text size one step up, down, or back to the usual.
    fn zoom(&mut self, step: i32, cx: &mut Context<Self>) {
        use arkor_core::profile::Appearance;
        let sizes = Appearance::FONT_SIZES;
        let now = self.global.appearance.font_size();
        let at = sizes.iter().position(|s| *s == now).unwrap_or(2) as i32;
        let next = match step {
            0 => None,
            s => Some(sizes[(at + s).clamp(0, sizes.len() as i32 - 1) as usize]),
        };
        self.global.appearance.font_size = next;
        let r = self.global.save();
        self.report(r);
        cx.notify();
    }

    /// Ctrl+Tab / Ctrl+Shift+Tab on the game page (tabs without anything for the game are skipped).
    fn step_game_tab(&mut self, delta: i32, cx: &mut Context<Self>) {
        let Some(entry) = self.entry().cloned() else {
            return;
        };
        let tabs: Vec<super::features::GameTab> = super::features::GameTab::ALL
            .into_iter()
            .filter(|t| {
                *t == super::features::GameTab::Overview
                    || super::features::FEATURES
                        .iter()
                        .any(|f| f.tab == *t && (f.applies)(self, &entry))
            })
            .collect();
        let at = tabs.iter().position(|t| *t == self.game_tab).unwrap_or(0) as i32;
        let next = (at + delta).rem_euclid(tabs.len() as i32) as usize;
        // The overview is the game's page; the others open as its settings areas.
        self.open_game_tab(tabs[next], cx);
    }
}

impl Render for Library {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.viewport_w = f32::from(window.viewport_size().width);
        self.window_active = window.is_window_active();
        self.apply_theme(window, cx);
        self.watch_progress(cx);
        self.keep_moving(window, cx);
        if std::mem::take(&mut self.palette_pending) {
            self.open_palette(window, cx);
        }
        let focus = self.focus.get_or_insert_with(|| cx.focus_handle()).clone();
        // After a page or mode change a focused field may no longer be drawn; keys would
        // then reach nothing, so focus goes back to the window.
        if self.refocus || window.focused(cx).is_none() {
            self.refocus = false;
            window.focus(&focus, cx);
        }
        let look = self.global.appearance.clone();
        let base = div()
            .size_full()
            .capture_key_down(cx.listener(|this, _, _, cx| this.skip_intro(cx)))
            .relative()
            .overflow_hidden()
            .bg(pal::bg())
            .text_color(pal::text())
            .font_family(style::FONT)
            .text_size(px(look.font_size() as f32))
            .child(super::backdrop::render(
                look.backdrop,
                look.reduce_motion,
                look.backdrop_image.as_deref(),
                self.motion.0,
            ));
        // The start-up animation lies over the page, which is drawn underneath all along.
        let page_in = self.step_intro(window);
        let intro = self.render_intro(window, cx);
        if self.console.on {
            use super::console::*;
            let console = self.render_console(window, cx);
            // The keys, as if they were buttons.
            macro_rules! keys {
                ($base:expr, $($action:ident => $nav:ident),*) => {
                    $base$(.on_action(cx.listener(|this, _: &$action, w, cx| {
                        this.console.pad = false;
                        this.nav(Nav::$nav, w, cx)
                    })))*
                };
            }
            let base = base
                .track_focus(&focus)
                .key_context(CONTEXT)
                .on_action(cx.listener(|this, _: &ToggleConsole, w, cx| this.toggle_console(w, cx)))
                .on_mouse_move(cx.listener(|this, _, _, _| this.pointer_moved()))
                .on_key_down(cx.listener(|this, e: &gpui::KeyDownEvent, _, cx| {
                    let k = &e.keystroke;
                    if k.key == super::console::POINTER_KEY {
                        return;
                    }
                    if !k.modifiers.control && !k.modifiers.alt && !k.modifiers.platform {
                        this.console_type(&k.key, k.key_char.as_deref(), cx);
                    }
                }));
            let base = keys!(base,
                NavUp => Up, NavDown => Down, NavLeft => Left, NavRight => Right,
                NavAccept => Accept, NavBack => Back, NavExtra => Extra, NavSearch => Search,
                NavPrevTab => PrevTab, NavNextTab => NextTab, NavPageUp => PageUp,
                NavPageDown => PageDown, NavMenu => Menu);
            return base.child(console).children(intro).into_any_element();
        }
        let detail = self.render_detail(window, cx);
        let sidebar = self.render_sidebar(cx);
        let topbar = self.render_topbar(window, cx);
        // Where the desktop draws no frame (GNOME): a title bar of Arkor's own, to move, size
        // and close the window with.
        let framed = matches!(window.window_decorations(), Decorations::Client { .. })
            && !window.is_fullscreen();
        let bar = framed.then(|| {
            div().absolute().top_0().left_0().right_0().child(
                gpui::component::TitleBar::new()
                    .bg(gpui::transparent_black())
                    .border_b_0()
                    .child(
                        div()
                            .text_size(px(13.))
                            .text_color(pal::muted())
                            .child("Arkor"),
                    ),
            )
        });
        let page = base
            .track_focus(&focus)
            .key_context("Arkor")
            .on_action(cx.listener(|this, _: &super::ToggleHidden, _, cx| this.toggle_hidden(cx)))
            .on_action(
                cx.listener(|this, _: &FocusSearch, window, cx| this.focus_search(window, cx)),
            )
            .on_action(
                cx.listener(|this, _: &GoLibrary, _, cx| this.go(super::shell::Nav::Library, cx)),
            )
            .on_action(
                cx.listener(|this, _: &GoSettings, _, cx| this.go(super::shell::Nav::Settings, cx)),
            )
            .on_action(cx.listener(|this, _: &GoBack, _, cx| {
                if this.close_shop_windows(cx) {
                    return;
                }
                // One step up: a library page back to the games, a game's settings area
                // back to its settings overview, that back to the game, the game to the library.
                if this.lib.panel.is_some() || this.lib.sort_open {
                    this.lib.panel = None;
                    this.lib.sort_open = false;
                    cx.notify();
                    return;
                }
                if matches!(this.selection, Some(Selection::Game(_))) {
                    let in_area = this.game_ui.settings
                        || this.game_tab != super::features::GameTab::Overview
                        || !this.feature_query.trim().is_empty();
                    if in_area {
                        // Back where it was opened from: the game's page or its settings.
                        let from_page = this.game_ui.from_page;
                        this.open_game_hub(!from_page, cx);
                        return;
                    }
                    if this.game_ui.hub {
                        this.open_game_hub(false, cx);
                        return;
                    }
                }
                if matches!(this.selection, Some(Selection::Add)) && this.add.open {
                    this.add.open = false;
                    cx.notify();
                    return;
                }
                if matches!(this.selection, Some(Selection::Game(_) | Selection::Add)) {
                    this.go(super::shell::Nav::Library, cx);
                } else if let Some((_, nav)) = this.back_target() {
                    this.go(nav, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &NextTab, _, cx| this.step_game_tab(1, cx)))
            .on_action(cx.listener(|this, _: &PrevTab, _, cx| this.step_game_tab(-1, cx)))
            .on_action(cx.listener(|this, _: &PlayGame, _, cx| {
                if matches!(this.selection, Some(Selection::Game(_))) {
                    this.toggle_play(cx);
                }
            }))
            .on_action(cx.listener(|this, _: &ToggleConsole, w, cx| this.toggle_console(w, cx)))
            .on_action(cx.listener(|this, _: &PickAll, _, cx| this.library_pick_all(cx)))
            .on_action(cx.listener(|this, _: &UndoLibrary, _, cx| this.undo_library(cx)))
            .on_action(cx.listener(|this, _: &ZoomIn, _, cx| this.zoom(1, cx)))
            .on_action(cx.listener(|this, _: &ZoomOut, _, cx| this.zoom(-1, cx)))
            .on_action(cx.listener(|this, _: &ZoomReset, _, cx| this.zoom(0, cx)))
            .on_action(
                cx.listener(|this, _: &super::palette::OpenPalette, w, cx| {
                    this.open_palette(w, cx)
                }),
            )
            .children(bar)
            .child(
                div()
                    .absolute()
                    .inset_0()
                    .flex()
                    .when(framed, |d| d.top(gpui::component::TITLE_BAR_HEIGHT))
                    .child(
                        div()
                            .h_full()
                            .flex_none()
                            .relative()
                            .when_some(page_in, |d, p| {
                                d.left(px(-56. * (1. - p.sidebar)))
                                    .opacity(p.sidebar.max(0.02))
                            })
                            .child(sidebar),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .flex_1()
                            .min_w_0()
                            .h_full()
                            .relative()
                            .bg(pal::glass_spec().page)
                            .when_some(page_in, |d, p| {
                                d.top(px(34. * (1. - p.panel))).opacity(p.panel.max(0.02))
                            })
                            .child(topbar)
                            .child(div().flex_1().min_h_0().overflow_hidden().child(detail)),
                    ),
            )
            .children(self.render_sgdb_picker(cx))
            .children(self.render_palette(cx))
            .children(self.render_shop_windows(cx))
            .children(intro);
        if framed {
            // Its edges size the window; no shadow (a see-through window is black on NVIDIA).
            return gpui::component::window_border()
                .shadow_size(px(0.))
                .child(page)
                .into_any_element();
        }
        page.into_any_element()
    }
}

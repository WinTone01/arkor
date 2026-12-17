//! Overview pages made of cards: "Other tools" and the Settings overview. Each card opens
//! one page; nothing is set here, so every option stays where it was, one click further.

use gpui::prelude::FluentBuilder;
use gpui::{Context, Div, FontWeight, SharedString, div, prelude::*, px};

use super::global_page::SettingsTab;
use super::shell::Nav;
use super::style::{self, pal};
use super::{Library, Selection};

/// Where a card leads.
#[derive(Clone, Copy)]
enum Goes {
    Nav(Nav),
    Settings(SettingsTab),
    RequiredTools,
}

impl Library {
    /// The link above a page back to where it was opened from.
    pub(super) fn back_target(&self) -> Option<(&'static str, Nav)> {
        let library = (self.nav_title(Nav::Library), Nav::Library);
        match self.selection? {
            Selection::Global if self.global_hud_tab => None,
            Selection::Global => Some((self.nav_title(Nav::Settings), Nav::Settings)),
            Selection::Bench | Selection::Required => {
                Some((self.nav_title(Nav::Tools), Nav::Tools))
            }
            Selection::Protons | Selection::Friends | Selection::System => None,
            Selection::Shops => Some(library),
            // An open way of adding has its own link back to the cards.
            Selection::Add if self.add.open => None,
            Selection::Tools | Selection::SettingsHome | Selection::Downloads | Selection::Add => {
                Some(library)
            }
            Selection::Grid
            | Selection::Game(_)
            | Selection::Stats
            | Selection::Emulators => None,
        }
    }

    /// A settings part's title and its one-line description.
    pub(super) fn settings_tab_text(&self, tab: SettingsTab) -> (&'static str, &'static str) {
        match tab {
            SettingsTab::General => (
                self.tr("General", "Genel"),
                self.tr(
                    "Language, what happens when Arkor opens and closes, and where games go.",
                    "Dil, Arkor açılırken ve kapanırken olanlar, oyunların kurulacağı yer.",
                ),
            ),
            SettingsTab::Appearance => (
                self.tr("Appearance", "Görünüm"),
                self.tr(
                    "Themes, colours, text size, motion and sound.",
                    "Temalar, renkler, yazı boyutu, hareket ve ses.",
                ),
            ),
            SettingsTab::Defaults => (
                self.tr("Game defaults", "Oyun varsayılanları"),
                self.tr(
                    "Proton, overlay and fixes every game starts with, unless it has its own.",
                    "Kendi ayarı olmayan her oyunun başladığı Proton, gösterge ve düzeltmeler.",
                ),
            ),
            SettingsTab::Integrations => (
                self.tr("Connections", "Bağlantılar"),
                self.tr(
                    "SteamGridDB covers, Discord, Sunshine streaming and achievements.",
                    "SteamGridDB kapakları, Discord, Sunshine yayını ve başarımlar.",
                ),
            ),
            SettingsTab::Backups => (
                self.tr("Backups and sync", "Yedekleme ve eşitleme"),
                self.tr(
                    "Automatic backups, and the same settings on every computer.",
                    "Otomatik yedekler ve her bilgisayarda aynı ayarlar.",
                ),
            ),
            SettingsTab::Shortcuts => (
                self.tr("Keyboard shortcuts", "Klavye kısayolları"),
                self.tr("Every key Arkor understands.", "Arkor'un tanıdığı tüm tuşlar."),
            ),
            SettingsTab::Privacy => (
                self.tr("Privacy", "Gizlilik"),
                self.tr(
                    "Hidden games, their PIN and what Arkor looks up online.",
                    "Gizli oyunlar, PIN'i ve Arkor'un internetten getirdikleri.",
                ),
            ),
            SettingsTab::Clips => (
                self.tr("Game clips", "Oyun klipleri"),
                self.tr(
                    "Record the last moments of a game: length, sound and keys.",
                    "Oyunun son anlarını kaydet: süre, ses ve tuşlar.",
                ),
            ),
            SettingsTab::Updates => (
                self.tr("Arkor updates", "Arkor güncellemeleri"),
                self.tr(
                    "The version you have and how often to look for a new one.",
                    "Kullandığın sürüm ve yenisinin ne sıklıkla aranacağı.",
                ),
            ),
        }
    }

    /// A card of an overview page: an icon on a soft tile, a name and what is inside.
    fn hub_card(
        &self,
        id: (&'static str, usize),
        icon: &'static str,
        title: &'static str,
        note: impl Into<SharedString>,
        goes: Goes,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        self.hub_card_with(id, icon, title, note, cx)
            .on_click(cx.listener(move |this, _, w, cx| match goes {
                Goes::Nav(Nav::Library) => this.toggle_console(w, cx),
                Goes::Nav(nav) => this.go(nav, cx),
                Goes::Settings(tab) => this.open_settings(tab, cx),
                Goes::RequiredTools => this.select(Selection::Required, cx),
            }))
    }

    /// A card without its click, for pages that open something of their own.
    pub(super) fn hub_card_with(
        &self,
        id: (&'static str, usize),
        icon: &'static str,
        title: &'static str,
        note: impl Into<SharedString>,
        _cx: &mut Context<Self>,
    ) -> gpui::Stateful<Div> {
        style::card()
            .id(id)
            .flex_1()
            .min_w(px(220.))
            .px(px(22.))
            .py(px(20.))
            .flex()
            .flex_col()
            .gap(px(6.))
            .cursor_pointer()
            .hover(|s| s.border_color(pal::accent().opacity(0.55)))
            .child(
                div()
                    .flex()
                    .items_start()
                    .justify_between()
                    .mb(px(8.))
                    .child(
                        div()
                            .size(px(38.))
                            .rounded(px(10.))
                            .bg(pal::accent_soft())
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(style::icon(icon, 19., pal::accent_light())),
                    )
                    .child(style::icon("chevron-right", 17., pal::muted())),
            )
            .child(
                div()
                    .text_size(px(18.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(pal::text())
                    .child(title),
            )
            .child(
                div()
                    .text_sm()
                    .text_color(pal::muted())
                    .child(note.into()),
            )
    }

    /// Cards three to a row (two, then one, as the window narrows).
    pub(super) fn hub_grid(&self, cards: Vec<gpui::AnyElement>) -> Div {
        self.hub_grid_max(cards, 3)
    }

    /// Cards `cols` to a row on a window wide enough, every card the same width.
    fn hub_grid_cols(&self, cards: Vec<gpui::AnyElement>, cols: usize) -> Div {
        let per_row = if self.viewport_w >= 860. { cols } else { 1 };
        let mut grid = div().flex().flex_col().gap(px(16.));
        let mut cards = cards.into_iter().peekable();
        while cards.peek().is_some() {
            let mut row = div().flex().gap(px(16.));
            let cell = || div().flex_1().flex_basis(px(0.)).min_w_0().flex();
            let mut n = 0;
            for card in cards.by_ref().take(per_row) {
                row = row.child(cell().child(card));
                n += 1;
            }
            for _ in n..per_row {
                row = row.child(cell());
            }
            grid = grid.child(row);
        }
        grid
    }

    /// Cards at most `max` to a row.
    pub(super) fn hub_grid_max(&self, cards: Vec<gpui::AnyElement>, max: usize) -> Div {
        let per_row = max.min(if self.viewport_w >= 1180. {
            3
        } else if self.viewport_w >= 860. {
            2
        } else {
            1
        });
        let mut grid = div().flex().flex_col().gap(px(16.));
        let mut cards = cards.into_iter().peekable();
        while cards.peek().is_some() {
            let mut row = div().flex().gap(px(16.));
            let mut n = 0;
            // Equal shares whatever a card holds; a short last row keeps the cards' width.
            let cell = || div().flex_1().flex_basis(px(0.)).min_w_0().flex();
            for card in cards.by_ref().take(per_row) {
                row = row.child(cell().child(card));
                n += 1;
            }
            for _ in n..per_row {
                row = row.child(cell());
            }
            grid = grid.child(row);
        }
        grid
    }

    pub(super) fn render_tools_hub(&mut self, cx: &mut Context<Self>) -> Div {
        // The tools used less often; the others are in the sidebar.
        let entries: Vec<(&'static str, Goes, &'static str, &'static str)> = vec![
            (
                "sliders-horizontal",
                Goes::Nav(Nav::Bench),
                self.nav_title(Nav::Bench),
                self.tr("Compare the results", "Sonuçları karşılaştır"),
            ),
            (
                "check",
                Goes::RequiredTools,
                self.tr("Required tools", "Gereken araçlar"),
                self.tr("Check what is missing", "Eksikleri kontrol et"),
            ),
            (
                "folder-open",
                Goes::Settings(SettingsTab::Backups),
                self.tr("Backups", "Yedekler"),
                self.tr("Keep my saves safe", "Kayıtlarımı koru"),
            ),
        ];
        let mut cards = Vec::new();
        for (ix, (icon, goes, title, note)) in entries.into_iter().enumerate() {
            cards.push(
                self.hub_card(("tool-card", ix), icon, title, note, goes, cx)
                    .into_any_element(),
            );
        }
        div()
            .flex()
            .flex_col()
            .gap(px(24.))
            .child(style::page_head(
                self.nav_title(Nav::Tools),
                self.tr(
                    "Tools you need now and then: measurements, checks and backups.",
                    "Ara sıra gereken araçlar: ölçümler, denetimler ve yedekler.",
                ),
                None,
            ))
            .child(self.hub_grid(cards))
            .child(
                div().flex().child(
                    style::icon_label_button(
                        "tools-console",
                        "gamepad-2",
                        self.tr("Switch to console mode", "Konsol moduna geç"),
                        true,
                    )
                    .on_click(cx.listener(|this, _, w, cx| this.toggle_console(w, cx))),
                ),
            )
    }

    pub(super) fn render_settings_hub(&mut self, cx: &mut Context<Self>) -> Div {
        let update = self.app_update.available.is_some();
        let mut page = div()
            .flex()
            .flex_col()
            .gap(px(24.))
            .child(style::page_head(
                self.nav_title(Nav::Settings),
                self.tr(
                    "Set Arkor up the way you use it.",
                    "Arkor'u kendi kullanımına göre düzenle.",
                ),
                None,
            ));
        // The parts under what they are about, so each is found by its group.
        for (g, (en, tr, tabs)) in SettingsTab::GROUPS.into_iter().enumerate() {
            let mut cards = Vec::new();
            for &tab in tabs {
                let ix = SettingsTab::ALL.iter().position(|t| *t == tab).unwrap_or(g);
                let (title, note) = self.settings_tab_text(tab);
                cards.push(
                    self.hub_card(
                        ("settings-card", ix),
                        tab.icon(),
                        title,
                        note,
                        Goes::Settings(tab),
                        cx,
                    )
                    .into_any_element(),
                );
            }
            page = page.child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(12.))
                    .child(
                        div()
                            .text_xs()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(pal::muted())
                            .child(self.tr(en, tr).to_uppercase()),
                    )
                    .child(self.hub_grid_cols(cards, if self.viewport_w >= 1320. { 4 } else { 2 })),
            );
        }
        page.when(update, |d| {
            d.child(
                div()
                    .text_sm()
                    .text_color(pal::muted())
                    .child(self.tr(
                        "A newer Arkor is ready: Arkor updates shows it.",
                        "Arkor'un yeni sürümü hazır: Arkor güncellemeleri'nde görünür.",
                    )),
            )
        })
    }
}

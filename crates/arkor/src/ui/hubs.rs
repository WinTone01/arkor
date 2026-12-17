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
    Friends,
    RequiredTools,
    Emulators,
    Stats,
}

impl Library {
    /// The link above a page back to where it was opened from.
    pub(super) fn back_target(&self) -> Option<(&'static str, Nav)> {
        let library = (self.nav_title(Nav::Library), Nav::Library);
        match self.selection? {
            Selection::Global if self.global_hud_tab => Some((self.nav_title(Nav::Tools), Nav::Tools)),
            Selection::Global => Some((self.nav_title(Nav::Settings), Nav::Settings)),
            Selection::Protons
            | Selection::Bench
            | Selection::System
            | Selection::Friends
            | Selection::Required => Some((self.nav_title(Nav::Tools), Nav::Tools)),
            // An open way of adding has its own link back to the cards.
            Selection::Add if self.add.open => None,
            Selection::Tools | Selection::SettingsHome | Selection::Downloads | Selection::Add => {
                Some(library)
            }
            Selection::Shops => Some((self.nav_title(Nav::Settings), Nav::Settings)),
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
                self.tr("Language, starting and the window", "Dil, açılış ve pencere"),
            ),
            SettingsTab::Appearance => (
                self.tr("Appearance", "Görünüm"),
                self.tr("Themes, colours and effects", "Temalar, renkler ve efektler"),
            ),
            SettingsTab::Defaults => (
                self.tr("Game defaults", "Oyun varsayılanları"),
                self.tr("What every game gets", "Tüm oyunlar için tercihler"),
            ),
            SettingsTab::Integrations => (
                self.tr("Connections", "Bağlantılar"),
                self.tr("Covers, accounts and Discord", "Kapaklar, hesaplar ve Discord"),
            ),
            SettingsTab::Backups => (
                self.tr("Backups", "Yedekleme"),
                self.tr("Keep your settings safe", "Ayarlarını koru"),
            ),
            SettingsTab::Shortcuts => (
                self.tr("Keyboard shortcuts", "Klavye kısayolları"),
                self.tr("Quick keys on the keyboard", "Klavyeyle hızlı erişim"),
            ),
            SettingsTab::Privacy => (
                self.tr("Privacy and sync", "Gizlilik ve eşitleme"),
                self.tr("Hidden games and devices", "Gizli oyunlar ve cihazlar"),
            ),
            SettingsTab::Clips => (
                self.tr("Game clips", "Oyun klipleri"),
                self.tr("Sound and recording length", "Ses ve kayıt süresi"),
            ),
            SettingsTab::Updates => (
                self.tr("Arkor updates", "Arkor güncellemeleri"),
                self.tr("Version and how often to check", "Sürüm ve denetleme sıklığı"),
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
                Goes::Friends => this.select(Selection::Friends, cx),
                Goes::RequiredTools => this.select(Selection::Required, cx),
                Goes::Emulators => this.select(Selection::Emulators, cx),
                Goes::Stats => this.select(Selection::Stats, cx),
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
        let entries: Vec<(&'static str, Goes, &'static str, &'static str)> = vec![
            (
                "link",
                Goes::Nav(Nav::Shops),
                self.tr("Stores", "Mağazalar"),
                self.tr("Accounts and installing", "Hesaplar ve kurulum"),
            ),
            (
                "download",
                Goes::Nav(Nav::Downloads),
                self.nav_title(Nav::Downloads),
                self.tr("Queue and updates", "Sıra ve güncellemeler"),
            ),
            (
                "clock",
                Goes::Stats,
                self.tr("Play history", "Oyun geçmişi"),
                self.tr("Statistics and notes", "İstatistikler ve notlar"),
            ),
            (
                "sliders-horizontal",
                Goes::Nav(Nav::Bench),
                self.nav_title(Nav::Bench),
                self.tr("Compare the results", "Sonuçları karşılaştır"),
            ),
            (
                "monitor",
                Goes::Nav(Nav::System),
                self.nav_title(Nav::System),
                self.tr("Hardware and storage", "Donanım ve depolama"),
            ),
            (
                "check",
                Goes::RequiredTools,
                self.tr("Required tools", "Gereken araçlar"),
                self.tr("Check what is missing", "Eksikleri kontrol et"),
            ),
            (
                "settings-2",
                Goes::Nav(Nav::Protons),
                self.nav_title(Nav::Protons),
                self.tr("Proton for Windows games", "Windows oyunları için Proton"),
            ),
            (
                "gamepad-2",
                Goes::Emulators,
                self.tr("Emulators", "Emülatörler"),
                self.tr("Old console games", "Eski konsol oyunları"),
            ),
            (
                "heart",
                Goes::Friends,
                self.tr("Friends", "Arkadaşlar"),
                self.tr("Who is online?", "Kimler çevrimiçi?"),
            ),
            (
                "gauge",
                Goes::Nav(Nav::Overlay),
                self.nav_title(Nav::Overlay),
                self.tr("Frame rate and temperatures", "Kare hızı ve sıcaklık"),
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
                    "Manage your games, check your computer or look at your play history.",
                    "Oyunlarını yönet, bilgisayarını kontrol et veya oyun geçmişine bak.",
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
        let icons = [
            "settings-2",
            "monitor",
            "gamepad-2",
            "link",
            "hard-drive",
            "list",
            "folder-open",
            "circle-play",
            "refresh-cw",
        ];
        let mut cards = Vec::new();
        for (ix, tab) in SettingsTab::ALL.into_iter().enumerate() {
            let (title, note) = self.settings_tab_text(tab);
            cards.push(
                self.hub_card(
                    ("settings-card", ix),
                    icons[ix],
                    title,
                    note,
                    Goes::Settings(tab),
                    cx,
                )
                .into_any_element(),
            );
        }
        // Signing in to the stores (their games then show in My games).
        cards.push(
            self.hub_card(
                ("settings-card", cards.len()),
                "store",
                self.tr("Store accounts", "Mağaza hesapları"),
                self.tr("Steam, Epic, GOG and Amazon", "Steam, Epic, GOG ve Amazon"),
                Goes::Nav(Nav::Shops),
                cx,
            )
            .into_any_element(),
        );
        let update = self.app_update.available.is_some();
        div()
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
            ))
            .child(self.hub_grid(cards))
            .when(update, |d| {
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

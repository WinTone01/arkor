//! The areas of a game's settings that have categories (Smoothness, Picture,
//! Compatibility), as in the design: a page of problem cards, a page per category with its
//! settings as rows, and a page per setting.

use arkor_core::library::LibraryGame;
use gpui::prelude::FluentBuilder;
use gpui::*;

use super::Library;
use super::features::{FEATURES, Feature, GROUPS, GameTab, Group, QUICK, download_of};
use super::style::{self, pal};

/// The id of a feature for element ids.
fn fid(id: &str) -> usize {
    id.bytes().fold(7usize, |h, b| h.wrapping_mul(31).wrapping_add(b as usize))
}

impl Library {
    /// The title of an area's page (a longer one than its name on the overview).
    fn area_title(&self, tab: GameTab) -> &'static str {
        match tab {
            GameTab::Smooth => self.tr("Performance and smoothness", "Performans ve akıcılık"),
            _ => tab.name(self),
        }
    }

    fn area_lead(&self, tab: GameTab, game: &str) -> String {
        match tab {
            GameTab::Smooth => self
                .tr(
                    "Raise the FPS, smooth the motion or cut the delay. Change one setting at a time and try it in the game.",
                    "FPS'i artır, hareketi akıcılaştır ya da gecikmeyi azalt. Her seferinde bir ayarı değiştirip oyunda dene.",
                )
                .to_string(),
            GameTab::Runtime => match self.global.language {
                arkor_core::Language::Tr => {
                    format!("{game} sorunsuz açılıyorsa bu seçenekleri değiştirmene gerek yok.")
                }
                _ => format!("If {game} starts fine, there is no need to change these."),
            },
            _ => String::new(),
        }
    }

    /// Whether the window has room for the list of areas beside a game's settings.
    pub(super) fn game_rail_shown(&self) -> bool {
        self.viewport_w >= 1240.
    }

    /// The areas as pills over the page, for windows without room for the list.
    pub(super) fn game_area_pills(&self, entry: &LibraryGame, cx: &mut Context<Self>) -> Div {
        let applicable = self.applicable(entry);
        let areas: Vec<GameTab> = GameTab::ALL
            .into_iter()
            .filter(|t| *t != GameTab::Overview && applicable.iter().any(|f| f.tab == *t))
            .collect();
        let entries = areas
            .iter()
            .map(|t| style::NavEntry::new(t.icon(), t.name(self)))
            .collect();
        let selected = areas.iter().position(|t| *t == self.game_tab);
        style::side_nav("game-area-pills", entries, selected, cx, move |this, i, cx| {
            this.open_game_tab(areas[i], cx)
        })
    }

    /// Every area of the game's settings, the open one with its categories under it: any
    /// setting is a click away, without going back first.
    pub(super) fn game_rail(&self, entry: &LibraryGame, cx: &mut Context<Self>) -> Div {
        let applicable = self.applicable(entry);
        let searching = !self.feature_query.trim().is_empty();
        let mut rail = div().w(px(236.)).flex_none().flex().flex_col().gap(px(2.)).child(
            div()
                .px(px(12.))
                .pb(px(8.))
                .text_xs()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(pal::muted())
                .child(self.tr("Game settings", "Oyun ayarları")),
        );
        for (ix, tab) in GameTab::ALL.into_iter().enumerate() {
            if tab == GameTab::Overview || !applicable.iter().any(|f| f.tab == tab) {
                continue;
            }
            let open = tab == self.game_tab && !searching;
            // One mark: on the category when one is open, on the area otherwise.
            let on = open && self.game_ui.group.is_none();
            let active = applicable
                .iter()
                .filter(|f| f.tab == tab && f.active.is_some_and(|a| a(self)))
                .count();
            rail = rail.child(
                style::rail_item(("game-rail", ix), Some(tab.icon()), tab.name(self), on, false)
                    .when(open && !on, |d| d.text_color(pal::text()))
                    .when(active > 0, |d| {
                        // How many of its settings are on.
                        d.child(
                            div()
                                .flex_none()
                                .text_xs()
                                .text_color(pal::accent_light())
                                .child(active.to_string()),
                        )
                    })
                    .on_click(cx.listener(move |this, _, _, cx| this.open_game_tab(tab, cx))),
            );
            if !open {
                continue;
            }
            for g in groups_of(tab) {
                if !applicable.iter().any(|f| f.group == g.key) {
                    continue;
                }
                let key = g.key;
                rail = rail.child(
                    style::rail_item(
                        ("game-rail-part", fid(key)),
                        None,
                        self.tr(g.card.0, g.card.1),
                        self.game_ui.group == Some(key),
                        true,
                    )
                    .on_click(cx.listener(move |this, _, _, cx| this.open_group(key, cx))),
                );
            }
        }
        // What is switched on for this game, each one a way to its settings.
        let on: Vec<&'static Feature> = applicable
            .iter()
            .copied()
            .filter(|f| f.active.is_some_and(|a| a(self)))
            .collect();
        if !on.is_empty() {
            rail = rail
                .child(div().h(px(1.)).mx(px(12.)).my(px(12.)).bg(pal::border()))
                .child(
                    div()
                        .px(px(12.))
                        .pb(px(6.))
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(pal::muted())
                        .child(self.tr("Switched on", "Açık olanlar")),
                );
            for f in on {
                let (tab, id) = (f.tab, f.id);
                rail = rail.child(
                    style::rail_item(("game-rail-on", fid(id)), Some(f.icon), self.feature_name(f), false, false)
                        .min_h(px(32.))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.open_feature(tab, id);
                            cx.notify();
                        })),
                );
            }
        }
        rail
    }

    /// An area's page: a card per category, named after what is in it.
    pub(super) fn render_area_home(
        &mut self,
        entry: &LibraryGame,
        groups: &[&'static Group],
        cx: &mut Context<Self>,
    ) -> Div {
        let tab = self.game_tab;
        let action = match tab {
            GameTab::Smooth => Some(
                style::icon_label_button("area-action", "monitor", self.tr("Show the frame rate", "Kare hızını göster"), false)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.open_game_tab(GameTab::Hud, cx);
                    }))
                    .into_any_element(),
            ),
            GameTab::Picture if groups.iter().any(|g| g.key == "screen") => Some(
                style::icon_label_button("area-action", "monitor", self.tr("HDR and display", "HDR ve ekran sistemi"), false)
                    .on_click(cx.listener(|this, _, _, cx| this.open_group("screen", cx)))
                    .into_any_element(),
            ),
            _ => None,
        };
        let mut page = div().flex().flex_col().gap(px(24.)).child(style::page_head(
            self.area_title(tab),
            self.area_lead(tab, &entry.name),
            action,
        ));
        if tab == GameTab::Picture
            && groups.iter().any(|g| g.key == "color")
            && let Some(hero) = self.picture_hero(entry, cx)
        {
            page = page.child(hero);
        }
        // Picture: its add-ons are a button under the cards, not a card.
        let cards: Vec<&'static Group> = groups
            .iter()
            .copied()
            .filter(|g| !(tab == GameTab::Picture && g.key == "layers"))
            .collect();
        let cols = if tab == GameTab::Runtime && !(1240. ..1500.).contains(&self.viewport_w) {
            3
        } else {
            2
        };
        let mut cells: Vec<AnyElement> = cards
            .iter()
            .map(|g| {
                let on = FEATURES
                    .iter()
                    .filter(|f| f.group == g.key && f.active.is_some_and(|a| a(self)))
                    .count();
                let key = g.key;
                self.group_card(
                    ("group-card", fid(key)),
                    g.icon,
                    style::hex(g.tint),
                    self.tr(g.card.0, g.card.1),
                    self.tr(g.desc.0, g.desc.1),
                    on,
                    tab,
                )
                .on_click(cx.listener(move |this, _, _, cx| this.open_group(key, cx)))
                .into_any_element()
            })
            .collect();
        if tab == GameTab::Runtime {
            cells.push(
                self.group_card(
                    "group-card-help",
                    "circle-question-mark",
                    style::hex(0x6b5bf2),
                    self.tr("Troubleshooting", "Sorun giderme"),
                    self.tr("Look into the last start", "Son başlatmayı incele"),
                    0,
                    tab,
                )
                .on_click(cx.listener(|this, _, _, cx| this.open_game_tab(GameTab::Help, cx)))
                .into_any_element(),
            );
        }
        page = page.child(grid(cells, cols, tab == GameTab::Picture));
        match tab {
            GameTab::Smooth => {
                let thumb = self.cover_tile(&entry.id.to_string(), &entry.name, 32., 48.);
                let source = self.kind_label(entry);
                page = page.child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(14.))
                        .px(px(16.))
                        .py(px(12.))
                        .rounded(px(12.))
                        .bg(pal::raised())
                        .child(thumb)
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .flex()
                                .flex_col()
                                .gap(px(2.))
                                .child(
                                    div()
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(pal::text())
                                        .child(format!("{}  ·  {source}", entry.name)),
                                )
                                .child(div().text_sm().text_color(pal::muted()).child(self.tr(
                                    "Changes are saved for this game only.",
                                    "Değişiklikler yalnızca bu oyun için kaydedilir.",
                                ))),
                        )
                        .child(
                            div()
                                .id("area-all")
                                .flex()
                                .items_center()
                                .gap_2()
                                .text_sm()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(pal::accent_light())
                                .cursor_pointer()
                                .hover(|s| s.opacity(0.8))
                                .child(self.tr("Which settings can I see?", "Hangi ayarları görebilirim?"))
                                .child(style::icon("circle-question-mark", 16., pal::accent_light()))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.game_ui.show_all = true;
                                    cx.notify();
                                })),
                        ),
                );
            }
            GameTab::Picture => {
                let only = match self.global.language {
                    arkor_core::Language::Tr => {
                        format!("Bu ayarlar yalnızca {} için geçerli.", entry.name)
                    }
                    _ => format!("These settings apply to {} only.", entry.name),
                };
                page = page.child(
                    div()
                        .flex()
                        .items_center()
                        .gap_4()
                        .child(div().flex_1().text_sm().text_color(pal::muted()).child(only))
                        .when(groups.iter().any(|g| g.key == "layers"), |d| {
                            d.child(
                                style::icon_label_button(
                                    "area-layers",
                                    "plus",
                                    self.tr("Other Vulkan layers", "Diğer Vulkan katmanları"),
                                    false,
                                )
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.open_group("layers", cx)
                                })),
                            )
                        }),
                );
            }
            GameTab::Runtime => {
                let steam = matches!(entry.kind, arkor_core::library::GameKind::Steam { .. });
                page = page.child(style::note(
                    self.tr("Depends on the game", "Oyuna göre değişir"),
                    if steam {
                        self.tr(
                            "Steam manages its own compatibility settings. For other games Arkor can offer different tools.",
                            "Steam kendi uyumluluk ayarlarını yönetir. Diğer oyunlarda Arkor farklı araçlar sunabilir.",
                        )
                    } else {
                        self.tr(
                            "What is offered here depends on how the game runs. Steam games keep some of these in Steam.",
                            "Burada sunulanlar oyunun nasıl çalıştığına göre değişir. Steam oyunlarında bazıları Steam'de kalır.",
                        )
                    },
                ));
            }
            _ => {}
        }
        if self.game_ui.show_all {
            page = page.child(self.all_settings_card(groups, cx));
        }
        page
    }

    /// Picture: an example of what a setting does, on the game's own picture (the right
    /// half drawn lighter, as with the shadows lifted).
    pub(super) fn picture_hero(&mut self, entry: &LibraryGame, cx: &mut Context<Self>) -> Option<Div> {
        let (path, size) = self.game_picture(entry, cx)?;
        let label = |text: &'static str| {
            div()
                .px(px(8.))
                .py(px(3.))
                .rounded(px(6.))
                .bg(gpui::black().opacity(0.6))
                .text_xs()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(gpui::white())
                .child(text)
        };
        let image = div()
            .relative()
            .w(px(384.))
            .h(px(208.))
            .flex_none()
            .rounded(px(12.))
            .overflow_hidden()
            .bg(gpui::black())
            .child(
                div()
                    .absolute()
                    .inset_0()
                    .child(super::cover_art::backdrop(path, size, 12.).size_full()),
            )
            .child(
                div()
                    .absolute()
                    .top_0()
                    .bottom_0()
                    .left(px(192.))
                    .right_0()
                    .bg(gpui::white().opacity(0.22)),
            )
            .child(
                div()
                    .absolute()
                    .top_0()
                    .bottom_0()
                    .left(px(191.))
                    .w(px(2.))
                    .bg(gpui::white()),
            )
            .child(
                div()
                    .absolute()
                    .left(px(10.))
                    .bottom(px(10.))
                    .child(label(self.tr("Original", "Orijinal"))),
            )
            .child(
                div()
                    .absolute()
                    .right(px(10.))
                    .bottom(px(10.))
                    .child(label(self.tr("Shadows lifted", "Gölgeler açık"))),
            );
        Some(
            style::card()
                .flex()
                .items_center()
                .gap(px(24.))
                .p(px(16.))
                .child(image)
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .items_start()
                        .gap(px(12.))
                        .child(style::tag(
                            self.tr("Example comparison", "Örnek karşılaştırma"),
                            pal::accent_light(),
                        ))
                        .child(
                            div()
                                .text_size(px(20.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(pal::text())
                                .child(self.tr(
                                    "Can't make out details in the dark?",
                                    "Karanlıkta ayrıntıları seçemiyor musun?",
                                )),
                        )
                        .child(div().text_sm().text_color(pal::muted()).child(self.tr(
                            "Lifting the shadows can bring out details in dark areas. The left and the right are the same scene.",
                            "Gölgeleri aydınlatarak karanlık bölgelerdeki ayrıntıları belirginleştirebilirsin. Soldaki ve sağdaki görüntü aynı sahneye ait.",
                        )))
                        .child(
                            style::icon_label_button(
                                "hero-light",
                                "sliders-horizontal",
                                self.tr("Adjust the light", "Işığı ayarla"),
                                true,
                            )
                            .on_click(cx.listener(|this, _, _, cx| this.open_group("color", cx))),
                        ),
                ),
        )
    }

    /// Every setting of the area by name: the answer to "which settings can I see?".
    fn all_settings_card(&mut self, groups: &[&'static Group], cx: &mut Context<Self>) -> Div {
        let mut rows = Vec::new();
        for g in groups {
            for f in FEATURES.iter().filter(|f| f.group == g.key) {
                let applies = self.entry().cloned().is_some_and(|e| (f.applies)(self, &e));
                if !applies {
                    continue;
                }
                let id = f.id;
                rows.push(
                    style::row(
                        self.feature_name(f),
                        self.tr(g.name.0, g.name.1),
                        Some(
                            style::go_button(("all-open", fid(id)), self.tr("Open", "Aç"))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.open_feature_page(id, cx)
                                }))
                                .into_any_element(),
                        ),
                    )
                    .into_any_element(),
                );
            }
        }
        style::rows_card(
            Some(self.tr("Every setting here", "Buradaki tüm ayarlar").into()),
            rows,
        )
    }

    pub(super) fn group_card(
        &self,
        id: impl Into<ElementId>,
        icon: &str,
        tint: Hsla,
        title: &'static str,
        desc: &'static str,
        on: usize,
        tab: GameTab,
    ) -> Stateful<Div> {
        let on_tag = (on > 0)
            .then(|| style::tag(format!("{on} {}", self.tr("on", "açık")), pal::accent_light()));
        let card = style::card()
            .id(id)
            .size_full()
            .cursor_pointer()
            .hover(|s| s.border_color(pal::accent().opacity(0.5)));
        if tab == GameTab::Picture {
            // Wide: the icon, the words, the arrow in one line.
            return card
                .flex()
                .items_center()
                .gap(px(18.))
                .px(px(22.))
                .py(px(20.))
                .child(style::icon_tile(icon, 44., tint))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .gap(px(6.))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap_2()
                                .child(
                                    div()
                                        .text_lg()
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(pal::text())
                                        .child(title),
                                )
                                .children(on_tag),
                        )
                        .child(div().text_sm().text_color(pal::muted()).child(desc)),
                )
                .child(style::icon("chevron-right", 18., pal::muted()));
        }
        let big = tab == GameTab::Smooth;
        card.flex()
            .flex_col()
            .gap(px(if big { 10. } else { 8. }))
            .px(px(22.))
            .py(px(20.))
            .when(big, |d| d.min_h(px(182.)))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .mb(px(if big { 14. } else { 10. }))
                    .child(style::icon_tile(icon, if big { 40. } else { 32. }, tint))
                    .child(style::icon("chevron-right", 18., pal::muted())),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(
                        div()
                            .text_size(px(if big { 20. } else { 17. }))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(pal::text())
                            .child(title),
                    )
                    .children(on_tag),
            )
            .child(div().text_sm().text_color(pal::muted()).child(desc))
    }

    pub(super) fn open_group(&mut self, key: &'static str, cx: &mut Context<Self>) {
        self.game_ui.group = Some(key);
        self.game_ui.feature = None;
        self.game_ui.show_all = false;
        cx.notify();
    }

    pub(super) fn open_feature_page(&mut self, id: &'static str, cx: &mut Context<Self>) {
        if let Some(f) = FEATURES.iter().find(|f| f.id == id) {
            self.game_tab = f.tab;
            self.game_ui.group = (!f.group.is_empty()).then_some(f.group);
        }
        self.game_ui.feature = Some(id);
        self.game_ui.show_all = false;
        self.feature_query.clear();
        self.fields.inputs.remove("feature-search");
        cx.notify();
    }

    /// A category's page: its settings as rows (switches where one switch is enough, a
    /// button to the setting's own page otherwise), then a note.
    pub(super) fn render_group_page(
        &mut self,
        g: &'static Group,
        features: Vec<&'static Feature>,
        cx: &mut Context<Self>,
    ) -> Div {
        let mut page = div().flex().flex_col().gap(px(24.)).child(style::page_head(
            self.tr(g.name.0, g.name.1),
            self.tr(g.lead.0, g.lead.1),
            None,
        ));
        let (switches, tools): (Vec<_>, Vec<_>) =
            features.into_iter().partition(|f| f.id.starts_with("tweaks-"));
        if !tools.is_empty() {
            let rows: Vec<AnyElement> = tools
                .into_iter()
                .map(|f| self.feature_row(f, cx))
                .collect();
            page = page.child(style::rows_card(None, rows));
        }
        for f in switches {
            page = page.child(self.tweak_card(f, cx));
        }
        if let Some((te, tt, xe, xt)) = g.note {
            page = page.child(style::note(self.tr(te, tt), self.tr(xe, xt)));
        }
        page
    }

    /// A row for a setting on its category's page.
    pub(super) fn feature_row(&mut self, f: &'static Feature, cx: &mut Context<Self>) -> AnyElement {
        let id = f.id;
        let download = download_of(id)
            .filter(|(ready, _)| !ready(self))
            .map(|(_, start)| start);
        let mut right = div().flex().flex_none().items_center().gap_3();
        if let Some(start) = download {
            let running = arkor_launch::progress::running(id);
            let busy = running || arkor_launch::downloads::pending(id);
            right = right.child(
                style::button(
                    ("row-download", fid(id)),
                    if running {
                        self.tr("Downloading…", "İndiriliyor…")
                    } else if busy {
                        self.tr("In queue", "Sırada")
                    } else {
                        self.tr("Download", "İndir")
                    },
                    !busy,
                )
                .child(style::icon(
                    "download",
                    13.,
                    if busy { pal::muted() } else { pal::on_accent() },
                ))
                .on_click(cx.listener(move |this, _, _, cx| {
                    if !arkor_launch::progress::running(id) && !arkor_launch::downloads::pending(id) {
                        start(this, cx);
                    }
                })),
            );
        } else {
            if let Some((_, _, toggle)) = QUICK.iter().find(|(_, fid, _)| *fid == id) {
                let toggle = *toggle;
                let on = f.active.is_some_and(|a| a(self));
                right = right.child(
                    div()
                        .id(("row-switch", fid(id)))
                        .cursor_pointer()
                        .child(super::widgets::switch(on))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            toggle(this);
                            this.save();
                            cx.notify();
                        })),
                );
            } else if let Some(active) = f.active {
                right = right.child(if active(self) {
                    style::tag(self.tr("On", "Açık"), pal::accent_light())
                } else {
                    style::tag(self.tr("Off", "Kapalı"), pal::faint())
                });
            }
            right = right.child(
                style::go_button(("row-open", fid(id)), self.tr("Set up", "Ayarla"))
                    .on_click(cx.listener(move |this, _, _, cx| this.open_feature_page(id, cx))),
            );
        }
        style::row(
            self.feature_name(f),
            self.tr(f.desc.0, f.desc.1),
            Some(right.into_any_element()),
        )
        .into_any_element()
    }

    /// A "tweaks" feature's switches as rows in a card of their own.
    fn tweak_card(&mut self, f: &'static Feature, cx: &mut Context<Self>) -> Div {
        let Some(c) = tweak_category(f.id) else {
            return div();
        };
        let lang_tr = self.global.language == arkor_core::Language::Tr;
        let rows: Vec<AnyElement> = self
            .tweaks_of(c)
            .into_iter()
            .map(|tw| {
                let on = self.profile.tweaks.contains(tw.id);
                let (label, help) = if lang_tr {
                    (tw.label_tr, tw.help_tr)
                } else {
                    (tw.label_en, tw.help_en)
                };
                let tid = tw.id;
                let right = div()
                    .id(("tweak-switch", fid(tid)))
                    .flex()
                    .items_center()
                    .gap_3()
                    .cursor_pointer()
                    .children(tw.needs.map(|n| {
                        style::tag(
                            format!("{} {n}", self.tr("needs", "gerekir:")),
                            pal::accent_light(),
                        )
                    }))
                    .child(super::widgets::switch(on))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if !this.profile.tweaks.remove(tid) {
                            this.profile.tweaks.insert(tid.to_string());
                        }
                        this.save();
                        cx.notify();
                    }));
                style::row(label, help, Some(right.into_any_element())).into_any_element()
            })
            .collect();
        let title = match c {
            arkor_core::tweaks::Category::Upscaling => {
                self.tr("Options the game offers", "Oyunun sunduğu seçenekler")
            }
            _ => self.feature_name(f),
        };
        style::rows_card(Some(title.into()), rows)
    }

    /// A setting's own page: its name and what it does, then its card.
    pub(super) fn render_feature_page(&mut self, f: &'static Feature, cx: &mut Context<Self>) -> Div {
        let page = div().flex().flex_col().gap(px(24.)).child(style::page_head(
            self.feature_name(f),
            self.tr(f.desc.0, f.desc.1),
            None,
        ));
        if f.id.starts_with("tweaks-") {
            return page.child(self.tweak_card(f, cx));
        }
        let needs_download = download_of(f.id).is_some_and(|(ready, _)| !ready(self));
        if needs_download {
            return page.child(style::rows_card(None, vec![self.feature_row(f, cx)]));
        }
        super::widgets::untitled_next(true);
        let card = (f.render)(self, cx);
        super::widgets::untitled_next(false);
        page.children(card)
    }
}

impl Library {
    /// Areas without categories but with several settings (Game and files, Launch): the
    /// settings as rows, each opening its own page.
    pub(super) fn render_area_rows(
        &mut self,
        entry: &LibraryGame,
        features: Vec<&'static Feature>,
        cx: &mut Context<Self>,
    ) -> Div {
        let tab = self.game_tab;
        let lead = match tab {
            GameTab::Game => format!("{}  ·  {}", entry.name, self.kind_label(entry)),
            GameTab::Launch => self
                .tr(
                    "For a normal start you can leave these empty.",
                    "Normal açılış için bu alanları boş bırakabilirsin.",
                )
                .to_string(),
            _ => String::new(),
        };
        let mut page = div()
            .flex()
            .flex_col()
            .gap(px(24.))
            .child(style::page_head(tab.name(self), lead, None));
        if tab == GameTab::Game {
            let cover = self.cover_tile(&entry.id.to_string(), &entry.name, 120., 160.);
            let name = self.game_name_field(cx);
            let category = self.game_category_field(cx);
            let label = |t: &'static str| {
                div()
                    .text_sm()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(pal::text())
                    .child(t)
            };
            page = page.child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(24.))
                    .child(cover)
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap(px(8.))
                            .child(label(self.tr("Game name", "Oyun adı")))
                            .child(name)
                            .child(div().h(px(6.)))
                            .child(label(self.tr("Category", "Kategori")))
                            .child(category),
                    ),
            );
        }
        let mut rows: Vec<AnyElement> = Vec::new();
        for f in features {
            if f.id == "details" {
                // Name and category are above; its page has the cover and copy/delete.
                rows.push(
                    style::row(
                        self.tr("Cover", "Kapak"),
                        self.tr(
                            "Pick one from the computer or SteamGridDB; copy or delete the game.",
                            "Bilgisayardan veya SteamGridDB üzerinden seç; oyunu kopyala ya da sil.",
                        ),
                        Some(
                            style::go_button("row-cover", self.tr("Change", "Değiştir"))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.open_feature_page("details", cx)
                                }))
                                .into_any_element(),
                        ),
                    )
                    .into_any_element(),
                );
                continue;
            }
            rows.push(self.feature_row(f, cx));
        }
        if tab == GameTab::Game {
            let hidden = entry.hidden;
            rows.push(
                style::row(
                    self.tr("Hide in the library", "Kütüphanede gizle"),
                    self.tr(
                        "You can find it again with the hidden games filter (Ctrl+H).",
                        "Gizli oyunlar filtresiyle tekrar bulabilirsin (Ctrl+H).",
                    ),
                    Some(
                        div()
                            .id("row-hide")
                            .cursor_pointer()
                            .child(super::widgets::switch(hidden))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.edit_entry(|g| g.hidden = !g.hidden);
                                this.apply_filter();
                                cx.notify();
                            }))
                            .into_any_element(),
                    ),
                )
                .into_any_element(),
            );
        }
        page.child(style::rows_card(None, rows))
    }
}

/// The tweak category a "tweaks-…" feature shows.
pub(super) fn tweak_category(id: &str) -> Option<arkor_core::tweaks::Category> {
    use arkor_core::tweaks::Category::*;
    Some(match id {
        "tweaks-upscaling" => Upscaling,
        "tweaks-framegen" => FrameGen,
        "tweaks-latency" => Latency,
        "tweaks-stutter" => Stutter,
        "tweaks-display" => Display,
        "tweaks-fixes" => Fixes,
        "tweaks-gpu" => Gpu,
        "tweaks-input" => Input,
        "tweaks-sharing" => Sharing,
        _ => return None,
    })
}

/// Cards in rows of `cols`, each the same width; a short last row keeps the widths.
fn grid(cells: Vec<AnyElement>, cols: usize, _wide: bool) -> Div {
    let mut out = div().flex().flex_col().gap(px(16.));
    let mut cells = cells.into_iter().peekable();
    while cells.peek().is_some() {
        let mut row = div().flex().gap(px(16.));
        for _ in 0..cols {
            let cell = div().flex_1().flex_basis(px(0.)).min_w_0().flex();
            row = row.child(match cells.next() {
                Some(c) => cell.child(c),
                None => cell,
            });
        }
        out = out.child(row);
    }
    out
}

/// Every category of an area, in order.
pub(super) fn groups_of(tab: GameTab) -> impl Iterator<Item = &'static Group> {
    GROUPS.iter().filter(move |g| g.tab == tab)
}

//! One game owned in several stores (GOG and Epic, say): the extra entries are linked to
//! one shown entry as its copies (`LibraryGame::copy_of`), kept out of the lists, and can be
//! played, made the shown one or separated again from the game page. The library page
//! offers to link entries that look like the same game.

use gpui::{Context, Div, div, prelude::*};

use super::style::{self, pal};
use super::{Library, widgets};

impl Library {
    /// Where an entry came from, in a word or two ("Epic Games", "Battle.net", "GOG").
    pub(super) fn source_label(&self, id: &str) -> String {
        let Some(g) = self.library.get(id) else {
            return String::new();
        };
        if let Some(origin) = g
            .origin
            .as_deref()
            .and_then(|o| o.parse::<arkor_core::GameId>().ok())
        {
            let name = self.store_name(&origin);
            if !name.is_empty() {
                return name;
            }
        }
        self.kind_label(g).to_string()
    }

    /// Whether the game page has something to say about copies.
    pub(super) fn has_copies(&self, id: &str) -> bool {
        let Some(g) = self.library.get(id) else {
            return false;
        };
        g.copy_of.is_some()
            || !self.library.copies_of(id).is_empty()
            || self
                .library
                .same_games()
                .iter()
                .any(|grp| grp.iter().any(|i| i == id))
    }

    fn edit_copies(
        &mut self,
        cx: &mut Context<Self>,
        f: impl FnOnce(&mut arkor_core::library::Library) -> anyhow::Result<()>,
    ) {
        let result = f(&mut self.library);
        self.report(result);
        self.save_library();
        self.apply_filter();
        cx.notify();
    }

    /// Links every group of entries that look like the same game; the most played of each
    /// stays shown.
    pub(super) fn link_all_copies(&mut self, cx: &mut Context<Self>) {
        let groups = self.copy_groups();
        self.remember(format!(
            "{} {}",
            groups.len(),
            self.tr(
                "games joined with their copies",
                "oyun kopyalarıyla birleştirildi"
            )
        ));
        for group in groups {
            let main = group
                .iter()
                .max_by_key(|id| {
                    self.playtime(&arkor_core::GameId::new(
                        arkor_core::Store::Local,
                        id.as_str(),
                    ))
                    .0
                })
                .cloned()
                .unwrap_or_default();
            for other in group.iter().filter(|i| **i != main) {
                let _ = self.library.link_copy(&main, other);
            }
        }
        self.save_library();
        self.apply_filter();
        cx.notify();
    }

    /// The library page's offer to link same games, when there are any.
    /// Groups of same-looking entries the user did not call different games.
    fn copy_groups(&self) -> Vec<Vec<String>> {
        self.library
            .same_games()
            .into_iter()
            .filter(|g| {
                let key = self
                    .library
                    .get(&g[0])
                    .map(|e| arkor_core::library::title_key(&e.name))
                    .unwrap_or_default();
                !self.global.not_copies.contains(&key)
            })
            .collect()
    }

    pub(super) fn render_copies_offer(&mut self, cx: &mut Context<Self>) -> Option<Div> {
        let n = self.copy_groups().len();
        (n > 0).then(|| {
            style::card()
                .p_4()
                .flex()
                .items_center()
                .gap_3()
                .child(style::icon("copy", 18., pal::accent_light()))
                .child(
                    div()
                        .flex_1()
                        .flex()
                        .flex_col()
                        .child(div().font_weight(gpui::FontWeight::MEDIUM).child(format!(
                            "{n} {}",
                            self.tr(
                                "games are in the library more than once",
                                "oyun kütüphanede birden fazla kez var"
                            )
                        )))
                        .child(div().text_sm().text_color(pal::muted()).child(self.tr(
                            "The same game from different stores. Join them into one card; each copy can still be played from the game's page.",
                            "Farklı mağazalardan aynı oyun. Tek kartta birleştir; her kopya yine oyunun sayfasından oynanabilir.",
                        ))),
                )
                .child(
                    widgets::chip("copies-not", self.tr("They are different games", "Farklı oyunlar"), false)
                        .on_click(cx.listener(|this, _, _, cx| {
                            for g in this.copy_groups() {
                                if let Some(e) = this.library.get(&g[0]) {
                                    let key = arkor_core::library::title_key(&e.name);
                                    this.global.not_copies.push(key);
                                }
                            }
                            let r = this.global.save();
                            this.report(r);
                            cx.notify();
                        })),
                )
                .child(
                    widgets::primary_button("copies-link-all", self.tr("Join them", "Birleştir"))
                        .on_click(cx.listener(|this, _, _, cx| this.link_all_copies(cx))),
                )
        })
    }

    /// The game page's card: the copies of this game, or what it is a copy of.
    pub(super) fn render_copies(&mut self, cx: &mut Context<Self>) -> Option<Div> {
        let entry = self.entry()?.clone();
        let id = entry.id.clone();
        let mut rows: Vec<gpui::AnyElement> = Vec::new();
        let small = |id: (&'static str, usize), label: &'static str| {
            style::button(id, label, false)
        };
        if let Some(main) = entry.copy_of.clone() {
            let main_name = self
                .library
                .get(&main)
                .map(|g| g.name.clone())
                .unwrap_or_default();
            let (m1, m2) = (id.clone(), id.clone());
            rows.push(
                style::row(
                    format!("{} · {}", self.source_label(&main), main_name),
                    self.tr("This game is a copy of it.", "Bu oyun onun bir kopyası."),
                    Some(
                        div()
                            .flex()
                            .gap_2()
                            .child(
                                small(("copy-main", 0), self.tr("Show this one instead", "Bunun yerine bunu göster"))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        let id = m1.clone();
                                        this.edit_copies(cx, |l| l.make_main(&id))
                                    })),
                            )
                            .child(
                                small(("copy-split", 0), self.tr("Make it a game of its own", "Ayrı bir oyun yap"))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        let id = m2.clone();
                                        this.edit_copies(cx, |l| {
                                            l.unlink_copy(&id);
                                            Ok(())
                                        })
                                    })),
                            )
                            .into_any_element(),
                    ),
                )
                .into_any_element(),
            );
        } else {
            rows.push(
                style::row(
                    self.source_label(&id),
                    self.tr("This copy is shown and played now.", "Şu anda bu kopya gösteriliyor."),
                    Some(style::tag(self.tr("Default", "Varsayılan"), pal::accent()).into_any_element()),
                )
                .into_any_element(),
            );
            let copies: Vec<(String, String)> = self
                .library
                .copies_of(&id)
                .iter()
                .map(|g| (g.id.clone(), g.name.clone()))
                .collect();
            for (ix, (cid, name)) in copies.into_iter().enumerate() {
                let (c1, c2, c3) = (cid.clone(), cid.clone(), cid.clone());
                rows.push(widgets::divider().into_any_element());
                rows.push(
                    style::row(
                        self.source_label(&cid),
                        format!("{name} · {}", self.tr("another copy", "başka bir kopya")),
                        Some(
                            div()
                                .flex()
                                .gap_2()
                                .child(
                                    small(("copy-split", ix), self.tr("Separate", "Ayır")).on_click(
                                        cx.listener(move |this, _, _, cx| {
                                            let id = c3.clone();
                                            this.edit_copies(cx, |l| {
                                                l.unlink_copy(&id);
                                                Ok(())
                                            })
                                        }),
                                    ),
                                )
                                .child(
                                    small(("copy-use", ix), self.tr("Show this one", "Bunu göster"))
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            let id = c2.clone();
                                            this.edit_copies(cx, |l| l.make_main(&id));
                                            let gid = arkor_core::GameId::new(
                                                arkor_core::Store::Local,
                                                c2.as_str(),
                                            );
                                            this.select_game(&gid, cx);
                                        })),
                                )
                                .child(
                                    style::go_button(("copy-play", ix), self.tr("Play this copy", "Bu kopyayı oyna"))
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            let gid = arkor_core::GameId::new(
                                                arkor_core::Store::Local,
                                                c1.as_str(),
                                            );
                                            this.select_game(&gid, cx);
                                            this.play(cx);
                                        })),
                                )
                                .into_any_element(),
                        ),
                    )
                    .into_any_element(),
                );
            }
            // Entries that look like the same game and are not linked yet.
            let same: Vec<String> = self
                .library
                .same_games()
                .into_iter()
                .find(|g| g.contains(&id))
                .unwrap_or_default()
                .into_iter()
                .filter(|o| *o != id)
                .collect();
            for (ix, other) in same.into_iter().enumerate() {
                let name = self
                    .library
                    .get(&other)
                    .map(|g| g.name.clone())
                    .unwrap_or_default();
                let (main, o) = (id.clone(), other.clone());
                rows.push(widgets::divider().into_any_element());
                rows.push(
                    style::row(
                        self.source_label(&other),
                        format!(
                            "{} {name}",
                            self.tr("Looks like the same game:", "Aynı oyun gibi görünüyor:")
                        ),
                        Some(
                            style::go_button(("copy-link", ix), self.tr("Join as a copy", "Kopya olarak birleştir"))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    let (m, c) = (main.clone(), o.clone());
                                    this.edit_copies(cx, |l| l.link_copy(&m, &c))
                                }))
                                .into_any_element(),
                        ),
                    )
                    .into_any_element(),
                );
            }
        }
        Some(
            widgets::section(self.tr("Copies in other stores", "Diğer mağazalardaki kopyalar"))
                .children(rows)
                .child(div().text_xs().text_color(pal::muted()).child(self.tr(
                    "The same game owned in several stores shows as one card. Play starts the default copy.",
                    "Birkaç mağazada sahip olunan aynı oyun tek kart olarak görünür. Oyna, varsayılan kopyayı açar.",
                ))),
        )
    }
}

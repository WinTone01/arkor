//! Settings → Game defaults (after Heroic's "Game Defaults"): the Proton for games left on
//! "Automatic", what new games start with, the prefix folder, shared environment and
//! updates. Also the Proton picker and tweak list that the game page uses too.

use std::collections::BTreeSet;

use arkor_core::profile::UpdateInterval;
use arkor_launch::components::Latest;
use gpui::prelude::FluentBuilder;
use gpui::{AnyElement, Context, Div, div, prelude::*, px};

use super::style::{self, pal};
use super::widgets::theme::*;
use super::{Library, widgets};

impl Library {
    /// Automatic, the always-newest builds, then the installed ones. `set` stores the pick.
    pub(super) fn proton_picker(
        &self,
        id: &'static str,
        current: Option<&str>,
        auto_label: impl Into<gpui::SharedString>,
        cx: &mut Context<Self>,
        set: fn(&mut Self, Option<String>, &mut Context<Self>),
    ) -> Div {
        let chosen_latest = current.and_then(Latest::from_value);
        let mut first = div().flex().flex_wrap().gap_2().child(
            widgets::chip((id, 0usize), auto_label.into(), current.is_none())
                .on_click(cx.listener(move |this, _, _, cx| set(this, None, cx))),
        );
        for (ix, l) in Latest::ALL.into_iter().enumerate() {
            let name = l.dir_name();
            first = first.child(
                widgets::chip((id, 1 + ix), name, chosen_latest == Some(l)).on_click(
                    cx.listener(move |this, _, _, cx| set(this, Some(name.to_string()), cx)),
                ),
            );
        }
        let mut installed = div().flex().flex_wrap().gap_2();
        let mut any = false;
        for (ix, (name, _)) in self.tools.protons.iter().enumerate() {
            if Latest::from_value(name).is_some() {
                continue;
            }
            any = true;
            let value = name.clone();
            installed = installed.child(
                widgets::chip((id, 10 + ix), name.clone(), current == Some(name.as_str()))
                    .on_click(
                        cx.listener(move |this, _, _, cx| set(this, Some(value.clone()), cx)),
                    ),
            );
        }
        div()
            .flex()
            .flex_col()
            .gap_2()
            .child(widgets::subheading(
                self.tr("Always up to date", "Her zaman güncel"),
            ))
            .child(first)
            .when(any, |d| {
                d.child(div().h(px(4.)))
                    .child(widgets::subheading(self.tr("Installed", "Kurulu")))
                    .child(installed)
            })
    }

    /// A switch as a line: its box, its name (and the Proton or driver it needs) and a
    /// sentence on what it does.
    pub(super) fn tweak_row(
        &self,
        id: impl Into<gpui::ElementId>,
        tw: &'static arkor_core::tweaks::Tweak,
        on: bool,
    ) -> gpui::Stateful<Div> {
        use super::style::{self, pal};
        let lang_tr = self.global.language == arkor_core::Language::Tr;
        let (label, help) = if lang_tr {
            (tw.label_tr, tw.help_tr)
        } else {
            (tw.label_en, tw.help_en)
        };
        div()
            .id(id)
            .flex()
            .items_start()
            .gap_3()
            .px_3()
            .py_2p5()
            .rounded(px(10.))
            .cursor_pointer()
            .when(on, |d| d.bg(pal::accent().opacity(0.08)))
            .hover(|s| s.bg(ROW_HOVER()))
            .child(div().pt(px(2.)).child(widgets::checkbox(on)))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap_0p5()
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .items_center()
                            .gap_2()
                            .child(
                                div()
                                    .text_sm()
                                    .font_weight(gpui::FontWeight::MEDIUM)
                                    .text_color(if on { TEXT() } else { pal::text_soft() })
                                    .child(label),
                            )
                            .children(tw.needs.map(|n| {
                                style::tag(
                                    format!("{} {n}", self.tr("needs", "gerekir:")),
                                    pal::faint(),
                                )
                            })),
                    )
                    .child(div().text_xs().text_color(pal::muted()).child(help)),
            )
    }

    /// Every tweak, grouped by what it is for.
    pub(super) fn tweak_list(
        &self,
        id: &'static str,
        selected: &BTreeSet<String>,
        cx: &mut Context<Self>,
        toggle: fn(&mut Self, &'static str, &mut Context<Self>),
    ) -> Div {
        use arkor_core::tweaks::{Category, TWEAKS};
        let mut list = div().flex().flex_col().gap_1();
        for (ci, c) in Category::ALL.into_iter().enumerate() {
            let tweaks: Vec<(usize, &'static arkor_core::tweaks::Tweak)> = TWEAKS
                .iter()
                .enumerate()
                .filter(|(_, t)| self.tweaks_of(c).iter().any(|o| o.id == t.id))
                .collect();
            if tweaks.is_empty() {
                continue;
            }
            let on = tweaks
                .iter()
                .filter(|(_, t)| selected.contains(t.id))
                .count();
            if ci > 0 {
                list = list.child(widgets::divider());
            }
            let (en, tr) = c.name();
            let open = self.game_ui.expanded.get(en).copied().unwrap_or(false);
            let n = tweaks.len();
            list = list.child(
                div()
                    .id((gpui::SharedString::from(format!("{id}-group")), ci))
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .h(px(44.))
                    .px(px(8.))
                    .rounded(px(10.))
                    .cursor_pointer()
                    .hover(|s| s.bg(ROW_HOVER()))
                    .child(super::style::icon(
                        if open { "chevron-down" } else { "chevron-right" },
                        16.,
                        super::style::pal::muted(),
                    ))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .font_weight(gpui::FontWeight::MEDIUM)
                            .child(self.tr(en, tr)),
                    )
                    .child(if on > 0 {
                        super::style::tag(
                            format!("{on} {}", self.tr("on", "açık")),
                            super::style::pal::accent(),
                        )
                    } else {
                        widgets::label(format!("{n} {}", self.tr("settings", "ayar")))
                    })
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.game_ui.expanded.insert(en, !open);
                        cx.notify();
                    })),
            );
            if !open {
                continue;
            }
            for (ix, tw) in tweaks {
                let tid = tw.id;
                list = list.child(
                    self.tweak_row((id, ix), tw, selected.contains(tid))
                        .on_click(cx.listener(move |this, _, _, cx| toggle(this, tid, cx))),
                );
            }
        }
        list
    }

    fn edit_defaults(
        &mut self,
        cx: &mut Context<Self>,
        f: impl FnOnce(&mut arkor_core::profile::GameDefaults),
    ) {
        f(&mut self.global.defaults);
        let saved = self.global.save();
        self.report(saved);
        cx.notify();
    }

    /// Copies the defaults into every game's profile.
    fn apply_defaults_to_all(&mut self, cx: &mut Context<Self>) {
        let defaults = self.global.defaults.clone();
        let mut failed = None;
        for game in &self.library.games {
            let id = game.game_id();
            let mut profile = arkor_core::Profile::load(&id).unwrap_or_default();
            defaults.apply_to(&mut profile);
            if let Err(e) = profile.save(&id) {
                failed = Some(e);
            }
        }
        self.game_ui.confirm_apply_all = false;
        self.report(failed.map_or(Ok(()), Err));
        cx.notify();
    }

    pub(super) fn render_defaults(&mut self, cx: &mut Context<Self>) -> Div {
        let d = self.global.defaults.clone();
        let switch = |id: &'static str,
                      on: bool,
                      cx: &mut Context<Self>,
                      f: fn(&mut arkor_core::profile::GameDefaults)| {
            widgets::switch(on)
                .id(id)
                .cursor_pointer()
                .on_click(cx.listener(move |this, _, _, cx| this.edit_defaults(cx, f)))
        };
        let launch_options = self.field(
            "default-launch-options",
            |this| this.global.defaults.launch_options.clone(),
            "VAR=1 %command% -dx12",
            cx,
            |this, text| {
                this.global.defaults.launch_options = text.to_string();
                let saved = this.global.save();
                this.report(saved);
            },
        );
        let env = self.env_editor(super::global_page::EnvScope::Global, cx);
        let prefixes = self.global.prefixes_dir();
        let custom_prefixes = self.global.prefixes_dir.is_some();

        let compat = widgets::section(self.tr("Proton and Wine", "Proton ve Wine"))
            .child(widgets::setting_row(
                self.tr("Default Proton", "Varsayılan Proton"),
                self.tr(
                    "For every game whose Proton is “Automatic” and whose launcher didn't pick one.",
                    "Proton'u “Otomatik” olan ve başlatıcısının seçmediği her oyun için.",
                ),
                div(),
            ))
            .child(self.proton_picker(
                "default-proton",
                d.proton.as_deref(),
                self.tr("Pick automatically", "Otomatik seç"),
                cx,
                |this, value, cx| this.edit_defaults(cx, |d| d.proton = value),
            ))
            .child(widgets::divider())
            .child(widgets::setting_row(
                self.tr("Prefix folder", "Prefix klasörü"),
                format!(
                    "{} {}",
                    self.tr("Each new Windows game gets its own prefix in:", "Her yeni Windows oyunu kendi prefix'ini şurada alır:"),
                    prefixes.display()
                ),
                div()
                    .flex()
                    .gap_2()
                    .child(
                        style::button("prefixes-choose", self.tr("Change…", "Değiştir…"), false)
                            .child(style::icon("folder-open", 13., pal::muted()))
                            .on_click(cx.listener(|this, _, _, cx| this.choose_prefixes_dir(cx))),
                    )
                    .when(custom_prefixes, |d| {
                        d.child(
                            style::button("prefixes-default", self.tr("Use default", "Varsayılanı kullan"), false)
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.global.prefixes_dir = None;
                                    this.save();
                                    cx.notify();
                                })),
                        )
                    }),
            ));

        let new_games =
            widgets::section(self.tr("New games start with", "Yeni oyunlar şununla başlar"))
                .child(widgets::setting_row(
                    self.tr("Keep the system awake", "Sistemi uyanık tut"),
                    self.tr(
                        "No sleep or screen blanking while playing.",
                        "Oynarken uyku ya da ekran kararması yok.",
                    ),
                    switch("default-no-sleep", d.no_sleep, cx, |d| {
                        d.no_sleep = !d.no_sleep
                    }),
                ))
                .child(widgets::divider())
                .child(widgets::setting_row(
                    "MangoHud",
                    self.tr(
                        "Games use the shared layout unless they have their own.",
                        "Kendi düzeni olmayan oyunlar ortak düzeni kullanır.",
                    ),
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(
                            widgets::switch(self.global.mangohud.enabled)
                                .id("default-mangohud")
                                .cursor_pointer()
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.global.mangohud.enabled = !this.global.mangohud.enabled;
                                    let saved = this.global.save();
                                    this.report(saved);
                                    cx.notify();
                                })),
                        )
                        .child(
                            style::button(
                                "default-hud-edit",
                                self.tr("Edit layout", "Düzeni düzenle"),
                                false,
                            )
                            .on_click(
                                cx.listener(|this, _, _, cx| {
                                    this.go(super::shell::Nav::Overlay, cx)
                                }),
                            ),
                        ),
                ))
                .child(widgets::divider())
                .child(widgets::setting_row(
                    self.tr("Launch options", "Başlatma seçenekleri"),
                    self.tr(
                        "Steam style: KEY=VALUE words and %command%.",
                        "Steam biçimi: ANAHTAR=DEĞER kelimeleri ve %command%.",
                    ),
                    div().w(px(300.)).child(launch_options),
                ))
                .child(widgets::divider())
                .child(widgets::subheading(self.tr(
                    "Proton and driver switches",
                    "Proton ve sürücü anahtarları",
                )))
                .child(
                    self.tweak_list("default-tweak", &d.tweaks, cx, |this, id, cx| {
                        this.edit_defaults(cx, |d| {
                            if !d.tweaks.remove(id) {
                                d.tweaks.insert(id.to_string());
                            }
                        })
                    }),
                );

        let apply: AnyElement = if self.game_ui.confirm_apply_all {
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap_2()
                .child(widgets::label(self.tr(
                    "Turn these on in every game in the library? Their other settings stay.",
                    "Bunlar kütüphanedeki her oyunda açılsın mı? Diğer ayarları değişmez.",
                )))
                .child(
                    style::button(
                        "apply-all-yes",
                        self.tr("Apply to all", "Hepsine uygula"),
                        true,
                    )
                    .on_click(cx.listener(|this, _, _, cx| this.apply_defaults_to_all(cx))),
                )
                .child(
                    style::button("apply-all-no", self.tr("Cancel", "Vazgeç"), false).on_click(
                        cx.listener(|this, _, _, cx| {
                            this.game_ui.confirm_apply_all = false;
                            cx.notify();
                        }),
                    ),
                )
                .into_any_element()
        } else {
            style::button(
                "apply-all",
                self.tr("Apply to every game now…", "Şimdi her oyuna uygula…"),
                false,
            )
            .on_click(cx.listener(|this, _, _, cx| {
                this.game_ui.confirm_apply_all = true;
                cx.notify();
            }))
            .into_any_element()
        };
        let new_games = new_games.child(div().flex().pt_1().child(apply));

        let launch =
            widgets::section(self.tr("Environment (all games)", "Ortam (tüm oyunlar)")).child(env);

        div()
            .flex()
            .flex_col()
            .gap_4()
            .child(self.render_defaults_summary(cx))
            .child(compat)
            .child(new_games)
            .child(launch)
    }

    /// The update rows' choice of how often to look.
    pub(super) fn update_interval_chips(&self, cx: &mut Context<Self>) -> Div {
        let interval = self.global.update_interval();
        let mut chips = div().flex().flex_wrap().gap_2();
        for (ix, choice) in UpdateInterval::ALL.into_iter().enumerate() {
            let name = match choice {
                UpdateInterval::Daily => self.tr("Every day", "Her gün"),
                UpdateInterval::Weekly => self.tr("Every week", "Her hafta"),
                UpdateInterval::OnGameStart => self.tr("When a game starts", "Oyun başlarken"),
                UpdateInterval::Never => self.tr("Never", "Asla"),
            };
            chips = chips.child(
                widgets::chip(("update-interval", ix), name, interval == choice).on_click(
                    cx.listener(move |this, _, _, cx| {
                        this.global.no_auto_updates = false;
                        this.global.update_interval = choice;
                        let saved = this.global.save();
                        this.report(saved);
                        cx.notify();
                    }),
                ),
            );
        }
        chips
    }

    /// Game defaults: the design's card of the main choices, above the details.
    fn render_defaults_summary(&mut self, cx: &mut Context<Self>) -> Div {
        let auto_proton = self.global.defaults.proton.is_none();
        let cloud = !self.global.no_cloud_saves;
        let recent = self
            .recent_games()
            .first()
            .copied()
            .and_then(|ix| self.games.get(ix).map(|g| (ix, g.name.clone())));
        let first = arkor_launch::tools::installed_protons()
            .first()
            .map(|(n, _)| n.clone());
        let mut rows = vec![
            style::row(
                self.tr("Automatic compatibility", "Otomatik uyumluluk"),
                self.tr(
                    "A fitting Proton is picked for each game (choose one below).",
                    "Oyuna uygun sürüm seçilir (aşağıdan birini seçebilirsin).",
                ),
                Some(
                    widgets::switch(auto_proton)
                        .id("defaults-auto-proton")
                        .cursor_pointer()
                        .on_click(cx.listener(move |this, _, _, cx| {
                            let pick = if auto_proton { first.clone() } else { None };
                            this.global.defaults.proton = pick;
                            let r = this.global.save();
                            this.report(r);
                            cx.notify();

                        }))
                        .into_any_element(),
                ),
            )
            .into_any_element(),
            style::row(
                self.tr("Cloud saves", "Bulut kayıtları"),
                self.tr(
                    "Epic and GOG: newer saves come before a game starts and go up when it ends. Copies are kept.",
                    "Epic ve GOG: yeni kayıtlar oyun başlamadan alınır, kapanınca yüklenir. Kopyalar saklanır.",
                ),
                Some(
                    widgets::switch(cloud)
                        .id("cloud-saves-all")
                        .cursor_pointer()
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.global.no_cloud_saves = !this.global.no_cloud_saves;
                            let saved = this.global.save();
                            this.report(saved);
                            cx.notify();
                        }))
                        .into_any_element(),
                ),
            )
            .into_any_element(),
        ];
        if let Some((ix, name)) = recent {
            rows.push(
                style::row(
                    self.tr("Game settings", "Oyun ayarları"),
                    self.tr(
                        "Different settings for one game: go to its settings.",
                        "Bir oyunda farklı ayarlar kullanmak için profiline git.",
                    ),
                    Some(
                        style::go_button("defaults-game", name)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.select(super::Selection::Game(ix), cx);
                                this.open_game_settings(cx);
                            }))
                            .into_any_element(),
                    ),
                )
                .into_any_element(),
            );
        }
        style::rows_card(None, rows)
    }
}

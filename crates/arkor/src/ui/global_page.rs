//! Global settings page, plus the environment-variable editor shared with game pages.

use std::collections::BTreeMap;

use gpui::{Context, Div, PathPromptOptions, Window, div, prelude::*, px};

use super::widgets::{self, theme::*};
use super::{Library, i18n};

/// Tabs of the Settings page.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(super) enum SettingsTab {
    #[default]
    General,
    Appearance,
    Defaults,
    Integrations,
    Backups,
    Shortcuts,
    Privacy,
    Clips,
    Updates,
}

impl SettingsTab {
    /// In the order the overview and the list beside each part show them.
    pub(super) const ALL: [SettingsTab; 9] = [
        SettingsTab::General,
        SettingsTab::Appearance,
        SettingsTab::Shortcuts,
        SettingsTab::Updates,
        SettingsTab::Defaults,
        SettingsTab::Clips,
        SettingsTab::Integrations,
        SettingsTab::Privacy,
        SettingsTab::Backups,
    ];

    /// The groups the parts are shown under, by what they are about.
    pub(super) const GROUPS: [(&'static str, &'static str, &'static [SettingsTab]); 3] = [
        (
            "Arkor",
            "Arkor",
            &[
                SettingsTab::General,
                SettingsTab::Appearance,
                SettingsTab::Shortcuts,
                SettingsTab::Updates,
            ],
        ),
        (
            "Games",
            "Oyunlar",
            &[SettingsTab::Defaults, SettingsTab::Clips],
        ),
        (
            "Connections and data",
            "Bağlantılar ve veriler",
            &[
                SettingsTab::Integrations,
                SettingsTab::Privacy,
                SettingsTab::Backups,
            ],
        ),
    ];

    pub(super) fn icon(self) -> &'static str {
        match self {
            SettingsTab::General => "settings-2",
            SettingsTab::Appearance => "palette",
            SettingsTab::Shortcuts => "keyboard",
            SettingsTab::Updates => "refresh-cw",
            SettingsTab::Defaults => "gamepad-2",
            SettingsTab::Clips => "circle-play",
            SettingsTab::Integrations => "link",
            SettingsTab::Privacy => "eye-off",
            SettingsTab::Backups => "archive",
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
pub(super) enum EnvScope {
    Global,
    Game,
}

impl Library {
    fn env_map(&mut self, scope: EnvScope) -> &mut BTreeMap<String, String> {
        match scope {
            EnvScope::Global => &mut self.global.env,
            EnvScope::Game => &mut self.profile.env,
        }
    }

    /// Rows of KEY=VALUE with remove buttons and a field to add more (Enter adds).
    pub(super) fn env_editor(&mut self, scope: EnvScope, cx: &mut Context<Self>) -> Div {
        let placeholder = self.tr("KEY=VALUE, then Enter", "ANAHTAR=DEĞER, sonra Enter");
        let key = match scope {
            EnvScope::Global => "env-new-global",
            EnvScope::Game => "env-new-game",
        };
        let add = self.submit_field(key, placeholder, cx, move |this, text, _| {
            let text = text.trim();
            if let Some((k, v)) = text.split_once('=')
                && !k.trim().is_empty()
            {
                let (k, v) = (k.trim().to_string(), v.trim().to_string());
                this.env_map(scope).insert(k, v);
                this.save();
            }
        });
        let vars: Vec<(String, String)> = match scope {
            EnvScope::Global => self.global.env.clone(),
            EnvScope::Game => self.profile.env.clone(),
        }
        .into_iter()
        .collect();
        let mut rows = div().flex().flex_col().gap_1();
        for (ix, (k, v)) in vars.into_iter().enumerate() {
            let key_to_remove = k.clone();
            rows =
                rows.child(
                    div()
                        .flex()
                        .items_center()
                        .gap_3()
                        .px_2()
                        .py_1()
                        .rounded_md()
                        .bg(super::style::pal::raised().opacity(0.45))
                        .child(
                            div()
                                .flex_1()
                                .truncate()
                                .text_sm()
                                .child(format!("{k}={v}")),
                        )
                        .child(widgets::chip(("env-remove", ix), "✕", false).on_click(
                            cx.listener(move |this, _, _, cx| {
                                this.env_map(scope).remove(&key_to_remove);
                                this.save();
                                cx.notify();
                            }),
                        )),
                );
        }
        div().flex().flex_col().gap_2().child(rows).child(add)
    }

    pub(super) fn choose_prefixes_dir(&mut self, cx: &mut Context<Self>) {
        let rx = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some(
                self.tr("Choose the prefixes folder", "Prefix klasörünü seç")
                    .into(),
            ),
        });
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(paths))) = rx.await else {
                return;
            };
            let _ = this.update(cx, |this, cx| {
                this.global.prefixes_dir = paths.into_iter().next();
                this.save();
                cx.notify();
            });
        })
        .detach();
    }

    pub(super) fn render_global(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> Div {
        let t = self.t();
        let hud = self.global.mangohud.settings.clone();
        if self.global_hud_tab {
            return div()
                .child(Self::header(
                    self.tr("FPS overlay (MangoHud)", "FPS göstergesi (MangoHud)"),
                    self.tr(
                        "MangoHud shows FPS, temperatures and usage on top of games. This is the layout every game uses, unless it has its own (game page → Performance overlay).",
                        "MangoHud oyunların üstünde FPS, sıcaklık ve kullanım değerlerini gösterir. Bu, kendi düzeni olmayan her oyunun kullandığı düzendir (oyun sayfası → Performans göstergesi).",
                    ),
                ))
                .child(
                    widgets::switch_row(
                        "global-hud",
                        self.tr("Show MangoHud in games", "Oyunlarda MangoHud'u göster"),
                        t.hud_default_hint,
                        self.global.mangohud.enabled,
                    )
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.global.mangohud.enabled = !this.global.mangohud.enabled;
                        this.save();
                        cx.notify();
                    })),
                )
                .child(self.render_hud_editor(&hud, None, None, cx));
        }
        let mut languages = div().flex().gap_2();
        for (ix, (lang, name)) in i18n::LANGUAGES.into_iter().enumerate() {
            languages = languages.child(
                widgets::chip(("lang", ix), name, self.global.language == lang).on_click(
                    cx.listener(move |this, _, _, cx| {
                        this.global.language = lang;
                        this.save();
                        this.fields.clear();
                        cx.notify();
                    }),
                ),
            );
        }

        let discord_id = self.field(
            "discord-app-id",
            |this| this.global.discord.app_id.clone(),
            "123456789012345678",
            cx,
            |this, text| {
                this.global.discord.app_id = text.trim().to_string();
                this.save();
            },
        );
        let sgdb = self.field(
            "sgdb-key",
            |this| this.global.steamgriddb_key.clone(),
            self.tr("SteamGridDB API key", "SteamGridDB API anahtarı"),
            cx,
            |this, text| {
                this.global.steamgriddb_key = text.trim().to_string();
                this.save();
            },
        );

        use super::style;
        let tab = self.settings_tab;
        let switch = |id: &'static str, on: bool, cx: &mut Context<Self>, f: fn(&mut Self)| {
            widgets::switch(on)
                .id(id)
                .cursor_pointer()
                .on_click(cx.listener(move |this, _, _, cx| {
                    f(this);
                    this.save();
                    cx.notify();
                }))
        };
        let content = match tab {
            SettingsTab::General => {
                let row = |title: &'static str, desc: &'static str, right: gpui::AnyElement| {
                    style::row(title, desc, Some(right)).into_any_element()
                };
                let games_dir = div()
                    .flex()
                    .gap_2()
                    .child(
                        style::go_button("games-dir", self.tr("Change", "Değiştir")).on_click(
                            cx.listener(|this, _, _, cx| {
                                let title =
                                    this.tr("Where to install games", "Oyunların kurulacağı yer");
                                this.prompt_path(true, title, cx, |this, path, _| {
                                    this.global.games_dir = Some(path);
                                    this.save();
                                });
                            }),
                        ),
                    )
                    .when(self.global.games_dir.is_some(), |d| {
                        d.child(
                            style::button(
                                "games-dir-default",
                                self.tr("Default", "Varsayılan"),
                                false,
                            )
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.global.games_dir = None;
                                this.save();
                                cx.notify();
                            })),
                        )
                    });
                let language = vec![
                    row(
                        self.tr("Interface language", "Arayüz dili"),
                        self.tr("Used in menus and messages.", "Menülerde ve mesajlarda kullanılan dil."),
                        languages.into_any_element(),
                    ),
                ];
                let starting = vec![
                    row(
                        self.tr("Open with the computer", "Bilgisayarla birlikte aç"),
                        self.tr("Arkor starts in the background, in the tray.", "Arkor arka planda, tepside başlar."),
                        widgets::switch(self.global.autostart)
                            .id("autostart")
                            .cursor_pointer()
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.global.autostart = !this.global.autostart;
                                let result = super::tray::set_autostart(this.global.autostart);
                                this.save();
                                if result.is_err() {
                                    this.report(result);
                                }
                                cx.notify();
                            }))
                            .into_any_element(),
                    ),
                    row(
                        self.tr("Keep running when closed", "Kapatınca arka planda tut"),
                        self.tr("Downloads go on, in the tray (from the next start).", "İndirmeler tepside devam eder (sonraki açılıştan itibaren)."),
                        switch("tray", self.global.tray, cx, |this| this.global.tray = !this.global.tray)
                            .into_any_element(),
                    ),
                    row(
                        self.tr("Start in console mode", "Konsol modunda başla"),
                        self.tr("Full screen, for the gamepad (F11 switches).", "Oyun koluyla tam ekran kullanım (F11 ile geçilir)."),
                        switch("start-console", self.global.start_in_console, cx, |this| {
                            this.global.start_in_console = !this.global.start_in_console
                        })
                        .into_any_element(),
                    ),
                    row(
                        self.tr("Splash screen", "Açılış ekranı"),
                        self.tr("Show Arkor's logo while it starts.", "Arkor başlangıç logosunu göster."),
                        switch("splash", self.global.splash, cx, |this| this.global.splash = !this.global.splash)
                            .into_any_element(),
                    ),
                    row(
                        self.tr("Close Arkor when a game starts", "Oyun açıldığında Arkor'u kapat"),
                        self.tr("The game keeps running.", "Oyun çalışmaya devam eder."),
                        switch("close-on-launch", self.global.close_on_launch, cx, |this| {
                            this.global.close_on_launch = !this.global.close_on_launch
                        })
                        .into_any_element(),
                    ),
                ];
                let disk = vec![
                    style::row(
                        self.tr("Games folder", "Oyun klasörü"),
                        format!(
                            "{} · {}",
                            self.tr("Where new games are installed", "Yeni oyunların yükleneceği yer"),
                            self.global.games_dir().display()
                        ),
                        Some(games_dir.into_any_element()),
                    )
                    .into_any_element(),
                    row(
                        self.tr("Disk space", "Disk alanı"),
                        self.tr("What takes room, and leftovers.", "Neyin yer kapladığı ve artık dosyalar."),
                        style::go_button("general-storage", self.tr("Storage", "Depolama"))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.open(Some("downloads#storage"));
                                cx.notify();
                            }))
                            .into_any_element(),
                    ),
                                ];
                div()
                    .flex()
                    .flex_col()
                    .gap(px(20.))
                    .child(style::rows_card(Some(self.tr("Language", "Dil").into()), language))
                    .child(style::rows_card(
                        Some(self.tr("Starting and closing", "Açılış ve kapanış").into()),
                        starting,
                    ))
                    .child(style::rows_card(
                        Some(self.tr("Games and disk", "Oyunlar ve disk").into()),
                        disk,
                    ))
            }
            SettingsTab::Privacy => {
                let has_pin = self.global.hidden_pin.is_some();
                let hidden = self.library.games.iter().filter(|g| g.hidden).count();
                let rows = vec![
                    style::row(
                        self.tr("Hidden games", "Gizli oyunlar"),
                        match (hidden, self.global.language == super::Language::Tr) {
                            (0, false) => "No game is hidden.".to_string(),
                            (0, true) => "Gizlenmiş oyun yok.".to_string(),
                            (n, false) => format!("{n} hidden from My games."),
                            (n, true) => format!("{n} oyun Oyunlarım'dan gizli."),
                        },
                        Some(
                            style::tag(
                                if has_pin { self.tr("PIN on", "PIN açık") } else { self.tr("No PIN", "PIN yok") },
                                if has_pin { style::pal::success() } else { style::pal::muted() },
                            )
                            .into_any_element(),
                        ),
                    )
                    .into_any_element(),
                ];
                div()
                    .flex()
                    .flex_col()
                    .gap(px(20.))
                    .child(style::rows_card(None, rows))
                    .child(self.render_pin_settings(cx))
                    .child(self.render_info_settings(cx))
            }
            SettingsTab::Clips => self.render_clips(cx),
            SettingsTab::Updates => self.render_updates_settings(cx),
            SettingsTab::Appearance => self.render_appearance(_window, cx),
            SettingsTab::Defaults => self.render_defaults(cx),
            SettingsTab::Integrations => div()
                .flex()
                .flex_col()
                .gap(px(20.))
                .child(self.render_links_summary(cx))
                .child(
                    widgets::section(self.tr("Cover art (SteamGridDB)", "Kapak resimleri (SteamGridDB)"))
                        .child(sgdb),
                )
                .child(
                    widgets::section("Discord")
                        .child(widgets::label(self.tr(
                            "Application ID (create an application at discord.com/developers; its name is what Discord shows):",
                            "Uygulama kimliği (discord.com/developers'ta bir uygulama oluştur; Discord onun adını gösterir):",
                        )))
                        .child(discord_id),
                ),
            SettingsTab::Backups => div()
                .flex()
                .flex_col()
                .gap(px(20.))
                .child(self.render_backup(cx))
                .child(self.render_sync_settings(cx)),
            SettingsTab::Shortcuts => self.render_shortcut_list(),
        };
        let (title, lead) = self.settings_tab_text(tab);
        let page = div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .gap(px(24.))
            .child(style::page_head(title, lead, None))
            .child(content);
        // Wide windows list the other parts beside the page, narrow ones above it.
        if self.viewport_w >= 1240. {
            // The page around lays its children out in a column: the row goes inside one.
            div().child(
                div()
                    .flex()
                    .flex_row()
                    .items_start()
                    .gap(px(28.))
                    .child(self.settings_rail(cx))
                    .child(page),
            )
        } else {
            let entries = SettingsTab::ALL
                .into_iter()
                .map(|t| style::NavEntry::new(t.icon(), self.settings_tab_text(t).0))
                .collect();
            let selected = SettingsTab::ALL.iter().position(|t| *t == tab);
            let nav = style::side_nav("settings-tab", entries, selected, cx, |this, i, cx| {
                this.settings_tab = SettingsTab::ALL[i];
                cx.notify();
            });
            div().flex().flex_col().gap(px(20.)).child(nav).child(page)
        }
    }

    /// Every settings part under its group, the open one marked.
    fn settings_rail(&self, cx: &mut Context<Self>) -> Div {
        use super::style::{self, pal};
        let mut rail = div().w(px(220.)).flex_none().flex().flex_col().gap(px(2.));
        for (g, (en, tr, tabs)) in SettingsTab::GROUPS.into_iter().enumerate() {
            rail = rail.child(
                div()
                    .when(g > 0, |d| d.mt(px(14.)))
                    .px(px(12.))
                    .pb(px(6.))
                    .text_xs()
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .text_color(pal::muted())
                    .child(self.tr(en, tr).to_uppercase()),
            );
            for &t in tabs {
                let on = t == self.settings_tab;
                let ix = SettingsTab::ALL.iter().position(|x| *x == t).unwrap_or(0);
                rail = rail.child(
                    div()
                        .id(("settings-rail", ix))
                        .flex()
                        .items_center()
                        .gap(px(10.))
                        .h(px(38.))
                        .px(px(12.))
                        .rounded(px(10.))
                        .cursor_pointer()
                        .text_sm()
                        .font_weight(gpui::FontWeight::MEDIUM)
                        .when(on, |d| d.bg(pal::accent_soft()).text_color(pal::accent_light()))
                        .when(!on, |d| {
                            d.text_color(pal::text_soft())
                                .hover(|h| h.bg(pal::raised()).text_color(pal::text()))
                        })
                        .child(style::icon(
                            t.icon(),
                            16.,
                            if on { pal::accent_light() } else { pal::muted() },
                        ))
                        .child(self.settings_tab_text(t).0)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.settings_tab = t;
                            cx.notify();
                        })),
                );
            }
        }
        rail
    }

    /// Applies the theme and accent from the settings (System follows the window's appearance).
    /// Applies the theme, accent and glass from the settings to Arkor's palette and
    /// gpui-kit's components; only re-syncs when they (or the desktop's light/dark) change.
    pub(super) fn apply_theme(&mut self, window: &Window, cx: &mut gpui::App) {
        let system_light = matches!(
            window.appearance(),
            gpui::WindowAppearance::Light | gpui::WindowAppearance::VibrantLight
        );
        widgets::set_turkish(self.global.language == arkor_core::Language::Tr);
        let look = self.global.appearance.clone();
        let key = (look.clone(), system_light);
        if self.synced_look.as_ref() != Some(&key) {
            super::sync_kit_theme(&look, cx);
            self.synced_look = Some(key);
        }
    }

    pub(super) fn sound(&self, sound: super::sounds::Sound) {
        use super::console_sound::Cue;
        if self.console.on {
            // Console mode has sounds of its own (a start is heard when it is chosen).
            match sound {
                super::sounds::Sound::GameStart => {}
                super::sounds::Sound::GameExit => self.cue(Cue::Return),
                // Not over a game.
                super::sounds::Sound::Done if !self.running.is_empty() => {}
                super::sounds::Sound::Done => self.cue(Cue::Done),
                super::sounds::Sound::Error => self.cue(Cue::Error),
            }
        } else if self.global.appearance.sounds {
            super::sounds::play(sound);
        }
    }

    pub(super) fn grid_size_chips(&self, cx: &mut Context<Self>) -> Div {
        use arkor_core::profile::GridSize;
        let mut row = div().flex().gap_1();
        for (ix, size) in GridSize::ALL.into_iter().enumerate() {
            let label = match size {
                GridSize::Small => self.tr("S", "K"),
                GridSize::Medium => self.tr("M", "O"),
                GridSize::Large => self.tr("L", "B"),
            };
            row = row.child(
                widgets::chip(
                    ("grid-size", ix),
                    label,
                    self.global.appearance.grid_size == size,
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.global.appearance.grid_size = size;
                    // Also used on the library page, where `save` would skip the settings.
                    let saved = this.global.save();
                    this.report(saved);
                    cx.notify();
                })),
            );
        }
        row
    }

    /// The colour picker for a custom accent (created once, needs the window).
    fn make_accent_picker(
        &mut self,
        current: u32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> gpui::Entity<gpui::component::color_picker::ColorPickerState> {
        use gpui::component::color_picker::{ColorPickerEvent, ColorPickerState};
        if let Some((picker, _)) = &self.accent_picker {
            return picker.clone();
        }
        let picker =
            cx.new(|cx| ColorPickerState::new(window, cx).default_value(gpui::rgb(current)));
        let sub = cx.subscribe(&picker, |this, _, event: &ColorPickerEvent, cx| {
            let ColorPickerEvent::Change(Some(color)) = event else {
                return;
            };
            let c: gpui::Rgba = (*color).into();
            let hex = ((c.r * 255.).round() as u32) << 16
                | ((c.g * 255.).round() as u32) << 8
                | (c.b * 255.).round() as u32;
            this.edit_look(cx, |l| l.accent = Some(hex));
        });
        self.accent_picker = Some((picker.clone(), sub));
        picker
    }

    /// Settings → Connections: every service on one card, as in the design.
    fn render_links_summary(&mut self, cx: &mut Context<Self>) -> Div {
        use super::style;
        let tag = |t: &'static str| style::tag(t, style::pal::accent()).into_any_element();
        let flip = |id: &'static str, on: bool, cx: &mut Context<Self>, f: fn(&mut Self, bool, &mut Context<Self>)| {
            widgets::switch(on)
                .id(id)
                .cursor_pointer()
                .on_click(cx.listener(move |this, _, _, cx| {
                    f(this, on, cx);
                    cx.notify();
                }))
                .into_any_element()
        };
        let has_sgdb = !self.global.steamgriddb_key.is_empty();
        let has_igdb = self.info_igdb.unwrap_or(false);
        let sunshine_found = arkor_launch::sunshine::config().is_some();
        let rows = vec![
            style::row(
                "SteamGridDB",
                self.tr("An API key for custom covers (below).", "Özel oyun kapakları için API anahtarı (aşağıda)."),
                Some(tag(if has_sgdb { self.tr("Key added", "Anahtar eklendi") } else { self.tr("Add a key", "Anahtar ekle") })),
            ),
            style::row(
                "IGDB",
                self.tr("More game information and pictures (below).", "Daha çok oyun bilgisi ve görsel (aşağıda)."),
                Some(tag(if has_igdb { self.tr("Connected", "Bağlı") } else { self.tr("Optional", "İsteğe bağlı") })),
            ),
            style::row(
                "Discord",
                self.tr("Show what you play. Needs the Discord app running.", "Oynadığın oyunu göster. Discord uygulamasının açık olması gerekir."),
                Some(flip("discord", self.global.discord.enabled, cx, |this, on, _| {
                    this.global.discord.enabled = !on;
                    this.save();
                })),
            ),
            style::row(
                "Sunshine / Apollo",
                if sunshine_found {
                    self.tr("Add your games to the streaming list (Moonlight).", "Oyunlarını yayın listesine ekle (Moonlight).")
                } else {
                    self.tr("Sunshine is not set up on this computer.", "Bu bilgisayarda Sunshine kurulu değil.")
                },
                Some(if sunshine_found || self.global.sunshine {
                    flip("sunshine", self.global.sunshine, cx, |this, on, cx| {
                        this.global.sunshine = !on;
                        this.save();
                        this.sunshine_sync(cx);
                    })
                } else {
                    tag(self.tr("Not installed", "Kurulu değil"))
                }),
            ),
            style::row(
                "RetroAchievements",
                self.tr("Achievements for old console games.", "Eski konsol oyunları için başarımlar."),
                Some(
                    style::go_button("links-ra", self.tr("Open", "Aç"))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.open(Some("emulators#achievements"));
                            cx.notify();
                        }))
                        .into_any_element(),
                ),
            ),
            style::row(
                "Steam",
                self.steam_control_text(),
                Some({
                    let on = self.global.steam_control;
                    widgets::switch(on)
                        .id("steam-control")
                        .cursor_pointer()
                        .on_click(cx.listener(move |this, _, _, cx| this.set_steam_control(!on, cx)))
                        .into_any_element()
                }),
            ),
        ];
        style::rows_card(
            Some(self.tr("Services", "Hizmetler").into()),
            rows.into_iter().map(|r| r.into_any_element()).collect(),
        )
    }

    fn render_shortcut_list(&self) -> Div {
        use super::style;
        let rows = super::shell::SHORTCUTS
            .iter()
            .map(|(keys, en, tr)| {
                style::row(
                    self.tr(en, tr),
                    "",
                    Some(style::tag(*keys, style::pal::accent()).into_any_element()),
                )
                .into_any_element()
            })
            .collect();
        style::rows_card(None, rows)
    }

    fn edit_look(
        &mut self,
        cx: &mut Context<Self>,
        f: impl FnOnce(&mut arkor_core::profile::Appearance),
    ) {
        f(&mut self.global.appearance);
        let saved = self.global.save();
        self.report(saved);
        cx.notify();
    }

    /// A selectable tile with a small preview above its name.
    fn look_tile(
        id: (&'static str, usize),
        name: &'static str,
        active: bool,
        preview: gpui::AnyElement,
    ) -> gpui::Stateful<Div> {
        use super::style::pal;
        div()
            .id(id)
            .w(px(118.))
            .flex()
            .flex_col()
            .gap_2()
            .p_1p5()
            .rounded(px(14.))
            .border_1()
            .border_color(if active {
                pal::accent()
            } else {
                pal::glass_spec().border
            })
            .bg(if active {
                pal::accent().opacity(0.1)
            } else {
                gpui::transparent_black()
            })
            .cursor_pointer()
            .hover(|s| s.border_color(pal::accent().opacity(0.6)))
            .child(
                div()
                    .h(px(64.))
                    .rounded(px(10.))
                    .overflow_hidden()
                    .bg(pal::bg())
                    .relative()
                    .child(preview),
            )
            .child(
                div()
                    .px_1()
                    .pb_0p5()
                    .text_sm()
                    .text_color(if active {
                        pal::accent_light()
                    } else {
                        pal::text_soft()
                    })
                    .child(name),
            )
    }

    fn render_appearance(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        use super::style::{self, pal};
        use arkor_core::profile::{Backdrop, Glass, Theme};
        let a = self.global.appearance.clone();
        let row = |title: &'static str, hint: &'static str, control: gpui::AnyElement| {
            div()
                .flex()
                .flex_col()
                .gap_2()
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .flex_row()
                        .items_center()
                        .gap_1p5()
                        .child(div().font_weight(gpui::FontWeight::MEDIUM).child(title))
                        .child(widgets::hint_icon(format!("look-{title}"), hint)),
                )
                .child(control)
        };

        // Theme
        let mut themes = div().flex().flex_wrap().gap(px(8.));
        for (ix, (theme, label)) in [
            (Theme::Light, self.tr("Light", "Açık")),
            (Theme::Dark, self.tr("Dark", "Koyu")),
            (Theme::System, self.tr("Follow the system", "Sisteme uy")),
        ]
        .into_iter()
        .enumerate()
        {
            themes = themes.child(
                widgets::chip(("theme", ix), label, a.theme == theme).on_click(
                    cx.listener(move |this, _, _, cx| this.edit_look(cx, |l| l.theme = theme)),
                ),
            );
        }

        // Accent: a round swatch per colour (its name on hover), then a colour of one's own.
        let current = a.accent.unwrap_or(pal::DEFAULT_ACCENT);
        let mut accents = div().flex().flex_wrap().items_center().gap(px(10.));
        for (ix, (color, en, tr)) in pal::ACCENTS.into_iter().enumerate() {
            let active = current == color;
            let name: gpui::SharedString = self.tr(en, tr).into();
            accents = accents.child(
                div()
                    .id(("accent", ix))
                    .size(px(32.))
                    .rounded_full()
                    .cursor_pointer()
                    .bg(style::hex(color))
                    .flex()
                    .items_center()
                    .justify_center()
                    .when(active, |d| {
                        d.border_2()
                            .border_color(pal::bg().opacity(1.))
                            .shadow_sm()
                            .child(style::icon("check", 15., gpui::white()))
                    })
                    .hover(|s| s.opacity(0.85))
                    .tooltip(move |_, cx| widgets::tip(name.clone(), cx))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.edit_look(cx, |l| {
                            l.accent = (color != pal::DEFAULT_ACCENT).then_some(color)
                        })
                    })),
            );
        }

        // Custom colour from a picker (live, saved on change).
        let picker = self.make_accent_picker(current, window, cx);
        let custom = !pal::ACCENTS.iter().any(|(c, _, _)| *c == current);
        accents = accents.child(
            div()
                .flex()
                .items_center()
                .gap(px(8.))
                .h(px(36.))
                .pl(px(4.))
                .pr(px(12.))
                .rounded(px(9.))
                .bg(pal::raised())
                .when(custom, |d| d.border_1().border_color(pal::accent()))
                .child(
                    gpui::component::color_picker::ColorPicker::new(&picker).featured_colors(
                        pal::ACCENTS
                            .iter()
                            .map(|(c, _, _)| style::hex(*c))
                            .collect(),
                    ),
                )
                .child(
                    div()
                        .text_sm()
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .child(if custom {
                            format!("{} #{current:06X}", self.tr("Custom", "Özel"))
                        } else {
                            self.tr("Custom colour", "Özel renk").to_string()
                        }),
                ),
        );

        // Glass
        let mut glasses = div().flex().flex_wrap().gap(px(8.));
        for (ix, glass) in Glass::ALL.into_iter().enumerate() {
            let name = match glass {
                Glass::Acrylic => self.tr("Acrylic", "Akrilik"),
                Glass::Crystal => self.tr("Crystal", "Kristal"),
                Glass::Smoked => self.tr("Smoked", "Füme"),
                Glass::Soft => self.tr("Soft", "Yumuşak"),
            };
            glasses = glasses.child(
                widgets::chip(("glass", ix), name, a.glass == glass).on_click(
                    cx.listener(move |this, _, _, cx| this.edit_look(cx, |l| l.glass = glass)),
                ),
            );
        }

        // Backdrop
        let mut backdrops = div().flex().flex_wrap().gap_3();
        let mut backdrop_name = "";
        for (ix, kind) in Backdrop::ALL.into_iter().enumerate() {
            let name = match kind {
                Backdrop::Nebula => self.tr("Nebula", "Bulutsu"),
                Backdrop::Eclipse => self.tr("Eclipse", "Tutulma"),
                Backdrop::Pulse => self.tr("Pulse", "Dalga"),
                Backdrop::Grid => self.tr("Grid", "Izgara"),
                Backdrop::Aurora => self.tr("Aurora ✦", "Kutup ışığı ✦"),
                Backdrop::Tide => self.tr("Tide ✦", "Gelgit ✦"),
                Backdrop::Drift => self.tr("Drift ✦", "Süzülme ✦"),
                Backdrop::Plain => self.tr("Plain", "Düz"),
                Backdrop::Image => self.tr("Your picture…", "Kendi görselin…"),
            };
            if a.backdrop == kind {
                backdrop_name = name;
            }
            // Small previews are always still.
            let preview = div()
                .absolute()
                .inset_0()
                .child(super::backdrop::render(
                    kind,
                    true,
                    a.backdrop_image.as_deref(),
                    0.,
                ))
                .into_any_element();
            backdrops = backdrops.child(
                Self::look_tile(("backdrop", ix), name, a.backdrop == kind, preview).on_click(
                    cx.listener(move |this, _, _, cx| {
                        if kind == Backdrop::Image {
                            let title =
                                this.tr("Choose a background picture", "Bir arka plan görseli seç");
                            this.prompt_path(false, title, cx, |this, path, cx| {
                                this.edit_look(cx, |l| {
                                    l.backdrop = Backdrop::Image;
                                    l.backdrop_image = Some(path);
                                })
                            });
                        } else {
                            this.edit_look(cx, |l| l.backdrop = kind)
                        }
                    }),
                ),
            );
        }

        // Text size
        let mut sizes = div().flex().gap_1p5();
        for (ix, size) in arkor_core::profile::Appearance::FONT_SIZES
            .into_iter()
            .enumerate()
        {
            sizes = sizes.child(
                widgets::chip(
                    ("font-size", ix),
                    format!("{size} px"),
                    a.font_size() == size,
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.edit_look(cx, |l| l.font_size = Some(size))
                })),
            );
        }

        // One card: a name on the left, the choices on the right, a line between.
        let line = || div().h(px(1.)).bg(pal::border());
        let look_row = |label: &'static str, control: gpui::AnyElement| {
            div()
                .flex()
                .items_center()
                .gap(px(16.))
                .py(px(16.))
                .child(
                    div()
                        .w(px(150.))
                        .flex_none()
                        .text_sm()
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .child(label),
                )
                .child(div().flex_1().min_w_0().child(control))
        };
        let open = self.look_backdrops;
        let backdrop_row = div()
            .flex()
            .items_center()
            .gap(px(14.))
            .py(px(16.))
            .child(
                div()
                    .size(px(36.))
                    .flex_none()
                    .rounded(px(9.))
                    .bg(pal::accent_soft())
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(style::icon("monitor", 18., pal::accent_light())),
            )
            .child(
                div()
                    .flex_1()
                    .flex()
                    .flex_col()
                    .gap(px(2.))
                    .child(
                        div()
                            .text_sm()
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .child(self.tr("Background", "Arka plan")),
                    )
                    .child(div().text_xs().text_color(pal::muted()).child(format!(
                        "{backdrop_name}  ·  {} {}",
                        Backdrop::ALL.len(),
                        self.tr("choices", "seçenek")
                    ))),
            )
            .child(
                style::button(
                    "backdrop-open",
                    if open {
                        self.tr("Close", "Kapat")
                    } else {
                        self.tr("Change", "Değiştir")
                    },
                    false,
                )
                .bg(pal::card())
                .border_1()
                .border_color(pal::border())
                .on_click(cx.listener(|this, _, _, cx| {
                    this.look_backdrops = !this.look_backdrops;
                    cx.notify();
                })),
            );
        let theme_card = style::card()
            .px(px(22.))
            .py(px(6.))
            .flex()
            .flex_col()
            .child(look_row(self.tr("Theme", "Tema"), themes.into_any_element()))
            .child(line())
            .child(look_row(
                self.tr("Accent colour", "Vurgu rengi"),
                accents.into_any_element(),
            ))
            .child(line())
            .child(look_row(
                self.tr("Panel style", "Panel stili"),
                glasses.into_any_element(),
            ))
            .child(line())
            .child(backdrop_row)
            .when(open, |d| {
                d.child(
                    div()
                        .pb(px(18.))
                        .flex()
                        .flex_col()
                        .gap(px(10.))
                        .child(widgets::label(self.tr(
                            "Drawn behind the panels; the see-through panel styles show it. ✦ marks the animated ones.",
                            "Panellerin arkasında çizilir; saydam panel stilleri onu gösterir. ✦ işaretliler hareketli.",
                        )))
                        .child(backdrops),
                )
            });
        let _ = row;
        let toggle = |id: &'static str,
                      on: bool,
                      cx: &mut Context<Self>,
                      f: fn(&mut arkor_core::profile::Appearance)| {
            widgets::switch(on)
                .id(id)
                .cursor_pointer()
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.edit_look(cx, f);
                    if id == "sounds" && this.global.appearance.sounds {
                        super::sounds::play(super::sounds::Sound::Done);
                    }
                }))
        };
        let size_card = widgets::section(self.tr("Text and cover size", "Yazı ve kapak boyutu"))
            .child(widgets::setting_row(
                self.tr("Text size", "Yazı boyutu"),
                self.tr(
                    "Every text and spacing in the window follows it.",
                    "Penceredeki tüm yazılar ve boşluklar buna göre ölçeklenir.",
                ),
                sizes,
            ))
            .child(widgets::divider())
            .child(widgets::setting_row(
                self.tr("Library cover size", "Kütüphane kapak boyutu"),
                self.tr(
                    "Small, medium or large covers on the Library page.",
                    "Kütüphane sayfasında küçük, orta ya da büyük kapaklar.",
                ),
                self.grid_size_chips(cx),
            ));
        let motion_card = widgets::section(self.tr("Motion and sound", "Hareket ve ses"))
            .child(widgets::setting_row(
                self.tr("Reduce motion", "Hareketi azalt"),
                self.tr(
                    "Animated backgrounds stand still.",
                    "Hareketli arka planlar durağan kalır.",
                ),
                toggle("reduce-motion", a.reduce_motion, cx, |l| {
                    l.reduce_motion = !l.reduce_motion
                }),
            ))
            .child(widgets::divider())
            .child(widgets::setting_row(
                self.tr("Sounds", "Sesler"),
                self.tr(
                    "When a game starts or stops, a download finishes, or something fails.",
                    "Oyun başlayınca ya da kapanınca, indirme bitince ya da bir hata olunca.",
                ),
                toggle("sounds", a.sounds, cx, |l| l.sounds = !l.sounds),
            ));
        // Three more parts, each a card; the one picked opens under them.
        let size_note = format!(
            "{} px  ·  {}",
            a.font_size(),
            match a.grid_size {
                arkor_core::profile::GridSize::Small => self.tr("Small", "Küçük"),
                arkor_core::profile::GridSize::Medium => self.tr("Medium", "Orta"),
                arkor_core::profile::GridSize::Large => self.tr("Large", "Büyük"),
            }
        );
        let motion_note = format!(
            "{}  ·  {}",
            if a.reduce_motion {
                self.tr("Motion off", "Hareket kapalı")
            } else {
                self.tr("Motion on", "Hareket açık")
            },
            if a.sounds {
                self.tr("Sound on", "Ses açık")
            } else {
                self.tr("Sound off", "Ses kapalı")
            }
        );
        let console_note = self.console_theme_name(&self.console_theme().name).to_string();
        let part = self.look_part;
        let mut parts = div().flex().flex_wrap().gap(px(16.));
        for (ix, (icon, title, note)) in [
            ("layout-grid", self.tr("Text and cover size", "Yazı ve kapak boyutu"), size_note),
            ("sliders-horizontal", self.tr("Motion and sound", "Hareket ve ses"), motion_note),
            ("gamepad-2", self.tr("Console theme", "Konsol teması"), console_note),
        ]
        .into_iter()
        .enumerate()
        {
            let on = part == Some(ix);
            parts = parts.child(
                style::card()
                    .id(("look-part", ix))
                    .flex_1()
                    .min_w(px(220.))
                    .p(px(18.))
                    .flex()
                    .flex_col()
                    .gap(px(6.))
                    .cursor_pointer()
                    .when(on, |d| d.border_color(pal::accent()))
                    .hover(|d| d.border_color(pal::accent().opacity(0.55)))
                    .child(div().pb(px(8.)).child(style::icon(icon, 20., pal::accent_light())))
                    .child(
                        div()
                            .text_size(px(16.))
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .child(title),
                    )
                    .child(div().text_sm().text_color(pal::muted()).child(note))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.look_part = (this.look_part != Some(ix)).then_some(ix);
                        cx.notify();
                    })),
            );
        }
        let opened = match part {
            Some(0) => Some(size_card),
            Some(1) => Some(motion_card),
            Some(2) => Some(self.render_console_themes(cx)),
            _ => None,
        };
        div()
            .flex()
            .flex_col()
            .gap(px(16.))
            .child(theme_card)
            .child(parts)
            .children(opened)
    }

    /// Console mode's themes: the built-in ones, and a theme file to share or take in.
    fn render_console_themes(&mut self, cx: &mut Context<Self>) -> Div {
        use arkor_core::profile::ConsoleTheme;
        let current = self.console_theme();
        let mut chips = div().flex().flex_wrap().gap_2();
        let mut themes = ConsoleTheme::builtin();
        if !themes.iter().any(|t| t.name == current.name) {
            themes.push(current.clone());
        }
        for (ix, t) in themes.into_iter().enumerate() {
            let on = t.name == current.name;
            let label = self.console_theme_name(&t.name);
            chips = chips.child(
                widgets::chip(("ctheme", ix), label, on).on_click(cx.listener(
                    move |this, _, _, cx| {
                        this.global.console_theme =
                            (t != ConsoleTheme::default()).then(|| t.clone());
                        let r = this.global.save();
                        this.report(r);
                        cx.notify();
                    },
                )),
            );
        }
        let export = widgets::chip(
            "ctheme-export",
            self.tr("Save as a file…", "Dosya olarak kaydet…"),
            false,
        )
        .on_click(cx.listener(|this, _, _, cx| {
            let t = this.console_theme();
            let dir = dirs::download_dir()
                .or_else(dirs::home_dir)
                .unwrap_or_default();
            let file = dir.join(format!("{}.arkor-theme.json", t.name.replace('/', "_")));
            this.status = Some(match t.export(&file) {
                Ok(()) => file.display().to_string().into(),
                Err(e) => format!("{e:#}").into(),
            });
            cx.notify();
        }));
        let import = widgets::chip(
            "ctheme-import",
            self.tr("Open a theme file…", "Tema dosyası aç…"),
            false,
        )
        .on_click(cx.listener(|this, _, _, cx| {
            let title = this.tr(
                "Choose a .arkor-theme.json file",
                ".arkor-theme.json dosyası seç",
            );
            this.prompt_path(false, title, cx, |this, file, cx| {
                match ConsoleTheme::import(&file) {
                    Ok(t) => {
                        this.global.console_theme = Some(t);
                        let r = this.global.save();
                        this.report(r);
                    }
                    Err(e) => this.status = Some(format!("{e:#}").into()),
                }
                cx.notify();
            });
        }));
        widgets::section(self.tr("Console mode", "Konsol modu"))
            .child(widgets::label(self.tr(
                "How console mode looks on the TV: rows of covers or a grid, big or small covers, round or square corners, the focus colour. A theme can be saved as a file and shared.",
                "Konsol modunun televizyonda nasıl göründüğü: kapak sıraları ya da ızgara, büyük ya da küçük kapaklar, yuvarlak ya da köşeli kenarlar, odak rengi. Bir tema dosya olarak kaydedilip paylaşılabilir.",
            )))
            .child(chips)
            .child(div().flex().gap_2().child(export).child(import))
    }
}

impl Library {
    /// Prefixes Arkor created for library games (the only ones a backup may include).
    fn own_prefixes(&self) -> Vec<std::path::PathBuf> {
        let dir = self.global.prefixes_dir();
        self.library
            .games
            .iter()
            .filter(|g| g.needs_prefix())
            .map(|g| g.effective_prefix(&dir))
            .filter(|p| p.starts_with(&dir) && p.exists())
            .collect()
    }

    fn backup_now(&mut self, cx: &mut Context<Self>) {
        let dest = self.global.backup.dest_dir();
        let prefixes = if self.backup_prefixes {
            self.own_prefixes()
        } else {
            Vec::new()
        };
        self.status = Some(self.tr("Backing up…", "Yedekleniyor…").into());
        cx.notify();
        let bg = cx.background_executor().clone();
        cx.spawn(async move |this, cx| {
            let result = bg
                .spawn(async move { arkor_core::backup::create(&dest, &prefixes, "manual") })
                .await;
            let _ = this.update(cx, |this, cx| {
                this.status = Some(match result {
                    Ok((file, _)) => format!(
                        "{} {}",
                        this.tr("Backup written:", "Yedek yazıldı:"),
                        file.display()
                    )
                    .into(),
                    Err(e) => format!("{e:#}").into(),
                });
                cx.notify();
            });
        })
        .detach();
    }

    fn render_backup(&mut self, cx: &mut Context<Self>) -> Div {
        let b = self.global.backup.clone();
        let every = |ix: usize, days: u32, label: &'static str, cx: &mut Context<Self>| {
            widgets::chip(("backup-every", ix), label, b.every_days == days).on_click(cx.listener(
                move |this, _, _, cx| {
                    this.global.backup.every_days = days;
                    this.save();
                    cx.notify();
                },
            ))
        };
        use super::style::{self, pal};
        let row = |title: &'static str, desc: String, right: gpui::AnyElement| {
            style::row(title, desc, Some(right)).into_any_element()
        };
        let chips = div()
            .flex()
            .flex_wrap()
            .gap_2()
            .child(every(0, 0, self.tr("Off", "Kapalı"), cx))
            .child(every(1, 1, self.tr("Daily", "Günlük"), cx))
            .child(every(2, 7, self.tr("Weekly", "Haftalık"), cx))
            .child(every(3, 30, self.tr("Monthly", "Aylık"), cx));
        // The newest backup in the folder: when and how big.
        let last = std::fs::read_dir(b.dest_dir())
            .ok()
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|e| {
                let m = e.metadata().ok()?;
                let at = m.modified().ok()?;
                m.is_file().then_some((at, m.len()))
            })
            .max_by_key(|(t, _)| *t);
        let last_text = match last {
            Some((t, size)) => {
                let secs = t.elapsed().map(|d| d.as_secs()).unwrap_or(0);
                format!(
                    "{}  ·  {}",
                    super::game_page::ago(secs, self.global.language),
                    arkor_launch::progress::human_bytes(size)
                )
            }
            None => self.tr("None yet.", "Henüz yok.").to_string(),
        };
        let mut rows = vec![
            row(
                self.tr("Back up my settings", "Ayarlarımı yedekle"),
                self.tr(
                    "Game profiles and Arkor's settings, on their own. Checked when Arkor starts.",
                    "Oyun profilleri ve Arkor ayarları, kendiliğinden. Arkor açılırken kontrol edilir.",
                )
                .into(),
                chips.into_any_element(),
            ),
        ];
        if b.every_days > 0 {
            rows.push(row(
                self.tr("Keep", "Sakla"),
                self.tr(
                    "Older automatic backups are deleted.",
                    "Daha eski otomatik yedekler silinir.",
                )
                .into(),
                widgets::stepper_control(
                    b.keep.to_string(),
                    widgets::step_button("keep-", "−").on_click(cx.listener(|this, _, _, cx| {
                        this.global.backup.keep = this.global.backup.keep.saturating_sub(1).max(1);
                        this.save();
                        cx.notify();
                    })),
                    widgets::step_button("keep+", "+").on_click(cx.listener(|this, _, _, cx| {
                        this.global.backup.keep = (this.global.backup.keep + 1).min(50);
                        this.save();
                        cx.notify();
                    })),
                )
                .into_any_element(),
            ));
        }
        rows.push(row(
            self.tr("Last backup", "Son yedek"),
            last_text,
            style::tag(
                if last.is_some() { self.tr("Done", "Tamamlandı") } else { self.tr("None", "Yok") },
                pal::accent(),
            )
            .into_any_element(),
        ));
        rows.push(row(
            self.tr("Backup folder", "Yedekleme klasörü"),
            b.dest_dir().display().to_string(),
            style::go_button("backup-dest", self.tr("Change", "Değiştir"))
                .on_click(cx.listener(|this, _, _, cx| {
                    let title = this.tr("Choose the backup folder", "Yedek klasörünü seç");
                    this.prompt_path(true, title, cx, |this, path, _| {
                        this.global.backup.dest = Some(path);
                        this.save();
                    });
                }))
                .into_any_element(),
        ));
        rows.push(row(
            self.tr("Include Arkor's prefixes", "Arkor'un prefix'lerini dahil et"),
            self.tr(
                "Game installs inside them make the file large.",
                "İçlerindeki oyun kurulumları dosyayı büyütür.",
            )
            .into(),
            widgets::switch(self.backup_prefixes)
                .id("backup-prefixes")
                .cursor_pointer()
                .on_click(cx.listener(|this, _, _, cx| {
                    this.backup_prefixes = !this.backup_prefixes;
                    cx.notify();
                }))
                .into_any_element(),
        ));
        rows.push(row(
            self.tr("Use on another computer", "Başka bir bilgisayarda kullan"),
            self.tr("Sync your settings between devices.", "Ayarlarını cihazların arasında eşitle.").into(),
            style::go_button("backup-sync", self.tr("Sync", "Eşitleme"))
                .on_click(cx.listener(|this, _, _, cx| {
                    this.open(Some("settings#privacy"));
                    cx.notify();
                }))
                .into_any_element(),
        ));
        if let Some(ix) = self.recent_games().first().copied()
            && let Some(g) = self.games.get(ix)
        {
            rows.push(row(
                self.tr("Game saves", "Oyun kayıtlarını ara"),
                self.tr(
                    "Manage save backups on the game's own page.",
                    "İlerleme yedeklerini ilgili oyun sayfasından yönet.",
                )
                .into(),
                style::go_button("backup-game", g.name.clone())
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.select(super::Selection::Game(ix), cx);
                    }))
                    .into_any_element(),
            ));
        }
        let now_card = div()
            .flex()
            .flex_col()
            .gap_4()
            .child(style::rows_card(None, rows))
            .child(
                div().flex().child(
                    style::icon_label_button(
                        "backup-now",
                        "hard-drive",
                        self.tr("Back up now", "Şimdi yedekle"),
                        true,
                    )
                    .on_click(cx.listener(|this, _, _, cx| this.backup_now(cx))),
                ),
            );
        let auto = div();
        let card = widgets::section(self.tr("Restore", "Geri yükle"));
        let restore = match self.restore_pending.clone() {
            None => card.child(
                div().flex().child(
                    widgets::chip("backup-restore", self.tr("Restore…", "Geri yükle…"), false)
                        .on_click(cx.listener(|this, _, _, cx| {
                            let title = this.tr("Choose an Arkor backup", "Bir Arkor yedeği seç");
                            this.prompt_path(false, title, cx, |this, path, _| {
                                this.restore_pending = Some(path)
                            });
                        })),
                ),
            ),
            Some(file) => card
                .child(div().text_sm().text_color(ACCENT()).child(format!(
                    "{} {} ",
                    self.tr(
                        "Replace the current settings and library with",
                        "Mevcut ayarları ve kütüphaneyi şununla değiştir:"
                    ),
                    file.display()
                )))
                .child(
                    div()
                        .flex()
                        .gap_2()
                        .child(
                            widgets::chip("restore-yes", self.tr("Restore", "Geri yükle"), true)
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    let result = arkor_core::backup::restore(&file);
                                    this.restore_pending = None;
                                    if result.is_ok() {
                                        this.global = arkor_core::Global::load_or_import()
                                            .unwrap_or_default();
                                        this.reload_games();
                                    }
                                    this.report(result);
                                    cx.notify();
                                })),
                        )
                        .child(
                            widgets::chip("restore-no", self.tr("Cancel", "Vazgeç"), false)
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.restore_pending = None;
                                    cx.notify();
                                })),
                        ),
                ),
        };
        div()
            .flex()
            .flex_col()
            .gap_4()
            .child(now_card)
            .child(auto)
            .child(restore)
    }
}

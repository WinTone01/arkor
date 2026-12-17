//! A game's own page: its picture with Play, three shortcuts (saves, quick settings, how it
//! starts), what is known about it and where the user is with it. Its settings are one
//! click away, on the game's settings overview, one card per area.

use arkor_core::library::{GameKind, LibraryGame};
use gpui::prelude::FluentBuilder;
use gpui::{Context, Div, FontWeight, Hsla, SharedString, div, linear_color_stop, linear_gradient, prelude::*, px};

use super::console::Art;
use super::cover_art;
use super::features::GameTab;
use super::style::{self, pal};
use super::Library;

impl Library {
    /// Opens one area of the game's settings (from its overview or a shortcut).
    pub(super) fn open_game_tab(&mut self, tab: GameTab, cx: &mut Context<Self>) {
        if tab == GameTab::Overview {
            self.open_game_hub(false, cx);
            return;
        }
        self.game_ui.from_page = false;
        self.game_tab = tab;
        self.game_ui.hub = false;
        self.game_ui.group = None;
        self.game_ui.settings = true;
        self.feature_query.clear();
        self.fields.inputs.remove("feature-search");
        cx.notify();
    }

    /// Opens the game's folder; when its disk is not mounted, offers to mount it first.
    pub(super) fn open_game_folder(&mut self, dir: std::path::PathBuf, cx: &mut Context<Self>) {
        if dir.exists() {
            let _ = std::process::Command::new("xdg-open").arg(&dir).spawn();
            return;
        }
        let bg = cx.background_executor().clone();
        let look = dir.clone();
        cx.spawn(async move |this, cx| {
            let drive = bg
                .spawn(async move {
                    arkor_launch::admin::missing_disk(
                        std::slice::from_ref(&look),
                        &arkor_launch::admin::drives(),
                    )
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                match drive {
                    Some(d) => this.game_ui.mount_offer = Some((d, dir)),
                    None => {
                        this.status = Some(
                            format!(
                                "{} {}",
                                this.tr("The game's folder is not there:", "Oyunun klasörü yok:"),
                                dir.display()
                            )
                            .into(),
                        );
                        this.sound(super::sounds::Sound::Error);
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Mounts the disk offered by "Open folder" (the desktop asks for what it needs), then
    /// opens the folder.
    fn mount_offered(&mut self, cx: &mut Context<Self>) {
        let Some((drive, dir)) = self.game_ui.mount_offer.take() else {
            return;
        };
        self.status = Some(self.tr("Mounting the game's disk…", "Oyunun diski bağlanıyor…").into());
        cx.notify();
        let bg = cx.background_executor().clone();
        cx.spawn(async move |this, cx| {
            let result = bg
                .spawn(async move { arkor_launch::admin::mount_asking(&drive.disk) })
                .await;
            let _ = this.update(cx, |this, cx| {
                match result {
                    Ok(()) if dir.exists() => {
                        this.status = None;
                        let _ = std::process::Command::new("xdg-open").arg(&dir).spawn();
                    }
                    Ok(()) => {
                        this.status = Some(
                            this.tr(
                                "The disk is mounted, but the game's folder is not where it was.",
                                "Disk bağlandı ama oyunun klasörü eski yerinde değil.",
                            )
                            .into(),
                        );
                    }
                    Err(e) => {
                        this.status = Some(format!("{e:#}").into());
                        this.sound(super::sounds::Sound::Error);
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// "Its disk is not mounted: mount it?" under the picture.
    fn mount_offer_card(&self, cx: &mut Context<Self>) -> Option<Div> {
        let (drive, _) = self.game_ui.mount_offer.as_ref()?;
        let name = if drive.disk.label.is_empty() {
            drive.disk.path.clone()
        } else {
            drive.disk.label.clone()
        };
        Some(
            style::card()
                .p(px(18.))
                .flex()
                .items_center()
                .gap(px(14.))
                .child(
                    div()
                        .size(px(40.))
                        .flex_none()
                        .rounded(px(10.))
                        .bg(pal::accent_soft())
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(style::icon("hard-drive", 19., pal::accent_light())),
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
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(pal::text())
                                .child(format!(
                                    "{} ({name})",
                                    self.tr("The game's disk is not mounted", "Oyunun diski bağlı değil")
                                )),
                        )
                        .child(div().text_sm().text_color(pal::muted()).child(self.tr(
                            "Mount it to open the game's folder. Your computer may ask for your password.",
                            "Oyunun klasörünü açmak için diski bağla. Bilgisayarın şifreni sorabilir.",
                        ))),
                )
                .child(
                    style::button("mount-cancel", self.tr("Not now", "Şimdi değil"), false)
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.game_ui.mount_offer = None;
                            cx.notify();
                        })),
                )
                .child(
                    style::button("mount-disk", self.tr("Mount the disk", "Diski bağla"), true)
                        .on_click(cx.listener(|this, _, _, cx| this.mount_offered(cx))),
                ),
        )
    }

    /// An area opened straight from the game's page: back returns to the page.
    pub(super) fn open_game_tab_from_page(&mut self, tab: GameTab, cx: &mut Context<Self>) {
        self.open_game_tab(tab, cx);
        self.game_ui.from_page = true;
    }

    /// The game's settings overview (or back to its page with `false`).
    pub(super) fn open_game_hub(&mut self, open: bool, cx: &mut Context<Self>) {
        self.game_ui.from_page = false;
        self.game_ui.hub = open;
        self.game_ui.settings = false;
        self.game_tab = GameTab::Overview;
        self.game_ui.group = None;
        self.feature_query.clear();
        self.fields.inputs.remove("feature-search");
        cx.notify();
    }

    /// The wide picture of the game (a store's, SteamGridDB's, or its cover).
    fn game_picture(&mut self, entry: &LibraryGame, cx: &mut Context<Self>) -> Option<(std::path::PathBuf, cover_art::Size)> {
        self.console_behind(&Art::Game(entry.id.clone()), cx)
            .map(|b| (b.path, b.size))
    }

    /// The top of the game page: the picture, the name, how long it was played, and Play.
    fn game_banner(&mut self, entry: &LibraryGame, cx: &mut Context<Self>) -> Div {
        let game_id = entry.game_id();
        let running = self.running.contains_key(&game_id.to_string());
        let (secs, last) = self.playtime(&game_id);
        let white = gpui::white();
        let ink = Hsla::from(gpui::rgb(0x0b0b12));
        let mut tags = div().flex().flex_wrap().items_center().gap(px(10.)).text_sm();
        tags = tags.child(
            div()
                .px(px(8.))
                .py(px(3.))
                .rounded(px(6.))
                .bg(Hsla::from(gpui::rgb(0x38353f)).opacity(0.9))
                .text_xs()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(white)
                .child(self.short_kind_of(entry)),
        );
        let genres: Vec<String> = self.genres_of(&entry.id).into_iter().take(2).collect();
        let mut kind_line = genres.join("   /   ");
        if kind_line.is_empty()
            && let Some(cat) = &entry.category
        {
            kind_line = cat.clone();
        }
        if !kind_line.is_empty() {
            tags = tags.child(
                div()
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(white.opacity(0.9))
                    .child(kind_line),
            );
        }
        let played = if secs > 0 {
            format!(
                "{} {}",
                arkor_core::stats::format_duration(secs),
                self.tr("played", "oynadın")
            )
        } else {
            self.tr("Not played yet", "Henüz oynanmadı").to_string()
        };
        let mut facts = played;
        if let Some(last) = last {
            facts.push_str(&format!(
                "     ·     {} {}",
                self.tr("Last played", "Son oynama"),
                super::game_page::ago(
                    arkor_core::stats::now().saturating_sub(last),
                    self.global.language
                )
            ));
        }
        let play = style::button("play", SharedString::default(), true)
            .h(px(50.))
            .min_w(px(156.))
            .px(px(22.))
            .gap(px(10.))
            .text_size(px(15.))
            .child(style::icon(
                if running { "square" } else { "play" },
                17.,
                pal::on_accent(),
            ))
            .child(if running {
                self.tr("Stop", "Durdur")
            } else {
                self.t().play
            })
            .on_click(cx.listener(|this, _, _, cx| this.toggle_play(cx)));
        let glass = |id: &'static str, icon: &'static str, color: Hsla| {
            div()
                .id(id)
                .size(px(50.))
                .flex_none()
                .rounded(px(10.))
                .bg(Hsla::from(gpui::rgb(0x393642)).opacity(0.85))
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .hover(|s| s.bg(Hsla::from(gpui::rgb(0x4a4655)).opacity(0.95)))
                .child(style::icon(icon, 20., color))
        };
        let fav = entry.favorite;
        let folder = self.selected_game().and_then(|g| g.install_dir.clone());
        let fav_tip: SharedString = if fav {
            self.tr("Remove from favourites", "Favorilerden çıkar")
        } else {
            self.tr("Add to favourites", "Favorilere ekle")
        }
        .into();
        let folder_tip: SharedString = self.tr("Open the game's folder", "Oyun klasörünü aç").into();
        let buttons = div()
            .flex()
            .items_center()
            .gap(px(10.))
            .child(play)
            .child(
                glass(
                    "fav",
                    "heart",
                    if fav {
                        Hsla::from(gpui::rgb(0xff8e9c))
                    } else {
                        white
                    },
                )
                .tooltip(move |_, cx| super::widgets::tip(fav_tip.clone(), cx))
                .on_click(cx.listener(|this, _, _, cx| {
                    this.edit_entry(|g| g.favorite = !g.favorite);
                    this.apply_filter();
                    cx.notify();
                })),
            )
            .child(
                glass("game-settings", "settings-2", white)
                    .tooltip({
                        let t: SharedString = self.tr("Settings", "Ayarlar").into();
                        move |_, cx| super::widgets::tip(t.clone(), cx)
                    })
                    .on_click(cx.listener(|this, _, _, cx| this.open_game_hub(true, cx))),
            )
            .children(folder.map(|dir| {
                glass("open-folder", "folder-open", white)
                    .tooltip(move |_, cx| super::widgets::tip(folder_tip.clone(), cx))
                    .on_click(cx.listener(move |this, _, _, cx| this.open_game_folder(dir.clone(), cx)))
            }));
        let picture = self.game_picture(entry, cx);
        let mut banner = div()
            .relative()
            .h(px(310.))
            .w_full()
            .rounded(px(16.))
            .overflow_hidden()
            .bg(ink);
        if let Some((path, size)) = picture {
            let wide = matches!(size, cover_art::Size::Wide);
            banner = banner.child(
                div()
                    .absolute()
                    .inset_0()
                    .when(!wide, |d| d.opacity(0.55))
                    .child(cover_art::backdrop(path, size, 16.).size_full()),
            );
        }
        banner
            .child(
                div().absolute().inset_0().bg(linear_gradient(
                    90.,
                    linear_color_stop(ink.opacity(0.88), 0.),
                    linear_color_stop(ink.opacity(0.0), 0.75),
                )),
            )
            .child(
                div()
                    .absolute()
                    .inset_0()
                    .px(px(38.))
                    .py(px(40.))
                    .flex()
                    .flex_col()
                    .justify_center()
                    .gap(px(18.))
                    .text_color(white)
                    .child(tags)
                    .child(
                        div()
                            .max_w(px(640.))
                            .text_size(px(52.))
                            .line_height(px(60.))
                            .font_weight(FontWeight::BOLD)
                            .truncate()
                            .child(entry.name.clone()),
                    )
                    .child(
                        div()
                            .text_size(px(16.))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(white.opacity(0.92))
                            .child(facts),
                    )
                    .child(div().pt(px(4.)).child(buttons)),
            )
    }

    /// When the game's saves were last kept.
    fn saves_note(&self, _entry: &LibraryGame) -> String {
        let latest = self
            .saves_shown()
            .and_then(|i| i.copies.iter().map(|c| c.saved.unwrap_or(c.time)).max())
            .or_else(|| {
                self.saves
                    .local
                    .as_ref()
                    .and_then(|l| l.copies.iter().map(|c| c.saved.unwrap_or(c.time)).max())
            });
        match latest {
            Some(at) => format!("{} {}", self.tr("Last copy", "Son yedek"), self.saves_when(at)),
            None => self.tr("Copies and cloud", "Yedekler ve bulut").to_string(),
        }
    }

    fn short_kind_of(&self, game: &LibraryGame) -> &'static str {
        match game.kind {
            GameKind::Windows => "Windows",
            GameKind::Linux => "Linux",
            GameKind::Steam { .. } => "Steam",
            GameKind::Epic { .. } => "Epic Games",
            GameKind::Amazon { .. } => "Amazon",
            GameKind::Emulated { .. } => self.tr("Emulator", "Emülatör"),
        }
    }

    /// A card that opens a part of the game: an icon tile, a name and what is there now.
    fn shortcut_card(
        id: &'static str,
        icon: &'static str,
        title: &'static str,
        note: impl Into<SharedString>,
    ) -> gpui::Stateful<Div> {
        style::card()
            .id(id)
            .flex_1()
            .min_w(px(220.))
            .h(px(84.))
            .px(px(18.))
            .flex()
            .items_center()
            .gap(px(14.))
            .cursor_pointer()
            .hover(|s| s.border_color(pal::accent().opacity(0.55)))
            .child(
                div()
                    .size(px(42.))
                    .flex_none()
                    .rounded(px(10.))
                    .bg(pal::accent_soft())
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(style::icon(icon, 20., pal::accent_light())),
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
                            .text_size(px(16.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(title),
                    )
                    .child(
                        div()
                            .truncate()
                            .text_sm()
                            .text_color(pal::muted())
                            .child(note.into()),
                    ),
            )
            .child(style::icon("chevron-right", 17., pal::muted()))
    }

    /// The three shortcuts under the picture.
    fn game_shortcuts(&mut self, entry: &LibraryGame, cx: &mut Context<Self>) -> Div {
        let applicable = self.applicable(entry);
        let on: Vec<&'static str> = applicable
            .iter()
            .filter(|f| f.active.is_some_and(|a| a(self)))
            .map(|f| self.feature_name(f))
            .collect();
        let quick_note = match on.len() {
            0 => self.tr("Nothing switched on", "Hiçbiri açık değil").to_string(),
            1 => format!("{} {}", on[0], self.tr("on", "açık")),
            n => format!("{}, +{} {}", on[0], n - 1, self.tr("more on", "açık daha")),
        };
        let saves_note = self.saves_note(entry);
        let launch_note = match &entry.kind {
            GameKind::Steam { .. } => self.tr("Opens with Steam", "Steam ile açılır").to_string(),
            GameKind::Epic { .. } | GameKind::Amazon { .. } => {
                self.tr("Opens with its store's tools", "Mağazasının araçlarıyla açılır").to_string()
            }
            GameKind::Emulated { .. } => self.tr("Opens in its emulator", "Emülatöründe açılır").to_string(),
            GameKind::Linux => self.tr("Runs natively", "Doğrudan çalışır").to_string(),
            GameKind::Windows => self.tr("Runs with Proton", "Proton ile çalışır").to_string(),
        };
        div()
            .flex()
            .flex_wrap()
            .gap(px(16.))
            .child(
                Self::shortcut_card("sc-saves", "circle-check", self.tr("Game saves", "Oyun kayıtları"), saves_note)
                    .on_click(cx.listener(|this, _, _, cx| this.open_game_tab_from_page(GameTab::Game, cx))),
            )
            .child(
                Self::shortcut_card(
                    "sc-settings",
                    "settings-2",
                    self.tr("Settings", "Ayarlar"),
                    quick_note,
                )
                .on_click(cx.listener(|this, _, _, cx| this.open_game_hub(true, cx))),
            )
            .child(
                Self::shortcut_card("sc-launch", "play", self.tr("Launch", "Başlatma"), launch_note)
                    .on_click(cx.listener(|this, _, _, cx| this.open_game_tab_from_page(GameTab::Launch, cx))),
            )
    }

    /// The game page itself.
    pub(super) fn render_game_overview(&mut self, entry: &LibraryGame, cx: &mut Context<Self>) -> Div {
        let banner = self.game_banner(entry, cx);
        let shortcuts = self.game_shortcuts(entry, cx);
        let (progress, about) = self.render_about(cx);
        let wide = self.viewport_w >= 1180.;
        let cards = if wide {
            div()
                .flex()
                .items_start()
                .gap(px(22.))
                .children(about.map(|a| div().flex_1().min_w_0().child(a)))
                .children(progress.map(|p| div().w(px(348.)).flex_none().child(p)))
        } else {
            div()
                .flex()
                .flex_col()
                .gap(px(16.))
                .children(about)
                .children(progress)
        };
        div()
            .flex()
            .flex_col()
            .gap(px(22.))
            .child(banner)
            .children(self.mount_offer_card(cx))
            .children(self.render_now_playing(cx))
            .children(self.render_saves_question(cx))
            .child(shortcuts)
            .child(cards)
            .child(
                div()
                    .flex()
                    .justify_between()
                    .text_size(px(15.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(pal::accent_light())
                    .child(
                        div()
                            .id("edit-in-library")
                            .cursor_pointer()
                            .hover(|s| s.underline())
                            .child(self.tr("Edit in the library", "Kütüphanede düzenle"))
                            .on_click(cx.listener(|this, _, _, cx| this.open_game_tab_from_page(GameTab::Game, cx))),
                    )
                    .child(
                        div()
                            .id("not-starting")
                            .cursor_pointer()
                            .hover(|s| s.underline())
                            .child(self.tr("Game won't start?", "Oyun açılmıyor mu?"))
                            .on_click(cx.listener(|this, _, _, cx| this.open_game_tab_from_page(GameTab::Help, cx))),
                    ),
            )
    }

    /// The game's settings overview: one card per area that has something for this game.
    pub(super) fn render_game_hub(&mut self, entry: &LibraryGame, cx: &mut Context<Self>) -> Div {
        let applicable = self.applicable(entry);
        let tabs: Vec<GameTab> = GameTab::ALL
            .into_iter()
            .filter(|t| *t != GameTab::Overview && applicable.iter().any(|f| f.tab == *t))
            .collect();
        let per_row = if self.viewport_w >= 1180. { 3 } else if self.viewport_w >= 860. { 2 } else { 1 };
        let mut grid = div().flex().flex_col().gap(px(16.));
        let mut row = div().flex().gap(px(16.));
        let mut n = 0;
        for (ix, tab) in tabs.iter().copied().enumerate() {
            let on = applicable
                .iter()
                .filter(|f| f.tab == tab && f.active.is_some_and(|a| a(self)))
                .count();
            let card = style::card()
                .id(("game-area", ix))
                .flex_1()
                .min_w(px(220.))
                .p(px(21.))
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
                        .mb(px(10.))
                        .child(
                            div()
                                .size(px(38.))
                                .rounded(px(9.))
                                .bg(pal::accent_soft())
                                .flex()
                                .items_center()
                                .justify_center()
                                .child(style::icon(tab.icon(), 19., pal::accent_light())),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(8.))
                                .when(on > 0 && tab != GameTab::Overview, |d| {
                                    d.child(style::tag(
                                        format!("{on} {}", self.tr("on", "açık")),
                                        pal::accent_light(),
                                    ))
                                })
                                .child(style::icon("chevron-right", 17., pal::muted())),
                        ),
                )
                .child(
                    div()
                        .text_size(px(18.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(tab.name(self)),
                )
                .child(
                    div()
                        .text_sm()
                        .text_color(pal::muted())
                        .child(tab.short(self)),
                )
                .on_click(cx.listener(move |this, _, _, cx| this.open_game_tab(tab, cx)));
            row = row.child(card);
            n += 1;
            if n == per_row {
                grid = grid.child(row);
                row = div().flex().gap(px(16.));
                n = 0;
            }
        }
        if n > 0 {
            for _ in n..per_row {
                row = row.child(div().flex_1().min_w(px(220.)));
            }
            grid = grid.child(row);
        }
        // What is switched on for this game, each one a way to its settings.
        let mut on_tags = div().flex().flex_wrap().gap(px(8.));
        let mut any_on = false;
        for f in &applicable {
            if f.active.is_some_and(|active| active(self)) {
                any_on = true;
                let (tab, fid) = (f.tab, f.id);
                on_tags = on_tags.child(
                    style::pill(("on-tag", f.id.len() * 31 + f.id.as_bytes()[0] as usize), false)
                        .bg(pal::accent_soft())
                        .text_color(pal::accent_light())
                        .child(style::icon(f.icon, 14., pal::accent_light()))
                        .child(self.feature_name(f))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.open_feature(tab, fid);
                            this.game_ui.settings = true;
                            cx.notify();
                        })),
                );
            }
        }
        let on_row = any_on.then(|| {
            div()
                .flex()
                .flex_col()
                .gap(px(10.))
                .child(
                    div()
                        .text_sm()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(pal::muted())
                        .child(self.tr("Switched on", "Açık olanlar")),
                )
                .child(on_tags)
        });
        let title = format!("{} {}", entry.name, self.tr("settings", "ayarları"));
        div()
            .flex()
            .flex_col()
            .gap(px(24.))
            .child(
                div().flex().child(
                    style::back_link("hub-back", entry.name.clone())
                        .on_click(cx.listener(|this, _, _, cx| this.open_game_hub(false, cx))),
                ),
            )
            .child(Self::header(
                title,
                format!(
                    "{} {}",
                    self.tr("Changes here are kept for", "Yaptığın değişiklikler yalnızca"),
                    if self.global.language == arkor_core::Language::Tr {
                        format!("{} için kaydedilir.", entry.name)
                    } else {
                        format!("{} only.", entry.name)
                    }
                ),
            ))
            .children(on_row)
            .child(grid)
    }
}

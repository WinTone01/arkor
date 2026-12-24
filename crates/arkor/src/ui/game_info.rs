//! The game page's "About" card: the user's rating and where they are with the game, and
//! what is known about it (see `arkor_launch::info`): description, genres, how it is played,
//! developer, release, age ratings, screenshots and trailers. Settings → Integrations turns
//! the look-ups off and holds the user's IGDB application.

use std::collections::HashMap;
use std::path::PathBuf;

use arkor_core::library::PlayStatus;
use arkor_launch::info::{self, GameInfo};
use gpui::prelude::FluentBuilder;
use gpui::{Context, Div, ObjectFit, div, img, prelude::*, px};

use super::style::{self, pal};
use super::{Library, widgets};

/// A picture of the game: its file, what it opens, whether it is a trailer.
type Picture = (PathBuf, String, bool);

#[derive(Default)]
pub(super) struct InfoUi {
    /// What is known, by library entry (an error as text).
    pub(super) known: HashMap<String, Result<Option<GameInfo>, String>>,
    pictures: HashMap<String, Vec<Picture>>,
    /// What GOG counted for GOG games: minutes and achievements (an error as text).
    gog: HashMap<String, Result<(u64, Vec<arkor_launch::shops::gog::Achievement>), String>>,
    /// Achievements from files on this computer (Goldberg, RPCS3, shadPS4), read once.
    local: HashMap<String, Option<(&'static str, Vec<arkor_launch::shops::gog::Achievement>)>>,
}

impl Library {
    pub(super) fn status_name(&self, s: PlayStatus) -> &'static str {
        match s {
            PlayStatus::PlanToPlay => self.tr("Plan to play", "Oynanacak"),
            PlayStatus::Playing => self.tr("Playing", "Oynuyorum"),
            PlayStatus::OnHold => self.tr("On hold", "Ara verdim"),
            PlayStatus::Beaten => self.tr("Beaten", "Bitirdim"),
            PlayStatus::Abandoned => self.tr("Abandoned", "Bıraktım"),
        }
    }

    /// Looks the game up in the background (once per session; the answer is kept a month).
    fn info_load(&mut self, cx: &mut Context<Self>) {
        let Some(game) = self.entry().cloned() else {
            return;
        };
        if cfg!(test) || self.global.no_game_info || self.info.known.contains_key(&game.id) {
            return;
        }
        if let Some(c) = info::cached(&game.id) {
            self.info.known.insert(game.id.clone(), Ok(c.clone()));
            if let Some(i) = c {
                self.info_translate(&game.id, cx);
                self.info_pictures(&game.id, i, cx);
            }
            return;
        }
        self.info.known.insert(game.id.clone(), Ok(None));
        let bg = cx.background_executor().clone();
        cx.spawn(async move |this, cx| {
            let id = game.id.clone();
            let found = bg
                .spawn(async move { info::lookup(&game).map_err(|e| format!("{e:#}")) })
                .await;
            let _ = this.update(cx, |this, cx| {
                if let Ok(Some(i)) = &found {
                    this.info_pictures(&id, i.clone(), cx);
                }
                this.info.known.insert(id.clone(), found);
                this.info_translate(&id, cx);
                cx.notify();
            });
        })
        .detach();
    }

    /// In Turkish: asks Steam for the description in Turkish, once (it is kept with the rest).
    fn info_translate(&mut self, id: &str, cx: &mut Context<Self>) {
        if self.global.language != arkor_core::Language::Tr
            || !matches!(self.info.known.get(id), Some(Ok(Some(i))) if i.wants_turkish())
        {
            return;
        }
        let bg = cx.background_executor().clone();
        let id = id.to_string();
        cx.spawn(async move |this, cx| {
            let key = id.clone();
            let found = bg.spawn(async move { info::add_turkish(&key) }).await;
            let _ = this.update(cx, |this, cx| match found {
                Ok(Some(i)) => {
                    this.info.known.insert(id, Ok(Some(i)));
                    cx.notify();
                }
                Ok(None) => {}
                // The English text stays; asked again the next time Arkor runs.
                Err(e) => eprintln!("arkor: the Turkish description of {id}: {e:#}"),
            });
        })
        .detach();
    }

    fn info_pictures(&mut self, id: &str, i: GameInfo, cx: &mut Context<Self>) {
        let bg = cx.background_executor().clone();
        let id = id.to_string();
        cx.spawn(async move |this, cx| {
            let key = id.clone();
            let pics = bg.spawn(async move { info::pictures(&key, &i) }).await;
            let _ = this.update(cx, |this, cx| {
                this.info.pictures.insert(id, pics);
                cx.notify();
            });
        })
        .detach();
    }

    fn set_rating(&mut self, stars: Option<u8>, cx: &mut Context<Self>) {
        self.edit_entry(|g| g.rating = stars);
        cx.notify();
    }

    fn set_status(&mut self, status: Option<PlayStatus>, cx: &mut Context<Self>) {
        if let Some(id) = self.entry().map(|e| e.game_id().to_string()) {
            arkor_core::stats::record_status(&id, status);
        }
        self.edit_entry(|g| g.status = status);
        cx.notify();
    }

    /// A genre or way of playing, as the stores name them, in the user's language.
    pub(super) fn genre_name(&self, name: &str) -> String {
        let tr = match name.to_lowercase().as_str() {
            "action" => "Aksiyon",
            "adventure" => "Macera",
            "casual" => "Gündelik",
            "early access" => "Erken erişim",
            "free to play" => "Ücretsiz",
            "indie" => "Bağımsız",
            "massively multiplayer" => "Devasa çok oyunculu",
            "racing" => "Yarış",
            "rpg" | "role-playing (rpg)" => "Rol yapma",
            "simulation" | "simulator" => "Simülasyon",
            "sports" | "sport" => "Spor",
            "strategy" => "Strateji",
            "puzzle" => "Bulmaca",
            "fighting" => "Dövüş",
            "shooter" => "Nişancı",
            "single-player" | "single player" => "Tek kişilik",
            "multi-player" | "multiplayer" => "Çok oyunculu",
            "co-op" | "co-operative" => "Eşli",
            "online co-op" => "Çevrimiçi eşli",
            "online pvp" => "Çevrimiçi PvP",
            _ => return name.to_string(),
        };
        if self.global.language == arkor_core::Language::Tr {
            tr.to_string()
        } else {
            name.to_string()
        }
    }

    /// Steam's "11 May, 2023" with the month in the user's language; others as they are.
    fn release_date(&self, date: &str) -> String {
        if self.global.language != arkor_core::Language::Tr {
            return date.to_string();
        }
        turkish_date(date).unwrap_or_else(|| date.to_string())
    }

    /// The genres and ways of playing known for a game.
    pub(super) fn genres_of(&self, id: &str) -> Vec<String> {
        match self.info.known.get(id) {
            Some(Ok(Some(i))) => i.genres.iter().chain(&i.modes).cloned().collect(),
            _ => Vec::new(),
        }
    }

    /// Every genre and way of playing in the library, most common first.
    pub(super) fn library_genres(&self) -> Vec<String> {
        let mut count: HashMap<String, usize> = HashMap::new();
        for g in &self.library.games {
            for x in self.genres_of(&g.id) {
                *count.entry(x).or_default() += 1;
            }
        }
        let mut v: Vec<(String, usize)> = count.into_iter().collect();
        v.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
        v.into_iter().map(|(g, _)| g).collect()
    }

    /// At start: what is known about every game (kept answers at once, the rest looked up
    /// one by one, gently), for the genre shelves.
    pub(super) fn info_fill_all(&mut self, cx: &mut Context<Self>) {
        if cfg!(test) || self.global.no_game_info {
            return;
        }
        let games = self.library.games.clone();
        let bg = cx.background_executor().clone();
        cx.spawn(async move |this, cx| {
            let (kept, missing): (Vec<_>, Vec<_>) = bg
                .spawn(async move {
                    let mut kept = Vec::new();
                    let mut missing = Vec::new();
                    for g in games {
                        match info::cached(&g.id) {
                            Some(i) => kept.push((g.id.clone(), i)),
                            None => missing.push(g),
                        }
                    }
                    (kept, missing)
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                for (id, i) in kept {
                    this.info.known.entry(id).or_insert(Ok(i));
                }
                this.apply_filter();
                cx.notify();
            });
            for game in missing {
                bg.timer(std::time::Duration::from_millis(1500)).await;
                let id = game.id.clone();
                let found = bg
                    .spawn(async move { info::lookup(&game).map_err(|e| format!("{e:#}")) })
                    .await;
                let stop = this
                    .update(cx, |this, cx| {
                        this.info.known.entry(id).or_insert(found);
                        cx.notify();
                        this.global.no_game_info
                    })
                    .unwrap_or(true);
                if stop {
                    break;
                }
            }
        })
        .detach();
    }

    /// The GOG product id of a library game (`gog:<id>` origin), if it is one.
    fn gog_product(entry: &arkor_core::library::LibraryGame) -> Option<String> {
        let o = entry.origin.as_deref()?;
        let id = o.strip_prefix("gog:")?;
        id.chars()
            .all(|c| c.is_ascii_digit())
            .then(|| id.to_string())
    }

    /// GOG's play time and achievements of a GOG game (read once in the background).
    fn gog_part(
        &mut self,
        entry: &arkor_core::library::LibraryGame,
        cx: &mut Context<Self>,
    ) -> Option<Div> {
        let product = Self::gog_product(entry)?;
        if !self.info.gog.contains_key(&entry.id) && !cfg!(test) {
            self.info.gog.insert(entry.id.clone(), Ok((0, Vec::new())));
            let id = entry.id.clone();
            let bg = cx.background_executor().clone();
            cx.spawn(async move |this, cx| {
                let r = bg
                    .spawn(async move {
                        arkor_launch::shops::gog::game_stats(&product).map_err(|e| format!("{e:#}"))
                    })
                    .await;
                let _ = this.update(cx, |this, cx| {
                    this.info.gog.insert(id, r);
                    cx.notify();
                });
            })
            .detach();
        }
        let (minutes, list) = match self.info.gog.get(&entry.id)? {
            Ok(v) => v.clone(),
            Err(e) => return Some(div().child(widgets::label(format!("GOG: {e}")))),
        };
        Some(self.achievement_part(
            "GOG",
            Some(self.duration(minutes * 60)),
            &list,
        ))
    }

    /// Achievements kept in files here (Goldberg, RPCS3, shadPS4), read once in the background.
    fn local_part(
        &mut self,
        entry: &arkor_core::library::LibraryGame,
        cx: &mut Context<Self>,
    ) -> Option<Div> {
        if !self.info.local.contains_key(&entry.id) && !cfg!(test) {
            self.info.local.insert(entry.id.clone(), None);
            let (id, game, prefixes) =
                (entry.id.clone(), entry.clone(), self.global.prefixes_dir());
            let bg = cx.background_executor().clone();
            cx.spawn(async move |this, cx| {
                let r = bg
                    .spawn(async move { arkor_launch::local_achievements::find(&game, &prefixes) })
                    .await;
                let _ = this.update(cx, |this, cx| {
                    this.info.local.insert(id, r);
                    cx.notify();
                });
            })
            .detach();
        }
        let (source, list) = self.info.local.get(&entry.id)?.clone()?;
        Some(self.achievement_part(source, None, &list))
    }

    /// A list of achievements under the name of where they came from.
    fn achievement_part(
        &self,
        source: &str,
        extra: Option<String>,
        list: &[arkor_launch::shops::gog::Achievement],
    ) -> Div {
        let got = list.iter().filter(|a| a.unlocked).count();
        let summary = match extra {
            Some(e) => format!(
                "{e} · {} {got}/{}",
                self.tr("achievements", "başarım"),
                list.len()
            ),
            None => format!(
                "{} {got}/{}",
                self.tr("achievements", "başarım"),
                list.len()
            ),
        };
        let mut part = div().flex().flex_col().gap_2().child(widgets::setting_row(
            source.to_string(),
            summary,
            div(),
        ));
        for a in list.iter().filter(|a| a.unlocked || !a.hidden).take(30) {
            let detail = if a.rarity > 0 {
                format!("{} · %{:.1}", a.description, a.rarity as f32 / 10.)
            } else {
                a.description.clone()
            };
            part = part.child(
                div()
                    .flex()
                    .gap_3()
                    .items_center()
                    .child(style::icon(
                        if a.unlocked { "trophy" } else { "lock" },
                        14.,
                        if a.unlocked {
                            pal::accent()
                        } else {
                            pal::muted()
                        },
                    ))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .child(
                                div()
                                    .text_sm()
                                    .text_color(if a.unlocked {
                                        pal::text()
                                    } else {
                                        pal::muted()
                                    })
                                    .child(a.name.clone()),
                            )
                            .child(div().text_xs().text_color(pal::muted()).child(detail)),
                    ),
            );
        }
        part
    }

    /// The "About" card of the selected game.
    /// The game page's two cards about the game: where the user is with it (stars, status,
    /// achievements) and what is known about it (description, pictures, facts).
    pub(super) fn render_about(&mut self, cx: &mut Context<Self>) -> (Option<Div>, Option<Div>) {
        let Some(entry) = self.entry().cloned() else {
            return (None, None);
        };
        self.info_load(cx);
        let mut card = widgets::section(self.tr("My progress", "İlerlemem"));

        // The user's own: stars and status.
        let rating = entry.rating.unwrap_or(0);
        let mut stars = div().flex().gap_1();
        for n in 1..=5u8 {
            stars = stars.child(
                div()
                    .id(("star", n as usize))
                    .cursor_pointer()
                    .child(style::icon(
                        "star",
                        18.,
                        if n <= rating {
                            pal::accent_light()
                        } else {
                            pal::faint()
                        },
                    ))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        // The same star again clears the rating.
                        this.set_rating((n != rating).then_some(n), cx)
                    })),
            );
        }
        let mut statuses = div().flex().flex_wrap().gap_1();
        for (ix, s) in PlayStatus::ALL.into_iter().enumerate() {
            let on = entry.status == Some(s);
            statuses = statuses.child(
                widgets::chip(("status", ix), self.status_name(s), on).on_click(
                    cx.listener(move |this, _, _, cx| this.set_status((!on).then_some(s), cx)),
                ),
            );
        }
        card = card
            .child(widgets::setting_row(
                self.tr("Your rating", "Puanın"),
                "",
                stars,
            ))
            .child(widgets::setting_row(
                self.tr("Status", "Durum"),
                "",
                statuses,
            ));
        if let Some(local) = self.local_part(&entry, cx) {
            card = card.child(local);
        }
        if let Some(gog) = self.gog_part(&entry, cx) {
            card = card.child(widgets::divider()).child(gog);
        }

        let progress = card;
        let known = self.info.known.get(&entry.id).cloned();
        let Some(Ok(Some(i))) = known else {
            let about = match known {
                Some(Err(e)) => Some(
                    widgets::section(self.tr("About the game", "Oyun hakkında"))
                        .child(widgets::label(e)),
                ),
                _ => None,
            };
            return (Some(progress), about);
        };
        let mut card = widgets::section(self.tr("About the game", "Oyun hakkında"));
        let description = i.description_in(self.global.language);
        if !description.is_empty() {
            card = card.child(
                div()
                    .text_sm()
                    .text_color(pal::muted())
                    .child(description.to_string()),
            );
        }
        let mut tags = div().flex().flex_wrap().gap_1p5();
        for g in i.genres.iter().chain(&i.modes) {
            tags = tags.child(style::tag(self.genre_name(g), pal::accent_light()));
        }
        // One age rating is enough: Europe's, or the first there is.
        if let Some(a) = i.ages.iter().find(|a| a.starts_with("PEGI")).or(i.ages.first()) {
            tags = tags.child(style::tag(a.clone(), pal::muted()));
        }
        card = card.child(tags);
        let mut facts: Vec<(String, String)> = Vec::new();
        if !i.developers.is_empty() {
            facts.push((
                self.tr("Developer", "Geliştirici").into(),
                i.developers.join(", "),
            ));
        }
        if !i.release.is_empty() {
            facts.push((self.tr("Released", "Çıkış").into(), self.release_date(&i.release)));
        }
        if let Some(s) = i.score {
            facts.push((
                self.tr("Critics", "Eleştirmenler").into(),
                format!("{s}/100"),
            ));
        }
        if let Some(h) = i.hours {
            facts.push((self.tr("Length", "Süre").into(), format!("~{h} h")));
        }
        if let Some(b) = &i.beat {
            let h = |m: u32| {
                if m < 90 {
                    format!("{m} {}", self.tr("min", "dk"))
                } else {
                    format!("~{} {}", (m + 30) / 60, self.tr("h", "sa"))
                }
            };
            let mut parts = Vec::new();
            if let Some(m) = b.main {
                parts.push(format!("{} {}", self.tr("Story", "Hikâye"), h(m)));
            }
            if let Some(m) = b.extra {
                parts.push(format!(
                    "{} {}",
                    self.tr("With extras", "Ekstralarla"),
                    h(m)
                ));
            }
            if let Some(m) = b.complete {
                parts.push(format!("{} {}", self.tr("Everything", "Her şeyiyle"), h(m)));
            }
            let played = self.playtime(&entry.game_id()).0 / 60;
            let mut text = format!("{} ({})", parts.join(" · "), b.source);
            if let Some(main) = b.main.filter(|m| *m > 0 && played > 0) {
                let pct = (played as f64 / f64::from(main) * 100.).round() as u64;
                text.push_str(&format!(
                    " — {} %{pct}",
                    self.tr("you played about", "hikâyenin yaklaşık")
                ));
                if self.global.language != arkor_core::Language::Tr {
                    text.push_str(" of the story");
                } else {
                    text.push_str("'ini oynadın");
                }
            }
            facts.push((self.tr("Time to beat", "Bitirme süresi").into(), text));
        }
        for (k, v) in facts {
            card = card.child(
                div()
                    .flex()
                    .items_start()
                    .gap(px(16.))
                    .text_sm()
                    .child(div().w(px(120.)).flex_none().text_color(pal::muted()).child(k))
                    .child(div().flex_1().min_w_0().text_color(pal::text()).child(v)),
            );
        }
        // PCGamingWiki: fixes, settings and what the PC version offers.
        let wiki = format!(
            "https://www.pcgamingwiki.com/w/index.php?search={}",
            entry
                .name
                .bytes()
                .map(|b| if b.is_ascii_alphanumeric() {
                    (b as char).to_string()
                } else {
                    format!("%{b:02X}")
                })
                .collect::<String>()
        );
        card = card.child(
            div().flex().child(
                widgets::chip(
                    "pcgw",
                    self.tr(
                        "PCGamingWiki: fixes and settings",
                        "PCGamingWiki: düzeltmeler ve ayarlar",
                    ),
                    false,
                )
                .on_click(move |_, _, _| {
                    let _ = std::process::Command::new("xdg-open").arg(&wiki).spawn();
                }),
            ),
        );

        // Trailers and screenshots, a row of pictures; a click opens the full one.
        let pics = self
            .info
            .pictures
            .get(&entry.id)
            .cloned()
            .unwrap_or_default();
        if !pics.is_empty() {
            let mut row = div().flex().flex_wrap().gap_2();
            for (ix, (file, target, trailer)) in pics.into_iter().enumerate() {
                row = row.child(
                    div()
                        .id(("shot", ix))
                        .relative()
                        .w(px(176.))
                        .h(px(99.))
                        .rounded(px(8.))
                        .overflow_hidden()
                        .cursor_pointer()
                        .border_1()
                        .border_color(pal::text().opacity(0.08))
                        .hover(|h| h.border_color(pal::accent().opacity(0.7)))
                        .child(img(file).size_full().object_fit(ObjectFit::Cover))
                        .when(trailer, |d| {
                            d.child(
                                div()
                                    .absolute()
                                    .inset_0()
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .bg(pal::bg().opacity(0.35))
                                    .child(style::icon("play", 26., pal::text())),
                            )
                        })
                        .on_click(move |_, _, _| open_picture(&target, trailer)),
                );
            }
            card = card.child(row);
        }
        if !i.link.is_empty() {
            let link = i.link.clone();
            card = card.child(
                div().flex().child(
                    style::button("info-source", i.source.clone(), false)
                        .child(style::icon("external-link", 13., pal::muted()))
                        .on_click(move |_, _, _| {
                            let _ = std::process::Command::new("xdg-open").arg(&link).spawn();
                        }),
                ),
            );
        }
        (Some(progress), Some(card))
    }

    /// Settings → Connections: looking games up, and the user's IGDB application.
    pub(super) fn info_rows(&mut self, cx: &mut Context<Self>) -> Vec<gpui::AnyElement> {
        let on = !self.global.no_game_info;
        let mut rows = vec![
            style::row(
                self.tr("Look games up", "Oyunları araştır"),
                self.tr(
                    "Descriptions, genres, screenshots and trailers from Steam's store. Only the game's name is sent.",
                    "Açıklama, tür, ekran görüntüsü ve fragmanlar Steam mağazasından gelir. Yalnızca oyunun adı gönderilir.",
                ),
                Some(
                    widgets::switch(on)
                        .id("game-info")
                        .cursor_pointer()
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.global.no_game_info = on;
                            this.save();
                            cx.notify();
                        }))
                        .into_any_element(),
                ),
            )
            .into_any_element(),
        ];
        if !on {
            return rows;
        }
        let has_igdb = self
            .info_igdb
            .unwrap_or_else(|| info::igdb_account().is_some());
        self.info_igdb = Some(has_igdb);
        if has_igdb {
            rows.push(
                style::row(
                    "IGDB",
                    self.tr(
                        "Connected: your Twitch application is asked first.",
                        "Bağlı: önce senin Twitch uygulamana sorulur.",
                    ),
                    Some(
                        style::button("igdb-out", self.tr("Forget", "Unut"), false)
                            .on_click(cx.listener(|this, _, _, cx| {
                                info::igdb_logout();
                                this.info_igdb = Some(false);
                                cx.notify();
                            }))
                            .into_any_element(),
                    ),
                )
                .into_any_element(),
            );
            return rows;
        }
        let id = self.field("igdb-id", |_| String::new(), "Client ID", cx, |_, _| {});
        let secret = self.secret_field("igdb-secret", "Client secret", cx);
        rows.push(
            div()
                .flex()
                .flex_col()
                .pb(px(14.))
                .child(style::row(
                    self.tr("IGDB (optional)", "IGDB (isteğe bağlı)"),
                    self.tr(
                        "Knows more games. Create an application at dev.twitch.tv/console and enter its ID and secret (kept encrypted).",
                        "Daha çok oyun tanır. dev.twitch.tv/console'da bir uygulama oluştur, kimliğini ve gizli anahtarını gir (şifreli saklanır).",
                    ),
                    None,
                ))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(10.))
                        .child(div().flex_1().min_w_0().child(id))
                        .child(div().flex_1().min_w_0().child(secret))
                        .child(
                            style::button("igdb-save", self.tr("Save", "Kaydet"), true)
                                .on_click(cx.listener(|this, _, _, cx| this.igdb_save(cx))),
                        ),
                )
                .into_any_element(),
        );
        rows
    }

    /// Brings Sunshine's list in line with the library (in the background).
    pub(super) fn sunshine_sync(&mut self, cx: &mut Context<Self>) {
        if cfg!(test) || arkor_launch::sunshine::config().is_none() {
            return;
        }
        let on = self.global.sunshine;
        let bg = cx.background_executor().clone();
        cx.spawn(async move |this, cx| {
            let r = bg
                .spawn(async move { arkor_launch::sunshine::sync(on) })
                .await;
            let _ = this.update(cx, |this, cx| {
                if let Err(e) = r {
                    this.status = Some(format!("Sunshine: {e:#}").into());
                    cx.notify();
                }
            });
        })
        .detach();
    }

    fn igdb_save(&mut self, cx: &mut Context<Self>) {
        let id = self.field_text("igdb-id", cx).unwrap_or_default();
        let secret = self.field_text("igdb-secret", cx).unwrap_or_default();
        let bg = cx.background_executor().clone();
        cx.spawn(async move |this, cx| {
            let r = bg
                .spawn(async move { info::igdb_login(&id, &secret) })
                .await;
            let _ = this.update(cx, |this, cx| {
                match r {
                    Ok(()) => {
                        this.info_igdb = Some(true);
                        this.fields.inputs.remove("igdb-secret");
                        this.info.known.clear();
                        this.status = Some(this.tr("IGDB is set up.", "IGDB ayarlandı.").into());
                    }
                    Err(e) => this.status = Some(format!("{e:#}").into()),
                }
                cx.notify();
            });
        })
        .detach();
    }
}

/// Opens a screenshot in the image viewer, or plays a trailer (mpv when it is there, else
/// the browser).
fn open_picture(target: &str, trailer: bool) {
    if trailer && !target.contains("youtube.com") && arkor_launch::system::has("mpv") {
        let _ = std::process::Command::new("mpv")
            .arg("--really-quiet")
            .arg(target)
            .spawn();
        return;
    }
    let _ = std::process::Command::new("xdg-open").arg(target).spawn();
}

/// "11 May, 2023" as "11 Mayıs 2023".
fn turkish_date(date: &str) -> Option<String> {
    let mut parts = date.split_whitespace();
    let (day, month, year) = (parts.next()?, parts.next()?, parts.next()?);
    let day: u8 = day.parse().ok()?;
    let year: u16 = year.parse().ok()?;
    let month = match month.trim_end_matches(',') {
        "Jan" => "Ocak",
        "Feb" => "Şubat",
        "Mar" => "Mart",
        "Apr" => "Nisan",
        "May" => "Mayıs",
        "Jun" => "Haziran",
        "Jul" => "Temmuz",
        "Aug" => "Ağustos",
        "Sep" => "Eylül",
        "Oct" => "Ekim",
        "Nov" => "Kasım",
        "Dec" => "Aralık",
        _ => return None,
    };
    parts.next().is_none().then(|| format!("{day} {month} {year}"))
}

#[cfg(test)]
mod tests {
    #[test]
    fn dates_are_said_in_turkish() {
        assert_eq!(super::turkish_date("11 May, 2023").as_deref(), Some("11 Mayıs 2023"));
        assert_eq!(super::turkish_date("Coming soon"), None);
        assert_eq!(super::turkish_date("2023"), None);
    }
}

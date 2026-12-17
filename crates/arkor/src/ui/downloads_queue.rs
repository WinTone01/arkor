//! The Downloads overview, laid out like Steam's download page: the current download as a
//! large card with a speed graph, then "Up next" (the queue, reorderable) and "Completed"
//! (what finished in this session). Rows are generic (art, name, state, actions), so store
//! game downloads can join the same queue later with their cover art.

use std::collections::VecDeque;

use arkor_launch::downloads::{self, State};
use arkor_launch::progress::{self, Phase};
use arkor_launch::{steam_control, steam_downloads};
use gpui::prelude::FluentBuilder;
use gpui::{Context, Div, div, prelude::*, px};

use super::style::{self, pal};
use super::{Library, widgets};

/// Speed samples kept for the graph (one per 0.3 s: about 45 s).
pub(super) const SPEED_SAMPLES: usize = 150;

/// Recent download speeds for the graph, sampled by the progress watcher.
#[derive(Default)]
pub(super) struct SpeedGraph {
    pub(super) samples: VecDeque<f64>,
    pub(super) peak: f64,
}

impl SpeedGraph {
    /// Adds the current total speed; an idle queue clears the graph.
    pub(super) fn sample(&mut self) -> bool {
        let active = progress::list();
        let downloading: Vec<_> = active
            .iter()
            .filter(|e| e.phase == Phase::Downloading)
            .collect();
        if active.is_empty() {
            let changed = !self.samples.is_empty();
            self.samples.clear();
            self.peak = 0.;
            return changed;
        }
        let speed: f64 = downloading.iter().map(|e| e.speed).sum();
        self.samples.push_back(speed);
        while self.samples.len() > SPEED_SAMPLES {
            self.samples.pop_front();
        }
        self.peak = self.peak.max(speed);
        true
    }
}

/// An icon for a queue key (store downloads will bring their own art).
fn icon_for(key: &str) -> &'static str {
    if arkor_launch::shops::parse_key(key).is_some() {
        "gamepad-2"
    } else if key.starts_with("latest:") || key.contains("proton") {
        "wine"
    } else if key.starts_with("emu:") || key.starts_with("core:") {
        "joystick"
    } else if key.starts_with("component:") {
        "package"
    } else if ["mako", "afmf", "vknemu", "vksumi"].contains(&key) {
        "layers"
    } else {
        "puzzle"
    }
}

/// The art tile at the start of a row (or the large one in the current-download card):
/// a store game's picture, else an icon.
fn art(lib: &mut Library, key: &str, w: f32, h: f32, cx: &mut Context<Library>) -> Div {
    if let Some((shop, id, _)) = arkor_launch::shops::parse_key(key)
        && let Some(path) = lib
            .shop_wide(shop, id, cx)
            .or_else(|| lib.shop_cover(shop, id, cx))
    {
        let radius = (h * 0.14).clamp(8., 16.);
        return div().w(px(w)).h(px(h)).flex_none().child(
            super::cover_art::cover(path, radius, false)
                .w(px(w))
                .h(px(h)),
        );
    }
    div()
        .w(px(w))
        .h(px(h))
        .flex_none()
        .rounded(px((h * 0.14).clamp(8., 16.)))
        .flex()
        .items_center()
        .justify_center()
        .bg(style::accent_gradient())
        .child(style::icon(
            icon_for(key),
            (h * 0.42).min(48.),
            pal::on_accent(),
        ))
}

fn eta_text(secs: u64, lib: &Library) -> String {
    if secs >= 3600 {
        format!(
            "{} {} {} {}",
            secs / 3600,
            lib.tr("h", "sa"),
            (secs % 3600) / 60,
            lib.tr("min", "dk")
        )
    } else if secs >= 60 {
        format!("{} {}", secs / 60, lib.tr("min", "dk"))
    } else {
        format!("{secs} {}", lib.tr("s", "sn"))
    }
}

impl Library {
    /// The current download: large art, name, progress and figures, and the speed graph.
    fn current_download(&mut self, e: &progress::Entry, cx: &mut Context<Self>) -> Div {
        let downloading = e.phase == Phase::Downloading;
        let status = match e.phase {
            Phase::Preparing if arkor_launch::shops::parse_key(&e.key).is_some() => {
                self.tr("Preparing", "Hazırlanıyor").to_string()
            }
            Phase::Preparing => self
                .tr("Checking for updates", "Güncellemeler denetleniyor")
                .to_string(),
            Phase::Finishing => self.tr("Installing", "Kuruluyor").to_string(),
            Phase::Downloading if e.external => self
                .tr("Steam is downloading", "Steam indiriyor")
                .to_string(),
            Phase::Downloading => self.tr("Downloading", "İndiriliyor").to_string(),
        };
        let size = match (downloading, e.total) {
            (true, Some(t)) => format!(
                "{} / {}",
                progress::human_bytes(e.done),
                progress::human_bytes(t)
            ),
            (true, None) => progress::human_bytes(e.done),
            _ => String::new(),
        };
        let percent = e
            .fraction()
            .filter(|_| downloading)
            .map(|f| {
                if self.global.language == arkor_core::Language::Tr {
                    format!("%{:.0}", f * 100.)
                } else {
                    format!("{:.0}%", f * 100.)
                }
            });
        let eta = e
            .eta_secs()
            .filter(|_| downloading)
            .map(|s| {
                if self.global.language == arkor_core::Language::Tr {
                    match s {
                        s if s >= 3600 => format!("Yaklaşık {} saat {} dakika", s / 3600, (s % 3600) / 60),
                        s if s >= 60 => format!("Yaklaşık {} dakika", s / 60),
                        _ => "Bir dakikadan az".to_string(),
                    }
                } else {
                    format!("{} {}", eta_text(s, self), self.tr("left", "kaldı"))
                }
            });
        let queued = downloads::items().iter().any(|i| i.key == e.key);

        // The newest speed sample (the watcher samples every 0.3 s).
        let now = self.downloads.speed.samples.back().copied().unwrap_or(0.);

        let key = e.key.clone();
        let key2 = e.key.clone();
        let line = [Some(size), (now > 0.).then(|| format!("{}/s", progress::human_bytes(now as u64))), eta]
            .into_iter()
            .flatten()
            .filter(|t| !t.is_empty())
            .collect::<Vec<_>>()
            .join("  ·  ");
        // Only an unusual state is named; a plain download speaks for itself.
        let plain = downloading && !e.external;
        div()
            .flex()
            .items_center()
            .gap(px(24.))
            .child(art(self, &e.key, 216., 100., cx))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(12.))
                    .when(!plain, |d| {
                        d.child(
                            div()
                                .text_xs()
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .text_color(pal::accent_light())
                                .child(status),
                        )
                    })
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_3()
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .text_size(px(20.))
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .truncate()
                                    .child(e.label.clone()),
                            )
                            .children(percent.map(|p| {
                                div()
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(pal::accent_light())
                                    .child(p)
                            })),
                    )
                    .child(
                        super::downloads_page::progress_bar(if downloading {
                            e.fraction()
                        } else {
                            None
                        })
                        .h(px(6.)),
                    )
                    .child(
                        div()
                            .text_sm()
                            .text_color(pal::muted())
                            .truncate()
                            .child(line),
                    ),
            )
            .when(queued, |d| {
                d.child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_2()
                        .child(
                            style::icon_label_button(
                                "cur-pause",
                                "pause",
                                self.tr("Pause", "Duraklat"),
                                false,
                            )
                            .on_click(cx.listener(move |_, _, _, cx| {
                                downloads::pause(&key);
                                cx.notify();
                            })),
                        )
                        .child(
                            div()
                                .id("cur-cancel")
                                .text_center()
                                .text_sm()
                                .text_color(pal::muted())
                                .cursor_pointer()
                                .hover(|s| s.text_color(pal::danger()))
                                .child(self.tr("Cancel", "İptal"))
                                .on_click(cx.listener(move |_, _, _, cx| {
                                    downloads::cancel(&key2);
                                    cx.notify();
                                })),
                        ),
                )
            })
    }

    /// One row of "Up next" or "Completed".
    fn queue_row(
        &self,
        art: Div,
        title: String,
        detail: String,
        detail_color: gpui::Hsla,
        actions: Div,
        last: bool,
    ) -> Div {
        div()
            .py(px(14.))
            .flex()
            .items_center()
            .gap(px(16.))
            .when(!last, |d| {
                d.border_b_1().border_color(pal::glass_spec().border)
            })
            .child(art)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(4.))
                    .child(
                        div()
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .truncate()
                            .child(title),
                    )
                    .child(
                        div()
                            .text_sm()
                            .text_color(detail_color)
                            .truncate()
                            .child(detail),
                    ),
            )
            .child(actions.flex_none())
    }

    /// Waiting, paused and failed downloads in the order they will run.
    /// Waiting, paused and failed downloads as rows, in the order they will run.
    fn queue_rows(&mut self, skip: Option<&str>, cx: &mut Context<Self>) -> Vec<Div> {
        let items: Vec<downloads::Item> = downloads::items()
            .into_iter()
            .filter(|i| !progress::running(&i.key) && Some(i.key.as_str()) != skip)
            .collect();
        let steam: Vec<steam_downloads::Item> = steam_downloads::items()
            .into_iter()
            .filter(|i| {
                let key = arkor_launch::shops::key(
                    arkor_launch::shops::Shop::Steam,
                    &i.appid.to_string(),
                );
                !i.running && !items.iter().any(|o| o.key == key) && !progress::running(&key)
            })
            .collect();
        let _ = (items.len(), steam.len());
        let mut list: Vec<Div> = Vec::new();
        for (ix, item) in steam.iter().enumerate() {
            let key =
                arkor_launch::shops::key(arkor_launch::shops::Shop::Steam, &item.appid.to_string());
            let mut detail = format!("Steam · {}", self.steam_step(item));
            if item.total > 0 {
                detail += &format!(
                    " · {} / {}",
                    progress::human_bytes(item.done),
                    progress::human_bytes(item.total)
                );
            }
            let picture = art(self, &key, 116., 54., cx);
            let mut actions = div().flex().items_center().gap_2();
            if steam_control::on() {
                let id = item.appid;
                if !item.held {
                    actions = actions.child(
                        style::icon_button(("sq-top", ix), "arrow-up-to-line", false).on_click(
                            cx.listener(move |this, _, _, cx| {
                                this.steam_do(move || steam_control::place(id, 0), |_| None, cx)
                            }),
                        ),
                    );
                }
                let paused = item.step == steam_downloads::Step::Paused;
                let icon = if paused { "play" } else { "pause" };
                actions =
                    actions.child(style::icon_button(("sq-pause", ix), icon, paused).on_click(
                        cx.listener(move |this, _, _, cx| {
                            this.steam_do(
                                move || match paused {
                                    true => steam_control::resume(id),
                                    false => steam_control::pause(id),
                                },
                                |_| None,
                                cx,
                            )
                        }),
                    ));
            }
            list.push(self.queue_row(
                picture,
                item.name.clone(),
                detail,
                pal::muted(),
                actions,
                true,
            ));
        }
        for (ix, item) in items.into_iter().enumerate() {
            let (detail, color) = match &item.state {
                State::Queued => (self.tr("Up next", "Sıradaki").to_string(), pal::muted()),
                State::Paused => (
                    self.tr("Paused", "Duraklatıldı").to_string(),
                    pal::warning(),
                ),
                State::Failed(e) => (
                    format!("{} · {e}", self.tr("Failed", "Başarısız")),
                    pal::danger(),
                ),
            };
            let (k1, k2, k3) = (item.key.clone(), item.key.clone(), item.key.clone());
            let mut actions = div().flex().items_center().gap_2();
            if ix > 0 {
                actions = actions.child(
                    style::icon_button(("q-top", ix), "arrow-up-to-line", false).on_click(
                        cx.listener(move |_, _, _, cx| {
                            downloads::move_to_front(&k1);
                            cx.notify();
                        }),
                    ),
                );
            }
            actions = actions.child(match item.state {
                State::Queued => style::icon_button(("q-pause", ix), "pause", false).on_click(
                    cx.listener(move |_, _, _, cx| {
                        downloads::pause(&k2);
                        cx.notify();
                    }),
                ),
                State::Paused => style::icon_button(("q-resume", ix), "play", true)
                    .on_click(cx.listener(move |this, _, _, cx| this.enqueue_download(&k2, cx))),
                State::Failed(_) => style::icon_button(("q-retry", ix), "rotate-ccw", true)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        downloads::retry(&k2);
                        this.watch_progress(cx);
                        cx.notify();
                    })),
            });
            actions = actions.child(
                style::go_button(("q-remove", ix), self.tr("Remove from queue", "Sıradan çıkar"))
                    .on_click(cx.listener(move |_, _, _, cx| {
                        downloads::cancel(&k3);
                        cx.notify();
                    })),
            );
            let picture = art(self, &item.key, 116., 54., cx);
            list.push(self.queue_row(
                picture,
                item.label,
                detail,
                color,
                actions,
                true,
            ));
        }
        list
    }

    /// What finished in this session, newest first.
    fn completed(&mut self, cx: &mut Context<Self>) -> Div {
        let done = downloads::history();
        if done.is_empty() {
            return div();
        }
        let head = div()
            .flex()
            .items_center()
            .justify_between()
            .pb(px(8.))
            .child(
                div()
                    .text_lg()
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .text_color(pal::text())
                    .child(self.tr("Completed", "Tamamlandı")),
            )
            .child(
                div()
                    .id("done-clear")
                    .text_sm()
                    .text_color(pal::muted())
                    .cursor_pointer()
                    .hover(|s| s.text_color(pal::text()))
                    .child(self.tr("Clear", "Temizle"))
                    .on_click(cx.listener(|_, _, _, cx| {
                        downloads::clear_history();
                        cx.notify();
                    })),
            );
        let now = arkor_core::stats::now();
        let n = done.len();
        let mut list = style::card()
            .px(px(24.))
            .pt(px(20.))
            .pb(px(8.))
            .flex()
            .flex_col()
            .child(head);
        for (ix, f) in done.into_iter().enumerate() {
            let when = super::game_page::ago(now.saturating_sub(f.at), self.global.language);
            let game = arkor_launch::shops::parse_key(&f.key).map(|(shop, id, _)| (shop, id.to_string()));
            let source = match &game {
                Some((shop, _)) => shop.name().to_string(),
                None => self.tr("Tool", "Araç").to_string(),
            };
            let (detail, color) = if f.ok {
                (format!("{source}  ·  {when}"), pal::muted())
            } else {
                (format!("{} · {when}", f.report), pal::danger())
            };
            let mut actions = div().flex().items_center().gap_2();
            match game {
                Some((shop, id)) if f.ok => {
                    actions = actions.child(
                        style::go_button(("done-play", ix), self.tr("Play", "Oyna"))
                            .on_click(cx.listener(move |this, _, _, cx| this.shop_play(shop, &id, cx))),
                    );
                }
                _ => {
                    actions = actions.child(style::icon(
                        if f.ok { "circle-check" } else { "circle-alert" },
                        18.,
                        if f.ok { pal::success() } else { pal::danger() },
                    ))
                }
            }
            let picture = art(self, &f.key, 116., 54., cx);
            list = list.child(self.queue_row(picture, f.label, detail, color, actions, ix + 1 == n));
        }
        list
    }

    /// Why downloads wait, and when they may run.
    fn download_rules(&mut self, cx: &mut Context<Self>) -> Div {
        use arkor_launch::downloads::Hold;
        let rules = self.global.download_rules.clone();
        let mut card =
            widgets::section(self.tr("When downloads run", "İndirmeler ne zaman çalışır"));
        if let Some(h) = self.downloads_hold {
            let why = match h {
                Hold::Offline => self.tr(
                    "Waiting: no network. Downloads go on by themselves when it is back.",
                    "Bekliyor: ağ yok. Ağ gelince indirmeler kendiliğinden sürer.",
                ),
                Hold::Metered => self.tr(
                    "Waiting: the connection is metered.",
                    "Bekliyor: bağlantı ölçülü (kotalı).",
                ),
                Hold::Hours => self.tr(
                    "Waiting for the download hours.",
                    "İndirme saatleri bekleniyor.",
                ),
            };
            card = card.child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .text_sm()
                    .text_color(pal::warning())
                    .child(style::icon("pause", 14., pal::warning()))
                    .child(why),
            );
        }
        let metered = rules.not_metered;
        card = card.child(widgets::setting_row(
            self.tr("Not on metered connections", "Ölçülü bağlantıda indirme"),
            self.tr(
                "A phone's hotspot or a mobile line, as NetworkManager marks them.",
                "Telefonun erişim noktası ya da mobil hat; NetworkManager'ın işaretlediği gibi.",
            ),
            widgets::switch(metered)
                .id("dl-metered")
                .cursor_pointer()
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.global.download_rules.not_metered = !metered;
                    this.save_global_rules(cx);
                })),
        ));
        let choices: [(&'static str, Option<(u8, u8)>); 4] = [
            (self.tr("Any time", "Her zaman"), None),
            (self.tr("At night (1–7)", "Gece (1–7)"), Some((1, 7))),
            (
                self.tr("Evening and night (22–8)", "Akşam ve gece (22–8)"),
                Some((22, 8)),
            ),
            (
                self.tr("Working hours (9–17)", "Mesai (9–17)"),
                Some((9, 17)),
            ),
        ];
        let mut row = div().flex().flex_wrap().gap_1();
        for (ix, (label, hours)) in choices.into_iter().enumerate() {
            row = row.child(
                widgets::chip(("dl-hours", ix), label, rules.hours == hours).on_click(cx.listener(
                    move |this, _, _, cx| {
                        this.global.download_rules.hours = hours;
                        this.save_global_rules(cx);
                    },
                )),
            );
        }
        card.child(widgets::setting_row(self.tr("Hours", "Saatler"), "", row))
    }

    fn save_global_rules(&mut self, cx: &mut Context<Self>) {
        let r = self.global.save();
        self.report(r);
        cx.notify();
    }

    /// The top of the download card: what downloads now, or else the first paused item
    /// (with Resume). The key shown, so the queue does not list it twice.
    fn download_head(&mut self, cx: &mut Context<Self>) -> Option<(Div, String)> {
        let active = progress::list();
        let mut shown: Vec<_> = active.iter().collect();
        // Real downloads first; parts only being checked come after.
        shown.sort_by_key(|e| e.phase == Phase::Preparing);
        if let Some(e) = shown.first() {
            let key = e.key.clone();
            return Some((self.current_download(e, cx), key));
        }
        let item = downloads::items()
            .into_iter()
            .find(|i| matches!(i.state, State::Paused))?;
        let key = item.key.clone();
        let k = item.key.clone();
        let body = div()
            .flex()
            .items_center()
            .gap(px(24.))
            .child(art(self, &item.key, 216., 100., cx))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(12.))
                    .child(
                        div()
                            .text_size(px(20.))
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .truncate()
                            .child(item.label.clone()),
                    )
                    .child(super::downloads_page::progress_bar(Some(0.)).h(px(6.)))
                    .child(
                        div()
                            .text_sm()
                            .text_color(pal::muted())
                            .child(self.tr("Paused", "Duraklatıldı")),
                    ),
            )
            .child(
                style::icon_label_button("cur-resume", "play", self.tr("Resume", "Devam et"), false)
                    .on_click(cx.listener(move |this, _, _, cx| this.enqueue_download(&k, cx))),
            );
        Some((body, key))
    }

    /// The overview: the download card, then what finished.
    pub(super) fn downloads_overview(&mut self, cx: &mut Context<Self>) -> Div {
        self.check_hold(cx);
        let mut out = div().flex().flex_col().gap(px(16.));
        match self.download_head(cx) {
            Some((head, key)) => {
                let mut card = style::card().px(px(20.)).py(px(20.)).flex().flex_col().child(head);
                // Further transfers at the same time, compact.
                let others: Vec<_> = progress::list().into_iter().filter(|e| e.key != key).collect();
                for e in others {
                    let detail = match e.fraction() {
                        Some(f) if e.phase == Phase::Downloading => format!("{:.0}%", f * 100.),
                        _ => self.tr("Checking for updates", "Güncellemeler denetleniyor").to_string(),
                    };
                    let picture = art(self, &e.key, 116., 54., cx);
                    card = card.child(
                        div().mt(px(14.)).border_t_1().border_color(pal::glass_spec().border).child(
                            self.queue_row(picture, e.label.clone(), detail, pal::muted(), div(), true),
                        ),
                    );
                }
                out = out.child(card);
            }
            None => {
                out = out.child(
                    style::card()
                        .p(px(20.))
                        .flex()
                        .items_center()
                        .gap_4()
                        .child(style::icon_tile("circle-check", 44., pal::success()))
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .gap(px(2.))
                                .child(div().font_weight(gpui::FontWeight::SEMIBOLD).child(
                                    self.tr("Nothing is downloading", "Şu an bir şey inmiyor"),
                                ))
                                .child(widgets::label(
                                    self.tr("Everything is up to date.", "Her şey güncel."),
                                )),
                        ),
                )
            }
        }
        out.child(self.completed(cx))
    }

    /// The queue tab: the download card with what waits under it, what finished, and when
    /// downloads may run.
    pub(super) fn downloads_queue_tab(&mut self, cx: &mut Context<Self>) -> Div {
        self.check_hold(cx);
        let head = self.download_head(cx);
        let skip = head.as_ref().map(|(_, k)| k.clone());
        let rows = self.queue_rows(skip.as_deref(), cx);
        let card = if head.is_none() && rows.is_empty() {
            style::card()
                .px(px(20.))
                .py(px(16.))
                .text_sm()
                .text_color(pal::muted())
                .child(self.tr("Nothing waiting.", "Bekleyen bir şey yok."))
        } else {
            let has_head = head.is_some();
            let mut card = style::card().px(px(20.)).py(px(20.)).flex().flex_col();
            if let Some((h, _)) = head {
                card = card.child(h);
            }
            for (ix, r) in rows.into_iter().enumerate() {
                card = card.child(
                    div()
                        .when(has_head || ix > 0, |d| {
                            d.mt(px(14.)).border_t_1().border_color(pal::glass_spec().border)
                        })
                        .child(r),
                );
            }
            card
        };
        div()
            .flex()
            .flex_col()
            .gap(px(16.))
            .child(card)
            .child(self.completed(cx))
            .child(self.download_rules(cx))
    }

    /// Asks again (in the background) why downloads wait, every few seconds while shown.
    fn check_hold(&mut self, cx: &mut Context<Self>) {
        if cfg!(test)
            || self
                .downloads_hold_at
                .is_some_and(|t| t.elapsed() < std::time::Duration::from_secs(5))
        {
            return;
        }
        self.downloads_hold_at = Some(std::time::Instant::now());
        let bg = cx.background_executor().clone();
        cx.spawn(async move |this, cx| {
            let h = bg.spawn(async { arkor_launch::downloads::hold() }).await;
            let _ = this.update(cx, |this, cx| {
                if this.downloads_hold != h {
                    this.downloads_hold = h;
                    cx.notify();
                }
            });
        })
        .detach();
    }
}

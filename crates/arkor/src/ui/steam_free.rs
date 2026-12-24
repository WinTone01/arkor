//! Steam without its client, in Settings → Connections: what it means and what it risks is
//! said first, then the sign-in with a QR code for the Steam app, then a switch. And on a
//! Steam game's page: which way it starts, and why.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use arkor_core::library::GameKind;
use arkor_launch::shops::Shop;
use arkor_launch::shops::steam_free::{self as free, Step, Way, Why};
use gpui::{AnyElement, Bounds, Context, Div, canvas, div, fill, point, prelude::*, px, size};

use super::style::{self, pal};
use super::{Library, widgets};

#[derive(Default)]
pub(super) struct SteamFreeUi {
    /// The account signed in, once looked up (`Some(None)`: none).
    account: Option<Option<String>>,
    /// What it means is shown, before anything is done.
    asked: bool,
    /// The sign-in that runs, by the flag that ends it.
    stop: Option<Arc<AtomicBool>>,
    code: Option<String>,
    scanned: bool,
    error: Option<String>,
}

impl Library {
    pub(super) fn steam_free_account(&mut self) -> Option<String> {
        self.steam_free
            .account
            .get_or_insert_with(|| {
                free::signed_in().then(|| free::account().unwrap_or_else(|| "Steam".into()))
            })
            .clone()
    }

    pub(super) fn set_steam_free(&mut self, on: bool, cx: &mut Context<Self>) {
        self.global.steam_free = on;
        let r = self.global.save();
        self.report(r);
        self.steam_way_forget();
        self.shops_refresh(Shop::Steam, cx);
        cx.notify();
    }

    fn steam_free_sign_in(&mut self, cx: &mut Context<Self>) {
        if self.steam_free.stop.is_some() {
            return;
        }
        let stop = Arc::new(AtomicBool::new(false));
        self.steam_free = SteamFreeUi {
            asked: true,
            stop: Some(stop.clone()),
            ..Default::default()
        };
        cx.notify();
        if cfg!(test) {
            return;
        }
        let (tx, rx) = async_channel::unbounded();
        let bg = cx.background_executor().clone();
        cx.spawn(async move |this, cx| {
            let flag = stop.clone();
            let work = bg.spawn(async move {
                free::sign_in(
                    |s| {
                        let _ = tx.send_blocking(s);
                    },
                    &flag,
                )
            });
            // Ends when the sign-in did.
            while let Ok(step) = rx.recv().await {
                let _ = this.update(cx, |this, cx| {
                    match step {
                        Step::Code(url) => {
                            this.steam_free.code = Some(url);
                            this.steam_free.scanned = false;
                        }
                        Step::Scanned => this.steam_free.scanned = true,
                    }
                    cx.notify();
                });
            }
            let result = work.await;
            let _ = this.update(cx, |this, cx| {
                let stopped = stop.load(Ordering::Relaxed);
                this.steam_free = SteamFreeUi::default();
                match result {
                    // Accepted and signed in: what it was asked for.
                    Ok(()) => this.set_steam_free(true, cx),
                    Err(_) if stopped => {}
                    Err(e) => {
                        this.steam_free.asked = true;
                        this.steam_free.error = Some(this.steam_free_error(&format!("{e:#}")));
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn steam_free_error(&self, error: &str) -> String {
        let said = |kind: &str| error.starts_with(kind);
        if said("login_denied") {
            self.tr("The sign-in was refused on the phone", "Giriş telefonda reddedildi")
                .into()
        } else if said("login_expired") || said("timeout") {
            self.tr(
                "It took too long: start the sign-in again",
                "Çok uzun sürdü: girişi yeniden başlat",
            )
            .into()
        } else if said("rate_limited") {
            self.tr(
                "Steam takes no more tries for now: wait a while",
                "Steam şimdilik yeni deneme kabul etmiyor: biraz bekle",
            )
            .into()
        } else {
            self.plain_error(error)
        }
    }

    fn steam_free_stop(&mut self, cx: &mut Context<Self>) {
        match &self.steam_free.stop {
            Some(stop) => stop.store(true, Ordering::Relaxed),
            None => self.steam_free = SteamFreeUi::default(),
        }
        cx.notify();
    }

    fn steam_free_sign_out(&mut self, cx: &mut Context<Self>) {
        self.global.steam_free = false;
        let r = self.global.save();
        self.report(r);
        self.steam_way_forget();
        self.steam_do(
            free::sign_out,
            |this| {
                this.steam_free = SteamFreeUi::default();
                Some(this.tr("Signed out", "Çıkış yapıldı"))
            },
            cx,
        );
    }

    /// The row in Settings → Connections → Accounts.
    pub(super) fn steam_free_row(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let title = self.tr(
            "Steam without its client (experimental)",
            "Steam istemcisi olmadan (deneysel)",
        );
        if !free::supported() {
            return style::row(
                title,
                self.tr(
                    "Your system is too old for it: it needs glibc 2.39 (Ubuntu 24.04, Debian 13, Fedora 40 or newer).",
                    "Sistemin bunun için eski: glibc 2.39 gerekir (Ubuntu 24.04, Debian 13, Fedora 40 ya da daha yenisi).",
                ),
                None,
            )
            .into_any_element();
        }
        let account = self.steam_free_account();
        let on = self.global.steam_free;
        let desc = match &account {
            Some(name) => format!(
                "{name} · {}",
                self.tr(
                    "Games are installed without opening Steam; those that need Steam still start with it.",
                    "Oyunlar Steam açılmadan kurulur; Steam'e ihtiyacı olanlar yine onunla açılır.",
                )
            ),
            None => self
                .tr(
                    "Install your games, and start the ones that allow it, without opening Steam.",
                    "Oyunlarını Steam'i açmadan kur, izin verenleri Steam'siz başlat.",
                )
                .to_string(),
        };
        let right = if account.is_some() {
            div()
                .flex()
                .flex_none()
                .items_center()
                .gap_3()
                .child(
                    style::button("steam-free-out", self.tr("Sign out", "Çıkış yap"), false)
                        .on_click(cx.listener(|this, _, _, cx| this.steam_free_sign_out(cx))),
                )
                .child(
                    widgets::switch(on)
                        .id("steam-free")
                        .cursor_pointer()
                        .on_click(cx.listener(move |this, _, _, cx| this.set_steam_free(!on, cx))),
                )
                .into_any_element()
        } else if self.steam_free.asked {
            div().into_any_element()
        } else {
            style::go_button("steam-free-ask", self.tr("Set up", "Kur"))
                .on_click(cx.listener(|this, _, _, cx| {
                    this.steam_free.asked = true;
                    cx.notify();
                }))
                .into_any_element()
        };
        let panel = (account.is_none() && self.steam_free.asked).then(|| self.steam_free_panel(cx));
        div()
            .flex()
            .flex_col()
            .child(style::row(title, desc, Some(right)))
            .children(panel)
            .into_any_element()
    }

    /// What it means, then the code to scan.
    fn steam_free_panel(&mut self, cx: &mut Context<Self>) -> Div {
        let running = self.steam_free.stop.is_some();
        let cancel = style::button("steam-free-cancel", self.tr("Cancel", "Vazgeç"), false)
            .on_click(cx.listener(|this, _, _, cx| this.steam_free_stop(cx)));
        let panel = div()
            .mb(px(14.))
            .p(px(18.))
            .rounded(px(12.))
            .bg(pal::raised().opacity(0.6))
            .text_sm()
            .text_color(pal::text_soft());
        if running {
            let text = if self.steam_free.scanned {
                self.tr("Now approve it on your phone.", "Şimdi telefonundan onayla.")
            } else if self.steam_free.code.is_some() {
                self.tr(
                    "Open the Steam app on your phone, tap Steam Guard, and scan this code. You type no password here.",
                    "Telefonunda Steam uygulamasını aç, Steam Guard'a dokun ve bu kodu okut. Buraya şifre yazmazsın.",
                )
            } else {
                self.tr("Getting the code…", "Kod alınıyor…")
            };
            return panel
                .flex()
                .items_center()
                .gap(px(20.))
                .children(self.steam_free.code.as_deref().and_then(qr))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .items_start()
                        .gap(px(14.))
                        .child(text)
                        .child(cancel),
                );
        }
        let points = [
            self.tr(
                "It uses Aurelia, a free program that is not Valve's. Valve has not approved it; using it is at your account's risk.",
                "Aurelia adlı ücretsiz bir programı kullanır. Valve'a ait değildir ve Valve onaylamamıştır; hesabınla ilgili risk sana aittir.",
            ),
            self.tr(
                "Games with an anti-cheat or Steam's DRM always start with the real Steam.",
                "Hile koruması ya da Steam DRM'i olan oyunlar her zaman gerçek Steam ile açılır.",
            ),
            self.tr(
                "Steam must stay installed. Cloud saves are synced the next time Steam itself runs.",
                "Steam kurulu kalmalı. Bulut kayıtları, Steam'in kendisi bir sonraki açılışında eşitlenir.",
            ),
        ];
        panel
            .flex()
            .flex_col()
            .gap(px(10.))
            .children(points.into_iter().map(|p| {
                div()
                    .flex()
                    .items_start()
                    .gap(px(10.))
                    .child(div().pt(px(3.)).child(style::icon("info", 14., pal::warning())))
                    .child(div().flex_1().min_w_0().child(p))
            }))
            .children(
                self.steam_free
                    .error
                    .clone()
                    .map(|e| div().text_color(pal::warning()).child(e)),
            )
            .child(
                div()
                    .flex()
                    .gap_2()
                    .pt(px(4.))
                    .child(
                        style::button(
                            "steam-free-go",
                            self.tr("I accept, sign in", "Kabul ediyorum, giriş yap"),
                            true,
                        )
                        .on_click(cx.listener(|this, _, _, cx| this.steam_free_sign_in(cx))),
                    )
                    .child(cancel),
            )
    }

    // ---- A game's way ----

    pub(super) fn steam_way_forget(&mut self) {
        self.steam_way = None;
    }

    /// Which way the selected Steam game starts, once its folder was looked through.
    pub(super) fn steam_way(&mut self, cx: &mut Context<Self>) -> Option<Way> {
        if !self.global.steam_free {
            return None;
        }
        let entry = self.entry()?;
        let GameKind::Steam { appid } = &entry.kind else {
            return None;
        };
        let (appid, name) = (appid.clone(), entry.name.clone());
        let key = (appid.clone(), self.profile.steam.without_client);
        if let Some((known, way)) = &self.steam_way
            && *known == key
        {
            return way.clone();
        }
        self.steam_way = Some((key.clone(), None));
        let profile = self.profile.clone();
        let bg = cx.background_executor().clone();
        cx.spawn(async move |this, cx| {
            let way = bg
                .spawn(async move { free::way(&appid, &name, &profile) })
                .await;
            let _ = this.update(cx, |this, cx| {
                if let Some((known, slot)) = &mut this.steam_way
                    && *known == key
                {
                    *slot = Some(way);
                    cx.notify();
                }
            });
        })
        .detach();
        None
    }

    /// The row on a Steam game's page, while Steam without its client is on.
    pub(super) fn steam_way_row(&mut self, cx: &mut Context<Self>) -> Option<Div> {
        if !self.global.steam_free {
            return None;
        }
        let title = self.tr("Without the Steam client", "Steam istemcisi olmadan");
        let way = self.steam_way(cx);
        let tried = self.profile.steam.without_client == Some(true);
        // The user's to choose only when nothing but Steam's interface is in the way.
        let choice = matches!(way, Some(Way::Client(Why::Steamworks)))
            || (tried && matches!(way, Some(Way::Free)));
        let text = match &way {
            None => self.tr("Looking at the game…", "Oyuna bakılıyor…").to_string(),
            Some(Way::Free) if tried => self
                .tr(
                    "Tried without Steam. If it closes at once, or online play is missing, switch this off.",
                    "Steam'siz deneniyor. Hemen kapanırsa ya da çevrimiçi oyun çalışmazsa bunu kapat.",
                )
                .into(),
            Some(Way::Free) => self
                .tr("Starts without opening Steam.", "Steam açılmadan başlar.")
                .into(),
            Some(Way::Client(Why::AntiCheat(name))) => format!(
                "{} ({name})",
                self.tr(
                    "Always starts with Steam: it has an anti-cheat",
                    "Her zaman Steam ile açılır: hile koruması var",
                )
            ),
            Some(Way::Client(Why::Drm)) => self
                .tr(
                    "Always starts with Steam: its DRM needs it.",
                    "Her zaman Steam ile açılır: DRM'i bunu istiyor.",
                )
                .into(),
            Some(Way::Client(Why::Steamworks)) => self
                .tr(
                    "Starts with Steam, because it uses Steam's features. You can try it without: many games close, single-player ones may work.",
                    "Steam özelliklerini kullandığı için Steam ile açılır. Steam'siz deneyebilirsin: çoğu oyun kapanır, bazı tek kişilik oyunlar çalışabilir.",
                )
                .into(),
            Some(Way::Client(Why::OtherAccount)) => self
                .tr(
                    "Starts with Steam: the account signed in without the client does not have it.",
                    "Steam ile açılır: istemcisiz girilen hesapta bu oyun yok.",
                )
                .into(),
            Some(Way::Client(_)) => self
                .tr(
                    "Starts with Steam: what it needs could not be told.",
                    "Steam ile açılır: neye ihtiyaç duyduğu anlaşılamadı.",
                )
                .into(),
        };
        Some(style::row(
            title,
            text,
            choice.then(|| {
                widgets::switch(tried)
                    .id("steam-without-client")
                    .cursor_pointer()
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.profile.steam.without_client = (!tried).then_some(true);
                        this.save();
                        cx.notify();
                    }))
                    .into_any_element()
            }),
        ))
    }
}

/// `text` as a QR code: dark on white with its quiet border, as phones expect it.
fn qr(text: &str) -> Option<AnyElement> {
    let code = qrcodegen::QrCode::encode_text(text, qrcodegen::QrCodeEcc::Medium).ok()?;
    const SIDE: f32 = 210.;
    let n = code.size() + 8;
    let cell = (SIDE / n as f32).floor().max(1.);
    let side = cell * n as f32;
    Some(
        div()
            .flex_none()
            .size(px(side))
            .rounded(px(8.))
            .overflow_hidden()
            .bg(gpui::white())
            .child(
                canvas(
                    |_, _, _| {},
                    move |bounds, _, window, _| {
                        for y in 0..code.size() {
                            for x in 0..code.size() {
                                if code.get_module(x, y) {
                                    let at = |v: i32| px(cell * (v + 4) as f32);
                                    window.paint_quad(fill(
                                        Bounds::new(
                                            bounds.origin + point(at(x), at(y)),
                                            size(px(cell), px(cell)),
                                        ),
                                        gpui::black(),
                                    ));
                                }
                            }
                        }
                    },
                )
                .size_full(),
            )
            .into_any_element(),
    )
}

#[cfg(test)]
impl Library {
    /// As while the sign-in waits for the phone.
    pub(super) fn steam_free_show_code(&mut self) {
        self.steam_free = SteamFreeUi {
            account: Some(None),
            asked: true,
            stop: Some(Arc::default()),
            code: Some("https://s.team/q/1/13777747484163945321".into()),
            ..Default::default()
        };
    }
}

//! Steam friends in the sidebar: who is online, and what they play. Read from Steam's client
//! through its developer port (so only with Steam control on), every minute while Arkor's
//! window is open; nothing is kept on disk.

use std::time::Duration;

use arkor_launch::steam_control::{self, Friend};
use gpui::{Context, Div, div, prelude::*, px};

use super::Library;
use super::style::pal;

#[derive(Default)]
pub(super) struct FriendsUi {
    list: Vec<Friend>,
}

impl Library {
    /// Reads the friends now and every minute after.
    pub(super) fn friends_watch(&mut self, cx: &mut Context<Self>) {
        if cfg!(test) {
            return;
        }
        let bg = cx.background_executor().clone();
        cx.spawn(async move |this, cx| {
            loop {
                let wanted = this
                    .update(cx, |this, _| this.global.steam_control)
                    .unwrap_or(false);
                let list = if wanted {
                    bg.spawn(async { steam_control::friends().unwrap_or_default() })
                        .await
                } else {
                    Vec::new()
                };
                if this
                    .update(cx, |this, cx| {
                        if this.friends.list != list {
                            this.friends.list = list;
                            cx.notify();
                        }
                    })
                    .is_err()
                {
                    break;
                }
                bg.timer(Duration::from_secs(60)).await;
            }
        })
        .detach();
    }
}

impl Library {
    /// Nobody from Steam's friends list is known (Steam control off, or Steam closed).
    pub(super) fn friends_list_empty(&self) -> bool {
        self.friends.list.is_empty()
    }

}

impl Library {
    /// The Friends page: everyone on Steam's friends list who is online, and what they play.
    pub(super) fn render_friends_page(&mut self, cx: &mut Context<Self>) -> Div {
        use super::style;
        let mut online: Vec<Friend> = self
            .friends
            .list
            .iter()
            .filter(|f| f.online())
            .cloned()
            .collect();
        online.sort_by_key(|f| (f.app == 0, f.name.to_lowercase()));
        let mut card = style::card().p(px(22.)).flex().flex_col().child(
            div()
                .pb(px(8.))
                .text_size(px(17.))
                .font_weight(gpui::FontWeight::SEMIBOLD)
                .child(format!("{} · {}", self.tr("Online", "Çevrimiçi"), online.len())),
        );
        if online.is_empty() {
            card = card.child(div().text_sm().text_color(pal::muted()).child(self.tr(
                "Nobody is online, or Steam is not reachable.",
                "Çevrimiçi kimse yok ya da Steam'e ulaşılamıyor.",
            )));
        }
        for (ix, f) in online.iter().enumerate() {
            let initial = f
                .name
                .chars()
                .next()
                .map(|c| c.to_uppercase().to_string())
                .unwrap_or_default();
            let (text, color) = if f.app != 0 {
                (
                    format!(
                        "{} {}",
                        if f.game.is_empty() { "?".to_string() } else { f.game.clone() },
                        self.tr("— playing", "oynuyor")
                    ),
                    pal::success(),
                )
            } else {
                (self.tr("Online", "Çevrimiçi").to_string(), pal::success())
            };
            card = card.child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(12.))
                    .py(px(10.))
                    .when(ix > 0, |d| d.border_t_1().border_color(pal::border()))
                    .child(
                        div()
                            .size(px(34.))
                            .flex_none()
                            .rounded_full()
                            .bg(pal::accent_soft())
                            .flex()
                            .items_center()
                            .justify_center()
                            .text_sm()
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(pal::accent_light())
                            .child(initial),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_sm()
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .child(f.name.clone()),
                    )
                    .child(style::tag(text, color)),
            );
        }
        let note = style::card()
            .bg(pal::raised())
            .border_color(pal::raised())
            .p(px(16.))
            .flex()
            .items_start()
            .gap(px(12.))
            .child(style::icon("circle-question-mark", 18., pal::accent_light()))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(2.))
                    .child(
                        div()
                            .text_sm()
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .child(self.tr("Accounts", "Hesaplar")),
                    )
                    .child(div().text_sm().text_color(pal::muted()).child(self.tr(
                        "Friends show up while Steam runs and Steam control is on (Settings → Connections).",
                        "Arkadaşların, Steam açıkken ve Steam denetimi açıkken görünür (Ayarlar → Bağlantılar).",
                    ))),
            );
        div()
            .flex()
            .flex_col()
            .gap(px(24.))
            .child(style::page_head(
                self.tr("Friends", "Arkadaşlar"),
                self.tr("Your Steam friends list.", "Steam arkadaş listen."),
                None,
            ))
            .child(card)
            .child(note)
            .child(
                div().flex().child(
                    style::button("friends-accounts", gpui::SharedString::default(), false)
                        .child(style::icon("link", 16., pal::text()))
                        .child(self.tr("Manage accounts", "Hesapları yönet"))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.open_settings(super::global_page::SettingsTab::Integrations, cx)
                        })),
                ),
            )
    }
}

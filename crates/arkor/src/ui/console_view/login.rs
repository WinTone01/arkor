//! A store's login, and what the console says about it.

use super::*;

impl Library {
    /// A store's login (its page is a window of its own; this is what is around it).
    pub(super) fn render_shop_login(&mut self, f: Frame, cx: &mut Context<Self>) -> Option<AnyElement> {
        use crate::ui::shops::LoginMode;
        let u = f.u;
        let l = self.shops.login.as_ref()?;
        let (shop, mode, busy, error) = (l.shop, l.mode, l.busy, l.error.clone());
        let (no_webkit, known) = (l.no_webkit, l.login.is_some());
        let waiting = busy || (error.is_none() && mode != LoginMode::Closed);
        let (title, text) = if no_webkit {
            (
                self.tr(
                    "The login window needs WebKitGTK",
                    "Giriş penceresi WebKitGTK istiyor",
                ),
                self.tr(
                    "The package webkit2gtk-4.1 is not installed.",
                    "webkit2gtk-4.1 paketi kurulu değil.",
                ),
            )
        } else if busy && known {
            (
                self.tr("Logging in…", "Giriş yapılıyor…"),
                self.tr("Almost there.", "Neredeyse bitti."),
            )
        } else if waiting && mode == LoginMode::Browser {
            (
                self.tr("Log in in your browser", "Tarayıcında giriş yap"),
                self.tr(
                    "Then copy the page (Epic) or its address (GOG, Amazon): Arkor takes it.",
                    "Sonra sayfayı (Epic) ya da adresini (GOG, Amazon) kopyala: Arkor alır.",
                ),
            )
        } else if waiting {
            (
                self.tr("Opening the login window…", "Giriş penceresi açılıyor…"),
                "",
            )
        } else if error.is_some() {
            (self.tr("The login did not work", "Giriş olmadı"), "")
        } else {
            (
                self.tr("The login window was closed", "Giriş penceresi kapatıldı"),
                self.tr("Open it again to log in.", "Giriş yapmak için yeniden aç."),
            )
        };
        let error = error.filter(|_| !no_webkit).map(|e| self.shop_error(&e));
        let rows = self.login_rows();
        self.console.over_focus.step(&rows, 0, 0);
        let col = self.console.over_focus.col();
        let mut pills = div().flex().flex_wrap().justify_center().gap(px(14. * u));
        for (c, item) in rows[0].items.iter().enumerate() {
            let glow = if c == col { 1. } else { 0. };
            pills = pills.child(self.console_pill(item, ("over-login", 0, c), glow, f, cx));
        }
        let color = crate::ui::shops_page::shop_color(shop);
        Some(
            div()
                .id("console-login")
                .absolute()
                .inset_0()
                .occlude()
                .flex()
                .items_center()
                .justify_center()
                .bg(gpui::black().opacity(0.68))
                .child(
                    div()
                        .w(px((860. * u).min(f.vw * 0.9)))
                        .rounded(px(28. * u))
                        .overflow_hidden()
                        .border_1()
                        .border_color(cpal::glass_line())
                        .bg(cpal::glass_dark())
                        .flex()
                        .flex_col()
                        .items_center()
                        .child(
                            div()
                                .w_full()
                                .h(px(230. * u))
                                .rounded_t(px(28. * u))
                                .flex()
                                .items_center()
                                .justify_center()
                                .bg(linear_gradient(
                                    180.,
                                    linear_color_stop(color.opacity(0.55), 0.),
                                    linear_color_stop(color.opacity(0.), 1.),
                                ))
                                .child(
                                    div()
                                        .relative()
                                        .size(px(180. * u))
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .when(waiting, |d| {
                                            d.child(
                                                div().absolute().inset_0().child(
                                                    crate::ui::loader::spinner(180. * u, f.still),
                                                ),
                                            )
                                        })
                                        .child(crate::ui::shops_page::shop_mark(shop, 92. * u)),
                                ),
                        )
                        .child(
                            div()
                                .w_full()
                                .px(px(48. * u))
                                .pb(px(48. * u))
                                .flex()
                                .flex_col()
                                .items_center()
                                .text_center()
                                .gap(px(16. * u))
                                .child(
                                    div()
                                        .text_size(px(34. * u))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .child(title),
                                )
                                .when(!text.is_empty(), |d| {
                                    d.child(
                                        div()
                                            .text_size(px(22. * u))
                                            .text_color(cpal::muted())
                                            .child(text),
                                    )
                                })
                                .children(error.map(|e| {
                                    div()
                                        .w_full()
                                        .text_size(px(21. * u))
                                        .text_color(pal::warning())
                                        .child(e)
                                }))
                                .child(div().pt(px(18. * u)).child(pills)),
                        ),
                )
                .into_any_element(),
        )
    }

    /// The stores one is not logged in to: one note, and the way to log in to each.
    pub(super) fn login_notice(
        &self,
        row: &Row,
        ix: usize,
        glows: &[f32],
        f: Frame,
        cx: &mut Context<Self>,
    ) -> Div {
        let u = f.u;
        let shops: Vec<Shop> = row
            .items
            .iter()
            .filter_map(|i| match i.act {
                Act::Login(s) => Some(s),
                _ => None,
            })
            .collect();
        // As on the desktop's My games: each store's square mark, its name and a way in.
        let mut cards = div().flex().gap(px(16. * u)).w(px(f.width));
        for (col, shop) in shops.into_iter().enumerate() {
            let focused = glows[col] > 0.5;
            let (fg, soft) = if focused {
                (cpal::on_focus(), cpal::on_focus().opacity(0.6))
            } else {
                (cpal::text(), cpal::muted())
            };
            let act = Act::Login(shop);
            cards = cards.child(
                div()
                    .id(("console-login", ix * 1000 + col))
                    .flex_1()
                    .min_w_0()
                    .h(px(80. * u))
                    .px(px(16. * u))
                    .flex()
                    .items_center()
                    .gap(px(14. * u))
                    .rounded(px(18. * u))
                    .border_1()
                    .cursor_pointer()
                    .map(|d| {
                        if focused {
                            d.bg(cpal::focus()).border_color(gpui::transparent_black())
                        } else {
                            d.bg(cpal::glass())
                                .border_color(cpal::glass_line())
                                .hover(|h| h.bg(cpal::glass_hi()))
                        }
                    })
                    .child(crate::ui::shops_page::shop_mark(shop, 50. * u))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .child(
                                div()
                                    .truncate()
                                    .text_size(px(21. * u))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(fg)
                                    .child(shop.name()),
                            )
                            .child(
                                div()
                                    .truncate()
                                    .text_size(px(17. * u))
                                    .text_color(soft)
                                    .child(self.tr("Not logged in", "Giriş yapılmadı")),
                            ),
                    )
                    .child(
                        div()
                            .flex_none()
                            .h(px(42. * u))
                            .px(px(16. * u))
                            .flex()
                            .items_center()
                            .rounded(px(12. * u))
                            .bg(if focused { pal::accent() } else { pal::accent().opacity(0.85) })
                            .text_size(px(18. * u))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(gpui::white())
                            .child(self.tr("Log in", "Giriş yap")),
                    )
                    .on_click(cx.listener(move |this, _, w, cx| {
                        this.console_click(false, (ix, col), act.clone(), w, cx)
                    })),
            );
        }
        div()
            .absolute()
            .left(px(f.margin))
            .top(px(4. * u))
            .flex()
            .child(cards)
    }
}

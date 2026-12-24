//! Downloads: what runs now, what waits, what is done.

use super::*;

impl Library {
    /// One row of the downloads screen.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn download_row(
        &mut self,
        mut out: Div,
        row: &Row,
        ix: usize,
        glows: &[f32],
        (first, last, right): (bool, bool, bool),
        f: Frame,
        cx: &mut Context<Self>,
    ) -> Div {
        let u = f.u;
        let _ = right;
        let (x, w) = (f.margin, f.width);
        let mut top = 0.;
        // A group's title (lines have theirs drawn already, as in the settings).
        if let Some(title) = &row.title {
            if row.kind != Kind::Line {
                out = out.child(
                    div()
                        .absolute()
                        .left(px(x + 4. * u))
                        .top(px(22. * u))
                        .text_size(px(20. * u))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(cpal::muted())
                        .child(title.clone()),
                );
            }
            top = 64. * u;
        }
        let place = |d: AnyElement, y: f32, x: f32, w: f32, h: f32| {
            div()
                .absolute()
                .left(px(x))
                .top(px(y))
                .w(px(w))
                .h(px(h))
                .child(d)
        };
        if row.kind == Kind::Pills
            && row
                .items
                .iter()
                .all(|i| matches!(i.look, Look::Pill { .. }))
        {
            let mut line = div().flex().items_center().gap(px(10. * u));
            for (col, item) in row.items.iter().enumerate() {
                line = line.child(self.toolbar_button(item, (ix, col), glows[col], f, cx));
            }
            // Buttons under lines stand a little apart from them; the tabs do not.
            let apart = if ix > 0 { 16. * u } else { 0. };
            return out.child(
                div()
                    .absolute()
                    .left(px(x))
                    .top(px(top + apart))
                    .child(line),
            );
        }
        // What is done: small cards side by side.
        if row.kind == Kind::Pills {
            let mut line = div().flex().items_center().gap(px(14. * u));
            for (col, item) in row.items.iter().enumerate() {
                line = line.child(self.done_chip(item, (ix, col), glows[col], f, cx));
            }
            return out.child(div().absolute().left(px(x)).top(px(top)).child(line));
        }
        let Some(item) = row.items.first() else {
            return out;
        };
        // Something downloading: a large card.
        if item.progress.is_some() {
            let card = self.download_card(item, ix, glows[0], f, cx);
            return out.child(place(card, top, x, w, 260. * u));
        }
        // Everything else: lines in groups, as the settings are.
        let line_h = group_h(row, u) - top;
        let line = self.console_line_as(
            item,
            ("line", ix),
            glows[0],
            LineStyle::Group(first, last),
            f,
            cx,
        );
        out.child(place(line, top, x, w, line_h))
    }

    /// Something that is done downloading: a small card with its cover and when.
    pub(super) fn done_chip(
        &mut self,
        item: &Item,
        (row, col): (usize, usize),
        glow: f32,
        f: Frame,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let u = f.u;
        let focused = glow > 0.5;
        let (icon, art) = match &item.look {
            Look::Line { icon, art, .. } => (*icon, art.clone()),
            _ => ("circle-check", None),
        };
        let picture = art.map(|a| self.console_art(&a, "", (32. * u, 48. * u, 6. * u), cx));
        let ok = icon == "circle-check";
        let act = item.act.clone();
        div()
            .id(("console-done", row * 1000 + col))
            .h(px(72. * u))
            .pl(px(14. * u))
            .pr(px(20. * u))
            .flex()
            .items_center()
            .gap(px(14. * u))
            .rounded(px(20. * u))
            .cursor_pointer()
            .border_1()
            .map(|d| {
                if focused {
                    d.bg(cpal::focus()).border_color(gpui::transparent_black())
                } else {
                    d.bg(cpal::glass()).border_color(cpal::glass_line())
                }
            })
            .children(picture)
            .child(
                div()
                    .flex()
                    .flex_col()
                    .max_w(px(260. * u))
                    .child(
                        div()
                            .truncate()
                            .text_size(px(19. * u))
                            .text_color(if focused {
                                cpal::on_focus()
                            } else {
                                cpal::text()
                            })
                            .child(item.label.clone()),
                    )
                    .child(
                        div()
                            .truncate()
                            .text_size(px(15. * u))
                            .text_color(if focused {
                                cpal::on_focus().opacity(0.6)
                            } else {
                                cpal::muted()
                            })
                            .child(item.sub.clone()),
                    ),
            )
            .child(style::icon(
                icon,
                20. * u,
                if ok {
                    gpui::rgb(0x34d399).into()
                } else {
                    pal::danger()
                },
            ))
            .on_click(cx.listener(move |this, _, w, cx| {
                this.console_click(false, (row, col), act.clone(), w, cx)
            }))
            .into_any_element()
    }

    /// What downloads now: a card with its cover, how far it is, and its buttons.
    pub(super) fn download_card(
        &mut self,
        item: &Item,
        ix: usize,
        glow: f32,
        f: Frame,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let u = f.u;
        let focused = glow > 0.5;
        let p = item.progress.unwrap_or(0.);
        // The bar glides to where it is, however rarely that is known.
        let at = {
            let at = self.console.bars.entry(item.label.clone()).or_insert(p);
            if f.still || p < *at {
                *at = p;
            }
            *at += (p - *at) * f.ease * 0.22;
            if p - *at > 0.0005 {
                self.console.unsettled = true;
            } else {
                *at = p;
            }
            *at
        };
        let art = match &item.look {
            Look::Line { art, .. } => art.clone(),
            _ => None,
        };
        let picture = art
            .as_ref()
            .map(|a| self.console_art(a, &item.label, (130. * u, 195. * u, 16. * u), cx));
        // "Downloading · Steam".
        let (word, store) = match &item.act {
            Act::SteamMoveMenu => (self.tr("MOVING", "TAŞINIYOR"), Some("STEAM".to_string())),
            Act::SteamDownload(_) => (
                self.tr("DOWNLOADING", "İNDİRİLİYOR"),
                Some("STEAM".to_string()),
            ),
            Act::DownloadMenu(key) => (
                self.tr("DOWNLOADING", "İNDİRİLİYOR"),
                arkor_launch::shops::parse_key(key).map(|(s, _, _)| s.short_name().to_uppercase()),
            ),
            _ => (self.tr("DOWNLOADING", "İNDİRİLİYOR"), None),
        };
        let eyebrow = match store {
            Some(s) => format!("{word} · {s}"),
            None => word.to_string(),
        };
        // Its buttons (with the mouse; the pad's A opens the same choices, X cancels).
        let buttons: Vec<(&'static str, &'static str, Act)> = match &item.act {
            Act::DownloadMenu(key) => vec![
                (
                    "pause",
                    self.tr("Pause", "Duraklat"),
                    Act::Download(key.clone()),
                ),
                (
                    "x",
                    self.tr("Cancel", "İptal et"),
                    Act::CancelDownload(key.clone()),
                ),
            ],
            Act::SteamDownload(appid) => vec![(
                "ellipsis",
                self.tr("Options", "Seçenekler"),
                Act::SteamDownload(*appid),
            )],
            Act::SteamMoveMenu => vec![(
                "x",
                self.tr("Stop moving", "Taşımayı durdur"),
                Act::SteamMoveCancel,
            )],
            _ => Vec::new(),
        };
        let percent = match &item.look {
            Look::Line {
                value: Value::Text(t),
                ..
            } => t.clone(),
            _ => self.percent(p),
        };
        let accent = pal::accent_light();
        let mut row_buttons = div().flex().items_center().gap(px(10. * u));
        for (n, (icon, label, act)) in buttons.into_iter().enumerate() {
            row_buttons = row_buttons.child(
                div()
                    .id(("console-dl-button", ix * 10 + n))
                    .h(px(48. * u))
                    .px(px(20. * u))
                    .flex()
                    .items_center()
                    .gap(px(12. * u))
                    .rounded_full()
                    .cursor_pointer()
                    .bg(cpal::glass_hi())
                    .border_1()
                    .border_color(cpal::glass_line())
                    .hover(|h| h.bg(cpal::text().opacity(0.22)))
                    .text_size(px(18. * u))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(style::icon(icon, 18. * u, cpal::text()))
                    .child(label)
                    .on_click(
                        cx.listener(move |this, _, w, cx| this.console_do(act.clone(), w, cx)),
                    ),
            );
        }
        let act = item.act.clone();
        div()
            .id(("console-dl", ix))
            .size_full()
            .py(px(32. * u))
            .pl(px(32. * u))
            .pr(px(36. * u))
            .flex()
            .items_center()
            .gap(px(36. * u))
            .rounded(px(32. * u))
            .cursor_pointer()
            .map(|d| {
                if focused {
                    d.bg(cpal::glass_hi())
                        .border(px(3. * u))
                        .border_color(cpal::focus())
                } else {
                    d.bg(cpal::glass())
                        .border_1()
                        .border_color(cpal::glass_line())
                }
            })
            .children(picture)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(10. * u))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(10. * u))
                            .child(div().size(px(9. * u)).rounded_full().bg(accent))
                            .child(
                                spaced(&eyebrow, 15. * u, 0.1)
                                    .text_size(px(15. * u))
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(accent),
                            ),
                    )
                    .child(
                        div()
                            .truncate()
                            .text_size(px(40. * u))
                            .font_weight(FontWeight::BOLD)
                            .child(item.label.clone()),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(16. * u))
                            .child(
                                div()
                                    .flex_1()
                                    .max_w(px(700. * u))
                                    .h(px(10. * u))
                                    .rounded_full()
                                    .bg(cpal::text().opacity(0.2))
                                    .child(
                                        div()
                                            .h_full()
                                            .rounded_full()
                                            .w(relative(at.clamp(0.005, 1.)))
                                            .bg(style::accent_gradient()),
                                    ),
                            )
                            .child(
                                div()
                                    .text_size(px(26. * u))
                                    .font_weight(FontWeight::BOLD)
                                    .child(percent),
                            ),
                    )
                    .child(
                        div()
                            .truncate()
                            .text_size(px(19. * u))
                            .text_color(cpal::muted())
                            .child(item.sub.clone()),
                    )
                    .child(row_buttons),
            )
            .on_click(cx.listener(move |this, _, w, cx| {
                this.console_click(false, (ix, 0), act.clone(), w, cx)
            }))
            .into_any_element()
    }
}

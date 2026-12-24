//! Covers and pills: games in a grid or on a shelf.

use super::*;

impl Library {
    /// The cover of an item.
    pub(super) fn console_art(
        &mut self,
        art: &Art,
        label: &str,
        (w, h, radius): (f32, f32, f32),
        cx: &mut Context<Self>,
    ) -> AnyElement {
        match art {
            Art::Game(id) => match self.covers.get(id).cloned().flatten() {
                Some(path) => cover_art::cover(path, radius, self.moving())
                    .w(px(w))
                    .h(px(h))
                    .flex_none()
                    .into_any_element(),
                None => div()
                    .w(px(w))
                    .h(px(h))
                    .flex_none()
                    .rounded(px(radius))
                    .bg(style::accent_gradient())
                    .flex()
                    .items_center()
                    .justify_center()
                    .overflow_hidden()
                    .p(px(w * 0.08))
                    .text_size(px((w * 0.12).max(9.)))
                    .line_height(px((w * 0.15).max(11.)))
                    .font_weight(FontWeight::BOLD)
                    .text_color(pal::on_accent())
                    .child(
                        // A long name wraps (also at `-`, `_` and `.`) and stays on the tile.
                        div()
                            .w_full()
                            .min_w_0()
                            .text_center()
                            .overflow_hidden()
                            .line_clamp(4)
                            .child(breakable(label)),
                    )
                    .into_any_element(),
            },
            Art::Shop(shop, id) => self.shop_art(*shop, id, label, (w, h, radius), cx),
            Art::File(path, _) => cover_art::cover(path.clone(), radius, false)
                .w(px(w))
                .h(px(h))
                .flex_none()
                .into_any_element(),
        }
    }

    pub(super) fn console_tile(
        &mut self,
        item: &Item,
        (row, col): (usize, usize),
        (x, y, w, h): (f32, f32, f32, f32),
        (glow, shelf): (f32, bool),
        f: Frame,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let u = f.u;
        let Look::Cover(art) = &item.look else {
            return div().into_any_element();
        };
        let k = 1. + f.grow() * glow;
        let (bw, bh) = (w * k, h * k);
        let radius = f.corners * u;
        let focus = self.console_focus_color();
        // On a shelf the covers without the focus step back, so the focused one stands out
        // among colourful art.
        let dim = if shelf { 1. - glow } else { 0. };
        let picture = self.console_art(art, &item.label, (bw, bh, radius), cx);
        let act = item.act.clone();
        div()
            .id(("console-tile", row * 1000 + col))
            .absolute()
            .left(px(x - (bw - w) / 2.))
            .top(px(y - (bh - h) / 2.))
            .w(px(bw))
            .cursor_pointer()
            .child(
                div()
                    .relative()
                    .w(px(bw))
                    .h(px(bh))
                    .rounded(px(radius))
                    // The focus is a white ring with a soft white light around it.
                    .when(glow > 0.01, |d| {
                        d.shadow(vec![
                            BoxShadow {
                                color: focus.opacity(glow),
                                offset: point(px(0.), px(0.)),
                                blur_radius: px(0.),
                                spread_radius: px(3. * u),
                                inset: false,
                            },
                            BoxShadow {
                                color: focus.opacity(0.22 * glow),
                                offset: point(px(0.), px(0.)),
                                blur_radius: px(36. * u),
                                spread_radius: px(3. * u),
                                inset: false,
                            },
                        ])
                    })
                    .child(picture)
                    .when(dim > 0.01, |d| {
                        d.child(
                            div()
                                .absolute()
                                .inset_0()
                                .rounded(px(radius))
                                .bg(cpal::dim().opacity(dim)),
                        )
                    })
                    .children(item.mark.map(|icon| {
                        div()
                            .absolute()
                            .top(px(10. * u))
                            .left(px(10. * u))
                            .size(px(36. * u))
                            .rounded_full()
                            .bg(cpal::glass_dark())
                            .border_1()
                            .border_color(cpal::glass_line())
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(style::icon(icon, 18. * u, pal::success()))
                    }))
                    .children(item.progress.map(|p| {
                        div()
                            .absolute()
                            .left(px(10. * u))
                            .right(px(10. * u))
                            .bottom(px(10. * u))
                            .child(downloads_page::progress_bar(Some(p)))
                    })),
            )
            .child(
                div()
                    .pt(px(12. * u))
                    .w(px(bw))
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .truncate()
                            .text_size(px(20. * u))
                            .font_weight(if glow > 0.5 {
                                FontWeight::SEMIBOLD
                            } else {
                                FontWeight::MEDIUM
                            })
                            .text_color(if glow > 0.5 {
                                cpal::text()
                            } else {
                                cpal::text_soft()
                            })
                            .child(item.label.clone()),
                    )
                    .child(
                        div()
                            .truncate()
                            .text_size(px(16. * u))
                            .text_color(cpal::muted())
                            .child(item.sub.clone()),
                    ),
            )
            .on_click(cx.listener(move |this, _, w, cx| {
                this.console.pad = false;
                this.console.focus_mut().set(row, col);
                this.console_do(act.clone(), w, cx);
            }))
            .into_any_element()
    }

    /// A cover of a grid: it keeps its size; the focus is a white ring a little outside it.
    pub(super) fn grid_tile(
        &mut self,
        item: &Item,
        (row, col): (usize, usize),
        (x, y, w, h): (f32, f32, f32, f32),
        glow: f32,
        f: Frame,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let u = f.u;
        let Look::Cover(art) = &item.look else {
            return div().into_any_element();
        };
        let radius = (f.corners + 6.) * u;
        let ring = self.console_focus_color();
        let picture = self.console_art(art, &item.label, (w, h, radius), cx);
        let focused = glow > 0.5;
        let act = item.act.clone();
        // Each mark in its own colour: a favourite's star is gold.
        let mark_color = |icon: &str| match icon {
            "star" => gpui::rgb(0xfbbf24).into(),
            _ => pal::success(),
        };
        div()
            .id(("console-tile", row * 1000 + col))
            .absolute()
            .left(px(x))
            .top(px(y))
            .w(px(w))
            .cursor_pointer()
            .child(
                div()
                    .relative()
                    .w(px(w))
                    .h(px(h))
                    .when(glow > 0.01, |d| {
                        d.child(
                            div()
                                .absolute()
                                .top(px(-6. * u))
                                .left(px(-6. * u))
                                .w(px(w + 12. * u))
                                .h(px(h + 12. * u))
                                .rounded(px(radius + 6. * u))
                                .border(px(3. * u))
                                .border_color(ring.opacity(glow))
                                .shadow(vec![BoxShadow {
                                    color: ring.opacity(0.22 * glow),
                                    offset: point(px(0.), px(0.)),
                                    blur_radius: px(48. * u),
                                    spread_radius: px(0.),
                                    inset: false,
                                }]),
                        )
                    })
                    .child(picture)
                    .children(item.mark.map(|icon| {
                        div()
                            .absolute()
                            .top(px(12. * u))
                            .left(px(12. * u))
                            .size(px(36. * u))
                            .rounded_full()
                            .bg(cpal::glass_dark())
                            .border_1()
                            .border_color(cpal::glass_line())
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(style::icon(icon, 18. * u, mark_color(icon)))
                    }))
                    .children(item.tag.map(|tag| {
                        div()
                            .absolute()
                            .left(px(12. * u))
                            .bottom(px(12. * u))
                            .px(px(10. * u))
                            .py(px(5. * u))
                            .rounded(px(10. * u))
                            .bg(cpal::glass_dark())
                            .border_1()
                            .border_color(cpal::glass_line())
                            .text_size(px(15. * u))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(tag)
                    }))
                    .children(item.progress.map(|p| {
                        div()
                            .absolute()
                            .left(px(16. * u))
                            .right(px(16. * u))
                            .bottom(px(18. * u))
                            .h(px(6. * u))
                            .rounded_full()
                            .bg(cpal::text().opacity(0.2))
                            .child(
                                div()
                                    .h_full()
                                    .rounded_full()
                                    .w(relative(p.clamp(0.005, 1.)))
                                    .bg(cpal::text()),
                            )
                    })),
            )
            .when(!f.tight, |d| {
                d.child(
                    div()
                        .pt(px(14. * u))
                        .pl(px(4. * u))
                        .w(px(w))
                        .flex()
                        .flex_col()
                        .gap(px(4. * u))
                        .child(
                            div()
                                .truncate()
                                .text_size(px(20. * u))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(if focused {
                                    cpal::text()
                                } else {
                                    cpal::text_soft()
                                })
                                .child(item.label.clone()),
                        )
                        .child(
                            div()
                                .truncate()
                                .text_size(px(16. * u))
                                .text_color(cpal::muted())
                                .child(item.sub.clone()),
                        ),
                )
            })
            .on_click(cx.listener(move |this, _, w, cx| {
                this.console.pad = false;
                this.console.focus_mut().set(row, col);
                this.console_do(act.clone(), w, cx);
            }))
            .into_any_element()
    }

    /// Takes the focus by mouse, then acts (`over`: on what is over the screen).
    pub(super) fn console_click(
        &mut self,
        over: bool,
        (row, col): (usize, usize),
        act: Act,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.console.pad = false;
        if over {
            self.console.over_focus.set(row, col);
        } else {
            self.console.focus_mut().set(row, col);
        }
        self.console_do(act, window, cx);
    }

    pub(super) fn console_pill(
        &self,
        item: &Item,
        id: (&'static str, usize, usize),
        glow: f32,
        f: Frame,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let u = f.u;
        let (icon, on, main) = match &item.look {
            Look::Pill { icon, on, main } => (*icon, *on, *main),
            _ => ("circle", false, false),
        };
        let focused = glow > 0.5;
        let color = if focused {
            cpal::on_focus()
        } else {
            cpal::text()
        };
        let act = item.act.clone();
        let over = id.0.starts_with("over");
        // "…": a round button of three dots.
        let more = icon == "ellipsis";
        div()
            .id((id.0, id.1 * 1000 + id.2))
            .flex_none()
            .h(px(if main { 72. } else { 64. } * u))
            .when(more, |d| d.w(px(64. * u)).justify_center())
            .when(!more, |d| d.px(px(if main { 64. } else { 28. } * u)))
            .flex()
            .items_center()
            .gap(px(12. * u))
            .rounded_full()
            .text_size(px(if main { 26. } else { 22. } * u))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(color)
            .cursor_pointer()
            .border_1()
            .border_color(if focused {
                gpui::transparent_black()
            } else if on {
                pal::accent()
            } else {
                cpal::glass_line()
            })
            .map(|d| {
                if focused {
                    // White, with a soft light: the one thing on the screen that is white.
                    d.bg(cpal::focus()).shadow(vec![BoxShadow {
                        color: cpal::focus().opacity(0.25),
                        offset: point(px(0.), px(0.)),
                        blur_radius: px(40. * u),
                        spread_radius: px(0.),
                        inset: false,
                    }])
                } else if on {
                    d.bg(pal::accent().opacity(0.35))
                } else {
                    d.bg(cpal::glass()).hover(|h| h.bg(cpal::glass_hi()))
                }
            })
            .map(|d| {
                if more {
                    d.gap(px(5. * u))
                        .children((0..3).map(|_| div().size(px(6. * u)).rounded_full().bg(color)))
                } else {
                    d.child(if icon == "loader-circle" {
                        crate::ui::loader::spinner(30. * u, f.still)
                    } else {
                        style::icon(icon, if main { 26. } else { 22. } * u, color)
                            .into_any_element()
                    })
                    .child(item.label.clone())
                }
            })
            .on_click(cx.listener(move |this, _, w, cx| {
                this.console_click(over, (id.1, id.2), act.clone(), w, cx)
            }))
            .into_any_element()
    }
}

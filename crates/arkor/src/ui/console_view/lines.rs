//! Rows of settings, the toolbar with its search, and cards that stand out.

use super::*;

impl Library {
    /// The library's and the stores' first row: a search field at the left, the filters
    /// as one segmented control and the other buttons at the right.
    pub(super) fn console_toolbar(
        &self,
        row: &Row,
        ix: usize,
        top: f32,
        glows: &[f32],
        f: Frame,
        cx: &mut Context<Self>,
    ) -> Div {
        let u = f.u;
        let mut search = None;
        let mut seg = div()
            .h(px(64. * u))
            .px(px(6. * u))
            .flex()
            .items_center()
            .gap(px(4. * u))
            .rounded_full()
            .bg(cpal::glass_dark())
            .border_1()
            .border_color(cpal::glass_line());
        let mut rest = div().flex().items_center().gap(px(12. * u));
        for (col, item) in row.items.iter().enumerate() {
            let glow = glows[col];
            match item.act {
                Act::Search | Act::ClearSearch => {
                    search = Some(self.console_search_field(item, (ix, col), glow, f, cx));
                }
                Act::Filter(_) | Act::ShopTab(_) => {
                    seg = seg.child(self.console_chip(item, (ix, col), glow, f, cx));
                }
                _ => {
                    rest = rest.child(self.toolbar_button(item, (ix, col), glow, f, cx));
                }
            }
        }
        div()
            .absolute()
            .left(px(f.margin))
            .top(px(top + 8. * u))
            .w(px(f.width))
            .flex()
            .items_center()
            .justify_between()
            .gap(px(24. * u))
            // The field gives way when the buttons need the room.
            .child(div().flex_1().min_w(px(260. * u)).flex().children(search))
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap(px(12. * u))
                    .child(seg)
                    .child(rest),
            )
    }

    /// The search field of a toolbar (it opens the on-screen keyboard).
    pub(super) fn console_search_field(
        &self,
        item: &Item,
        (row, col): (usize, usize),
        glow: f32,
        f: Frame,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let u = f.u;
        let focused = glow > 0.5;
        let query = self.console.query.trim().to_string();
        let placeholder = match self.console.screen() {
            Screen::Stores => self.tr("Search the stores", "Mağazalarda ara"),
            _ => self.tr("Search the library", "Kütüphanede ara"),
        };
        let (fg, soft) = if focused {
            (cpal::on_focus(), cpal::on_focus().opacity(0.6))
        } else {
            (cpal::text(), cpal::muted())
        };
        let act = item.act.clone();
        let wide = if self.console.screen() == Screen::Library {
            560.
        } else {
            480.
        };
        div()
            .id(("console-search", row * 1000 + col))
            .w_full()
            .max_w(px(wide * u))
            .h(px(64. * u))
            .pl(px(22. * u))
            .pr(px(12. * u))
            .flex()
            .items_center()
            .gap(px(14. * u))
            .rounded_full()
            .cursor_pointer()
            .map(|d| {
                if focused {
                    d.bg(cpal::focus())
                } else {
                    d.bg(cpal::glass_dark())
                        .border_1()
                        .border_color(cpal::glass_line())
                }
            })
            .child(style::icon("search", 22. * u, soft))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_size(px(21. * u))
                    .text_color(if query.is_empty() { soft } else { fg })
                    .child(if query.is_empty() {
                        placeholder.to_string()
                    } else {
                        query
                    }),
            )
            .child(if matches!(item.act, Act::ClearSearch) {
                style::icon("x", 20. * u, soft).into_any_element()
            } else {
                self.console_glyph(if self.console.pad { "Y" } else { "Ctrl F" }, f)
                    .into_any_element()
            })
            .on_click(cx.listener(move |this, _, w, cx| {
                this.console_click(false, (row, col), act.clone(), w, cx)
            }))
            .into_any_element()
    }

    /// A choice in a segmented control: the chosen one is bright glass, the focused one white.
    pub(super) fn console_chip(
        &self,
        item: &Item,
        (row, col): (usize, usize),
        glow: f32,
        f: Frame,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let u = f.u;
        let focused = glow > 0.5;
        let (icon, on) = match &item.look {
            Look::Pill { icon, on, .. } => (*icon, *on),
            _ => ("circle", false),
        };
        // The chosen one is white; the focus is a white edge (on the chosen one, its light).
        let color = if on {
            cpal::on_focus()
        } else if focused {
            cpal::text()
        } else {
            cpal::text_soft()
        };
        let act = item.act.clone();
        div()
            .id(("console-chip", row * 1000 + col))
            .h(px(52. * u))
            .px(px(20. * u))
            .flex()
            .flex_none()
            .items_center()
            .gap(px(10. * u))
            .rounded_full()
            .cursor_pointer()
            .text_size(px(20. * u))
            .font_weight(if on || focused {
                FontWeight::SEMIBOLD
            } else {
                FontWeight::MEDIUM
            })
            .text_color(color)
            .map(|d| match (on, focused) {
                (true, true) => d.bg(cpal::focus()).shadow(vec![BoxShadow {
                    color: cpal::focus().opacity(0.3),
                    offset: point(px(0.), px(0.)),
                    blur_radius: px(24. * u),
                    spread_radius: px(0.),
                    inset: false,
                }]),
                (true, false) => d.bg(cpal::focus()),
                (false, true) => d
                    .bg(cpal::glass_hi())
                    .border(px(2. * u))
                    .border_color(cpal::focus()),
                (false, false) => d.hover(|h| h.bg(cpal::glass())),
            })
            // The stores show their marks; the library's filters are words only.
            .when(icon.starts_with("store-"), |d| {
                d.child(style::icon(icon, 20. * u, color))
            })
            .child(item.label.clone())
            .on_click(cx.listener(move |this, _, w, cx| {
                this.console_click(false, (row, col), act.clone(), w, cx)
            }))
            .into_any_element()
    }

    pub(super) fn console_line(
        &mut self,
        item: &Item,
        id: (&'static str, usize),
        glow: f32,
        f: Frame,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        self.console_line_as(item, id, glow, LineStyle::Card, f, cx)
    }

    pub(super) fn console_line_as(
        &mut self,
        item: &Item,
        id: (&'static str, usize),
        glow: f32,
        style_: LineStyle,
        f: Frame,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let u = f.u;
        let Look::Line { icon, value, art } = &item.look else {
            return div().into_any_element();
        };
        let focused = glow > 0.5;
        let rail = style_ == LineStyle::Rail;
        let grouped = matches!(style_, LineStyle::Group(..));
        let (fg, soft) = if focused {
            (cpal::on_focus(), cpal::on_focus().opacity(0.65))
        } else {
            (cpal::text(), cpal::muted())
        };
        // Bars glide to where they are, however rarely that is known.
        let bar = item.progress.map(|p| {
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
        });
        let card = bar.is_some();
        // Without a cover the bar runs under the writing (a disk's room), not over it.
        let (bar, under) = if art.is_none() {
            (None, bar)
        } else {
            (bar, None)
        };
        let picture = art.as_ref().map(|a| {
            let (w, h) = match a {
                Art::File(_, true) => (136. * u, 76. * u),
                Art::File(_, false) => (72. * u, 72. * u),
                // A download's card shows its cover larger (2:3, as covers are).
                _ if card => (80. * u, 120. * u),
                _ if grouped => (48. * u, 72. * u),
                _ => (60. * u, 80. * u),
            };
            self.console_art(a, "", (w, h, if grouped { 8. } else { 10. } * u), cx)
        });
        let value = match value {
            Value::None => None,
            Value::Text(t) if t.is_empty() => None,
            // A game's categories: how many are on, on a small label.
            Value::Text(t) if matches!(self.console.screen(), Screen::GameSettings(_)) => {
                Some(on_badge(t.clone(), focused, u).into_any_element())
            }
            // In a group a cover takes the icon's place; the icon goes with the value.
            Value::Text(t) if grouped && art.is_some() => Some(
                div()
                    .flex_none()
                    .flex()
                    .items_center()
                    .gap(px(8. * u))
                    .text_size(px(19. * u))
                    .text_color(if focused { soft } else { cpal::text_soft() })
                    .child(style::icon(icon, 18. * u, soft))
                    .child(div().max_w(px(520. * u)).truncate().child(t.clone()))
                    .into_any_element(),
            ),
            Value::Text(t) => Some(
                div()
                    .flex_none()
                    .max_w(px(620. * u))
                    .truncate()
                    .text_size(px(if rail { 18. } else { 22. } * u))
                    .text_color(soft)
                    .child(t.clone())
                    .into_any_element(),
            ),
            Value::Choice(t) => Some(
                div()
                    .flex_none()
                    .flex()
                    .items_center()
                    .gap(px(10. * u))
                    .text_size(px(22. * u))
                    .text_color(if focused { fg } else { cpal::text() })
                    .when(focused || grouped, |d| {
                        d.child(style::icon("chevron-left", 20. * u, soft))
                    })
                    .child(div().max_w(px(520. * u)).truncate().child(t.clone()))
                    .when(focused || grouped, |d| {
                        d.child(style::icon("chevron-right", 20. * u, soft))
                    })
                    .into_any_element(),
            ),
            Value::Switch(on) => Some(
                div()
                    .flex_none()
                    .w(px(68. * u))
                    .h(px(40. * u))
                    .p(px(4. * u))
                    .rounded_full()
                    .flex()
                    .when(*on, |d| d.justify_end())
                    .bg(if *on {
                        pal::accent()
                    } else if focused {
                        cpal::on_focus().opacity(0.2)
                    } else {
                        cpal::glass_hi()
                    })
                    .child(
                        div()
                            .size(px(32. * u))
                            .rounded_full()
                            .bg(gpui::white())
                            .shadow(vec![BoxShadow {
                                color: gpui::black().opacity(0.25),
                                offset: point(px(0.), px(2. * u)),
                                blur_radius: px(6. * u),
                                spread_radius: px(0.),
                                inset: false,
                            }]),
                    )
                    .into_any_element(),
            ),
        };
        let act = item.act.clone();
        let over = id.0.starts_with("over");
        let (row, col) = (id.1 % LINE_COL, id.1 / LINE_COL);
        // Sizes: a card, a line of a group, a category at the left.
        let (pad, gap, icon_size, label_size, sub_size) = match style_ {
            LineStyle::Card => (24., 22., 28., 25., 19.),
            LineStyle::Group(..) => (32., 18., 24., 22., 17.),
            LineStyle::Rail => (18., 16., 22., 22., 17.),
        };
        let icon_color = if rail && !focused {
            cpal::muted()
        } else {
            soft
        };
        div()
            .id(id)
            .relative()
            .size_full()
            .px(px(pad * u))
            .flex()
            .items_center()
            .gap(px(gap * u))
            .overflow_hidden()
            .cursor_pointer()
            .map(|d| match style_ {
                LineStyle::Card => {
                    let d = d.rounded(px((f.corners + 8.) * u));
                    if focused {
                        d.bg(cpal::focus()).shadow(vec![BoxShadow {
                            color: cpal::focus().opacity(0.18),
                            offset: point(px(0.), px(0.)),
                            blur_radius: px(36. * u),
                            spread_radius: px(0.),
                            inset: false,
                        }])
                    } else {
                        d.bg(cpal::glass())
                            .border_1()
                            .border_color(cpal::glass_line())
                            .hover(|h| h.bg(cpal::glass_hi()))
                    }
                }
                // One part of a rounded group: its ends are round, a hairline between.
                LineStyle::Group(first, last) => {
                    let r = px(28. * u);
                    let d = d.border_l_1().border_r_1().border_color(cpal::glass_line());
                    let d = if first {
                        d.rounded_t(r).border_t_1()
                    } else {
                        d
                    };
                    let d = if last { d.rounded_b(r).border_b_1() } else { d };
                    if focused {
                        d.bg(cpal::focus())
                    } else {
                        d.bg(cpal::glass()).hover(|h| h.bg(cpal::glass_hi()))
                    }
                }
                LineStyle::Rail => {
                    let d = d.rounded(px(18. * u));
                    if focused {
                        d.bg(cpal::focus())
                    } else {
                        d.hover(|h| h.bg(cpal::glass()))
                    }
                }
            })
            .when(
                matches!(style_, LineStyle::Group(_, false)) && !focused,
                |d| {
                    d.child(
                        div()
                            .absolute()
                            .left(px(32. * u))
                            .right(px(32. * u))
                            .bottom_0()
                            .h(px(1.))
                            .bg(cpal::glass_line()),
                    )
                },
            )
            .child(match picture {
                Some(p) => p,
                None if *icon == "loader-circle" => crate::ui::loader::spinner(34. * u, f.still),
                // A line that says what it is about: its icon on a tile, as on the desktop.
                None if grouped && !item.sub.is_empty() => div()
                    .size(px(52. * u))
                    .flex_none()
                    .rounded(px(14. * u))
                    .flex()
                    .items_center()
                    .justify_center()
                    .bg(if focused {
                        pal::accent()
                    } else {
                        pal::accent().opacity(0.22)
                    })
                    .child(style::icon(
                        icon,
                        24. * u,
                        if focused { gpui::white() } else { pal::accent_light() },
                    ))
                    .into_any_element(),
                None => style::icon(icon, icon_size * u, icon_color).into_any_element(),
            })
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(2. * u))
                    .child(
                        div()
                            .truncate()
                            .text_size(px(label_size * u))
                            .font_weight(if rail && focused {
                                FontWeight::SEMIBOLD
                            } else {
                                FontWeight::MEDIUM
                            })
                            .text_color(if rail && !focused {
                                cpal::text_soft()
                            } else {
                                fg
                            })
                            .child(item.label.clone()),
                    )
                    .when(!item.sub.is_empty(), |d| {
                        d.child(
                            div()
                                .truncate()
                                .text_size(px(sub_size * u))
                                .text_color(soft)
                                .child(item.sub.clone()),
                        )
                    })
                    .children(under.map(|p| {
                        div()
                            .mt(px(6. * u))
                            .w_full()
                            .h(px(6. * u))
                            .rounded_full()
                            .bg(if focused {
                                cpal::on_focus().opacity(0.12)
                            } else {
                                cpal::text().opacity(0.12)
                            })
                            .child(
                                div()
                                    .h_full()
                                    .rounded_full()
                                    .w(relative(p.max(0.005)))
                                    .bg(style::accent_gradient()),
                            )
                    })),
            )
            .children(value)
            .children(bar.map(|p| {
                div()
                    .absolute()
                    // A card's bar runs beside its cover, not over it.
                    .left(px(if card { 126. } else { 24. } * u))
                    .right(px(24. * u))
                    .bottom(px(if card { 18. } else { 6. } * u))
                    .h(px(if card { 8. } else { 5. } * u))
                    .rounded_full()
                    .bg(if focused {
                        cpal::on_focus().opacity(0.12)
                    } else {
                        cpal::text().opacity(0.12)
                    })
                    .child(
                        div()
                            .h_full()
                            .rounded_full()
                            .w(relative(p.max(0.005)))
                            .bg(style::accent_gradient()),
                    )
            }))
            .on_click(cx.listener(move |this, _, w, cx| {
                this.console_click(over, (row, col), act.clone(), w, cx)
            }))
            .into_any_element()
    }

    /// The accent colour as a card of colours: left and right (or a click) choose.
    pub(super) fn accent_card(
        &mut self,
        item: &Item,
        ix: usize,
        glow: f32,
        f: Frame,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let u = f.u;
        let focused = glow > 0.5;
        let now = self.global.appearance.accent.unwrap_or(pal::DEFAULT_ACCENT);
        let name = pal::ACCENTS
            .iter()
            .find(|(c, _, _)| *c == now)
            .map(|(_, en, tr)| self.tr(en, tr))
            .unwrap_or("");
        let mut swatches = div().flex().items_center().gap(px(20. * u));
        for (n, (c, _, _)) in pal::ACCENTS.iter().enumerate() {
            let pick = Act::Pick(crate::ui::console::Opt::Accent, format!("{c:06x}"));
            swatches = swatches.child(
                div()
                    .id(("console-swatch", n))
                    .size(px(56. * u))
                    .rounded_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .when(*c == now, |d| {
                        d.border(px(3. * u)).border_color(cpal::focus())
                    })
                    .child(
                        div()
                            .size(px(if *c == now { 40. } else { 44. } * u))
                            .rounded_full()
                            .bg(gpui::rgb(*c)),
                    )
                    .on_click(cx.listener(move |this, _, w, cx| {
                        this.console_click(false, (ix, 0), pick.clone(), w, cx)
                    })),
            );
        }
        let icon = match &item.look {
            Look::Line { icon, .. } => *icon,
            _ => "palette",
        };
        div()
            .id(("console-accent", ix))
            .size_full()
            .px(px(32. * u))
            .py(px(28. * u))
            .flex()
            .flex_col()
            .gap(px(20. * u))
            .rounded(px(28. * u))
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
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(14. * u))
                    .child(style::icon(icon, 24. * u, cpal::text_soft()))
                    .child(
                        div()
                            .text_size(px(26. * u))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(item.label.clone()),
                    )
                    .child(
                        div()
                            .text_size(px(22. * u))
                            .text_color(cpal::muted())
                            .child(format!("· {name}")),
                    ),
            )
            .child(swatches)
            .into_any_element()
    }

    /// The library and the stores: a toolbar over a grid of covers.
    pub(super) fn toolbar_screen(&self) -> bool {
        matches!(self.console.screen(), Screen::Library | Screen::Stores)
    }

    /// A button at the right of a toolbar (sorting, adding, only what is installed).
    pub(super) fn toolbar_button(
        &self,
        item: &Item,
        (row, col): (usize, usize),
        glow: f32,
        f: Frame,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let u = f.u;
        let (icon, on) = match &item.look {
            Look::Pill { icon, on, .. } => (*icon, *on),
            _ => ("circle", false),
        };
        let focused = glow > 0.5;
        let color = if focused {
            cpal::on_focus()
        } else {
            cpal::text()
        };
        let act = item.act.clone();
        div()
            .id(("console-tool", row * 1000 + col))
            .flex_none()
            .h(px(64. * u))
            .pl(px(22. * u))
            .pr(px(24. * u))
            .flex()
            .items_center()
            .gap(px(10. * u))
            .rounded_full()
            .cursor_pointer()
            .text_size(px(20. * u))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(color)
            .border_1()
            .map(|d| {
                if focused {
                    d.bg(cpal::focus()).border_color(gpui::transparent_black())
                } else if on {
                    d.bg(pal::accent().opacity(0.35))
                        .border_color(pal::accent())
                } else {
                    d.bg(cpal::glass_hi())
                        .border_color(cpal::glass_line())
                        .hover(|h| h.bg(cpal::text().opacity(0.22)))
                }
            })
            .child(style::icon(icon, 20. * u, color))
            .child(item.label.clone())
            .on_click(cx.listener(move |this, _, w, cx| {
                this.console_click(false, (row, col), act.clone(), w, cx)
            }))
            .into_any_element()
    }
}

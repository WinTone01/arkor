//! The quick menu: over a game, and as a sheet of its own.

use super::*;

impl Library {
    /// The quick menu: a panel at the side, the game (as it was) softened beside it; a click
    /// beside the panel goes back to the game.
    pub(super) fn quick_panel(
        &mut self,
        id: &str,
        rows: &[Row],
        item: &Option<Item>,
        f: Frame,
        entered: f32,
        cx: &mut Context<Self>,
    ) -> gpui::Stateful<Div> {
        let u = f.u;
        let w = (640. * u).min(f.vw * 0.55);
        let pad = 44. * u;
        let pf = Frame {
            vw: w,
            // The sheet floats 40 units clear of the top and the bottom.
            vh: f.vh - 80. * u,
            margin: pad,
            width: w - pad * 2.,
            ..f
        };
        let _ = pf;
        let body = self.quick_sheet(id, rows, item, f, cx);
        let slide = if f.still {
            0.
        } else {
            (1. - entered) * 56. * u
        };
        // The game's own picture, soft, beside the panel: it is at hand at once.
        let art = self.console.behind.as_ref().map(|b| b.path.clone());
        div()
            .id("quick")
            .absolute()
            .inset_0()
            .text_size(px(22. * u))
            .text_color(cpal::text())
            .bg(cpal::bg())
            .children(art.map(|p| {
                div()
                    .absolute()
                    .inset_0()
                    .opacity(0.55)
                    .child(cover_art::backdrop(p, Size::Blur, 0.).size_full())
            }))
            .child(div().absolute().inset_0().bg(linear_gradient(
                90.,
                linear_color_stop(gpui::black().opacity(0.62), 0.),
                linear_color_stop(gpui::black().opacity(0.28), 1.),
            )))
            .on_mouse_down(
                gpui::MouseButton::Left,
                cx.listener(|this, _, w, cx| this.quick_back(w, cx)),
            )
            .child(
                // A floating sheet of smoked glass, clear of the screen's edges.
                div()
                    .id("quick-panel")
                    .occlude()
                    .absolute()
                    .top(px(40. * u))
                    .bottom(px(40. * u))
                    .left(px(40. * u - slide))
                    .w(px(w))
                    .opacity(entered.max(0.02))
                    .overflow_hidden()
                    .rounded(px(40. * u))
                    .bg(cpal::glass_dark())
                    .border_1()
                    .border_color(cpal::glass_line())
                    .shadow(vec![BoxShadow {
                        color: gpui::black().opacity(0.45),
                        offset: point(px(0.), px(20. * u)),
                        blur_radius: px(60. * u),
                        spread_radius: px(0.),
                        inset: false,
                    }])
                    .child(body),
            )
    }

    /// The quick menu's sheet: the game, the way back, the two ways out, the levels as
    /// tall bars and the switches as round buttons, and what the buttons do.
    pub(super) fn quick_sheet(
        &mut self,
        id: &str,
        rows: &[Row],
        item: &Option<Item>,
        f: Frame,
        cx: &mut Context<Self>,
    ) -> Div {
        let u = f.u;
        let focus = self.console.focus();
        let at = (focus.row, focus.col());
        let free = self.console.overlay.is_none();
        let is = move |r: usize, c: usize| at == (r, c) && free;
        let g = self.library.get(id).cloned();
        let title = g.as_ref().map(|g| g.name.clone()).unwrap_or_default();
        // This session and all of it.
        let session = self
            .console
            .launching
            .as_ref()
            .filter(|l| l.id == id)
            .map(|l| l.at.elapsed().as_secs());
        let total = g
            .as_ref()
            .map(|g| self.playtime(&g.game_id()).0)
            .unwrap_or(0);
        let long = |secs: u64| {
            let (h, m) = (secs / 3600, (secs % 3600) / 60);
            match (h, self.global.language) {
                (0, arkor_core::Language::Tr) => format!("{} dk", m.max(1)),
                (0, arkor_core::Language::En) => format!("{} min", m.max(1)),
                (h, arkor_core::Language::Tr) => format!("{h} sa {m} dk"),
                (h, arkor_core::Language::En) => format!("{h} h {m} min"),
            }
        };
        let mut said = Vec::new();
        if let Some(s) = session {
            said.push(format!(
                "{} {}",
                self.tr("This session", "Bu oturum"),
                long(s)
            ));
        }
        if total > 0 {
            said.push(format!(
                "{} {}",
                self.tr("in all", "toplam"),
                self.played_short(total)
            ));
        }
        let art = self.console_art(
            &Art::Game(id.to_string()),
            &title,
            (88. * u, 88. * u, 20. * u),
            cx,
        );
        let now = div()
            .h(px(120. * u))
            .p(px(16. * u))
            .flex()
            .items_center()
            .gap(px(20. * u))
            .rounded(px(28. * u))
            .bg(cpal::glass())
            .border_1()
            .border_color(cpal::glass_line())
            .child(art)
            .child(
                div()
                    .flex()
                    .flex_col()
                    .min_w_0()
                    .gap(px(4. * u))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8. * u))
                            .child(
                                div()
                                    .size(px(9. * u))
                                    .rounded_full()
                                    .bg(gpui::rgb(0x34d399)),
                            )
                            .child(
                                spaced(self.tr("PLAYING", "OYNANIYOR"), 15. * u, 0.1)
                                    .text_size(px(15. * u))
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(gpui::rgb(0x34d399)),
                            ),
                    )
                    .child(
                        div()
                            .truncate()
                            .text_size(px(28. * u))
                            .font_weight(FontWeight::BOLD)
                            .child(title),
                    )
                    .child(
                        div()
                            .truncate()
                            .text_size(px(17. * u))
                            .text_color(cpal::muted())
                            .child(said.join(" · ")),
                    ),
            );
        // A wide button.
        let wide = |this: &Self, r: usize, c: usize, it: &Item, h: f32, cx: &mut Context<Self>| {
            let focused = is(r, c);
            let icon = match &it.look {
                Look::Pill { icon, .. } | Look::Line { icon, .. } => *icon,
                _ => "circle",
            };
            let red = matches!(it.act, Act::Stop(_));
            // Closing the game is held to be sure: A's sign with its ring.
            let held = this
                .needs_hold(&it.act)
                .then(|| hold_ring(this.console_glyph("A", f), this.hold_progress(&it.act), u));
            let color = if red {
                pal::danger()
            } else if focused {
                cpal::on_focus()
            } else {
                cpal::text()
            };
            let act = it.act.clone();
            div()
                .id(("quick-wide", r * 10 + c))
                .flex_1()
                .h(px(h))
                .flex()
                .items_center()
                .justify_center()
                .gap(px(14. * u))
                .rounded_full()
                .cursor_pointer()
                .text_size(px(if h > 66. * u { 26. } else { 22. } * u))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(color)
                .border_1()
                .map(|d| {
                    if focused {
                        d.bg(cpal::focus()).border_color(gpui::transparent_black())
                    } else {
                        d.bg(cpal::glass_hi()).border_color(cpal::glass_line())
                    }
                })
                .child(match held {
                    Some(ring) => ring.into_any_element(),
                    None => style::icon(icon, if h > 66. * u { 25. } else { 21. } * u, color)
                        .into_any_element(),
                })
                .child(it.label.clone())
                .on_click(cx.listener(move |this, _, w, cx| {
                    this.console_click(false, (r, c), act.clone(), w, cx)
                }))
        };
        let mut col = div().flex().flex_col().gap(px(22. * u)).child(now);
        let mut bars = div().flex().gap(px(16. * u));
        let mut grid = div().flex().flex_col().gap(px(16. * u)).w(px(296. * u));
        for (r, row) in rows.iter().enumerate() {
            match (r, row.kind) {
                (0, _) => {
                    if let Some(it) = row.items.first() {
                        col = col.child(div().flex().child(wide(self, 0, 0, it, 68. * u, cx)));
                    }
                }
                (1, Kind::Pills) => {
                    let mut line = div().flex().gap(px(14. * u));
                    for (c, it) in row.items.iter().enumerate() {
                        line = line.child(wide(self, 1, c, it, 64. * u, cx));
                    }
                    col = col.child(line);
                }
                // The levels: a tall bar filled as far as it is.
                (_, Kind::Line)
                    if row.items.first().is_some_and(|i| {
                        matches!(i.act, Act::Opt(Opt::Volume) | Act::Opt(Opt::FpsLimit))
                    }) =>
                {
                    let it = &row.items[0];
                    let Act::Opt(o) = &it.act else { continue };
                    let value = match &it.look {
                        Look::Line {
                            value: Value::Choice(t) | Value::Text(t),
                            ..
                        } => t.clone(),
                        _ => String::new(),
                    };
                    let share = self
                        .opt_choices(o)
                        .and_then(|c| {
                            let n = c.len().max(2) - 1;
                            c.iter()
                                .position(|(l, _)| *l == value)
                                .map(|p| p as f32 / n as f32)
                        })
                        .unwrap_or(0.5);
                    let icon = match &it.look {
                        Look::Line { icon, .. } => *icon,
                        _ => "circle",
                    };
                    let focused = is(r, 0);
                    let act = it.act.clone();
                    bars = bars.child(
                        div()
                            .id(("quick-bar", r))
                            .relative()
                            .w(px(124. * u))
                            .h(px(420. * u))
                            .rounded(px(34. * u))
                            .overflow_hidden()
                            .cursor_pointer()
                            .bg(cpal::glass_hi())
                            .when(focused, |d| {
                                d.border(px(3. * u)).border_color(cpal::focus())
                            })
                            .child(
                                div()
                                    .absolute()
                                    .left_0()
                                    .right_0()
                                    .bottom_0()
                                    .h(relative(share.clamp(0., 1.)))
                                    .bg(cpal::text().opacity(0.9)),
                            )
                            .child(
                                div()
                                    .absolute()
                                    .top(px(26. * u))
                                    .left_0()
                                    .right_0()
                                    .flex()
                                    .flex_col()
                                    .items_center()
                                    .gap(px(4. * u))
                                    .child(
                                        div()
                                            .text_size(px(22. * u))
                                            .font_weight(FontWeight::BOLD)
                                            .child(value),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(16. * u))
                                            .text_color(cpal::text_soft())
                                            .child(it.label.clone()),
                                    ),
                            )
                            .child(
                                div()
                                    .absolute()
                                    .bottom(px(40. * u))
                                    .left_0()
                                    .right_0()
                                    .flex()
                                    .justify_center()
                                    .child(style::icon(icon, 30. * u, cpal::on_focus())),
                            )
                            .on_click(cx.listener(move |this, _, w, cx| {
                                this.console_click(false, (r, 0), act.clone(), w, cx)
                            })),
                    );
                }
                // The switches: round buttons, lit when on.
                _ => {
                    let mut line = div().flex().gap(px(16. * u));
                    for (c, it) in row.items.iter().enumerate() {
                        let (icon, on, label) = match &it.look {
                            Look::Pill { icon, on, .. } => (*icon, *on, it.label.clone()),
                            Look::Line {
                                icon,
                                value: Value::Choice(t) | Value::Text(t),
                                ..
                            } => (*icon, false, t.clone()),
                            Look::Line { icon, .. } => (*icon, false, it.label.clone()),
                            _ => ("circle", false, it.label.clone()),
                        };
                        let focused = is(r, c);
                        let act = it.act.clone();
                        line = line.child(
                            div()
                                .id(("quick-round", r * 10 + c))
                                .w(px(140. * u))
                                .h(px(124. * u))
                                .flex()
                                .flex_col()
                                .items_center()
                                .justify_center()
                                .gap(px(8. * u))
                                .cursor_pointer()
                                .child(
                                    div()
                                        .size(px(70. * u))
                                        .rounded_full()
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .border_1()
                                        .map(|d| {
                                            if focused {
                                                d.bg(cpal::focus())
                                                    .border_color(gpui::transparent_black())
                                            } else if on {
                                                d.bg(pal::accent())
                                                    .border_color(gpui::transparent_black())
                                            } else {
                                                d.bg(cpal::glass_hi())
                                                    .border_color(cpal::glass_line())
                                            }
                                        })
                                        .child(style::icon(
                                            icon,
                                            26. * u,
                                            if focused {
                                                cpal::on_focus()
                                            } else {
                                                cpal::text()
                                            },
                                        )),
                                )
                                .child(
                                    div()
                                        .max_w(px(140. * u))
                                        .truncate()
                                        .text_size(px(15. * u))
                                        .text_color(cpal::text_soft())
                                        .child(label),
                                )
                                .on_click(cx.listener(move |this, _, w, cx| {
                                    this.console_click(false, (r, c), act.clone(), w, cx)
                                })),
                        );
                    }
                    grid = grid.child(line);
                }
            }
        }
        col = col.child(div().flex().gap(px(16. * u)).child(bars).child(grid));
        // What the buttons do here.
        let choice = matches!(
            item,
            Some(Item {
                look: Look::Line {
                    value: Value::Choice(_),
                    ..
                },
                ..
            })
        );
        let mut hints: Vec<(&'static str, &'static str, Nav)> = vec![(
            if self.console.pad { "A" } else { "↵" },
            self.tr("Choose", "Seç"),
            Nav::Accept,
        )];
        if choice {
            hints.push(("◀ ▶", self.tr("Change", "Değiştir"), Nav::Right));
        }
        hints.push((
            if self.console.pad { "B" } else { "Esc" },
            self.tr("Back to the game", "Oyuna dön"),
            Nav::Back,
        ));
        let mut keys = div().flex().items_center().gap(px(28. * u));
        for (ix, (glyph, text, nav)) in hints.into_iter().enumerate() {
            keys = keys.child(
                div()
                    .id(("quick-hint", ix))
                    .flex()
                    .items_center()
                    .gap(px(10. * u))
                    .cursor_pointer()
                    .child(self.console_glyph(glyph, f))
                    .child(div().text_color(cpal::text_soft()).child(text))
                    .on_click(cx.listener(move |this, _, w, cx| this.nav(nav, w, cx))),
            );
        }
        // On a pad, closing the game is held.
        if self.console.pad {
            keys = keys.child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(10. * u))
                    .child(hold_ring(self.console_glyph("A", f), 0., u))
                    .child(
                        div()
                            .text_color(cpal::text_soft())
                            .child(self.tr("Hold: close", "Basılı tut: kapat")),
                    ),
            );
        }
        div()
            .absolute()
            .inset_0()
            .p(px(32. * u))
            .flex()
            .flex_col()
            .gap(px(22. * u))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(style::logo(40. * u))
                    .child(
                        div()
                            .text_size(px(26. * u))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(clock()),
                    ),
            )
            .child(col)
            .child(div().flex_1())
            .child(
                keys.h(px(56. * u))
                    .text_size(px(20. * u))
                    .font_weight(FontWeight::MEDIUM),
            )
    }
}

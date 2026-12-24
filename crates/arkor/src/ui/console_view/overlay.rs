//! What comes over a screen: menus, questions, the keyboard, a game starting.

use super::*;

impl Library {
    // ---- Over the screen ----

    pub(super) fn console_overlay_view(&mut self, f: Frame, cx: &mut Context<Self>) -> Option<AnyElement> {
        self.keyboard_found_sync();
        let u = f.u;
        let overlay = self.console.overlay.clone()?;
        let rows = self.overlay_rows(&overlay);
        self.console.over_focus.step(&rows, 0, 0);
        let (row, col) = (self.console.over_focus.row, self.console.over_focus.col());
        let back = div()
            .id("console-over")
            .absolute()
            .inset_0()
            .occlude()
            .flex()
            .justify_center();
        if overlay == Overlay::Keyboard {
            return Some(
                back.items_end()
                    .bg(linear_gradient(
                        180.,
                        linear_color_stop(cpal::bg().opacity(0.35), 0.),
                        linear_color_stop(cpal::bg().opacity(0.85), 0.8),
                    ))
                    .child(self.console_keyboard(&rows, (row, col), f, cx))
                    .into_any_element(),
            );
        }
        // The menu and the questions have their own sheets.
        if overlay == Overlay::Menu {
            return Some(self.menu_sheet(back, &rows, (row, col), f, cx));
        }
        if let Overlay::Ask(question, _, yes) = &overlay {
            let (question, yes) = (question.clone(), yes.clone());
            return Some(self.ask_dialog(back, &rows, col, (&question, &yes), f, cx));
        }
        let title = match &overlay {
            Overlay::Menu => self.tr("Menu", "Menü").to_string(),
            Overlay::Ask(text, _, _) | Overlay::Pick(text, _) | Overlay::Read(text, _, _) => {
                text.clone()
            }
            Overlay::Picture(_) => String::new(),
            Overlay::Keyboard => String::new(),
            Overlay::Folder(what, _) => match what {
                crate::ui::console::FolderFor::Prefix => {
                    self.tr("Choose a Wine prefix", "Wine prefix seç")
                }
                crate::ui::console::FolderFor::SteamLibrary => self.tr(
                    "Where Steam puts it (a new library)",
                    "Steam'in kuracağı yer (yeni kütüphane)",
                ),
                _ => self.tr("Choose a folder", "Klasör seç"),
            }
            .to_string(),
            Overlay::Failed(_, name, _) => {
                format!("{name} {}", self.tr("did not start", "açılamadı"))
            }
        };
        let failed = matches!(
            overlay,
            Overlay::Failed(..) | Overlay::Folder(..) | Overlay::Read(..)
        );
        if let Overlay::Picture(path) = &overlay {
            let act = Act::Close;
            return Some(
                back.bg(gpui::black())
                    .on_click(
                        cx.listener(move |this, _, w, cx| this.console_do(act.clone(), w, cx)),
                    )
                    .child(
                        cover_art::backdrop(path.clone(), Size::Wide, 0.)
                            .absolute()
                            .inset_0()
                            .size_full(),
                    )
                    .into_any_element(),
            );
        }
        let line_h = 84. * u;
        let mut body = div().flex().flex_col().gap(px(22. * u));
        if let Overlay::Failed(_, _, tail) = &overlay {
            body = body
                .child(
                    div()
                        .text_size(px(22. * u))
                        .text_color(cpal::text_soft())
                        .child(self.tr(
                            "It ended right after starting. The end of its log:",
                            "Başladıktan hemen sonra kapandı. Günlüğünün sonu:",
                        )),
                )
                .child(
                    div()
                        .p(px(20. * u))
                        .rounded(px(16. * u))
                        .bg(gpui::black().opacity(0.45))
                        .border_1()
                        .border_color(cpal::text().opacity(0.1))
                        .flex()
                        .flex_col()
                        .gap(px(4. * u))
                        .font_family("monospace")
                        .text_size(px(17. * u))
                        .text_color(cpal::text_soft())
                        .children(tail.iter().map(|l| div().truncate().child(l.clone()))),
                );
        }
        if let Overlay::Folder(_, dir) = &overlay {
            // Where it is: each step of the path.
            let mut crumbs = div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap(px(8. * u))
                .text_size(px(20. * u))
                .text_color(cpal::muted())
                .child(style::icon("hard-drive", 20. * u, cpal::muted()));
            let parts: Vec<String> = dir
                .components()
                .filter_map(|c| match c {
                    std::path::Component::Normal(n) => Some(n.to_string_lossy().into_owned()),
                    _ => None,
                })
                .collect();
            let n = parts.len();
            for (i, p) in parts.into_iter().enumerate() {
                crumbs = crumbs
                    .child(style::icon("chevron-right", 16. * u, cpal::muted()))
                    .child(
                        div()
                            .when(i + 1 == n, |d| {
                                d.text_color(cpal::text()).font_weight(FontWeight::SEMIBOLD)
                            })
                            .child(p),
                    );
            }
            let mut pills = div().flex().gap(px(12. * u));
            for (c, item) in rows[0].items.iter().enumerate() {
                let glow = if row == 0 && c == col { 1. } else { 0. };
                pills = pills.child(self.console_pill(item, ("over-pill", 0, c), glow, f, cx));
            }
            // The places: three beside each other, each line with its own focus.
            let head = rows.iter().take_while(|r| r.kind == Kind::Pills).count();
            let mut places = div().flex().flex_col().gap(px(10. * u));
            for (r, places_row) in rows.iter().enumerate().take(head).skip(1) {
                let mut line = div().flex().gap(px(10. * u));
                for c in 0..3 {
                    let cell = div().flex_1().min_w_0().h(px(78. * u));
                    line = line.child(match places_row.items.get(c) {
                        Some(item) => {
                            let glow = if row == r && c == col { 1. } else { 0. };
                            cell.child(self.console_line(
                                item,
                                ("over-place", r + c * LINE_COL),
                                glow,
                                f,
                                cx,
                            ))
                        }
                        None => cell,
                    });
                }
                places = places.child(line);
            }
            let items = &rows[head..];
            let line_h = 76. * u;
            let view = f.vh * (0.46 - 0.08 * (head as f32 - 1.)).max(0.2);
            let total = items.len() as f32 * line_h;
            let focus_row = row.saturating_sub(head) as f32;
            let target =
                (focus_row * line_h + line_h / 2. - view / 2.).clamp(0., (total - view).max(0.));
            let mut at = self.console.over_focus.scroll;
            self.console.unsettled |= ease_to(&mut at, target, f.ease);
            self.console.over_focus.scroll = at;
            let mut list = div().relative().h(px(view)).overflow_hidden();
            if items.is_empty() {
                list = list.child(
                    div()
                        .pt(px(20. * u))
                        .text_color(cpal::muted())
                        .child(self.tr("No folders in here", "Burada klasör yok")),
                );
            }
            for (r, line) in items.iter().enumerate() {
                let y = r as f32 * line_h - at;
                if y > view || y + line_h < 0. {
                    continue;
                }
                let glow = if r + head == row { 1. } else { 0. };
                list = list.child(
                    div()
                        .absolute()
                        .left_0()
                        .right_0()
                        .top(px(y))
                        .h(px(line_h - 8. * u))
                        .child(self.console_line(
                            &line.items[0],
                            ("over-line", r + head),
                            glow,
                            f,
                            cx,
                        )),
                );
            }
            body = body.child(crumbs).child(pills).child(places).child(list);
        } else if let Overlay::Read(_, text, _) = &overlay {
            // Moved by lines; the end is guessed from its length.
            let line = 30. * u;
            let view = f.vh * 0.5;
            let lines: f32 = text
                .split('\n')
                .map(|l| (l.chars().count() as f32 / 92.).ceil().max(1.))
                .sum();
            let most = ((lines * line - view * 0.7) / (line * 6.)).max(0.);
            self.console.read_at = self.console.read_at.min(most);
            let mut at = self.console.over_focus.scroll;
            self.console.unsettled |= ease_to(&mut at, self.console.read_at * line * 6., f.ease);
            self.console.over_focus.scroll = at;
            let mut page = div()
                .absolute()
                .left_0()
                .right_0()
                .top(px(-at))
                .flex()
                .flex_col()
                .text_size(px(20. * u))
                .line_height(px(line))
                .text_color(cpal::text_soft());
            // Only what is near; a licence can be very long.
            let mut y = 0.;
            for part in text.split('\n') {
                let h = (part.chars().count() as f32 / 92.).ceil().max(1.) * line;
                page = if y + h < at - view || y > at + view * 2. {
                    page.child(div().h(px(h)))
                } else {
                    page.child(div().min_h(px(line)).child(part.to_string()))
                };
                y += h;
            }
            body = body.child(div().relative().h(px(view)).overflow_hidden().child(page));
            let mut line = div().flex().justify_end().gap(px(14. * u));
            for (c, item) in rows[0].items.iter().enumerate() {
                let glow = if c == col { 1. } else { 0. };
                line = line.child(self.console_pill(item, ("over-pill", 0, c), glow, f, cx));
            }
            body = body.child(line);
        } else if matches!(overlay, Overlay::Ask(..) | Overlay::Failed(..)) {
            let mut line = div().flex().justify_end().gap(px(14. * u));
            for (c, item) in rows[0].items.iter().enumerate() {
                let glow = if c == col { 1. } else { 0. };
                line = line.child(self.console_pill(item, ("over-pill", 0, c), glow, f, cx));
            }
            body = body.child(line);
        } else {
            // A long list moves with the focus.
            let view = (rows.len() as f32 * line_h).min(f.vh * 0.6);
            let total = rows.len() as f32 * line_h;
            let target =
                (row as f32 * line_h + line_h / 2. - view / 2.).clamp(0., (total - view).max(0.));
            let mut at = self.console.over_focus.scroll;
            self.console.unsettled |= ease_to(&mut at, target, f.ease);
            self.console.over_focus.scroll = at;
            let mut list = div().relative().h(px(view)).overflow_hidden();
            for (r, line) in rows.iter().enumerate() {
                let y = r as f32 * line_h - at;
                if y > view || y + line_h < 0. {
                    continue;
                }
                let glow = if r == row { 1. } else { 0. };
                // A row of buttons (the menu's power) among the lines.
                let content = if line.kind == Kind::Pills {
                    let mut pills = div().flex().items_center().gap(px(12. * u));
                    for (c, item) in line.items.iter().enumerate() {
                        let glow = if r == row && c == col { 1. } else { 0. };
                        pills =
                            pills.child(self.console_pill(item, ("over-pill", r, c), glow, f, cx));
                    }
                    pills.into_any_element()
                } else {
                    self.console_line(&line.items[0], ("over-line", r), glow, f, cx)
                };
                list = list.child(
                    div()
                        .absolute()
                        .left_0()
                        .right_0()
                        .top(px(y))
                        .h(px(line_h - 10. * u))
                        .child(content),
                );
            }
            body = body.child(list);
        }
        Some(
            back.items_center()
                .bg(cpal::bg().opacity(0.62))
                .on_mouse_down(
                    gpui::MouseButton::Left,
                    cx.listener(|this, _, _, cx| {
                        this.console.overlay = None;
                        cx.notify();
                    }),
                )
                .child(
                    div()
                        .w(px(((if failed { 1180. } else { 720. }) * u).min(f.vw * 0.9)))
                        .p(px(36. * u))
                        .flex()
                        .flex_col()
                        .gap(px(26. * u))
                        .rounded(px(40. * u))
                        .bg(cpal::glass_dark())
                        .border_1()
                        .border_color(cpal::glass_line())
                        .shadow(vec![BoxShadow {
                            color: gpui::black().opacity(0.5),
                            offset: point(px(0.), px(30. * u)),
                            blur_radius: px(80. * u),
                            spread_radius: px(0.),
                            inset: false,
                        }])
                        .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(16. * u))
                                .when(matches!(overlay, Overlay::Failed(..)), |d| {
                                    d.child(
                                        div()
                                            .size(px(52. * u))
                                            .rounded_full()
                                            .bg(pal::danger().opacity(0.16))
                                            .flex()
                                            .items_center()
                                            .justify_center()
                                            .child(style::icon(
                                                "triangle-alert",
                                                28. * u,
                                                pal::danger(),
                                            )),
                                    )
                                })
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .text_size(px(34. * u))
                                        .font_weight(FontWeight::BOLD)
                                        .text_color(cpal::text())
                                        .child(title),
                                ),
                        )
                        .child(body),
                )
                .into_any_element(),
        )
    }

    pub(super) fn console_keyboard(
        &mut self,
        rows: &[Row],
        (row, col): (usize, usize),
        f: Frame,
        cx: &mut Context<Self>,
    ) -> Div {
        let u = f.u;
        let mut keys = div().flex().flex_col().gap(px(10. * u));
        // The games that match, as cards over the keys: chosen like keys.
        let mut results = div().flex().gap(px(12. * u));
        let mut any_found = false;
        for (r, line) in rows.iter().enumerate() {
            if line.kind != Kind::Keys {
                for (c, item) in line.items.iter().enumerate() {
                    any_found = true;
                    let focused = (r, c) == (row, col);
                    let art = match &item.look {
                        Look::Line { art: Some(a), .. } => {
                            Some(self.console_art(a, "", (32. * u, 48. * u, 6. * u), cx))
                        }
                        _ => None,
                    };
                    let act = item.act.clone();
                    results = results.child(
                        div()
                            .id(("console-found", c))
                            .h(px(64. * u))
                            .pl(px(10. * u))
                            .pr(px(18. * u))
                            .flex()
                            .items_center()
                            .gap(px(12. * u))
                            .rounded(px(18. * u))
                            .cursor_pointer()
                            .map(|d| {
                                if focused {
                                    d.bg(cpal::focus()).text_color(cpal::on_focus())
                                } else {
                                    d.bg(cpal::glass()).hover(|h| h.bg(cpal::glass_hi()))
                                }
                            })
                            .children(art)
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .max_w(px(260. * u))
                                    .child(
                                        div()
                                            .truncate()
                                            .text_size(px(18. * u))
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .child(item.label.clone()),
                                    )
                                    .child(
                                        div()
                                            .truncate()
                                            .text_size(px(14. * u))
                                            .text_color(if focused {
                                                cpal::on_focus().opacity(0.6)
                                            } else {
                                                cpal::muted()
                                            })
                                            .child(item.sub.clone()),
                                    ),
                            )
                            .on_click(cx.listener(move |this, _, w, cx| {
                                this.console_click(true, (r, c), act.clone(), w, cx)
                            })),
                    );
                }
                continue;
            }
            let mut out = div().flex().justify_center().gap(px(10. * u));
            for (c, item) in line.items.iter().enumerate() {
                let wide = match item.look {
                    Look::Key(w) => w,
                    _ => 1.,
                };
                let focused = (r, c) == (row, col);
                let done = matches!(item.act, Act::Done);
                let act = item.act.clone();
                out = out.child(
                    div()
                        .id(("console-key", r * 100 + c))
                        .w(px((66. * wide + 10. * (wide - 1.)) * u))
                        .h(px(62. * u))
                        .rounded(px(16. * u))
                        .flex()
                        .items_center()
                        .justify_center()
                        .text_size(px(24. * u))
                        .font_weight(FontWeight::MEDIUM)
                        .cursor_pointer()
                        .map(|d| {
                            if focused {
                                d.bg(cpal::focus())
                                    .text_color(cpal::on_focus())
                                    .shadow(vec![BoxShadow {
                                        color: cpal::focus().opacity(0.25),
                                        offset: point(px(0.), px(0.)),
                                        blur_radius: px(24. * u),
                                        spread_radius: px(0.),
                                        inset: false,
                                    }])
                            } else if done {
                                // "Done" in the accent colour: where typing ends.
                                d.bg(pal::accent()).text_color(gpui::white())
                            } else {
                                d.bg(cpal::glass())
                                    .text_color(cpal::text())
                                    .hover(|h| h.bg(cpal::glass_hi()))
                            }
                        })
                        .child(item.label.clone())
                        .on_click(cx.listener(move |this, _, w, cx| {
                            this.console_click(true, (r, c), act.clone(), w, cx)
                        })),
                );
            }
            keys = keys.child(out);
        }
        let typed = self
            .console
            .edit
            .clone()
            .map(|(_, t)| t)
            .unwrap_or_else(|| self.console.query.clone());
        // A password shows as dots.
        let secret = self.console.secret.is_some();
        let wifi = matches!(
            &self.console.secret,
            Some((crate::ui::console_tools::NeedsPassword::Wifi(_), _))
        );
        let typed = match &self.console.secret {
            Some((_, pw)) => "•".repeat(pw.chars().count()),
            None => typed,
        };
        let empty = typed.is_empty();
        // Searching the library: how many games match, as it is typed.
        let found = (!secret && !empty && self.console.screen() == Screen::Library)
            .then(|| self.keyboard_found().len());

        div()
            .mb(px(110. * u))
            .w(px((960. * u).min(f.vw * 0.96)))
            .p(px(28. * u))
            .flex()
            .flex_col()
            .gap(px(20. * u))
            .rounded(px(36. * u))
            .bg(cpal::glass_dark())
            .border_1()
            .border_color(cpal::glass_line())
            .child(
                div()
                    .h(px(64. * u))
                    .px(px(22. * u))
                    .flex()
                    .items_center()
                    .gap(px(14. * u))
                    .rounded(px(20. * u))
                    .bg(cpal::glass())
                    .text_size(px(27. * u))
                    .child(style::icon(
                        if secret { "lock" } else { "search" },
                        26. * u,
                        cpal::muted(),
                    ))
                    .child(if empty {
                        div().text_color(cpal::muted()).child(if wifi {
                            self.tr("The network's password", "Ağın şifresi")
                        } else if secret {
                            self.tr("Administrator password", "Yönetici şifresi")
                        } else {
                            self.tr("Search", "Ara")
                        })
                    } else {
                        div().child(typed)
                    })
                    .child(div().w(px(3. * u)).h(px(30. * u)).bg(pal::accent_light()))
                    .children(found.map(|n| {
                        div()
                            .ml_auto()
                            .text_size(px(18. * u))
                            .text_color(cpal::muted())
                            .child(format!("{n} {}", self.tr("found", "sonuç")))
                    })),
            )
            .when(any_found, |d| d.child(results))
            .child(keys)
    }

    /// A game is starting: black, as the game's own screen will be, with its cover and the
    /// loading light, until its window covers it. Back in Arkor while it runs: what is
    /// playing, and the way to stop it.
    pub(super) fn console_launching(
        &mut self,
        f: Frame,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<Div> {
        let l = self.console.launching.clone()?;
        if l.dismissed {
            return None;
        }
        let u = f.u;
        // Arkor was left: the game's window came.
        if !l.playing
            && !window.is_window_active()
                        && l.at.elapsed() > Duration::from_millis(600)
            // Steam's own windows are not the game.
            && !l.waits_for_steam()
            && let Some(l) = self.console.launching.as_mut()
        {
            l.playing = true;
        }
        let saves = self.saves.starting(&l.id);
        let g = self.library.get(&l.id)?.clone();
        let cover: Option<PathBuf> = self.covers.get(&l.id).cloned().flatten();
        let t = if f.still {
            1.
        } else {
            ease_out((l.at.elapsed().as_secs_f32() / 0.3).min(1.))
        };
        if t < 1. {
            self.console.unsettled = true;
        }
        let (w, h) = (260. * u, 390. * u);
        // The game's colours under a dark veil, its cover in the middle.
        let mut screen = div()
            .absolute()
            .inset_0()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(px(28. * u))
            .children(cover.map(|c| {
                div()
                    .opacity(t.max(0.02))
                    .rounded(px(24. * u))
                    .shadow(vec![BoxShadow {
                        color: pal::accent().opacity(0.35),
                        offset: point(px(0.), px(0.)),
                        blur_radius: px(80. * u),
                        spread_radius: px(0.),
                        inset: false,
                    }])
                    .child(cover_art::cover(c, 24. * u, l.playing).w(px(w)).h(px(h)))
            }))
            .child(
                div()
                    .text_size(px(44. * u))
                    .font_weight(FontWeight::BOLD)
                    .text_color(gpui::white())
                    .child(g.name.clone()),
            );
        let room = |screen: Div| {
            div()
                .absolute()
                .inset_0()
                .occlude()
                .opacity(t.max(0.02))
                .child(self.render_behind(f, true))
                .child(div().absolute().inset_0().bg(gpui::black().opacity(0.6)))
                .child(screen)
        };
        if !l.playing {
            screen = screen.child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(14. * u))
                    .text_size(px(24. * u))
                    .text_color(cpal::text_soft())
                    .child(crate::ui::loader::spinner(34. * u, f.still))
                    .child(match &l.steam {
                        _ if saves => self.saves_looking().to_string(),
                        Some(app) => self.steam_launch_task(app).unwrap_or_else(|| {
                            self.tr("Steam starts the game…", "Steam oyunu başlatıyor…")
                                .to_string()
                        }),
                        None => self.t().launching.to_string(),
                    }),
            );
            if saves {
                screen = screen.child(
                    div()
                        .id("skip-saves")
                        .h(px(54. * u))
                        .pl(px(16. * u))
                        .pr(px(20. * u))
                        .flex()
                        .items_center()
                        .gap(px(10. * u))
                        .rounded(px(24. * u))
                        .bg(cpal::glass())
                        .border_1()
                        .border_color(cpal::glass_line())
                        .cursor_pointer()
                        .text_size(px(19. * u))
                        .text_color(cpal::text_soft())
                        .child(self.console_glyph(if self.console.pad { "B" } else { "Esc" }, f))
                        .child(self.tr("Start without it", "Eşitlemeden başlat"))
                        .on_click(cx.listener(|this, _, _, _| this.saves_skip())),
                );
            }
            // Nothing for a while: Steam may want an answer (a licence, a sync conflict).
            if l.steam_may_ask() {
                let pad = self.console.pad;
                screen = screen.child(
                    div()
                        .flex()
                        .flex_col()
                        .items_center()
                        .gap(px(16. * u))
                        .text_size(px(21. * u))
                        .text_color(gpui::white().opacity(0.6))
                        .child(self.tr(
                            "This takes long. Steam may be asking something.",
                            "Uzun sürdü. Steam bir şey soruyor olabilir.",
                        ))
                        .child(
                            div()
                                .id("show-steam")
                                .flex()
                                .items_center()
                                .gap(px(10. * u))
                                .cursor_pointer()
                                .text_color(gpui::white().opacity(0.85))
                                .child(self.console_glyph(if pad { "Y" } else { "Ctrl F" }, f))
                                .child(self.tr("Show Steam's window", "Steam penceresini göster"))
                                .on_click(
                                    cx.listener(|this, _, _, cx| this.console_show_steam(None, cx)),
                                ),
                        ),
                );
            }
            return Some(room(screen));
        }
        let mins = l.at.elapsed().as_secs() / 60;
        let hint = |glyph: &'static str, text: &'static str, nav: Nav| (glyph, text, nav);
        let pad = self.console.pad;
        let hints = [
            hint(
                if pad { "B" } else { "Esc" },
                self.tr("Back to Arkor", "Arkor'a dön"),
                Nav::Back,
            ),
            hint(
                if pad { "X" } else { "Del" },
                self.tr("Stop the game", "Oyunu durdur"),
                Nav::Extra,
            ),
        ];
        let mut row = div().flex().items_center().gap(px(34. * u));
        for (ix, (glyph, text, nav)) in hints.into_iter().enumerate() {
            row = row.child(
                div()
                    .id(("playing-hint", ix))
                    .flex()
                    .items_center()
                    .gap(px(10. * u))
                    .cursor_pointer()
                    .text_size(px(22. * u))
                    .text_color(gpui::white().opacity(0.8))
                    .child(self.console_glyph(glyph, f))
                    .child(text)
                    .on_click(cx.listener(move |this, _, w, cx| this.nav(nav, w, cx))),
            );
        }
        Some(room(
            screen
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(10. * u))
                        .text_size(px(24. * u))
                        .text_color(pal::success())
                        .child(div().size(px(12. * u)).rounded_full().bg(pal::success()))
                        .child(format!(
                            "{} · {}",
                            self.tr("Playing", "Oynanıyor"),
                            self.duration(mins * 60)
                        )),
                )
                .child(row.mt(px(30. * u))),
        ))
    }

    /// How far A is held for `act` (0 when it is not).
    pub(super) fn hold_progress(&self, act: &Act) -> f32 {
        match &self.console.hold {
            Some((a, at)) if a == act => at.elapsed().as_secs_f32() / Library::HOLD.as_secs_f32(),
            _ => 0.,
        }
    }

    /// The menu: the time, the computer's power as three large buttons, then its lines.
    pub(super) fn menu_sheet(
        &mut self,
        back: gpui::Stateful<Div>,
        rows: &[Row],
        (row, col): (usize, usize),
        f: Frame,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let u = f.u;
        let tr = self.global.language == arkor_core::Language::Tr;
        let mut power = div().flex().gap(px(16. * u));
        let mut lines = div().flex().flex_col().gap(px(8. * u));
        for (r, line) in rows.iter().enumerate() {
            if line.kind == Kind::Pills {
                for (c, item) in line.items.iter().enumerate() {
                    let focused = (r, c) == (row, col);
                    let icon = match &item.look {
                        Look::Pill { icon, .. } => *icon,
                        _ => "circle",
                    };
                    let off = matches!(item.act, Act::AskPower(crate::ui::console::Power::Off));
                    let act = item.act.clone();
                    power = power.child(
                        div()
                            .id(("console-power", c))
                            .flex_1()
                            .h(px(150. * u))
                            .flex()
                            .flex_col()
                            .items_center()
                            .justify_center()
                            .gap(px(14. * u))
                            .rounded(px(28. * u))
                            .cursor_pointer()
                            .border_1()
                            .map(|d| {
                                if focused {
                                    d.bg(cpal::focus()).border_color(gpui::transparent_black())
                                } else {
                                    d.bg(cpal::glass())
                                        .border_color(cpal::glass_line())
                                        .hover(|h| h.bg(cpal::glass_hi()))
                                }
                            })
                            .child(
                                div()
                                    .size(px(64. * u))
                                    .rounded_full()
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .bg(if focused {
                                        cpal::on_focus().opacity(0.08)
                                    } else {
                                        cpal::glass_hi()
                                    })
                                    .child(style::icon(
                                        icon,
                                        28. * u,
                                        if off {
                                            pal::danger()
                                        } else if focused {
                                            cpal::on_focus()
                                        } else {
                                            cpal::text()
                                        },
                                    )),
                            )
                            .child(
                                div()
                                    .text_size(px(19. * u))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(if focused {
                                        cpal::on_focus()
                                    } else {
                                        cpal::text()
                                    })
                                    .child(item.label.clone()),
                            )
                            .on_click(cx.listener(move |this, _, w, cx| {
                                this.console_click(true, (r, c), act.clone(), w, cx)
                            })),
                    );
                }
                continue;
            }
            let Some(item) = line.items.first() else {
                continue;
            };
            let focused = r == row;
            let icon = match &item.look {
                Look::Line { icon, .. } => *icon,
                _ => "circle",
            };
            let color = if focused {
                cpal::on_focus()
            } else {
                cpal::text()
            };
            let act = item.act.clone();
            lines = lines.child(
                div()
                    .id(("console-menu-line", r))
                    .h(px(68. * u))
                    .pl(px(24. * u))
                    .flex()
                    .items_center()
                    .gap(px(18. * u))
                    .rounded(px(22. * u))
                    .cursor_pointer()
                    .map(|d| {
                        if focused {
                            d.bg(cpal::focus())
                        } else {
                            d.bg(cpal::glass()).hover(|h| h.bg(cpal::glass_hi()))
                        }
                    })
                    .child(style::icon(icon, 24. * u, color))
                    .child(
                        div()
                            .text_size(px(23. * u))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(color)
                            .child(item.label.clone()),
                    )
                    .on_click(cx.listener(move |this, _, w, cx| {
                        this.console_click(true, (r, 0), act.clone(), w, cx)
                    })),
            );
        }
        back.items_center()
            .bg(cpal::bg().opacity(0.6))
            .on_mouse_down(
                gpui::MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    this.console.overlay = None;
                    cx.notify();
                }),
            )
            .child(
                div()
                    .w(px((680. * u).min(f.vw * 0.9)))
                    .p(px(36. * u))
                    .flex()
                    .flex_col()
                    .gap(px(28. * u))
                    .rounded(px(40. * u))
                    .bg(cpal::glass_dark())
                    .border_1()
                    .border_color(cpal::glass_line())
                    .shadow(vec![BoxShadow {
                        color: gpui::black().opacity(0.5),
                        offset: point(px(0.), px(30. * u)),
                        blur_radius: px(80. * u),
                        spread_radius: px(0.),
                        inset: false,
                    }])
                    .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .text_size(px(36. * u))
                                    .font_weight(FontWeight::BOLD)
                                    .child(self.tr("Menu", "Menü")),
                            )
                            .child(
                                div()
                                    .text_size(px(20. * u))
                                    .text_color(cpal::muted())
                                    .child(format!("{} · {}", clock(), weekday(tr))),
                            ),
                    )
                    .child(power)
                    .child(lines),
            )
            .into_any_element()
    }

    /// A question: its sign, the question, what it means, and the two answers side by side.
    pub(super) fn ask_dialog(
        &mut self,
        back: gpui::Stateful<Div>,
        rows: &[Row],
        col: usize,
        (question, yes): (&str, &Act),
        f: Frame,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        use crate::ui::console::Power;
        let u = f.u;
        // What cannot be taken back is said in red.
        let danger = matches!(
            yes,
            Act::Power(_)
                | Act::Quit
                | Act::Uninstall(..)
                | Act::RemoveGame(_)
                | Act::RemoveTool(_)
                | Act::ModsRemove(_)
                | Act::ShotDelete(_)
                | Act::Unsubscribe(..)
        );
        let icon = match yes {
            Act::Power(Power::Suspend) => "moon",
            Act::Power(Power::Restart) => "rotate-cw",
            Act::Power(Power::Off) => "power",
            Act::Quit => "log-out",
            _ if danger => "trash",
            _ => "circle-question-mark",
        };
        let note = match yes {
            Act::Power(Power::Off | Power::Restart) => Some(self.tr(
                "Open games close. Progress that is not saved may be lost.",
                "Açık oyunlar kapanır. Kaydedilmemiş ilerleme kaybolabilir.",
            )),
            _ => None,
        };
        let held = self.needs_hold(yes);
        let how = held.then(|| match yes {
            Act::Power(Power::Restart) => self.tr(
                "Hold A to restart",
                "Yeniden başlatmak için A tuşunu basılı tut",
            ),
            _ => self.tr("Hold A to shut down", "Kapatmak için A tuşunu basılı tut"),
        });
        let mut ring =
            held.then(|| hold_ring(self.console_glyph("A", f), self.hold_progress(yes), u));
        let sign = if danger {
            pal::danger()
        } else {
            pal::accent_light()
        };
        let mut buttons = div().w_full().flex().gap(px(12. * u));
        for (c, item) in rows
            .first()
            .map(|r| r.items.as_slice())
            .unwrap_or(&[])
            .iter()
            .enumerate()
        {
            let focused = c == col;
            let is_yes = &item.act == yes;
            let act = item.act.clone();
            buttons = buttons.child(
                div()
                    .id(("console-answer", c))
                    .flex_1()
                    .h(px(64. * u))
                    .px(px(28. * u))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded_full()
                    .cursor_pointer()
                    .text_size(px(22. * u))
                    .font_weight(FontWeight::SEMIBOLD)
                    .border_1()
                    .map(|d| {
                        if focused {
                            d.bg(cpal::focus()).border_color(gpui::transparent_black())
                        } else {
                            d.bg(cpal::glass_hi())
                                .border_color(cpal::glass_line())
                                .hover(|h| h.bg(cpal::text().opacity(0.22)))
                        }
                    })
                    .text_color(match (focused, is_yes && danger) {
                        (_, true) => pal::danger(),
                        (true, false) => cpal::on_focus(),
                        (false, false) => cpal::text(),
                    })
                    .gap(px(12. * u))
                    .children(if is_yes { ring.take() } else { None })
                    .child(item.label.clone())
                    .on_click(cx.listener(move |this, _, w, cx| {
                        this.console_click(true, (0, c), act.clone(), w, cx)
                    })),
            );
        }
        back.items_center()
            .bg(cpal::bg().opacity(0.6))
            .on_mouse_down(
                gpui::MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    this.console.overlay = None;
                    cx.notify();
                }),
            )
            .child(
                div()
                    .w(px((640. * u).min(f.vw * 0.9)))
                    .pt(px(40. * u))
                    .px(px(40. * u))
                    .pb(px(36. * u))
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(22. * u))
                    .rounded(px(40. * u))
                    .bg(cpal::glass_dark())
                    .border_1()
                    .border_color(cpal::glass_line())
                    .shadow(vec![BoxShadow {
                        color: gpui::black().opacity(0.5),
                        offset: point(px(0.), px(30. * u)),
                        blur_radius: px(80. * u),
                        spread_radius: px(0.),
                        inset: false,
                    }])
                    .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .child(
                        div()
                            .size(px(72. * u))
                            .rounded_full()
                            .flex()
                            .items_center()
                            .justify_center()
                            .bg(sign.opacity(0.2))
                            .child(style::icon(icon, 32. * u, sign)),
                    )
                    .child(
                        div()
                            .text_size(px(32. * u))
                            .font_weight(FontWeight::BOLD)
                            .text_center()
                            .child(question.to_string()),
                    )
                    .children(note.map(|n| {
                        div()
                            .text_size(px(20. * u))
                            .text_color(cpal::muted())
                            .text_center()
                            .child(n)
                    }))
                    .child(buttons)
                    .children(how.map(|h| {
                        div()
                            .text_size(px(16. * u))
                            .text_color(cpal::text().opacity(0.4))
                            .child(h)
                    })),
            )
            .into_any_element()
    }
}

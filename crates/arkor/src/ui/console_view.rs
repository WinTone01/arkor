//! How console mode looks. Sizes are in units of a 1080-line screen (`u`), so it fills a
//! television and a small window alike.

use std::path::PathBuf;
use std::time::{Duration, Instant};

use gpui::prelude::FluentBuilder;
use gpui::{
    AnyElement, BoxShadow, Context, Div, FontWeight, Window, div, linear_color_stop,
    linear_gradient, point, prelude::*, px, relative, svg,
};

use super::console::{
    Act, Art, HomeStyle, Item, Kind, Look, Nav, Opt, Overlay, Row, Screen, Value,
};
use super::cover_art::{self, Size};
use super::style::{self, cpal, pal};
use super::{Library, downloads_page, gamepad};
use arkor_launch::shops::Shop;

/// The sidebar's width and its inner margin, in points at 1080p.
const SIDE_W: f32 = 330.;
const SIDE_PAD: f32 = 22.;

/// The spotlight home's card: most of the room beside the sidebar, its grid in the rest.
fn spot_card_w(vw: f32, u: f32) -> f32 {
    ((vw - (SIDE_W + 64. + 80. + 40.) * u) * 0.66).min(1130. * u)
}

/// How much bigger the focused item is.
const GROW: f32 = 0.07;
const FOCUS_TIME: f32 = 0.15;
const ENTER_TIME: f32 = 0.24;
const FADE_TIME: f32 = 0.5;
/// The focus has to rest this long before the picture behind changes.
const REST: Duration = Duration::from_millis(70);

/// Where things are on this window.
#[derive(Clone, Copy)]
struct Frame {
    vw: f32,
    vh: f32,
    u: f32,
    margin: f32,
    width: f32,
    /// Share of the way eased positions move in this frame.
    ease: f32,
    still: bool,
    /// The theme's cover size (1 = the usual).
    scale: f32,
    /// The theme's corner radius, in points at 1080p.
    corners: f32,
    /// The glass home: its rail has smaller covers that grow more when focused.
    rail: bool,
    /// The compact home: shelves of small covers.
    small: bool,
    /// The spotlight's grid: closer covers without their names under them.
    tight: bool,
}

/// Several lines beside each other: the column in a line's id.
const LINE_COL: usize = 1_000_000;

impl Frame {
    /// The room right of the content.
    fn right(&self) -> f32 {
        self.vw - self.margin - self.width
    }

    /// One tile of a grid, and the gap between two.
    fn tile(&self, cols: usize) -> (f32, f32) {
        let gap = if self.tight { 14. } else { 26. } * self.u;
        let w = (self.width - gap * (cols.max(1) - 1) as f32) / cols.max(1) as f32;
        (w.floor(), gap)
    }

    fn cols(&self) -> usize {
        let gap = 26. * self.u;
        (((self.width + gap) / (206. * self.u * self.scale + gap)).floor() as usize).max(3)
    }

    fn shelf_tile(&self) -> (f32, f32) {
        if self.rail || self.small {
            return (128. * self.u * self.scale, 192. * self.u * self.scale);
        }
        (214. * self.u * self.scale, 321. * self.u * self.scale)
    }

    /// How much bigger a focused cover is.
    fn grow(&self) -> f32 {
        if self.rail { 0.25 } else { GROW }
    }

    fn row_height(&self, row: &Row, cols: usize) -> f32 {
        let u = self.u;
        let body = match row.kind {
            Kind::Shelf => self.shelf_tile().1 + 92. * u,
            Kind::Grid if self.tight => self.tile(cols).0 * 1.5 + 14. * u,
            Kind::Grid => self.tile(cols).0 * 1.5 + 96. * u,
            Kind::Pills => 88. * u,
            Kind::Keys => 78. * u,
            Kind::Line => {
                // Something downloading is a card: a larger cover and a thicker bar.
                let card = row.items.iter().any(|i| {
                    i.progress.is_some() && matches!(i.look, Look::Line { art: Some(_), .. })
                });
                let tall = row.items.iter().any(|i| {
                    !i.sub.is_empty() || matches!(i.look, Look::Line { art: Some(_), .. })
                });
                if card {
                    148. * u
                } else if tall {
                    108. * u
                } else {
                    84. * u
                }
            }
        };
        body + if row.title.is_some() { 56. * u } else { 0. }
    }
}

fn ease_out(t: f32) -> f32 {
    1. - (1. - t.clamp(0., 1.)).powi(3)
}

/// The share of `secs` that went by since `at` (1 when it never began).
fn since(at: Option<Instant>, secs: f32) -> f32 {
    at.map_or(1., |t| (t.elapsed().as_secs_f32() / secs).min(1.))
}

impl Library {
    pub(super) fn render_console(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let size = window.viewport_size();
        let (vw, vh) = (f32::from(size.width), f32::from(size.height));
        let u = (vh / 1080.).min(vw / 1720.).max(0.42);
        let scale = window.scale_factor();
        self.console.screen_px = ((vw * scale).round() as u32, (vh * scale).round() as u32);
        if std::mem::take(&mut self.console.come_back) && !window.is_window_active() {
            window.activate_window();
            // Over a game the desktop may not let Arkor ask for itself.
            if !self.running.is_empty() && !cfg!(test) {
                cx.background_executor()
                    .spawn(async { super::desk::show_arkor() })
                    .detach();
            }
        }
        self.watch_pointer(window, cx);
        self.pad_watch();
        self.hold_step(window, cx);
        self.quick_awake_check();
        if self.rest_moving() {
            self.console.unsettled = true;
        }

        self.sys_flush(cx);
        let still = self.global.appearance.reduce_motion;
        let now = Instant::now();
        // After a rest the time since the last frame says nothing: a move begins with one
        // frame's step instead of jumping half the way.
        let dt = match self.console.drawn {
            None => 1.,
            Some(_) if !self.console.unsettled => 0.008,
            Some(t) => (now - t).as_secs_f32().min(0.05),
        };
        self.console.drawn = Some(now);
        let f = Frame {
            vw,
            vh,
            u,
            // Beside the sidebar.
            margin: (SIDE_W + 64.) * u,
            width: vw - (SIDE_W + 64. + 80.) * u,
            ease: if still { 1. } else { 1. - (-dt * 13.).exp() },
            still,
            scale: self.console_theme().cover_scale as f32 / 100.,
            corners: self.console_theme().corners as f32,
            rail: self.home_glass(),
            small: false,
            tight: false,
        };
        let home = self.console.screen() == Screen::Home && self.home_pick().is_some();
        let style = self.home_style();
        // The spotlight's grid of four at the right of its card.
        let spot_grid = home && style == HomeStyle::Spotlight;
        let bf = if spot_grid {
            let left = (SIDE_W + 64. + 40.) * u + spot_card_w(vw, u);
            Frame {
                margin: left,
                width: (vw - left - 80. * u).max(200. * u),
                tight: true,
                ..f
            }
        } else {
            Frame {
                small: home && style == HomeStyle::Compact,
                ..f
            }
        };
        self.console.cols = if spot_grid { 4 } else { f.cols() };
        self.console.unsettled = false;
        if self
            .console
            .trimmed
            .is_none_or(|t| t.elapsed() > Duration::from_secs(3))
        {
            self.console.trimmed = Some(now);
            cover_art::trim_wide(window);
            cover_art::trim("arkor/stores", 140, window);
        }
        if self.console_shows_disks() {
            self.console_look_drives(cx);
        }
        self.console_note(cx);
        self.console_want_size(cx);
        let rows = self.console_rows();
        // Never lost: what had the focus may be gone.
        self.console_focus(&rows).step(&rows, 0, 0);
        let item = self.focused_item(&rows);
        // The homes without a rail are about the cover the focus was on last.
        if self.console.screen() == Screen::Home
            && !self.home_glass()
            && let Some(Item {
                act: Act::Screen(Screen::Game(id)),
                ..
            }) = &item
            && self.console.home_game.as_ref() != Some(id)
        {
            self.console.home_game = Some(id.clone());
            self.console.unsettled = true;
        }
        // The spotlight's card shows its game's own picture.
        self.console.card = match (spot_grid, self.home_pick().map(|g| g.id.clone())) {
            (true, Some(id)) => self.console_behind(&Art::Game(id), cx),
            _ => None,
        };
        self.step_behind(&item, f, cx);
        self.warm_behind(&rows);
        for (at, secs) in [
            (self.console.moved, FOCUS_TIME),
            (self.console.entered, ENTER_TIME),
            (self.console.behind_at, FADE_TIME),
        ] {
            if !still && since(at, secs) < 1. {
                self.console.unsettled = true;
            }
        }
        let entered = if still {
            1.
        } else {
            ease_out(since(self.console.entered, ENTER_TIME))
        };
        if let Screen::Quick(id) = self.console.screen() {
            let panel = self.quick_panel(&id, &rows, &item, f, entered, cx);
            let over = self.console_overlay_view(f, cx);
            if self.console.unsettled {
                if still {
                    window.request_animation_frame();
                } else {
                    self.keep_moving(window, cx);
                }
            }
            return div().absolute().inset_0().child(panel).children(over);
        }
        let spot = self.spotlight(&item, f);
        // The glass home's rail sits right under the top bar; its buttons come under the
        // large title (see `console_body`).
        let small_home = home
            && matches!(
                style,
                HomeStyle::Compact | HomeStyle::Grid | HomeStyle::Minimal
            );
        let top = if f.rail || self.game_glass() || spot_grid {
            96. * u
        } else if small_home {
            // Under the home's small header.
            292. * u
        } else if self.toolbar_screen() {
            108. * u
        } else if self.console.screen() == Screen::Downloads {
            116. * u
        } else if let Some(t) = self.side_top() {
            t * u
        } else if spot.is_some() {
            470. * u
        } else {
            150. * u
        };
        let side = self.console_side(&item, f, cx);
        let heading = self.console_heading(&rows, f);
        let body = match (self.console.screen(), self.shops_preparing()) {
            (Screen::Stores, Some((done, total))) => div()
                .absolute()
                .left_0()
                .right_0()
                .top(px(top))
                .bottom(px(78. * u))
                .flex()
                .items_center()
                .justify_center()
                .child(super::loader::block(
                    self.tr("Getting your games ready", "Oyunların hazırlanıyor"),
                    Some(format!("{done} / {total}")),
                    still,
                ))
                .into_any_element(),
            _ => self.console_body(&rows, top, bf, cx),
        };
        // The start-up animation: the console comes in when it opens.
        if self.step_console_intro(window) {
            self.console.unsettled = true;
        }
        match self.console_intro_opens() {
            Some(true) if std::mem::take(&mut self.console.intro_covers) => {
                self.console.entered = Some(now);
            }
            Some(false) => self.console.intro_covers = true,
            _ => {}
        }
        let logo = 52. * u;
        let intro =
            self.render_console_intro((vw, vh), (self.logo_x(u), self.logo_y(u), logo), cx);
        let over = self.console_overlay_view(f, cx);
        // A sheet over the screen: what is under it steps far back.
        let veiled = over.is_some() && !matches!(self.console.overlay, Some(Overlay::Picture(_)));
        let launching = self.console_launching(f, window, cx);
        if self.console.unsettled {
            if still {
                window.request_animation_frame();
            } else {
                self.keep_moving(window, cx);
            }
        }
        div()
            .absolute()
            .inset_0()
            .overflow_hidden()
            .text_size(px(22. * u))
            .text_color(cpal::text())
            .on_scroll(cx.listener(|this, e: &gpui::ScrollEvent, w, cx| {
                let dy = f32::from(e.delta.pixel_delta(px(40.)).y);
                // Touchpads send many small steps.
                let due = this
                    .console
                    .moved
                    .is_none_or(|t| t.elapsed() > Duration::from_millis(110));
                if dy.abs() > 1. && due {
                    this.console.pad = false;
                    this.nav(if dy > 0. { Nav::Up } else { Nav::Down }, w, cx);
                }
            }))
            .child(self.render_behind(f, spot.is_some()))
            .child(
                div()
                    .absolute()
                    .inset_0()
                    .opacity(entered.max(0.02) * if veiled { 0.35 } else { 1. })
                    .child(
                        div()
                            .absolute()
                            .inset_0()
                            .top(px(26. * u * (1. - entered)))
                            .children(spot)
                            .children(heading)
                            .children(side)
                            .child(body),
                    ),
            )
            .child(self.console_top(f, cx))
            .children(over)
            .children(self.render_shop_login(f, cx))
            .child(self.console_footer(&item, f, cx))
            .children(launching)
            .children(intro)
            .children(self.idle_view(vw, vh, u, 96. * u))
    }

    /// The quick menu: a panel at the side, the game (as it was) softened beside it; a click
    /// beside the panel goes back to the game.
    fn quick_panel(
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
    fn quick_sheet(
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

    /// A store's login (its page is a window of its own; this is what is around it).
    fn render_shop_login(&mut self, f: Frame, cx: &mut Context<Self>) -> Option<AnyElement> {
        use super::shops::LoginMode;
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
        let color = super::shops_page::shop_color(shop);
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
                                                    super::loader::spinner(180. * u, f.still),
                                                ),
                                            )
                                        })
                                        .child(super::shops_page::shop_mark(shop, 92. * u)),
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

    // ---- Behind everything ----

    /// Decodes the pictures of what is next to the focus, so they are there when it moves.
    fn warm_behind(&mut self, rows: &[Row]) {
        if !matches!(
            self.console.screen(),
            Screen::Home | Screen::Library | Screen::Stores
        ) {
            return;
        }
        let f = self.console.focus();
        let mut near = Vec::new();
        for (dr, dc) in [(0i32, -1i32), (0, 1), (-1, 0), (1, 0), (0, 2)] {
            let r = f.row as i32 + dr;
            let Some(row) = usize::try_from(r).ok().and_then(|r| rows.get(r)) else {
                continue;
            };
            let col = if dr == 0 {
                f.col() as i32 + dc
            } else {
                // Another row remembers its own column; near enough.
                f.col() as i32
            };
            if let Some(Item {
                look: Look::Cover(art),
                ..
            }) = usize::try_from(col).ok().and_then(|c| row.items.get(c))
            {
                near.push(art.clone());
            }
        }
        // Only a decode is started here, no download (`shop_wide` fetches when missing).
        let mut cx_free = Vec::new();
        for art in near {
            let path = match &art {
                Art::Game(id) => match self.library.get(id).map(|g| g.kind.clone()) {
                    Some(arkor_core::library::GameKind::Steam { appid }) => {
                        self.steam_hero(&appid).map(|p| (p, Size::Wide))
                    }
                    _ => None,
                },
                Art::File(..) => None,
                Art::Shop(shop, id) => {
                    arkor_launch::shops::covers::wide(*shop, id).map(|p| (p, Size::Wide))
                }
            };
            cx_free.extend(path);
        }
        for (path, size) in cx_free {
            cover_art::backdrop_ready(&path, size);
        }
    }

    /// Follows the focus with the picture behind the screen, when it rests.
    fn step_behind(&mut self, item: &Option<Item>, f: Frame, cx: &mut Context<Self>) {
        let art = match self.console.screen() {
            Screen::Game(id)
            | Screen::GameSettings(id)
            | Screen::GameCat(id, _)
            | Screen::Saves(id)
            | Screen::Mods(id)
            | Screen::Quick(id)
            | Screen::Covers(id)
            | Screen::Trouble(id) => Some(Art::Game(id)),
            Screen::ShopGame(shop, id) => Some(Art::Shop(shop, id)),
            Screen::Steam(app, _) => Some(Art::Shop(Shop::Steam, app.to_string())),
            _ => match item.as_ref().map(|i| &i.look) {
                Some(Look::Cover(art)) => Some(art.clone()),
                // Over buttons and lines the last picture stays.
                _ => None,
            },
        };
        let now = Instant::now();
        if let Some(art) = art
            && self
                .console
                .behind_art
                .as_ref()
                .is_none_or(|(a, _)| *a != art)
        {
            self.console.behind_art = Some((art, now));
        }
        let Some((art, at)) = self.console.behind_art.clone() else {
            return;
        };
        // Resting on a store game: its store answer is asked for already.
        if let Art::Shop(shop, id) = &art
            && at.elapsed() > Duration::from_millis(600)
        {
            self.shop_prefetch_info(*shop, id, cx);
        }
        if at.elapsed() < REST && self.console.behind.is_some() && !f.still {
            self.console.unsettled = true;
            return;
        }
        let wanted = self.console_behind(&art, cx);
        if wanted == self.console.behind {
            return;
        }
        // One fade at a time, and only to what can be drawn.
        if let Some(b) = &wanted
            && !cover_art::backdrop_ready(&b.path, b.size)
        {
            self.console.unsettled = true;
            return;
        }
        if since(self.console.behind_at, FADE_TIME) < 1. && !f.still {
            return;
        }
        self.console.behind_before = self.console.behind.take();
        self.console.behind = wanted;
        self.console.behind_at = Some(now);
    }

    fn render_behind(&self, f: Frame, spotlight: bool) -> Div {
        let t = if f.still {
            1.
        } else {
            since(self.console.behind_at, FADE_TIME)
        };
        let strength = if spotlight { 1. } else { 0.5 };
        let picture = |b: &super::console::Behind, opacity: f32| {
            // The game's picture fills the screen; the scrims below keep the writing readable.
            let (h, o) = match b.size {
                Size::Blur => (f.vh, 0.55),
                _ => (f.vh, 1.),
            };
            // No wide picture: the cover's colours, softened, fill the room.
            if b.size == Size::Cover {
                return div()
                    .absolute()
                    .inset_0()
                    .opacity((opacity * strength * 0.9).max(0.001))
                    .child(cover_art::backdrop(b.path.clone(), Size::Blur, 0.).size_full());
            }
            div()
                .absolute()
                .top_0()
                .left_0()
                .w(px(f.vw))
                .h(px(h))
                .opacity((opacity * o * strength).max(0.001))
                .child(cover_art::backdrop(b.path.clone(), b.size, 0.).size_full())
        };
        let mut out = div().absolute().inset_0().bg(cpal::bg());
        // The minimal home: a plain room, no picture.
        if self.console.screen() == Screen::Home && self.home_style() == HomeStyle::Minimal {
            return out;
        }
        if self.console.behind.is_none() {
            out = out.child(super::backdrop::glow(
                0.78,
                -0.06,
                1100. * f.u,
                420. * f.u,
                260. * f.u,
                pal::accent().opacity(0.28),
            ));
        }
        if t < 1.
            && let Some(b) = &self.console.behind_before
        {
            out = out.child(picture(b, 1. - t));
        }
        if let Some(b) = &self.console.behind {
            out = out.child(picture(b, t));
        }
        // Text stays readable: darker to the left, at the top and towards the bottom.
        let room = cpal::bg();
        out.child(div().absolute().inset_0().bg(linear_gradient(
            90.,
            linear_color_stop(room.opacity(0.88), 0.),
            linear_color_stop(room.opacity(0.), 0.62),
        )))
        .child(
            div()
                .absolute()
                .left_0()
                .right_0()
                .bottom_0()
                .h(px(f.vh * 0.48))
                .bg(linear_gradient(
                    180.,
                    linear_color_stop(room.opacity(0.), 0.),
                    linear_color_stop(room.opacity(0.95), 1.),
                )),
        )
        .child(
            div()
                .absolute()
                .top_0()
                .left_0()
                .right_0()
                .h(px(240. * f.u))
                .bg(linear_gradient(
                    180.,
                    linear_color_stop(room.opacity(0.6), 0.),
                    linear_color_stop(room.opacity(0.), 1.),
                )),
        )
    }

    // ---- The top and the bottom ----

    /// The middle of the logo at the top (the tabs beside it are a little taller).
    /// The title over a tab's page, as on the desktop, and on Downloads with nothing
    /// downloading, a note where the list would be.
    fn console_heading(&self, rows: &[Row], f: Frame) -> Option<Div> {
        let u = f.u;
        let (title, count) = match self.console.screen() {
            Screen::Library => (self.tr("My games", "Oyunlarım"), Some(self.owned_total())),
            Screen::Stores => (self.tr("Stores", "Mağazalar"), None),
            Screen::Downloads => (self.tr("Downloads", "İndirmeler"), None),
            _ => return None,
        };
        let mut out = div().absolute().inset_0().child(
            div()
                .absolute()
                .left(px(f.margin))
                .top(px(34. * u))
                .flex()
                .items_center()
                .gap(px(16. * u))
                .child(
                    div()
                        .text_size(px(44. * u))
                        .font_weight(FontWeight::BOLD)
                        .text_color(cpal::text())
                        .child(title),
                )
                .children(count.map(|n| {
                    div()
                        .px(px(12. * u))
                        .py(px(4. * u))
                        .rounded(px(10. * u))
                        .bg(cpal::glass_hi())
                        .text_size(px(20. * u))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(cpal::text_soft())
                        .child(n.to_string())
                })),
        );
        if self.console.screen() == Screen::Downloads && updates_start(rows) == Some(0) {
            out = out.child(
                div()
                    .absolute()
                    .left(px(f.margin))
                    .top(px(128. * u))
                    .w(px(f.width - 628. * u))
                    .h(px(360. * u))
                    .rounded(px(f.corners * u))
                    .bg(cpal::glass())
                    .border_1()
                    .border_color(cpal::glass_line())
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .gap(px(14. * u))
                    .child(
                        div()
                            .size(px(84. * u))
                            .rounded_full()
                            .bg(pal::accent().opacity(0.22))
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(style::icon("download", 38. * u, pal::accent_light())),
                    )
                    .child(
                        div()
                            .text_size(px(30. * u))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(self.tr("Nothing is downloading", "Şu an bir şey inmiyor")),
                    )
                    .child(div().text_size(px(21. * u)).text_color(cpal::muted()).child(self.tr(
                        "Games and tools show here while they download.",
                        "Oyunlar ve araçlar inerken burada görünür.",
                    ))),
            );
        }
        Some(out)
    }

    /// Where the sidebar's logo stands (the start-up animation lands on it).
    fn logo_y(&self, u: f32) -> f32 {
        40. * u + 26. * u
    }

    /// The sidebar's logo, from the left edge.
    fn logo_x(&self, u: f32) -> f32 {
        SIDE_PAD * u + 26. * u
    }

    /// The sidebar, as on the desktop: the logo, search and the tabs at the top, the last
    /// played games in the middle, Settings and who plays at the foot.
    fn console_top(&self, f: Frame, cx: &mut Context<Self>) -> Div {
        let u = f.u;
        let tab = self.console.tab();
        let top = self.console.top;
        let hint = |pad: &'static str, key: &'static str| {
            self.console_glyph(if self.console.pad { pad } else { key }, f)
        };
        // One line of the sidebar: an icon, its name, a count; the chosen one tinted.
        let line = |id: (&'static str, usize),
                    icon: &'static str,
                    label: String,
                    on: bool,
                    focused: bool,
                    count: Option<String>| {
            div()
                .id(id)
                .h(px(62. * u))
                .px(px(18. * u))
                .flex()
                .flex_none()
                .items_center()
                .gap(px(16. * u))
                .rounded(px(16. * u))
                .cursor_pointer()
                .text_size(px(24. * u))
                .font_weight(if on { FontWeight::SEMIBOLD } else { FontWeight::MEDIUM })
                .map(|d| {
                    if focused {
                        d.bg(cpal::focus()).text_color(cpal::on_focus())
                    } else if on {
                        d.bg(pal::accent().opacity(0.30)).text_color(cpal::text())
                    } else {
                        d.text_color(cpal::text_soft())
                            .hover(|h| h.bg(cpal::glass_hi()))
                    }
                })
                .child(style::icon(
                    icon,
                    26. * u,
                    if focused {
                        cpal::on_focus()
                    } else if on {
                        pal::accent_light()
                    } else {
                        cpal::muted()
                    },
                ))
                .child(div().flex_1().min_w_0().truncate().child(label))
                .children(count.map(|c| {
                    div()
                        .px(px(10. * u))
                        .py(px(2. * u))
                        .rounded_full()
                        .text_size(px(18. * u))
                        .font_weight(FontWeight::SEMIBOLD)
                        .bg(if focused {
                            cpal::on_focus().opacity(0.12)
                        } else {
                            cpal::glass_hi()
                        })
                        .child(c)
                }))
        };
        let head = div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(14. * u))
            .h(px(52. * u))
            .px(px(8. * u))
            .child(
                // The start-up animation brings it.
                div()
                    .opacity(if self.console.intro.is_some() { 0. } else { 1. })
                    .child(style::logo(52. * u)),
            )
            .child(
                div()
                    .flex_1()
                    .text_size(px(34. * u))
                    .font_weight(FontWeight::BOLD)
                    .text_color(cpal::text())
                    .child("Arkor"),
            )
            .child(
                div()
                    .text_size(px(22. * u))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(cpal::text_soft())
                    .child(clock()),
            );
        // Search, as the desktop's field; up from the first row reaches it.
        let finding = top == Some(0);
        let search = div()
            .id("console-find")
            .h(px(58. * u))
            .px(px(18. * u))
            .flex()
            .flex_none()
            .items_center()
            .gap(px(12. * u))
            .rounded(px(16. * u))
            .border_1()
            .cursor_pointer()
            .text_size(px(22. * u))
            .map(|d| {
                if finding {
                    d.bg(cpal::focus())
                        .border_color(gpui::transparent_black())
                        .text_color(cpal::on_focus())
                } else {
                    d.bg(cpal::glass())
                        .border_color(cpal::glass_line())
                        .text_color(cpal::muted())
                        .hover(|h| h.bg(cpal::glass_hi()))
                }
            })
            .child(style::icon(
                "search",
                22. * u,
                if finding { cpal::on_focus() } else { cpal::muted() },
            ))
            .child(div().flex_1().child(self.tr("Search", "Ara")))
            .child(hint("Y", "Ctrl F").opacity(0.85))
            .on_click(cx.listener(|this, _, w, cx| {
                this.console.pad = false;
                this.nav(Nav::Search, w, cx)
            }));
        // The tabs, LB and RB moving between them.
        let all = self.owned_total();
        let downloading = arkor_launch::progress::list().len();
        let mut tabs = div().flex().flex_col().flex_none().gap(px(6. * u)).child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .px(px(12. * u))
                .pb(px(6. * u))
                .child(
                    div()
                        .text_size(px(16. * u))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(cpal::muted())
                        .child(self.tr("MENU", "MENÜ")),
                )
                .child(
                    div()
                        .flex()
                        .gap(px(6. * u))
                        .opacity(0.8)
                        .child(hint("LB", "⇧Tab"))
                        .child(hint("RB", "Tab")),
                ),
        );
        for (ix, screen) in Screen::TABS.into_iter().enumerate() {
            let (icon, label, count) = match screen {
                Screen::Home => ("house", self.tr("Home", "Ana sayfa"), None),
                Screen::Library => (
                    "library-big",
                    self.tr("My games", "Oyunlarım"),
                    Some(all.to_string()),
                ),
                Screen::Stores => ("store", self.tr("Stores", "Mağazalar"), None),
                Screen::Downloads => (
                    "download",
                    self.tr("Downloads", "İndirmeler"),
                    (downloading > 0).then(|| downloading.to_string()),
                ),
                // Settings sit at the foot, as on the desktop.
                _ => continue,
            };
            let on = tab == screen;
            tabs = tabs.child(
                line(("console-tab", ix), icon, label.to_string(), on, false, count).on_click(
                    cx.listener(move |this, _, _, cx| {
                        this.shops.game = None;
                        this.console_open(screen.clone(), cx)
                    }),
                ),
            );
        }
        // The last played games, a press away.
        let mut middle = div().flex().flex_col().flex_none().gap(px(4. * u));
        let recent = self.recent_games();
        if !recent.is_empty() {
            middle = middle.child(
                div()
                    .px(px(12. * u))
                    .pt(px(10. * u))
                    .pb(px(6. * u))
                    .text_size(px(16. * u))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(cpal::muted())
                    .child(self.tr("CONTINUE PLAYING", "OYNAMAYA DEVAM ET")),
            );
            for ix in recent.into_iter().take(3) {
                let game = &self.games[ix];
                let id = game.id.to_string();
                let running = self.running.contains_key(&id);
                let on = self.console.screen() == Screen::Game(id.clone());
                middle = middle.child(
                    div()
                        .id(("console-recent", ix))
                        .h(px(58. * u))
                        .px(px(14. * u))
                        .flex()
                        .flex_none()
                        .items_center()
                        .gap(px(14. * u))
                        .rounded(px(14. * u))
                        .cursor_pointer()
                        .when(on, |d| d.bg(pal::accent().opacity(0.30)))
                        .when(!on, |d| d.hover(|h| h.bg(cpal::glass_hi())))
                        .child(self.cover_tile(&game.id.id, &game.name, 32. * u, 42. * u))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .truncate()
                                .text_size(px(21. * u))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(cpal::text_soft())
                                .child(game.name.clone()),
                        )
                        .when(running, |d| {
                            d.child(div().size(px(10. * u)).rounded_full().bg(pal::success()))
                        })
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.shops.game = None;
                            this.console_open(Screen::Game(id.clone()), cx)
                        })),
                );
            }
        }
        // What is going on: a newer Arkor, a download.
        let mut status = div().flex().flex_col().flex_none().gap(px(10. * u));
        if let Some(r) = &self.app_update.available
            && !self.app_update.installing
        {
            status = status.child(
                div()
                    .id("console-arkor")
                    .px(px(16. * u))
                    .py(px(12. * u))
                    .flex()
                    .items_center()
                    .gap(px(12. * u))
                    .rounded(px(14. * u))
                    .bg(pal::accent().opacity(0.22))
                    .cursor_pointer()
                    .text_size(px(20. * u))
                    .text_color(cpal::text())
                    .child(style::icon("sparkles", 22. * u, pal::accent_light()))
                    .child(format!("Arkor {}", r.version))
                    .on_click(cx.listener(|this, _, w, cx| {
                        this.console_do(super::console::Act::AskArkor, w, cx)
                    })),
            );
        }
        let active = arkor_launch::progress::list();
        if let Some(e) = active.iter().find(|e| e.fraction().is_some()) {
            let share = e.fraction().unwrap_or(0.);
            status = status.child(
                div()
                    .id("console-dl")
                    .px(px(16. * u))
                    .py(px(12. * u))
                    .flex()
                    .flex_col()
                    .gap(px(8. * u))
                    .rounded(px(14. * u))
                    .bg(cpal::glass())
                    .border_1()
                    .border_color(cpal::glass_line())
                    .cursor_pointer()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(10. * u))
                            .text_size(px(19. * u))
                            .child(style::icon("download", 20. * u, pal::accent_light()))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .truncate()
                                    .text_color(cpal::text_soft())
                                    .child(e.label.clone()),
                            )
                            .child(self.percent(share)),
                    )
                    .child(
                        div()
                            .h(px(6. * u))
                            .rounded_full()
                            .bg(cpal::glass_hi())
                            .child(
                                div()
                                    .h_full()
                                    .rounded_full()
                                    .w(relative(share.clamp(0.02, 1.)))
                                    .bg(pal::accent()),
                            ),
                    )
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.shops.game = None;
                        this.console_open(Screen::Downloads, cx)
                    })),
            );
        }
        // The foot: Settings, then who plays, the gamepad's battery and the time.
        let settings_on = tab == Screen::Settings;
        let settings = line(
            ("console-settings", 0),
            "settings-2",
            self.tr("Settings", "Ayarlar").to_string(),
            settings_on,
            top == Some(1),
            None,
        )
        .on_click(cx.listener(|this, _, _, cx| {
            this.shops.game = None;
            this.console_open(Screen::Settings, cx)
        }));
        let name = self.user_name();
        let initial = name
            .chars()
            .next()
            .map(|c| c.to_uppercase().to_string())
            .unwrap_or_default();
        let mut extras = div().flex().items_center().gap(px(10. * u));
        if let Some(pad) = gamepad::pad()
            && let Some((percent, charging)) = pad.battery
        {
            let icon = match (charging, percent) {
                (true, _) => "battery-charging",
                (_, 70..) => "battery-full",
                (_, 30..) => "battery-medium",
                _ => "battery-low",
            };
            let color = if percent < 20 && !charging {
                pal::warning()
            } else {
                cpal::text_soft()
            };
            extras = extras.child(style::icon(icon, 22. * u, color));
        }
        let user = div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(14. * u))
            .px(px(10. * u))
            .child(
                div()
                    .size(px(46. * u))
                    .flex_none()
                    .rounded_full()
                    .bg(cpal::text())
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_size(px(20. * u))
                    .font_weight(FontWeight::BOLD)
                    .text_color(cpal::on_focus())
                    .child(initial),
            )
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
                            .text_color(cpal::text())
                            .child(name),
                    )
                    .child(
                        div()
                            .text_size(px(17. * u))
                            .text_color(cpal::muted())
                            .child(self.tr("On this computer", "Bu bilgisayarda")),
                    ),
            )
            .child(extras);
        div()
            .absolute()
            .left_0()
            .top_0()
            .bottom_0()
            .w(px(SIDE_W * u))
            .pt(px(40. * u))
            .pb(px(30. * u))
            .px(px(SIDE_PAD * u))
            .flex()
            .flex_col()
            .gap(px(14. * u))
            .bg(cpal::glass_dark())
            .border_r_1()
            .border_color(cpal::glass_line())
            .child(head)
            .child(div().h(px(4. * u)).flex_none())
            .child(search)
            .child(div().h(px(8. * u)).flex_none())
            .child(tabs)
            .child(middle)
            .child(div().flex_1().min_h_0())
            .child(status)
            .child(settings)
            .child(div().h(px(1.)).flex_none().bg(cpal::glass_line()))
            .child(user)
    }

    /// A button or key as drawn in hints, as in the design's signs: the pad's buttons as
    /// black discs (PlayStation's shapes, Xbox's letters), its shoulders, the menu button
    /// and the cross; the keyboard's keys as black keys with their names or signs.
    fn console_glyph(&self, text: &'static str, f: Frame) -> Div {
        let u = f.u;
        let sign = |name: &str, w: f32, color: gpui::Hsla| {
            svg()
                .path(gpui::SharedString::from(format!("arkor/pad-{name}.svg")))
                .w(px(w * u))
                .h(px(32. * u))
                .flex_none()
                .text_color(color)
        };
        let white = gpui::white();
        let black = gpui::black();
        // A black key (or disc) with what is on it.
        let cap = |round: bool| {
            div()
                .flex_none()
                .h(px(32. * u))
                .min_w(px(32. * u))
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(if round { 16. } else { 8. } * u))
                .bg(black)
                .text_color(white)
                .font_weight(FontWeight::BOLD)
        };
        let word = |w: &str| {
            cap(false)
                .px(px(6. * u))
                .text_size(px(16. * u))
                .child(w.to_uppercase())
        };
        if !self.console.pad {
            return match text {
                "↵" => cap(false).child(sign("kb-enter", 40., white)),
                "⌫" => cap(false).child(sign("kb-backspace", 40., white)),
                "◀ ▶" => div()
                    .flex()
                    .gap(px(4. * u))
                    .child(cap(false).child(sign("kb-left", 32., white)))
                    .child(cap(false).child(sign("kb-right", 32., white))),
                t if t.contains(' ') || t.starts_with('⇧') => {
                    // Keys pressed together: one after the other.
                    let parts: Vec<String> = match t.strip_prefix('⇧') {
                        Some(rest) => vec!["Shift".into(), rest.into()],
                        None => t.split(' ').map(String::from).collect(),
                    };
                    let mut row = div().flex().gap(px(4. * u));
                    for p in parts {
                        row = row.child(word(&p));
                    }
                    row
                }
                t => word(t),
            };
        }
        let kind = self.pad_kind();
        let ps = kind == gamepad::Kind::PlayStation;
        match text {
            "A" | "B" | "X" | "Y" if ps => cap(true).child(sign(
                match text {
                    "A" => "ps-a",
                    "B" => "ps-b",
                    "X" => "ps-x",
                    _ => "ps-y",
                },
                32.,
                white,
            )),
            "A" | "B" | "X" | "Y" => cap(true).text_size(px(18. * u)).child(kind.glyph(text)),
            // The shoulders: their own shape, the name on it.
            "LB" | "RB" => div()
                .relative()
                .size(px(32. * u))
                .flex_none()
                .child(div().absolute().inset_0().child(sign("bumper", 32., black)))
                .child(
                    div()
                        .absolute()
                        .inset_0()
                        .pt(px(6. * u))
                        .flex()
                        .items_center()
                        .justify_center()
                        .text_size(px(15. * u))
                        .font_weight(FontWeight::BOLD)
                        .text_color(white)
                        .child(kind.glyph(text)),
                ),
            "Menu" if ps => cap(false)
                .rounded(px(3. * u))
                .child(sign("ps-menu", 32., white)),
            "Menu" if kind == gamepad::Kind::Xbox => cap(true).child(sign("xbox-menu", 32., white)),
            "◀ ▶" => div()
                .relative()
                .size(px(32. * u))
                .flex_none()
                .child(
                    div()
                        .absolute()
                        .inset_0()
                        .child(sign("dpad-rest", 32., black)),
                )
                .child(
                    div()
                        .absolute()
                        .inset_0()
                        .child(sign("dpad-top", 32., white)),
                ),
            t => cap(true)
                .px(px(8. * u))
                .text_size(px(16. * u))
                .child(kind.glyph(t)),
        }
    }

    fn console_footer(&self, item: &Option<Item>, f: Frame, cx: &mut Context<Self>) -> Div {
        if !self.console_theme().hints {
            return div();
        }
        let u = f.u;
        let pad = self.console.pad;
        let mut hints: Vec<(&'static str, &'static str, Nav)> = Vec::new();
        let keyboard = self.console.overlay == Some(Overlay::Keyboard);
        let login = self.shops.login.is_some();
        // What A does with the focused thing.
        let accept = match item {
            _ if self.console.overlay.is_some() || login => self.tr("Choose", "Seç"),
            Some(Item {
                act: Act::Play(_), ..
            }) => self.tr("Play", "Oyna"),
            Some(Item {
                look:
                    Look::Line {
                        value: Value::Switch(_),
                        ..
                    },
                ..
            }) => self.tr("Change", "Değiştir"),
            _ => self.tr("Choose", "Seç"),
        };
        hints.push((if pad { "A" } else { "↵" }, accept, Nav::Accept));
        if self.console.overlay.is_none()
            && !login
            && let Some(Item {
                look:
                    Look::Line {
                        value: Value::Choice(_),
                        ..
                    },
                ..
            }) = item
        {
            hints.push(("◀ ▶", self.tr("Change", "Değiştir"), Nav::Right));
        }
        let folder = matches!(self.console.overlay, Some(Overlay::Folder(..)));
        if folder {
            hints.push((
                if pad { "X" } else { "Del" },
                self.tr("Choose this folder", "Bu klasörü seç"),
                Nav::Extra,
            ));
        }
        if keyboard {
            hints.push((
                if pad { "X" } else { "⌫" },
                self.tr("Delete", "Sil"),
                Nav::Extra,
            ));
            if pad {
                hints.push(("Y", self.tr("Space", "Boşluk"), Nav::Search));
            }
        } else if self.console.overlay.is_none() && !login {
            let extra = item.as_ref().and_then(|i| self.extra(i)).map(|a| match a {
                Act::Stop(_) => self.tr("Stop", "Durdur"),
                Act::CancelDownload(_) => self.tr("Cancel", "İptal et"),
                Act::ModsMenu(_) => self.tr("More", "Diğer"),
                _ => self.tr("Play", "Oyna"),
            });
            if let Some(text) = extra
                && !matches!(
                    item,
                    Some(Item {
                        act: Act::Play(_),
                        ..
                    })
                )
            {
                hints.push((if pad { "X" } else { "Del" }, text, Nav::Extra));
            }
            // Searching is where the games are.
            if matches!(
                self.console.screen(),
                Screen::Home | Screen::Library | Screen::Stores
            ) {
                hints.push((
                    if pad { "Y" } else { "Ctrl F" },
                    self.tr("Search", "Ara"),
                    Nav::Search,
                ));
            }
        }
        // The home has nothing behind it.
        let home = self.console.screen() == Screen::Home && self.console.overlay.is_none();
        let ask = matches!(self.console.overlay, Some(Overlay::Ask(..)));
        if !home {
            hints.push((
                if pad { "B" } else { "Esc" },
                if folder {
                    self.tr("Up", "Üst klasör")
                } else if ask {
                    self.tr("Cancel", "Vazgeç")
                } else {
                    self.tr("Back", "Geri")
                },
                Nav::Back,
            ));
        }
        if !login && !ask {
            hints.push((
                if pad { "Menu" } else { "F10" },
                if keyboard {
                    self.tr("Done", "Tamam")
                } else if folder {
                    self.tr("Cancel", "Vazgeç")
                } else if self.console.overlay == Some(Overlay::Menu) {
                    self.tr("Close", "Kapat")
                } else {
                    self.tr("Menu", "Menü")
                },
                Nav::Menu,
            ));
        }
        // The hints sit in a smoked-glass capsule at the bottom right.
        let mut right = div()
            .h(px(56. * u))
            .px(px(24. * u))
            .flex()
            .items_center()
            .gap(px(28. * u))
            .rounded_full()
            .bg(cpal::glass_dark())
            .border_1()
            .border_color(cpal::glass_line());
        for (ix, (glyph, text, nav)) in hints.into_iter().enumerate() {
            right = right.child(
                div()
                    .id(("console-hint", ix))
                    .flex()
                    .items_center()
                    .gap(px(10. * u))
                    .cursor_pointer()
                    .child(self.console_glyph(glyph, f))
                    .child(div().text_color(cpal::text_soft()).child(text))
                    .on_click(cx.listener(move |this, _, w, cx| this.nav(nav, w, cx))),
            );
        }
        div()
            .absolute()
            .bottom(px(36. * u))
            .left(px(f.margin))
            .right(px(f.right()))
            .h(px(56. * u))
            .flex()
            .items_center()
            .justify_between()
            .gap(px(40. * u))
            .text_size(px(20. * u))
            .font_weight(FontWeight::MEDIUM)
            .child(
                div()
                    .min_w_0()
                    .truncate()
                    .text_color(cpal::muted())
                    .children(self.status.clone()),
            )
            .child(right.flex_none())
    }

    // ---- The focused game, large ----

    fn spotlight(&self, item: &Option<Item>, f: Frame) -> Option<Div> {
        let home = self.console.screen() == Screen::Home && self.home_pick().is_some();
        if f.rail || self.game_glass() || home {
            return self.hero(f);
        }
        let u = f.u;
        let (title, mut meta): (String, Vec<String>) = match self.console.screen() {
            Screen::Home => match item.as_ref().map(|i| &i.act)? {
                Act::Screen(Screen::Game(id)) => self.spotlight_game(id)?,
                Act::Screen(Screen::ShopGame(shop, _)) => {
                    (item.as_ref()?.label.clone(), vec![shop.name().to_string()])
                }
                _ => ("Arkor".into(), Vec::new()),
            },
            Screen::Trouble(id) => {
                let (title, _) = self.spotlight_game(&id)?;
                (
                    title,
                    vec![
                        self.tr("Why did it not start?", "Neden açılmadı?")
                            .to_string(),
                    ],
                )
            }
            Screen::Covers(id) => {
                let (title, _) = self.spotlight_game(&id)?;
                (title, vec![self.tr("Cover", "Kapak").to_string()])
            }
            Screen::AddGames => (
                self.tr("Add games", "Oyun ekle").to_string(),
                vec![self.tr("Library", "Kütüphane").to_string()],
            ),
            Screen::Quick(id) => {
                let (title, _) = self.spotlight_game(&id)?;
                (title, vec![self.tr("Playing", "Oynanıyor").to_string()])
            }
            Screen::Saves(id) => {
                let (title, _) = self.spotlight_game(&id)?;
                (title, vec![self.tr("Saves", "Oyun kayıtları").to_string()])
            }
            Screen::Mods(id) => {
                let (title, _) = self.spotlight_game(&id)?;
                (title, vec![self.tr("Mods", "Modlar").to_string()])
            }
            Screen::Steam(app, page) => (
                self.steam_name(app),
                vec!["Steam".to_string(), self.steam_page_name(page).to_string()],
            ),
            Screen::ShopGame(shop, id) => {
                let title = self
                    .shops
                    .find(shop, &id)
                    .map(|g| g.title.clone())
                    .or_else(|| self.shops.installed(shop, &id).map(|g| g.title.clone()))
                    .unwrap_or_default();
                let mut meta = vec![shop.name().to_string()];
                if let Some(g) = self.shops.installed(shop, &id) {
                    meta.push(self.tr("Installed", "Kurulu").into());
                    if let Some(s) = g.size {
                        meta.push(arkor_launch::progress::human_bytes(s));
                    }
                }
                (title, meta)
            }
            _ => return None,
        };
        meta.retain(|m| !m.is_empty());
        let long = title.chars().count() > 34;
        Some(
            div()
                .absolute()
                .left(px(f.margin))
                .top(px(150. * u))
                .w(px((1180. * u).min(f.width)))
                .h(px(286. * u))
                .flex()
                .flex_col()
                .justify_end()
                .gap(px(14. * u))
                .child(
                    div()
                        .text_size(px(if long { 60. } else { 96. } * u))
                        .line_height(relative(1.1))
                        .font_weight(FontWeight::BOLD)
                        .text_color(cpal::text())
                        .line_clamp(2)
                        .child(title),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(14. * u))
                        .text_size(px(22. * u))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(cpal::text_soft())
                        .child(meta.join("  ·  ")),
                ),
        )
    }

    fn spotlight_game(&self, id: &str) -> Option<(String, Vec<String>)> {
        let g = self.library.get(id)?;
        let gid = g.game_id();
        let (played, last) = self.playtime(&gid);
        let mut meta = vec![self.kind_label(g).to_string()];
        if self.running.contains_key(&gid.to_string()) {
            meta.push(self.tr("Running", "Çalışıyor").into());
        } else if let Some(last) = last {
            meta.push(super::game_page::ago(
                arkor_core::stats::now().saturating_sub(last),
                self.global.language,
            ));
        }
        if played > 0 {
            meta.push(self.played_short(played));
        }
        Some((g.name.clone(), meta))
    }

    // ---- The rows ----

    fn console_body(
        &mut self,
        rows: &[Row],
        top: f32,
        f: Frame,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let u = f.u;
        // The rows begin a little higher than they show: what glows is not cut off. The
        // settings' categories stay inside their panel.
        let list = self.side_kind() == Side::List;
        let above = if list { 0. } else { 44. * u };
        let view_h = if list {
            {
                // Whole categories only, inside their panel.
                let room = (f.vh - 120. * u - (top - 2. * u)).max(200. * u);
                let n = ((room - 24. * u) / (60. * u)).floor().max(1.);
                n * 60. * u + 12. * u
            }
        } else {
            (f.vh - top - 78. * u).max(100.)
        };
        if rows.is_empty() {
            let text = match self.console.screen() {
                Screen::Downloads => self.tr("Nothing is downloading", "Şu an bir şey inmiyor"),
                _ => self.tr("Nothing here", "Burada bir şey yok"),
            };
            return div()
                .absolute()
                .left_0()
                .right_0()
                .top(px(top))
                .h(px(view_h))
                .flex()
                .items_center()
                .justify_center()
                .text_size(px(28. * u))
                .text_color(cpal::muted())
                .child(text)
                .into_any_element();
        }
        let cols = self.console.cols;
        let mut ys = Vec::with_capacity(rows.len());
        let mut y = 12. * u;
        // Downloads: what downloads at the left, the updates in a panel at the right.
        let split = (self.console.screen() == Screen::Downloads)
            .then(|| updates_start(rows))
            .flatten();
        let mut right_y = 12. * u + 118. * u;
        for (ix, r) in rows.iter().enumerate() {
            if let Some(split) = split
                && ix >= split
            {
                if ix > split && rows[ix - 1].kind == Kind::Pills && r.title.is_some() {
                    // Under the panel (its buttons and its edge).
                    right_y += 28. * u;
                }
                ys.push(right_y);
                right_y += self.row_h(r, f, cols);
                continue;
            }
            // The glass home: its buttons stand under the large title, not under the rail
            // (lower with larger covers); the cinema's buttons over its rail at the bottom.
            let home = self.console.screen() == Screen::Home;
            let grew = 192. * (f.scale - 1.) * u;
            match self.home_style() {
                HomeStyle::Rail if f.rail && ix == 1 => y = y.max(688. * u + grew),
                HomeStyle::Cinema if f.rail => {
                    y = match ix {
                        0 => 382. * u,
                        _ => f.vh - 96. * u - (192. * f.scale + 64.) * u - 10. * u - 96. * u,
                    }
                }
                // The spotlight: its buttons in its card, its grid at the right.
                HomeStyle::Spotlight if home && f.tight => {
                    y = match ix {
                        0 => 724. * u,
                        1 => 22. * u,
                        _ => y,
                    }
                }
                _ => {}
            }
            // The library and the stores: the toolbar, a store's login under it, the covers.
            if self.toolbar_screen() {
                if is_login(r) {
                    y = 104. * u;
                } else if r.kind == Kind::Grid && ix > 0 && rows[ix - 1].kind != Kind::Grid {
                    y = if is_login(&rows[ix - 1]) { 206. } else { 150. } * u;
                }
            }
            // A game's page: its buttons under its title, the quick switches at the bottom.
            if self.game_glass() {
                y = match ix {
                    0 => 536. * u,
                    _ => y.max(804. * u),
                };
            }
            ys.push(y);
            y += self.row_h(r, f, cols);
        }
        let total = y.max(right_y * f32::from(split.is_some() as u8)) + 20. * u;
        let mut focus = self.console.focus();
        let row = focus.row.min(rows.len() - 1);
        // A shelf comes to the top; everything else is kept around the middle.
        let h = self.row_h(&rows[row], f, cols);
        let target = match rows[row].kind {
            _ if f.rail || self.game_glass() => 0.,
            // The spotlight's grid moves under its first row; its buttons stay.
            _ if f.tight => {
                if row == 0 {
                    0.
                } else {
                    (ys[row] + h - 852. * u).max(0.)
                }
            }
            Kind::Shelf => ys[row],
            _ => ys[row] + h / 2. - view_h * 0.46,
        }
        .clamp(0., (total - view_h).max(0.));
        let unsettled = ease_to(&mut focus.scroll, target, f.ease);
        let mut moving = unsettled;
        // Shelves follow their own column.
        for (ix, r) in rows.iter().enumerate() {
            if r.kind != Kind::Shelf {
                continue;
            }
            let (w, _) = f.shelf_tile();
            let step = w + 24. * u;
            let col = if ix == row { focus.col() } else { continue };
            let all = r.items.len() as f32 * step;
            // The glass home keeps the focused cover near the left, where its title is.
            let lead = if f.rail { 0.08 } else { 0.36 };
            let target = (col as f32 * step - f.width * lead).clamp(0., (all - f.width).max(0.));
            let at = focus.shelves.entry(ix).or_insert(0.);
            moving |= ease_to(at, target, f.ease);
        }
        *self.console.focus_mut() = focus.clone();
        self.console.unsettled |= moving;

        // The focus is up on the top bar: nothing below has it.
        let over = self.console.overlay.is_some() || self.console.top.is_some();
        let grown = if f.still {
            1.
        } else {
            ease_out(since(self.console.moved, FOCUS_TIME))
        };
        let mut out = div()
            .absolute()
            .left_0()
            .right_0()
            .top(px(top - above))
            // On under the footer.
            .h(px(view_h + above + if list { 0. } else { 78. * u }))
            .overflow_hidden();
        // The updates' panel, under its lines: from its title to its buttons.
        let panel = split.map(|split| {
            let end = rows[split..]
                .iter()
                .position(|r| r.kind == Kind::Pills)
                .map_or(rows.len() - 1, |p| split + p);
            let top_y = ys[split] - 118. * u - focus.scroll + above;
            let bottom = ys[end] + self.row_h(&rows[end], f, cols) + 28. * u - focus.scroll + above;
            let waiting = rows[split..end]
                .iter()
                .filter(|r| r.items.iter().any(|i| matches!(i.act, Act::Queue(_))))
                .count();
            (split, end, waiting, top_y, bottom - top_y)
        });
        for (ix, r) in rows.iter().enumerate() {
            if let Some((split, _, waiting, top_y, h)) = panel
                && ix == split
            {
                out = out.child(self.updates_panel(waiting, (top_y, h), f));
            }
            // The spotlight's buttons are in its card: they do not move.
            let ry = if f.tight && ix == 0 {
                ys[ix]
            } else {
                ys[ix] - focus.scroll
            };
            let rh = self.row_h(r, f, cols);
            // A little more than what is in view, for what grows over its edge.
            if ry > view_h + 78. * u {
                continue;
            }
            // A row leaving at the top fades out instead of peeking under the title.
            let fade = if ry < -2. * u {
                (1. + ry / (rh * 0.3)).clamp(0., 1.)
            } else {
                1.
            };
            if fade <= 0.01 {
                continue;
            }
            let glow = |col: usize| -> f32 {
                let at = (row, focus.col());
                if over {
                    // Dimmed below what is over the screen.
                    return if at == (ix, col) { 0.35 } else { 0. };
                }
                if at == (ix, col) {
                    grown
                } else if self.console.left == Some((ix, col)) {
                    1. - grown
                } else {
                    0.
                }
            };
            let glows: Vec<f32> = (0..r.items.len()).map(glow).collect();
            let shelf = focus.shelves.get(&ix).copied().unwrap_or(0.);
            // Lines of the settings stand together in groups.
            let line = |i: usize| rows.get(i).filter(|r| r.kind == Kind::Line);
            let alone = |r: &Row| r.items.first().is_some_and(is_accent);
            let first = ix == 0 || r.title.is_some() || alone(r) || line(ix - 1).is_none_or(alone);
            let last = line(ix + 1).is_none_or(|n| n.title.is_some() || alone(n)) || alone(r);
            let right = split.is_some_and(|s| ix >= s);
            // The updates' lines are one group in their panel.
            let (first, last) = match panel {
                Some((split, end, ..)) if (split..=end).contains(&ix) => (ix == split, ix == end),
                _ => (first, last),
            };
            out = out.child(
                self.console_row(
                    r,
                    ix,
                    (ry + above, rh),
                    shelf,
                    &glows,
                    (first, last, right),
                    f,
                    cx,
                )
                .opacity(fade),
            );
        }
        // The library: how many games it shows, over them.
        if self.console.screen() == Screen::Library
            && let Some(g) = rows.iter().position(|r| r.kind == Kind::Grid)
        {
            let n: usize = rows
                .iter()
                .filter(|r| r.kind == Kind::Grid)
                .map(|r| r.items.len())
                .sum();
            let y = ys[g] - 34. * u - focus.scroll + above;
            if y > -30. * u {
                out = out.child(
                    div()
                        .absolute()
                        .left(px(f.margin))
                        .top(px(y))
                        .text_size(px(20. * u))
                        .text_color(cpal::muted())
                        .child(format!("{n} {}", self.tr("games", "oyun"))),
                );
            }
        }
        out.into_any_element()
    }

    #[allow(clippy::too_many_arguments)]
    fn console_row(
        &mut self,
        row: &Row,
        ix: usize,
        (y, h): (f32, f32),
        shelf: f32,
        glows: &[f32],
        (first, last, right): (bool, bool, bool),
        f: Frame,
        cx: &mut Context<Self>,
    ) -> Div {
        let u = f.u;
        let mut out = div().absolute().left_0().w(px(f.vw)).top(px(y)).h(px(h));
        let mut top = 0.;
        // Settings in two columns: the categories in a narrow one at the left, a
        // category's settings in the wide one at the right.
        let side = self.side_kind();
        let (line_x, line_w) = match side {
            Side::List => (f.margin + 14. * u, 412. * u),
            Side::Inside => (f.margin + 500. * u, f.width - 500. * u),
            Side::None => (f.margin, (1240. * u).min(f.width)),
        };
        // A group's title over the right column.
        if side == Side::Inside
            && row.kind == Kind::Line
            && let Some(title) = &row.title
        {
            out = out.child(
                div()
                    .absolute()
                    .left(px(line_x + 4. * u))
                    .top(px(22. * u))
                    .text_size(px(20. * u))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(cpal::muted())
                    .child(title.clone()),
            );
            top = 64. * u;
        }
        if self.console.screen() == Screen::Downloads {
            return self.download_row(out, row, ix, glows, (first, last, right), f, cx);
        }
        // A game's quick switches: a quiet row of small buttons under a line.
        if is_quick(row) {
            return out.child(self.quick_chips(row, ix, glows, f, cx));
        }
        // The stores one is not logged in to: a note with the way to log in.
        if is_login(row) {
            return out.child(self.login_notice(row, ix, glows, f, cx));
        }
        if let Some(title) = row.title.as_ref().filter(|_| top == 0.) {
            out = out.child(
                div()
                    .absolute()
                    .left(px(f.margin))
                    .top(px(8. * u))
                    .text_size(px(26. * u))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(if glows.iter().any(|g| *g > 0.) {
                        cpal::text()
                    } else {
                        cpal::muted()
                    })
                    .child(title.clone()),
            );
            top = 56. * u;
        }
        match row.kind {
            // The glass home's rail: the game it rests on is larger, the others make room.
            Kind::Shelf if f.rail => {
                let (w, _) = f.shelf_tile();
                let gap = 14. * u;
                let mut x = f.margin - shelf;
                for (col, item) in row.items.iter().enumerate() {
                    // Only the cover the focus is on is larger: on the buttons, the rail
                    // is even again (it shrinks back as the focus leaves).
                    let big = glows[col];
                    let slot = w + 48. * u * big;
                    if x <= f.vw && x + slot >= 0. {
                        out = out.child(self.rail_tile(
                            item,
                            (ix, col),
                            (x, top + 10. * u),
                            (big, glows[col]),
                            f,
                            cx,
                        ));
                    }
                    x += slot + gap;
                }
            }
            Kind::Shelf => {
                let (w, th) = f.shelf_tile();
                let step = w + 24. * u;
                // Covers step back only while the focus is on this shelf.
                let here = glows.iter().any(|g| *g > 0.01);
                for (col, item) in row.items.iter().enumerate() {
                    let x = f.margin + col as f32 * step - shelf;
                    if x > f.vw || x + w < 0. {
                        continue;
                    }
                    out = out.child(self.console_tile(
                        item,
                        (ix, col),
                        (x, top + 10. * u, w, th),
                        (glows[col], here),
                        f,
                        cx,
                    ));
                }
            }
            Kind::Grid => {
                let (w, gap) = f.tile(self.console.cols);
                for (col, item) in row.items.iter().enumerate() {
                    let x = f.margin + col as f32 * (w + gap);
                    out = out.child(self.grid_tile(
                        item,
                        (ix, col),
                        (x, top + 10. * u, w, w * 1.5),
                        glows[col],
                        f,
                        cx,
                    ));
                }
            }
            Kind::Pills
                if ix == 0 && matches!(self.console.screen(), Screen::Library | Screen::Stores) =>
            {
                out = out.child(self.console_toolbar(row, ix, top, glows, f, cx));
            }
            Kind::Pills => {
                let mut line = div()
                    .absolute()
                    // In the settings' right column, like their lines.
                    .left(px(if f.tight && ix == 0 {
                        // In the spotlight's card.
                        (SIDE_W + 64. + 48.) * u
                    } else if side == Side::None {
                        f.margin
                    } else {
                        line_x
                    }))
                    .top(px(top + 8. * u))
                    .when(side == Side::Inside, |d| {
                        d.w(px(line_w)).flex_wrap().gap_y(px(12. * u))
                    })
                    .flex()
                    .items_center()
                    .gap(px(12. * u));
                // A game's page keeps a little more room after Play.
                let apart = self.game_glass() && ix == 0;
                for (col, item) in row.items.iter().enumerate() {
                    let pill = self.console_pill(item, ("pill", ix, col), glows[col], f, cx);
                    line = line.child(if apart && col == 1 {
                        div().ml(px(20. * u)).child(pill).into_any_element()
                    } else {
                        pill
                    });
                }
                out = out.child(line);
            }
            Kind::Line => {
                if let Some(item) = row.items.first() {
                    let (style_, line_h) = match side {
                        Side::List => (LineStyle::Rail, 56. * u),
                        Side::Inside => (LineStyle::Group(first, last), h - top),
                        Side::None => (LineStyle::Card, h - top - 12. * u),
                    };
                    let line = if side == Side::Inside && is_accent(item) {
                        self.accent_card(item, ix, glows[0], f, cx)
                    } else {
                        self.console_line_as(item, ("line", ix), glows[0], style_, f, cx)
                    };
                    out = out.child(
                        div()
                            .absolute()
                            .left(px(line_x))
                            .top(px(top))
                            .w(px(line_w))
                            .h(px(if is_accent(item) && side == Side::Inside {
                                170. * u
                            } else {
                                line_h
                            }))
                            .child(line),
                    );
                }
            }
            Kind::Keys => {}
        }
        out
    }

    /// The cover of an item.
    fn console_art(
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
                    .text_center()
                    .p(px(w * 0.08))
                    .text_size(px((w * 0.13).max(9.)))
                    .font_weight(FontWeight::BOLD)
                    .text_color(pal::on_accent())
                    .child(label.to_string())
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

    fn console_tile(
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
    fn grid_tile(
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
    fn console_click(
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

    fn console_pill(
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
                        super::loader::spinner(30. * u, f.still)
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

    /// The library's and the stores' first row: a search field at the left, the filters
    /// as one segmented control and the other buttons at the right.
    fn console_toolbar(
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
    fn console_search_field(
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
    fn console_chip(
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

    fn console_line(
        &mut self,
        item: &Item,
        id: (&'static str, usize),
        glow: f32,
        f: Frame,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        self.console_line_as(item, id, glow, LineStyle::Card, f, cx)
    }

    fn console_line_as(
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
            Value::Text(t) if rail && matches!(self.console.screen(), Screen::GameSettings(_)) => {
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
                None if *icon == "loader-circle" => super::loader::spinner(34. * u, f.still),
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

    // ---- Over the screen ----

    fn console_overlay_view(&mut self, f: Frame, cx: &mut Context<Self>) -> Option<AnyElement> {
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
                super::console::FolderFor::Prefix => {
                    self.tr("Choose a Wine prefix", "Wine prefix seç")
                }
                super::console::FolderFor::SteamLibrary => self.tr(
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

    fn console_keyboard(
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
            Some((super::console_tools::NeedsPassword::Wifi(_), _))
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
    fn console_launching(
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
                    .child(super::loader::spinner(34. * u, f.still))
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
}

/// Moves `at` towards `target`; `true` while it is not there yet.
fn ease_to(at: &mut f32, target: f32, ease: f32) -> bool {
    *at += (target - *at) * ease;
    if (target - *at).abs() < 0.5 {
        *at = target;
        return false;
    }
    true
}

/// The local time, "21:05".
pub(super) fn clock() -> String {
    // SAFETY: localtime_r fills the zeroed struct from a valid time.
    unsafe {
        let now = libc::time(std::ptr::null_mut());
        let mut tm: libc::tm = std::mem::zeroed();
        libc::localtime_r(&now, &mut tm);
        format!("{:02}:{:02}", tm.tm_hour, tm.tm_min)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn easing_arrives() {
        let mut at = 0.;
        let mut n = 0;
        while ease_to(&mut at, 300., 0.2) {
            n += 1;
            assert!(n < 100);
        }
        assert_eq!(at, 300.);
        assert!(
            !ease_to(&mut at, 0., 1.),
            "without motion it is there at once"
        );
        assert_eq!(at, 0.);
    }
}

/// How a settings screen is laid out in two columns.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Side {
    None,
    /// The categories themselves, at the left; the focused one's settings shown at the right.
    List,
    /// One category's settings at the right; the categories, still, at the left.
    Inside,
}

impl Library {
    pub(super) fn side_kind(&self) -> Side {
        match self.console.screen() {
            Screen::Settings | Screen::GameSettings(_) => Side::List,
            Screen::SettingsCat(_) | Screen::GameCat(..) => Side::Inside,
            _ => Side::None,
        }
    }

    /// Where the rows of a two-column settings screen begin (at 1080p).
    fn side_top(&self) -> Option<f32> {
        // The rows begin 12 points lower (see `console_body`).
        match self.console.screen() {
            Screen::Settings => Some(142.),
            Screen::GameSettings(_) => Some(234.),
            Screen::SettingsCat(_) => Some(249.),
            Screen::GameCat(..) => Some(324.),
            _ => None,
        }
    }

    /// The still parts of a two-column settings screen: its header, the categories at the
    /// left (inside one), or a look at the focused category (on the list).
    fn console_side(
        &mut self,
        item: &Option<Item>,
        f: Frame,
        cx: &mut Context<Self>,
    ) -> Option<Div> {
        let u = f.u;
        let side = self.side_kind();
        if side == Side::None {
            return None;
        }
        let screen = self.console.screen();
        let game = match &screen {
            Screen::GameSettings(id) | Screen::GameCat(id, _) => Some(id.clone()),
            _ => None,
        };
        let mut out = div().absolute().inset_0();
        // A game's settings: its cover, its name and what this is.
        if let Some(id) = &game {
            let name = self
                .library
                .get(id)
                .map(|g| g.name.to_uppercase())
                .unwrap_or_default();
            let art = self.console_art(&Art::Game(id.clone()), "", (48. * u, 72. * u, 8. * u), cx);
            out = out.child(
                div()
                    .absolute()
                    .left(px(f.margin))
                    .top(px(124. * u))
                    .flex()
                    .items_center()
                    .gap(px(18. * u))
                    .child(art)
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .child(
                                spaced(&name, 15. * u, 0.12)
                                    .text_size(px(15. * u))
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(cpal::muted()),
                            )
                            .child(
                                div()
                                    .text_size(px(34. * u))
                                    .font_weight(FontWeight::BOLD)
                                    .child(self.tr("Game settings", "Oyun ayarları")),
                            ),
                    ),
            );
        }
        let right = f.margin + 500. * u;
        let right_w = f.width - 500. * u;
        let head_top = if game.is_some() { 228. } else { 140. } * u;
        let head_size = if game.is_some() { 40. } else { 48. } * u;
        let panel_top = if game.is_some() { 232. } else { 140. } * u;
        // As tall as whole categories fit (none is cut at its bottom).
        let panel_h = {
            let room = (f.vh - 120. * u - panel_top).max(200. * u);
            let n = ((room - 24. * u) / (60. * u)).floor().max(1.);
            n * 60. * u + 24. * u
        };
        // A category's title, and under it what it is about.
        let head = |title: String, help: &'static str| {
            div()
                .flex()
                .flex_col()
                .gap(px(8. * u))
                .child(
                    div()
                        .text_size(px(head_size))
                        .line_height(relative(1.2))
                        .font_weight(FontWeight::BOLD)
                        .truncate()
                        .child(title),
                )
                .child(
                    div()
                        .text_size(px(22. * u))
                        .text_color(cpal::muted())
                        .truncate()
                        .child(help),
                )
        };
        // The categories' glass panel at the left.
        let panel = || {
            div()
                .absolute()
                .left(px(f.margin))
                .top(px(panel_top))
                .w(px(440. * u))
                .rounded(px(32. * u))
                .bg(cpal::glass())
                .border_1()
                .border_color(cpal::glass_line())
        };
        match side {
            Side::Inside => {
                if let Screen::SettingsCat(c) = &screen {
                    self.console_warm(*c, cx);
                }
                // The categories, the open one lit.
                let (cats, title, help) = match &screen {
                    Screen::SettingsCat(c) => (
                        self.setting_rows(),
                        self.app_cat_title(*c).1.to_string(),
                        self.app_cat_help(*c),
                    ),
                    Screen::GameCat(id, c) => (
                        self.game_setting_rows(id),
                        self.game_cat_title(*c).1.to_string(),
                        self.game_cat_help(*c),
                    ),
                    _ => (Vec::new(), String::new(), ""),
                };
                let open = Act::Screen(screen.clone());
                // The open one is always in sight.
                let at = cats
                    .iter()
                    .position(|r| r.items.first().is_some_and(|i| i.act == open))
                    .unwrap_or(0);
                let fits = ((panel_h - 28. * u) / (60. * u)).floor().max(1.) as usize;
                let shift = (at + 1).saturating_sub(fits) as f32 * 60. * u;
                let mut rail = div().mt(px(-shift)).flex().flex_col().gap(px(4. * u));
                for r in &cats {
                    let Some(i) = r.items.first() else { continue };
                    let (icon, value) = match &i.look {
                        Look::Line { icon, value, .. } => (*icon, value.clone()),
                        _ => ("circle", Value::None),
                    };
                    let on = i.act == open;
                    let badge = match value {
                        Value::Text(t) if game.is_some() && !t.is_empty() => Some(t),
                        _ => None,
                    };
                    rail = rail.child(
                        div()
                            .flex_none()
                            .h(px(56. * u))
                            .pl(px(18. * u))
                            .pr(px(14. * u))
                            .flex()
                            .items_center()
                            .gap(px(16. * u))
                            .rounded(px(18. * u))
                            .text_size(px(22. * u))
                            .font_weight(if on {
                                FontWeight::SEMIBOLD
                            } else {
                                FontWeight::MEDIUM
                            })
                            .text_color(if on { cpal::text() } else { cpal::text_soft() })
                            .when(on, |d| d.bg(cpal::glass_hi()))
                            .child(style::icon(
                                icon,
                                22. * u,
                                if on { cpal::text() } else { cpal::muted() },
                            ))
                            .child(div().flex_1().min_w_0().truncate().child(i.label.clone()))
                            .children(badge.map(|t| on_badge(t, false, u))),
                    );
                }
                out = out
                    .child(
                        panel()
                            .h(px(panel_h))
                            .overflow_hidden()
                            .p(px(14. * u))
                            .child(rail),
                    )
                    .child(
                        div()
                            .absolute()
                            .left(px(right))
                            .top(px(head_top))
                            .w(px(right_w))
                            .child(head(title, help)),
                    );
            }
            Side::List => {
                // The categories' panel; they are drawn in it as the screen's rows.
                out = out.child(panel().h(px(panel_h)));
                // What the focused category shows is read when it is not known yet.
                if let Some(Act::Screen(Screen::SettingsCat(c))) = item.as_ref().map(|i| &i.act) {
                    self.console_warm(*c, cx);
                }
                // A look at the focused category's settings.
                let peek = match item.as_ref().map(|i| &i.act) {
                    Some(Act::Screen(Screen::SettingsCat(c))) => Some((
                        self.app_cat_title(*c).1.to_string(),
                        self.app_cat_help(*c),
                        self.app_cat_rows(*c),
                    )),
                    Some(Act::Screen(Screen::GameCat(_, c))) => Some((
                        self.game_cat_title(*c).1.to_string(),
                        self.game_cat_help(*c),
                        self.game_cat_rows(*c),
                    )),
                    _ => None,
                };
                if let Some((title, help, rows)) = peek {
                    // The category as it is inside, still: the same groups at the same
                    // places, so going in changes nothing but the focus.
                    let open = match item.as_ref().map(|i| i.act.clone()) {
                        Some(a) => a,
                        None => Act::Nothing,
                    };
                    let rows_top = if game.is_some() { 336. } else { 261. } * u;
                    let bottom = f.vh - 120. * u;
                    let mut lines = div()
                        .absolute()
                        .left(px(right))
                        .top(px(rows_top))
                        .w(px(right_w))
                        .h(px((bottom - rows_top).max(0.)))
                        .overflow_hidden();
                    let mut y = 0.;
                    let line = |i: usize| rows.get(i).filter(|r| r.kind == Kind::Line);
                    let alone = |r: &Row| r.items.first().is_some_and(is_accent);
                    for (ix, r) in rows.iter().enumerate() {
                        if y > bottom - rows_top {
                            break;
                        }
                        let h = if r.kind == Kind::Line {
                            group_h(r, u)
                        } else {
                            f.row_height(r, self.console.cols)
                        };
                        let mut at = div().absolute().left_0().top(px(y)).w(px(right_w)).h(px(h));
                        let mut top = 0.;
                        if let Some(t) = &r.title {
                            at = at.child(
                                div()
                                    .absolute()
                                    .left(px(4. * u))
                                    .top(px(22. * u))
                                    .text_size(px(20. * u))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(cpal::muted())
                                    .child(t.clone()),
                            );
                            top = 64. * u;
                        }
                        let Some(i) = r.items.first() else { continue };
                        if r.kind == Kind::Line {
                            let first = ix == 0
                                || r.title.is_some()
                                || alone(r)
                                || line(ix - 1).is_none_or(alone);
                            let last = line(ix + 1).is_none_or(|n| n.title.is_some() || alone(n))
                                || alone(r);
                            let el = if is_accent(i) {
                                self.accent_card(i, 9000 + ix, 0., f, cx)
                            } else {
                                self.console_line_as(
                                    i,
                                    ("peek", ix),
                                    0.,
                                    LineStyle::Group(first, last),
                                    f,
                                    cx,
                                )
                            };
                            let lh = if is_accent(i) { 170. * u } else { h - top };
                            at = at.child(
                                div()
                                    .absolute()
                                    .left_0()
                                    .top(px(top))
                                    .w(px(right_w))
                                    .h(px(lh))
                                    .child(el),
                            );
                        } else {
                            let mut pills = div()
                                .absolute()
                                .left_0()
                                .top(px(top + 8. * u))
                                .flex()
                                .items_center()
                                .gap(px(12. * u));
                            for (c, p) in r.items.iter().enumerate() {
                                pills = pills.child(self.console_pill(
                                    p,
                                    ("peek-pill", ix, c),
                                    0.,
                                    f,
                                    cx,
                                ));
                            }
                            at = at.child(pills);
                        }
                        lines = lines.child(at);
                        y += h;
                    }
                    // A click on it opens the category; its lines do not answer here.
                    let go = open.clone();
                    lines = lines.child(
                        div()
                            .id("console-peek")
                            .absolute()
                            .inset_0()
                            .cursor_pointer()
                            .on_click(cx.listener(move |this, _, w, cx| {
                                this.console_do(go.clone(), w, cx)
                            })),
                    );
                    out = out
                        .child(
                            div()
                                .absolute()
                                .left(px(right))
                                .top(px(head_top))
                                .w(px(right_w))
                                .child(head(title, help)),
                        )
                        .child(lines);
                }
            }
            Side::None => {}
        }
        Some(out)
    }
}

/// How a line is drawn: a card of its own, one part of a group of lines (is it the first,
/// the last?), or a category in the left column of the settings.
#[derive(Clone, Copy, PartialEq)]
enum LineStyle {
    Card,
    Group(bool, bool),
    Rail,
}

/// How many settings are on, on a small label of the accent colour.
fn on_badge(text: String, focused: bool, u: f32) -> Div {
    div()
        .flex_none()
        .px(px(8. * u))
        .py(px(2. * u))
        .rounded_full()
        .bg(if focused {
            pal::accent()
        } else {
            pal::accent().opacity(0.35)
        })
        .text_size(px(14. * u))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(gpui::white())
        .child(text)
}

/// How many lines a row of buttons takes in `width` (their width is guessed from their words).
fn pill_lines(r: &Row, width: f32, u: f32) -> f32 {
    let mut lines = 1.;
    let mut x = 0.;
    for i in &r.items {
        let w = (i.label.chars().count() as f32 * 11.5 + 56. + 35.) * u;
        if x > 0. && x + w > width {
            lines += 1.;
            x = 0.;
        }
        x += w + 12. * u;
    }
    lines
}

/// How tall a line of a settings group is, with its group's title over it.
fn group_h(r: &Row, u: f32) -> f32 {
    let head = if r.title.is_some() { 64. } else { 0. };
    let body = match r.items.first() {
        Some(i) if is_accent(i) => 198.,
        // A bar under the writing.
        Some(i) if i.progress.is_some() => 112.,
        Some(i) if !i.sub.is_empty() => 96.,
        _ => 80.,
    };
    (head + body) * u
}

/// The line of the accent colour (a card of colours in the settings).
fn is_accent(i: &Item) -> bool {
    matches!(i.act, Act::Opt(super::console::Opt::Accent))
}

/// A row of the stores one is not logged in to.
fn is_login(row: &Row) -> bool {
    row.kind == Kind::Pills
        && !row.items.is_empty()
        && row.items.iter().all(|i| matches!(i.act, Act::Login(_)))
}

/// A row of a game's quick switches.
fn is_quick(row: &Row) -> bool {
    !row.items.is_empty()
        && row
            .items
            .iter()
            .all(|i| matches!(i.act, Act::Opt(super::console::Opt::Quick(_))))
}

/// Writing with room between its letters (small capitals over a section).
pub(super) fn spaced(text: &str, size: f32, share: f32) -> Div {
    let gap = size * share;
    let mut out = div().flex().items_center();
    for c in text.chars() {
        out = out.child(if c == ' ' {
            div().w(px(size * 0.28 + gap))
        } else {
            div().mr(px(gap)).child(c.to_string())
        });
    }
    out
}

/// A's sign with a ring that fills while it is held to be sure (green, as in the design).
fn hold_ring(glyph: Div, progress: f32, u: f32) -> Div {
    let ring = gpui::canvas(
        |_, _, _| (),
        move |bounds, _, window: &mut Window, _: &mut gpui::App| {
            let c = bounds.center();
            let at = |r: f32, turn: f32| {
                let a = (turn * 360. - 90.).to_radians();
                point(c.x + px(r * a.cos()), c.y + px(r * a.sin()))
            };
            let arc = |r: f32, width: f32, upto: f32, color: gpui::Hsla, window: &mut Window| {
                let mut p = gpui::PathBuilder::stroke(px(width));
                p.move_to(at(r, 0.));
                if upto >= 0.999 {
                    p.arc_to(point(px(r), px(r)), px(0.), false, true, at(r, 0.5));
                    p.arc_to(point(px(r), px(r)), px(0.), false, true, at(r, 0.));
                } else {
                    p.arc_to(point(px(r), px(r)), px(0.), upto > 0.5, true, at(r, upto));
                }
                if let Ok(path) = p.build() {
                    window.paint_path(path, color);
                }
            };
            arc(15.5 * u, u, 1., gpui::rgb(0x2e2e2e).into(), window);
            if progress > 0.01 {
                arc(
                    14. * u,
                    2. * u,
                    progress.min(1.),
                    gpui::rgb(0x63be38).into(),
                    window,
                );
            }
        },
    );
    div()
        .relative()
        .size(px(32. * u))
        .flex_none()
        .child(glyph)
        .child(ring.absolute().inset_0().size_full())
}

/// The day of the week, in the language's words.
fn weekday(tr: bool) -> &'static str {
    // SAFETY: localtime_r fills the zeroed struct from a valid time.
    let day = unsafe {
        let now = libc::time(std::ptr::null_mut());
        let mut tm: libc::tm = std::mem::zeroed();
        libc::localtime_r(&now, &mut tm);
        tm.tm_wday
    };
    let (en, tr_) = match day {
        0 => ("Sunday", "Pazar"),
        1 => ("Monday", "Pazartesi"),
        2 => ("Tuesday", "Salı"),
        3 => ("Wednesday", "Çarşamba"),
        4 => ("Thursday", "Perşembe"),
        5 => ("Friday", "Cuma"),
        _ => ("Saturday", "Cumartesi"),
    };
    if tr { tr_ } else { en }
}

/// Where the updates begin among the downloads' rows (Arkor's own line).
fn updates_start(rows: &[Row]) -> Option<usize> {
    rows.iter().position(|r| {
        r.kind == Kind::Line
            && r.items.first().is_some_and(|i| {
                i.label.starts_with("Arkor ")
                    && matches!(
                        i.act,
                        Act::CheckArkor | Act::AskArkor | Act::UpdateArkor | Act::Nothing
                    )
            })
    })
}

impl Library {
    /// How far A is held for `act` (0 when it is not).
    fn hold_progress(&self, act: &Act) -> f32 {
        match &self.console.hold {
            Some((a, at)) if a == act => at.elapsed().as_secs_f32() / Library::HOLD.as_secs_f32(),
            _ => 0.,
        }
    }

    /// The menu: the time, the computer's power as three large buttons, then its lines.
    fn menu_sheet(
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
                    let off = matches!(item.act, Act::AskPower(super::console::Power::Off));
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
    fn ask_dialog(
        &mut self,
        back: gpui::Stateful<Div>,
        rows: &[Row],
        col: usize,
        (question, yes): (&str, &Act),
        f: Frame,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        use super::console::Power;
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

    /// A line of the updates' panel: Arkor, or something that has an update.
    fn is_update_line(&self, r: &Row) -> bool {
        r.kind == Kind::Line
            && r.items.first().is_some_and(|i| {
                matches!(i.act, Act::Queue(_))
                    || (i.label.starts_with("Arkor ")
                        && matches!(
                            i.act,
                            Act::CheckArkor | Act::AskArkor | Act::UpdateArkor | Act::Nothing
                        ))
            })
    }

    /// The panel of updates: its title and how many are ready (its lines come over it).
    fn updates_panel(&self, waiting: usize, (y, h): (f32, f32), f: Frame) -> Div {
        let u = f.u;
        div()
            .absolute()
            .left(px(f.margin + f.width - 600. * u))
            .top(px(y))
            .w(px(600. * u))
            .h(px(h))
            .p(px(28. * u))
            .flex()
            .flex_col()
            .gap(px(18. * u))
            .rounded(px(32. * u))
            .bg(cpal::glass())
            .border_1()
            .border_color(cpal::glass_line())
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(12. * u))
                    .child(style::icon("circle-arrow-up", 26. * u, cpal::text()))
                    .child(
                        div()
                            .text_size(px(26. * u))
                            .font_weight(FontWeight::BOLD)
                            .child(self.tr("Updates", "Güncellemeler")),
                    ),
            )
            .child(
                div()
                    .text_size(px(19. * u))
                    .text_color(cpal::muted())
                    .child(match (waiting, self.global.language) {
                        (0, arkor_core::Language::Tr) => "Her şey güncel".to_string(),
                        (0, arkor_core::Language::En) => "Everything is up to date".to_string(),
                        (n, arkor_core::Language::Tr) => format!("{n} güncelleme hazır"),
                        (1, arkor_core::Language::En) => "1 update is ready".to_string(),
                        (n, arkor_core::Language::En) => format!("{n} updates are ready"),
                    }),
            )
    }

    /// One row of the downloads screen.
    #[allow(clippy::too_many_arguments)]
    fn download_row(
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
        let left_w = f.width - 628. * u;
        let (x, w) = if right {
            (f.margin + f.width - 600. * u, 600. * u)
        } else {
            (f.margin, left_w)
        };
        let mut top = 0.;
        if let Some(title) = row.title.as_ref().filter(|_| !self.is_update_line(row)) {
            out = out.child(
                div()
                    .absolute()
                    .left(px(x))
                    .top(px(32. * u))
                    .text_size(px(24. * u))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(title.clone()),
            );
            top = 76. * u;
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
        // The updates' panel: its lines, and its buttons.
        if right && self.is_update_line(row) {
            let item = &row.items[0];
            let line = self.update_line(item, ix, glows[0], f, cx);
            out = out.child(place(line, 0., x + 28. * u, w - 56. * u, 56. * u));
            if !last {
                out = out.child(
                    div()
                        .absolute()
                        .left(px(x + 28. * u))
                        .top(px(74. * u))
                        .w(px(w - 56. * u))
                        .h(px(1.))
                        .bg(cpal::glass_line()),
                );
            }
            return out;
        }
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
            return out.child(
                div()
                    .absolute()
                    .left(px(x + if right { 28. * u } else { 0. }))
                    .top(px(top))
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
        // What waits, one group; what is installed, a card each.
        let style_ = if matches!(item.act, Act::ToolMenu(_)) {
            LineStyle::Card
        } else {
            LineStyle::Group(first, last)
        };
        let line_h = if style_ == LineStyle::Card { 80. } else { 96. } * u;
        let line = self.console_line_as(item, ("line", ix), glows[0], style_, f, cx);
        out.child(place(line, top, x, w, line_h))
    }

    /// A line of the updates' panel: the name, and from which version to which.
    fn update_line(
        &self,
        item: &Item,
        ix: usize,
        glow: f32,
        f: Frame,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let u = f.u;
        let focused = glow > 0.5;
        let value = match &item.look {
            Look::Line {
                value: Value::Text(t) | Value::Choice(t),
                ..
            } => t.clone(),
            _ => String::new(),
        };
        let act = item.act.clone();
        div()
            .id(("console-update", ix))
            .size_full()
            .px(px(14. * u))
            .flex()
            .items_center()
            .justify_between()
            .gap(px(16. * u))
            .rounded(px(16. * u))
            .cursor_pointer()
            .when(focused, |d| d.bg(cpal::focus()))
            .when(!focused, |d| d.hover(|h| h.bg(cpal::glass())))
            .child(
                div()
                    .min_w_0()
                    .truncate()
                    .text_size(px(21. * u))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(if focused {
                        cpal::on_focus()
                    } else {
                        cpal::text()
                    })
                    .child(item.label.clone()),
            )
            .child(
                div()
                    .flex_none()
                    .text_size(px(18. * u))
                    .text_color(if focused {
                        cpal::on_focus().opacity(0.7)
                    } else {
                        cpal::text_soft()
                    })
                    .child(value),
            )
            .on_click(cx.listener(move |this, _, w, cx| {
                this.console_click(false, (ix, 0), act.clone(), w, cx)
            }))
            .into_any_element()
    }

    /// Something that is done downloading: a small card with its cover and when.
    fn done_chip(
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
    fn download_card(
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

impl Library {
    /// How tall a row is: the settings' lines are packed into groups.
    fn row_h(&self, r: &Row, f: Frame, cols: usize) -> f32 {
        let u = f.u;
        if self.console.screen() == Screen::Downloads {
            let head = if r.title.is_some() { 76. } else { 0. };
            let item = r.items.first();
            let card = item.is_some_and(|i| i.progress.is_some());
            return u * match r.kind {
                // The updates' lines and buttons, in their panel.
                _ if self.is_update_line(r) => 93.,
                Kind::Pills if r.items.iter().any(|i| matches!(i.look, Look::Line { .. })) => {
                    head + 72.
                }
                Kind::Pills => 56.,
                Kind::Line if card => head + 292.,
                Kind::Line if item.is_some_and(|i| matches!(i.act, Act::ToolMenu(_))) => head + 92.,
                _ => head + 96.,
            };
        }
        match self.side_kind() {
            Side::List if r.kind == Kind::Line => 60. * u,
            Side::Inside if r.kind == Kind::Line => group_h(r, u),
            // Buttons in the right column go on to a second line when they do not fit.
            Side::Inside if r.kind == Kind::Pills => {
                let lines = pill_lines(r, f.width - 500. * u, u);
                f.row_height(r, cols) + (lines - 1.) * 76. * u
            }
            _ => f.row_height(r, cols),
        }
    }

    /// The accent colour as a card of colours: left and right (or a click) choose.
    fn accent_card(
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
            let pick = Act::Pick(super::console::Opt::Accent, format!("{c:06x}"));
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
    fn toolbar_screen(&self) -> bool {
        matches!(self.console.screen(), Screen::Library | Screen::Stores)
    }

    /// A button at the right of a toolbar (sorting, adding, only what is installed).
    fn toolbar_button(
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

    /// The stores one is not logged in to: one note, and the way to log in to each.
    fn login_notice(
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
                    .child(super::shops_page::shop_mark(shop, 50. * u))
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

    /// A game's page in the glass look: its buttons under its large title.
    pub(super) fn game_glass(&self) -> bool {
        matches!(self.console.screen(), Screen::Game(_))
    }

    /// What a game is, in a word on a small white label: its store, or the system.
    pub(super) fn store_badge(&self, g: &arkor_core::library::LibraryGame) -> String {
        use arkor_core::library::GameKind;
        match (&g.kind, self.entry_shop(g)) {
            (GameKind::Steam { .. }, _) => "STEAM".into(),
            (_, Some((Shop::Epic, _))) => "EPIC".into(),
            (_, Some((Shop::Gog, _))) => "GOG".into(),
            (_, Some((Shop::Amazon, _))) => "AMAZON".into(),
            (_, Some((Shop::Steam, _))) => "STEAM".into(),
            (GameKind::Windows, _) => "WINDOWS".into(),
            (GameKind::Linux, _) => "LINUX".into(),
            (GameKind::Emulated { system, .. }, _) => system.to_uppercase(),
            _ => self.kind_label(g).to_uppercase(),
        }
    }

    fn badge(&self, text: String, f: Frame) -> Div {
        let u = f.u;
        div()
            .flex_none()
            .px(px(10. * u))
            .py(px(4. * u))
            .rounded(px(8. * u))
            .bg(cpal::focus())
            .text_size(px(14. * u))
            .font_weight(FontWeight::BOLD)
            .text_color(cpal::on_focus())
            .child(text)
    }

    /// How long a game was played, when last, how big it is: (icon, words).
    fn hero_meta(&self, id: &str) -> Vec<(&'static str, String)> {
        let Some(g) = self.library.get(id) else {
            return Vec::new();
        };
        let gid = g.game_id();
        let (played, last) = self.playtime(&gid);
        let mut out = Vec::new();
        if played > 0 {
            let hours = played / 3600;
            let text = if hours > 0 {
                format!("{hours} {}", self.tr("h played", "sa oynandı"))
            } else {
                format!(
                    "{} {}",
                    (played / 60).max(1),
                    self.tr("min played", "dk oynandı")
                )
            };
            out.push(("clock", text));
        }
        if self.running.contains_key(&gid.to_string()) {
            out.push(("circle-play", self.tr("Running", "Çalışıyor").into()));
        } else if let Some(last) = last {
            out.push((
                "rotate-ccw",
                super::game_page::ago(
                    arkor_core::stats::now().saturating_sub(last),
                    self.global.language,
                ),
            ));
        }
        if let Some(bytes) = self.game_size(g) {
            out.push(("hard-drive", arkor_launch::progress::human_bytes(bytes)));
        }
        out
    }

    /// The glass home's and a game page's large part: the game's name and what it is.
    fn hero(&self, f: Frame) -> Option<Div> {
        let u = f.u;
        let (g, home) = match self.console.screen() {
            Screen::Home => (self.home_pick()?, true),
            Screen::Game(id) => (self.library.get(&id)?, false),
            _ => return None,
        };
        let mut out = div().absolute().inset_0();
        let style = if home { Some(self.home_style()) } else { None };
        // Larger covers push what is under the rail down.
        let grew = 192. * (f.scale - 1.);
        // The home: under the rail, the name of the game it rests on.
        if style == Some(HomeStyle::Rail) {
            out = out.child(
                div()
                    .absolute()
                    .left(px(f.margin))
                    .top(px((390. + grew) * u))
                    .flex()
                    .items_center()
                    .gap(px(12. * u))
                    .child(self.badge(self.store_badge(g), f))
                    .child(
                        div()
                            .text_size(px(24. * u))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(g.name.clone()),
                    ),
            );
        }
        // Over the name: "continue playing", or the store and Proton on a game's page.
        let over: Option<AnyElement> = if home {
            self.console_recent()
                .first()
                .is_some_and(|r| r.id == g.id)
                .then(|| {
                    spaced(
                        self.tr("CONTINUE PLAYING", "OYNAMAYA DEVAM ET"),
                        16. * u,
                        0.14,
                    )
                    .text_size(px(16. * u))
                    .font_weight(FontWeight::BOLD)
                    .text_color(cpal::text_soft())
                    .into_any_element()
                })
        } else {
            use arkor_core::library::GameKind;
            let proton = matches!(
                g.kind,
                GameKind::Windows | GameKind::Epic { .. } | GameKind::Amazon { .. }
            ) && self.entry().is_some_and(|e| e.id == g.id);
            let what = proton.then(|| {
                let p = super::console::Opt::Game(super::console_settings::GameOpt::Proton);
                match self.opt_value(&p) {
                    Value::Choice(t) | Value::Text(t) => format!("Proton · {t}"),
                    _ => "Proton".into(),
                }
            });
            Some(
                div()
                    .flex()
                    .items_center()
                    .gap(px(12. * u))
                    .child(self.badge(self.store_badge(g), f))
                    .children(what.map(|w| {
                        div()
                            .text_size(px(20. * u))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(cpal::text_soft())
                            .child(w)
                    }))
                    .into_any_element(),
            )
        };
        let long = g.name.chars().count() > 22;
        // The size of the name, and whether it is kept to one line (the small headers).
        let (title, one_line) = match style {
            Some(HomeStyle::Compact | HomeStyle::Minimal) => (56., true),
            Some(HomeStyle::Grid) => (64., true),
            Some(HomeStyle::Spotlight) => (if long { 56. } else { 80. }, false),
            _ => (if long { 72. } else { 104. }, false),
        };
        let mut meta = div().flex().items_center().gap(px(22. * u));
        for (icon, text) in self.hero_meta(&g.id) {
            meta = meta.child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8. * u))
                    .child(style::icon(icon, 20. * u, cpal::text_soft()))
                    .child(text),
            );
        }
        // The block grows upwards from where its buttons are.
        let (top, bottom) = match style {
            Some(HomeStyle::Rail) => (430. + grew, 764. + grew),
            Some(HomeStyle::Cinema) => (120., 470.),
            Some(HomeStyle::Compact | HomeStyle::Grid | HomeStyle::Minimal) => (100., 276.),
            // In the spotlight's card, over its buttons.
            Some(HomeStyle::Spotlight) => (160., 800.),
            None => (120., 598.),
        };
        let left = if style == Some(HomeStyle::Spotlight) {
            SIDE_W + 64. + 48.
        } else {
            f.margin / u
        };
        let block = div()
            .absolute()
            .left(px(left * u))
            .top(px(top * u))
            .w(px((1040. * u)
                .min(f.width)
                .min(if style == Some(HomeStyle::Spotlight) {
                    spot_card_w(f.vw, u) - 96. * u
                } else {
                    f.width
                })))
            .h(px((bottom - top) * u))
            .flex()
            .flex_col()
            .justify_end()
            .gap(px(16. * u))
            .children(over)
            .child(
                div()
                    .text_size(px(title * u))
                    .line_height(relative(1.2))
                    .font_weight(FontWeight::EXTRA_BOLD)
                    .text_color(cpal::text())
                    .map(|d| {
                        if one_line {
                            d.truncate()
                        } else {
                            d.line_clamp(2)
                        }
                    })
                    .child(g.name.clone()),
            )
            .child(
                meta.text_size(px(22. * u))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(cpal::text_soft()),
            );
        if style == Some(HomeStyle::Spotlight) {
            out = out.child(self.spotlight_card(f));
        }
        Some(out.child(block))
    }

    /// The spotlight home's card: the game's picture in a large frame lit by the focus
    /// colour; its name and buttons lie on it.
    fn spotlight_card(&self, f: Frame) -> Div {
        let u = f.u;
        let ring = self.console_focus_color();
        let radius = f.corners * u;
        let room = gpui::Hsla::from(gpui::rgb(0x05080d));
        div()
            .absolute()
            .left(px(f.margin))
            .top(px(128. * u))
            .w(px(spot_card_w(f.vw, u)))
            .h(px(820. * u))
            .rounded(px(radius))
            .bg(room)
            .border(px(4. * u))
            .border_color(ring)
            .shadow(vec![BoxShadow {
                color: ring.opacity(0.25),
                offset: point(px(0.), px(0.)),
                blur_radius: px(48. * u),
                spread_radius: px(0.),
                inset: false,
            }])
            .overflow_hidden()
            .children(self.console.card.as_ref().map(|b| {
                div()
                    .absolute()
                    .inset_0()
                    .child(cover_art::backdrop(b.path.clone(), b.size, radius).size_full())
            }))
            .child(
                div()
                    .absolute()
                    .left_0()
                    .right_0()
                    .bottom_0()
                    .h(px(560. * u))
                    .bg(linear_gradient(
                        180.,
                        linear_color_stop(room.opacity(0.), 0.),
                        linear_color_stop(room.opacity(0.95), 1.),
                    )),
            )
    }

    /// One cover of the glass home's rail; `big` is how far it has grown (the game the
    /// home is about is larger), `glow` how much of the focus ring it has.
    fn rail_tile(
        &mut self,
        item: &Item,
        (row, col): (usize, usize),
        (x, y): (f32, f32),
        (big, glow): (f32, f32),
        f: Frame,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let u = f.u;
        let (w, h) = f.shelf_tile();
        let (cw, ch) = (w + 32. * u * big, h + 48. * u * big);
        let pad = 8. * u * big;
        // The theme's corners (14 is the design's 21.3 on the rail's covers).
        let radius = (f.corners * 1.524 + 2.67 * big) * u;
        let focused = glow > 0.5;
        let picture = match &item.look {
            Look::Cover(art) => self.console_art(art, &item.label, (cw, ch, radius), cx),
            // The way to every game: a glass tile with its sign.
            Look::Pill { icon, .. } => div()
                .w(px(cw))
                .h(px(ch))
                .rounded(px(26.67 * u))
                .flex()
                .items_center()
                .justify_center()
                .map(|d| {
                    if focused {
                        d.bg(cpal::focus())
                    } else {
                        d.bg(cpal::glass_hi())
                            .border_1()
                            .border_color(cpal::glass_line())
                    }
                })
                .child(style::icon(
                    icon,
                    48. * u,
                    if focused {
                        cpal::on_focus()
                    } else {
                        cpal::text()
                    },
                ))
                .into_any_element(),
            _ => div().into_any_element(),
        };
        let ring = self.console_focus_color();
        let act = item.act.clone();
        div()
            .id(("console-rail", row * 1000 + col))
            .absolute()
            .left(px(x))
            .top(px(y))
            .w(px(cw + pad * 2.))
            .h(px(ch + pad * 2.))
            .cursor_pointer()
            .when(glow > 0.01, |d| {
                d.child(
                    div()
                        .absolute()
                        .inset_0()
                        .rounded(px(32. * u))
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
            .child(
                div()
                    .absolute()
                    .left(px(pad))
                    .top(px(pad))
                    .child(picture)
                    .children(item.mark.map(|icon| {
                        div()
                            .absolute()
                            .top(px(8. * u))
                            .left(px(8. * u))
                            .size(px(30. * u))
                            .rounded_full()
                            .bg(cpal::glass_dark())
                            .border_1()
                            .border_color(cpal::glass_line())
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(style::icon(icon, 16. * u, pal::success()))
                    })),
            )
            .on_click(cx.listener(move |this, _, w, cx| {
                this.console.pad = false;
                this.console.focus_mut().set(row, col);
                this.console_do(act.clone(), w, cx);
            }))
            .into_any_element()
    }

    /// A game's quick switches: a line, their name, and small buttons that show whether
    /// each is on.
    fn quick_chips(
        &self,
        row: &Row,
        ix: usize,
        glows: &[f32],
        f: Frame,
        cx: &mut Context<Self>,
    ) -> Div {
        let u = f.u;
        let mut chips = div().flex().items_center().gap(px(10. * u));
        for (col, item) in row.items.iter().enumerate() {
            let (icon, on) = match &item.look {
                Look::Pill { icon, on, .. } => (*icon, *on),
                _ => ("circle", false),
            };
            let focused = glows[col] > 0.5;
            let color = if focused {
                cpal::on_focus()
            } else if on {
                cpal::text()
            } else {
                cpal::text_soft()
            };
            let act = item.act.clone();
            chips = chips.child(
                div()
                    .id(("console-quick", ix * 1000 + col))
                    .h(px(44. * u))
                    .pl(px(14. * u))
                    .pr(px(16. * u))
                    .flex()
                    .items_center()
                    .gap(px(8. * u))
                    .rounded_full()
                    .cursor_pointer()
                    .text_size(px(18. * u))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(color)
                    .map(|d| {
                        if focused {
                            d.bg(cpal::focus())
                        } else if on {
                            d.bg(pal::accent().opacity(0.3))
                                .border_1()
                                .border_color(pal::accent())
                        } else {
                            d.bg(cpal::glass()).hover(|h| h.bg(cpal::glass_hi()))
                        }
                    })
                    .child(style::icon(icon, 18. * u, color))
                    .child(item.label.clone())
                    .child(div().size(px(7. * u)).rounded_full().bg(if on {
                        gpui::rgb(0x34d399).into()
                    } else if focused {
                        cpal::on_focus().opacity(0.3)
                    } else {
                        cpal::text().opacity(0.3)
                    }))
                    .on_click(cx.listener(move |this, _, w, cx| {
                        this.console_click(false, (ix, col), act.clone(), w, cx)
                    })),
            );
        }
        div()
            .absolute()
            .left(px(f.margin))
            .top_0()
            .flex()
            .flex_col()
            .gap(px(16. * u))
            .child(div().w(px(760. * u)).h(px(1.)).bg(cpal::glass_line()))
            .child(
                spaced(
                    &row.title.clone().unwrap_or_default().to_uppercase(),
                    15. * u,
                    0.12,
                )
                .text_size(px(15. * u))
                .font_weight(FontWeight::BOLD)
                .text_color(cpal::muted()),
            )
            .child(chips)
    }
}

impl Library {
    /// The console theme in use.
    pub(super) fn console_theme(&self) -> arkor_core::profile::ConsoleTheme {
        self.global.console_theme.clone().unwrap_or_default()
    }

    /// The colour of what is focused in console mode.
    pub(super) fn console_focus_color(&self) -> gpui::Hsla {
        match self.console_theme().focus {
            Some(c) => gpui::rgb(c).into(),
            // The glass look: what has the focus is white unless the theme names a colour.
            None => cpal::focus(),
        }
    }
}

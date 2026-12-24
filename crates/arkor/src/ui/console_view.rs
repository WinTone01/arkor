//! How console mode looks. Sizes are in units of a 1080-line screen (`u`), so it fills a
//! television and a small window alike.

mod chrome;
mod downloads;
mod lines;
mod login;
mod overlay;
mod quick;
mod side;
mod spotlight;
mod tiles;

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
            margin: 96. * u,
            width: vw - 192. * u,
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
            let left = (96. + 1130. + 40.) * u;
            Frame {
                margin: left,
                width: (vw - left - 96. * u).max(200. * u),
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
        let logo = 48. * u;
        let intro =
            self.render_console_intro((vw, vh), (f.margin + logo / 2., self.logo_y(u), logo), cx);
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
            .children(self.idle_view(vw, vh, u, f.margin))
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
        // The rows begin a little higher than they show: what glows is not cut off.
        let above = 44. * u;
        let view_h = (f.vh - top - 78. * u).max(100.);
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
        for (ix, r) in rows.iter().enumerate() {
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
        let total = y + 20. * u;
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
            .h(px(view_h + above + 78. * u))
            .overflow_hidden();
        for (ix, r) in rows.iter().enumerate() {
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
            let right = false;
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
        let (line_x, line_w) = (f.margin, if side == Side::None { (1240. * u).min(f.width) } else { f.width });
        // A group's title over its lines.
        if side != Side::None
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
                        144. * u
                    } else if side == Side::None {
                        f.margin
                    } else {
                        line_x
                    }))
                    .top(px(top + 8. * u))
                    .when(side != Side::None, |d| {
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
                        Side::None => (LineStyle::Card, h - top - 12. * u),
                        _ => (LineStyle::Group(first, last), h - top),
                    };
                    let line = if side != Side::None && is_accent(item) {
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
                            .h(px(if is_accent(item) && side != Side::None {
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

/// `name` with places to break a line after `-`, `_` and `.` (file names have no spaces).
fn breakable(name: &str) -> String {
    let mut out = String::with_capacity(name.len() + 8);
    for c in name.chars() {
        out.push(c);
        if matches!(c, '-' | '_' | '.') {
            out.push('\u{200B}');
        }
    }
    out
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
    /// Lines in groups under their titles, nothing more (the Downloads screen).
    Flat,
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

impl Library {
    /// How tall a row is: the settings' lines are packed into groups.
    fn row_h(&self, r: &Row, f: Frame, cols: usize) -> f32 {
        let u = f.u;
        // The Downloads screen's tabs, a little apart from what is under them.
        if r.kind == Kind::Pills && r.items.iter().any(|i| matches!(i.act, Act::DlView(_))) {
            return 100. * u;
        }
        // Something downloading: a large card with its cover.
        if self.console.screen() == Screen::Downloads
            && r.kind == Kind::Line
            && r.items.first().is_some_and(|i| i.progress.is_some())
        {
            return (if r.title.is_some() { 64. } else { 0. } + 292.) * u;
        }
        // What is done: small cards side by side, under their title.
        if self.console.screen() == Screen::Downloads
            && r.kind == Kind::Pills
            && r.items.iter().any(|i| matches!(i.look, Look::Line { .. }))
        {
            return (if r.title.is_some() { 64. } else { 0. } + 88.) * u;
        }
        match self.side_kind() {
            Side::List | Side::Inside | Side::Flat if r.kind == Kind::Line => group_h(r, u),
            // Buttons go on to a second line when they do not fit.
            Side::List | Side::Inside | Side::Flat if r.kind == Kind::Pills => {
                let lines = pill_lines(r, f.width, u);
                f.row_height(r, cols) + (lines - 1.) * 76. * u
            }
            _ => f.row_height(r, cols),
        }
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


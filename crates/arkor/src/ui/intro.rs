//! Desktop opening. The user's covers fan out on both sides of the mark, then
//! settle into the measured library grid as the mark docks in the sidebar.
//!
//! All motion follows a clock that never advances more than a thirtieth of a second per
//! frame, so a slow frame delays the animation instead of making it jump. A click or a key
//! skips to the end; with "reduce motion" the page only fades in.

pub(crate) mod layout;
use layout::Layout;

use std::cell::RefCell;
use std::collections::HashMap;
use std::f32::consts::{PI, TAU};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

use gpui::{
    AnyElement, Bounds, ContentMask, Context, Div, FontWeight, Hsla, PathBuilder, Pixels, Window,
    canvas, div, fill, point, prelude::*, px, size,
};

use super::backdrop::{glow, rnd};
use super::style::{self, pal};
use super::{Library, cover_art};

/// At most four covers on either side of the mark.
const MAX_CARDS: usize = 8;
/// The stage is on screen at least this long (seconds).
const STAGE: f32 = 2.35;
/// And at most this long, even if a cover does not load.
const STAGE_MAX: f32 = 6.0;
/// From the first cover taking off to everything being in place.
const REVEAL: f32 = 1.35;
/// Size of the mark on the stage.
const MARK: f32 = 176.;

/// Where things of the page are, measured while it is laid out.
#[derive(Default)]
struct Places {
    /// Game id → its cover and the area it is visible in.
    covers: HashMap<String, (Bounds<Pixels>, Bounds<Pixels>)>,
    logo: Option<Bounds<Pixels>>,
}

pub(super) struct Intro {
    layout: Layout,
    clock: f32,
    last: Option<Instant>,
    /// Clock value at which the covers took off.
    reveal: Option<f32>,
    /// The loading bar as drawn (0..1).
    bar: f32,
    cards: Vec<(String, PathBuf)>,
    places: Rc<RefCell<Places>>,
    /// Only a fade, no animation.
    plain: bool,
}

// ---- Curves ----

fn clamp01(x: f32) -> f32 {
    x.clamp(0., 1.)
}
/// Progress of something that starts at `from` and takes `secs`.
fn span(t: f32, from: f32, secs: f32) -> f32 {
    clamp01((t - from) / secs)
}
fn lerp(a: f32, b: f32, k: f32) -> f32 {
    a + (b - a) * k
}
fn out_cubic(x: f32) -> f32 {
    1. - (1. - x).powi(3)
}
fn out_expo(x: f32) -> f32 {
    if x >= 1. { 1. } else { 1. - (-9. * x).exp2() }
}
fn in_out(x: f32) -> f32 {
    // Quintic: leaves and lands without a jerk.
    x * x * x * (x * (x * 6. - 15.) + 10.)
}
/// Overshoots a little and settles on 1.
fn out_back(x: f32) -> f32 {
    let c = 1.6;
    1. + (c + 1.) * (x - 1.).powi(3) + c * (x - 1.).powi(2)
}

/// A card on the stage: centre, size and depth (-1 far … 1 near).
#[derive(Clone, Copy, Debug, PartialEq)]
struct Pose {
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    depth: f32,
}

/// Preserve reading order so cards headed for a row of the grid do not cross.
/// The innermost pair faces the viewer. The outer pairs recede toward the horizon.
fn wing(i: usize, n: usize) -> (f32, f32) {
    let split = n.div_ceil(2);
    if i < split {
        (-1., (split - 1 - i) as f32)
    } else {
        (1., (i - split) as f32)
    }
}

fn card_start(rank: f32) -> f32 {
    0.52 + rank * 0.105
}

fn pose(i: usize, n: usize, t: f32, w: f32, h: f32) -> Pose {
    let (side, rank) = wing(i, n);
    let start = card_start(rank);
    let enter = out_cubic(span(t, start, 1.02));
    let open = in_out(span(t, start, 0.82));
    let u = (w / 1200.).min(h / 700.).min(1.65);
    let depth = 0.74 - rank * 0.5;
    let drift = (t * 1.7 - rank * 0.58).sin();
    let height = u * (302. - rank * 44.) * lerp(0.24, 1., enter);
    let width = height / 1.5 * lerp(0.14, 1. - 0.075 * rank, open);
    let spacing = 254. + rank * (116. - 11. * rank);
    let offset = lerp(96., spacing + 3. * drift, enter);
    Pose {
        x: w * 0.5 + side * offset * u,
        y: h * 0.5 + u * (50. * (1. - enter) - 7. * rank + drift * 4.),
        w: width,
        h: height,
        depth,
    }
}

/// Between the stage and the cover's place (centre, size), along a lifted arc.
fn flight(from: Pose, to: Pose, k: f32) -> Pose {
    let lift = (PI * k).sin() * 46.;
    Pose {
        x: lerp(from.x, to.x, k),
        y: lerp(from.y, to.y, k) - lift,
        w: lerp(from.w, to.w, k),
        h: lerp(from.h, to.h, k),
        depth: lerp(from.depth, 1., k),
    }
}

fn lerp_bounds(a: Bounds<Pixels>, b: Bounds<Pixels>, k: f32) -> Bounds<Pixels> {
    let mix = |a: Pixels, b: Pixels| px(lerp(a.into(), b.into(), k));
    Bounds::new(
        point(mix(a.origin.x, b.origin.x), mix(a.origin.y, b.origin.y)),
        size(
            mix(a.size.width, b.size.width),
            mix(a.size.height, b.size.height),
        ),
    )
}

/// How far the page under the stage has come in.
#[derive(Clone, Copy)]
pub(super) struct PageIn {
    pub(super) sidebar: f32,
    pub(super) panel: f32,
}

impl Library {
    /// Plays the animation in the first window of this run; later windows just open.
    pub(super) fn start_intro(&mut self) {
        static PLAYED: AtomicBool = AtomicBool::new(false);
        if PLAYED.swap(true, Ordering::Relaxed) {
            return;
        }
        self.begin_intro(Layout::Wings);
    }

    pub(super) fn begin_intro(&mut self, layout: Layout) {
        let cards: Vec<_> = self
            .visible
            .iter()
            .filter_map(|&ix| {
                let id = self.games.get(ix)?.id.id.clone();
                let path = self.covers.get(&id)?.clone()?;
                Some((id, path))
            })
            .take(MAX_CARDS)
            .collect();
        for (_, path) in &cards {
            cover_art::ready(path);
        }
        self.intro = Some(Intro {
            layout,
            clock: 0.,
            last: None,
            reveal: None,
            bar: 0.,
            cards,
            places: Rc::default(),
            plain: self.global.appearance.reduce_motion,
        });
    }

    /// Covers and backgrounds may move.
    pub(super) fn moving(&self) -> bool {
        // The opening shows the first frames; they start moving once in place.
        !self.global.appearance.reduce_motion && self.intro.is_none()
    }

    /// The animation is drawing this game's cover, so the library leaves its place empty.
    pub(super) fn intro_carries(&self, id: &str) -> bool {
        self.intro
            .as_ref()
            .is_some_and(|i| !i.plain && i.cards.iter().any(|(c, _)| c == id))
    }

    /// Tells the animation where this game's cover belongs.
    pub(super) fn intro_slot(
        &self,
        id: &str,
    ) -> Option<impl Fn(Bounds<Pixels>, Bounds<Pixels>) + 'static> {
        if !self.intro_carries(id) {
            return None;
        }
        let places = self.intro.as_ref()?.places.clone();
        let id = id.to_string();
        Some(move |bounds, visible| {
            places
                .borrow_mut()
                .covers
                .insert(id.clone(), (bounds, visible));
        })
    }

    /// The sidebar's logo; while the animation plays it only marks the place.
    pub(super) fn sidebar_logo(&self) -> AnyElement {
        let Some(intro) = self.intro.as_ref().filter(|i| !i.plain) else {
            return style::logo(32.).into_any_element();
        };
        let places = intro.places.clone();
        canvas(
            move |bounds, _, _| places.borrow_mut().logo = Some(bounds),
            |_, _, _, _| (),
        )
        .size(px(32.))
        .flex_none()
        .into_any_element()
    }

    pub(super) fn skip_intro(&mut self, cx: &mut Context<Self>) {
        if let Some(intro) = &mut self.intro
            && intro.reveal.is_none()
        {
            intro.reveal = Some(intro.clock);
            cx.notify();
        }
    }

    /// Advances the animation; `None` when it is over. Call before drawing the page.
    pub(super) fn step_intro(&mut self, window: &mut Window) -> Option<PageIn> {
        let intro = self.intro.as_mut()?;
        let now = Instant::now();
        let dt = intro
            .last
            .map_or(0., |l| (now - l).as_secs_f32())
            .min(1. / 30.);
        intro.last = Some(now);
        intro.clock += dt;
        window.request_animation_frame();

        let total = intro.cards.len();
        let ready = intro
            .cards
            .iter()
            .filter(|(_, p)| cover_art::ready(p))
            .count();
        let goal = if total == 0 {
            1.
        } else {
            0.15 + 0.85 * ready as f32 / total as f32
        };
        // Glides to the real progress whatever the frame rate, never back.
        let goal = goal.max(intro.bar);
        intro.bar += (goal - intro.bar) * (1. - (-dt * 4.2).exp());
        if intro.bar > 0.992 {
            intro.bar = 1.;
        }
        let t = intro.clock;
        if intro.reveal.is_none()
            && (intro.plain || (t >= STAGE && intro.bar >= 1.) || t >= STAGE_MAX)
        {
            intro.reveal = Some(t);
        }
        let Some(start) = intro.reveal else {
            // Faintly drawn under the opaque stage: text and icons are then ready.
            return Some(PageIn {
                sidebar: 0.,
                panel: 0.,
            });
        };
        let r = t - start;
        if r >= if intro.plain { 0.3 } else { REVEAL } {
            self.intro = None;
            return None;
        }
        Some(if intro.plain {
            let k = out_cubic(span(r, 0., 0.3));
            PageIn {
                sidebar: k,
                panel: k,
            }
        } else {
            PageIn {
                sidebar: out_expo(span(r, 0.19, 0.55)),
                panel: out_expo(span(r, 0.35, 0.72)),
            }
        })
    }

    /// The stage over the page.
    pub(super) fn render_intro(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let intro = self.intro.as_ref().filter(|i| !i.plain)?;
        let view = window.viewport_size();
        let (w, h) = (f32::from(view.width), f32::from(view.height));
        let t = intro.clock;
        let r = intro.reveal.map_or(0., |s| t - s);
        let leaving = intro.reveal.is_some();
        // The stage goes while the covers are in the air.
        let stage = if leaving {
            1. - in_out(span(r, 0.36, 0.62))
        } else {
            1.
        };
        // What is only on the stage leaves faster.
        let words = if leaving {
            1. - out_cubic(span(r, 0., 0.3))
        } else {
            1.
        };
        let origin = intro.layout.centre(w, h, t);
        let (cx0, cy0) = origin;

        let mut root = div()
            .id("intro")
            .absolute()
            .inset_0()
            .overflow_hidden()
            .on_mouse_down(
                gpui::MouseButton::Left,
                cx.listener(|this, _, _, cx| this.skip_intro(cx)),
            )
            // Once the covers fly, clicks already belong to the page.
            .when(!leaving, |d| d.occlude())
            .child(
                div()
                    .absolute()
                    .inset_0()
                    .opacity(stage)
                    .bg(pal::bg())
                    .child(stage_light(t, w, h, origin))
                    .child(dust(t, r, w, h, origin)),
            );

        // Paint nearer covers over the inner edges of the receding ones.
        let n = intro.cards.len();
        let mut poses: Vec<_> = (0..n)
            .map(|i| {
                let (p, seen) = intro.layout.card(i, n, t, w, h);
                (i, p, seen)
            })
            .collect();
        poses.sort_by(|a, b| a.1.depth.total_cmp(&b.1.depth));
        for (i, from, seen) in poses {
            let (id, path) = intro.cards[i].clone();
            let k = if leaving {
                in_out(span(r, intro.layout.departure(i, n), 0.94))
            } else {
                0.
            };
            root = root.child(card_layer(
                id,
                path,
                intro.places.clone(),
                from,
                k,
                seen,
                (w, h),
            ));
        }
        if intro.layout == Layout::Panorama {
            root = root.child(
                div()
                    .absolute()
                    .inset_0()
                    .bg(pal::bg().opacity(0.44 * stage)),
            );
        }
        root = root
            .child(ignition(t, cx0, cy0).opacity(words))
            .child(self.mark(intro, t, r, cx0, cy0))
            .child(wordmark(t, r, cx0, cy0).opacity(words))
            .child(self.intro_loading(intro, t, h).opacity(words));
        Some(root.into_any_element())
    }

    /// The mark: drawn by two beams, then on its way to the sidebar, where it becomes the
    /// logo's tile.
    fn mark(&self, intro: &Intro, t: f32, r: f32, cx0: f32, cy0: f32) -> AnyElement {
        let draw = in_out(span(t, 0.08, 0.62));
        let core = out_back(span(t, 0.52, 0.45));
        // A slow breath once lit.
        let breath = 1. + 0.012 * (t * 2.2).sin() * span(t, 1., 0.6);
        let (mut x, mut y, mut s, mut tile) = (cx0, cy0 - MARK * 0.12, MARK * breath, 0.);
        if intro.reveal.is_some() {
            let k = in_out(span(r, 0., 0.74));
            match intro.places.borrow().logo {
                Some(place) => {
                    x = lerp(x, place.center().x.into(), k);
                    y = lerp(y, place.center().y.into(), k) - (PI * k).sin() * 30.;
                    // The mark fills 74 % of the finished tile.
                    s = lerp(s, f32::from(place.size.width) * 0.74, k);
                    tile = in_out(span(r, 0.18, 0.5));
                }
                // No sidebar (big screen): it just goes.
                None => {
                    s *= 1. + k * 0.4;
                    tile = -1.;
                }
            }
        }
        let gone = if tile < 0. {
            1. - out_cubic(span(r, 0., 0.4))
        } else {
            1.
        };
        let tile = tile.max(0.);
        let light = pal::accent_light();
        let top = gpui::white().opacity(gone);
        // On the tile the mark is plain white.
        let foot = Hsla {
            h: light.h,
            s: light.s * (1. - tile),
            l: lerp(light.l, 1., tile),
            a: gone,
        };
        let side = s / 0.74;
        let (left, up) = (x - s / 2., y - s / 2.);
        div()
            .absolute()
            .inset_0()
            .when(tile > 0., |d| {
                d.child(
                    div()
                        .absolute()
                        .left(px(x - side / 2.))
                        .top(px(y - side / 2.))
                        .size(px(side))
                        .rounded(px(side * 0.26))
                        .bg(style::accent_gradient())
                        .opacity(tile),
                )
            })
            .child(
                canvas(
                    |_, _, _| (),
                    move |_, _, window, _| {
                        let at = |mx: f32, my: f32| {
                            point(px(left + mx / 256. * s), px(up + my / 256. * s))
                        };
                        for side in [1., -1.] {
                            let sx = |v: f32| 128. + (v - 128.) * side;
                            let (ox, oy) = (lerp(58., 128., draw), lerp(204., 46., draw));
                            let (ix, iy) = (lerp(92., 128., draw), lerp(204., 120., draw));
                            let mut p = PathBuilder::fill();
                            p.move_to(at(sx(58.), 204.));
                            p.line_to(at(sx(92.), 204.));
                            p.line_to(at(sx(ix), iy));
                            p.line_to(at(sx(ox), oy));
                            p.close();
                            if draw > 0.001
                                && let Ok(path) = p.build()
                            {
                                window.paint_path(
                                    path,
                                    gpui::linear_gradient(
                                        180.,
                                        gpui::linear_color_stop(top, 0.),
                                        gpui::linear_color_stop(foot, 1.),
                                    ),
                                );
                            }
                        }
                        if core > 0. {
                            let mut p = PathBuilder::fill();
                            p.move_to(at(128., 166. - 19. * core));
                            p.line_to(at(128. + 17. * core, 166.));
                            p.line_to(at(128., 166. + 19. * core));
                            p.line_to(at(128. - 17. * core, 166.));
                            p.close();
                            if let Ok(path) = p.build() {
                                window.paint_path(path, top);
                            }
                        }
                    },
                )
                .absolute()
                .inset_0(),
            )
            .into_any_element()
    }

    /// What is being loaded, with a thin bar.
    fn intro_loading(&self, intro: &Intro, t: f32, h: f32) -> Div {
        let total = intro.cards.len();
        let ready = intro
            .cards
            .iter()
            .filter(|(_, p)| cover_art::ready(p))
            .count();
        let text = if intro.bar >= 1. {
            self.tr("Ready", "Hazır").to_string()
        } else if t < 0.45 || total == 0 {
            format!(
                "{} · {}",
                self.tr("Reading your library", "Kütüphane okunuyor"),
                self.games.len()
            )
        } else {
            format!(
                "{} · {ready}/{total}",
                self.tr("Getting cover art", "Kapak resimleri getiriliyor")
            )
        };
        div()
            .absolute()
            .left_0()
            .right_0()
            .top(px(h * 0.915))
            .flex()
            .flex_col()
            .items_center()
            .gap_2()
            .child(
                div()
                    .w(px(220.))
                    .h(px(3.))
                    .rounded_full()
                    .bg(pal::text().opacity(0.1))
                    .child(
                        div()
                            .h_full()
                            .w(gpui::relative(intro.bar))
                            .rounded_full()
                            .bg(style::accent_gradient()),
                    ),
            )
            .child(div().text_xs().text_color(pal::muted()).child(text))
    }
}

/// One cover, on the stage or on its way to its place in the library.
fn card_layer(
    id: String,
    path: PathBuf,
    places: Rc<RefCell<Places>>,
    from: Pose,
    k: f32,
    seen: f32,
    (w, h): (f32, f32),
) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |_, _, window, _| {
            if seen <= 0. && k <= 0. {
                return;
            }
            let window_area = Bounds::new(point(px(0.), px(0.)), size(px(w), px(h)));
            let place = places
                .borrow()
                .covers
                .get(&id)
                .copied()
                .filter(|(b, seen)| b.intersects(seen));
            let (to, area) = match place {
                Some((b, visible)) => (
                    Pose {
                        x: b.center().x.into(),
                        y: b.center().y.into(),
                        w: b.size.width.into(),
                        h: b.size.height.into(),
                        depth: 1.,
                    },
                    visible,
                ),
                // Further down the library, or another page is open: out of the window.
                None => (
                    Pose {
                        y: h + from.h,
                        depth: 1.,
                        ..from
                    },
                    window_area,
                ),
            };
            let p = flight(from, to, k);
            let bounds = if k >= 1. {
                place.map_or(window_area, |(b, _)| b)
            } else {
                Bounds::new(
                    point(px(p.x - p.w / 2.), px(p.y - p.h / 2.)),
                    size(px(p.w), px(p.h)),
                )
            };
            if k >= 1. && place.is_none() {
                return;
            }
            // In the air it may pass over anything; in its place the page cuts it off.
            let mask = ContentMask {
                bounds: lerp_bounds(window_area, area, clamp01((k - 0.7) / 0.3)),
            };
            let radius = lerp(14. * p.h / 260., 12., k);
            // Distant covers recede into the background.
            let dark = lerp(0.76, 0., (p.depth + 1.) / 2.);
            let opacity = lerp(seen, 1., k);
            let edge = opacity * (1. - k);
            window.with_content_mask(Some(mask), |window| {
                if edge > 0.01 {
                    for spread in [2., 5., 10., 16.] {
                        let shadow = bounds.dilate(px(spread));
                        window.paint_quad(
                            fill(shadow, gpui::black().opacity(0.09 * edge))
                                .corner_radii(px(radius + spread)),
                        );
                    }
                }
                cover_art::paint(&path, bounds, radius, false, false, window);
                if edge > 0.01 {
                    window.paint_quad(gpui::quad(
                        bounds,
                        px(radius),
                        gpui::transparent_black(),
                        px(1.),
                        gpui::white().opacity(0.28 * edge),
                        gpui::BorderStyle::Solid,
                    ));
                }
                if dark > 0.01 {
                    window.paint_quad(
                        fill(bounds, pal::bg().opacity(dark.min(1.))).corner_radii(px(radius)),
                    );
                }
            });
        },
    )
    .absolute()
    .inset_0()
    .opacity(lerp(seen, 1., k))
}

/// The central light spreads horizontally as the two wings open.
fn stage_light(t: f32, w: f32, h: f32, (cx, cy): (f32, f32)) -> Div {
    let a = pal::accent();
    let soft = if pal::is_light() { 0.42 } else { 1. };
    let lit = out_cubic(span(t, 0., 0.85)) * soft;
    let spread = in_out(span(t, 0.42, 1.16));
    let breath = 0.9 + 0.1 * (t * 1.7).sin();
    let u = (w / 1200.).min(h / 700.).min(1.65);
    let mut el = div()
        .absolute()
        .inset_0()
        .child(glow(
            cx / w,
            cy / h,
            270. * u,
            260. * u,
            185. * u,
            a.opacity(0.52 * lit * breath),
        ))
        .child(glow(
            0.5,
            0.5,
            (160. + 740. * spread) * u,
            4.,
            62. * u,
            a.opacity(0.64 * lit),
        ));
    for d in [-1., 1.] {
        el = el.child(glow(
            0.5 + d * 280. * u / w,
            0.5 + 157. * u / h,
            234. * u,
            18. * u,
            82. * u,
            a.opacity(0.6 * lit * spread),
        ));
    }
    el
}

/// Specks of light drifting out from the core; when the covers take off they rush past.
fn dust(t: f32, r: f32, w: f32, h: f32, (cx, cy): (f32, f32)) -> Div {
    let reach = (w * w + h * h).sqrt() * 0.55;
    let lit = span(t, 0.6, 0.6);
    let rush = r * r * 1.6;
    let mut el = div().absolute().inset_0();
    for i in 0..46u32 {
        let a = rnd(i, 11) * TAU;
        let d = (rnd(i, 12) + t * (0.05 + 0.07 * rnd(i, 13)) + rush).fract();
        let far = d * d * reach;
        let s = 1. + 2.4 * d * rnd(i, 14);
        // Fades in near the core and out at the edge.
        let alpha = (d * 5.).min(1.) * (1. - d) * lit * (0.25 + 0.6 * rnd(i, 15));
        let len = s * (1. + (r * 10.).min(5.));
        let color = if i % 4 == 0 {
            pal::text()
        } else {
            pal::accent_light()
        };
        el = el.child(
            div()
                .absolute()
                .left(px(cx + a.cos() * far - len / 2.))
                .top(px(cy + a.sin() * far - s / 2.))
                .w(px(len))
                .h(px(s))
                .rounded_full()
                .bg(color.opacity(alpha)),
        );
    }
    el
}

fn ring(x: f32, y: f32, radius: f32, width: f32, color: Hsla) -> Div {
    div()
        .absolute()
        .left(px(x - radius))
        .top(px(y - radius))
        .size(px(radius * 2.))
        .rounded_full()
        .border(px(width))
        .border_color(color)
}

/// The core lights up: a flash, a ring and sparks.
fn ignition(t: f32, cx: f32, cy: f32) -> Div {
    let mut el = div().absolute().inset_0();
    let k = span(t, 0.52, 0.95);
    if k <= 0. || k >= 1. {
        return el;
    }
    let fade = (1. - k).powi(2);
    let grow = out_expo(k);
    let flash = span(t, 0.52, 0.4);
    if flash < 1. {
        el = el.child(
            div().absolute().left(px(cx)).top(px(cy)).size_0().child(
                div()
                    .absolute()
                    .left(px(-20.))
                    .top(px(-20.))
                    .size(px(40.))
                    .rounded_full()
                    .shadow(vec![gpui::BoxShadow {
                        color: gpui::white().opacity(0.85 * (1. - flash).powi(2)),
                        offset: point(px(0.), px(0.)),
                        blur_radius: px(90.),
                        spread_radius: px(20. + 60. * out_cubic(flash)),
                        inset: false,
                    }]),
            ),
        );
    }
    el = el
        .child(ring(
            cx,
            cy,
            20. + 127. * grow,
            1. + 2.5 * fade,
            pal::accent_light().opacity(0.8 * fade),
        ))
        .child(ring(
            cx,
            cy,
            10. + 110. * grow,
            1.,
            gpui::white().opacity(0.4 * fade),
        ));
    for i in 0..26u32 {
        let a = rnd(i, 21) * TAU;
        let d = (45. + 95. * rnd(i, 22)) * grow;
        let s = (1.5 + 2.5 * rnd(i, 23)) * (1. - k);
        el = el.child(
            div()
                .absolute()
                .left(px(cx + a.cos() * d - s / 2.))
                // Sparks sink as they cool.
                .top(px(cy + a.sin() * d + 60. * k * k - s / 2.))
                .size(px(s))
                .rounded_full()
                .bg(if i % 3 == 0 {
                    gpui::white()
                } else {
                    pal::accent_light()
                }
                .opacity(fade.sqrt())),
        );
    }
    el
}

/// "Arkor", letter by letter, drawing together.
fn wordmark(t: f32, r: f32, cx: f32, cy: f32) -> Div {
    let gather = out_expo(span(t, 0.78, 1.1));
    let mut row = div()
        .absolute()
        .left(px(cx - 150.))
        .w(px(300.))
        .top(px(cy + MARK * 0.24 - 20. * out_cubic(span(r, 0., 0.3))))
        .flex()
        .justify_center()
        .gap(px(lerp(22., 9., gather)))
        .text_size(px(28.))
        .font_weight(FontWeight::BOLD)
        .text_color(pal::text());
    for (i, letter) in ["A", "R", "K", "O", "R"].into_iter().enumerate() {
        let k = out_cubic(span(t, 0.78 + i as f32 * 0.07, 0.5));
        row = row.child(
            div()
                .relative()
                .top(px(26. * (1. - k)))
                .opacity(k)
                .child(letter),
        );
    }
    row
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn curves_start_and_end_where_they_should() {
        for f in [out_cubic, out_expo, in_out, out_back] {
            assert!(f(0.).abs() < 0.01, "starts at 0");
            assert!((f(1.) - 1.).abs() < 0.001, "ends at 1");
        }
        assert_eq!(span(1., 2., 1.), 0.);
        assert_eq!(span(9., 2., 1.), 1.);
    }

    #[test]
    fn a_cover_lands_exactly_on_its_place() {
        let from = pose(3, 8, 2.4, 1320., 860.);
        let to = Pose {
            x: 430.,
            y: 520.,
            w: 144.,
            h: 216.,
            depth: 1.,
        };
        assert_eq!(flight(from, to, 0.), from, "leaves from the stage");
        let end = flight(from, to, 1.);
        assert!((end.x - to.x).abs() < 0.01 && (end.y - to.y).abs() < 0.01);
        assert!((end.w - to.w).abs() < 0.01 && (end.h - to.h).abs() < 0.01);
    }

    #[test]
    fn covers_keep_library_order_even_when_one_wing_is_shorter() {
        for n in 1..=MAX_CARDS {
            let row: Vec<_> = (0..n).map(|i| pose(i, n, STAGE, 1200., 740.)).collect();
            assert!(row.windows(2).all(|pair| pair[0].x < pair[1].x));
            for (i, cover) in row.iter().enumerate() {
                assert!(cover.w > 0. && cover.h > 0.);
                if n % 2 == 0 {
                    let opposite = row[n - i - 1];
                    assert!((opposite.x + cover.x - 1200.).abs() < 0.01);
                    assert_eq!(opposite.h, cover.h);
                }
            }
        }
    }

    #[test]
    fn the_wings_keep_the_centre_clear() {
        for (w, h) in [(1000., 640.), (1320., 860.), (2560., 1440.)] {
            for i in 0..MAX_CARDS {
                for step in 0..40 {
                    let p = pose(i, MAX_CARDS, 1.9 + step as f32 * 0.1, w, h);
                    assert!((p.x - w / 2.).abs() - p.w / 2. > 110.);
                    assert!(p.x - p.w / 2. > 0. && p.x + p.w / 2. < w, "{w}: {p:?}");
                    assert!(
                        p.y - p.h / 2. > 0. && p.y + p.h / 2. < h * 0.91,
                        "{h}: {p:?}"
                    );
                }
            }
        }
    }
}

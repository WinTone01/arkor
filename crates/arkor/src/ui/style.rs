//! Arkor's visual language (after Modus): near-black surfaces with hairline borders under
//! framed "glass" panels, one accent colour, white figures and grey captions. A light
//! palette exists too. Everything reads the current palette on each render, so changes in
//! Settings → Appearance apply at once.

use arkor_core::profile::Glass;
use gpui::prelude::FluentBuilder;
use gpui::{
    Background, Context, Div, ElementId, Hsla, InteractiveElement, IntoElement, ParentElement,
    SharedString, Stateful, StatefulInteractiveElement, Styled, Svg, div, linear_color_stop,
    linear_gradient, px, rgb, svg,
};

/// Console mode's "glass" palette: translucent white surfaces over the game's own picture,
/// a white focus and the accent only for what is switched on. Always dark: the console
/// stands on the game's art, whatever the desktop theme is.
pub mod cpal {
    use gpui::{Hsla, rgb};

    fn white(a: f32) -> Hsla {
        gpui::white().opacity(a)
    }
    /// The room behind everything.
    pub fn bg() -> Hsla {
        rgb(0x06070b).into()
    }
    /// A glass surface, and a brighter one (buttons, the chosen segment). Smoked, so
    /// white writing stays readable over a bright picture.
    pub fn glass() -> Hsla {
        Hsla::from(rgb(0x1b1c25)).opacity(0.78)
    }
    pub fn glass_hi() -> Hsla {
        Hsla::from(rgb(0x2c2d39)).opacity(0.88)
    }
    /// The hairline at a glass surface's edge.
    pub fn glass_line() -> Hsla {
        white(0.16)
    }
    /// Smoked glass: sheets over the screen, the hint bar.
    pub fn glass_dark() -> Hsla {
        Hsla::from(rgb(0x0b0c12)).opacity(0.88)
    }
    /// What has the focus is white, its writing dark.
    pub fn focus() -> Hsla {
        gpui::white()
    }
    pub fn on_focus() -> Hsla {
        rgb(0x0b0c10).into()
    }
    pub fn text() -> Hsla {
        gpui::white()
    }
    pub fn text_soft() -> Hsla {
        white(0.8)
    }
    pub fn muted() -> Hsla {
        white(0.62)
    }
    /// Laid over the covers that do not have the focus.
    pub fn dim() -> Hsla {
        Hsla::from(rgb(0x050509)).opacity(0.42)
    }
}

/// Colours. Atomics, so the theme can change without threading state through every view.
pub mod pal {
    use super::Glass;
    use gpui::{Hsla, rgb};
    use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU32, Ordering};

    pub const DEFAULT_ACCENT: u32 = 0x5245de;

    static ACCENT: AtomicU32 = AtomicU32::new(DEFAULT_ACCENT);
    static GLASS: AtomicU8 = AtomicU8::new(0);
    static LIGHT: AtomicBool = AtomicBool::new(false);

    /// Accent presets: (colour, English name, Turkish name).
    pub const ACCENTS: [(u32, &str, &str); 8] = [
        (DEFAULT_ACCENT, "Violet", "Mor"),
        (0x3b82f6, "Ocean", "Okyanus"),
        (0xef4444, "Crimson", "Kızıl"),
        (0x10b981, "Emerald", "Zümrüt"),
        (0xf59e0b, "Amber", "Kehribar"),
        (0xec4899, "Rose", "Gül"),
        (0x06b6d4, "Cyan", "Camgöbeği"),
        (0xa1a1aa, "Mono", "Gri"),
    ];

    pub fn set(light: bool, accent: u32, glass: Glass) {
        LIGHT.store(light, Ordering::Relaxed);
        ACCENT.store(accent, Ordering::Relaxed);
        GLASS.store(
            Glass::ALL.iter().position(|g| *g == glass).unwrap_or(0) as u8,
            Ordering::Relaxed,
        );
    }

    pub fn is_light() -> bool {
        LIGHT.load(Ordering::Relaxed)
    }

    pub fn glass() -> Glass {
        Glass::ALL
            .get(GLASS.load(Ordering::Relaxed) as usize)
            .copied()
            .unwrap_or_default()
    }

    fn c(hex: u32) -> Hsla {
        rgb(hex).into()
    }
    pub fn hex(hex: u32) -> Hsla {
        c(hex)
    }
    fn pick(dark: u32, light: u32) -> Hsla {
        c(if is_light() { light } else { dark })
    }
    pub fn lift(c: Hsla, dl: f32) -> Hsla {
        Hsla {
            l: (c.l + dl).clamp(0., 0.95),
            ..c
        }
    }

    /// The page: behind the content of every page.
    pub fn bg() -> Hsla {
        pick(0x0c0c14, 0xffffff)
    }
    /// The sidebar.
    pub fn panel() -> Hsla {
        pick(0x161625, 0xf6f7fa)
    }
    pub fn card() -> Hsla {
        pick(0x1c1b30, 0xffffff)
    }
    /// Fields, quiet buttons and chips.
    pub fn raised() -> Hsla {
        pick(0x29293e, 0xf4f5f8)
    }
    pub fn border() -> Hsla {
        pick(0x34344a, 0xe3e5eb)
    }
    pub fn border_strong() -> Hsla {
        pick(0x45455e, 0xd3d6de)
    }
    pub fn text() -> Hsla {
        pick(0xf6f6fe, 0x171922)
    }
    /// Secondary text that still reads as body text.
    pub fn text_soft() -> Hsla {
        pick(0xdcdcec, 0x2e313c)
    }
    pub fn muted() -> Hsla {
        pick(0xb9bad1, 0x656978)
    }
    pub fn faint() -> Hsla {
        pick(0x8788a2, 0x8b8f9c)
    }
    /// The track of a progress bar.
    pub fn track() -> Hsla {
        pick(0x34344a, 0xe2e3ec)
    }
    /// A soft accent fill: the chosen sidebar entry, the tile behind an icon.
    pub fn accent_soft() -> Hsla {
        if is_light() {
            lift(accent(), 0.0).opacity(0.13)
        } else {
            accent().opacity(0.26)
        }
    }
    pub fn accent() -> Hsla {
        c(ACCENT.load(Ordering::Relaxed))
    }
    /// Accent for text and small marks (lighter on dark, darker on light).
    pub fn accent_light() -> Hsla {
        if is_light() {
            lift(accent(), -0.04)
        } else {
            lift(accent(), 0.2)
        }
    }
    pub fn accent_hi() -> Hsla {
        lift(accent(), 0.1)
    }
    pub fn accent_lo() -> Hsla {
        lift(accent(), -0.18)
    }
    /// Readable text on an accent fill.
    pub fn on_accent() -> Hsla {
        if accent().l > 0.68 {
            c(0x09090b)
        } else {
            c(0xffffff)
        }
    }
    pub fn danger() -> Hsla {
        c(0xf0716f)
    }
    pub fn warning() -> Hsla {
        c(0xfbbf24)
    }
    pub fn success() -> Hsla {
        pick(0x67e7bc, 0x137957)
    }

    /// Fills, border and card corners for the chosen panel style. `panel` is the sidebar,
    /// `page` the area the pages draw on; the see-through styles let the background show.
    pub struct GlassSpec {
        pub panel: Hsla,
        pub page: Hsla,
        pub card: Hsla,
        pub border: Hsla,
        pub card_radius: f32,
    }

    pub fn glass_spec() -> GlassSpec {
        let light = is_light();
        match glass() {
            Glass::Acrylic => GlassSpec {
                panel: panel().opacity(if light { 0.8 } else { 0.7 }),
                page: bg().opacity(if light { 0.86 } else { 0.76 }),
                card: card().opacity(if light { 0.9 } else { 0.8 }),
                border: border(),
                card_radius: 16.,
            },
            Glass::Crystal => GlassSpec {
                panel: panel().opacity(if light { 0.55 } else { 0.42 }),
                page: bg().opacity(if light { 0.6 } else { 0.45 }),
                card: card().opacity(if light { 0.65 } else { 0.5 }),
                border: if light {
                    c(0x000000).opacity(0.1)
                } else {
                    c(0xffffff).opacity(0.12)
                },
                card_radius: 12.,
            },
            Glass::Smoked => GlassSpec {
                panel: lift(panel(), -0.03).opacity(0.94),
                page: lift(bg(), -0.02).opacity(0.94),
                card: card().opacity(0.97),
                border: border_strong(),
                card_radius: 14.,
            },
            // Flat and solid: Arkor's own look.
            Glass::Soft => GlassSpec {
                panel: panel(),
                page: bg(),
                card: card(),
                border: border(),
                card_radius: 14.,
            },
        }
    }
}

/// UI font, bundled so every machine renders the same (Inter, SIL Open Font License).
pub const FONT: &str = "Inter";

pub fn load_fonts(cx: &mut gpui::App) {
    let fonts: Vec<std::borrow::Cow<'static, [u8]>> = vec![
        include_bytes!("../../assets/fonts/Inter-Regular.ttf")
            .as_slice()
            .into(),
        include_bytes!("../../assets/fonts/Inter-Medium.ttf")
            .as_slice()
            .into(),
        include_bytes!("../../assets/fonts/Inter-SemiBold.ttf")
            .as_slice()
            .into(),
        include_bytes!("../../assets/fonts/Inter-Bold.ttf")
            .as_slice()
            .into(),
    ];
    let _ = cx.text_system().add_fonts(fonts);
}

pub fn shade(c: Hsla, dl: f32) -> Hsla {
    Hsla {
        l: (c.l + dl).clamp(0., 1.),
        ..c
    }
}

/// A Lucide icon by name (e.g. `"gamepad-2"`).
pub fn icon(name: &str, size: f32, color: Hsla) -> Svg {
    svg()
        .path(SharedString::from(format!("arkor/{name}.svg")))
        .size(px(size))
        .flex_none()
        .text_color(color)
}

/// The sidebar's surface.
pub fn panel() -> Div {
    div().bg(pal::glass_spec().panel)
}

/// A card inside the content panel.
pub fn card() -> Div {
    let g = pal::glass_spec();
    div()
        .rounded(px(g.card_radius))
        .border_1()
        .border_color(g.border)
        .bg(g.card)
}

/// The accent gradient of the logo and highlighted tiles.
pub fn accent_gradient() -> Background {
    linear_gradient(
        135.,
        linear_color_stop(pal::accent_hi(), 0.),
        linear_color_stop(pal::accent_lo(), 1.),
    )
}

/// The Arkor logo: the mark (an arch with a core) on an accent tile, so it follows the
/// accent colour chosen in Settings.
pub fn logo(size: f32) -> impl IntoElement {
    div()
        .size(px(size))
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .rounded(px(size * 0.26))
        .bg(accent_gradient())
        .child(
            svg()
                .path(super::icons::MARK)
                .size(px(size * 0.74))
                .text_color(pal::on_accent()),
        )
}

/// Compact rounded button. `primary` is the filled look for a row's main action.
/// A square button holding only an icon, centred.
pub fn icon_button(id: impl Into<ElementId>, icon_name: &str, primary: bool) -> Stateful<Div> {
    button(id, SharedString::default(), primary)
        .size(px(36.))
        .p_0()
        .gap_0()
        .child(icon(
            icon_name,
            16.,
            if primary {
                pal::on_accent()
            } else {
                pal::text()
            },
        ))
}

pub fn button(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    primary: bool,
) -> Stateful<Div> {
    div()
        .id(id)
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .gap(px(7.))
        .h(px(36.))
        .px(px(12.))
        .rounded(px(9.))
        .text_sm()
        .font_weight(gpui::FontWeight::SEMIBOLD)
        .cursor_pointer()
        .when(primary, |s| {
            s.bg(pal::accent())
                .text_color(pal::on_accent())
                .hover(|h| h.bg(pal::accent_hi()))
        })
        .when(!primary, |s| {
            s.bg(pal::raised())
                .text_color(pal::text())
                .hover(|h| h.bg(pal::lift(pal::raised(), if pal::is_light() { -0.035 } else { 0.05 })))
        })
        .child(label.into())
}

/// A row of tabs as pills. `tabs` are (icon, label).
pub fn tab_strip<V: 'static>(
    id: &'static str,
    tabs: &[(&'static str, &'static str)],
    selected: usize,
    cx: &mut Context<V>,
    on_select: impl Fn(&mut V, usize, &mut Context<V>) + Clone + 'static,
) -> Div {
    div()
        .flex()
        .flex_wrap()
        .gap(px(8.))
        .children(tabs.iter().enumerate().map(|(i, &(icon_name, label))| {
            let active = i == selected;
            let on_select = on_select.clone();
            pill((id, i), active)
                .child(icon(
                    icon_name,
                    15.,
                    if active { pal::bg().opacity(1.) } else { pal::muted() },
                ))
                .child(label)
                .on_click(cx.listener(move |this, _, _, cx| on_select(this, i, cx)))
        }))
}

/// `c` as writing or a small mark on Arkor's surfaces: a dark accent is lifted on the dark
/// theme and a bright one lowered on the light theme, so it can be read.
fn readable(c: Hsla) -> Hsla {
    Hsla {
        l: if pal::is_light() { c.l.min(0.42) } else { c.l.max(0.7) },
        ..c
    }
}

/// A small rounded tag, e.g. "On" or "Needs AMD".
pub fn tag(label: impl Into<SharedString>, color: Hsla) -> Div {
    let color = readable(color);
    div()
        .flex_none()
        .px(px(8.))
        .py(px(3.))
        .rounded(px(6.))
        .text_xs()
        .font_weight(gpui::FontWeight::SEMIBOLD)
        .text_color(color)
        .bg(color.opacity(0.13))
        .child(label.into())
}

/// Text colour for plain `u32` hex values (kept for older call sites).
pub fn hex(c: u32) -> Hsla {
    rgb(c).into()
}

/// One entry of a `side_nav`: icon, label and an optional count shown on the right.
pub struct NavEntry {
    pub icon: &'static str,
    pub label: &'static str,
    pub badge: Option<String>,
}

impl NavEntry {
    pub fn new(icon: &'static str, label: &'static str) -> Self {
        Self {
            icon,
            label,
            badge: None,
        }
    }
}

/// A page's sections (Settings parts, Downloads, Add game) as a row of pills; the page draws
/// the chosen one under it, so every page with sections works the same way.
pub fn side_nav<V: 'static>(
    id: &'static str,
    entries: Vec<NavEntry>,
    selected: Option<usize>,
    cx: &mut Context<V>,
    on_select: impl Fn(&mut V, usize, &mut Context<V>) + Clone + 'static,
) -> Div {
    div()
        .flex()
        .flex_wrap()
        .gap(px(8.))
        .children(entries.into_iter().enumerate().map(|(i, e)| {
            let active = selected == Some(i);
            let on_select = on_select.clone();
            pill((id, i), active)
                .child(icon(
                    e.icon,
                    15.,
                    if active { pal::bg().opacity(1.) } else { pal::muted() },
                ))
                .child(e.label)
                .children(e.badge.map(|b| {
                    div()
                        .px(px(6.))
                        .rounded_full()
                        .text_xs()
                        .bg(if active {
                            pal::bg().opacity(0.2)
                        } else {
                            pal::accent_soft()
                        })
                        .text_color(if active {
                            pal::bg().opacity(1.)
                        } else {
                            pal::accent_light()
                        })
                        .child(b)
                }))
                .on_click(cx.listener(move |this, _, _, cx| on_select(this, i, cx)))
        }))
}

/// A section pill: dark when chosen (light on a dark theme), quiet otherwise.
pub fn pill(id: impl Into<ElementId>, active: bool) -> Stateful<Div> {
    div()
        .id(id)
        .flex()
        .flex_none()
        .items_center()
        .gap(px(7.))
        .h(px(34.))
        .px(px(13.))
        .rounded_full()
        .text_sm()
        .font_weight(gpui::FontWeight::SEMIBOLD)
        .cursor_pointer()
        .when(active, |s| s.bg(pal::text()).text_color(pal::bg().opacity(1.)))
        .when(!active, |s| {
            s.bg(pal::raised())
                .text_color(pal::text_soft())
                .hover(|h| h.text_color(pal::text()).bg(pal::border()))
        })
}

/// A back link, e.g. "← Library" above a sub-page.
pub fn back_link(id: &'static str, label: impl Into<SharedString>) -> Stateful<Div> {
    div()
        .id(id)
        .flex()
        .flex_none()
        .items_center()
        .gap(px(9.))
        .py_1()
        .rounded(px(8.))
        .text_sm()
        .font_weight(gpui::FontWeight::SEMIBOLD)
        .text_color(pal::muted())
        .cursor_pointer()
        .hover(|s| s.text_color(pal::text()))
        .child(icon("arrow-left", 16., pal::muted()))
        .child(label.into())
}

/// A page's head as in the design: a big title with an optional action on its right, and
/// a lead line under it that says what the page is for.
pub fn page_head(
    title: impl Into<SharedString>,
    lead: impl Into<SharedString>,
    action: Option<gpui::AnyElement>,
) -> Div {
    let lead: SharedString = lead.into();
    div()
        .flex()
        .flex_col()
        .gap(px(14.))
        .child(
            div()
                .flex()
                .items_center()
                .gap_4()
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .text_size(px(32.))
                        .line_height(px(42.))
                        .font_weight(gpui::FontWeight::BOLD)
                        .text_color(pal::text())
                        .child(title.into()),
                )
                .children(action),
        )
        .when(!lead.is_empty(), |d| {
            d.child(div().text_color(pal::muted()).child(lead))
        })
}

/// A card of rows split by hairlines, optionally under a title of its own.
pub fn rows_card(title: Option<SharedString>, rows: Vec<gpui::AnyElement>) -> Div {
    let line = pal::glass_spec().border;
    card()
        .flex()
        .flex_col()
        .px(px(24.))
        .py(px(8.))
        .when_some(title, |d, t| {
            d.child(
                div()
                    .py(px(16.))
                    .border_b_1()
                    .border_color(line)
                    .text_lg()
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .text_color(pal::text())
                    .child(t),
            )
        })
        .children(rows.into_iter().enumerate().map(|(ix, r)| {
            div()
                .when(ix > 0, |d| d.border_t_1().border_color(line))
                .child(r)
        }))
}

/// One row of a `rows_card`: a title and a sentence on the left, `right` on the right.
pub fn row(
    title: impl Into<SharedString>,
    desc: impl Into<SharedString>,
    right: Option<gpui::AnyElement>,
) -> Div {
    let desc: SharedString = desc.into();
    div()
        .flex()
        .items_center()
        .gap_4()
        .py(px(14.))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(px(4.))
                .child(
                    div()
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .text_color(pal::text())
                        .child(title.into()),
                )
                .when(!desc.is_empty(), |d| {
                    d.child(div().text_sm().text_color(pal::muted()).child(desc))
                }),
        )
        .children(right)
}

/// A quiet button that leads to another page: "› Set up".
pub fn go_button(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Stateful<Div> {
    div()
        .id(id)
        .flex()
        .flex_none()
        .items_center()
        .gap(px(8.))
        .h(px(34.))
        .px(px(12.))
        .rounded(px(9.))
        .bg(pal::raised())
        .text_sm()
        .font_weight(gpui::FontWeight::SEMIBOLD)
        .text_color(pal::text())
        .cursor_pointer()
        .hover(|h| h.bg(pal::lift(pal::raised(), if pal::is_light() { -0.035 } else { 0.05 })))
        .child(icon("chevron-right", 14., pal::text()))
        .child(label.into())
}

/// A help note on a raised surface: a question mark, a title and what to know.
pub fn note(title: impl Into<SharedString>, text: impl Into<SharedString>) -> Div {
    div()
        .flex()
        .items_start()
        .gap(px(14.))
        .px(px(22.))
        .py(px(18.))
        .rounded(px(12.))
        .bg(pal::raised())
        .child(div().pt(px(2.)).child(icon("circle-question-mark", 18., pal::accent_light())))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(px(4.))
                .child(
                    div()
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .text_color(pal::text())
                        .child(title.into()),
                )
                .child(div().text_sm().text_color(pal::muted()).child(text.into())),
        )
}

/// A coloured square holding an icon, as on the design's category cards.
pub fn icon_tile(name: &str, size: f32, tint: Hsla) -> Div {
    let mark = readable(tint);
    div()
        .size(px(size))
        .flex_none()
        .rounded(px(size * 0.25))
        .flex()
        .items_center()
        .justify_center()
        .bg(tint.opacity(if pal::is_light() { 0.14 } else { 0.22 }))
        .child(icon(name, size * 0.48, mark))
}

/// A button with an icon before its words.
pub fn icon_label_button(
    id: impl Into<ElementId>,
    icon_name: &str,
    label: impl Into<SharedString>,
    primary: bool,
) -> Stateful<Div> {
    let color = if primary { pal::on_accent() } else { pal::text() };
    button(id, SharedString::default(), primary)
        .child(icon(icon_name, 15., color))
        .child(label.into())
}

/// A form field's label, above its field.
pub fn form_label(text: impl Into<SharedString>) -> Div {
    div()
        .text_size(px(14.))
        .font_weight(gpui::FontWeight::SEMIBOLD)
        .text_color(pal::text())
        .child(text.into())
}

/// A full-width field that opens a file or folder picker: the chosen path, or a hint.
pub fn picker_field(
    id: impl Into<ElementId>,
    value: Option<SharedString>,
    placeholder: impl Into<SharedString>,
    icon_name: &str,
) -> Stateful<Div> {
    div()
        .id(id)
        .cursor_pointer()
        .h(px(40.))
        .px(px(12.))
        .flex()
        .items_center()
        .justify_between()
        .gap_3()
        .rounded(px(8.))
        .border_1()
        .border_color(pal::accent())
        .bg(pal::card())
        .text_size(px(14.))
        .child(match value {
            Some(v) => div().min_w_0().truncate().text_color(pal::text()).child(v),
            None => div().min_w_0().truncate().text_color(pal::muted()).child(placeholder.into()),
        })
        .child(icon(icon_name, 16., pal::muted()))
}

/// A card holding a form: fields with labels, then rows, then its button.
pub fn form_card() -> Div {
    card().flex().flex_col().gap(px(14.)).px(px(24.)).py(px(22.))
}

/// A labelled field with a short explanation under its label.
pub fn form_field_hint(
    label: impl Into<SharedString>,
    hint: impl Into<SharedString>,
    field: impl IntoElement,
) -> Div {
    div()
        .flex()
        .flex_col()
        .gap(px(6.))
        .child(form_label(label))
        .child(div().text_xs().text_color(pal::muted()).child(hint.into()))
        .child(div().pt(px(4.)).child(field))
}

/// A labelled field of a `form_card`.
pub fn form_field(label: impl Into<SharedString>, field: impl IntoElement) -> Div {
    div().flex().flex_col().gap(px(10.)).child(form_label(label)).child(field)
}

/// One entry of the list beside a settings page (Settings, a game's settings). `part` is a
/// category under the entry above it.
pub fn rail_item(
    id: impl Into<ElementId>,
    icon_name: Option<&str>,
    label: impl Into<SharedString>,
    on: bool,
    part: bool,
) -> Stateful<Div> {
    div()
        .id(id)
        .flex()
        .flex_none()
        .items_center()
        .gap(px(10.))
        .min_h(px(if part { 32. } else { 38. }))
        .px(px(12.))
        .when(part, |d| d.ml(px(19.)))
        .rounded(px(if part { 8. } else { 10. }))
        .cursor_pointer()
        .text_sm()
        .font_weight(gpui::FontWeight::MEDIUM)
        .when(on, |d| d.bg(pal::accent_soft()).text_color(pal::accent_light()))
        .when(!on, |d| {
            d.text_color(if part { pal::muted() } else { pal::text_soft() })
                .hover(|h| h.bg(pal::raised()).text_color(pal::text()))
        })
        .children(icon_name.map(|n| {
            icon(n, 16., if on { pal::accent_light() } else { pal::muted() })
        }))
        .child(
            div()
                .flex_1()
                .min_w_0()
                // A category's full name, on two lines when it is long.
                .when(part, |d| d.py(px(6.)))
                .when(!part, |d| d.truncate())
                .child(label.into()),
        )
}

/// A page with its list of parts on the left.
pub fn with_rail(rail: Div, page: Div) -> Div {
    // The page around lays its children out in a column: the row goes inside one.
    div().child(
        div()
            .flex()
            .flex_row()
            .items_start()
            .gap(px(28.))
            .child(rail)
            .child(page.flex_1().min_w_0()),
    )
}

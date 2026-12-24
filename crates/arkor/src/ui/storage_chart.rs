//! What Arkor's own files take, on the Downloads page's Storage tab: totals, a ring of the
//! kinds (Proton, tools, layers, emulators, prefixes …) and each item's size.

use std::path::{Path, PathBuf};

use arkor_launch::storage;
use gpui::prelude::FluentBuilder;
use gpui::{Context, Div, FontWeight, Hsla, PathBuilder, canvas, div, point, prelude::*, px};

use super::Library;
use super::style::{self, pal};

/// A kind of Arkor's files.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Part {
    Proton,
    Required,
    Tools,
    Layers,
    Dxvk,
    Emulators,
    Mods,
    Prefixes,
    Covers,
    Cache,
}

impl Part {
    const ALL: [Part; 10] = [
        Part::Proton,
        Part::Required,
        Part::Tools,
        Part::Layers,
        Part::Dxvk,
        Part::Emulators,
        Part::Mods,
        Part::Prefixes,
        Part::Covers,
        Part::Cache,
    ];

    /// Downloaded programs, as opposed to what games and Arkor write.
    fn downloaded(self) -> bool {
        !matches!(self, Part::Prefixes | Part::Covers | Part::Cache)
    }

    fn name(self, lib: &Library) -> &'static str {
        match self {
            Part::Proton => lib.tr("Proton builds", "Proton derlemeleri"),
            Part::Required => lib.tr("Required components", "Gerekli bileşenler"),
            Part::Tools => lib.tr("Game tools and mods", "Oyun araçları ve modlar"),
            Part::Layers => lib.tr("Vulkan layers", "Vulkan katmanları"),
            Part::Dxvk => "DXVK / VKD3D",
            Part::Emulators => lib.tr("Emulators", "Emülatörler"),
            Part::Mods => lib.tr("Mod manager", "Mod yöneticisi"),
            Part::Prefixes => lib.tr("Wine prefixes", "Wine prefixleri"),
            Part::Covers => lib.tr("Covers, info and other", "Kapaklar, bilgiler ve diğer"),
            Part::Cache => lib.tr("Download cache", "İndirme önbelleği"),
        }
    }

    /// A colour per kind, told apart on dark and light themes.
    fn color(self) -> Hsla {
        style::hex(match self {
            Part::Proton => 0x7c8cff,
            Part::Required => 0x2ec4b6,
            Part::Tools => 0xf2a541,
            Part::Layers => 0xef6f9c,
            Part::Dxvk => 0xa78bfa,
            Part::Emulators => 0x5cc66f,
            Part::Mods => 0xff8a5c,
            Part::Prefixes => 0x4fb3e8,
            Part::Covers => 0xc9b458,
            Part::Cache => 0x8a94a6,
        })
    }
}

/// Each kind with its items (name, bytes), biggest first.
pub(super) type Parts = Vec<(Part, Vec<(String, u64)>)>;

/// The folders inside `dir`, each with its size.
fn children(dir: &Path) -> Vec<(String, u64)> {
    std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| {
            (
                e.file_name().to_string_lossy().into_owned(),
                storage::size_of(&e.path()),
            )
        })
        .filter(|(_, b)| *b > 0)
        .collect()
}

/// A downloaded thing's own name, from its folder's.
fn shown_name(folder: String) -> String {
    match folder.as_str() {
        "be" => "BattlEye".into(),
        "eac" => "EasyAntiCheat".into(),
        "optiscaler" => "OptiScaler".into(),
        "reshade" => "ReShade".into(),
        "vksumi" => "vkSumi".into(),
        "vknemu" => "vkNemu".into(),
        "mako" => "MAKO".into(),
        "anr" => "ANR FG".into(),
        "streamline" => "Streamline SDK".into(),
        "dlss-enabler" => "DLSS Enabler".into(),
        id => match arkor_launch::emu::engines().iter().find(|m| m.id == id) {
            Some(m) => m.name.clone(),
            None => folder,
        },
    }
}

/// Measures Arkor's files (blocking: run it in the background).
pub(super) fn measure(prefixes: PathBuf) -> Parts {
    let data = dirs::data_dir().unwrap_or_default().join("arkor");
    let mut parts: Parts = Part::ALL.iter().map(|p| (*p, Vec::new())).collect();
    let mut put = |part: Part, items: Vec<(String, u64)>| {
        if let Some((_, v)) = parts.iter_mut().find(|(p, _)| *p == part) {
            v.extend(items);
        }
    };
    // Proton builds Arkor installed into Steam's folder.
    if let Ok(root) = arkor_launch::proton_dl::install_root() {
        let builds = arkor_launch::tools::installed_protons()
            .into_iter()
            .filter(|(_, p)| p.starts_with(&root))
            .map(|(n, p)| (n, storage::size_of(&p)))
            .collect();
        put(Part::Proton, builds);
    }
    let mut seen = Vec::new();
    for (dir, part) in [
        ("proton", Part::Proton),
        ("components", Part::Required),
        ("umu-database", Part::Required),
        ("tools", Part::Tools),
        ("layers", Part::Layers),
        ("dxvk", Part::Dxvk),
        ("emulators", Part::Emulators),
        ("amethyst", Part::Mods),
    ] {
        seen.push(dir);
        let path = data.join(dir);
        if dir == "amethyst" || dir == "umu-database" {
            let b = storage::size_of(&path);
            if b > 0 {
                put(
                    part,
                    vec![(
                        if dir == "amethyst" {
                            "Amethyst".into()
                        } else {
                            "umu-database".into()
                        },
                        b,
                    )],
                );
            }
        } else if dir == "dxvk" {
            // dxvk/<kind>/<version>
            let mut items = Vec::new();
            for (kind, _) in children(&path) {
                for (v, b) in children(&path.join(&kind)) {
                    items.push((format!("{kind} {v}"), b));
                }
            }
            put(part, items);
        } else {
            // Their folders; the notes Arkor keeps beside them are nothing to list.
            let items = children(&path)
                .into_iter()
                .filter(|(n, _)| path.join(n).is_dir())
                .map(|(n, b)| (shown_name(n), b))
                .collect();
            put(part, items);
        }
    }
    // Everything else Arkor keeps: covers, game info, store lists, logs …
    let rest = children(&data)
        .into_iter()
        .filter(|(n, _)| !seen.contains(&n.as_str()))
        .collect();
    put(Part::Covers, rest);
    put(Part::Prefixes, children(&prefixes));
    if let Some(cache) = dirs::cache_dir() {
        put(Part::Cache, children(&cache.join("arkor")));
    }
    for (_, items) in parts.iter_mut() {
        items.sort_by_key(|(_, b)| std::cmp::Reverse(*b));
    }
    parts
}

/// A ring of `slices` (colour, share of the whole), drawn `size` across.
fn ring(slices: Vec<(Hsla, f32)>, size: f32, track: Hsla) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |bounds, _, window, _| {
            let cx = f32::from(bounds.origin.x) + size / 2.;
            let cy = f32::from(bounds.origin.y) + size / 2.;
            let (outer, inner) = (size / 2., size / 2. - size * 0.15);
            let arc = |from: f32, to: f32, color: Hsla, window: &mut gpui::Window| {
                let tau = std::f32::consts::TAU;
                let steps = (((to - from) * 160.).ceil() as usize).max(2);
                let at = |r: f32, t: f32| {
                    let a = t * tau - tau / 4.;
                    point(px(cx + r * a.cos()), px(cy + r * a.sin()))
                };
                let mut p = PathBuilder::fill();
                p.move_to(at(outer, from));
                for i in 1..=steps {
                    p.line_to(at(outer, from + (to - from) * i as f32 / steps as f32));
                }
                for i in (0..=steps).rev() {
                    p.line_to(at(inner, from + (to - from) * i as f32 / steps as f32));
                }
                p.close();
                if let Ok(path) = p.build() {
                    window.paint_path(path, color);
                }
            };
            arc(0., 0.9999, track, window);
            let gap = if slices.len() > 1 { 0.004 } else { 0. };
            let mut at = 0.;
            for (color, share) in &slices {
                if *share > gap * 2. {
                    arc(at + gap, at + share - gap, *color, window);
                }
                at += share;
            }
        },
    )
    .size(px(size))
    .flex_none()
}

impl Library {
    /// A number with a caption, on its own small card.
    fn size_tile(&self, label: &'static str, value: String, note: String, color: Hsla) -> Div {
        style::card()
            .flex_1()
            .min_w(px(170.))
            .px(px(20.))
            .py(px(16.))
            .flex()
            .flex_col()
            .gap(px(4.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(div().size(px(8.)).rounded_full().bg(color))
                    .child(
                        div()
                            .text_xs()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(pal::muted())
                            .child(label),
                    ),
            )
            .child(
                div()
                    .text_size(px(26.))
                    .font_weight(FontWeight::BOLD)
                    .child(value),
            )
            .child(
                div()
                    .text_xs()
                    .text_color(pal::muted())
                    .truncate()
                    .child(note),
            )
    }

    /// Totals, the ring of kinds with its legend, and the biggest items.
    pub(super) fn storage_charts(
        &mut self,
        parts: &Parts,
        games: u64,
        free: Option<u64>,
        _cx: &mut Context<Self>,
    ) -> Div {
        let total_of = |p: &Part| {
            parts
                .iter()
                .find(|(x, _)| x == p)
                .map_or(0, |(_, v)| v.iter().map(|(_, b)| *b).sum::<u64>())
        };
        let sums: Vec<(Part, u64)> = Part::ALL.iter().map(|p| (*p, total_of(p))).collect();
        let downloaded: u64 = sums
            .iter()
            .filter(|(p, _)| p.downloaded())
            .map(|(_, b)| *b)
            .sum();
        let prefixes = total_of(&Part::Prefixes);
        let other = total_of(&Part::Covers) + total_of(&Part::Cache);
        let all: u64 = sums.iter().map(|(_, b)| *b).sum();
        let count = |p: Part| {
            parts
                .iter()
                .find(|(x, _)| *x == p)
                .map_or(0, |(_, v)| v.len())
        };
        let tr = self.global.language == arkor_core::Language::Tr;
        let n_tools = count(Part::Proton)
            + count(Part::Tools)
            + count(Part::Layers)
            + count(Part::Dxvk)
            + count(Part::Emulators)
            + count(Part::Required)
            + count(Part::Mods);
        let tiles = div()
            .flex()
            .flex_wrap()
            .gap(px(12.))
            .child(self.size_tile(
                self.tr("Downloaded by Arkor", "Arkor'un indirdikleri"),
                storage::human(downloaded),
                if tr {
                    format!("{n_tools} öğe")
                } else {
                    format!("{n_tools} items")
                },
                pal::accent(),
            ))
            .child(self.size_tile(
                self.tr("Wine prefixes", "Wine prefixleri"),
                storage::human(prefixes),
                if tr {
                    format!("{} oyun", count(Part::Prefixes))
                } else {
                    format!("{} games", count(Part::Prefixes))
                },
                Part::Prefixes.color(),
            ))
            .child(
                self.size_tile(
                    self.tr("Covers and cache", "Kapaklar ve önbellek"),
                    storage::human(other),
                    self.tr(
                        "Safe to clear; fetched again",
                        "Silinebilir; yeniden alınır",
                    )
                    .to_string(),
                    Part::Covers.color(),
                ),
            )
            .child(self.size_tile(
                self.tr("Games", "Oyunlar"),
                storage::human(games),
                match free {
                    Some(f) => format!(
                        "{} {}",
                        storage::human(f),
                        self.tr("free on the disk", "diskte boş")
                    ),
                    None => String::new(),
                },
                pal::success(),
            ));
        // The ring and what each colour is.
        let whole = all.max(1) as f32;
        let shown: Vec<(Part, u64)> = sums.iter().copied().filter(|(_, b)| *b > 0).collect();
        let slices = shown
            .iter()
            .map(|(p, b)| (p.color(), *b as f32 / whole))
            .collect();
        let size = 196.;
        let donut = div()
            .relative()
            .size(px(size))
            .flex_none()
            .child(ring(slices, size, pal::text().opacity(0.07)))
            .child(
                div()
                    .absolute()
                    .inset_0()
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .child(
                        div()
                            .text_size(px(24.))
                            .font_weight(FontWeight::BOLD)
                            .child(storage::human(all)),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(pal::muted())
                            .child(self.tr("in all", "toplam")),
                    ),
            );
        let mut legend = div().flex_1().min_w_0().flex().flex_col().gap(px(10.));
        for (p, b) in &shown {
            let share = *b as f32 / whole;
            legend = legend.child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(12.))
                    .child(
                        div()
                            .size(px(10.))
                            .flex_none()
                            .rounded(px(3.))
                            .bg(p.color()),
                    )
                    .child(
                        div()
                            .w(px(200.))
                            .flex_none()
                            .truncate()
                            .text_sm()
                            .child(p.name(self)),
                    )
                    .child(
                        div()
                            .flex_1()
                            .h(px(6.))
                            .rounded_full()
                            .bg(pal::text().opacity(0.06))
                            .child(
                                div()
                                    .h_full()
                                    .rounded_full()
                                    .w(gpui::relative(share.max(0.01)))
                                    .bg(p.color()),
                            ),
                    )
                    .child(
                        div()
                            .w(px(46.))
                            .flex_none()
                            .text_xs()
                            .text_color(pal::muted())
                            .child(format!("%{:.0}", share * 100.)),
                    )
                    .child(
                        div()
                            .w(px(78.))
                            .flex_none()
                            .text_sm()
                            .font_weight(FontWeight::MEDIUM)
                            .child(storage::human(*b)),
                    ),
            );
        }
        let overview = style::card()
            .px(px(24.))
            .py(px(22.))
            .flex()
            .flex_col()
            .gap(px(18.))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(2.))
                    .child(div().text_lg().font_weight(FontWeight::SEMIBOLD).child(self.tr("What Arkor's files take", "Arkor'un dosyalarının kapladığı alan")))
                    .child(div().text_sm().text_color(pal::muted()).child(self.tr(
                        "Programs it downloaded, the games' Wine prefixes and its own covers and cache.",
                        "İndirdiği programlar, oyunların Wine prefixleri ve kendi kapakları ile önbelleği.",
                    ))),
            )
            .child(if shown.is_empty() {
                div().text_sm().text_color(pal::muted()).child(self.tr("Nothing downloaded yet.", "Henüz bir şey indirilmedi."))
            } else {
                div().flex().items_center().gap(px(32.)).child(donut).child(legend)
            });
        // Every item, under its kind, biggest first.
        let mut details = style::card()
            .px(px(24.))
            .py(px(20.))
            .flex()
            .flex_col()
            .gap(px(12.))
            .child(
                div()
                    .text_lg()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(self.tr("Each download", "Tek tek indirilenler")),
            );
        let biggest = parts
            .iter()
            .filter(|(p, _)| p.downloaded())
            .flat_map(|(_, v)| v.iter().map(|(_, b)| *b))
            .max()
            .unwrap_or(1)
            .max(1);
        let mut any = false;
        for (p, items) in parts
            .iter()
            .filter(|(p, v)| p.downloaded() && !v.is_empty())
        {
            any = true;
            let sum: u64 = items.iter().map(|(_, b)| *b).sum();
            details = details.child(
                div()
                    .pt(px(6.))
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(div().size(px(8.)).rounded_full().bg(p.color()))
                    .child(
                        div()
                            .text_sm()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(p.name(self)),
                    )
                    .child(div().text_xs().text_color(pal::muted()).child(format!(
                        "{} · {}",
                        items.len(),
                        storage::human(sum)
                    ))),
            );
            for (name, b) in items.iter().take(8) {
                details = details.child(
                    div()
                        .pl(px(16.))
                        .flex()
                        .items_center()
                        .gap(px(12.))
                        .child(
                            div()
                                .w(px(240.))
                                .flex_none()
                                .truncate()
                                .text_sm()
                                .text_color(pal::text_soft())
                                .child(name.clone()),
                        )
                        .child(
                            div()
                                .flex_1()
                                .h(px(8.))
                                .rounded_full()
                                .bg(pal::text().opacity(0.06))
                                .child(
                                    div()
                                        .h_full()
                                        .rounded_full()
                                        .w(gpui::relative((*b as f32 / biggest as f32).max(0.006)))
                                        .bg(p.color().opacity(0.85)),
                                ),
                        )
                        .child(
                            div()
                                .w(px(78.))
                                .flex_none()
                                .text_sm()
                                .text_color(pal::muted())
                                .child(storage::human(*b)),
                        ),
                );
            }
            if items.len() > 8 {
                details =
                    details.child(div().pl(px(16.)).text_xs().text_color(pal::muted()).child(
                        format!("+{} {}", items.len() - 8, self.tr("more", "tane daha")),
                    ));
            }
        }
        div()
            .flex()
            .flex_col()
            .gap(px(20.))
            .child(tiles)
            .child(overview)
            .when(any, |d| d.child(details))
    }
}

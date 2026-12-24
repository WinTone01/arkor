//! Disk space on the System page: the disks, what each game takes (biggest first) and the
//! leftovers that can go, each deleted with a second press.

use std::path::PathBuf;

use arkor_launch::storage::{self, Disk, Leftover};
use gpui::{Context, Div, div, prelude::*, px};

use super::style::{self, pal};
use super::{Library, widgets};

/// Disks, games by size (name, folder, bytes), leftovers, Arkor's own files.
type Measured = (
    Vec<Disk>,
    Vec<(String, PathBuf, u64)>,
    Vec<Leftover>,
    super::storage_chart::Parts,
);

#[derive(Default)]
pub(super) struct StorageUi {
    /// What was measured (in the background).
    data: Option<Measured>,
    loading: bool,
    /// The leftover asked about once (deleted on the second press).
    confirm: Option<PathBuf>,
}

impl Library {
    fn storage_scan(&mut self, cx: &mut Context<Self>) {
        if self.storage.loading || cfg!(test) {
            return;
        }
        self.storage.loading = true;
        let mut paths = vec![
            dirs::home_dir().unwrap_or_default(),
            self.global.games_dir(),
        ];
        let prefixes = self.global.prefixes_dir();
        paths.push(prefixes.clone());
        let bg = cx.background_executor().clone();
        cx.spawn(async move |this, cx| {
            let data = bg
                .spawn(async move {
                    let games = storage::game_sizes();
                    // The disks the games are on, too.
                    paths.extend(games.iter().map(|(_, dir, _)| dir.clone()));
                    (
                        storage::disks(&paths),
                        games,
                        storage::leftovers(),
                        super::storage_chart::measure(prefixes),
                    )
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                this.storage.data = Some(data);
                this.storage.loading = false;
                cx.notify();
            });
        })
        .detach();
    }

    /// The free space on the games' disk, once measured ("186 GB").
    pub(super) fn storage_free(&mut self, cx: &mut Context<Self>) -> Option<String> {
        if self.storage.data.is_none() {
            self.storage_scan(cx);
        }
        let (disks, _, _, _) = self.storage.data.as_ref()?;
        let games = self.global.games_dir();
        let disk = storage::disk_of(disks, &games).or(disks.first())?;
        Some(storage::human(disk.free))
    }

    pub(super) fn render_storage(&mut self, cx: &mut Context<Self>) -> Div {
        if self.storage.data.is_none() {
            self.storage_scan(cx);
        }
        let Some((disks, games, leftovers, parts)) = self.storage.data.clone() else {
            return style::card()
                .p(px(24.))
                .child(widgets::label(self.tr("Measuring…", "Ölçülüyor…")));
        };
        // The games' disk on top, as a bar of games and other files.
        let games_dir = self.global.games_dir();
        let main = storage::disk_of(&disks, &games_dir).or(disks.first()).cloned();
        let games_on = |d: &Disk| -> u64 {
            games
                .iter()
                .filter(|(_, dir, _)| storage::disk_of(&disks, dir) == Some(d))
                .map(|(_, _, b)| *b)
                .sum()
        };
        let line = pal::glass_spec().border;
        let mut card = style::card().flex().flex_col().px(px(24.)).py(px(20.)).gap(px(14.));
        if let Some(d) = &main {
            let used = d.size.saturating_sub(d.free);
            let on_disk = games_on(d).min(used);
            let other = used - on_disk;
            let total = d.size.max(1) as f32;
            let tr = self.global.language == arkor_core::Language::Tr;
            card = card
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(
                            div()
                                .text_lg()
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .text_color(pal::text())
                                .child(if tr {
                                    format!("{} kullanılıyor", storage::human(used))
                                } else {
                                    format!("{} used", storage::human(used))
                                }),
                        )
                        .child(div().text_sm().text_color(pal::muted()).child(format!(
                            "{} {}  /  {}",
                            storage::human(d.free),
                            self.tr("free", "boş"),
                            storage::human(d.size)
                        ))),
                )
                .child(
                    div()
                        .flex()
                        .h(px(10.))
                        .rounded_full()
                        .overflow_hidden()
                        .bg(pal::text().opacity(0.08))
                        .child(div().h_full().w(gpui::relative(on_disk as f32 / total)).bg(
                            if used as f32 / total > 0.9 { pal::danger() } else { pal::accent() },
                        ))
                        .child(
                            div()
                                .h_full()
                                .w(gpui::relative(other as f32 / total))
                                .bg(pal::muted().opacity(0.6)),
                        ),
                )
                .child(div().text_sm().text_color(pal::muted()).child(format!(
                    "{} {}  ·  {} {}",
                    self.tr("Games", "Oyunlar"),
                    storage::human(on_disk),
                    self.tr("Other files", "Diğer dosyalar"),
                    storage::human(other)
                )));
        }
        card = card.child(
            div().border_t_1().border_color(line).child(style::row(
                self.tr("Install folder", "Kurulum klasörü"),
                games_dir.display().to_string(),
                Some(
                    style::go_button("st-folder", self.tr("Settings", "Ayarlar"))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.open(Some("settings#general"));
                            cx.notify();
                        }))
                        .into_any_element(),
                ),
            )),
        );
        // Other disks, one line each.
        for d in disks.iter().filter(|d| Some(&d.mount) != main.as_ref().map(|m| &m.mount)) {
            card = card.child(div().border_t_1().border_color(line).child(style::row(
                d.mount.display().to_string(),
                format!(
                    "{} {}  ·  {} {}  /  {}",
                    self.tr("Games", "Oyunlar"),
                    storage::human(games_on(d)),
                    storage::human(d.free),
                    self.tr("free", "boş"),
                    storage::human(d.size)
                ),
                None,
            )));
        }
        if !games.is_empty() {
            let biggest = games[0].2.max(1);
            card = card.child(
                div()
                    .border_t_1()
                    .border_color(line)
                    .pt(px(14.))
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .child(self.tr("Games by size", "Boyutlarına göre oyunlar")),
            );
            for (name, dir, bytes) in games.iter().take(15) {
                let dir = dir.clone();
                card = card.child(
                    div()
                        .id(gpui::SharedString::from(format!("st-{name}")))
                        .flex()
                        .items_center()
                        .gap_3()
                        .cursor_pointer()
                        .child(div().w(px(220.)).truncate().text_sm().child(name.clone()))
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
                                        .w(gpui::relative(*bytes as f32 / biggest as f32))
                                        .bg(pal::accent()),
                                ),
                        )
                        .child(
                            div()
                                .w(px(80.))
                                .text_sm()
                                .text_color(pal::muted())
                                .child(storage::human(*bytes)),
                        )
                        .on_click(move |_, _, _| {
                            let _ = std::process::Command::new("xdg-open").arg(&dir).spawn();
                        }),
                );
            }
        }
        let left_total: u64 = leftovers.iter().map(|l| l.bytes).sum();
        card = card.child(div().border_t_1().border_color(line).child(style::row(
            self.tr("Files no longer used", "Artık kullanılmayan dosyalar"),
            if leftovers.is_empty() {
                self.tr("Nothing left over.", "Artık bir şey yok.")
            } else {
                self.tr(
                    "Before deleting, check which game they belonged to.",
                    "Silmeden önce hangi oyuna ait olduğunu kontrol et.",
                )
            },
            (left_total > 0).then(|| style::tag(storage::human(left_total), pal::accent_light()).into_any_element()),
        )));
        for (ix, l) in leftovers.into_iter().enumerate() {
            let what = match l.kind {
                "prefix" => self.tr(
                    "Wine prefix of a game no longer in the library",
                    "Artık kütüphanede olmayan bir oyunun Wine prefix'i",
                ),
                "installers" => self.tr(
                    "Launcher installers kept after they ran",
                    "Çalıştıktan sonra saklanan başlatıcı kurulum dosyaları",
                ),
                _ => self.tr(
                    "Sandbox folder of a removed game",
                    "Kaldırılmış bir oyunun yalıtım klasörü",
                ),
            };
            let asked = self.storage.confirm.as_ref() == Some(&l.path);
            let item = l.clone();
            card = card.child(
                div()
                    .flex()
                    .items_center()
                    .gap_3()
                    .child(style::icon("trash-2", 14., pal::muted()))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .child(
                                div()
                                    .text_sm()
                                    .child(format!("{what} · {}", storage::human(l.bytes))),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(pal::muted())
                                    .truncate()
                                    .child(l.path.display().to_string()),
                            ),
                    )
                    .child(
                        widgets::chip(
                            ("st-del", ix),
                            if asked {
                                self.tr("Sure? Press again", "Emin misin? Tekrar bas")
                            } else {
                                self.tr("Delete", "Sil")
                            },
                            asked,
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if this.storage.confirm.as_ref() != Some(&item.path) {
                                this.storage.confirm = Some(item.path.clone());
                            } else {
                                this.storage.confirm = None;
                                match storage::remove(&item) {
                                    Ok(()) => this.storage.data = None,
                                    Err(e) => this.status = Some(format!("{e:#}").into()),
                                }
                            }
                            cx.notify();
                        })),
                    ),
            );
        }
        let card = card.child(div().flex().child(
            widgets::chip("st-again", self.tr("Measure again", "Yeniden ölç"), false).on_click(
                cx.listener(|this, _, _, cx| {
                    this.storage.data = None;
                    cx.notify();
                }),
            ),
        ));
        let game_bytes = games.iter().map(|(_, _, b)| *b).sum();
        let charts = self.storage_charts(&parts, game_bytes, main.as_ref().map(|d| d.free), cx);
        div()
            .flex()
            .flex_col()
            .gap(px(20.))
            .child(charts)
            .child(
                div()
                    .pt(px(4.))
                    .text_lg()
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .child(self.tr("Disks and games", "Diskler ve oyunlar")),
            )
            .child(card)
    }
}

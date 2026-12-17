//! The Backups page (from the sidebar): Arkor's own backups (settings, game profiles and the
//! library in one file), going back to one of them, when they are made by themselves, and
//! keeping the same library on several computers.

use std::path::PathBuf;
use std::time::SystemTime;

use gpui::prelude::FluentBuilder;
use gpui::{AnyElement, Context, Div, FontWeight, Hsla, div, prelude::*, px};

use super::Library;
use super::style::{self, pal};
use super::widgets;

/// One backup file in the backup folder.
struct BackupFile {
    path: PathBuf,
    at: SystemTime,
    size: u64,
    /// Made by itself (`arkor-auto-…`), not with "Back up now".
    auto: bool,
}

/// Every Arkor backup in `dir`, the newest first.
fn backup_files(dir: &std::path::Path) -> Vec<BackupFile> {
    let mut out: Vec<BackupFile> = std::fs::read_dir(dir)
        .ok()
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().to_string();
            if !(name.starts_with("arkor-") && name.ends_with(".tar.gz")) {
                return None;
            }
            let m = e.metadata().ok()?;
            m.is_file().then(|| BackupFile {
                path: e.path(),
                at: m.modified().unwrap_or(SystemTime::UNIX_EPOCH),
                size: m.len(),
                auto: name.starts_with("arkor-auto-"),
            })
        })
        .collect();
    out.sort_by(|a, b| b.at.cmp(&a.at));
    out
}

/// `20261218-004712` in a file name as `18.12.2026 00:47`.
fn stamp_text(path: &std::path::Path) -> Option<String> {
    let name = path.file_name()?.to_string_lossy().to_string();
    let stem = name.strip_suffix(".tar.gz")?;
    let stamp = stem.rsplit('-').take(2).collect::<Vec<_>>();
    let (time, date) = (stamp.first()?, stamp.get(1)?);
    if date.len() != 8 || time.len() < 4 || !date.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    Some(format!(
        "{}.{}.{} {}:{}",
        &date[6..8],
        &date[4..6],
        &date[0..4],
        &time[0..2],
        &time[2..4]
    ))
}

impl Library {
    fn backup_ago(&self, at: SystemTime) -> String {
        let secs = at.elapsed().map(|d| d.as_secs()).unwrap_or(0);
        super::game_page::ago(secs, self.global.language)
    }

    fn backup_schedule_text(&self) -> &'static str {
        match self.global.backup.every_days {
            0 => self.tr("Off", "Kapalı"),
            1 => self.tr("Daily", "Günlük"),
            7 => self.tr("Weekly", "Haftalık"),
            30 => self.tr("Monthly", "Aylık"),
            _ => self.tr("On", "Açık"),
        }
    }

    pub(super) fn render_backups_page(&mut self, cx: &mut Context<Self>) -> Div {
        let dir = self.global.backup.dest_dir();
        let files = backup_files(&dir);
        let now = style::icon_label_button(
            "backup-now",
            "hard-drive",
            self.tr("Back up now", "Şimdi yedekle"),
            true,
        )
        .on_click(cx.listener(|this, _, _, cx| this.backup_now(cx)))
        .into_any_element();
        div()
            .flex()
            .flex_col()
            .gap(px(24.))
            .child(style::page_head(
                self.tr("Backups", "Yedekler"),
                self.tr(
                    "Your settings, game profiles and library in one file. If something goes wrong, go back to one of them here.",
                    "Ayarların, oyun profillerin ve kütüphanen tek bir dosyada. Bir şey ters giderse buradan birine geri dönersin.",
                ),
                Some(now),
            ))
            .child(self.backup_hero(&files))
            .children(self.restore_confirm(cx))
            .child(self.backup_list(&files, cx))
            .child(self.backup_auto(cx))
            .child(self.backup_sync(cx))
            .child(style::note(
                self.tr("And game saves?", "Peki oyun kayıtları?"),
                self.tr(
                    "Saves are backed up per game: open a game, then Saves. Your games themselves are not copied here.",
                    "Kayıtlar oyun oyun yedeklenir: bir oyunu aç, sonra Kayıtlar. Oyunların kendisi buraya kopyalanmaz.",
                ),
            ))
    }

    /// Where things stand: the last backup, how many, how big, and whether it is automatic.
    fn backup_hero(&self, files: &[BackupFile]) -> Div {
        let last = files.first();
        let (title, tint): (String, Hsla) = match last {
            Some(f) => (
                format!("{} {}", self.tr("Last backup:", "Son yedek:"), self.backup_ago(f.at)),
                pal::success(),
            ),
            None => (
                self.tr("No backup yet", "Henüz yedeğin yok").to_string(),
                pal::warning(),
            ),
        };
        let sub = if self.global.backup.every_days == 0 {
            self.tr(
                "Automatic backups are off. Turn them on below, or back up now.",
                "Otomatik yedekleme kapalı. Aşağıdan aç ya da şimdi yedekle.",
            )
            .to_string()
        } else {
            match self.global.language {
                arkor_core::profile::Language::Tr => format!(
                    "Otomatik yedekleme: {}, son {} yedek saklanır.",
                    self.backup_schedule_text().to_lowercase(),
                    self.global.backup.keep
                ),
                _ => format!(
                    "Automatic backups: {}, the last {} are kept.",
                    self.backup_schedule_text().to_lowercase(),
                    self.global.backup.keep
                ),
            }
        };
        let total: u64 = files.iter().map(|f| f.size).sum();
        let tile = |label: &'static str, value: String| {
            div()
                .flex_1()
                .min_w(px(120.))
                .flex()
                .flex_col()
                .gap(px(2.))
                .child(
                    div()
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(pal::muted())
                        .child(label.to_uppercase()),
                )
                .child(
                    div()
                        .text_size(px(22.))
                        .font_weight(FontWeight::BOLD)
                        .text_color(pal::text())
                        .child(value),
                )
        };
        let dir = self.global.backup.dest_dir();
        style::card()
            .p(px(24.))
            .flex()
            .flex_col()
            .gap(px(22.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(18.))
                    .child(style::icon_tile(
                        if last.is_some() { "shield-check" } else { "shield-alert" },
                        56.,
                        tint,
                    ))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap(px(4.))
                            .child(
                                div()
                                    .text_size(px(20.))
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(pal::text())
                                    .child(title),
                            )
                            .child(div().text_sm().text_color(pal::muted()).child(sub)),
                    )
                    .child(
                        style::icon_label_button(
                            "backup-open-dir",
                            "folder-open",
                            self.tr("Open folder", "Klasörü aç"),
                            false,
                        )
                        .on_click(move |_, _, _| {
                            let _ = std::fs::create_dir_all(&dir);
                            let _ = std::process::Command::new("xdg-open").arg(&dir).spawn();
                        }),
                    ),
            )
            .child(div().h(px(1.)).bg(pal::glass_spec().border))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap(px(16.))
                    .child(tile(self.tr("Backups", "Yedekler"), files.len().to_string()))
                    .child(tile(
                        self.tr("Total size", "Toplam boyut"),
                        arkor_launch::progress::human_bytes(total),
                    ))
                    .child(tile(
                        self.tr("Automatic", "Otomatik"),
                        self.backup_schedule_text().to_string(),
                    ))
                    .child(tile(
                        self.tr("Sync", "Eşitleme"),
                        if self.global.sync.folder.is_some() || self.global.sync.rclone.is_some() {
                            self.tr("On", "Açık")
                        } else {
                            self.tr("Off", "Kapalı")
                        }
                        .to_string(),
                    )),
            )
    }

    /// Asked before a backup replaces the current settings and library.
    fn restore_confirm(&self, cx: &mut Context<Self>) -> Option<Div> {
        let file = self.restore_pending.clone()?;
        let when = stamp_text(&file).unwrap_or_else(|| {
            file.file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_default()
        });
        Some(
            style::card()
                .p(px(20.))
                .border_color(pal::warning())
                .flex()
                .items_center()
                .gap(px(16.))
                .child(style::icon_tile("triangle-alert", 44., pal::warning()))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .gap(px(4.))
                        .child(
                            div()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(pal::text())
                                .child(format!(
                                    "{} {when}",
                                    self.tr("Go back to the backup of", "Şu tarihteki yedeğe dön:")
                                )),
                        )
                        .child(div().text_sm().text_color(pal::muted()).child(self.tr(
                            "Your current settings and library are replaced. Back up now first if you may want them again.",
                            "Şimdiki ayarların ve kütüphanen bununla değişir. Geri istersen önce şimdi yedekle.",
                        ))),
                )
                .child(
                    style::button("restore-no", self.tr("Cancel", "Vazgeç"), false).on_click(
                        cx.listener(|this, _, _, cx| {
                            this.restore_pending = None;
                            cx.notify();
                        }),
                    ),
                )
                .child(
                    style::button("restore-yes", self.tr("Restore", "Geri yükle"), true).on_click(
                        cx.listener(move |this, _, _, cx| {
                            let result = arkor_core::backup::restore(&file);
                            this.restore_pending = None;
                            if result.is_ok() {
                                this.global =
                                    arkor_core::Global::load_or_import().unwrap_or_default();
                                this.reload_games();
                                this.status =
                                    Some(this.tr("Backup restored", "Yedek geri yüklendi").into());
                            }
                            this.report(result);
                            cx.notify();
                        }),
                    ),
                ),
        )
    }

    /// The backups in the folder, newest first, each one a click from going back to it.
    fn backup_list(&self, files: &[BackupFile], cx: &mut Context<Self>) -> Div {
        let mut rows: Vec<AnyElement> = Vec::new();
        for (ix, f) in files.iter().take(10).enumerate() {
            let when = stamp_text(&f.path).unwrap_or_else(|| self.backup_ago(f.at));
            let kind = if f.auto {
                self.tr("Automatic", "Otomatik")
            } else {
                self.tr("Made by you", "Elle alınan")
            };
            let path = f.path.clone();
            rows.push(
                div()
                    .flex()
                    .items_center()
                    .gap(px(14.))
                    .py(px(12.))
                    .child(style::icon_tile(
                        if f.auto { "clock" } else { "archive" },
                        40.,
                        pal::accent(),
                    ))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap(px(2.))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(8.))
                                    .child(
                                        div()
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(pal::text())
                                            .child(when),
                                    )
                                    .when(ix == 0, |d| {
                                        d.child(style::tag(
                                            self.tr("Newest", "En yeni"),
                                            pal::success(),
                                        ))
                                    }),
                            )
                            .child(div().text_sm().text_color(pal::muted()).child(format!(
                                "{kind}  ·  {}  ·  {}",
                                arkor_launch::progress::human_bytes(f.size),
                                self.backup_ago(f.at)
                            ))),
                    )
                    .child(
                        style::go_button(("backup-restore", ix), self.tr("Restore", "Geri yükle"))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.restore_pending = Some(path.clone());
                                cx.notify();
                            })),
                    )
                    .into_any_element(),
            );
        }
        if rows.is_empty() {
            rows.push(
                div()
                    .py(px(18.))
                    .text_sm()
                    .text_color(pal::muted())
                    .child(self.tr(
                        "No backup in the folder yet. \"Back up now\" makes the first one.",
                        "Klasörde henüz yedek yok. İlkini \"Şimdi yedekle\" oluşturur.",
                    ))
                    .into_any_element(),
            );
        }
        let more = files.len().saturating_sub(10);
        div()
            .flex()
            .flex_col()
            .gap(px(12.))
            .child(style::rows_card(
                Some(self.tr("Your backups", "Yedeklerin").into()),
                rows,
            ))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(12.))
                    .child(
                        style::icon_label_button(
                            "backup-restore-file",
                            "file-up",
                            self.tr("Restore from another file…", "Başka bir dosyadan geri yükle…"),
                            false,
                        )
                        .on_click(cx.listener(|this, _, _, cx| {
                            let title = this.tr("Choose an Arkor backup", "Bir Arkor yedeği seç");
                            this.prompt_path(false, title, cx, |this, path, _| {
                                this.restore_pending = Some(path)
                            });
                        })),
                    )
                    .when(more > 0, |d| {
                        d.child(div().text_sm().text_color(pal::muted()).child(
                            match self.global.language {
                                arkor_core::profile::Language::Tr => {
                                    format!("Klasörde {more} eski yedek daha var.")
                                }
                                _ => format!("{more} older backups are in the folder."),
                            },
                        ))
                    }),
            )
    }

    /// When backups are made by themselves, how many are kept, where, and with what.
    fn backup_auto(&self, cx: &mut Context<Self>) -> Div {
        let b = self.global.backup.clone();
        let every = |ix: usize, days: u32, label: &'static str, cx: &mut Context<Self>| {
            widgets::chip(("backup-every", ix), label, b.every_days == days).on_click(cx.listener(
                move |this, _, _, cx| {
                    this.global.backup.every_days = days;
                    this.save();
                    cx.notify();
                },
            ))
        };
        let chips = div()
            .flex()
            .flex_wrap()
            .gap_2()
            .child(every(0, 0, self.tr("Off", "Kapalı"), cx))
            .child(every(1, 1, self.tr("Daily", "Günlük"), cx))
            .child(every(2, 7, self.tr("Weekly", "Haftalık"), cx))
            .child(every(3, 30, self.tr("Monthly", "Aylık"), cx));
        let mut rows = vec![
            style::row(
                self.tr("How often", "Ne sıklıkla"),
                self.tr(
                    "Checked when Arkor starts; a backup is made when one is due.",
                    "Arkor açılırken bakılır; zamanı geldiyse yedek alınır.",
                ),
                Some(chips.into_any_element()),
            )
            .into_any_element(),
        ];
        if b.every_days > 0 {
            rows.push(
                style::row(
                    self.tr("How many to keep", "Kaç tane saklansın"),
                    self.tr(
                        "Older automatic backups are deleted. The ones you make are kept.",
                        "Daha eski otomatik yedekler silinir. Senin aldıkların kalır.",
                    ),
                    Some(
                        widgets::stepper_control(
                            b.keep.to_string(),
                            widgets::step_button("keep-", "−").on_click(cx.listener(
                                |this, _, _, cx| {
                                    this.global.backup.keep =
                                        this.global.backup.keep.saturating_sub(1).max(1);
                                    this.save();
                                    cx.notify();
                                },
                            )),
                            widgets::step_button("keep+", "+").on_click(cx.listener(
                                |this, _, _, cx| {
                                    this.global.backup.keep = (this.global.backup.keep + 1).min(50);
                                    this.save();
                                    cx.notify();
                                },
                            )),
                        )
                        .into_any_element(),
                    ),
                )
                .into_any_element(),
            );
        }
        rows.push(
            style::row(
                self.tr("Backup folder", "Yedek klasörü"),
                b.dest_dir().display().to_string(),
                Some(
                    style::go_button("backup-dest", self.tr("Change", "Değiştir"))
                        .on_click(cx.listener(|this, _, _, cx| {
                            let title = this.tr("Choose the backup folder", "Yedek klasörünü seç");
                            this.prompt_path(true, title, cx, |this, path, _| {
                                this.global.backup.dest = Some(path);
                                this.save();
                            });
                        }))
                        .into_any_element(),
                ),
            )
            .into_any_element(),
        );
        rows.push(
            style::row(
                self.tr("Include Arkor's prefixes", "Arkor'un prefix'lerini de ekle"),
                self.tr(
                    "Only for \"Back up now\". Game installs inside them make the file large.",
                    "Yalnızca \"Şimdi yedekle\" için. İçlerindeki oyun kurulumları dosyayı büyütür.",
                ),
                Some(
                    widgets::switch(self.backup_prefixes)
                        .id("backup-prefixes")
                        .cursor_pointer()
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.backup_prefixes = !this.backup_prefixes;
                            cx.notify();
                        }))
                        .into_any_element(),
                ),
            )
            .into_any_element(),
        );
        style::rows_card(
            Some(self.tr("Automatic backups", "Otomatik yedekleme").into()),
            rows,
        )
    }

    /// The same statuses, ratings and play time on every computer.
    fn backup_sync(&mut self, cx: &mut Context<Self>) -> Div {
        let folder = self.global.sync.folder.clone();
        let remote = self.field(
            "sync-rclone",
            |this| this.global.sync.rclone.clone().unwrap_or_default(),
            "gdrive:arkor",
            cx,
            |this, text| {
                let t = text.trim();
                this.global.sync.rclone = (!t.is_empty()).then(|| t.to_string());
                let r = this.global.save();
                this.report(r);
            },
        );
        let folder_right = div()
            .flex()
            .flex_none()
            .items_center()
            .gap_2()
            .child(
                style::go_button(
                    "sync-folder",
                    if folder.is_some() {
                        self.tr("Change", "Değiştir")
                    } else {
                        self.tr("Choose", "Seç")
                    },
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    let title = this.tr("The shared folder", "Ortak klasör");
                    this.prompt_path(true, title, cx, |this, dir, cx| {
                        this.global.sync.folder = Some(dir);
                        let r = this.global.save();
                        this.report(r);
                        this.sync_now(cx);
                        cx.notify();
                    });
                })),
            )
            .when(folder.is_some(), |d| {
                d.child(
                    style::button("sync-folder-off", self.tr("Stop", "Kapat"), false).on_click(
                        cx.listener(|this, _, _, cx| {
                            this.global.sync.folder = None;
                            let r = this.global.save();
                            this.report(r);
                            cx.notify();
                        }),
                    ),
                )
            });
        let rows = vec![
            style::row(
                self.tr("Shared folder", "Ortak klasör"),
                match &folder {
                    Some(f) => f.display().to_string(),
                    None => self
                        .tr(
                            "A folder every computer sees: Syncthing, Dropbox, Nextcloud, a network drive.",
                            "Her bilgisayarın gördüğü bir klasör: Syncthing, Dropbox, Nextcloud, ağ sürücüsü.",
                        )
                        .to_string(),
                },
                Some(folder_right.into_any_element()),
            )
            .into_any_element(),
            style::row(
                self.tr("Or a cloud (rclone)", "Ya da bir bulut (rclone)"),
                self.tr(
                    "A remote set up with `rclone config` and a folder in it. Used when no shared folder is chosen.",
                    "`rclone config` ile kurulmuş bir uzak alan ve içinde bir klasör. Ortak klasör seçili değilse kullanılır.",
                ),
                Some(div().w(px(220.)).flex_none().child(remote).into_any_element()),
            )
            .into_any_element(),
            style::row(
                self.tr("Sync now", "Şimdi eşitle"),
                self.tr(
                    "Arkor also syncs by itself when it starts.",
                    "Arkor açılırken de kendiliğinden eşitler.",
                ),
                Some(
                    style::go_button("sync-now", self.tr("Sync", "Eşitle"))
                        .on_click(cx.listener(|this, _, _, cx| this.sync_now(cx)))
                        .into_any_element(),
                ),
            )
            .into_any_element(),
        ];
        div()
            .flex()
            .flex_col()
            .gap(px(10.))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(4.))
                    .child(
                        div()
                            .text_lg()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(pal::text())
                            .child(self.tr("Sync between computers", "Bilgisayarlar arası eşitleme")),
                    )
                    .child(div().text_sm().text_color(pal::muted()).child(self.tr(
                        "Statuses, ratings, favourites, categories, notes and play time stay the same on all your computers (or both sides of a dual boot). Games and saves are not copied.",
                        "Durumlar, puanlar, favoriler, kategoriler, notlar ve oynama süresi bütün bilgisayarlarında aynı kalır (ya da çift önyüklemenin iki tarafında). Oyunlar ve kayıtlar kopyalanmaz.",
                    ))),
            )
            .child(style::rows_card(None, rows))
    }
}

#[cfg(test)]
mod tests {
    use super::stamp_text;
    use std::path::Path;

    #[test]
    fn stamps_read_as_dates() {
        assert_eq!(
            stamp_text(Path::new("/x/arkor-manual-20261218-004712.tar.gz")).as_deref(),
            Some("18.12.2026 00:47")
        );
        assert_eq!(
            stamp_text(Path::new("/x/arkor-auto-20260101-2359.tar.gz")).as_deref(),
            Some("01.01.2026 23:59")
        );
        assert_eq!(stamp_text(Path::new("/x/other.tar.gz")), None);
    }
}

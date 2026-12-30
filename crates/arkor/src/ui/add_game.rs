//! "Add game": add a game by hand (like Faugus), pick one Arkor found in other launchers,
//! import one from an existing Wine prefix, or install a third-party launcher.

use std::path::PathBuf;

use arkor_core::library::{GameKind, NewGame};
use arkor_core::profile::Sandbox;
use arkor_core::{GameId, Store};
use arkor_launch::launchers::{self, LAUNCHERS};
use arkor_launch::start::{self, PrefixTool};
use arkor_stores::Detected;
use arkor_stores::prefix::{self, Candidate};
use gpui::prelude::FluentBuilder;
use gpui::{Context, Div, FontWeight, PathPromptOptions, SharedString, Window, div, prelude::*, px};

use super::Library;
use super::widgets::{self, theme::*};

/// Sections of the Add game page, most used first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(super) enum AddTab {
    #[default]
    Found,
    Manual,
    Prefix,
    /// Games an emulator plays, from ROM folders.
    Roms,
    Launcher,
}

/// What Arkor does in the prefix of a game that is not added yet.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Working {
    Creating,
    Installing,
}

#[derive(Default)]
pub(super) struct AddState {
    pub(super) tab: AddTab,
    /// A way of adding is open; otherwise the page shows the ways as cards.
    pub(super) open: bool,
    kind_linux: bool,
    exe: Option<PathBuf>,
    prefix: Option<PathBuf>,
    /// Run the installer and the game in the sandbox.
    pub(super) sandbox: Sandbox,
    detected: Option<Vec<Detected>>,
    detect_errors: Vec<String>,
    detecting: bool,
    import_prefix: Option<PathBuf>,
    candidates: Vec<Candidate>,
    scanning: bool,
    error: Option<String>,
    /// What runs in the new game's prefix now: it is being made, or an installer.
    working: Option<Working>,
    /// The programs found in the new game's prefix, to choose the game from.
    programs: Option<Vec<Candidate>>,
    /// Found games the user switched off (by their place in `detected`).
    skip: std::collections::HashSet<usize>,
}

impl Library {
    pub(super) fn prompt_path(
        &mut self,
        directories: bool,
        title: &'static str,
        cx: &mut Context<Self>,
        then: impl FnOnce(&mut Self, PathBuf, &mut Context<Self>) + 'static,
    ) {
        let rx = cx.prompt_for_paths(PathPromptOptions {
            files: !directories,
            directories,
            multiple: false,
            prompt: Some(title.into()),
        });
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(paths))) = rx.await else {
                return;
            };
            let Some(path) = paths.into_iter().next() else {
                return;
            };
            let _ = this.update(cx, |this, cx| {
                then(this, path, cx);
                cx.notify();
            });
        })
        .detach();
    }

    /// Adds `new` to the library, saves, and opens the new game's page.
    pub(super) fn add_to_library(
        &mut self,
        new: NewGame,
        cx: &mut Context<Self>,
    ) -> Option<GameId> {
        let id = self.add_entry(new, cx)?;
        self.add = AddState {
            detected: self.add.detected.take(),
            ..AddState::default()
        };
        self.select_game(&id, cx);
        // A cover from SteamGridDB when it knows the game by exactly this name.
        self.auto_cover(&id.id, cx);
        Some(id)
    }

    /// Adds `new` to the library with the defaults for new games, and saves.
    pub(super) fn add_entry(&mut self, new: NewGame, cx: &mut Context<Self>) -> Option<GameId> {
        let id = self.library.add(new);
        // Favourite, category and play time the other launcher knew.
        if !cfg!(test) {
            arkor_stores::carry::carry_over(&mut self.library, &id);
        }
        let result = self.library.save();
        if let Err(e) = result {
            self.add.error = Some(format!("{e:#}"));
            cx.notify();
            return None;
        }
        let id = GameId::new(Store::Local, id);
        // New games start with the defaults from Settings → Game defaults.
        if self.global.defaults != Default::default() {
            let mut profile = arkor_core::Profile::load(&id).unwrap_or_default();
            self.global.defaults.apply_to(&mut profile);
            if let Err(e) = profile.save(&id) {
                self.add.error = Some(format!("{e:#}"));
            }
        }
        self.reload_games();
        Some(id)
    }

    fn add_manual(&mut self, cx: &mut Context<Self>) {
        let name = self.field_text("add-name", cx).unwrap_or_default();
        let args = self.field_text("add-args", cx).unwrap_or_default();
        let Some(exe) = self.add.exe.clone() else {
            return;
        };
        let name = if name.trim().is_empty() {
            prefix::suggested_name(&exe)
        } else {
            name
        };
        // A game an emulator plays: through its emulator (the sandbox would hide the
        // emulator's own settings; its row says so).
        if let Some(mut new) = arkor_launch::emu::games::new_game_for(&exe) {
            if !self
                .field_text("add-name", cx)
                .unwrap_or_default()
                .trim()
                .is_empty()
            {
                new.name = name;
            }
            self.add_to_library(new, cx);
            return;
        }
        let mut new = NewGame::windows(name, exe);
        if self.add.kind_linux {
            new.kind = GameKind::Linux;
        } else {
            new.prefix = self.add.prefix.clone();
        }
        new.args = arkor_core::profile::shell_words(&args);
        let sandbox = self.add.sandbox.clone();
        if self.add_to_library(new, cx).is_some() && sandbox.enabled {
            self.profile.sandbox = sandbox;
            self.save();
        }
    }

    /// The prefix of the game being added: the chosen one, or a new folder called after it.
    fn add_prefix_dir(&self, installer: Option<&std::path::Path>, cx: &mut Context<Self>) -> PathBuf {
        if let Some(p) = &self.add.prefix {
            return p.clone();
        }
        let typed = self.field_text("add-name", cx).unwrap_or_default();
        let name = if !typed.trim().is_empty() {
            typed
        } else {
            // `Setup.exe` says nothing: its folder usually does.
            self.add
                .exe
                .as_deref()
                .or(installer)
                .map(prefix::suggested_name)
                .unwrap_or_default()
        };
        start::new_prefix_dir(&self.global.prefixes_dir(), &name)
    }

    /// Makes the game's prefix before there is a game in it, or runs an installer in it (which
    /// makes it, too), then looks for the programs there.
    fn add_work(&mut self, installer: Option<PathBuf>, cx: &mut Context<Self>) {
        if self.add.working.is_some() {
            return;
        }
        let dir = self.add_prefix_dir(installer.as_deref(), cx);
        self.add.working = Some(if installer.is_some() {
            Working::Installing
        } else {
            Working::Creating
        });
        self.add.error = None;
        self.add.prefix = Some(dir.clone());
        let sandbox = self.add.sandbox.clone();
        cx.notify();
        let bg = cx.background_executor().clone();
        cx.spawn(async move |this, cx| {
            let at = dir.clone();
            let result = bg
                .spawn(async move {
                    match &installer {
                        // How it ended says little (many installers end with an odd code).
                        Some(file) => {
                            let sandbox = sandbox.enabled.then_some(&sandbox);
                            start::run_in_prefix(&at, file, sandbox).map(|_| ())?
                        }
                        None => start::create_prefix(&at)?,
                    }
                    anyhow::Ok(prefix::find_executables(&at))
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                // Another game is being added meanwhile.
                if this.add.prefix.as_ref() != Some(&dir) {
                    return;
                }
                let installing = this.add.working.take() == Some(Working::Installing);
                match result {
                    Ok(found) => {
                        this.add.programs = (installing || !found.is_empty()).then_some(found);
                        this.status = Some(
                            if installing {
                                this.tr(
                                    "The installer ended: choose the game's program",
                                    "Yükleyici kapandı: oyunun programını seç",
                                )
                            } else {
                                this.tr("The prefix is ready", "Prefix hazır")
                            }
                            .into(),
                        );
                    }
                    Err(e) => {
                        this.add.error = Some(this.plain_error(&format!("{e:#}")));
                        // Nothing was made: the next try starts afresh.
                        if !dir.join("drive_c").is_dir() {
                            this.add.prefix = None;
                            let _ = std::fs::remove_dir(&dir);
                        }
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Looks for programs in the prefix again (a game was copied into it).
    fn add_find_programs(&mut self, cx: &mut Context<Self>) {
        let Some(dir) = self.add.prefix.clone() else {
            return;
        };
        let bg = cx.background_executor().clone();
        cx.spawn(async move |this, cx| {
            let at = dir.clone();
            let found = bg.spawn(async move { prefix::find_executables(&at) }).await;
            let _ = this.update(cx, |this, cx| {
                if this.add.prefix.as_ref() == Some(&dir) {
                    this.add.programs = Some(found);
                    cx.notify();
                }
            });
        })
        .detach();
    }

    /// As after an installer ran in `prefix` (or while one does).
    #[cfg(test)]
    pub(super) fn add_show_prefix(&mut self, prefix: PathBuf, running: bool) {
        self.add.programs = Some(prefix::find_executables(&prefix));
        self.add.prefix = Some(prefix);
        self.add.working = running.then_some(Working::Installing);
    }

    #[cfg(test)]
    pub(super) fn add_sandboxed(&mut self, exe: PathBuf, cx: &mut Context<Self>) {
        self.add.exe = Some(exe);
        self.add.sandbox.enabled = true;
        self.add_manual(cx);
    }

    #[cfg(test)]
    pub(super) fn add_program_count(&self) -> usize {
        self.add.programs.as_ref().map_or(0, Vec::len)
    }

    /// The programs in the new game's prefix, one to choose.
    fn render_add_programs(&self, cx: &mut Context<Self>) -> Option<Div> {
        use super::style::{self, pal};
        let found = self.add.programs.as_ref()?;
        let root = self.add.prefix.clone()?;
        let mut list = div()
            .flex()
            .flex_col()
            .gap(px(4.))
            .child(style::form_label(self.tr(
                "Programs in the prefix",
                "Prefix'teki programlar",
            )));
        if found.is_empty() {
            return Some(list.child(widgets::label(self.tr(
                "No game program there yet. Copy the game into the prefix or run its installer, then search again.",
                "Henüz bir oyun programı yok. Oyunu prefix'in içine kopyala ya da yükleyicisini çalıştır, sonra yeniden ara.",
            ))));
        }
        for (ix, c) in found.iter().take(12).enumerate() {
            let on = self.add.exe.as_ref() == Some(&c.path);
            let exe = c.path.clone();
            let place = c
                .path
                .strip_prefix(root.join("drive_c"))
                .unwrap_or(&c.path)
                .display()
                .to_string();
            list = list.child(
                div()
                    .id(("add-program", ix))
                    .flex()
                    .items_center()
                    .gap(px(12.))
                    .px(px(12.))
                    .py(px(8.))
                    .rounded(px(10.))
                    .cursor_pointer()
                    .when(on, |d| d.bg(pal::accent_soft()))
                    .hover(|s| s.bg(ROW_HOVER()))
                    .child(style::icon(
                        if on { "circle-check" } else { "play" },
                        16.,
                        if on { pal::accent_light() } else { pal::muted() },
                    ))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(div().truncate().child(prefix::suggested_name(&c.path)))
                            .child(div().truncate().child(widgets::label(place))),
                    )
                    .when(c.size > 0, |d| {
                        d.child(widgets::label(prefix::human_size(c.size)))
                    })
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.add.exe = Some(exe.clone());
                        cx.notify();
                    })),
            );
        }
        Some(list)
    }

    fn detect_games(&mut self, cx: &mut Context<Self>) {
        self.add.detecting = true;
        cx.notify();
        let bg = cx.background_executor().clone();
        cx.spawn(async move |this, cx| {
            let (found, errors) = bg.spawn(async move { detect_all() }).await;
            let _ = this.update(cx, |this, cx| {
                this.add.detecting = false;
                this.add.detected = Some(found);
                this.add.detect_errors = errors.iter().map(|e| format!("{e:#}")).collect();
                cx.notify();
            });
        })
        .detach();
    }

    fn scan_prefix(&mut self, root: PathBuf, cx: &mut Context<Self>) {
        self.add.import_prefix = Some(root.clone());
        self.add.candidates.clear();
        self.add.scanning = true;
        let bg = cx.background_executor().clone();
        cx.spawn(async move |this, cx| {
            let scan_root = root.clone();
            let candidates = bg
                .spawn(async move { prefix::find_executables(&scan_root) })
                .await;
            let _ = this.update(cx, |this, cx| {
                if this.add.import_prefix.as_ref() == Some(&root) {
                    this.add.candidates = candidates;
                    this.add.scanning = false;
                    cx.notify();
                }
            });
        })
        .detach();
    }

    pub(super) fn install_launcher(&mut self, id: &'static str, cx: &mut Context<Self>) {
        let Some(launcher) = launchers::find(id) else {
            return;
        };
        let prefixes = self.global.prefixes_dir();
        let mut new = NewGame::windows(launcher.name, PathBuf::new());
        // The library assigns the id; the exe lives in that game's default prefix.
        let game_id = self.library.add(new.clone());
        self.library.remove(&game_id);
        let prefix = prefixes.join(&game_id);
        new.exe = prefix.join(launcher.exe);
        let Some(gid) = self.add_to_library(new, cx) else {
            return;
        };
        self.status =
            Some(format!("{} {}…", self.tr("Installing", "Kuruluyor:"), launcher.name).into());
        cx.notify();
        let bg = cx.background_executor().clone();
        cx.spawn(async move |this, cx| {
            let result = bg
                .spawn(async move {
                    let installer = launchers::fetch_installer(launcher)?;
                    start::run_prefix_tool(&gid, &PrefixTool::Run(installer))?;
                    anyhow::Ok(())
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                this.status = Some(match result {
                    Ok(()) => format!("{} ✓", launcher.name).into(),
                    Err(e) => format!("{}: {e:#}", launcher.name).into(),
                });
                cx.notify();
            });
        })
        .detach();
    }

    pub(super) fn render_add(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> Div {
        if self.add.detected.is_none() && !self.add.detecting {
            self.detect_games(cx);
        }
        if !self.add.open {
            return self.render_add_hub(cx);
        }
        let name = self.field(
            "add-name",
            |_| String::new(),
            self.tr(
                "Game name (taken from the file when empty)",
                "Oyun adı (boşsa dosyadan alınır)",
            ),
            cx,
            |_, _| {},
        );
        let args = self.field(
            "add-args",
            |_| String::new(),
            self.tr(
                "Arguments, e.g. -dx12 -skipintro",
                "Argümanlar, ör. -dx12 -skipintro",
            ),
            cx,
            |_, _| {},
        );
        use super::style::{self, pal};
        let state = &self.add;

        // By hand
        let kind_chip = |ix: usize, linux: bool, text: &'static str, cx: &mut Context<Self>| {
            widgets::chip(("add-kind", ix), text, state.kind_linux == linux).on_click(cx.listener(
                move |this, _, _, cx| {
                    this.add.kind_linux = linux;
                    cx.notify();
                },
            ))
        };
        let exe_text = state
            .exe
            .as_ref()
            .map(|p| p.display().to_string())
            .unwrap_or_else(|| {
                self.tr("No file chosen yet", "Henüz dosya seçilmedi")
                    .into()
            });
        let prefix_text = match &state.prefix {
            Some(p) => p.display().to_string(),
            None => self
                .tr(
                    "A new prefix just for this game (default)",
                    "Sadece bu oyun için yeni bir prefix (varsayılan)",
                )
                .into(),
        };
        let pick_exe = cx.listener(|this, _, _, cx| {
            let title = this.tr(
                "Choose the game's executable",
                "Oyunun çalıştırılabilir dosyasını seç",
            );
            this.prompt_path(false, title, cx, |this, path, _| {
                // A program inside a prefix (e.g. another launcher's) runs there.
                if this.add.prefix.is_none() {
                    this.add.prefix = arkor_core::library::prefix_containing(&path);
                }
                this.add.exe = Some(path)
            });
        });
        let _ = exe_text;
        let mut rows: Vec<gpui::AnyElement> = vec![
            style::row(
                self.tr("Kind", "Tür"),
                self.tr(
                    "Windows games run through Proton; Arkor picks the best version.",
                    "Windows oyunları Proton ile çalışır; Arkor en uygun sürümü seçer.",
                ),
                Some(
                    div()
                        .flex()
                        .gap_2()
                        .child(kind_chip(0, false, self.tr("Windows game", "Windows oyunu"), cx))
                        .child(kind_chip(1, true, self.tr("Linux game", "Linux oyunu"), cx))
                        .into_any_element(),
                ),
            )
            .into_any_element(),
        ];
        rows.push(
            style::row(
                self.tr("Run it in a sandbox", "Yalıtılmış modda çalıştır"),
                self.tr(
                    "For a game you do not trust. The game and its installer cannot see your files or other disks, cannot go online, and cannot touch your other programs or games; they only see their own folders. Games played through an emulator are not covered. You can change it later in the game's settings.",
                    "Güvenmediğin oyunlar için. Oyun ve yükleyicisi senin dosyalarını ve diğer diskleri göremez, internete çıkamaz ve diğer programlarına ya da oyunlarına dokunamaz; yalnızca kendi klasörlerini görür. Emülatörle oynanan oyunları kapsamaz. Sonradan oyunun ayarlarından değiştirebilirsin.",
                ),
                Some(
                    widgets::switch(state.sandbox.enabled)
                        .id("add-sandbox")
                        .cursor_pointer()
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.add.sandbox.enabled = !this.add.sandbox.enabled;
                            cx.notify();
                        }))
                        .into_any_element(),
                ),
            )
            .into_any_element(),
        );
        if state.sandbox.enabled {
            rows.push(
                style::row(
                    self.tr("Allow the internet", "İnternete izin ver"),
                    if start::find_in_path("bwrap").is_none() {
                        self.tr(
                            "Bubblewrap (bwrap) is not installed; nothing starts in the sandbox until it is.",
                            "Bubblewrap (bwrap) kurulu değil; kurulana kadar yalıtılmış modda hiçbir şey başlamaz.",
                        )
                    } else {
                        self.tr(
                            "For online games and installers that download the game. Your files stay hidden either way.",
                            "Çevrim içi oyunlar ve oyunu internetten indiren yükleyiciler için. Dosyaların her durumda gizli kalır.",
                        )
                    },
                    Some(
                        widgets::switch(state.sandbox.network)
                            .id("add-sandbox-net")
                            .cursor_pointer()
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.add.sandbox.network = !this.add.sandbox.network;
                                cx.notify();
                            }))
                            .into_any_element(),
                    ),
                )
                .into_any_element(),
            );
        }
        if !state.kind_linux {
            let there = state
                .prefix
                .as_ref()
                .is_some_and(|p| p.join("drive_c").is_dir());
            let working = state.working;
            let mut buttons = div().flex().flex_wrap().justify_end().gap_2();
            if working.is_some() {
                buttons = buttons.child(self.loading_inline(if working == Some(Working::Creating) {
                    self.tr("Making the prefix…", "Prefix oluşturuluyor…")
                } else {
                    self.tr("The installer is running…", "Yükleyici çalışıyor…")
                }));
            } else {
                if there {
                    buttons = buttons
                        .child(
                            style::button(
                                "add-prefix-open",
                                self.tr("Open its folder", "Klasörünü aç"),
                                false,
                            )
                            .child(style::icon("folder-open", 13., pal::muted()))
                            .on_click(cx.listener(|this, _, _, _| {
                                if let Some(p) = &this.add.prefix {
                                    let _ = std::process::Command::new("xdg-open")
                                        .arg(p.join("drive_c"))
                                        .spawn();
                                }
                            })),
                        )
                        .child(
                            style::button(
                                "add-prefix-search",
                                self.tr("Find programs", "Programları bul"),
                                false,
                            )
                            .child(style::icon("search", 13., pal::muted()))
                            .on_click(cx.listener(|this, _, _, cx| this.add_find_programs(cx))),
                        );
                } else {
                    buttons = buttons.child(
                        style::icon_label_button(
                            "add-prefix-create",
                            "plus",
                            self.tr("Create prefix", "Prefix oluştur"),
                            true,
                        )
                        .on_click(cx.listener(|this, _, _, cx| this.add_work(None, cx))),
                    );
                }
                buttons = buttons.child(
                    style::go_button("add-prefix", self.tr("Use existing", "Mevcut olanı kullan"))
                        .on_click(cx.listener(|this, _, _, cx| {
                            let title = this.tr("Choose a Wine prefix", "Bir Wine prefix seç");
                            this.prompt_path(true, title, cx, |this, path, cx| {
                                this.add.prefix = Some(prefix::resolve(&path).unwrap_or(path));
                                this.add_find_programs(cx);
                            });
                        })),
                );
                if state.prefix.is_some() {
                    buttons = buttons.child(
                        style::button("add-prefix-default", self.tr("Default", "Varsayılan"), false)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.add.prefix = None;
                                this.add.programs = None;
                                cx.notify();
                            })),
                    );
                }
            }
            rows.push(
                style::row(
                    self.tr("Wine prefix (the game's Windows folder)", "Wine prefix (oyunun Windows klasörü)"),
                    if there || state.prefix.is_some() {
                        prefix_text
                    } else {
                        self.tr(
                            "Made by itself at the first start. To put the game's files into it, create it now.",
                            "İlk açılışta kendiliğinden oluşur. Oyun dosyalarını içine koyacaksan şimdi oluştur.",
                        )
                        .to_string()
                    },
                    None,
                )
                .child(buttons.flex_none())
                .into_any_element(),
            );
            rows.push(
                style::row(
                    self.tr("Run an installer", "Yükleyici çalıştır"),
                    self.tr(
                        "If you have the game's setup file (setup.exe, .msi), run it here first. The installed program can then be chosen below.",
                        "Elinde oyunun kurulum dosyası (setup.exe, .msi) varsa önce onu çalıştır. Kurulan programı sonra aşağıdan seçersin.",
                    ),
                    Some(
                        style::go_button(
                            "add-run-installer",
                            self.tr("Choose the installer", "Yükleyiciyi seç"),
                        )
                        .when(working.is_some(), |b| b.opacity(0.45))
                        .on_click(cx.listener(|this, _, _, cx| {
                            if this.add.working.is_some() {
                                return;
                            }
                            let title = this.tr("Choose the installer", "Yükleyiciyi seç");
                            this.prompt_path(false, title, cx, |this, path, cx| {
                                this.add_work(Some(path), cx)
                            });
                        }))
                        .into_any_element(),
                    ),
                )
                .into_any_element(),
            );
        }
        let programs = (!state.kind_linux)
            .then(|| self.render_add_programs(cx))
            .flatten();
        let line = pal::glass_spec().border;
        let manual = style::form_card()
            .child(style::form_field(
                self.tr("Program file", "Uygulama dosyası"),
                style::picker_field(
                    "add-exe",
                    state.exe.as_ref().map(|p| p.display().to_string().into()),
                    self.tr(
                        "The file that opens the game or program",
                        "Oyunu veya uygulamayı açan dosya",
                    ),
                    "folder-open",
                )
                .on_click(pick_exe),
            ))
            .child(style::form_field(
                self.tr("Name shown in the library", "Kütüphanede görünecek ad"),
                name,
            ))
            .child(style::form_field(
                self.tr("Arguments (optional)", "Argümanlar (isteğe bağlı)"),
                args,
            ))
            .child(div().flex().flex_col().children(rows.into_iter().map(|r| {
                div().border_t_1().border_color(line).child(r)
            })))
            .children(programs)
            .child(div().flex().child(if state.exe.is_some() {
                style::icon_label_button(
                    "add-confirm",
                    "plus",
                    self.tr("Add to library", "Kütüphaneye ekle"),
                    true,
                )
                .on_click(cx.listener(|this, _, _, cx| this.add_manual(cx)))
            } else {
                style::icon_label_button(
                    "add-confirm",
                    "plus",
                    self.tr("Choose the file first", "Önce dosyayı seç"),
                    true,
                )
                .opacity(0.45)
                .cursor_default()
            }));

        // 2. Found in other launchers
        let mut found_rows: Vec<gpui::AnyElement> = Vec::new();
        let mut found_count = 0usize;
        let mut chosen = 0usize;
        for (ix, d) in state.detected.iter().flatten().enumerate() {
            let origin = d.game.id.to_string();
            if self.library.has_origin(&origin) {
                continue;
            }
            found_count += 1;
            let source = match d.game.id.store {
                arkor_core::Store::Client => self.store_name(&d.game.id),
                arkor_core::Store::Local if !self.store_name(&d.game.id).is_empty() => {
                    self.store_name(&d.game.id)
                }
                arkor_core::Store::Steam => "Steam".to_string(),
                _ => format!("{} · {}", d.game.id.store.as_str(), d.game.id.id),
            };
            let art = (d.game.id.store == arkor_core::Store::Steam)
                .then(|| arkor_launch::covers::steam_hero(&d.game.id.id))
                .flatten();
            let thumb = div()
                .w(px(116.))
                .h(px(54.))
                .flex_none()
                .rounded(px(8.))
                .overflow_hidden()
                .bg(pal::raised())
                .flex()
                .items_center()
                .justify_center()
                .child(match art {
                    Some(path) => gpui::img(path)
                        .size_full()
                        .object_fit(gpui::ObjectFit::Cover)
                        .into_any_element(),
                    None => div()
                        .text_lg()
                        .font_weight(FontWeight::BOLD)
                        .text_color(pal::muted())
                        .child(d.game.name.chars().next().unwrap_or('?').to_string())
                        .into_any_element(),
                });
            let right = match &d.new {
                Ok(_) => {
                    let on = !state.skip.contains(&ix);
                    if on {
                        chosen += 1;
                    }
                    widgets::switch(on)
                        .id(("found-pick", ix))
                        .cursor_pointer()
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if !this.add.skip.remove(&ix) {
                                this.add.skip.insert(ix);
                            }
                            cx.notify();
                        }))
                        .into_any_element()
                }
                Err(why) => div()
                    .max_w(px(300.))
                    .truncate()
                    .text_sm()
                    .text_color(pal::muted())
                    .child(why.clone())
                    .into_any_element(),
            };
            found_rows.push(
                div()
                    .flex()
                    .items_center()
                    .gap(px(18.))
                    .py(px(12.))
                    .child(thumb)
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap(px(2.))
                            .child(
                                div()
                                    .truncate()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(pal::text())
                                    .child(d.game.name.clone()),
                            )
                            .child(div().truncate().text_sm().text_color(pal::muted()).child(source)),
                    )
                    .child(right)
                    .into_any_element(),
            );
        }
        let mut found = div().flex().flex_col().gap_4();
        if state.detecting {
            found = found.child(self.loading(self.tr("Looking…", "Aranıyor…")));
        }
        if !found_rows.is_empty() {
            found = found.child(style::rows_card(None, found_rows));
        } else if state.detected.is_some() {
            found = found.child(style::note(
                self.tr("Nothing new found", "Yeni bir oyun bulunamadı"),
                self.tr(
                    "Games already in your library are not shown again. You can add one from a file.",
                    "Kütüphanende olan oyunlar yeniden gösterilmez. Bir oyunu dosyadan ekleyebilirsin.",
                ),
            ));
        }
        for e in &state.detect_errors {
            found = found.child(widgets::label(format!("⚠ {}", self.plain_error(&e.to_string()))));
        }
        found = found.child(
            div()
                .flex()
                .gap_2()
                .when(chosen > 0, |d| {
                    d.child(
                        style::icon_label_button(
                            "found-add-all",
                            "check",
                            self.tr("Add the chosen ones", "Seçilenleri ekle"),
                            true,
                        )
                        .on_click(cx.listener(|this, _, _, cx| {
                            let picked: Vec<NewGame> = this
                                .add
                                .detected
                                .iter()
                                .flatten()
                                .enumerate()
                                .filter(|(ix, d)| {
                                    !this.add.skip.contains(ix)
                                        && !this.library.has_origin(&d.game.id.to_string())
                                })
                                .filter_map(|(_, d)| d.new.as_ref().ok().cloned())
                                .collect();
                            for new in picked {
                                this.add_to_library(new, cx);
                            }
                            this.add.skip.clear();
                            cx.notify();
                        })),
                    )
                })
                .child(
                    style::icon_label_button(
                        "detect-again",
                        "refresh-cw",
                        self.tr("Search again", "Yeniden ara"),
                        false,
                    )
                    .on_click(cx.listener(|this, _, _, cx| this.detect_games(cx))),
                ),
        );

        // 3. From a prefix
        let mut import = style::form_card()
            .child(style::form_field(
                self.tr("Install folder", "Kurulum klasörü"),
                style::picker_field(
                    "import-choose",
                    state.import_prefix.as_ref().map(|p| p.display().to_string().into()),
                    self.tr(
                        "The folder your Windows games are in (a Wine prefix)",
                        "Windows oyunlarının bulunduğu klasör (Wine prefix)",
                    ),
                    "folder-open",
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    let title = this.t().choose_prefix;
                    this.prompt_path(true, title, cx, |this, path, cx| match prefix::resolve(&path) {
                        Some(root) => this.scan_prefix(root, cx),
                        None => {
                            this.add.error = Some(format!(
                                "{}: {}",
                                this.t().not_a_prefix,
                                path.display()
                            ))
                        }
                    });
                })),
            ))
            .child(div().text_sm().text_color(pal::muted()).child(self.t().import_intro));
        if let Some(root) = state.import_prefix.clone() {
            if state.scanning {
                import = import.child(widgets::label(self.t().scanning));
            } else if state.candidates.is_empty() {
                import = import.child(widgets::label(self.t().no_exes_found));
            }
            for (ix, c) in state.candidates.iter().enumerate() {
                let rel = c
                    .path
                    .strip_prefix(root.join("drive_c"))
                    .unwrap_or(&c.path)
                    .display()
                    .to_string();
                let size = if c.size > 0 {
                    prefix::human_size(c.size)
                } else {
                    String::new()
                };
                let (exe, pfx) = (c.path.clone(), root.clone());
                import = import.child(
                    div()
                        .id(("candidate", ix))
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap_4()
                        .px_3()
                        .py_2()
                        .rounded_md()
                        .bg(super::style::pal::raised().opacity(0.45))
                        .cursor_pointer()
                        .hover(|s| s.bg(ROW_HOVER()))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            let mut new =
                                NewGame::windows(prefix::suggested_name(&exe), exe.clone());
                            new.prefix = Some(pfx.clone());
                            this.add_to_library(new, cx);
                        }))
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .min_w_0()
                                .child(div().truncate().child(prefix::suggested_name(&c.path)))
                                .child(div().truncate().child(widgets::label(rel))),
                        )
                        .child(div().flex_none().child(widgets::label(size))),
                );
            }
        }

        // 4. Launchers
        let launcher_rows = LAUNCHERS
            .iter()
            .enumerate()
            .map(|(ix, l)| {
                let id = l.id;
                style::row(
                    l.name,
                    self.tr(
                        "Arkor installs it in its own prefix and adds it to the library.",
                        "Arkor onu kendi prefix'ine kurar ve kütüphaneye ekler.",
                    ),
                    Some(
                        style::go_button(("launcher", ix), self.tr("Install", "Kur"))
                            .on_click(cx.listener(move |this, _, _, cx| this.install_launcher(id, cx)))
                            .into_any_element(),
                    ),
                )
                .into_any_element()
            })
            .collect();
        let launchers_card = style::rows_card(None, launcher_rows);

        let tab = self.add.tab;
        let mut content = div().flex().flex_col().gap_4();
        if let Some(e) = &self.add.error {
            content = content.child(div().text_sm().text_color(pal::warning()).child(e.clone()));
        }
        content = content.child(match tab {
            AddTab::Found => found,
            AddTab::Manual => manual,
            AddTab::Prefix => import,
            AddTab::Roms => self.render_add_roms(cx),
            AddTab::Launcher => launchers_card,
        });
        let (mut title, mut note) = self.add_way_text(tab);
        match tab {
            AddTab::Found => {
                title = self.tr("Games found", "Bulunan oyunlar");
                if found_count > 0 {
                    note = Box::leak(
                        self.tr("{n} games found. Pick the ones to add.", "{n} oyun bulundu. Eklemek istediklerini seç.")
                            .replace("{n}", &found_count.to_string())
                            .into_boxed_str(),
                    );
                }
            }
            AddTab::Manual => {
                title = self.tr("Add by hand", "Elle ekle");
                note = self.tr(
                    "Choose the game's program. No program yet? Create its prefix or run its installer first.",
                    "Oyunun programını seç. Henüz programı yoksa önce prefix'ini oluştur ya da yükleyicisini çalıştır.",
                );
            }
            AddTab::Prefix => title = self.tr("Windows folder", "Windows klasörü"),
            _ => {}
        }
        div()
            .flex()
            .flex_col()
            .gap(px(24.))
            .child(
                div().flex().child(
                    style::back_link("add-back", self.tr("Add game", "Oyun ekle")).on_click(
                        cx.listener(|this, _, _, cx| {
                            this.add.open = false;
                            this.add.error = None;
                            cx.notify();
                        }),
                    ),
                ),
            )
            .child(style::page_head(title, note, None))
            .child(content)
    }

    /// The name of a way of adding and what it does.
    fn add_way_text(&self, tab: AddTab) -> (&'static str, &'static str) {
        match tab {
            AddTab::Found => (
                self.tr("Search my computer", "Bilgisayarımda ara"),
                self.tr(
                    "Games Arkor found on this computer. Pick the ones to add.",
                    "Arkor'un bu bilgisayarda bulduğu oyunlar. Eklemek istediklerini seç.",
                ),
            ),
            AddTab::Manual => (
                self.tr("Add from a file", "Dosyadan ekle"),
                self.tr(
                    "Choose the game's program, make a prefix for it or run its installer.",
                    "Oyunun programını seç, ona prefix oluştur ya da yükleyicisini çalıştır.",
                ),
            ),
            AddTab::Prefix => (
                self.tr("Old installation", "Eski kurulum"),
                self.tr(
                    "Bring in games from a Wine prefix you already have.",
                    "Elindeki bir Wine prefix'indeki oyunları getir.",
                ),
            ),
            AddTab::Roms => (
                self.tr("Console games", "Konsol oyunları"),
                self.tr(
                    "Add games an emulator plays from your ROM folders.",
                    "ROM klasörlerindeki, emülatörle oynanan oyunları ekle.",
                ),
            ),
            AddTab::Launcher => (
                self.tr("Add a launcher", "Başlatıcı ekle"),
                self.tr(
                    "Install another store's launcher, such as Battle.net or EA app.",
                    "Battle.net ya da EA app gibi başka bir mağazanın başlatıcısını kur.",
                ),
            ),
        }
    }

    fn open_add_way(&mut self, tab: AddTab, cx: &mut Context<Self>) {
        self.add.tab = tab;
        self.add.open = true;
        self.add.error = None;
        cx.notify();
    }

    /// The Add game page's first view: the ways to add a game, as cards.
    fn render_add_hub(&mut self, cx: &mut Context<Self>) -> Div {
        use super::style;
        let found = self
            .add
            .detected
            .iter()
            .flatten()
            // Those in the library already are not offered.
            .filter(|d| !self.library.has_origin(&d.game.id.to_string()))
            .count();
        let searching = self.add.detecting;
        let (find_title, _) = self.add_way_text(AddTab::Found);
        let find_note: SharedString = if searching {
            self.tr("Looking for games…", "Oyunlar aranıyor…").into()
        } else if found > 0 {
            self.tr("{n} games found, ready to add.", "{n} oyun bulundu, eklemeye hazır.")
                .replace("{n}", &found.to_string())
                .into()
        } else {
            self.tr(
                "Find the installed games by themselves: Steam, Heroic, Lutris, Eden and more.",
                "Kurulu oyunları otomatik bul: Steam, Heroic, Lutris, Eden ve diğerleri.",
            )
            .into()
        };
        let top = style::rows_card(
            None,
            vec![
                style::row(
                    find_title,
                    find_note,
                    Some(
                        style::go_button("add-find", self.tr("Find games", "Oyunları bul"))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.open_add_way(AddTab::Found, cx)
                            }))
                            .into_any_element(),
                    ),
                )
                .into_any_element(),
                style::row(
                    self.tr("Add from a store account", "Mağaza hesabından ekle"),
                    self.tr(
                        "Sign in and the games you bought come in.",
                        "Hesabına bağlanıp satın aldığın oyunları getir.",
                    ),
                    Some(
                        style::go_button("add-stores", self.tr("Stores", "Mağazalar"))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.go(super::shell::Nav::Shops, cx)
                            }))
                            .into_any_element(),
                    ),
                )
                .into_any_element(),
            ],
        );
        let ways = [
            (AddTab::Manual, "folder-open"),
            (AddTab::Prefix, "hard-drive"),
            (AddTab::Roms, "gamepad-2"),
            (AddTab::Launcher, "plus"),
        ];
        let mut cards = Vec::new();
        for (ix, (tab, icon)) in ways.into_iter().enumerate() {
            let (title, note) = self.add_way_text(tab);
            cards.push(
                self.hub_card_with(("add-way", ix), icon, title, note, cx)
                    .on_click(cx.listener(move |this, _, _, cx| this.open_add_way(tab, cx)))
                    .into_any_element(),
            );
        }
        div()
            .flex()
            .flex_col()
            .gap(px(24.))
            .child(style::page_head(
                self.tr("Add game", "Oyun ekle"),
                self.tr(
                    "Choose where the game is. The first time, start with the automatic search.",
                    "Oyunun nerede olduğunu seç. İlk kez kullanıyorsan otomatik aramayla başlayabilirsin.",
                ),
                None,
            ))
            .child(top)
            .child(self.hub_grid_max(cards, 2))
    }
}

/// Games installed in other launchers, and the Switch games added in Switch emulators
/// (Eden, Ryujinx). Blocking.
pub(super) fn detect_all() -> (Vec<Detected>, Vec<anyhow::Error>) {
    let (mut found, errors) = arkor_stores::detect();
    found.extend(arkor_launch::emu::games::from_emulators());
    (found, errors)
}

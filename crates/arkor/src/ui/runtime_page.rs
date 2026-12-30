//! Where a Linux game runs (Steam's runtimes or directly), why Arkor chose that, and the
//! folders a sandboxed game may see: the settings and their words, for both modes.

use std::path::PathBuf;

use arkor_core::library::GameKind;
use arkor_core::profile::{DEFAULT_RUNTIME, NO_RUNTIME, SharedFolder};
use arkor_launch::linux_env::{self, Choice, RUNTIMES, Why};
use arkor_launch::sandbox::{self, Refused};
use gpui::{Context, Div, div, prelude::*, px};

use super::Library;
use super::style::{self, pal};
use super::widgets;

/// What was found out about the selected game.
#[derive(Default)]
pub(super) enum Look {
    #[default]
    Not,
    Looking,
    Known(Choice),
}

impl Library {
    /// A runtime's name, or that of running directly.
    pub(super) fn runtime_name(&self, value: &str) -> String {
        match linux_env::label(value) {
            Some(name) => name.to_string(),
            None if value == NO_RUNTIME => self.tr("Run directly", "Doğrudan çalıştır").into(),
            None => value.to_string(),
        }
    }

    /// Looks at what the selected Linux game needs, once each time it is opened.
    pub(super) fn runtime_look(&mut self, cx: &mut Context<Self>) {
        let Some(game) = self.entry().filter(|g| g.kind == GameKind::Linux) else {
            return;
        };
        let (id, exe) = (game.game_id(), game.exe.clone());
        if !matches!(self.game_ui.runtime, Look::Not) {
            return;
        }
        self.game_ui.runtime = Look::Looking;
        let own = arkor_launch::start::own_library_path(&self.profile).map(str::to_string);
        let bg = cx.background_executor().clone();
        cx.spawn(async move |this, cx| {
            let choice = bg
                .spawn(async move { linux_env::choose(&exe, own.as_deref()) })
                .await;
            let _ = this.update(cx, |this, cx| {
                if this.selected_id().as_ref() == Some(&id) {
                    this.game_ui.runtime = Look::Known(choice);
                    cx.notify();
                }
            });
        })
        .detach();
    }

    /// What "Automatic" comes to for this game, when it is known.
    pub(super) fn runtime_auto(&self) -> Option<&Choice> {
        match &self.game_ui.runtime {
            Look::Known(c) => Some(c),
            _ => None,
        }
    }

    /// Why Arkor chose it.
    pub(super) fn runtime_why(&self, c: &Choice) -> String {
        let t = |en: &'static str, tr: &'static str| self.tr(en, tr);
        match c.why {
            Why::Complete if c.value == DEFAULT_RUNTIME => t(
                "Everything the game needs is in Steam Runtime 4.",
                "Oyunun ihtiyaç duyduğu her şey Steam Runtime 4'te var.",
            )
            .into(),
            Why::Complete => t(
                "Steam Runtime 4 lacks something the game needs; this older one has it all.",
                "Oyunun ihtiyaç duyduklarından bazıları Steam Runtime 4'te yok; bu eski ortamda hepsi var.",
            )
            .into(),
            Why::OnlyHere => t(
                "Steam Runtime 4 lacks some of what the game needs; your system has it all.",
                "Oyunun ihtiyaç duyduklarından bazıları Steam Runtime 4'te yok; sisteminde hepsi var.",
            )
            .into(),
            Why::Missing => t(
                "Neither Steam Runtime 4 nor your system has everything the game needs. It may not start.",
                "Oyunun ihtiyaç duyduklarının hepsi ne Steam Runtime 4'te ne de sisteminde var. Açılmayabilir.",
            )
            .into(),
            Why::Unreadable => t(
                "What this game needs cannot be read beforehand (a script or an AppImage). If it does not start, \"Why did it not start?\" helps.",
                "Bu oyunun neye ihtiyaç duyduğu önceden okunamıyor (betik ya da AppImage). Açılmazsa \"Neden açılmadı?\" yardımcı olur.",
            )
            .into(),
            Why::NoRuntime => t(
                "Steam Runtime 4 is downloaded when the game first starts; Arkor decides then.",
                "Steam Runtime 4 oyun ilk açıldığında indirilir; Arkor o zaman karar verir.",
            )
            .into(),
        }
    }

    /// One thing the default runtime lacks, in words.
    fn lack_text(&self, l: &linux_env::Lack) -> String {
        let place = if l.here {
            self.tr(
                "Not in Steam Runtime 4, on your system",
                "Steam Runtime 4'te yok, sisteminde var",
            )
        } else {
            self.tr(
                "Not in Steam Runtime 4, nor on your system",
                "Steam Runtime 4'te de sisteminde de yok",
            )
        };
        format!("{place}: {}", l.name)
    }

    /// The line under the setting in console mode.
    pub(super) fn runtime_note(&self) -> Option<String> {
        if self.profile.runtime().is_some() {
            return None;
        }
        self.runtime_auto().map(|c| {
            let mut text = self.runtime_why(c);
            let lacks: Vec<&str> = c.lacks.iter().take(4).map(|l| l.name.as_str()).collect();
            if !lacks.is_empty() {
                text = format!(
                    "{text} ({}{})",
                    lacks.join(", "),
                    if c.lacks.len() > 4 { "…" } else { "" }
                );
            }
            text
        })
    }

    /// The choices in console mode.
    pub(super) fn runtime_choices(&self) -> Vec<(String, String)> {
        let auto = self.tr("Automatic", "Otomatik");
        let auto = match self.runtime_auto() {
            Some(c) => format!("{auto} ({})", self.runtime_name(c.value)),
            None => auto.to_string(),
        };
        std::iter::once((auto, String::new()))
            .chain(
                RUNTIMES
                    .into_iter()
                    .chain([NO_RUNTIME])
                    .map(|r| (self.runtime_name(r), r.to_string())),
            )
            .collect()
    }

    pub(super) fn render_runtime(&mut self, cx: &mut Context<Self>) -> Div {
        self.runtime_look(cx);
        let current = self.profile.runtime().map(str::to_string);
        let choices = std::iter::once((
            None,
            self.tr("Automatic (recommended)", "Otomatik (önerilen)")
                .to_string(),
        ))
        .chain(
            RUNTIMES
                .into_iter()
                .chain([NO_RUNTIME])
                .map(|r| (Some(r), self.runtime_name(r))),
        );
        let mut row = div().flex().flex_wrap().gap_2();
        for (ix, (value, label)) in choices.enumerate() {
            row = row.child(
                widgets::chip(("runtime", ix), label, current.as_deref() == value).on_click(
                    cx.listener(move |this, _, _, cx| {
                        this.profile.linux_runtime = value.map(str::to_string);
                        this.save();
                        cx.notify();
                    }),
                ),
            );
        }
        let mut card = widgets::section("Steam Linux Runtime").child(widgets::setting_row(
            self.tr("Where it runs", "Çalışma ortamı"),
            self.tr(
                "Automatic looks at the libraries the game needs before each start: Steam Runtime 4, or directly on your system when only that has them. Older games may need Soldier or Scout.",
                "Otomatik, her başlatmadan önce oyunun ihtiyaç duyduğu kütüphanelere bakar: Steam Runtime 4 ya da bunlar yalnızca sistemindeyse doğrudan çalıştırma. Eski oyunlar Soldier ya da Scout isteyebilir.",
            ),
            row,
        ));
        if let Some(value) = &current {
            if value != NO_RUNTIME && linux_env::installed(value).is_none() {
                card = card.child(widgets::label(self.tr(
                    "Not on this computer yet: Arkor downloads it before the game starts.",
                    "Bu bilgisayarda henüz yok: oyun başlamadan önce Arkor indirir.",
                )));
            }
        } else if let Some(c) = self.runtime_auto().cloned() {
            card = card.child(self.runtime_found(&c, cx));
        } else {
            card = card.child(self.loading_inline(self.tr(
                "Looking at what the game needs…",
                "Oyunun nelere ihtiyaç duyduğuna bakılıyor…",
            )));
        }
        card
    }

    /// What was chosen and why, with the libraries on request.
    fn runtime_found(&self, c: &Choice, cx: &mut Context<Self>) -> Div {
        let mut out = div()
            .flex()
            .flex_col()
            .gap_1()
            .child(div().text_sm().child(format!(
                "{}: {}",
                self.tr("Chosen for this game", "Bu oyun için seçilen"),
                self.runtime_name(c.value)
            )))
            .child(widgets::label(self.runtime_why(c)));
        let sandbox = &self.profile.sandbox;
        if sandbox.enabled {
            out = out.child(widgets::label(match sandbox.network {
                true => self.tr(
                    "The sandbox stays on; the internet is allowed.",
                    "Yalıtım açık kalır; internete izin var.",
                ),
                false => self.tr(
                    "The sandbox stays on; the internet is blocked.",
                    "Yalıtım açık kalır; internet engelli.",
                ),
            }));
        }
        if c.lacks.is_empty() {
            return out;
        }
        let open = self.game_ui.runtime_open;
        out = out.child(
            div().flex().pt_1().child(
                widgets::chip(
                    "runtime-lacks",
                    if open {
                        self.tr("Hide the details", "Ayrıntıları gizle").to_string()
                    } else {
                        format!(
                            "{} ({})",
                            self.tr("Show the details", "Ayrıntıları göster"),
                            c.lacks.len()
                        )
                    },
                    false,
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    this.game_ui.runtime_open = !this.game_ui.runtime_open;
                    cx.notify();
                })),
            ),
        );
        if open {
            out = out.children(c.lacks.iter().map(|l| widgets::label(self.lack_text(l))));
        }
        out
    }

    // ---- Folders of a sandboxed game ----

    /// Shows the sandboxed game one more folder, to read.
    pub(super) fn sandbox_share(&mut self, path: PathBuf) {
        match sandbox::shareable(&path) {
            Ok(path) => {
                let folders = &mut self.profile.sandbox.folders;
                if !folders.iter().any(|f| f.path == path) {
                    folders.push(SharedFolder { path, write: false });
                    folders.sort_by(|a, b| a.path.cmp(&b.path));
                    self.save();
                }
            }
            Err(why) => {
                let text = match why {
                    Refused::Gone => self.tr("This folder is not there.", "Bu klasör yok."),
                    Refused::TooMuch => self.tr(
                        "That would show too much. Choose a folder inside it.",
                        "Bu çok fazlasını gösterirdi. İçindeki bir klasörü seç.",
                    ),
                    Refused::Private => self.tr(
                        "This folder cannot be shown: there are logins, keys or programs of yours in it.",
                        "Bu klasör gösterilemez: içinde giriş bilgilerin, anahtarların ya da programların var.",
                    ),
                };
                self.status = Some(format!("{}: {text}", path.display()).into());
            }
        }
    }

    /// The folders in the sandbox card.
    pub(super) fn render_sandbox_folders(&mut self, cx: &mut Context<Self>) -> Div {
        let mut list = div().flex().flex_col().gap_2().child(widgets::setting_row(
            self.tr("More folders", "Ek klasörler"),
            self.tr(
                "For programs that open files from elsewhere: a mod manager, or a launcher whose games are in another folder. Only to read, unless you allow changes.",
                "Dosyaları başka yerden açan programlar için: mod yöneticisi ya da oyunları başka klasörde duran bir başlatıcı. Değişikliğe izin vermezsen yalnızca okur.",
            ),
            widgets::chip("sandbox-add", self.tr("Add a folder", "Klasör ekle"), false).on_click(
                cx.listener(|this, _, _, cx| {
                    let title = this.tr("Choose a folder", "Klasör seç");
                    this.prompt_path(true, title, cx, |this, path, _| this.sandbox_share(path));
                }),
            ),
        ));
        for (ix, f) in self.profile.sandbox.folders.clone().into_iter().enumerate() {
            let (path, write) = (f.path.clone(), f.write);
            let gone = !f.path.is_dir();
            let access = move |write: bool| {
                let path = path.clone();
                move |this: &mut Self,
                      _: &gpui::ClickEvent,
                      _: &mut gpui::Window,
                      cx: &mut Context<Self>| {
                    this.sandbox_folder(&path, Some(write));
                    cx.notify();
                }
            };
            list = list.child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(style::icon("folder", 14., pal::muted()))
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.))
                            .truncate()
                            .text_sm()
                            .when(gone, |d| d.text_color(pal::muted()))
                            .child(match gone {
                                true => format!(
                                    "{} ({})",
                                    f.path.display(),
                                    self.tr("not there now", "şu an yok")
                                ),
                                false => f.path.display().to_string(),
                            }),
                    )
                    .child(
                        widgets::chip(
                            ("sandbox-ro", ix),
                            self.tr("Read only", "Salt okunur"),
                            !write,
                        )
                        .on_click(cx.listener(access(false))),
                    )
                    .child(
                        widgets::chip(
                            ("sandbox-rw", ix),
                            self.tr("Read and change", "Okuma ve yazma"),
                            write,
                        )
                        .on_click(cx.listener(access(true))),
                    )
                    .child(
                        widgets::chip(("sandbox-remove", ix), self.tr("Remove", "Kaldır"), false)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.sandbox_folder(&f.path, None);
                                cx.notify();
                            })),
                    ),
            );
        }
        list
    }

    /// Changes what a folder may be used for, or takes it away (`None`).
    pub(super) fn sandbox_folder(&mut self, path: &std::path::Path, write: Option<bool>) {
        let folders = &mut self.profile.sandbox.folders;
        match write {
            Some(write) => folders
                .iter_mut()
                .filter(|f| f.path == path)
                .for_each(|f| f.write = write),
            None => folders.retain(|f| f.path != path),
        }
        self.save();
    }
}

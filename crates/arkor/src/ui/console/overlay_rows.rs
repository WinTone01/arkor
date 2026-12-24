//! The rows of what comes over a screen: menus, questions, folders, the keyboard.

use super::*;

impl Library {
    /// Folders in `dir` to go into (hidden ones left out), sorted.
    pub(super) fn subfolders(&self, dir: &std::path::Path) -> Vec<String> {
        let mut cache = self.console.folders.borrow_mut();
        if let Some((d, list)) = cache.as_ref()
            && d == dir
        {
            return list.clone();
        }
        let mut list: Vec<String> = std::fs::read_dir(dir)
            .map(|r| {
                r.flatten()
                    .filter(|e| e.path().is_dir())
                    .map(|e| e.file_name().to_string_lossy().into_owned())
                    .filter(|n| !n.starts_with('.'))
                    .collect()
            })
            .unwrap_or_default();
        list.sort_by_key(|n| n.to_lowercase());
        *cache = Some((dir.to_path_buf(), list.clone()));
        list
    }

    /// What can be done while a store's login is under way.
    pub(in crate::ui) fn login_rows(&self) -> Vec<Row> {
        use crate::ui::shops::LoginMode;
        let mut items = Vec::new();
        if let Some(l) = &self.shops.login {
            let waiting = l.busy || (l.error.is_none() && l.mode != LoginMode::Closed);
            if l.no_webkit {
                items.push(Item::main(
                    Act::LoginInstall,
                    "download",
                    self.tr("Install it", "Kur"),
                ));
            }
            if !waiting && l.mode != LoginMode::Browser {
                items.push(if l.no_webkit {
                    Item::pill(
                        Act::LoginAgain,
                        "rotate-ccw",
                        self.tr("Try again", "Yeniden dene"),
                        false,
                    )
                } else {
                    Item::main(
                        Act::LoginAgain,
                        "log-in",
                        self.tr("Open it again", "Yeniden aç"),
                    )
                });
                // Leaves console mode's reach: only offered when nothing else is left.
                if l.no_webkit {
                    items.push(Item::pill(
                        Act::LoginBrowser,
                        "external-link",
                        self.tr("Use my browser", "Tarayıcımı kullan"),
                        false,
                    ));
                }
            }
            items.push(Item::pill(
                Act::LoginClose,
                "x",
                if waiting {
                    self.tr("Cancel", "Vazgeç")
                } else {
                    self.tr("Close", "Kapat")
                },
                false,
            ));
        }
        vec![Row::new(Kind::Pills, items)]
    }

    /// The rows of what is over the screen.
    pub(in crate::ui) fn overlay_rows(&self, overlay: &Overlay) -> Vec<Row> {
        let line = |act, icon, label: &str| {
            Row::new(Kind::Line, vec![Item::line(act, icon, label, Value::None)])
        };
        match overlay {
            Overlay::Menu => {
                // The computer's power first, side by side (each one asks first); then the lines.
                let mut rows = vec![Row::new(
                    Kind::Pills,
                    vec![
                        Item::pill(
                            Act::AskPower(Power::Suspend),
                            "moon",
                            self.tr("Suspend", "Uyku"),
                            false,
                        ),
                        Item::pill(
                            Act::AskPower(Power::Restart),
                            "rotate-cw",
                            self.tr("Restart", "Yeniden başlat"),
                            false,
                        ),
                        Item::pill(
                            Act::AskPower(Power::Off),
                            "power",
                            self.tr("Shut down", "Kapat"),
                            false,
                        ),
                    ],
                )];
                rows.push(line(Act::Close, "arrow-left", self.tr("Go on", "Devam et")));
                if self.quick_target().is_some() {
                    rows.push(line(
                        Act::QuickBack,
                        "play",
                        self.tr("Back to the game", "Oyuna dön"),
                    ));
                }
                let mut running: Vec<&String> = self.running.keys().collect();
                running.sort();
                for id in running {
                    let name = self
                        .games
                        .iter()
                        .find(|g| g.id.to_string() == *id)
                        .map_or(id.as_str(), |g| g.name.as_str());
                    rows.push(line(
                        Act::Stop(id.clone()),
                        "square",
                        &format!("{}: {name}", self.tr("Stop", "Durdur")),
                    ));
                }
                rows.push(line(
                    Act::Desktop,
                    "monitor",
                    self.tr("Leave console mode", "Konsol modundan çık"),
                ));
                rows.push(line(
                    Act::AskQuit,
                    "log-out",
                    self.tr("Quit Arkor", "Arkor'dan çık"),
                ));
                rows
            }
            Overlay::Folder(what, dir) => {
                let file = *what == FolderFor::GameFile;
                let mut rows = vec![Row::new(
                    Kind::Pills,
                    vec![
                        Item::main(
                            if file { Act::Nothing } else { Act::FolderPick },
                            if file { "file" } else { "check" },
                            if file {
                                self.tr("Choose the game's program", "Oyunun programını seç")
                            } else {
                                self.tr("Choose this folder", "Bu klasörü seç")
                            },
                        ),
                        Item::pill(
                            Act::FolderUp,
                            "arrow-up",
                            self.tr("Up", "Üst klasör"),
                            false,
                        ),
                        Item::pill(Act::Close, "x", self.tr("Cancel", "Vazgeç"), false),
                    ],
                )];
                rows.extend(self.drive_rows());
                for name in self.subfolders(dir) {
                    rows.push(line(Act::FolderOpen(dir.join(&name)), "folder", &name));
                }
                if file {
                    for name in crate::ui::console_library::programs(dir) {
                        rows.push(line(Act::AddFile(dir.join(&name)), "file-play", &name));
                    }
                }
                rows
            }
            Overlay::Failed(id, _, _) => vec![Row::new(
                Kind::Pills,
                vec![
                    Item::main(
                        Act::Screen(Screen::Trouble(id.clone())),
                        "stethoscope",
                        self.tr("Why?", "Neden açılmadı?"),
                    ),
                    Item::pill(Act::Close, "x", self.tr("Close", "Kapat"), false),
                ],
            )],
            Overlay::Ask(_, yes, act) => vec![Row::new(
                Kind::Pills,
                vec![
                    Item::pill(Act::Close, "x", self.tr("Cancel", "Vazgeç"), false),
                    Item::main(act.clone(), "check", yes.clone()),
                ],
            )],
            Overlay::Read(_, _, options) => vec![Row::new(
                Kind::Pills,
                options
                    .iter()
                    .enumerate()
                    .map(|(n, (text, act))| match n {
                        0 => Item::main(act.clone(), "check", text.clone()),
                        _ => Item::pill(act.clone(), "x", text.clone(), false),
                    })
                    .collect(),
            )],
            Overlay::Picture(_) => vec![Row::new(
                Kind::Pills,
                vec![Item::pill(
                    Act::Close,
                    "x",
                    self.tr("Close", "Kapat"),
                    false,
                )],
            )],
            Overlay::Pick(_, options) => {
                // Things to do, or one of several to choose.
                let choice = options.iter().any(|(_, _, on)| *on);
                options
                    .iter()
                    .map(|(label, act, on)| {
                        let icon = match (choice, on) {
                            (false, _) => "chevron-right",
                            (true, true) => "circle-check",
                            (true, false) => "circle",
                        };
                        line(act.clone(), icon, label)
                    })
                    .collect()
            }
            Overlay::Keyboard => {
                // The games that match what is typed, first (they can be chosen).
                let found: Vec<Item> = self
                    .keyboard_found()
                    .into_iter()
                    .take(4)
                    .map(|g| {
                        let (played, _) = self.playtime(&g.game_id());
                        let mut sub = vec![self.kind_label(g).to_string()];
                        if played > 0 {
                            sub.push(self.played_short(played));
                        }
                        let mut i = Item::line(
                            Act::Screen(Screen::Game(g.id.clone())),
                            "gamepad-2",
                            g.name.clone(),
                            Value::None,
                        );
                        i.sub = sub.join(" · ");
                        if let Look::Line { art, .. } = &mut i.look {
                            *art = Some(Art::Game(g.id.clone()));
                        }
                        i
                    })
                    .collect();
                let keys = match self.global.language {
                    arkor_core::Language::Tr => KEYS,
                    arkor_core::Language::En => KEYS_EN,
                };
                let keys = if self.console.symbols { SYMBOLS } else { keys };
                let upper = self.console.shift && !self.console.symbols;
                let turkish = self.global.language == arkor_core::Language::Tr;
                let mut rows: Vec<Row> = keys
                    .iter()
                    .map(|line| {
                        Row::new(
                            Kind::Keys,
                            line.chars()
                                .map(|c| {
                                    // Turkish capitals: i → İ, ı → I.
                                    let c = match (upper, turkish, c) {
                                        (true, true, 'i') => 'İ',
                                        (true, true, 'ı') => 'I',
                                        (true, _, c) => c.to_uppercase().next().unwrap_or(c),
                                        (false, _, c) => c,
                                    };
                                    Item::key(Act::Key(c), c.to_string(), 1.)
                                })
                                .collect(),
                        )
                    })
                    .collect();
                rows.push(Row::new(
                    Kind::Keys,
                    vec![
                        Item::key(Act::Shift, if upper { "⇪" } else { "⇧" }, 1.5),
                        Item::key(
                            Act::Symbols,
                            if self.console.symbols { "abc" } else { "?123" },
                            1.5,
                        ),
                        Item::key(Act::Key(' '), self.tr("Space", "Boşluk"), 3.),
                        Item::key(Act::Backspace, "⌫", 1.5),
                        Item::key(Act::Done, self.tr("Done", "Tamam"), 2.5),
                    ],
                ));
                if !found.is_empty() {
                    rows.insert(0, Row::new(Kind::Pills, found));
                }
                rows
            }
        }
    }
}

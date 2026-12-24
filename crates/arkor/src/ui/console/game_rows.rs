//! The rows of a game's page and its menu.

use super::*;

impl Library {
    pub(in crate::ui) fn game_rows(&self, id: &str) -> Vec<Row> {
        let Some(g) = self.library.get(id).cloned() else {
            return Vec::new();
        };
        let gid = g.game_id().to_string();
        let mut pills = vec![if self.running.contains_key(&gid) {
            Item::main(Act::Stop(gid.clone()), "square", self.tr("Stop", "Durdur"))
        } else {
            Item::main(Act::Play(gid.clone()), "play", self.tr("Play", "Oyna"))
        }];
        // The game's own settings, its saves and mods; then what its store does with it.
        pills.push(Item::pill(
            Act::Screen(Screen::GameSettings(g.id.clone())),
            "sliders-horizontal",
            self.tr("Settings", "Ayarlar"),
            false,
        ));
        pills.extend(
            self.saves_pill()
                .filter(|_| self.entry().is_some_and(|e| e.id == g.id))
                .map(|mut p| {
                    p.label = self.tr("Saves", "Kayıtlar").into();
                    p
                }),
        );
        pills.push(Item::pill(
            Act::Screen(Screen::Mods(g.id.clone())),
            "puzzle",
            self.tr("Mods", "Modlar"),
            false,
        ));
        let shop = self.entry_shop(&g);
        if let Some((shop, id)) = &shop {
            pills.push(
                match (self.removing_pill(*shop, id), self.shop_job(*shop, id)) {
                    (Some(pill), _) => pill,
                    (None, Some((key, f))) => Item::pill(
                        Act::Download(key),
                        "download",
                        match f {
                            Some(f) => self.percent(f),
                            None => self.tr("In queue", "Sırada").into(),
                        },
                        true,
                    ),
                    (None, None) if self.shop_update(*shop, id) => Item::pill(
                        Act::Update(*shop, id.clone()),
                        "circle-arrow-up",
                        self.tr("Update", "Güncelle"),
                        true,
                    ),
                    (None, None) => Item::pill(
                        Act::Repair(*shop, id.clone()),
                        "shield-check",
                        self.tr("Check", "Denetle"),
                        false,
                    ),
                },
            );
        }
        pills.push(self.more_item(&g.id));
        let mut rows = vec![Row::new(Kind::Pills, pills)];
        // The switches need the game's profile, which is the selected game's.
        if self.entry().is_some_and(|e| e.id == g.id) {
            // The quick switches: one quiet row of small buttons, lit when on.
            let quick = crate::ui::features::QUICK
                .into_iter()
                .enumerate()
                .map(|(ix, (key, _, _))| {
                    let (_, icon, on) = self.quick_label(key);
                    Item::pill(Act::Opt(Opt::Quick(ix)), icon, self.quick_short(key), on)
                })
                .collect();
            rows.push(Row::titled(
                self.tr("Quick settings", "Hızlı ayarlar"),
                Kind::Pills,
                quick,
            ));
        }
        rows
    }

    /// A quick switch's name on its small button.
    pub(super) fn quick_short(&self, key: &str) -> &'static str {
        match key {
            "mangohud" => "FPS",
            "gamescope" => "Gamescope",
            "lsfg" => self.tr("Frame generation", "Kare üretimi"),
            "vkbasalt" => self.tr("Sharpening", "Keskinlik"),
            _ => self.tr("Keep awake", "Uyku engelle"),
        }
    }

    /// The round "…" button of a game.
    pub(super) fn more_item(&self, id: &str) -> Item {
        Item::pill(
            Act::GameMore(id.to_string()),
            "ellipsis",
            self.tr("More", "Diğer"),
            false,
        )
    }

    /// What the "…" button of a game offers.
    pub(in crate::ui) fn game_more(&mut self, id: &str) {
        let Some(g) = self.library.get(id).cloned() else {
            return;
        };
        let mut options: Vec<(String, Act)> = vec![(
            self.tr("Arrange", "Düzenle").into(),
            Act::EditGame(g.id.clone()),
        )];
        if self.entry().is_some_and(|e| e.id == g.id)
            && matches!(
                g.kind,
                GameKind::Windows | GameKind::Epic { .. } | GameKind::Amazon { .. }
            )
        {
            let proton = Opt::Game(crate::ui::console_settings::GameOpt::Proton);
            let value = match self.opt_value(&proton) {
                Value::Choice(t) | Value::Text(t) => format!("Proton · {t}"),
                _ => "Proton".into(),
            };
            options.push((value, Act::Opt(proton)));
        }
        if let GameKind::Steam { appid } = &g.kind
            && let Some(row) = appid.parse().ok().and_then(|a| self.steam_pills(a))
        {
            options.extend(row.items.into_iter().map(|i| (i.label, i.act)));
        }
        if let Some((shop, sid)) = self.entry_shop(&g)
            && self.removing_pill(shop, &sid).is_none()
        {
            options.push((
                self.tr("Uninstall", "Kaldır").into(),
                Act::AskUninstall(shop, sid),
            ));
        }
        options.push((self.tr("Close", "Kapat").into(), Act::Close));
        let options = options.into_iter().map(|(t, a)| (t, a, false)).collect();
        self.console_overlay(Overlay::Pick(g.name.clone(), options));
    }

    /// The button of a game that is being removed.
    pub(super) fn removing_pill(&self, shop: Shop, id: &str) -> Option<Item> {
        self.shops
            .removing
            .contains(&(shop, id.to_string()))
            .then(|| {
                let text = if self.shops.is_installed(shop, id) {
                    self.tr("Uninstalling…", "Kaldırılıyor…")
                } else {
                    self.tr("Calling it off…", "İptal ediliyor…")
                };
                Item::pill(Act::Nothing, "loader-circle", text, false)
            })
    }
}

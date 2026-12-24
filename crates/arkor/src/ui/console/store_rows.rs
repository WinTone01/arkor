//! The rows of the stores, their games and the downloads.

use super::*;

impl Library {
    pub(super) fn store_rows(&self) -> Vec<Row> {
        let tab = self.shops.tab;
        let mut pills = vec![
            self.search_item(),
            Item::pill(
                Act::ShopTab(None),
                "layout-grid",
                self.tr("All", "Tümü"),
                tab.is_none(),
            ),
        ];
        for shop in Shop::ALL {
            pills.push(Item::pill(
                Act::ShopTab(Some(shop)),
                shops_page::shop_icon(shop),
                shop.short_name(),
                tab == Some(shop),
            ));
        }
        pills.push(Item::pill(
            Act::OnlyInstalled,
            "hard-drive",
            self.tr("Installed", "Kurulu"),
            self.shops.only_installed,
        ));
        let mut rows = vec![Row::new(Kind::Pills, pills)];
        let logins: Vec<Item> = Shop::ALL
            .into_iter()
            .filter(|s| tab.is_none_or(|t| t == *s))
            .filter(|s| {
                !self.shops.logged_in(*s)
                    || self
                        .shops
                        .errors
                        .get(s)
                        .is_some_and(|e| crate::ui::shops::login_ended(e))
            })
            .map(|s| {
                Item::pill(
                    Act::Login(s),
                    "log-in",
                    format!("{} · {}", s.name(), self.tr("log in", "giriş yap")),
                    false,
                )
            })
            .collect();
        if !logins.is_empty() {
            rows.push(Row::new(Kind::Pills, logins));
        }
        let items = self
            .shops
            .shown(tab)
            .into_iter()
            .filter_map(|(s, ix)| self.shop_item(s, ix))
            .collect();
        rows.extend(self.grid(items));
        rows
    }

    /// A Steam game's download by its queue key.
    pub(super) fn steam_item(&self, key: &str) -> Option<steam_downloads::Item> {
        let (shop, id, _) = shops::parse_key(key)?;
        (shop == Shop::Steam).then_some(())?;
        let id: u32 = id.parse().ok()?;
        steam_downloads::items().into_iter().find(|i| i.appid == id)
    }

    /// What Steam does with a download, and what it is.
    pub(in crate::ui) fn steam_step(&self, i: &steam_downloads::Item) -> &'static str {
        use steam_downloads::Step;
        match i.step {
            Step::Off => self.tr("Steam is closed", "Steam kapalı"),
            Step::Waiting => self.tr("Waiting in Steam", "Steam'de sırada"),
            Step::Paused => self.tr("Paused in Steam", "Steam'de duraklatıldı"),
            Step::Preparing => self.tr("Preparing", "Hazırlanıyor"),
            Step::Downloading => self.tr("Downloading", "İndiriliyor"),
            Step::Installing => self.tr("Installing", "Kuruluyor"),
        }
    }

    /// A line for something Steam downloads, or has waiting.
    pub(super) fn steam_row(&self, i: &steam_downloads::Item) -> Row {
        use steam_downloads::Step;
        let what = if i.update {
            self.tr("Update", "Güncelleme")
        } else {
            self.tr("Installation", "Kurulum")
        };
        let value = if i.running && i.total > 0 {
            self.percent(i.done as f32 / i.total as f32)
        } else {
            self.steam_step(i).to_string()
        };
        let icon = match i.step {
            Step::Preparing | Step::Downloading | Step::Installing => "download",
            Step::Waiting => "clock",
            Step::Paused | Step::Off => "play",
        };
        let mut item = Item::line(
            Act::SteamDownload(i.appid),
            icon,
            i.name.clone(),
            Value::Text(value),
        );
        let mut sub = vec![format!("Steam · {what}")];
        if i.running && i.step != Step::Downloading {
            sub.push(self.steam_step(i).into());
        }
        if i.total > 0 {
            sub.push(format!(
                "{} / {}",
                progress::human_bytes(i.done),
                progress::human_bytes(i.total)
            ));
        }
        if i.speed > 1. {
            sub.push(format!("{}/s", progress::human_bytes(i.speed as u64)));
        }
        item.sub = sub.join(" · ");
        item.progress = (i.total > 0).then(|| i.done as f32 / i.total as f32);
        if let Look::Line { art, .. } = &mut item.look {
            *art = Some(Art::Shop(Shop::Steam, i.appid.to_string()));
        }
        Row::new(Kind::Line, vec![item])
    }

    pub(super) fn download_rows(&self) -> Vec<Row> {
        let view = self.console.dl_view;
        let waiting = self
            .downloads
            .updates
            .iter()
            .filter(|u| !downloads::pending(&u.key))
            .count()
            + usize::from(self.app_update.available.is_some());
        let busy = progress::list().len() + downloads::items().len();
        let count = |label: &str, n: usize| {
            if n > 0 {
                format!("{label}  {n}")
            } else {
                label.to_string()
            }
        };
        let tabs = vec![
            Item::pill(
                Act::DlView(0),
                "download",
                count(self.tr("Downloads", "İndirmeler"), busy),
                view == 0,
            ),
            Item::pill(
                Act::DlView(1),
                "circle-arrow-up",
                count(self.tr("Updates", "Güncellemeler"), waiting),
                view == 1,
            ),
            Item::pill(
                Act::DlView(2),
                "package",
                self.tr("Installed", "Kurulu"),
                view == 2,
            ),
        ];
        let mut rows = vec![Row::new(Kind::Pills, tabs)];
        match view {
            1 => rows.extend(self.console_update_rows()),
            2 => rows.extend(self.console_installed_rows()),
            _ => {
                // A newer Arkor is worth a look from here too.
                if self.app_update.available.is_some() {
                    rows.push(self.console_arkor_row());
                }
                let before = rows.len();
                rows.extend(self.downloading_rows());
                if rows.len() == before {
                    let mut empty = Item::line(
                        Act::DlView(1),
                        "circle-check",
                        self.tr("Nothing is downloading", "Şu an bir şey inmiyor"),
                        Value::None,
                    );
                    empty.sub = self
                        .tr(
                            "Games and tools show here while they download.",
                            "Oyunlar ve araçlar inerken burada görünür.",
                        )
                        .into();
                    rows.push(Row::new(Kind::Line, vec![empty]));
                }
            }
        }
        rows
    }

    /// What downloads now, what waits, and what was done lately.
    pub(super) fn downloading_rows(&self) -> Vec<Row> {
        let mut rows = Vec::new();
        let art =
            |key: &str| shops::parse_key(key).map(|(shop, id, _)| Art::Shop(shop, id.to_string()));
        let active = progress::list();
        let steam = steam_downloads::items();
        rows.extend(self.steam_move_row());
        // What goes on now: Arkor's own, then Steam's.
        for e in &active {
            if self.steam_item(&e.key).is_some() {
                continue;
            }
            let mut item = Item::line(
                Act::DownloadMenu(e.key.clone()),
                "download",
                e.label.clone(),
                Value::Text(match e.fraction() {
                    Some(f) => self.percent(f),
                    None => String::new(),
                }),
            );
            item.sub = match e.total {
                Some(t) => format!(
                    "{} / {} · {}/s",
                    progress::human_bytes(e.done),
                    progress::human_bytes(t),
                    progress::human_bytes(e.speed as u64)
                ),
                None => self.tr("Preparing", "Hazırlanıyor").into(),
            };
            item.progress = Some(e.fraction().unwrap_or(0.));
            if let Look::Line { art: a, .. } = &mut item.look {
                *a = art(&e.key);
            }
            rows.push(Row::new(Kind::Line, vec![item]));
        }
        rows.extend(
            steam
                .iter()
                .filter(|i| i.running)
                .map(|i| self.steam_row(i)),
        );
        // Then what waits, in its order: Steam's queue, Arkor's queue.
        let queued = rows.len();
        rows.extend(
            steam
                .iter()
                .filter(|i| !i.running)
                .map(|i| self.steam_row(i)),
        );
        for i in downloads::items() {
            if active.iter().any(|e| e.key == i.key) || self.steam_item(&i.key).is_some() {
                continue;
            }
            let (icon, text) = match &i.state {
                State::Queued => ("clock", self.tr("Waiting", "Bekliyor").to_string()),
                State::Paused => ("play", self.tr("Paused", "Duraklatıldı").to_string()),
                State::Failed(_) => ("rotate-ccw", self.tr("Failed", "Başarısız").to_string()),
            };
            let mut item = Item::line(
                Act::DownloadMenu(i.key.clone()),
                icon,
                i.label.clone(),
                Value::Text(text),
            );
            if let State::Failed(e) = &i.state {
                item.sub = self.shop_error(e);
            }
            if let Look::Line { art: a, .. } = &mut item.look {
                *a = art(&i.key);
            }
            rows.push(Row::new(Kind::Line, vec![item]));
        }
        if let Some(first) = rows.get_mut(queued) {
            first.title = Some(self.tr("In queue", "Sırada").into());
        }
        // What is done: small cards side by side.
        let now = arkor_core::stats::now();
        let done: Vec<Item> = downloads::history()
            .into_iter()
            .take(6)
            .map(|f| {
                let mut item = Item::line(
                    Act::Nothing,
                    if f.ok { "circle-check" } else { "circle-x" },
                    f.label.clone(),
                    Value::None,
                );
                item.sub = if f.ok {
                    crate::ui::game_page::ago(now.saturating_sub(f.at), self.global.language)
                } else {
                    f.report.clone()
                };
                if let Look::Line { art: a, .. } = &mut item.look {
                    *a = art(&f.key);
                }
                item
            })
            .collect();
        if !done.is_empty() {
            rows.push(Row::titled(
                self.tr("Completed", "Tamamlananlar"),
                Kind::Pills,
                done,
            ));
        }
        rows
    }

    /// One of Steam's downloads was chosen.
    pub(super) fn console_steam_download(&mut self, appid: u32) {
        use steam_downloads::Step;
        let items = steam_downloads::items();
        let Some(i) = items.iter().find(|i| i.appid == appid).cloned() else {
            return;
        };
        let mut options = Vec::new();
        let control = steam_control::on();
        // Paused by itself, it only goes on in Steam (or with Steam under control).
        if matches!(i.step, Step::Paused | Step::Off)
            && (control || steam_control::wanted() || !i.held)
        {
            options.push((self.tr("Go on", "Sürdür"), Act::SteamGoOn(appid)));
        }
        if control {
            if i.running || i.step == Step::Waiting {
                options.push((self.tr("Pause", "Duraklat"), Act::SteamPause(appid)));
            }
            // Its place among those that are not paused by themselves.
            let queue: Vec<u32> = items.iter().filter(|q| !q.held).map(|q| q.appid).collect();
            if let Some(at) = queue.iter().position(|q| *q == appid) {
                if at > 0 {
                    options.push((
                        self.tr("Download it first", "Önce bunu indir"),
                        Act::SteamPlace(appid, 0),
                    ));
                }
                if at > 1 {
                    options.push((
                        self.tr("Move up", "Yukarı taşı"),
                        Act::SteamPlace(appid, at - 1),
                    ));
                }
                if at + 1 < queue.len() {
                    options.push((
                        self.tr("Move down", "Aşağı taşı"),
                        Act::SteamPlace(appid, at + 1),
                    ));
                }
            }
        } else if !i.running && !i.held && items.len() > 1 && items[0].appid != appid {
            // Not the one that comes first anyway.
            options.push((
                self.tr(
                    "Download it first (Steam restarts)",
                    "Önce bunu indir (Steam yeniden başlar)",
                ),
                Act::SteamFirst(appid),
            ));
        }
        if !i.update {
            options.push((
                self.tr("Call the installation off", "Kurulumu iptal et"),
                Act::CallOff(appid),
            ));
        }
        options.push((
            self.tr("Open Steam's downloads", "Steam'in indirmelerini aç"),
            Act::ShowSteam,
        ));
        options.push((self.tr("Close", "Kapat"), Act::Close));
        let title = format!("{} · {}", i.name, self.steam_step(&i));
        let options = options
            .into_iter()
            .map(|(t, a)| (t.to_string(), a, false))
            .collect();
        self.console_overlay(Overlay::Pick(title, options));
    }

    /// One of Arkor's downloads was chosen.
    pub(super) fn console_download_menu(&mut self, key: &str) {
        let items = downloads::items();
        let item = items.iter().find(|i| i.key == key);
        let running = progress::running(key);
        let label = item
            .map(|i| i.label.clone())
            .or_else(|| {
                progress::list()
                    .into_iter()
                    .find(|e| e.key == key)
                    .map(|e| e.label)
            })
            .unwrap_or_default();
        let mut options = Vec::new();
        if let Some(i) = item {
            options.push(match &i.state {
                State::Queued => (self.tr("Pause", "Duraklat"), Act::Download(key.into())),
                State::Paused => (self.tr("Go on", "Sürdür"), Act::Download(key.into())),
                State::Failed(_) => (
                    self.tr("Try again", "Yeniden dene"),
                    Act::Download(key.into()),
                ),
            });
            // Its place among those that wait.
            let waiting: Vec<&str> = items
                .iter()
                .filter(|i| !progress::running(&i.key) && self.steam_item(&i.key).is_none())
                .map(|i| i.key.as_str())
                .collect();
            if !running && let Some(at) = waiting.iter().position(|k| *k == key) {
                if at > 0 {
                    options.push((
                        self.tr("To the front", "En öne al"),
                        Act::FirstDownload(key.into()),
                    ));
                    options.push((
                        self.tr("Move up", "Yukarı taşı"),
                        Act::MoveDownload(key.into(), true),
                    ));
                }
                if at + 1 < waiting.len() {
                    options.push((
                        self.tr("Move down", "Aşağı taşı"),
                        Act::MoveDownload(key.into(), false),
                    ));
                }
            }
            options.push((
                self.tr("Cancel it", "İptal et"),
                Act::CancelDownload(key.into()),
            ));
        }
        options.push((self.tr("Close", "Kapat"), Act::Close));
        let options = options
            .into_iter()
            .map(|(t, a)| (t.to_string(), a, false))
            .collect();
        self.console_overlay(Overlay::Pick(label, options));
    }

    pub(super) fn shop_game_rows(&self, shop: Shop, id: &str) -> Vec<Row> {
        if let Some(pill) = self.removing_pill(shop, id) {
            return vec![Row::new(Kind::Pills, vec![pill])];
        }
        // Steam installs it, or has stopped in the middle of it.
        if shop == Shop::Steam
            && let Some(i) = self.steam_item(&shops::key(shop, id)).filter(|i| !i.update)
        {
            use steam_downloads::Step;
            let mut pills = Vec::new();
            if matches!(i.step, Step::Paused | Step::Off) {
                let (act, text) = if i.held && !steam_control::wanted() {
                    (
                        Act::ShowSteam,
                        self.tr("Paused in Steam: open it", "Steam'de duraklatıldı: aç"),
                    )
                } else {
                    (
                        Act::SteamGoOn(i.appid),
                        self.tr("Go on installing", "Kurulumu sürdür"),
                    )
                };
                pills.push(Item::main(act, "play", text));
            } else if steam_control::on() {
                pills.push(Item::main(
                    Act::SteamPause(i.appid),
                    "pause",
                    self.tr("Pause", "Duraklat"),
                ));
            }
            pills.push(Item::pill(
                Act::CallOff(i.appid),
                "x",
                self.tr("Call the installation off", "Kurulumu iptal et"),
                false,
            ));
            return vec![Row::new(Kind::Pills, pills), self.steam_row(&i)];
        }
        if let Some((key, fraction)) = self.shop_job(shop, id) {
            let mut item = Item::line(
                Act::Download(key.clone()),
                "download",
                match fraction {
                    Some(_) => self.tr("Downloading", "İndiriliyor"),
                    None => self.tr("In queue", "Sırada"),
                },
                Value::Text(fraction.map_or(String::new(), |f| self.percent(f))),
            );
            item.progress = fraction;
            return vec![
                Row::new(
                    Kind::Pills,
                    vec![
                        Item::main(
                            Act::Download(key.clone()),
                            "pause",
                            self.tr("Pause / go on", "Duraklat / sürdür"),
                        ),
                        Item::pill(
                            Act::CancelDownload(key),
                            "x",
                            self.tr("Cancel", "İptal et"),
                            false,
                        ),
                    ],
                ),
                Row::new(Kind::Line, vec![item]),
            ];
        }
        let sid = id.to_string();
        if self.shops.is_installed(shop, id) {
            let mut pills = vec![Item::main(
                Act::ShopPlay(shop, sid.clone()),
                "play",
                self.tr("Play", "Oyna"),
            )];
            if self.shop_update(shop, id) {
                pills.push(Item::pill(
                    Act::Update(shop, sid.clone()),
                    "circle-arrow-up",
                    self.tr("Update", "Güncelle"),
                    true,
                ));
            }
            pills.extend([
                Item::pill(
                    Act::Repair(shop, sid.clone()),
                    "shield-check",
                    self.tr("Check files", "Dosyaları denetle"),
                    false,
                ),
                Item::pill(
                    Act::AskUninstall(shop, sid),
                    "trash",
                    self.tr("Uninstall", "Kaldır"),
                    false,
                ),
            ]);
            let mut rows = vec![Row::new(Kind::Pills, pills)];
            if shop == Shop::Steam {
                rows.extend(id.parse().ok().and_then(|a| self.steam_pills(a)));
            }
            return rows;
        }
        let Some(g) = self
            .shops
            .game
            .as_ref()
            .filter(|g| g.shop == shop && g.game.id == id)
        else {
            return Vec::new();
        };
        let mut pills = Vec::new();
        if !self.shops.logged_in(shop) {
            pills.push(Item::main(
                Act::Login(shop),
                "log-in",
                self.tr("Log in", "Giriş yap"),
            ));
        } else {
            let text = match &g.info {
                // No need to wait for the store: the usual choices are used.
                None => self.tr("Install", "Kur").into(),
                Some(Err(e)) => self.shop_error(e),
                Some(Ok(info)) => match (g.missing_space(), info.download) {
                    (Some((need, free)), _) => format!(
                        "{}: {} / {}",
                        self.tr("Not enough space", "Yeterli yer yok"),
                        progress::human_bytes(free),
                        progress::human_bytes(need)
                    ),
                    (None, Some(n)) => format!(
                        "{} · {}",
                        self.tr("Install", "Kur"),
                        progress::human_bytes(n)
                    ),
                    (None, None) => self.tr("Install", "Kur").into(),
                },
            };
            if shops_page::can_install(g) {
                pills.push(Item::main(Act::Install, "download", text));
            } else {
                let icon = if g.info.is_none() {
                    "clock"
                } else {
                    "triangle-alert"
                };
                pills.push(Item::pill(Act::Nothing, icon, text, false));
            }
        }
        let mut rows = vec![Row::new(Kind::Pills, pills)];
        let line = |act, icon, label: &str, value| {
            Row::new(Kind::Line, vec![Item::line(act, icon, label, value)])
        };
        if let Some(c) = &g.compat {
            rows.extend(self.compat_rows(c));
        }
        if g.game.linux && g.game.windows {
            rows.push(line(
                Act::Platform(!g.linux),
                "monitor",
                self.tr("Version", "Sürüm"),
                Value::Text(if g.linux { "Linux" } else { "Windows" }.into()),
            ));
        }
        if let Some(Ok(info)) = &g.info {
            if info.languages.len() > 1 {
                rows.push(line(
                    Act::GameLanguage,
                    "languages",
                    self.tr("Language", "Dil"),
                    Value::Text(shops_page::language_name(&g.language)),
                ));
            }
            for (n, d) in info.dlcs.iter().enumerate() {
                let mut row = line(
                    Act::Dlc(d.id.clone()),
                    "package-plus",
                    &d.title,
                    Value::Switch(g.dlcs.contains(&d.id)),
                );
                if n == 0 {
                    row.title = Some("DLC".into());
                }
                rows.push(row);
            }
        }
        let steam = shop == Shop::Steam;
        if steam && !self.console.steam_folders.is_empty() {
            rows.push(line(
                Act::Opt(Opt::SteamFolder),
                "hard-drive",
                self.tr("Install on", "Kurulacağı yer"),
                self.opt_value(&Opt::SteamFolder),
            ));
        }
        if !g.linux && !steam {
            let mut proton = line(
                Act::Opt(Opt::InstallProton),
                "wine",
                "Proton",
                self.opt_value(&Opt::InstallProton),
            );
            proton.title = Some(self.tr("How it runs", "Nasıl çalışacak").into());
            rows.push(proton);
            rows.push(line(
                Act::Folder(FolderFor::Prefix),
                "folder-cog",
                "Wine prefix",
                Value::Text(match &g.prefix {
                    Some(p) => p.display().to_string(),
                    None => self.tr("Its own", "Kendi prefix'i").into(),
                }),
            ));
        }
        let mut menu = line(
            Act::Opt(Opt::InstallMenu),
            "layout-grid",
            self.tr("In the app menu", "Uygulama menüsünde"),
            Value::Switch(g.menu),
        );
        menu.title = Some(
            self.tr("Shortcuts and folder", "Kısayollar ve klasör")
                .into(),
        );
        rows.push(menu);
        rows.push(line(
            Act::Opt(Opt::InstallDesktop),
            "monitor",
            self.tr("On the desktop", "Masaüstünde"),
            Value::Switch(g.desktop),
        ));
        if !steam {
            rows.push(line(
                Act::Folder(FolderFor::Install),
                "folder",
                self.tr("Folder", "Klasör"),
                Value::Text(g.dir.display().to_string()),
            ));
        }
        rows
    }

    /// What is known about a game on Linux, as lines (with a warning when it will not work).
    pub(in crate::ui) fn compat_rows(&self, c: &arkor_launch::compat::Compat) -> Vec<Row> {
        use arkor_launch::compat::{AntiCheat, Deck};
        let mut parts = Vec::new();
        if let Some(a) = c.anticheat {
            parts.push(match a {
                AntiCheat::Supported | AntiCheat::Running => self
                    .tr("anti-cheat works", "hile koruması çalışıyor")
                    .to_string(),
                AntiCheat::Planned => self
                    .tr("anti-cheat planned", "hile koruması planlanıyor")
                    .into(),
                AntiCheat::Broken => self.tr("anti-cheat broken", "hile koruması bozuk").into(),
                AntiCheat::Denied => self
                    .tr(
                        "anti-cheat refuses Linux",
                        "hile koruması Linux'u reddediyor",
                    )
                    .into(),
            });
        }
        if let Some(t) = &c.protondb {
            parts.push(format!("ProtonDB {t}"));
        }
        if let Some(d) = c.deck {
            parts.push(
                match d {
                    Deck::Verified => self.tr("Deck verified", "Deck doğrulanmış"),
                    Deck::Playable => self.tr("Deck playable", "Deck oynanabilir"),
                    Deck::Unsupported => self.tr("Deck unsupported", "Deck desteklenmiyor"),
                }
                .to_string(),
            );
        }
        if parts.is_empty() {
            return Vec::new();
        }
        let mut item = Item::line(
            Act::Nothing,
            if c.warns() {
                "triangle-alert"
            } else {
                "shield-check"
            },
            self.tr("On Linux", "Linux'ta"),
            Value::Text(parts.join(" · ")),
        );
        if c.warns() {
            item.sub = self
                .tr(
                    "Online play will not work, and there is a risk of a ban.",
                    "Çevrim içi oyun çalışmaz ve ban riski var.",
                )
                .into();
        }
        vec![Row::new(Kind::Line, vec![item])]
    }
}

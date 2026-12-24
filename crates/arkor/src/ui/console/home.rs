//! The rows of the home screen and the library.

use super::*;

impl Library {
    /// Library entries by when they were played last, the never played ones left out.
    pub(in crate::ui) fn console_recent(&self) -> Vec<&LibraryGame> {
        let mut games: Vec<(u64, &LibraryGame)> = self
            .library
            .games
            .iter()
            .filter(|g| !g.hidden)
            .filter_map(|g| self.playtime(&g.game_id()).1.map(|t| (t, g)))
            .collect();
        games.sort_by_key(|(t, _)| std::cmp::Reverse(*t));
        games.into_iter().map(|(_, g)| g).collect()
    }

    pub(super) fn console_all(&self) -> Vec<&LibraryGame> {
        let mut games: Vec<&LibraryGame> =
            self.library.games.iter().filter(|g| !g.hidden).collect();
        games.sort_by_key(|g| g.name.to_lowercase());
        games
    }

    /// The rows of the screen.
    pub(in crate::ui) fn console_rows(&self) -> Vec<Row> {
        match self.console.screen() {
            Screen::Home => self.home_rows(),
            Screen::Library => self.library_rows(),
            Screen::Stores => self.store_rows(),
            Screen::Downloads => self.download_rows(),
            Screen::Settings => self.setting_rows(),
            Screen::Game(id) => self.game_rows(&id),
            Screen::ShopGame(shop, id) => self.shop_game_rows(shop, &id),
            Screen::GameSettings(id) => self.game_setting_rows(&id),
            Screen::GameCat(id, c) => {
                if self.entry().is_some_and(|e| e.id == id) {
                    self.game_cat_rows(c)
                } else {
                    Vec::new()
                }
            }
            Screen::SettingsCat(c) => {
                // Every setting says what it does under its name.
                let mut rows = self.app_cat_rows(c);
                for item in rows.iter_mut().flat_map(|r| r.items.iter_mut()) {
                    if item.sub.is_empty()
                        && matches!(item.look, Look::Line { .. })
                        && let Act::Opt(o) = &item.act
                    {
                        item.sub = self.app_opt_help(o).to_string();
                    }
                }
                rows
            }
            Screen::Steam(app, page) => self.steam_page_rows(app, page),
            Screen::Saves(id) => self.saves_rows(&id),
            Screen::Mods(id) => self.mods_rows(&id),
            Screen::Quick(id) => self.quick_rows(&id),
            Screen::PadTest => self.pad_test_rows(),
            Screen::AddGames => self.add_rows(),
            Screen::Covers(id) => self.cover_rows(&id),
            Screen::Trouble(id) => self.trouble_rows(&id),
        }
    }

    /// How the home is laid out, by the console theme.
    pub(in crate::ui) fn home_style(&self) -> HomeStyle {
        match self.console_theme().home_layout() {
            "cinema" => HomeStyle::Cinema,
            "compact" => HomeStyle::Compact,
            "grid" => HomeStyle::Grid,
            "spotlight" => HomeStyle::Spotlight,
            "minimal" => HomeStyle::Minimal,
            _ => HomeStyle::Rail,
        }
    }

    /// The home with a rail of covers (at the top, or at the bottom in the cinema).
    pub(in crate::ui) fn home_glass(&self) -> bool {
        self.console.screen() == Screen::Home
            && matches!(self.home_style(), HomeStyle::Rail | HomeStyle::Cinema)
    }

    /// The row of the home's rail.
    pub(in crate::ui) fn rail_row(&self) -> usize {
        usize::from(self.home_style() == HomeStyle::Cinema)
    }

    /// The games on the glass home's rail: what runs, then what was played last, then the
    /// rest of the library.
    pub(in crate::ui) fn home_rail(&self) -> Vec<&LibraryGame> {
        let mut recent = self.console_recent();
        recent.sort_by_key(|g| !self.running.contains_key(&g.game_id().to_string()));
        let mut rail = recent;
        for g in self.console_all() {
            if !rail.iter().any(|r| r.id == g.id) {
                rail.push(g);
            }
        }
        rail.truncate(40);
        rail
    }

    /// How big a game is on the disk: its store says, or its folder was measured.
    pub(in crate::ui) fn game_size(&self, g: &LibraryGame) -> Option<u64> {
        if let Some((shop, id)) = self.entry_shop(g)
            && let Some(size) = self.shops.installed(shop, &id).and_then(|i| i.size)
        {
            return Some(size);
        }
        self.console.sizes.get(&g.id).copied().flatten()
    }

    /// Measures the folder of the game the screen is about, once.
    pub(in crate::ui) fn console_want_size(&mut self, cx: &mut Context<Self>) {
        let id = match self.console.screen() {
            Screen::Home => self.home_pick().map(|g| g.id.clone()),
            Screen::Game(id) => Some(id),
            _ => None,
        };
        let Some(id) = id else { return };
        if cfg!(test) || self.console.sizes.contains_key(&id) {
            return;
        }
        self.console.sizes.insert(id.clone(), None);
        let Some(g) = self.library.get(&id) else {
            return;
        };
        if self.game_size(g).is_some() {
            return;
        }
        let (g, all) = (g.clone(), self.library.games.clone());
        let prefixes = self.global.prefixes_dir();
        let bg = cx.background_executor().clone();
        cx.spawn(async move |this, cx| {
            let bytes = bg
                .spawn(async move { arkor_launch::storage::game_size(&g, &all, &prefixes) })
                .await;
            let _ = this.update(cx, |this, cx| {
                this.console.sizes.insert(id, (bytes > 0).then_some(bytes));
                cx.notify();
            });
        })
        .detach();
    }

    /// The game the home is about: where the rail's focus is, or was left; in the other
    /// layouts the cover the focus was on last, else what was played last.
    pub(in crate::ui) fn home_pick(&self) -> Option<&LibraryGame> {
        if !matches!(self.home_style(), HomeStyle::Rail | HomeStyle::Cinema) {
            return self
                .console
                .home_game
                .as_deref()
                .and_then(|id| self.library.get(id))
                .filter(|g| !g.hidden)
                .or_else(|| self.console_recent().first().copied())
                .or_else(|| self.console_all().first().copied());
        }
        let rail = self.home_rail();
        let col = self.console.focus().col_of(self.rail_row());
        rail.get(col.min(rail.len().saturating_sub(1))).copied()
    }

    /// The home's buttons for the game it is about: Play (or Stop), its page and "…".
    pub(super) fn home_buttons(&self, g: &LibraryGame) -> Row {
        let gid = g.game_id().to_string();
        let play = if self.running.contains_key(&gid) {
            Item::main(Act::Stop(gid), "square", self.tr("Stop", "Durdur"))
        } else {
            Item::main(Act::Play(gid), "play", self.tr("Play", "Oyna"))
        };
        Row::new(
            Kind::Pills,
            vec![
                play,
                Item::pill(
                    Act::Screen(Screen::Game(g.id.clone())),
                    "layout-grid",
                    self.tr("Game page", "Oyun sayfası"),
                    false,
                ),
                self.more_item(&g.id),
            ],
        )
    }

    pub(super) fn home_rows(&self) -> Vec<Row> {
        let style = self.home_style();
        // A grid of every game under the buttons (the spotlight's at the right of its card).
        if matches!(
            style,
            HomeStyle::Grid | HomeStyle::Spotlight | HomeStyle::Minimal
        ) && let Some(g) = self.home_pick()
        {
            let items: Vec<Item> = self
                .console_all()
                .iter()
                .map(|g| self.game_item(g))
                .collect();
            let mut grid = self.grid(items);
            if style != HomeStyle::Spotlight
                && let Some(first) = grid.first_mut()
            {
                first.title = Some(self.tr("Library", "Kütüphane").into());
            }
            let mut rows = vec![self.home_buttons(g)];
            rows.extend(grid);
            return rows;
        }
        if self.home_glass() {
            let rail = self.home_rail();
            if let Some(g) = self.home_pick() {
                let mut covers: Vec<Item> = rail.iter().map(|g| self.game_item(g)).collect();
                // The rail ends with the way to every game.
                covers.push(Item::pill(
                    Act::Screen(Screen::Library),
                    "layout-grid",
                    self.tr("All games", "Tüm oyunlar"),
                    false,
                ));
                let rail = Row::new(Kind::Shelf, covers);
                let buttons = self.home_buttons(g);
                // The cinema has its buttons over the rail at the bottom.
                return if style == HomeStyle::Cinema {
                    vec![buttons, rail]
                } else {
                    vec![rail, buttons]
                };
            }
        }
        let mut rows: Vec<Row> = self
            .home_pick()
            .map(|g| self.home_buttons(g))
            .into_iter()
            .collect();
        let mut recent = self.console_recent();
        // What runs comes first.
        recent.sort_by_key(|g| !self.running.contains_key(&g.game_id().to_string()));
        let shelf = |games: &[&LibraryGame]| games.iter().map(|g| self.game_item(g)).collect();
        if !recent.is_empty() {
            rows.push(Row::titled(
                self.tr("Continue playing", "Oynamaya devam et"),
                Kind::Shelf,
                shelf(&recent[..recent.len().min(12)]),
            ));
        }
        let favorites: Vec<&LibraryGame> = self
            .console_all()
            .into_iter()
            .filter(|g| g.favorite)
            .collect();
        if !favorites.is_empty() {
            rows.push(Row::titled(
                self.tr("Favourites", "Favoriler"),
                Kind::Shelf,
                shelf(&favorites),
            ));
        }
        let all = self.console_all();
        if !all.is_empty() {
            rows.push(Row::titled(
                self.tr("Library", "Kütüphane"),
                Kind::Shelf,
                shelf(&all[..all.len().min(80)]),
            ));
        }
        for shop in Shop::ALL {
            let items: Vec<Item> = (0..self.shops.owned(shop).len())
                .filter(|ix| {
                    let g = &self.shops.owned(shop)[*ix];
                    !self.shops.is_installed(shop, &g.id)
                })
                .take(30)
                .filter_map(|ix| self.shop_item(shop, ix))
                .collect();
            if !items.is_empty() {
                rows.push(Row::titled(
                    format!(
                        "{} {}",
                        self.tr("Install from", "Kurulabilir:"),
                        shop.name()
                    ),
                    Kind::Shelf,
                    items,
                ));
            }
        }
        if rows.is_empty() {
            rows.push(Row::new(
                Kind::Pills,
                vec![
                    Item::main(
                        Act::Screen(Screen::Stores),
                        "store",
                        self.tr("Stores", "Mağazalar"),
                    ),
                    Item::pill(
                        Act::Screen(Screen::AddGames),
                        "plus",
                        self.tr("Add games", "Oyun ekle"),
                        false,
                    ),
                ],
            ));
        }
        rows
    }

    pub(super) fn search_item(&self) -> Item {
        let q = self.console.query.trim();
        if q.is_empty() {
            Item::pill(Act::Search, "search", self.tr("Search", "Ara"), false)
        } else {
            Item::pill(Act::ClearSearch, "x", format!("“{q}”"), true)
        }
    }

    pub(in crate::ui) fn grid(&self, items: Vec<Item>) -> Vec<Row> {
        let cols = self.console.cols.max(1);
        items
            .chunks(cols)
            .map(|c| Row::new(Kind::Grid, c.to_vec()))
            .collect()
    }

    pub(super) fn library_rows(&self) -> Vec<Row> {
        let f = &self.console.filter;
        let mut pills = vec![
            self.search_item(),
            Item::pill(
                Act::Filter(Filter::All),
                "layout-grid",
                self.tr("All", "Tümü"),
                *f == Filter::All,
            ),
            Item::pill(
                Act::Filter(Filter::Recent),
                "clock",
                self.tr("Recent", "Son oynanan"),
                *f == Filter::Recent,
            ),
        ];
        // The filters stay together (the categories with them), then sorting and adding:
        // the order the focus moves in is the order on the screen.
        let (filters, rest): (Vec<Item>, Vec<Item>) = self
            .library_pills()
            .into_iter()
            .partition(|i| matches!(i.act, Act::Filter(_)));
        pills.extend(filters);
        for c in self.categories() {
            let filter = Filter::Category(c.clone());
            let on = *f == filter;
            pills.push(Item::pill(Act::Filter(filter), "folder", c, on));
        }
        pills.extend(rest);
        let games = match f {
            Filter::Recent => self.console_recent(),
            Filter::Hidden => self.library.games.iter().filter(|g| g.hidden).collect(),
            _ => self.console_sorted(),
        };
        let needle = self.console.query.trim().to_lowercase();
        let items = games
            .into_iter()
            .filter(|g| match f {
                Filter::Category(c) => g.category.as_ref() == Some(c),
                Filter::Favorites => g.favorite,
                _ => true,
            })
            .filter(|g| needle.is_empty() || arkor_core::fuzzy::matches(&needle, &g.name))
            .map(|g| self.game_item(g))
            .collect();
        let mut rows = vec![Row::new(Kind::Pills, pills)];
        rows.extend(self.grid(items));
        rows
    }
}

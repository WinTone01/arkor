//! The wide pictures behind the console's screens.

use super::*;

impl Library {
    // ---- What is behind the screen ----

    /// The picture that goes with an item.
    pub(in crate::ui) fn console_behind(&mut self, art: &Art, cx: &mut Context<Self>) -> Option<Behind> {
        use cover_art::Size;
        let wide = |path| Behind {
            path,
            size: Size::Wide,
        };
        let blur = |path| Behind {
            path,
            size: Size::Blur,
        };
        match art {
            Art::Game(id) => {
                let g = self.library.get(id)?.clone();
                if let GameKind::Steam { appid } = &g.kind
                    && let Some(p) = self.steam_hero(appid)
                {
                    return Some(wide(p));
                }
                if let Some((shop, sid)) = g.origin.as_deref().and_then(shops::from_origin) {
                    let sid = sid.to_string();
                    if let Some(p) = self.shop_wide(shop, &sid, cx) {
                        return Some(wide(p));
                    }
                }
                if let Some(p) = self.game_hero(&g, cx) {
                    return Some(wide(p));
                }
                // No wide picture anywhere: the cover as a poster.
                self.covers.get(id).cloned().flatten().map(|path| Behind {
                    path,
                    size: Size::Cover,
                })
            }
            Art::File(path, true) => Some(wide(path.clone())),
            Art::File(..) => None,
            Art::Shop(shop, id) => match self.shop_wide(*shop, id, cx) {
                Some(p) => Some(wide(p)),
                None => self.shop_cover(*shop, id, cx).map(blur),
            },
        }
    }

    /// A wide picture from SteamGridDB for a game no store gives one for; asked for once.
    pub(super) fn game_hero(&mut self, g: &LibraryGame, cx: &mut Context<Self>) -> Option<PathBuf> {
        if let Some(known) = self.console.game_heroes.get(&g.id) {
            return known.clone();
        }
        let found = arkor_launch::covers::hero(&g.id);
        self.console.game_heroes.insert(g.id.clone(), found.clone());
        let key = self.global.steamgriddb_key.clone();
        if found.is_none()
            && !cfg!(test)
            && !key.trim().is_empty()
            && !arkor_launch::covers::hero_missing(&g.id)
        {
            let game = g.clone();
            let bg = cx.background_executor().clone();
            cx.spawn(async move |this, cx| {
                let id = game.id.clone();
                let got = bg
                    .spawn(async move { arkor_launch::covers::fetch_hero(&game, &key) })
                    .await;
                if let Ok(Some(path)) = got {
                    let _ = this.update(cx, |this, cx| {
                        this.console.game_heroes.insert(id, Some(path));
                        cx.notify();
                    });
                }
            })
            .detach();
        }
        found
    }

    pub(in crate::ui) fn steam_hero(&mut self, appid: &str) -> Option<PathBuf> {
        if let Some(known) = self.console.heroes.get(appid) {
            return known.clone();
        }
        let found = arkor_launch::covers::steam_hero(appid);
        self.console.heroes.insert(appid.to_string(), found.clone());
        found
    }
}

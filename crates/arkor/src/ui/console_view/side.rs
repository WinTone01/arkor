//! The panel beside a list.

use super::*;

impl Library {
    pub(in crate::ui) fn side_kind(&self) -> Side {
        match self.console.screen() {
            Screen::Settings | Screen::GameSettings(_) => Side::List,
            Screen::SettingsCat(_) | Screen::GameCat(..) => Side::Inside,
            Screen::Downloads => Side::Flat,
            _ => Side::None,
        }
    }

    /// Where the rows of a two-column settings screen begin (at 1080p).
    pub(super) fn side_top(&self) -> Option<f32> {
        // The rows begin 12 points lower (see `console_body`).
        match self.console.screen() {
            Screen::Settings | Screen::SettingsCat(_) => Some(272.),
            Screen::GameSettings(_) | Screen::GameCat(..) => Some(286.),
            _ => None,
        }
    }

    /// The head of a settings screen: where it is, its title and what it is about.
    pub(super) fn console_side(
        &mut self,
        item: &Option<Item>,
        f: Frame,
        cx: &mut Context<Self>,
    ) -> Option<Div> {
        let u = f.u;
        if self.side_kind() == Side::None {
            return None;
        }
        let screen = self.console.screen();
        // What a category shows is read before it is opened, and while it is.
        if let Some(Act::Screen(Screen::SettingsCat(c))) = item.as_ref().map(|i| &i.act) {
            self.console_warm(*c, cx);
        }
        if let Screen::SettingsCat(c) = &screen {
            self.console_warm(*c, cx);
        }
        let game_name = |this: &Self, id: &str| {
            this.library
                .get(id)
                .map(|g| g.name.to_uppercase())
                .unwrap_or_default()
        };
        let settings = self.tr("SETTINGS", "AYARLAR").to_string();
        let (crumb, icon, title, help, cover): (String, Option<&'static str>, String, String, Option<String>) =
            match &screen {
                Screen::Settings => (
                    settings,
                    None,
                    self.tr("Arkor, games and this device", "Arkor, oyunlar ve bu cihaz").into(),
                    self.tr(
                        "Choose a category. Each one says what is inside it.",
                        "Bir kategori seç. Her biri içinde ne olduğunu söyler.",
                    )
                    .into(),
                    None,
                ),
                Screen::GameSettings(id) => (
                    game_name(self, id),
                    None,
                    self.tr("Game settings", "Oyun ayarları").into(),
                    self.tr(
                        "Only for this game; your other games keep theirs.",
                        "Yalnızca bu oyun için; diğer oyunların kendi ayarları kalır.",
                    )
                    .into(),
                    Some(id.clone()),
                ),
                Screen::SettingsCat(c) => {
                    let (icon, title) = self.app_cat_title(*c);
                    (settings, Some(icon), title.into(), self.app_cat_help(*c).into(), None)
                }
                Screen::GameCat(id, c) => {
                    let (icon, title) = self.game_cat_title(*c);
                    (
                        game_name(self, id),
                        Some(icon),
                        title.into(),
                        self.game_cat_help(*c).into(),
                        None,
                    )
                }
                _ => return None,
            };
        let lead = match (icon, cover) {
            (Some(icon), _) => Some(
                div()
                    .size(px(84. * u))
                    .flex_none()
                    .rounded(px(22. * u))
                    .flex()
                    .items_center()
                    .justify_center()
                    .bg(pal::accent().opacity(0.22))
                    .child(style::icon(icon, 40. * u, pal::accent_light()))
                    .into_any_element(),
            ),
            (None, Some(id)) => {
                Some(self.console_art(&Art::Game(id), "", (60. * u, 90. * u, 10. * u), cx))
            }
            _ => None,
        };
        Some(
            div().absolute().inset_0().child(
                div()
                    .absolute()
                    .left(px(f.margin))
                    .top(px(136. * u))
                    .w(px(f.width))
                    .flex()
                    .items_center()
                    .gap(px(24. * u))
                    .children(lead)
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap(px(6. * u))
                            .child(
                                spaced(&crumb, 15. * u, 0.12)
                                    .text_size(px(15. * u))
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(cpal::muted()),
                            )
                            .child(
                                div()
                                    .text_size(px(44. * u))
                                    .line_height(relative(1.15))
                                    .font_weight(FontWeight::BOLD)
                                    .truncate()
                                    .child(title),
                            )
                            .child(
                                div()
                                    .text_size(px(21. * u))
                                    .text_color(cpal::muted())
                                    .truncate()
                                    .child(help),
                            ),
                    ),
            ),
        )
    }
}

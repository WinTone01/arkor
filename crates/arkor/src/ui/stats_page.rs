//! The Statistics page (Tools → Statistics): a year in review (or all time) of what was
//! played, when and how much, and the play journal of the last days. From the session
//! history `arkor run` keeps (see `arkor_core::stats`); play time from before it existed
//! counts in the totals per game only.

use arkor_core::stats::{self, Session, Summary};
use gpui::prelude::FluentBuilder;
use gpui::{Context, Div, FontWeight, div, prelude::*, px};

use super::style::{self, pal};
use super::{Library, widgets};

#[derive(Default)]
pub(super) struct StatsUi {
    sessions: Option<Vec<Session>>,
    /// The year shown (`None`: all time).
    year: Option<i32>,
    picked_year: bool,
    /// The play journal is shown instead of the year.
    pub(super) journal: bool,
}

const MONTHS_EN: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];
const MONTHS_TR: [&str; 12] = [
    "Oca", "Şub", "Mar", "Nis", "May", "Haz", "Tem", "Ağu", "Eyl", "Eki", "Kas", "Ara",
];
const DAYS_EN: [&str; 7] = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];
const DAYS_TR: [&str; 7] = ["Pzt", "Sal", "Çar", "Per", "Cum", "Cmt", "Paz"];

impl Library {
    /// A play time in the UI's language: "1 h 20 min" / "1 sa. 20 dk.", whole hours from
    /// ten on.
    pub(super) fn duration(&self, secs: u64) -> String {
        duration_in(self.global.language == arkor_core::Language::Tr, secs)
    }

    fn game_name_of(&self, game: &str) -> String {
        let id = game.split_once(':').map_or(game, |(_, id)| id);
        self.library
            .get(id)
            .map(|g| g.name.clone())
            .unwrap_or_else(|| game.to_string())
    }

    /// A row of bars: (label, value).
    fn bars(&self, items: &[(String, u64)]) -> Div {
        let max = items.iter().map(|(_, v)| *v).max().unwrap_or(0).max(1);
        let mut row = div().flex().items_end().gap_1().h(px(140.));
        for (label, v) in items {
            let h = (*v as f32 / max as f32 * 110.).max(if *v > 0 { 3. } else { 1. });
            row = row.child(
                div()
                    .flex_1()
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_end()
                    .gap_1()
                    .h_full()
                    .child(div().w_full().h(px(h)).rounded_t(px(4.)).bg(if *v > 0 {
                        pal::accent().opacity(0.85)
                    } else {
                        pal::text().opacity(0.08)
                    }))
                    .child(
                        div()
                            .text_xs()
                            .text_color(pal::faint())
                            .child(label.clone()),
                    ),
            );
        }
        row
    }

    /// A number with what it counts, as a tile in a row of equal tiles.
    fn stat_tile(&self, label: &'static str, value: String) -> Div {
        div()
            .rounded(px(12.))
            .bg(pal::raised())
            .flex_1()
            .flex_basis(px(0.))
            .min_w_0()
            .px(px(16.))
            .py(px(16.))
            .flex()
            .flex_col()
            .gap(px(6.))
            .child(div().text_sm().text_color(pal::muted()).child(label))
            .child(
                div()
                    .text_size(px(22.))
                    .font_weight(FontWeight::BOLD)
                    .text_color(pal::text())
                    .child(value),
            )
    }

    /// The month bars with their hours above, the busiest one in full colour.
    fn month_bars(&self, items: &[(String, u64)]) -> Div {
        let max = items.iter().map(|(_, v)| *v).max().unwrap_or(0).max(1);
        let mut row = div().flex().items_end().gap(px(12.)).h(px(150.));
        for (label, v) in items {
            let h = (*v as f32 / max as f32 * 94.).max(if *v > 0 { 4. } else { 2. });
            let top = *v == max && *v > 0;
            let hours = (*v + 1800) / 3600;
            row = row.child(
                div()
                    .flex_1()
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_end()
                    .gap(px(8.))
                    .h_full()
                    .when(*v > 0, |d| {
                        d.child(
                            div()
                                .text_xs()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(pal::text())
                                .child(hours.to_string()),
                        )
                    })
                    .child(div().w_full().h(px(h)).rounded(px(4.)).bg(if top {
                        pal::accent()
                    } else if *v > 0 {
                        pal::accent().opacity(0.5)
                    } else {
                        pal::text().opacity(0.06)
                    }))
                    .child(
                        div()
                            .text_xs()
                            .text_color(pal::muted())
                            .child(label.clone()),
                    ),
            );
        }
        row
    }

    /// The library entry of a session's game (`local:id`).
    fn stats_entry(&self, game: &str) -> Option<arkor_core::library::LibraryGame> {
        let id = game.split_once(':').map_or(game, |(_, id)| id);
        self.library.get(id).cloned()
    }

    /// Opens a game's page from its session id.
    fn stats_open_game(&mut self, game: &str, cx: &mut Context<Self>) {
        if let Some(ix) = self.games.iter().position(|g| g.id.to_string() == game) {
            self.select(super::Selection::Game(ix), cx);
        }
    }

    /// A game's wide picture (or its cover) at `w`×`h`.
    fn stats_picture(&mut self, game: &str, w: f32, h: f32, cx: &mut Context<Self>) -> gpui::AnyElement {
        let entry = self.stats_entry(game);
        if let Some(e) = &entry
            && let Some((path, size)) = self.game_picture(e, cx)
        {
            return div()
                .w(px(w))
                .h(px(h))
                .flex_none()
                .rounded(px(10.))
                .overflow_hidden()
                .bg(gpui::black())
                .child(super::cover_art::backdrop(path, size, 10.).size_full())
                .into_any_element();
        }
        let name = entry.map(|e| e.name).unwrap_or_default();
        div()
            .w(px(w))
            .h(px(h))
            .flex_none()
            .rounded(px(10.))
            .bg(style::accent_gradient())
            .flex()
            .items_center()
            .justify_center()
            .text_size(px(h * 0.4))
            .font_weight(FontWeight::BOLD)
            .text_color(pal::on_accent())
            .child(name.chars().next().map(|c| c.to_uppercase().to_string()).unwrap_or_default())
            .into_any_element()
    }

    pub(super) fn render_stats_page(&mut self, cx: &mut Context<Self>) -> Div {
        if self.stats_ui.sessions.is_none() {
            self.stats_ui.sessions = Some(stats::sessions());
        }
        let sessions = self.stats_ui.sessions.clone().unwrap_or_default();
        if self.stats_ui.journal {
            return self.render_journal_page(&sessions, cx);
        }
        let years = stats::years(&sessions);
        if !self.stats_ui.picked_year {
            self.stats_ui.year = years.first().copied();
        }
        let year = self.stats_ui.year;
        let tr = self.global.language == arkor_core::Language::Tr;
        let this_year = stats::local_day(stats::now()).year;
        let lead = match year {
            Some(y) if y == this_year => format!("{y} · {}", self.tr("This year so far", "Bu yılın özeti")),
            Some(y) => format!("{y} · {}", self.tr("Year in review", "Yılın özeti")),
            None => self.tr("All time", "Tüm zamanlar").to_string(),
        };
        let header = style::page_head(
            self.nav_title(super::shell::Nav::Stats),
            lead,
            Some(
                style::icon_label_button(
                    "open-journal",
                    "notebook-pen",
                    self.tr("Play journal", "Oyun günlüğü"),
                    false,
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    this.stats_ui.journal = true;
                    cx.notify();
                }))
                .into_any_element(),
            ),
        );
        if sessions.is_empty() {
            return div().flex().flex_col().gap(px(24.)).child(header).child(style::note(
                self.tr("Nothing played yet", "Henüz oynanan bir şey yok"),
                self.tr(
                    "Play a game: its sessions are counted from now on (play time from before shows on each game's page).",
                    "Bir oyun oyna: oturumlar bundan sonra sayılır (önceki oynama süreleri her oyunun sayfasında görünür).",
                ),
            ));
        }
        let mut picker = div().flex().flex_wrap().gap(px(8.));
        for (ix, y) in years.iter().copied().enumerate() {
            picker = picker.child(
                style::pill(("stats-year", ix), year == Some(y))
                    .child(y.to_string())
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.stats_ui.year = Some(y);
                        this.stats_ui.picked_year = true;
                        cx.notify();
                    })),
            );
        }
        picker = picker.child(
            style::pill("stats-all", year.is_none())
                .child(self.tr("All time", "Tüm zamanlar"))
                .on_click(cx.listener(|this, _, _, cx| {
                    this.stats_ui.year = None;
                    this.stats_ui.picked_year = true;
                    cx.notify();
                })),
        );
        let s: Summary = stats::summarize(&sessions, year);
        let in_tr = self.global.language == arkor_core::Language::Tr;
        let fmt = move |x: u64| duration_in(in_tr, x);
        let tiles = div()
            .flex()
            .gap(px(16.))
            .child(self.stat_tile(self.tr("Play time", "Oynama süresi"), fmt(s.total)))
            .child(self.stat_tile(self.tr("Games", "Oyun"), s.per_game.len().to_string()))
            .child(self.stat_tile(self.tr("Sessions", "Oturum"), s.sessions.to_string()))
            .child(self.stat_tile(
                self.tr("Longest streak", "En uzun seri"),
                format!("{} {}", s.best_streak, self.tr("days", "gün")),
            ));
        let month_name = |m: usize| if tr { MONTHS_TR[m] } else { MONTHS_EN[m] };
        let months: Vec<(String, u64)> = (0..12)
            .map(|m| (month_name(m).to_string(), s.per_month[m]))
            .collect();
        let month_card = style::card()
            .px(px(24.))
            .pt(px(20.))
            .pb(px(18.))
            .child(self.month_bars(&months));

        // The most played game and the year's goal, in one card.
        let mut feature = style::card().flex().flex_col().px(px(24.)).py(px(8.));
        if let Some((game, secs)) = s.per_game.first().cloned() {
            let picture = self.stats_picture(&game, 116., 54., cx);
            let g = game.clone();
            feature = feature.child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(16.))
                    .py(px(14.))
                    .child(picture)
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
                                    .truncate()
                                    .child(self.game_name_of(&game)),
                            )
                            .child(div().text_sm().text_color(pal::muted()).child(format!(
                                "{}  ·  {}",
                                if year.is_some() {
                                    self.tr("Most played this year", "Bu yıl en çok oynanan")
                                } else {
                                    self.tr("Most played", "En çok oynanan")
                                },
                                fmt(secs)
                            ))),
                    )
                    .child(
                        style::go_button("stats-top-game", self.tr("Go to game", "Oyuna git"))
                            .on_click(cx.listener(move |this, _, _, cx| this.stats_open_game(&g, cx))),
                    ),
            );
        }
        if let Some(y) = year {
            feature = feature.child(
                div()
                    .border_t_1()
                    .border_color(pal::glass_spec().border)
                    .child(self.render_goal(y, &s, cx)),
            );
        }

        // Everything else, as before: weekdays, hours, the top ten and highlights.
        let weekdays: Vec<(String, u64)> = (0..7)
            .map(|d| {
                (
                    if tr { DAYS_TR[d] } else { DAYS_EN[d] }.to_string(),
                    s.per_weekday[d],
                )
            })
            .collect();
        let hours: Vec<(String, u64)> = (0..24)
            .map(|h| {
                (
                    if h % 6 == 0 { h.to_string() } else { String::new() },
                    s.per_hour[h],
                )
            })
            .collect();
        let most = s.per_game.first().map(|(_, v)| *v).unwrap_or(1).max(1);
        let top_rows: Vec<gpui::AnyElement> = s
            .per_game
            .iter()
            .take(10)
            .map(|(game, secs)| {
                div()
                    .flex()
                    .items_center()
                    .gap_3()
                    .py(px(12.))
                    .child(div().w(px(220.)).truncate().child(self.game_name_of(game)))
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
                                    .w(gpui::relative(*secs as f32 / most as f32))
                                    .bg(pal::accent()),
                            ),
                    )
                    .child(
                        div()
                            .w(px(90.))
                            .text_sm()
                            .text_color(pal::muted())
                            .child(fmt(*secs)),
                    )
                    .into_any_element()
            })
            .collect();
        let mut facts: Vec<gpui::AnyElement> = Vec::new();
        if let Some(l) = &s.longest {
            let d = stats::local_day(l.start);
            facts.push(
                style::row(
                    self.tr("Longest session", "En uzun oturum"),
                    format!(
                        "{} · {} · {:02}.{:02}.{}",
                        self.game_name_of(&l.game),
                        fmt(l.secs()),
                        d.day,
                        d.month,
                        d.year
                    ),
                    None,
                )
                .into_any_element(),
            );
        }
        facts.push(
            style::row(
                self.tr("Days with play", "Oyunlu gün"),
                s.days_played.to_string(),
                None,
            )
            .into_any_element(),
        );
        if year.is_some() && !s.new_games.is_empty() {
            facts.push(
                style::row(
                    self.tr("Started this year", "Bu yıl başlananlar"),
                    s.new_games
                        .iter()
                        .take(6)
                        .map(|g| self.game_name_of(g))
                        .collect::<Vec<_>>()
                        .join(", "),
                    None,
                )
                .into_any_element(),
            );
        }
        let small_chart = |title: &'static str, bars: Div| {
            div().flex_1().flex_basis(px(0.)).min_w_0().child(
                style::card()
                    .flex()
                    .flex_col()
                    .gap(px(16.))
                    .px(px(24.))
                    .py(px(22.))
                    .child(
                        div()
                            .text_lg()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(pal::text())
                            .child(title),
                    )
                    .child(bars),
            )
        };

        div()
            .flex()
            .flex_col()
            .gap(px(24.))
            .child(header)
            .child(picker)
            .child(tiles)
            .child(month_card)
            .child(feature)
            .child(
                div()
                    .flex()
                    .gap(px(16.))
                    .child(small_chart(
                        self.tr("By day of the week", "Haftanın günlerine göre"),
                        self.bars(&weekdays),
                    ))
                    .child(small_chart(self.tr("By hour", "Saatlere göre"), self.bars(&hours))),
            )
            .child(style::rows_card(
                Some(self.tr("Most played", "En çok oynananlar").into()),
                top_rows,
            ))
            .child(style::rows_card(
                Some(self.tr("Highlights", "Öne çıkanlar").into()),
                facts,
            ))
    }

    /// The play journal: a card per day with what was played and the notes of that day.
    fn render_journal_page(&mut self, sessions: &[Session], cx: &mut Context<Self>) -> Div {
        let tr = self.global.language == arkor_core::Language::Tr;
        let in_tr = self.global.language == arkor_core::Language::Tr;
        let fmt = move |x: u64| duration_in(in_tr, x);
        let notes = stats::notes();
        let today = stats::local_day(stats::now());
        let note_input = self.submit_field(
            "journal-note",
            self.tr("What happened today?", "Bugün neler oldu?"),
            cx,
            |this, text, cx| {
                let r = stats::add_note("", text);
                this.report(r);
                cx.notify();
            },
        );
        let mut days = stats::journal(sessions, 30);
        for n in &notes {
            let d = stats::local_day(n.at);
            if !days
                .iter()
                .any(|(x, _)| (x.year, x.month, x.day) == (d.year, d.month, d.day))
            {
                days.push((d, Vec::new()));
            }
        }
        // Today always has its card, for the note.
        if !days
            .iter()
            .any(|(x, _)| (x.year, x.month, x.day) == (today.year, today.month, today.day))
        {
            days.push((today, Vec::new()));
        }
        days.sort_by_key(|(d, _)| std::cmp::Reverse((d.year, d.month, d.day)));
        days.truncate(30);
        let months_long_tr = [
            "Ocak", "Şubat", "Mart", "Nisan", "Mayıs", "Haziran", "Temmuz", "Ağustos", "Eylül",
            "Ekim", "Kasım", "Aralık",
        ];
        let months_long_en = [
            "January", "February", "March", "April", "May", "June", "July", "August",
            "September", "October", "November", "December",
        ];
        let weekdays_tr = ["Pazartesi", "Salı", "Çarşamba", "Perşembe", "Cuma", "Cumartesi", "Pazar"];
        let weekdays_en = ["Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday"];
        let mut page = div()
            .flex()
            .flex_col()
            .gap(px(24.))
            .child(div().flex().child(
                style::back_link("journal-back", self.nav_title(super::shell::Nav::Stats)).on_click(
                    cx.listener(|this, _, _, cx| {
                        this.stats_ui.journal = false;
                        cx.notify();
                    }),
                ),
            ))
            .child(style::page_head(
                self.tr("Play journal", "Oyun günlüğü"),
                self.tr("Leave a note on the days you played.", "Oynadığın günlere bir not bırak."),
                None,
            ));
        let mut note_input = Some(note_input);
        for (ix, (d, games)) in days.iter().enumerate() {
            let ago = today.ordinal() - d.ordinal();
            let title = match ago {
                0 => self.tr("Today", "Bugün").to_string(),
                1 => self.tr("Yesterday", "Dün").to_string(),
                _ => {
                    let wd = d.weekday as usize;
                    let m = (d.month as usize).saturating_sub(1).min(11);
                    if tr {
                        format!("{} {}, {}", d.day, months_long_tr[m], weekdays_tr[wd])
                    } else {
                        format!("{}, {} {}", weekdays_en[wd], months_long_en[m], d.day)
                    }
                }
            };
            let total: u64 = games.iter().map(|(_, s)| *s).sum();
            let mut rows: Vec<gpui::AnyElement> = Vec::new();
            if ago == 0
                && let Some(input) = note_input.take()
            {
                rows.push(div().pb(px(6.)).child(input).into_any_element());
            }
            for (gix, (game, secs)) in games.iter().enumerate() {
                let count = sessions
                    .iter()
                    .filter(|s| {
                        let x = stats::local_day(s.start);
                        s.game == *game && (x.year, x.month, x.day) == (d.year, d.month, d.day)
                    })
                    .count();
                let picture = self.stats_picture(game, 116., 54., cx);
                let g = game.clone();
                rows.push(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(16.))
                        .py(px(6.))
                        .child(picture)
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
                                        .truncate()
                                        .child(self.game_name_of(game)),
                                )
                                .child(div().text_sm().text_color(pal::muted()).truncate().child({
                                    // One session: its length; more: how many too. A note
                                    // about this game that day follows.
                                    let mut meta = if count > 1 {
                                        format!("{count} {}  ·  {}", self.tr("sessions", "oturum"), fmt(*secs))
                                    } else {
                                        fmt(*secs)
                                    };
                                    if let Some(n) = notes.iter().find(|n| {
                                        let x = stats::local_day(n.at);
                                        n.game == *game && (x.year, x.month, x.day) == (d.year, d.month, d.day)
                                    }) {
                                        meta.push_str("  ·  ");
                                        meta.push_str(&n.text);
                                    }
                                    meta
                                })),
                        )
                        .child(
                            style::go_button(("journal-game", ix * 64 + gix), self.tr("Details", "Ayrıntılar"))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.stats_ui.journal = false;
                                    this.stats_open_game(&g, cx)
                                })),
                        )
                        .into_any_element(),
                );
            }
            for n in notes.iter().filter(|n| {
                let x = stats::local_day(n.at);
                (x.year, x.month, x.day) == (d.year, d.month, d.day)
                    && (n.game.is_empty() || !games.iter().any(|(g, _)| *g == n.game))
            }) {
                let text = if n.game.is_empty() {
                    n.text.clone()
                } else {
                    format!("{}: {}", self.game_name_of(&n.game), n.text)
                };
                rows.push(
                    div()
                        .flex()
                        .items_start()
                        .gap(px(12.))
                        .py(px(14.))
                        .child(style::icon("pencil", 15., pal::muted()))
                        .child(div().flex_1().min_w_0().text_sm().text_color(pal::text_soft()).child(text))
                        .into_any_element(),
                );
            }
            // The second card ends with the busiest day of the last week.
            let mut busiest = None;
            if ix == 1 || (ix == 0 && days.len() == 1) {
                let week: Vec<_> = days
                    .iter()
                    .filter(|(x, g)| today.ordinal() - x.ordinal() < 7 && !g.is_empty())
                    .collect();
                if let Some((bd, bg)) = week.iter().max_by_key(|(x, g)| (g.len(), x.ordinal())) {
                    let name = if tr {
                        weekdays_tr[bd.weekday as usize]
                    } else {
                        weekdays_en[bd.weekday as usize]
                    };
                    let played: u64 = bg.iter().map(|(_, s)| *s).sum();
                    busiest = Some(
                        div()
                            .mt(px(6.))
                            .border_t_1()
                            .border_color(pal::glass_spec().border)
                            .child(style::row(
                                self.tr("Busiest day of the week", "Haftanın en yoğun günü"),
                                format!("{name}  ·  {}", fmt(played)),
                                Some(
                                    style::tag(
                                        format!("{} {}", bg.len(), self.tr("games", "oyun")),
                                        pal::accent_light(),
                                    )
                                    .into_any_element(),
                                ),
                            )),
                    );
                }
            }
            let _ = total;
            page = page.child(
                style::card()
                    .flex()
                    .flex_col()
                    .gap(px(4.))
                    .px(px(24.))
                    .pt(px(20.))
                    .pb(px(if busiest.is_some() { 4. } else { 12. }))
                    .child(
                        div()
                            .pb(px(8.))
                            .text_lg()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(pal::text())
                            .child(title),
                    )
                    .children(rows.into_iter().map(|r| div().child(r)))
                    .children(busiest),
            );
        }
        page
    }

    /// The year's goal of games to beat, and the year as a picture to share.
    fn render_goal(&mut self, year: i32, s: &Summary, cx: &mut Context<Self>) -> Div {
        let beaten = stats::beaten_in(&stats::status_history(), year);
        let goal = self.global.beat_goal;
        let step = |this: &mut Self, d: i32| {
            this.global.beat_goal = (this.global.beat_goal as i32 + d).clamp(0, 500) as u32;
            let r = this.global.save();
            this.report(r);
        };
        let n = beaten.len() as u32;
        let frac = if goal > 0 { (n as f32 / goal as f32).min(1.) } else { 0. };
        let tr = self.global.language == arkor_core::Language::Tr;
        let done = if goal > 0 {
            if tr {
                format!("{n} / {goal} oyun bitirdin")
            } else {
                format!("{n} of {goal} games beaten")
            }
        } else if tr {
            format!("{n} oyun bitirdin · hedef yok")
        } else {
            format!("{n} games beaten · no goal")
        };
        let svg = self.year_card_svg(year, s, n);
        div()
            .flex()
            .flex_col()
            .gap(px(12.))
            .py(px(18.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(12.))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(pal::text())
                            .child(format!("{}  ·  {done}", self.tr("Goal for the year", "Yıllık hedef"))),
                    )
                    .when(goal > 0, |d| {
                        d.child(style::tag(
                            format!("%{}", (frac * 100.).round() as u32),
                            pal::accent_light(),
                        ))
                    }),
            )
            .child(
                div()
                    .h(px(6.))
                    .rounded_full()
                    .bg(pal::text().opacity(0.08))
                    .child(
                        div()
                            .h_full()
                            .rounded_full()
                            .bg(pal::accent())
                            .w(gpui::relative(frac)),
                    ),
            )
            .when(!beaten.is_empty(), |d| {
                d.child(
                    div().text_sm().text_color(pal::muted()).child(
                        beaten
                            .iter()
                            .map(|(g, _)| self.game_name_of(g))
                            .collect::<Vec<_>>()
                            .join(" · "),
                    ),
                )
            })
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap(px(12.))
                    .child(div().text_sm().text_color(pal::muted()).child(self.tr(
                        "Games to beat this year (a game counts when set to Beaten):",
                        "Bu yıl bitirmek istediğin oyun (durumu Bitirdim olunca sayılır):",
                    )))
                    .child(widgets::stepper_control(
                        if goal == 0 {
                            self.tr("None", "Yok").to_string()
                        } else {
                            goal.to_string()
                        },
                        widgets::step_button("goal-", "−").on_click(cx.listener(move |this, _, _, cx| {
                            step(this, -1);
                            cx.notify();
                        })),
                        widgets::step_button("goal+", "+").on_click(cx.listener(move |this, _, _, cx| {
                            step(this, 1);
                            cx.notify();
                        })),
                    ))
                    .child(div().flex_1())
                    .child(
                        style::icon_label_button(
                            "year-card",
                            "image-down",
                            self.tr("Save the year as a picture", "Yılı resim olarak kaydet"),
                            false,
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            match save_year_card(year, &svg) {
                                Ok(path) => {
                                    this.status = Some(path.display().to_string().into());
                                    if let Some(dir) = path.parent() {
                                        let _ = std::process::Command::new("xdg-open").arg(dir).spawn();
                                    }
                                }
                                Err(e) => this.status = Some(format!("{e:#}").into()),
                            }
                            cx.notify();
                        })),
                    ),
            )
    }

    /// The year in numbers, drawn as an SVG card (1080×1350).
    fn year_card_svg(&self, year: i32, s: &Summary, beaten: u32) -> String {
        let esc = |t: &str| {
            t.replace('&', "&amp;")
                .replace('<', "&lt;")
                .replace('>', "&gt;")
                .replace('"', "&quot;")
        };
        let mut games = String::new();
        for (i, (g, secs)) in s.per_game.iter().take(5).enumerate() {
            games.push_str(&format!(
                r##"<text x="90" y="{}" font-size="40" fill="#e9e4ff">{}. {}</text><text x="990" y="{}" font-size="36" fill="#b9a8ff" text-anchor="end">{}</text>"##,
                760 + i * 80,
                i + 1,
                esc(&self.game_name_of(g)),
                760 + i * 80,
                esc(&self.duration(*secs))
            ));
        }
        let t = |en: &'static str, tr: &'static str| esc(self.tr(en, tr));
        format!(
            r##"<svg xmlns="http://www.w3.org/2000/svg" width="1080" height="1350" viewBox="0 0 1080 1350">
<defs><linearGradient id="g" x1="0" y1="0" x2="1" y2="1"><stop offset="0" stop-color="#1b1035"/><stop offset="1" stop-color="#4a1fb8"/></linearGradient></defs>
<rect width="1080" height="1350" fill="url(#g)"/>
<g font-family="Inter, Noto Sans, sans-serif">
<text x="90" y="170" font-size="54" fill="#b9a8ff">{your}</text>
<text x="90" y="290" font-size="130" font-weight="700" fill="#ffffff">{year}</text>
<text x="90" y="420" font-size="72" font-weight="700" fill="#ffffff">{total}</text>
<text x="90" y="470" font-size="34" fill="#b9a8ff">{played}</text>
<text x="560" y="420" font-size="72" font-weight="700" fill="#ffffff">{ngames}</text>
<text x="560" y="470" font-size="34" fill="#b9a8ff">{games_l}</text>
<text x="90" y="590" font-size="72" font-weight="700" fill="#ffffff">{beaten}</text>
<text x="90" y="640" font-size="34" fill="#b9a8ff">{beaten_l}</text>
<text x="560" y="590" font-size="72" font-weight="700" fill="#ffffff">{days}</text>
<text x="560" y="640" font-size="34" fill="#b9a8ff">{days_l}</text>
{games}
<text x="90" y="1280" font-size="30" fill="#8f7fd0">Arkor</text>
</g></svg>"##,
            your = t("Your year in games", "Oyunlarla geçen yılın"),
            total = esc(&self.duration(s.total)),
            played = t("played", "oynandı"),
            ngames = s.per_game.len(),
            games_l = t("games", "oyun"),
            beaten_l = t("beaten", "bitirildi"),
            days = s.days_played,
            days_l = t("days with play", "oyunlu gün"),
        )
    }

    /// The history changed (a game ended): read again when the page shows next.
    pub(super) fn stats_forget(&mut self) {
        self.stats_ui.sessions = None;
    }
}

/// Writes the year card into `~/Pictures/Arkor` (a PNG beside it when a converter is
/// installed); the file to share.
fn save_year_card(year: i32, svg: &str) -> anyhow::Result<std::path::PathBuf> {
    use anyhow::Context as _;
    let dir = dirs::picture_dir()
        .or_else(|| dirs::home_dir().map(|h| h.join("Pictures")))
        .context("no pictures folder")?
        .join("Arkor");
    std::fs::create_dir_all(&dir)?;
    let svg_path = dir.join(format!("Arkor {year}.svg"));
    std::fs::write(&svg_path, svg)?;
    let png = dir.join(format!("Arkor {year}.png"));
    let converted = [
        (
            "rsvg-convert",
            vec![
                "-o".to_string(),
                png.display().to_string(),
                svg_path.display().to_string(),
            ],
        ),
        (
            "magick",
            vec![svg_path.display().to_string(), png.display().to_string()],
        ),
    ]
    .into_iter()
    .any(|(tool, args)| {
        std::process::Command::new(tool)
            .args(&args)
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .is_ok_and(|s| s.success())
    });
    Ok(if converted && png.is_file() {
        png
    } else {
        svg_path
    })
}

fn duration_in(tr: bool, secs: u64) -> String {
    if !tr {
        return stats::format_duration(secs);
    }
    let (h, m) = (secs / 3600, (secs % 3600) / 60);
    match (h, m) {
        (0, 0) => "<1 dk.".into(),
        (0, m) => format!("{m} dk."),
        (h, _) if h >= 10 => format!("{h} saat"),
        (h, 0) => format!("{h} saat"),
        (h, m) => format!("{h} sa. {m} dk."),
    }
}

//! "Proton versions": installed builds and a downloader for GE-Proton, Proton-CachyOS,
//! DW-Proton and Proton-Wineland.

use std::collections::HashMap;

use arkor_launch::proton_dl::{self, Release, Variant};
use arkor_launch::{components, tools};
use arkor_stores::prefix::human_size;
use gpui::prelude::FluentBuilder;
use gpui::{Context, Div, div, prelude::*, px};

use super::Library;
use super::widgets;

/// Progress of the required components (see `components::ensure_required`).
#[derive(Default)]
pub(super) struct RequiredState {
    /// What is being installed right now.
    pub(super) step: Option<String>,
    pub(super) error: Option<String>,
    pub(super) running: bool,
}

/// A component the page can install or update on request.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Component {
    Proton(components::Latest),
}

pub(super) struct ProtonsState {
    /// Auto-updated component being installed or checked.
    updating: Option<Component>,
    pub(super) variant: Variant,
    pub(super) releases: HashMap<&'static str, Result<Vec<Release>, String>>,
    pub(super) loading: bool,
    pub(super) installing: Option<String>,
}

impl Default for ProtonsState {
    fn default() -> Self {
        Self {
            updating: None,
            variant: Variant::Ge,
            releases: HashMap::new(),
            loading: false,
            installing: None,
        }
    }
}

impl Library {
    pub(super) fn load_releases(&mut self, variant: Variant, cx: &mut Context<Self>) {
        self.protons.loading = true;
        cx.notify();
        let bg = cx.background_executor().clone();
        cx.spawn(async move |this, cx| {
            let result = bg
                .spawn(async move { proton_dl::list(variant) })
                .await
                .map_err(|e| format!("{e:#}"));
            let _ = this.update(cx, |this, cx| {
                this.protons.loading = false;
                this.protons.releases.insert(variant.label(), result);
                cx.notify();
            });
        })
        .detach();
    }

    pub(super) fn install_proton(&mut self, release: Release, cx: &mut Context<Self>) {
        self.protons.installing = Some(release.tag.clone());
        cx.notify();
        let bg = cx.background_executor().clone();
        cx.spawn(async move |this, cx| {
            let tag = release.tag.clone();
            let result = bg.spawn(async move { proton_dl::install(&release) }).await;
            let _ = this.update(cx, |this, cx| {
                this.protons.installing = None;
                this.status = Some(match result {
                    Ok(dir) => format!("{tag} ✓ {}", dir.display()).into(),
                    Err(e) => format!("{tag}: {e:#}").into(),
                });
                this.rescan_tools();
                cx.notify();
            });
        })
        .detach();
    }

    /// Installs what every game needs (umu-launcher, the Steam Runtime, anti-cheat, a first
    /// Proton) in the background; with `update` also brings them to their newest release.
    pub(super) fn ensure_required(&mut self, update: bool, cx: &mut Context<Self>) {
        if self.required.running {
            return;
        }
        self.required.running = true;
        self.required.error = None;
        let default = self.global.defaults.proton.clone();
        let step = std::sync::Arc::new(std::sync::Mutex::new(None::<String>));
        let done = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let bg = cx.background_executor().clone();
        // Shows the current step while the job runs.
        let (tick_step, tick_done, timer) = (step.clone(), done.clone(), bg.clone());
        cx.spawn(async move |this, cx| {
            while !tick_done.load(std::sync::atomic::Ordering::Relaxed) {
                let now = tick_step.lock().ok().and_then(|s| s.clone());
                let alive = this.update(cx, |l, cx| {
                    if l.required.running && l.required.step != now {
                        l.required.step = now;
                        cx.notify();
                    }
                });
                if alive.is_err() {
                    return;
                }
                timer.timer(std::time::Duration::from_millis(400)).await;
            }
        })
        .detach();
        cx.spawn(async move |this, cx| {
            let result = bg
                .spawn(async move {
                    let r = components::ensure_required(update, default.as_deref(), &|s| {
                        if let Ok(mut g) = step.lock() {
                            *g = Some(s.to_string());
                        }
                    });
                    done.store(true, std::sync::atomic::Ordering::Relaxed);
                    r
                })
                .await;
            let _ = this.update(cx, |l, cx| {
                l.required.running = false;
                l.required.step = None;
                l.required.error = result.err().map(|e| format!("{e:#}"));
                l.rescan_tools();
                cx.notify();
            });
        })
        .detach();
    }

    /// Installs or updates one component now (also what happens before a game).
    fn update_component(&mut self, c: Component, cx: &mut Context<Self>) {
        self.protons.updating = Some(c);
        cx.notify();
        let bg = cx.background_executor().clone();
        cx.spawn(async move |this, cx| {
            let result = bg
                .spawn(async move {
                    let Component::Proton(l) = c;
                    components::ensure_latest(l, true).map(|_| ())
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                this.protons.updating = None;
                this.report(result);
                this.rescan_tools();
                cx.notify();
            });
        })
        .detach();
    }

    /// The "always newest" build of `latest`: install, or its version and an update check.
    fn latest_control(
        &self,
        latest: components::Latest,
        ix: usize,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        use super::style::{self, pal};
        let c = Component::Proton(latest);
        if self.protons.updating == Some(c) {
            return widgets::label(self.tr("Working…", "Çalışıyor…")).into_any_element();
        }
        let installed = latest.installed_version().is_some();
        style::button(
            ("latest-action", ix),
            if installed {
                self.tr("Check for update", "Güncellemeyi denetle")
            } else {
                self.tr("Install", "Kur")
            },
            !installed,
        )
        .child(style::icon(
            if installed { "refresh-cw" } else { "download" },
            13.,
            if installed {
                pal::muted()
            } else {
                pal::on_accent()
            },
        ))
        .when(self.protons.updating.is_some(), |b| b.opacity(0.4))
        .on_click(cx.listener(move |this, _, _, cx| {
            if this.protons.updating.is_none() {
                this.update_component(c, cx);
            }
        }))
        .into_any_element()
    }

    /// umu-launcher, anti-cheat, the Steam Linux Runtime and a Proton: their state,
    /// installed by Arkor itself. Shown on the Downloads page.
    pub(super) fn render_required(&self, protons: usize, cx: &mut Context<Self>) -> Div {
        use super::style::{self, pal};
        let ac = tools::anticheat();
        let ours = tools::components_dir().ok();
        let ac_text = match (&ac.eac, &ac.battleye) {
            (Some(e), Some(_)) if ours.as_ref().is_some_and(|d| e.starts_with(d)) => format!(
                "{} {}",
                self.tr("Faugus' copy", "Faugus'un kopyası"),
                components::anticheat_version().unwrap_or_default()
            ),
            (Some(_), Some(_)) => self.tr("Steam's runtimes", "Steam'in runtime'ları").into(),
            _ => String::new(),
        };
        let umu_text = match components::umu_version() {
            Some(v) => format!("{} {v}", self.tr("Faugus' build", "Faugus derlemesi")),
            None if which_umu() => self.tr("System's umu-run", "Sistemin umu-run'ı").into(),
            None => String::new(),
        };
        let runtime_text = components::runtime_version()
            .map(|v| format!("SteamRT4 {v}"))
            .unwrap_or_default();
        let proton_text = if protons > 0 {
            format!("{protons} {}", self.tr("installed", "kurulu"))
        } else {
            String::new()
        };
        let step = self.required.step.clone();
        let row = |name: &'static str, ok_text: String, ix: usize| {
            let ok = !ok_text.is_empty();
            let busy = step.as_deref() == Some(name)
                || (ix == 2 && step.as_deref().is_some_and(|s| s.contains("Latest")));
            div()
                .flex()
                .items_center()
                .gap_3()
                .py_1()
                .child(if busy {
                    style::icon("loader", 16., pal::accent_light())
                } else if ok {
                    style::icon("circle-check", 16., pal::success())
                } else {
                    style::icon("circle-alert", 16., pal::warning())
                })
                .child(
                    div()
                        .flex_1()
                        .font_weight(gpui::FontWeight::MEDIUM)
                        .child(name),
                )
                .child(widgets::label(if busy {
                    self.tr("Installing…", "Kuruluyor…").to_string()
                } else if ok {
                    ok_text
                } else {
                    self.tr("Missing", "Eksik").to_string()
                }))
        };
        let mut card = widgets::section(self.tr("Required for games", "Oyunlar için gerekli"))
            .child(row("umu-launcher", umu_text, 0))
            .child(widgets::divider())
            .child(row("Steam Linux Runtime", runtime_text, 3))
            .child(widgets::divider())
            .child(row("EasyAntiCheat & BattlEye", ac_text, 1))
            .child(widgets::divider())
            .child(row("Proton", proton_text, 2));
        if let Some(e) = &self.required.error {
            card = card
                .child(
                    div()
                        .text_sm()
                        .text_color(pal::warning())
                        .child(format!("⚠ {e}")),
                )
                .child(
                    div().flex().child(
                        style::button("required-retry", self.tr("Try again", "Yeniden dene"), true)
                            .on_click(
                                cx.listener(|this, _, _, cx| this.ensure_required(false, cx)),
                            ),
                    ),
                );
        }
        card
    }

    pub(super) fn render_protons(&mut self, cx: &mut Context<Self>) -> Div {
        use super::style::{self, pal};
        use components::Latest;
        let variant = self.protons.variant;
        if !self.protons.releases.contains_key(variant.label()) && !self.protons.loading {
            self.load_releases(variant, cx);
        }
        let installed = tools::installed_protons();

        let content = {
            {
                let mut chips = div().flex().flex_wrap().gap_2();
                for (ix, v) in Variant::ALL.into_iter().enumerate() {
                    chips = chips.child(
                        widgets::chip(("variant", ix), v.label(), v == variant).on_click(
                            cx.listener(move |this, _, _, cx| {
                                this.protons.variant = v;
                                cx.notify();
                            }),
                        ),
                    );
                }
                let latest = Latest::ALL
                    .into_iter()
                    .find(|l| l.variant() == variant)
                    .unwrap_or(Latest::Ge);
                let preset = div()
                    .p_3()
                    .rounded(gpui::px(12.))
                    .border_1()
                    .border_color(pal::accent().opacity(0.4))
                    .bg(pal::accent().opacity(0.08))
                    .child(widgets::setting_row(
                        format!("{} ✦", latest.dir_name()),
                        match latest.installed_version() {
                            Some(v) => format!(
                                "{} · {} {v}",
                                self.tr("Recommended: always the newest release, updated before each game start", "Önerilen: hep en yeni sürüm, her oyundan önce güncellenir"),
                                self.tr("installed", "kurulu"),
                            ),
                            None => self
                                .tr(
                                    "Recommended: always the newest release, updated before each game start",
                                    "Önerilen: hep en yeni sürüm, her oyundan önce güncellenir",
                                )
                                .to_string(),
                        },
                        self.latest_control(latest, 0, cx),
                    ));
                let mut versions = div().flex().flex_col().gap_1();
                if self.protons.loading {
                    versions = versions
                        .child(self.loading(self.tr("Loading releases…", "Sürümler yükleniyor…")));
                }
                match self.protons.releases.get(variant.label()) {
                    Some(Err(e)) => versions = versions.child(widgets::label(format!("⚠ {e}"))),
                    Some(Ok(list)) if list.is_empty() => {
                        versions =
                            versions.child(widgets::label(self.tr("No releases.", "Sürüm yok.")))
                    }
                    Some(Ok(list)) => {
                        for (ix, r) in list.iter().enumerate() {
                            let have = installed.iter().any(|(name, _)| {
                                let n = name.to_lowercase();
                                let t = r.tag.to_lowercase();
                                n == t
                                    || n.ends_with(&t)
                                    || n.contains(
                                        t.trim_start_matches("cachyos-")
                                            .trim_start_matches("dwproton-"),
                                    )
                            });
                            let busy = self.protons.installing.as_deref() == Some(r.tag.as_str());
                            let release = r.clone();
                            let action = if busy {
                                widgets::label(self.tr("Installing…", "Kuruluyor…"))
                                    .into_any_element()
                            } else if have {
                                widgets::label(self.tr("Installed", "Kurulu")).into_any_element()
                            } else if self.protons.installing.is_some() {
                                div().into_any_element()
                            } else {
                                style::button(
                                    ("proton-install", ix),
                                    self.tr("Install", "Kur"),
                                    false,
                                )
                                .child(style::icon("download", 13., pal::muted()))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.install_proton(release.clone(), cx)
                                }))
                                .into_any_element()
                            };
                            if ix > 0 {
                                versions = versions.child(widgets::divider());
                            }
                            versions = versions.child(widgets::setting_row(
                                r.tag.clone(),
                                format!(
                                    "{}{}",
                                    human_size(r.size),
                                    if ix == 0 {
                                        self.tr(" · newest", " · en yeni")
                                    } else {
                                        ""
                                    }
                                ),
                                action,
                            ));
                        }
                    }
                    None => {}
                }
                div().flex().flex_col().gap_4().child(
                    widgets::section(self.tr("Download a Proton build", "Proton derlemesi indir"))
                        .child(widgets::setting_row(
                            self.tr("Build", "Derleme"),
                            self.tr("GE-Proton suits most games; CachyOS is tuned for newer CPUs.", "GE-Proton çoğu oyuna uyar; CachyOS yeni işlemciler için ayarlıdır."),
                            chips,
                        ))
                        .child(preset)
                        .child(widgets::subheading(self.tr("A specific version", "Belirli bir sürüm")))
                        .child(versions),
                )
            }
        };

        // What is installed and how Arkor picks, then the downloads.
        let auto = self.global.defaults.proton.is_none();
        let first = installed.first().map(|(n, _)| n.clone());
        let mut rows: Vec<gpui::AnyElement> = vec![
            style::row(
                self.tr("Automatic choice", "Otomatik seçim"),
                self.tr(
                    "Arkor picks a suitable version for each game.",
                    "Arkor oyuna uygun sürümü seçsin.",
                ),
                Some(
                    div()
                        .id("proton-auto")
                        .cursor_pointer()
                        .child(widgets::switch(auto))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.global.defaults.proton = if auto { first.clone() } else { None };
                            let r = this.global.save();
                            this.report(r);
                            cx.notify();
                        }))
                        .into_any_element(),
                ),
            )
            .into_any_element(),
        ];
        let home = dirs::home_dir().unwrap_or_default();
        for (name, path) in &installed {
            rows.push(
                style::row(
                    name.clone(),
                    if path.starts_with(&home) {
                        self.tr("Installed in your home folder.", "Kişisel klasöründe kurulu.")
                    } else {
                        self.tr("Managed by the system.", "Sistem tarafından yönetiliyor.")
                    },
                    Some(style::tag(self.tr("Installed", "Kurulu"), pal::accent_light()).into_any_element()),
                )
                .into_any_element(),
            );
        }
        rows.push(
            style::row(
                self.tr("More versions", "Ek sürümler"),
                self.tr(
                    "Follow other versions in Downloads.",
                    "Diğer sürümleri indirmeler bölümünden takip et.",
                ),
                Some(
                    style::go_button("proton-updates", self.tr("Updates", "Güncellemeler"))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.downloads.tab = super::downloads_page::DlTab::Updates;
                            this.go(super::shell::Nav::Downloads, cx);
                        }))
                        .into_any_element(),
                ),
            )
            .into_any_element(),
        );
        if let Some(ix) = self.recent_games().first().copied()
            && let Some(g) = self.games.get(ix)
        {
            let name = g.name.clone();
            rows.push(
                style::row(
                    self.tr("Game settings", "Oyun ayarları"),
                    self.tr("Pick another version for one game.", "Bir oyun için farklı sürüm seç."),
                    Some(
                        style::go_button("proton-game", name)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.select(super::Selection::Game(ix), cx);
                                this.open_game_tab(super::features::GameTab::Runtime, cx);
                                this.open_group("proton", cx);
                            }))
                            .into_any_element(),
                    ),
                )
                .into_any_element(),
            );
        }
        div()
            .flex()
            .flex_col()
            .gap(px(24.))
            .child(style::page_head(
                self.nav_title(super::shell::Nav::Protons),
                self.tr(
                    "Proton helps Windows games open on Linux.",
                    "Proton, Windows oyunlarının Linux'ta açılmasına yardımcı olur.",
                ),
                None,
            ))
            .child(style::rows_card(None, rows))
            .child(content)
    }
}

/// Whether the system has its own umu-run.
fn which_umu() -> bool {
    std::env::var_os("PATH")
        .is_some_and(|p| std::env::split_paths(&p).any(|d| d.join("umu-run").is_file()))
}

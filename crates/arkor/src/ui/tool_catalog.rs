//! Every tool Arkor downloads or uses, by what it is for: the Downloads page's Tools tab
//! (what is needed, then the others under their kind) and its Updates tab (each with its
//! version and whether a newer one is out).

use arkor_launch::bundles::{self, Bundle};
use arkor_launch::mods::amethyst;
use arkor_launch::{
    anr, components, dlss_enabler, downloads, dxvk, layers, optiscaler, progress, reshade,
    streamline,
};
use gpui::prelude::FluentBuilder;
use gpui::{Context, Div, FontWeight, SharedString, div, prelude::*, px};

use super::style::{self, pal};
use super::{Library, widgets};

/// What a tool is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Cat {
    Required,
    FrameGen,
    Upscale,
    Picture,
    Performance,
    Translation,
    Recording,
    Mods,
    Wine,
    Helpers,
}

impl Cat {
    /// The kinds below "Required tools", in the order shown.
    pub(super) const OTHERS: [Cat; 9] = [
        Cat::FrameGen,
        Cat::Upscale,
        Cat::Picture,
        Cat::Performance,
        Cat::Translation,
        Cat::Recording,
        Cat::Mods,
        Cat::Wine,
        Cat::Helpers,
    ];

    pub(super) fn name(self, lib: &Library) -> &'static str {
        match self {
            Cat::Required => lib.tr("Required", "Gerekli"),
            Cat::FrameGen => lib.tr("Frame generation", "Kare üretimi"),
            Cat::Upscale => lib.tr("Upscaling", "Ölçekleme"),
            Cat::Picture => lib.tr("Picture and colour", "Görüntü ve renk"),
            Cat::Performance => lib.tr("Performance and overlay", "Performans ve gösterge"),
            Cat::Translation => lib.tr("DirectX translation", "DirectX çevirisi"),
            Cat::Recording => lib.tr("Recording", "Kayıt"),
            Cat::Mods => lib.tr("Mods", "Modlar"),
            Cat::Wine => lib.tr("Wine helpers", "Wine yardımcıları"),
            Cat::Helpers => lib.tr("Archives and downloads", "Arşiv ve indirme"),
        }
    }

    fn about(self, lib: &Library) -> &'static str {
        match self {
            Cat::Required => lib.tr(
                "Without these, Windows games do not start.",
                "Bunlar olmadan Windows oyunları açılmaz.",
            ),
            Cat::FrameGen => lib.tr(
                "Extra frames between the game's own, for smoother motion.",
                "Oyunun karelerinin arasına ek kareler; daha akıcı hareket.",
            ),
            Cat::Upscale => lib.tr(
                "Render smaller, show sharper: DLSS, FSR and XeSS swaps.",
                "Küçük çiz, keskin göster: DLSS, FSR ve XeSS değişimleri.",
            ),
            Cat::Picture => lib.tr(
                "Sharpening, colour and post-processing effects.",
                "Keskinlik, renk ve son işlem efektleri.",
            ),
            Cat::Performance => lib.tr(
                "FPS overlay, game window and power.",
                "FPS göstergesi, oyun penceresi ve güç.",
            ),
            Cat::Translation => lib.tr(
                "DXVK and VKD3D versions put next to a game.",
                "Bir oyunun yanına konan DXVK ve VKD3D sürümleri.",
            ),
            Cat::Recording => lib.tr("Clips and streaming capture.", "Klipler ve yayın yakalama."),
            Cat::Mods => lib.tr("Installing and managing mods.", "Mod kurma ve yönetme."),
            Cat::Wine => lib.tr(
                "Installing Windows parts into a game's prefix.",
                "Bir oyunun prefix'ine Windows bileşenleri kurma.",
            ),
            Cat::Helpers => lib.tr(
                "Programs Arkor unpacks and downloads with.",
                "Arkor'un dosya açmak ve indirmek için kullandıkları.",
            ),
        }
    }

    pub(super) fn icon(self) -> &'static str {
        match self {
            Cat::Required => "shield-check",
            Cat::FrameGen => "sparkles",
            Cat::Upscale => "scan-eye",
            Cat::Picture => "palette",
            Cat::Performance => "gauge",
            Cat::Translation => "layers",
            Cat::Recording => "circle-play",
            Cat::Mods => "package",
            Cat::Wine => "wine",
            Cat::Helpers => "archive",
        }
    }
}

/// Where a tool comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Src {
    /// Downloaded by Arkor into its own folder.
    Arkor,
    /// A package of the distribution.
    System(&'static str),
}

pub(super) struct Tool {
    pub(super) name: String,
    pub(super) cat: Cat,
    pub(super) src: Src,
    /// Installed version ("" when installed without one); `None` = not installed.
    pub(super) version: Option<String>,
    /// What the download queue knows it by (its updates use it too).
    pub(super) key: Option<String>,
}

impl Tool {
    fn arkor(name: impl Into<String>, cat: Cat, version: Option<String>, key: &str) -> Tool {
        Tool {
            name: name.into(),
            cat,
            src: Src::Arkor,
            version,
            key: Some(key.to_string()),
        }
    }
}

fn newest(list: Vec<(String, std::path::PathBuf)>) -> Option<String> {
    list.into_iter().next().map(|(v, _)| v)
}

/// A tool's kind by its name in `tools::tool_status`.
fn system_cat(name: &str) -> Option<Cat> {
    Some(match name {
        "MangoHud" | "gamescope" | "game-performance (CachyOS)" => Cat::Performance,
        "lsfg-vk" => Cat::FrameGen,
        "vkBasalt" => Cat::Picture,
        "OBS Vulkan capture" | "GPU Screen Recorder (clips)" => Cat::Recording,
        "winetricks" | "protontricks" => Cat::Wine,
        "7-Zip" | "bsdtar" | "curl" => Cat::Helpers,
        // umu-launcher is the required one, shown with Arkor's own copy.
        _ => return None,
    })
}

impl Library {
    /// Everything Arkor downloads or uses (Proton builds aside), installed or not.
    pub(super) fn tool_catalog(&self) -> Vec<Tool> {
        let own_umu = components::umu_version();
        let system_umu = own_umu.is_none() && super::protons::which_umu();
        let mut out = vec![
            Tool {
                name: "umu-launcher".into(),
                cat: Cat::Required,
                // Arkor's own build, or the system's umu-run.
                src: if system_umu { Src::System("umu-launcher") } else { Src::Arkor },
                version: own_umu.or_else(|| system_umu.then(String::new)),
                key: Some("umu".into()),
            },
            Tool::arkor(
                "Steam Linux Runtime",
                Cat::Required,
                components::runtime_version(),
                "runtime",
            ),
            Tool::arkor(
                "EasyAntiCheat & BattlEye",
                Cat::Required,
                components::anticheat_version().or_else(|| {
                    let ac = arkor_launch::tools::anticheat();
                    (ac.eac.is_some() && ac.battleye.is_some()).then(|| "Steam".to_string())
                }),
                "anticheat",
            ),
        ];
        for t in &layers::TOOLS {
            let cat = match t.id {
                "vksumi" => Cat::Picture,
                "vknemu" => Cat::Performance,
                _ => Cat::FrameGen,
            };
            let version = layers::arkor_installed(t.id)
                .then(|| layers::installed_version(t.id).unwrap_or_default());
            out.push(Tool::arkor(t.name, cat, version, t.id));
        }
        out.extend([
            Tool::arkor(
                "OptiScaler",
                Cat::Upscale,
                newest(optiscaler::downloaded()),
                "optiscaler",
            ),
            Tool::arkor(
                "DLSS Enabler",
                Cat::FrameGen,
                newest(dlss_enabler::downloaded()),
                "dlss-enabler",
            ),
            Tool::arkor("ANR FG", Cat::FrameGen, newest(anr::downloaded()), "anr"),
            Tool::arkor(
                "ReShade",
                Cat::Picture,
                newest(reshade::downloaded()),
                "reshade",
            ),
            Tool::arkor(
                "Streamline SDK",
                Cat::Upscale,
                newest(streamline::downloaded()),
                "streamline",
            ),
        ]);
        for b in Bundle::ALL {
            out.push(Tool::arkor(
                b.name(),
                Cat::Upscale,
                newest(bundles::downloaded(b)),
                b.key(),
            ));
        }
        for k in dxvk::Kind::ALL {
            let version = dxvk::installed(k).into_iter().next();
            out.push(Tool {
                name: k.name().to_string(),
                cat: Cat::Translation,
                src: Src::Arkor,
                version,
                key: None,
            });
        }
        out.push(Tool::arkor(
            "Amethyst Mod Manager",
            Cat::Mods,
            amethyst::installed_version(),
            "amethyst",
        ));
        if let Some((_, list)) = &self.system.info {
            for t in list {
                if let Some(cat) = system_cat(t.name) {
                    out.push(Tool {
                        name: t.name.to_string(),
                        cat,
                        src: Src::System(t.package),
                        version: t
                            .found
                            .clone()
                            .map(|v| if v == "installed" { String::new() } else { v }),
                        key: None,
                    });
                }
            }
        }
        out
    }

    /// A newer version found for `key`, if the last check found one.
    fn newer_for(&self, key: Option<&str>) -> Option<String> {
        let key = key?;
        self.downloads
            .updates
            .iter()
            .find(|u| u.key == key)
            .map(|u| u.latest.clone())
    }

    /// The square mark in front of a tool: its kind's icon on a soft tile.
    fn cat_tile(cat: Cat, on: bool) -> Div {
        let tint = if on {
            pal::accent_light()
        } else {
            pal::muted()
        };
        div()
            .size(px(36.))
            .flex_none()
            .rounded(px(10.))
            .flex()
            .items_center()
            .justify_center()
            .bg(if on {
                pal::accent().opacity(0.12)
            } else {
                pal::raised()
            })
            .child(style::icon(cat.icon(), 17., tint))
    }

    /// One tool's line: what it is, where it came from, and what can be done with it.
    fn tool_line(&mut self, ix: usize, t: &Tool, last: bool, cx: &mut Context<Self>) -> Div {
        let installed = t.version.is_some();
        let busy = t
            .key
            .as_deref()
            .is_some_and(|k| progress::running(k) || downloads::pending(k));
        let version = t.version.clone().unwrap_or_default();
        let source = match t.src {
            Src::Arkor => self.tr("Downloaded by Arkor", "Arkor indirdi"),
            Src::System(_) => self.tr("System package", "Sistem paketi"),
        };
        let detail = match (&t.version, t.src) {
            (Some(_), _) => source.to_string(),
            (None, Src::Arkor) if t.cat == Cat::Required => self
                .tr(
                    "Not downloaded yet: Arkor gets it before the first game",
                    "Henüz indirilmedi: Arkor ilk oyundan önce indirir",
                )
                .to_string(),
            (None, Src::Arkor) => self
                .tr(
                    "Not downloaded: a game's page gets it when needed",
                    "İndirilmedi: gerektiğinde bir oyunun sayfası indirir",
                )
                .to_string(),
            (None, Src::System(pkg)) => {
                format!("{} · {pkg}", self.tr("Not installed", "Kurulu değil"))
            }
        };
        let mut actions = div().flex().items_center().gap_2().flex_none();
        if busy {
            actions = actions.child(widgets::label(self.tr("Working…", "Çalışıyor…")));
        } else if let Some(latest) = self.newer_for(t.key.as_deref()) {
            let key = t.key.clone().unwrap_or_default();
            actions = actions.child(
                style::button(
                    ("tool-update", ix),
                    format!("{} {latest}", self.tr("Update to", "Güncelle:")),
                    true,
                )
                .on_click(cx.listener(move |this, _, _, cx| this.enqueue_download(&key, cx))),
            );
        } else if installed {
            actions = actions.child(style::tag(self.tr("Installed", "Kurulu"), pal::success()));
            if let (Src::Arkor, Some(key)) = (t.src, t.key.clone())
                && t.cat != Cat::Required
            {
                let gone = key.clone();
                actions = actions
                    .child(
                        style::icon_button(("tool-check", ix), "refresh-cw", false).on_click(
                            cx.listener(move |this, _, _, cx| this.enqueue_download(&key, cx)),
                        ),
                    )
                    .child(
                        style::icon_button(("tool-remove", ix), "trash", false).on_click(
                            cx.listener(move |this, _, _, cx| this.remove_tool(&gone, cx)),
                        ),
                    );
            }
        } else if let Src::System(pkg) = t.src {
            if self.system.installing {
                actions = actions.child(widgets::label(self.tr("Installing…", "Kuruluyor…")));
            } else {
                let aur = self
                    .system
                    .split
                    .as_ref()
                    .is_some_and(|(_, other)| other.contains(&pkg));
                actions = actions.child(
                    style::button(("tool-install", ix), self.tr("Install", "Kur"), false)
                        .child(style::icon("download", 13., pal::muted()))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.install_missing(vec![pkg], aur, cx)
                        })),
                );
            }
        } else if t.cat == Cat::Required {
            let key = t.key.clone().unwrap_or_default();
            actions = actions.child(
                style::button(("tool-get", ix), self.tr("Download", "İndir"), true)
                    .on_click(cx.listener(move |this, _, _, cx| this.enqueue_download(&key, cx))),
            );
        } else {
            actions = actions.child(style::tag(
                self.tr("Not used yet", "Henüz kullanılmadı"),
                pal::muted(),
            ));
        }
        div()
            .px(px(18.))
            .py(px(12.))
            .flex()
            .items_center()
            .gap(px(14.))
            .when(!last, |d| {
                d.border_b_1().border_color(pal::glass_spec().border)
            })
            .child(Self::cat_tile(t.cat, installed))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(2.))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.))
                            .child(
                                div()
                                    .font_weight(FontWeight::MEDIUM)
                                    .truncate()
                                    .child(t.name.clone()),
                            )
                            .when(!version.is_empty() && installed, |d| {
                                d.child(
                                    div()
                                        .text_xs()
                                        .font_family("monospace")
                                        .text_color(pal::muted())
                                        .child(version.clone()),
                                )
                            }),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(pal::muted())
                            .truncate()
                            .child(detail),
                    ),
            )
            .child(actions)
    }

    /// A kind of tools: its name, how many are installed, and their lines.
    fn tool_group(
        &mut self,
        base: usize,
        cat: Cat,
        tools: &[&Tool],
        cx: &mut Context<Self>,
    ) -> Div {
        let have = tools.iter().filter(|t| t.version.is_some()).count();
        let mut list = style::card().overflow_hidden().flex().flex_col();
        let n = tools.len();
        for (i, t) in tools.iter().enumerate() {
            list = list.child(self.tool_line(base + i, t, i + 1 == n, cx));
        }
        // The required ones are under a heading of their own already.
        if cat == Cat::Required {
            return list;
        }
        div()
            .flex()
            .flex_col()
            .gap(px(10.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .child(style::icon(cat.icon(), 16., pal::accent_light()))
                    .child(
                        div()
                            .text_size(px(16.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(cat.name(self)),
                    )
                    .child(style::tag(
                        format!("{have}/{n}"),
                        if have > 0 {
                            pal::accent()
                        } else {
                            pal::muted()
                        },
                    ))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_sm()
                            .text_color(pal::muted())
                            .child(cat.about(self)),
                    ),
            )
            .child(list)
    }

    /// The Tools tab: what games need first, then every other tool under its kind.
    pub(super) fn tools_by_kind(&mut self, proton_list: Div, cx: &mut Context<Self>) -> Div {
        if self.system.info.is_none() && !self.system.loading {
            self.scan_system(cx);
        }
        let all: Vec<Tool> = self
            .tool_catalog()
            .into_iter()
            .filter(|t| self.page_matches("tools", &t.name))
            .collect();
        let required: Vec<&Tool> = all.iter().filter(|t| t.cat == Cat::Required).collect();
        let heading = |title: &'static str, lead: &'static str| {
            div()
                .flex()
                .flex_col()
                .gap(px(4.))
                .child(
                    div()
                        .text_size(px(20.))
                        .font_weight(FontWeight::BOLD)
                        .child(title),
                )
                .child(div().text_sm().text_color(pal::muted()).child(lead))
        };
        let mut out = div()
            .flex()
            .flex_col()
            .gap(px(20.))
            .child(heading(
                self.tr("Required tools", "Gerekli araçlar"),
                self.tr(
                    "What Windows games need to start. Arkor keeps them up to date.",
                    "Windows oyunlarının açılması için gerekenler. Arkor bunları güncel tutar.",
                ),
            ))
            .when(!required.is_empty(), |d| {
                d.child(self.tool_group(0, Cat::Required, &required, cx))
            })
            .children(self.required_note(required.iter().any(|t| t.version.is_none()), cx))
            .child(proton_list)
            .child(div().h(px(8.)))
            .child(heading(
                self.tr("Other tools", "Diğer araçlar"),
                self.tr(
                    "Optional: switched on per game from its page. Removing one does not change games it was put into.",
                    "İsteğe bağlı: oyunun sayfasından açılır. Birini silmek, kurulduğu oyunları değiştirmez.",
                ),
            ));
        let repo = self
            .system
            .split
            .as_ref()
            .map(|(r, _)| r.clone())
            .unwrap_or_default();
        if !repo.is_empty() && !self.system.installing {
            let n = repo.len();
            out = out.child(
                style::card()
                    .px(px(18.))
                    .py(px(12.))
                    .flex()
                    .items_center()
                    .gap(px(12.))
                    .child(style::icon("package-x", 18., pal::warning()))
                    .child(div().flex_1().text_sm().child(format!(
                        "{n} {}",
                        self.tr(
                            "system tools are missing; the system's package manager can install them in one go.",
                            "sistem aracı eksik; sistemin paket yöneticisi hepsini birden kurabilir.",
                        )
                    )))
                    .child(
                        style::button("tools-install-all", self.tr("Install them", "Hepsini kur"), true)
                            .child(style::icon("download", 13., pal::on_accent()))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.install_missing(repo.clone(), false, cx)
                            })),
                    ),
            );
        }
        if self.system.info.is_none() {
            out = out.child(widgets::label(self.tr(
                "Looking for the system's packages…",
                "Sistem paketlerine bakılıyor…",
            )));
        }
        for (g, cat) in Cat::OTHERS.into_iter().enumerate() {
            let tools: Vec<&Tool> = all.iter().filter(|t| t.cat == cat).collect();
            if tools.is_empty() {
                continue;
            }
            out = out.child(self.tool_group(100 * (g + 1), cat, &tools, cx));
        }
        out
    }

    /// Under the required tools: what went wrong last time, or the way to get the missing.
    fn required_note(&mut self, missing: bool, cx: &mut Context<Self>) -> Option<Div> {
        if self.required.running {
            return Some(widgets::label(format!(
                "{} {}",
                self.tr("Installing:", "Kuruluyor:"),
                self.required.step.clone().unwrap_or_default()
            )));
        }
        let error = self.required.error.clone();
        if error.is_none() && !missing {
            return None;
        }
        Some(
            div()
                .flex()
                .items_center()
                .gap(px(12.))
                .when_some(error, |d, e| {
                    d.child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_sm()
                            .text_color(pal::warning())
                            .child(format!("⚠ {e}")),
                    )
                })
                .child(
                    style::button(
                        "required-all",
                        self.tr("Get what is missing", "Eksikleri indir"),
                        true,
                    )
                    .on_click(cx.listener(|this, _, _, cx| this.ensure_required(false, cx))),
                ),
        )
    }

    /// The Updates tab's table: every tool, its version and whether a newer one is out.
    pub(super) fn every_tool_versions(&mut self, cx: &mut Context<Self>) -> Div {
        if self.system.info.is_none() && !self.system.loading {
            self.scan_system(cx);
        }
        let mut all = self.tool_catalog();
        // Installed first, each kind together.
        let order = |c: Cat| {
            if c == Cat::Required {
                0
            } else {
                1 + Cat::OTHERS.iter().position(|x| *x == c).unwrap_or(0)
            }
        };
        all.sort_by_key(|t| (t.version.is_none(), order(t.cat)));
        let installed = all.iter().filter(|t| t.version.is_some()).count();
        let checked = self.downloads_checked();
        let head_cell = |w: Option<f32>, text: &'static str| {
            let d = div()
                .text_xs()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(pal::muted())
                .child(text.to_uppercase());
            match w {
                Some(w) => d.w(px(w)).flex_none(),
                None => d.flex_1().min_w_0(),
            }
        };
        let mut table = style::card().overflow_hidden().flex().flex_col().child(
            div()
                .px(px(18.))
                .py(px(10.))
                .flex()
                .items_center()
                .gap(px(14.))
                .bg(pal::raised().opacity(0.5))
                .child(head_cell(None, self.tr("Tool", "Araç")))
                .child(head_cell(Some(170.), self.tr("Kind", "Tür")))
                .child(head_cell(Some(150.), self.tr("Version", "Sürüm")))
                .child(head_cell(Some(190.), self.tr("Status", "Durum"))),
        );
        for (ix, t) in all.iter().enumerate() {
            let newer = self.newer_for(t.key.as_deref());
            let busy = t
                .key
                .as_deref()
                .is_some_and(|k| progress::running(k) || downloads::pending(k));
            let status: gpui::AnyElement = if busy {
                style::tag(self.tr("Updating…", "Güncelleniyor…"), pal::accent()).into_any_element()
            } else if let Some(latest) = newer {
                let key = t.key.clone().unwrap_or_default();
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(style::tag(
                        format!("{} {latest}", self.tr("New", "Yeni")),
                        pal::warning(),
                    ))
                    .child(
                        style::icon_button(("ver-update", ix), "download", true).on_click(
                            cx.listener(move |this, _, _, cx| this.enqueue_download(&key, cx)),
                        ),
                    )
                    .into_any_element()
            } else if t.version.is_none() {
                style::tag(self.tr("Not installed", "Kurulu değil"), pal::muted())
                    .into_any_element()
            } else if let Src::System(_) = t.src {
                style::tag(self.tr("Package manager", "Paket yöneticisi"), pal::muted())
                    .into_any_element()
            } else if t.key.is_none() {
                style::tag(self.tr("Kept as chosen", "Seçildiği gibi"), pal::muted())
                    .into_any_element()
            } else if checked {
                style::tag(self.tr("Up to date", "Güncel"), pal::success()).into_any_element()
            } else {
                style::tag(self.tr("Not checked", "Denetlenmedi"), pal::muted()).into_any_element()
            };
            let on = t.version.is_some();
            let version: SharedString = match &t.version {
                Some(v) if !v.is_empty() => v.clone().into(),
                Some(_) => self.tr("installed", "kurulu").into(),
                None => "—".into(),
            };
            table = table.child(
                div()
                    .px(px(18.))
                    .py(px(9.))
                    .flex()
                    .items_center()
                    .gap(px(14.))
                    .border_t_1()
                    .border_color(pal::glass_spec().border)
                    .when(!on, |d| d.opacity(0.62))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .items_center()
                            .gap(px(10.))
                            .child(style::icon(
                                t.cat.icon(),
                                15.,
                                if on {
                                    pal::accent_light()
                                } else {
                                    pal::muted()
                                },
                            ))
                            .child(
                                div()
                                    .truncate()
                                    .font_weight(FontWeight::MEDIUM)
                                    .child(t.name.clone()),
                            ),
                    )
                    .child(
                        div()
                            .w(px(170.))
                            .flex_none()
                            .truncate()
                            .text_sm()
                            .text_color(pal::muted())
                            .child(t.cat.name(self)),
                    )
                    .child(
                        div()
                            .w(px(150.))
                            .flex_none()
                            .truncate()
                            .text_sm()
                            .font_family("monospace")
                            .child(version),
                    )
                    .child(div().w(px(190.)).flex_none().flex().child(status)),
            );
        }
        div()
            .flex()
            .flex_col()
            .gap(px(12.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .child(
                        div()
                            .text_size(px(18.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(self.tr("Every tool", "Tüm araçlar")),
                    )
                    .child(style::tag(
                        format!("{installed} {}", self.tr("installed", "kurulu")),
                        pal::accent(),
                    ))
                    .child(div().flex_1())
                    .child(widgets::label(self.tr(
                        "System packages update with the system.",
                        "Sistem paketleri sistemle birlikte güncellenir.",
                    ))),
            )
            .child(table)
    }
}

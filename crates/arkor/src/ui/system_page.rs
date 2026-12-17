//! "System": a short overview of this computer (OS, kernel, CPU, memory, GPU, driver,
//! session, scheduler) with a copy button for bug reports. The optional tools Arkor works
//! with are on the Downloads page (`tools_by_kind`), next to everything else that gets
//! installed.

use arkor_launch::tools::{self, ToolStatus};
use gpui::{ClipboardItem, Context, Div, div, prelude::*, px};

use super::style::{self, pal};
use super::Library;

pub(super) type SystemInfo = (Vec<(&'static str, String)>, Vec<ToolStatus>);

#[derive(Default)]
pub(super) struct SystemState {
    pub(super) info: Option<SystemInfo>,
    pub(super) loading: bool,
    /// Missing packages split into (in the pacman repos, elsewhere such as the AUR).
    pub(super) split: Option<(Vec<&'static str>, Vec<&'static str>)>,
    pub(super) installing: bool,
}

/// Shorter names for the tiles: "NVIDIA GeForce RTX 3060" instead of lspci's
/// "NVIDIA Corporation GA106 [GeForce RTX 3060]", no (R)/(TM) in CPU names.
pub(super) fn tidy(key: &str, value: &str) -> String {
    match key {
        // The model is in the last [...] (AMD names have "[AMD/ATI]" first).
        "GPU" => match (value.rfind('['), value.rfind(']')) {
            (Some(a), Some(b)) if b > a => {
                let maker = value.split_whitespace().next().unwrap_or("");
                let maker = if maker.eq_ignore_ascii_case("Advanced") {
                    "AMD"
                } else {
                    maker
                };
                format!("{maker} {}", &value[a + 1..b])
            }
            _ => value.to_string(),
        },
        "CPU" => value
            .replace("(R)", "")
            .replace("(TM)", "")
            .replace("12th Gen ", "")
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" "),
        _ => value.to_string(),
    }
}

/// Icon and caption for a line of `tools::system_info`.
pub(super) fn info_look(key: &str, lib: &Library) -> (&'static str, &'static str) {
    match key {
        "OS" => ("monitor", lib.tr("Operating system", "İşletim sistemi")),
        "Kernel" => ("terminal", lib.tr("Kernel", "Çekirdek")),
        "CPU" => ("cpu", lib.tr("Processor", "İşlemci")),
        "RAM" => ("memory-stick", lib.tr("Memory", "Bellek")),
        "GPU" => ("gpu", lib.tr("Graphics card", "Ekran kartı")),
        "Driver" => (
            "microchip",
            lib.tr("Graphics driver", "Ekran kartı sürücüsü"),
        ),
        "Session" => ("app-window", lib.tr("Desktop session", "Masaüstü oturumu")),
        _ => (
            "monitor-cog",
            lib.tr("CPU scheduler (sched_ext)", "CPU zamanlayıcı (sched_ext)"),
        ),
    }
}

impl Library {
    pub(super) fn scan_system(&mut self, cx: &mut Context<Self>) {
        if self.system.loading {
            return;
        }
        self.system.loading = true;
        cx.notify();
        let bg = cx.background_executor().clone();
        cx.spawn(async move |this, cx| {
            let info = bg
                .spawn(async move {
                    let info = (tools::system_info(), tools::tool_status());
                    let missing: Vec<&'static str> = info
                        .1
                        .iter()
                        .filter(|t| t.found.is_none())
                        .map(|t| t.package)
                        .collect();
                    let split = tools::split_repo_packages(&missing);
                    (info, split)
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                this.system.loading = false;
                this.system.info = Some(info.0);
                this.system.split = Some(info.1);
                cx.notify();
            });
        })
        .detach();
    }

    pub(super) fn render_system(&mut self, cx: &mut Context<Self>) -> Div {
        if self.system.info.is_none() && !self.system.loading {
            self.scan_system(cx);
        }
        let copy = style::icon_label_button(
            "copy-system",
            "copy",
            self.tr("Copy diagnostics", "Teşhis bilgisini kopyala"),
            false,
        )
        .on_click(cx.listener(move |_, _, _, cx| {
            // The whole report, for an issue: the desktop's tools and what its windows
            // answered too (it asks pacman, so not here).
            let bg = cx.background_executor().clone();
            cx.spawn(async move |this, cx| {
                let text = bg.spawn(async { tools::diagnostics() }).await;
                let _ = this.update(cx, |this, cx| {
                    cx.write_to_clipboard(ClipboardItem::new_string(text));
                    this.status = Some(
                        this.tr(
                            "Copied: paste it into the issue.",
                            "Kopyalandı: hata bildirimine yapıştırabilirsin.",
                        )
                        .into(),
                    );
                    cx.notify();
                });
            })
            .detach();
        }));
        let page = div().flex().flex_col().gap(px(24.)).child(style::page_head(
            self.tr("My computer", "Bilgisayarım"),
            self.tr(
                "A summary of the system to use when you ask for help.",
                "Destek isterken kullanabileceğin sistem özeti.",
            ),
            Some(copy.into_any_element()),
        ));
        let Some((info, _)) = self.system.info.clone() else {
            return page.child(self.loading(self.tr("Looking…", "Bakılıyor…")));
        };
        let value = |key: &str| {
            info.iter()
                .find(|(k, _)| *k == key)
                .map(|(_, v)| tidy(key, v))
                .filter(|v| !v.is_empty() && v != "-")
                .unwrap_or_else(|| "—".to_string())
        };
        let tile = |key: &'static str| {
            let (_, caption) = info_look(key, self);
            div()
                .flex_1()
                .flex_basis(px(0.))
                .min_w_0()
                .rounded(px(12.))
                .bg(pal::raised())
                .px(px(16.))
                .py(px(16.))
                .flex()
                .flex_col()
                .gap(px(6.))
                .child(div().text_sm().text_color(pal::muted()).child(caption))
                .child(
                    div()
                        .text_size(px(20.))
                        .font_weight(gpui::FontWeight::BOLD)
                        .text_color(pal::text())
                        .truncate()
                        .child(value(key)),
                )
        };
        let tiles = div()
            .flex()
            .gap(px(16.))
            .child(tile("CPU"))
            .child(tile("RAM"))
            .child(tile("GPU"));
        let free = self.storage_free(cx);
        let rows = vec![
            style::row(
                self.tr("Operating system", "İşletim sistemi"),
                format!(
                    "{}  ·  {}  ·  {} {}",
                    value("OS"),
                    value("Session"),
                    self.tr("kernel", "çekirdek"),
                    value("Kernel")
                ),
                Some(style::tag("Linux", pal::accent_light()).into_any_element()),
            )
            .into_any_element(),
            style::row(
                self.tr("Graphics driver", "Ekran kartı sürücüsü"),
                value("Driver"),
                Some(
                    style::go_button("sys-driver", self.tr("Check", "Kontrol et"))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.downloads_show_tools();
                            this.go(super::shell::Nav::Downloads, cx);
                        }))
                        .into_any_element(),
                ),
            )
            .into_any_element(),
            style::row(
                info_look("sched_ext", self).1,
                value("sched_ext"),
                None,
            )
            .into_any_element(),
            style::row(
                self.tr("Disk space", "Disk alanı"),
                match &free {
                    Some(f) => format!("{f} {}", self.tr("free", "boş yer kaldı")),
                    None => self.tr("Measuring…", "Ölçülüyor…").to_string(),
                },
                Some(
                    style::go_button("sys-storage", self.tr("Storage", "Depolama"))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.downloads.tab = super::downloads_page::DlTab::Storage;
                            this.go(super::shell::Nav::Downloads, cx);
                        }))
                        .into_any_element(),
                ),
            )
            .into_any_element(),
            style::row(
                self.tr("Compatibility", "Uyumluluk"),
                self.tr("The tools that open Windows games.", "Windows oyunlarını açan araçlar."),
                Some(
                    style::go_button("sys-protons", self.tr("See versions", "Sürümleri gör"))
                        .on_click(cx.listener(|this, _, _, cx| this.go(super::shell::Nav::Protons, cx)))
                        .into_any_element(),
                ),
            )
            .into_any_element(),
            style::row(
                self.tr("Optional tools", "İsteğe bağlı araçlar"),
                "MangoHud, Gamescope, winetricks…",
                Some(
                    style::go_button("system-to-tools", self.tr("Tools", "Araçlar"))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.downloads_show_tools();
                            this.go(super::shell::Nav::Downloads, cx);
                        }))
                        .into_any_element(),
                ),
            )
            .into_any_element(),
        ];
        page.child(tiles).child(style::rows_card(None, rows))
    }

    /// Installs packages as a download job (shown with its progress in Downloads): repository
    /// ones with pacman, AUR ones with the AUR helper in a terminal.
    pub(super) fn install_missing(&mut self, pkgs: Vec<&'static str>, aur: bool, cx: &mut Context<Self>) {
        if self.system.installing {
            return;
        }
        self.system.installing = true;
        self.watch_progress(cx);
        cx.notify();
        let label = pkgs.join(", ");
        let bg = cx.background_executor().clone();
        cx.spawn(async move |this, cx| {
            let result = bg
                .spawn(async move {
                    let _job = arkor_launch::progress::job("system-tools", &label);
                    if aur {
                        tools::install_aur(&pkgs)
                    } else {
                        tools::install_packages(&pkgs)
                    }
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                this.system.installing = false;
                this.status = Some(match result {
                    Ok(()) => this.tr("Installed.", "Kuruldu.").into(),
                    Err(e) => format!("{e:#}").into(),
                });
                this.scan_system(cx);
            });
        })
        .detach();
    }


    /// "Required tools": each feature and the tool it needs, found or not.
    pub(super) fn render_required_tools(&mut self, cx: &mut Context<Self>) -> Div {
        if self.system.info.is_none() && !self.system.loading {
            self.scan_system(cx);
        }
        let tools: Vec<ToolStatus> = self
            .system
            .info
            .as_ref()
            .map(|i| i.1.clone())
            .unwrap_or_default();
        let checked = self.system.info.is_some();
        let found = |name: &str| tools.iter().any(|t| t.name == name && t.found.is_some());
        let to_tools = |id: (&'static str, usize), label: &'static str, cx: &mut Context<Self>| {
            style::go_button(id, label)
                .on_click(cx.listener(|this, _, _, cx| {
                    this.downloads_show_tools();
                    this.go(super::shell::Nav::Downloads, cx)
                }))
                .into_any_element()
        };
        // (what it is for, what it needs, the tool's name in the check, the button when missing)
        let parts: [(&str, &str, &str, &str); 5] = [
            (
                self.tr("Running games", "Oyun çalıştırma"),
                "umu-launcher",
                "umu-launcher",
                self.tr("Install", "Kur"),
            ),
            (
                self.tr("Frame rate overlay", "Kare hızı göstergesi"),
                "MangoHud",
                "MangoHud",
                self.tr("Install", "Kur"),
            ),
            (
                self.tr("Game window", "Oyun penceresi"),
                "Gamescope",
                "gamescope",
                self.tr("Install", "Kur"),
            ),
            (
                self.tr("Frame generation", "Kare üretimi"),
                "lsfg-vk",
                "lsfg-vk",
                self.tr("Install", "Kur"),
            ),
            (
                self.tr("Game clips", "Oyun klipleri"),
                "GPU Screen Recorder",
                "GPU Screen Recorder (clips)",
                self.tr("Look", "İncele"),
            ),
        ];
        let mut rows: Vec<gpui::AnyElement> = Vec::new();
        for (ix, (title, tool, key, button)) in parts.into_iter().enumerate() {
            let ok = found(key);
            let desc = match (checked, ok) {
                (false, _) => tool.to_string(),
                (true, true) if ix == 0 => self
                    .tr("The basic files it needs were found.", "Gerekli temel dosyalar bulundu.")
                    .to_string(),
                (true, true) => tool.to_string(),
                (true, false) => format!("{tool} {}", self.tr("is needed.", "gerekli.")),
            };
            let right = if !checked {
                style::tag(self.tr("Checking…", "Denetleniyor…"), pal::muted()).into_any_element()
            } else if ok {
                style::tag(
                    if ix == 0 { self.tr("Ready", "Hazır") } else { self.tr("Installed", "Kurulu") },
                    pal::accent(),
                )
                .into_any_element()
            } else {
                to_tools(("required-get", ix), button, cx)
            };
            rows.push(style::row(title, desc, Some(right)).into_any_element());
        }
        rows.push(
            style::row(
                self.tr("Other updates", "Diğer güncellemeler"),
                self.tr(
                    "Check the versions of the installed tools.",
                    "Kurulu araçların sürümlerini kontrol et.",
                ),
                Some(
                    style::go_button("required-updates", self.tr("Updates", "Güncellemeler"))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.open(Some("downloads#updates"));
                            cx.notify();
                        }))
                        .into_any_element(),
                ),
            )
            .into_any_element(),
        );
        rows.push(
            style::row(
                self.tr("Every tool", "Tüm araçlar"),
                self.tr(
                    "Vulkan layers, game add-ons and system tools, with what is missing.",
                    "Vulkan katmanları, oyun eklentileri ve sistem araçları, eksikleriyle birlikte.",
                ),
                Some(to_tools(("required-all", 0), self.tr("Tools", "Araçlar"), cx)),
            )
            .into_any_element(),
        );
        div()
            .flex()
            .flex_col()
            .gap(px(24.))
            .child(style::page_head(
                self.tr("Required tools", "Gereken araçlar"),
                self.tr(
                    "A tool shown as missing is needed only when you use its feature.",
                    "Eksik görünen araçlar yalnızca ilgili özelliği kullandığında gerekir.",
                ),
                None,
            ))
            .child(style::rows_card(None, rows))
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn tidies_hardware_names() {
        assert_eq!(
            super::tidy(
                "GPU",
                "NVIDIA Corporation GA106 [GeForce RTX 3060 Lite Hash Rate] (rev a1)"
            ),
            "NVIDIA GeForce RTX 3060 Lite Hash Rate"
        );
        assert_eq!(
            super::tidy(
                "GPU",
                "Advanced Micro Devices, Inc. [AMD/ATI] Navi 48 [Radeon RX 9070 XT]"
            ),
            "AMD Radeon RX 9070 XT"
        );
        assert_eq!(
            super::tidy("CPU", "12th Gen Intel(R) Core(TM) i5-12400F (12 threads)"),
            "Intel Core i5-12400F (12 threads)"
        );
    }
}

//! "Benchmarks": MangoHud frame-time logs (toggle logging in game, default Shift_L+F2):
//! summary numbers, a frame-time chart, and side-by-side comparison of several runs.

use std::collections::HashMap;
use std::path::PathBuf;

use arkor_core::bench::{self, Run};
use gpui::{Context, Div, div, prelude::*, px};

use super::Library;
use super::widgets::{self, theme::*};

#[derive(Default)]
pub(super) struct BenchState {
    runs: Option<Vec<PathBuf>>,
    selected: Vec<PathBuf>,
    parsed: HashMap<PathBuf, Result<Run, String>>,
    /// The log being renamed.
    renaming: Option<PathBuf>,
    error: Option<String>,
}

const CHART_H: f32 = 140.;

impl Library {
    /// The folder MangoHud logs to: the global HUD's `output_folder`, or Arkor's default.
    fn bench_dir(&self) -> Option<PathBuf> {
        match self.global.mangohud.settings.get("output_folder") {
            Some(dir) => Some(match dir.strip_prefix("~/") {
                Some(rest) => dirs::home_dir()?.join(rest),
                None => PathBuf::from(dir),
            }),
            None => bench::default_dir(),
        }
    }

    /// Rescans and selects every run (used by `arkor open benchmarks#all`).
    pub(super) fn rescan_bench_all(&mut self) {
        self.rescan_bench();
        self.bench.selected = self.bench.runs.clone().unwrap_or_default();
    }

    fn rescan_bench(&mut self) {
        self.bench.runs = Some(
            self.bench_dir()
                .map(|d| bench::list(&d))
                .unwrap_or_default(),
        );
        let runs = self.bench.runs.clone().unwrap_or_default();
        self.bench.selected.retain(|p| runs.contains(p));
    }

    fn bench_run(&mut self, path: &std::path::Path) -> Option<&Run> {
        self.bench
            .parsed
            .entry(path.to_path_buf())
            .or_insert_with(|| bench::parse(path).map_err(|e| format!("{e:#}")))
            .as_ref()
            .ok()
    }

    pub(super) fn render_bench(&mut self, cx: &mut Context<Self>) -> Div {
        if self.bench.runs.is_none() {
            self.rescan_bench();
        }
        let dir = self
            .bench_dir()
            .map(|d| d.display().to_string())
            .unwrap_or_default();
        let runs = self.bench.runs.clone().unwrap_or_default();
        use super::style::{self, pal};
        let mut page = div().flex().flex_col().gap(px(24.)).child(style::page_head(
            self.nav_title(super::shell::Nav::Bench),
            self.tr(
                "Press Left Shift + F2 in a game to record (MangoHud must be on). Pick two or more to compare them.",
                "Oynarken ölçüm kaydetmek için Sol Shift + F2 tuşlarına bas (MangoHud açık olmalı). İkisini ya da daha fazlasını seçip karşılaştır.",
            ),
            Some(
                style::icon_label_button(
                    "bench-settings",
                    "sliders-horizontal",
                    self.tr("Recording settings", "Kayıt ayarları"),
                    false,
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    this.open(Some("overlay#logging"));
                    cx.notify();
                }))
                .into_any_element(),
            ),
        ));

        let mut rows: Vec<gpui::AnyElement> = Vec::new();
        if runs.is_empty() {
            rows.push(
                style::row(
                    self.tr("No measurements yet", "Henüz ölçüm yok"),
                    format!("{} {dir}", self.tr("Recordings go to", "Kayıtlar buraya yazılır:")),
                    None,
                )
                .into_any_element(),
            );
        }
        for (ix, path) in runs.iter().enumerate() {
            let selected = self.bench.selected.contains(path);
            let (p1, p2, p3) = (path.clone(), path.clone(), path.clone());
            let name = path
                .file_stem()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_default();
            if self.bench.renaming.as_ref() == Some(path) {
                let from = path.clone();
                let input = self.submit_field(
                    "bench-rename",
                    self.tr("New name, then Enter", "Yeni ad, sonra Enter"),
                    cx,
                    move |this, text, cx| {
                        match bench::rename(&from, text) {
                            Ok(to) => {
                                for p in this.bench.selected.iter_mut() {
                                    if *p == from {
                                        *p = to.clone();
                                    }
                                }
                                this.bench.parsed.remove(&from);
                                this.bench.error = None;
                            }
                            Err(e) => this.bench.error = Some(format!("{e:#}")),
                        }
                        this.bench.renaming = None;
                        this.fields.remove("bench-rename");
                        this.rescan_bench();
                        cx.notify();
                    },
                );
                rows.push(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .py(px(14.))
                        .child(div().flex_1().child(input))
                        .child(
                            style::button(
                                ("bench-rename-cancel", ix),
                                self.tr("Cancel", "Vazgeç"),
                                false,
                            )
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.bench.renaming = None;
                                this.fields.remove("bench-rename");
                                cx.notify();
                            })),
                        )
                        .into_any_element(),
                );
                continue;
            }
            let facts = match self.bench_run(path).map(Run::summary) {
                Some(s) => format!(
                    "{:.0} {}  ·  {} {:.0} FPS",
                    s.seconds,
                    self.tr("seconds", "saniye"),
                    self.tr("Average", "Ortalama"),
                    s.avg_fps
                ),
                None => self.tr("Could not be read", "Okunamadı").to_string(),
            };
            let small = |id: (&'static str, usize), icon: &'static str| {
                div()
                    .id(id)
                    .size(px(34.))
                    .flex_none()
                    .rounded(px(9.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .hover(|h| h.bg(pal::raised()))
                    .child(style::icon(icon, 15., pal::muted()))
            };
            rows.push(
                div()
                    .flex()
                    .items_center()
                    .gap(px(16.))
                    .py(px(12.))
                    .child(style::icon_tile("chart-line", 54., pal::accent()))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap(px(2.))
                            .child(
                                div()
                                    .truncate()
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(pal::text())
                                    .child(name),
                            )
                            .child(div().text_sm().text_color(pal::muted()).child(facts)),
                    )
                    .child(
                        small(("bench-ren", ix), "pencil").on_click(cx.listener(
                            move |this, _, _, cx| {
                                this.fields.remove("bench-rename");
                                this.bench.renaming = Some(p3.clone());
                                cx.notify();
                            },
                        )),
                    )
                    .child(small(("bench-del", ix), "trash").on_click(cx.listener(
                        move |this, _, _, cx| {
                            this.bench.error = bench::remove(&p2).err().map(|e| format!("{e:#}"));
                            this.bench.parsed.remove(&p2);
                            this.rescan_bench();
                            cx.notify();
                        },
                    )))
                    .child(
                        if selected {
                            style::icon_label_button(
                                ("bench-run", ix),
                                "check",
                                self.tr("Chosen", "Seçili"),
                                true,
                            )
                        } else {
                            style::go_button(("bench-run", ix), self.tr("Compare", "Karşılaştır"))
                        }
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if !this.bench.selected.contains(&p1) {
                                this.bench.selected.push(p1.clone());
                            } else {
                                this.bench.selected.retain(|p| p != &p1);
                            }
                            cx.notify();
                        })),
                    )
                    .into_any_element(),
            );
        }
        let mut list = div()
            .flex()
            .flex_col()
            .gap_4()
            .child(style::rows_card(
                Some(self.tr("Measurements", "Ölçümler").into()),
                rows,
            ));
        if let Some(err) = &self.bench.error {
            list = list.child(widgets::label(format!("⚠ {err}")));
        }
        list = list.child(
            div()
                .flex()
                .gap_2()
                .child(
                    style::icon_label_button(
                        "bench-refresh",
                        "refresh-cw",
                        self.tr("Refresh", "Yenile"),
                        false,
                    )
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.rescan_bench();
                        cx.notify();
                    })),
                )
                .child(
                    style::icon_label_button(
                        "bench-open",
                        "folder-open",
                        self.tr("Open folder", "Klasörü aç"),
                        false,
                    )
                    .on_click(cx.listener(|this, _, _, _| {
                        if let Some(d) = this.bench_dir() {
                            let _ = std::fs::create_dir_all(&d);
                            let _ = std::process::Command::new("xdg-open").arg(d).spawn();
                        }
                    })),
                ),
        );
        let fps_note = style::note(
            self.tr("What is FPS?", "FPS ne demek?"),
            self.tr(
                "Frames per second reaching the screen. Sudden drops feel like stutter.",
                "Saniyede ekrana gelen kare sayısıdır. Ani düşüşler takılma gibi hissedilebilir.",
            ),
        );
        page = page.child(list);

        let selected = self.bench.selected.clone();
        let mut runs: Vec<Run> = Vec::new();
        for p in &selected {
            match self.bench_run(p).cloned() {
                Some(r) => runs.push(r),
                None => {
                    let why = self
                        .bench
                        .parsed
                        .get(p)
                        .and_then(|r| r.as_ref().err())
                        .cloned()
                        .unwrap_or_default();
                    page = page.child(widgets::label(format!("⚠ {}: {why}", p.display())));
                }
            }
        }
        if runs.is_empty() {
            return page.child(fps_note);
        }
        if runs.len() >= 2 {
            page = page.child(self.bench_compare(&runs[0], &runs[1], cx));
        }
        page = page.child(self.bench_table(&runs));
        for run in &runs {
            page = page.child(self.bench_chart(run));
        }
        page.child(fps_note)
    }

    /// The first two selected runs side by side: three figures, bars, and which one
    /// held its frames steadier.
    fn bench_compare(&self, a: &Run, b: &Run, cx: &mut Context<Self>) -> Div {
        use super::style::{self, pal};
        let (sa, sb) = (a.summary(), b.summary());
        let tile = |label: &'static str, text: String| {
            div()
                .flex_1()
                .flex()
                .flex_col()
                .gap(px(6.))
                .px(px(20.))
                .py(px(16.))
                .rounded(px(12.))
                .bg(pal::raised())
                .child(div().text_sm().text_color(pal::muted()).child(label))
                .child(
                    div()
                        .text_size(px(22.))
                        .font_weight(gpui::FontWeight::BOLD)
                        .text_color(pal::text())
                        .child(text),
                )
        };
        let tiles = div()
            .flex()
            .gap(px(16.))
            .child(tile(
                self.tr("Average frame rate", "Ortalama kare hızı"),
                format!("{:.0} → {:.0}", sa.avg_fps, sb.avg_fps),
            ))
            .child(tile(
                self.tr("Slowest 1%", "En yavaş %1"),
                format!("{:.0} → {:.0}", sa.low_1, sb.low_1),
            ))
            .child(tile(
                self.tr("Frame time", "Kare süresi"),
                format!("{:.1} → {:.1} ms", sa.avg_frametime, sb.avg_frametime),
            ));
        let bars: [(&str, f64, bool); 6] = [
            (self.tr("Average A", "Ortalama A"), sa.avg_fps, true),
            (self.tr("Average B", "Ortalama B"), sb.avg_fps, false),
            (self.tr("Slowest 1% A", "En yavaş %1 A"), sa.low_1, true),
            (self.tr("Slowest 1% B", "En yavaş %1 B"), sb.low_1, false),
            (self.tr("Lowest A", "En düşük A"), sa.min_fps, true),
            (self.tr("Lowest B", "En düşük B"), sb.min_fps, false),
        ];
        let max = bars.iter().map(|b| b.1).fold(1.0, f64::max);
        let mut chart = div().flex().items_end().gap(px(14.)).h(px(150.));
        for (label, v, first) in bars {
            chart = chart.child(
                div()
                    .flex_1()
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_end()
                    .gap(px(6.))
                    .h_full()
                    .child(
                        div()
                            .text_xs()
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(pal::text())
                            .child(format!("{v:.0}")),
                    )
                    .child(
                        div()
                            .w_full()
                            .h(px(((v / max) as f32 * 100.).max(2.)))
                            .rounded(px(4.))
                            .bg(if first {
                                pal::accent()
                            } else {
                                pal::accent().opacity(0.45)
                            }),
                    )
                    .child(div().text_xs().text_color(pal::muted()).child(label)),
            );
        }
        // Steadier: the higher slowest 1%, as a share of its own average.
        let steady = |s: &bench::Summary| if s.avg_fps > 0.0 { s.low_1 / s.avg_fps } else { 0.0 };
        let (an, bn) = (a.name(), b.name());
        let verdict = match steady(&sa) - steady(&sb) {
            d if d > 0.03 => format!(
                "{} {an}.",
                self.tr("Steadier frames:", "Daha düzenli kareler:")
            ),
            d if d < -0.03 => format!(
                "{} {bn}.",
                self.tr("Steadier frames:", "Daha düzenli kareler:")
            ),
            _ => self
                .tr("Both held their frames about as steadily.", "İkisi de kareleri benzer düzende tuttu.")
                .to_string(),
        };
        let game = self
            .games
            .iter()
            .filter(|g| an.starts_with(&g.name) || bn.starts_with(&g.name))
            .max_by_key(|g| g.name.len())
            .map(|g| g.id.to_string());
        div()
            .flex()
            .flex_col()
            .gap(px(16.))
            .child(
                div()
                    .text_size(px(20.))
                    .font_weight(gpui::FontWeight::BOLD)
                    .text_color(pal::text())
                    .child(self.tr("Compare two measurements", "İki ölçümü karşılaştır")),
            )
            .child(tiles)
            .child(style::card().px(px(24.)).pt(px(20.)).pb(px(16.)).child(chart))
            .child(style::note(format!("A · {an}    B · {bn}"), verdict))
            .when_some(game, |d, id| {
                d.child(
                    div().flex().child(
                        style::icon_label_button(
                            "bench-smooth",
                            "sliders-horizontal",
                            self.tr("Performance settings", "Performans ayarları"),
                            false,
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.open(Some(&format!("{id}#smooth")));
                            cx.notify();
                        })),
                    ),
                )
            })
    }

    fn bench_table(&self, runs: &[Run]) -> Div {
        let sums: Vec<_> = runs.iter().map(Run::summary).collect();
        type Row = (&'static str, fn(&bench::Summary) -> f64, bool, &'static str);
        let rows: [Row; 8] = [
            (
                self.tr("Average FPS", "Ortalama FPS"),
                |s| s.avg_fps,
                true,
                "",
            ),
            (self.tr("1% low", "%1 düşük"), |s| s.low_1, true, ""),
            (self.tr("0.1% low", "%0.1 düşük"), |s| s.low_01, true, ""),
            (self.tr("Min FPS", "En düşük FPS"), |s| s.min_fps, true, ""),
            (self.tr("Max FPS", "En yüksek FPS"), |s| s.max_fps, true, ""),
            (
                self.tr("Avg frame time", "Ort. kare süresi"),
                |s| s.avg_frametime,
                false,
                " ms",
            ),
            (
                self.tr("Frame time spread", "Kare süresi sapması"),
                |s| s.frametime_sd,
                false,
                " ms",
            ),
            (self.tr("Length", "Süre"), |s| s.seconds, true, " s"),
        ];
        let cell = |text: String, w: f32| div().w(px(w)).text_sm().child(text);
        let mut head = div().flex().gap_2().child(cell(String::new(), 170.));
        for r in runs {
            head = head.child(
                div()
                    .w(px(150.))
                    .truncate()
                    .text_sm()
                    .text_color(ACCENT())
                    .child(r.name()),
            );
        }
        let mut table = widgets::section(if runs.len() > 1 {
            self.tr(
                "Comparison (vs. the first selected)",
                "Karşılaştırma (ilk seçilene göre)",
            )
        } else {
            self.tr("Summary", "Özet")
        })
        .child(head);
        for (label, get, higher_better, unit) in rows {
            let base = get(&sums[0]);
            let mut line = div()
                .flex()
                .gap_2()
                .px_1()
                .rounded_sm()
                .bg(super::style::pal::raised().opacity(0.45))
                .child(cell(label.into(), 170.));
            for (i, s) in sums.iter().enumerate() {
                let v = get(s);
                let mut text = format!("{v:.1}{unit}");
                let mut color = TEXT();
                if i > 0 && base > 0.0 && label != self.tr("Length", "Süre") {
                    let pct = (v - base) / base * 100.0;
                    let better = if higher_better { pct > 0.5 } else { pct < -0.5 };
                    let worse = if higher_better { pct < -0.5 } else { pct > 0.5 };
                    text.push_str(&format!("  ({pct:+.1}%)"));
                    color = if better {
                        super::style::pal::success()
                    } else if worse {
                        super::style::pal::danger()
                    } else {
                        TEXT()
                    };
                }
                line = line.child(div().w(px(150.)).text_sm().text_color(color).child(text));
            }
            table = table.child(line);
        }
        table
    }

    fn bench_chart(&self, run: &Run) -> Div {
        let points = run.downsample(240);
        let max = points.iter().cloned().fold(16.7, f64::max);
        let mut bars = div()
            .flex()
            .items_end()
            .h(px(CHART_H))
            .w_full()
            .gap(px(1.))
            .p_1()
            .rounded_md()
            .bg(super::style::pal::raised().opacity(0.45));
        for v in points {
            // Green within 60 FPS pacing, yellow up to 30 FPS, red beyond.
            let color = if v <= 16.7 {
                super::style::pal::success()
            } else if v <= 33.4 {
                super::style::pal::warning()
            } else {
                super::style::pal::danger()
            };
            bars = bars.child(
                div()
                    .flex_1()
                    .h(px(((v / max) as f32 * (CHART_H - 8.)).max(1.)))
                    .bg(color),
            );
        }
        let specs = run
            .specs
            .iter()
            .filter(|(_, v)| !v.is_empty())
            .map(|(k, v)| format!("{k}: {v}"))
            .collect::<Vec<_>>()
            .join("  ·  ");
        widgets::section(format!(
            "{} — {}",
            run.name(),
            self.tr("frame times", "kare süreleri")
        ))
        .child(widgets::label(format!(
            "{} {max:.1} ms",
            self.tr("Tallest bar:", "En yüksek çubuk:")
        )))
        .child(bars)
        .child(widgets::label(specs))
    }
}

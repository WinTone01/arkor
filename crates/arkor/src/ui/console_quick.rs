//! The quick menu: the pad's middle button while a game runs brings Arkor over it with what
//! is wanted then (back to the game, sound, the overlay, a screenshot, stopping it), and the
//! same button or B takes it back to the game.

use std::path::PathBuf;
use std::time::Duration;

use arkor_core::library::GameKind;
use arkor_launch::quick;
use gpui::{Context, Window};

use super::Library;
use super::console::{Act, Item, Kind, Opt, Row, Screen, Value};
use super::console_settings::AppCat;
use super::synth::Cue;

/// The game the menu is about, read when it opens.
#[derive(Debug, Clone, Default)]
pub(super) struct QuickState {
    /// Its library entry and processes.
    entry: String,
    pids: Vec<u32>,
    /// Its MangoHud config, when Arkor gave it one; shown, frame limit.
    hud: Option<PathBuf>,
    shown: bool,
    fps: u32,
    /// Gamescope limits its frames, not MangoHud.
    gamescope: bool,
    /// Its own settings keep the computer awake while it runs.
    awake_by_profile: bool,
    /// Opened from the desktop: console mode was turned on just for the menu, and goes off
    /// again when it closes.
    pub(super) from_desktop: bool,
}

const FPS: [u32; 12] = [0, 30, 40, 45, 60, 72, 90, 120, 144, 165, 180, 240];

impl Library {
    /// The game the menu would be about: one Arkor started that Steam does not run (Steam
    /// has its own menu on this button).
    pub(super) fn quick_target(&self) -> Option<(String, u32)> {
        self.quick_game()
    }

    fn quick_game(&self) -> Option<(String, u32)> {
        let mut list: Vec<(&String, &u32)> = self.running.iter().collect();
        list.sort();
        list.into_iter().rev().find_map(|(gid, pid)| {
            let entry = gid.split_once(':')?.1;
            let g = self.library.get(entry)?;
            (!matches!(g.kind, GameKind::Steam { .. })).then(|| (entry.to_string(), *pid))
        })
    }

    /// The pad's middle button while a game is in front: the menu comes over it.
    pub(super) fn quick_open(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.quick_game().is_none() {
            return false;
        }
        self.quick_show(window, cx)
    }

    /// From the desktop, over a running game: console mode comes on for the menu only.
    pub(super) fn quick_open_from_desktop(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.console.on || self.quick_game().is_none() {
            return false;
        }
        self.toggle_console(window, cx);
        let shown = self.quick_show(window, cx);
        self.console.quick.from_desktop = shown;
        shown
    }

    /// Console mode turned on only for the menu goes off again.
    fn quick_leave_desktop(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if std::mem::take(&mut self.console.quick.from_desktop) && self.console.on {
            self.toggle_console(window, cx);
        }
    }

    /// The menu comes over the game.
    fn quick_show(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some((entry, pid)) = self.quick_game() else {
            return false;
        };
        let id = arkor_core::GameId::new(arkor_core::Store::Local, &entry);
        let pids = quick::processes(pid);
        let hud = quick::hud_file(&id);
        let from_desktop = self.console.quick.from_desktop;
        self.console.quick = QuickState {
            from_desktop,
            shown: hud.as_deref().is_some_and(quick::hud_shown),
            fps: hud.as_deref().map_or(0, quick::fps_limit),
            gamescope: quick::in_gamescope(&pids),
            awake_by_profile: arkor_core::profile::Profile::load(&id).is_ok_and(|p| p.no_sleep),
            hud,
            pids,
            entry: entry.clone(),
        };
        // The "playing" screen would cover it.
        if let Some(l) = self.console.launching.as_mut() {
            l.dismissed = true;
        }
        self.console.overlay = None;
        if self.console.screen() != Screen::Quick(entry.clone()) {
            self.console_open(Screen::Quick(entry), cx);
        }
        self.sys_load(AppCat::Sound, cx);
        self.sys_load(AppCat::Power, cx);
        self.cue(Cue::Open);
        window.activate_window();
        if !cfg!(test) {
            // Where the desktop has no way, this only notes that Arkor asked for itself.
            cx.background_executor()
                .spawn(async { super::desk::show_arkor() })
                .detach();
        }
        cx.notify();
        true
    }

    /// Back to the game.
    pub(super) fn quick_back(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.console.overlay = None;
        if matches!(self.console.screen(), Screen::Quick(_)) {
            self.console_back(cx);
        }
        self.quick_leave_desktop(window, cx);
        // As they are now: a launcher may have started the game itself since.
        let pids = match self.quick_game() {
            Some((_, pid)) if !cfg!(test) => quick::processes(pid),
            _ => self.console.quick.pids.clone(),
        };
        self.cue(Cue::Back);
        if cfg!(test) {
            return;
        }
        if super::desk::available() {
            cx.background_executor()
                .spawn(async move {
                    super::desk::show_game(&pids);
                })
                .detach();
        } else {
            super::desk::note(
                "back to the game",
                "no way on this desktop; Arkor minimised",
            );
            window.minimize_window();
        }
    }

    /// The game ended: its menu goes.
    pub(super) fn quick_over(&mut self, entry: &str, cx: &mut Context<Self>) {
        if self.console.screen() == Screen::Quick(entry.to_string()) {
            self.console_back(cx);
        }
    }

    /// A screenshot of the game: back to it first, then the screen is saved.
    fn quick_shot(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let name = self
            .library
            .get(&self.console.quick.entry)
            .map(|g| g.name.clone())
            .unwrap_or_default();
        self.quick_back(window, cx);
        if cfg!(test) {
            return;
        }
        let bg = cx.background_executor().clone();
        cx.spawn(async move |this, cx| {
            bg.timer(Duration::from_millis(900)).await;
            let result = bg.spawn(async move { quick::screenshot(&name) }).await;
            let _ = this.update(cx, |this, cx| {
                this.status = Some(match result {
                    Ok(path) => format!(
                        "{} {}",
                        this.tr("Screenshot saved:", "Ekran görüntüsü kaydedildi:"),
                        path.display()
                    )
                    .into(),
                    Err(e) => format!("{e:#}").into(),
                });
                cx.notify();
            });
        })
        .detach();
    }

    pub(super) fn quick_act(&mut self, act: Act, window: &mut Window, cx: &mut Context<Self>) {
        match act {
            Act::QuickBack => self.quick_back(window, cx),
            Act::QuickHome => {
                if self.console.quick.from_desktop {
                    // Back to the desktop window, on the game's page.
                    self.quick_leave_desktop(window, cx);
                } else {
                    self.console_open(Screen::Home, cx)
                }
            }
            Act::QuickShot => self.quick_shot(window, cx),
            Act::QuickClip => self.quick_clip(window, cx),
            _ => {}
        }
        cx.notify();
    }

    // ---- Its settings ----

    pub(super) fn quick_opt_value(&self, o: &Opt) -> Option<Value> {
        let q = &self.console.quick;
        Some(match o {
            Opt::HudShown => Value::Switch(q.shown),
            Opt::KeepAwake => Value::Switch(
                q.awake_by_profile
                    || self
                        .console
                        .awake
                        .as_ref()
                        .is_some_and(|(e, _)| *e == q.entry),
            ),
            Opt::FpsLimit => Value::Choice(self.fps_name(q.fps)),
            _ => return None,
        })
    }

    pub(super) fn quick_opt_key(&self, o: &Opt) -> Option<String> {
        (*o == Opt::FpsLimit).then(|| self.console.quick.fps.to_string())
    }

    pub(super) fn quick_opt_choices(&self, o: &Opt) -> Option<Vec<(String, String)>> {
        if *o != Opt::FpsLimit {
            return None;
        }
        let mut list = FPS.to_vec();
        if !list.contains(&self.console.quick.fps) {
            list.push(self.console.quick.fps);
            list.sort();
        }
        Some(
            list.into_iter()
                .map(|f| (self.fps_name(f), f.to_string()))
                .collect(),
        )
    }

    fn fps_name(&self, fps: u32) -> String {
        match fps {
            0 => self.tr("No limit", "Sınırsız").to_string(),
            n => format!("{n} FPS"),
        }
    }

    pub(super) fn quick_opt_set(&mut self, o: &Opt, key: &str) -> bool {
        if *o != Opt::FpsLimit {
            return false;
        }
        let q = &mut self.console.quick;
        if let (Some(path), Ok(fps)) = (&q.hud, key.parse()) {
            match quick::set_fps_limit(path, fps) {
                Ok(()) => q.fps = fps,
                Err(e) => self.status = Some(format!("{e:#}").into()),
            }
        }
        true
    }

    pub(super) fn quick_opt_toggle(&mut self, o: &Opt) -> bool {
        if *o == Opt::KeepAwake {
            self.quick_keep_awake();
            return true;
        }
        if *o != Opt::HudShown {
            return false;
        }
        let q = &mut self.console.quick;
        if let Some(path) = &q.hud {
            match quick::set_hud_shown(path, !q.shown) {
                Ok(()) => q.shown = !q.shown,
                Err(e) => self.status = Some(format!("{e:#}").into()),
            }
        }
        true
    }

    /// Keeps the computer awake while the game runs, or no longer.
    fn quick_keep_awake(&mut self) {
        let entry = self.console.quick.entry.clone();
        if self.console.quick.awake_by_profile {
            self.status = Some(
                self.tr(
                    "This game's settings keep the computer awake already.",
                    "Bu oyunun ayarları bilgisayarı zaten uyanık tutuyor.",
                )
                .into(),
            );
            return;
        }
        if let Some((_, mut c)) = self.console.awake.take() {
            let _ = c.kill();
            let _ = c.wait();
            return;
        }
        if cfg!(test) {
            return;
        }
        use std::os::unix::process::CommandExt;
        let mut cmd = std::process::Command::new("systemd-inhibit");
        cmd.args([
            "--what=idle:sleep",
            "--who=Arkor",
            "--why=Playing a game",
            "--mode=block",
            "sleep",
            "infinity",
        ])
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
        // SAFETY: only an async-signal-safe syscall between fork and exec.
        unsafe {
            cmd.pre_exec(|| {
                // It must not outlive Arkor.
                libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGTERM);
                Ok(())
            });
        }
        match cmd.spawn() {
            Ok(c) => self.console.awake = Some((entry, c)),
            Err(e) => self.status = Some(format!("systemd-inhibit: {e}").into()),
        }
    }

    /// The game kept awake has ended: the computer may sleep again.
    pub(super) fn quick_awake_check(&mut self) {
        let Some((entry, _)) = &self.console.awake else {
            return;
        };
        let gone = !self
            .running
            .keys()
            .any(|gid| gid.split_once(':').is_some_and(|(_, e)| e == entry));
        if gone && let Some((_, mut c)) = self.console.awake.take() {
            let _ = c.kill();
            let _ = c.wait();
        }
    }

    // ---- The screen ----

    pub(super) fn quick_rows(&self, entry: &str) -> Vec<Row> {
        let Some(g) = self.library.get(entry) else {
            return Vec::new();
        };
        let gid = g.game_id().to_string();
        let line = |act: Act, icon: &'static str, label: &str, value: Value| {
            Row::new(Kind::Line, vec![Item::line(act, icon, label, value)])
        };
        let opt = |o: Opt, icon: &'static str, label: &str| {
            let value = self.opt_value(&o);
            line(Act::Opt(o), icon, label, value)
        };
        // The control centre: back to the game first, the two ways out side by side, the
        // switches and the camera as buttons, the levels as lines that turn left and right.
        let pill_opt = |o: Opt, icon: &'static str, label: &str| {
            let on = matches!(self.opt_value(&o), Value::Switch(true));
            Item::pill(Act::Opt(o), icon, label, on)
        };
        let mut rows = vec![
            line(
                Act::QuickBack,
                "play",
                self.tr("Back to the game", "Oyuna dön"),
                Value::None,
            ),
            Row::new(
                Kind::Pills,
                vec![
                    Item::pill(
                        Act::QuickHome,
                        "house",
                        self.tr("Go to Arkor", "Arkor'a geç"),
                        false,
                    ),
                    Item::pill(
                        Act::Stop(gid),
                        "square",
                        self.tr("Close the game", "Oyunu kapat"),
                        false,
                    ),
                ],
            ),
        ];
        let q = &self.console.quick;
        // The levels: two tall bars at the left of the sheet.
        rows.push(opt(Opt::Volume, "volume-2", self.tr("Volume", "Ses")));
        if q.hud.is_some() && !q.gamescope {
            rows.push(opt(
                Opt::FpsLimit,
                "timer",
                self.tr("Frame limit", "Kare sınırı"),
            ));
        }
        // The switches and the camera: round buttons, two beside each other.
        let mut toggles = Vec::new();
        if q.hud.is_some() {
            toggles.push(pill_opt(Opt::HudShown, "gauge", "FPS"));
        }
        toggles.push(pill_opt(Opt::Muted, "volume-x", self.tr("Mute", "Sessiz")));
        rows.push(Row::new(Kind::Pills, toggles));
        let mut camera = Vec::new();
        if quick::can_screenshot() {
            camera.push(Item::pill(
                Act::QuickShot,
                "camera",
                self.tr("Screenshot", "Ekran görüntüsü"),
                false,
            ));
        }
        if arkor_launch::clips::recording() {
            camera.push(Item::pill(
                Act::QuickClip,
                "clapperboard",
                format!(
                    "{} ({} {})",
                    self.tr("Clip", "Klip"),
                    self.global.clips.seconds(),
                    self.tr("s", "sn")
                ),
                false,
            ));
        }
        if !camera.is_empty() {
            rows.push(Row::new(Kind::Pills, camera));
        }
        // The computer's power, and keeping it awake.
        let mut power = Vec::new();
        if self.sys_has_profiles() {
            let label = match self.opt_value(&Opt::PowerProfile) {
                Value::Choice(t) | Value::Text(t) if !t.is_empty() => t,
                _ => self.tr("Power", "Güç").to_string(),
            };
            power.push(Item::pill(Act::Opt(Opt::PowerProfile), "zap", label, false));
        }
        power.push(pill_opt(
            Opt::KeepAwake,
            "coffee",
            self.tr("Keep awake", "Uyku engelle"),
        ));
        rows.push(Row::new(Kind::Pills, power));
        rows
    }
}

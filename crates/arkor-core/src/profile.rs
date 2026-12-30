use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use anyhow::Context;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use crate::mangohud::HudSettings;
use crate::{GameId, paths};

/// Per-game launch profile, stored as `~/.config/arkor/profiles/<store>-<id>.toml`.
/// Every field is optional so an empty file means "follow the global settings".
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Profile {
    /// Extra environment variables, applied last (they override everything Arkor sets).
    pub env: BTreeMap<String, String>,
    pub mangohud: GameHud,
    /// No longer used: Arkor does not start games through Feral GameMode (it clashes with
    /// the tuning of distributions such as CachyOS). Read so older files still load.
    #[serde(skip_serializing)]
    pub gamemode: bool,
    pub gamescope: Gamescope,
    /// Proton build for this game: a folder name from a compatibility tools dir
    /// (e.g. `GE-Proton10-25`) or an absolute path. `None` = automatic.
    /// Not used for Steam games, where Steam picks the Proton.
    pub proton: Option<String>,
    pub lsfg: Lsfg,
    /// Steam-style launch options: `KEY=VALUE` words become environment, other words wrap
    /// the game (e.g. `strace -f %command% -dx12`); `%command%` marks where the game goes.
    pub launch_options: String,
    /// Shell command run before the game starts (waited for).
    pub pre_launch: String,
    /// Shell command run after the game exits.
    pub post_launch: String,
    pub extra_app: ExtraApp,
    /// Keep the system from sleeping while the game runs (systemd-inhibit).
    pub no_sleep: bool,
    /// Write Proton's own log (PROTON_LOG) next to Arkor's launch log.
    pub proton_log: bool,
    /// umu database id (e.g. `umu-1086940`) so Proton applies the game's protonfixes.
    pub umu_id: Option<String>,
    /// Linux games only: the Steam Linux Runtime they run in through umu (`umu-steamrt4`,
    /// `umu-sniper`, `umu-soldier`, `umu-scout`), or `disable-runtime` to run directly.
    /// Unset: chosen at each start from what the game needs.
    /// `None` = the default, Steam Runtime 4 (as Faugus Launcher does).
    pub linux_runtime: Option<String>,
    /// Enabled one-click switches, by id (see `tweaks::TWEAKS`).
    pub tweaks: std::collections::BTreeSet<String>,
    pub vkbasalt: crate::vkbasalt::VkBasalt,
    pub layers: crate::layers::Layers,
    /// Steam games only: what Arkor sets in Steam for the game.
    pub steam: SteamSettings,
    /// Whether the game's saves follow the store's cloud. `None` = as in Settings.
    pub cloud_saves: Option<bool>,
    /// The folder the user named as the one this game keeps its saves in.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub save_folder: Option<PathBuf>,
    /// The graphics card the game renders on, by its PCI address (`0000:03:00.0`), on
    /// computers with more than one. `None` = the system's choice.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gpu: Option<String>,
    /// Windows games: a DXVK version of the user's choice instead of Proton's (see
    /// `arkor_launch::dxvk`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dxvk: Option<String>,
    /// Windows games: a VKD3D-Proton version of the user's choice.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub vkd3d: Option<String>,
    /// Run in a sandbox: no network, no home folder.
    #[serde(skip_serializing_if = "Sandbox::is_off")]
    pub sandbox: Sandbox,
}

/// What Arkor writes into Steam's own settings for a Steam game (Steam starts it).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct SteamSettings {
    /// Compatibility tool, by Steam's name for it (`proton_experimental`, `GE-Proton10-25`).
    /// `None` leaves Steam's own choice; `Some("")` = Steam's default for the game.
    pub compat_tool: Option<String>,
    /// Leave Arkor out of the game's launch options: Steam gets only the launch options
    /// written here, and Arkor's other settings (MangoHud, lsfg-vk, environment) do not apply.
    pub no_arkor: bool,
    /// Try the game without the Steam client although it uses Steam's interface (with
    /// Settings → Connections → Steam without its client).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub without_client: Option<bool>,
}

/// A second program started together with the game (e.g. a trainer or mod manager).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ExtraApp {
    pub path: Option<PathBuf>,
    /// Seconds to wait between the game and the extra app.
    pub delay_secs: u32,
    /// Start the extra app first, then the game.
    pub before_game: bool,
}

/// Split launch options into (environment, words before the game, words after the game).
pub fn parse_launch_options(text: &str) -> (Vec<(String, String)>, Vec<String>, Vec<String>) {
    let mut env = Vec::new();
    let mut before = Vec::new();
    let mut after = Vec::new();
    let mut seen_command = false;
    let mut in_env_section = true;
    for word in shell_words(text) {
        if word == "%command%" {
            seen_command = true;
            in_env_section = false;
            continue;
        }
        if in_env_section
            && let Some((k, v)) = word.split_once('=')
            && !k.is_empty()
            && k.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
        {
            env.push((k.to_string(), v.to_string()));
            continue;
        }
        in_env_section = false;
        if seen_command {
            after.push(word)
        } else {
            before.push(word)
        }
    }
    (env, before, after)
}

/// Minimal POSIX-like word splitting: spaces separate words, single/double quotes group,
/// backslash escapes the next character.
pub fn shell_words(text: &str) -> Vec<String> {
    let mut words = Vec::new();
    let mut cur = String::new();
    let mut has_word = false;
    let mut quote: Option<char> = None;
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        match (quote, c) {
            (Some(q), c) if c == q => quote = None,
            (Some('"'), '\\') | (None, '\\') => {
                if let Some(n) = chars.next() {
                    cur.push(n);
                }
            }
            (Some(_), c) => cur.push(c),
            (None, '\'') | (None, '"') => {
                quote = Some(c);
                has_word = true;
            }
            (None, c) if c.is_whitespace() => {
                if has_word || !cur.is_empty() {
                    words.push(std::mem::take(&mut cur));
                    has_word = false;
                }
            }
            (None, c) => cur.push(c),
        }
    }
    if has_word || !cur.is_empty() {
        words.push(cur);
    }
    words
}

/// lsfg-vk (Lossless Scaling frame generation on Linux) for this game.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Lsfg {
    pub mode: LsfgMode,
    /// Generated frames per real frame + 1: 2 doubles the frame rate.
    pub multiplier: u32,
    /// Motion estimation resolution in percent (25-100). Lower is faster, less accurate.
    pub flow_scale: u32,
    /// Lighter model: faster, slightly lower quality.
    pub performance_mode: bool,
    /// Executable names the game runs as (e.g. `FarCry6.exe`). When set, Arkor gives lsfg-vk a
    /// per-game config whose profile matches only these processes, so a launcher started
    /// first (Ubisoft Connect, EA app, ...) is left alone and the game itself gets frame
    /// generation. Empty = every Vulkan process of the launch.
    pub processes: Vec<String>,
    /// Frame pacing: `vsync` (default) or `none`.
    pub pacing: Option<String>,
    /// Let lsfg-vk choose the present mode (recommended).
    pub override_present_mode: bool,
    /// Half-precision math: faster, may glitch on some GPUs.
    pub fp16: bool,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum LsfgMode {
    /// No frame generation, even if lsfg-vk's own config file has a profile for this game.
    /// ("default", the old "leave it to lsfg-vk's config" choice, reads as this: Arkor
    /// manages lsfg-vk for its games.)
    #[default]
    #[serde(alias = "default")]
    Off,
    /// Arkor's settings, given to lsfg-vk for this game only.
    On,
}

pub const LSFG_MULTIPLIER_RANGE: (u32, u32) = (2, 5);
pub const LSFG_FLOW_SCALE_RANGE: (u32, u32) = (25, 100);

impl Default for Lsfg {
    fn default() -> Self {
        Self {
            mode: LsfgMode::Off,
            multiplier: 2,
            flow_scale: 100,
            performance_mode: false,
            processes: Vec::new(),
            pacing: None,
            override_present_mode: true,
            fp16: true,
        }
    }
}

/// `linux_runtime` value that runs a Linux game directly, without a runtime container.
pub const NO_RUNTIME: &str = "disable-runtime";
/// The runtime Linux games use when nothing speaks against it.
pub const DEFAULT_RUNTIME: &str = "umu-steamrt4";

impl Profile {
    /// The runtime (or `NO_RUNTIME`) chosen for a Linux game, `None` when Arkor chooses.
    pub fn runtime(&self) -> Option<&str> {
        self.linux_runtime.as_deref().filter(|r| !r.is_empty())
    }
}

impl Lsfg {
    /// The profile's name in lsfg-vk's config (`LSFGVK_PROFILE` picks it).
    pub const PROFILE: &str = "arkor";

    /// lsfg-vk's config file of a game. lsfg-vk watches it while the game runs, so what is
    /// written there takes effect at once.
    pub fn config_path(game_dir: &Path) -> PathBuf {
        game_dir.join("lsfg-vk.toml")
    }

    /// Whether the game's processes are named (then only those get frame generation).
    pub fn names_processes(&self) -> bool {
        self.processes.iter().any(|p| !p.trim().is_empty())
    }

    /// Gives a running game these settings: rewrites the config its launch made. Nothing
    /// happens when it never had one.
    fn update_config(&self, game_dir: &Path) -> anyhow::Result<()> {
        let path = Self::config_path(game_dir);
        let Ok(old) = std::fs::read_to_string(&path) else {
            return Ok(());
        };
        let dll = toml::from_str::<toml::Table>(&old)
            .ok()
            .and_then(|t| Some(PathBuf::from(t.get("global")?.get("dll")?.as_str()?)));
        let new = self.render_config(dll.as_deref());
        if new != old {
            // In one step: lsfg-vk must not read half a file.
            let tmp = path.with_extension("toml.tmp");
            std::fs::write(&tmp, new)?;
            std::fs::rename(&tmp, &path)
                .with_context(|| format!("writing {}", path.display()))?;
        }
        Ok(())
    }

    /// lsfg-vk 2.x config with one profile, active in `processes` when any are named.
    /// Switched off it is there with a multiplier of 1, which lsfg-vk takes as disabled.
    pub fn render_config(&self, dll: Option<&Path>) -> String {
        let names: Vec<String> = self
            .processes
            .iter()
            .map(|p| p.trim())
            .filter(|p| !p.is_empty())
            .flat_map(|p| {
                // lsfg-vk compares names as written; cover the common case variants.
                let mut v = vec![p.to_string()];
                if p.to_lowercase() != p {
                    v.push(p.to_lowercase());
                }
                v
            })
            .collect();
        let q = |s: &str| format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\""));
        let mut out = String::from(
            "# Generated by Arkor for one game. Change it from Arkor.\nversion = 2\n\n[global]\n",
        );
        if let Some(dll) = dll {
            out.push_str(&format!("dll = {}\n", q(&dll.display().to_string())));
        }
        out.push_str(&format!(
            "allow_fp16 = {}\n\n[[profile]]\nname = {}\n",
            self.fp16,
            q(Self::PROFILE)
        ));
        if !names.is_empty() {
            out.push_str(&format!(
                "active_in = [{}]\n",
                names.iter().map(|n| q(n)).collect::<Vec<_>>().join(", ")
            ));
        }
        let multiplier = match self.mode {
            LsfgMode::On => self.multiplier,
            LsfgMode::Off => 1,
        };
        out.push_str(&format!("multiplier = {multiplier}\n"));
        out.push_str(&format!(
            "flow_scale = {:.2}\n",
            self.flow_scale as f32 / 100.0
        ));
        out.push_str(&format!("performance_mode = {}\n", self.performance_mode));
        out.push_str(&format!(
            "override_present_mode = {}\n",
            self.override_present_mode
        ));
        if let Some(p) = &self.pacing {
            out.push_str(&format!("pacing_mode = {}\n", q(p)));
        }
        out
    }

    pub fn step_multiplier(&mut self, up: bool) {
        let (min, max) = LSFG_MULTIPLIER_RANGE;
        self.multiplier = if up {
            self.multiplier + 1
        } else {
            self.multiplier.saturating_sub(1)
        }
        .clamp(min, max);
    }

    pub fn step_flow_scale(&mut self, up: bool) {
        let (min, max) = LSFG_FLOW_SCALE_RANGE;
        self.flow_scale = if up {
            self.flow_scale + 5
        } else {
            self.flow_scale.saturating_sub(5)
        }
        .clamp(min, max);
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum HudMode {
    /// Use the global HUD (shown only if it is enabled globally).
    #[default]
    Global,
    /// Use this game's own `settings`.
    Custom,
    /// Never show MangoHud for this game, even if MANGOHUD=1 is set system-wide.
    Off,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct GameHud {
    pub mode: HudMode,
    /// Only used in `Custom` mode; kept when switching away so it is not lost.
    pub settings: Option<HudSettings>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Gamescope {
    pub enabled: bool,
    /// Output (window/screen) size.
    pub width: Option<u32>,
    pub height: Option<u32>,
    /// Size the game renders at; gamescope upscales it to the output size.
    pub game_width: Option<u32>,
    pub game_height: Option<u32>,
    pub refresh: Option<u32>,
    pub fullscreen: bool,
    pub borderless: bool,
    /// Upscaling filter: `fsr`, `nis`, `linear`, `nearest` or `pixel`.
    pub filter: Option<String>,
    pub hdr: bool,
    /// Extra raw gamescope arguments.
    pub args: Vec<String>,
}

pub const GAMESCOPE_FILTERS: [&str; 5] = ["fsr", "nis", "linear", "nearest", "pixel"];

impl Gamescope {
    pub fn to_args(&self) -> Vec<String> {
        let mut out = Vec::new();
        let mut num = |flag: &str, v: Option<u32>| {
            if let Some(v) = v.filter(|v| *v > 0) {
                out.push(flag.to_string());
                out.push(v.to_string());
            }
        };
        num("-W", self.width);
        num("-H", self.height);
        num("-w", self.game_width);
        num("-h", self.game_height);
        num("-r", self.refresh);
        if self.fullscreen {
            out.push("-f".into());
        }
        if self.borderless {
            out.push("-b".into());
        }
        if let Some(f) = &self.filter {
            out.push("-F".into());
            out.push(f.clone());
        }
        if self.hdr {
            out.push("--hdr-enabled".into());
        }
        out.extend(self.args.iter().cloned());
        out
    }
}

/// Settings that apply to every game unless the game's profile overrides them.
/// A saved view of the library: a name and the filters, grouping and order it had. Every
/// part is optional; its games are whichever match when it is opened.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct SavedView {
    pub name: String,
    /// A ready-made shelf's key (`favorites`, `never-played`, `steam`…).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub shelf: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub genre: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub status: Option<crate::library::PlayStatus>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub category: Option<String>,
    /// A group's value to show only (`(kind, value)`, e.g. `("year", "2017")`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub only: Option<(String, String)>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub group: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sort: Option<String>,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub search: String,
}

/// Stored as `~/.config/arkor/global.toml`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Global {
    pub language: Language,
    pub mangohud: GlobalHud,
    /// Where per-game Wine prefixes are created. `None` = `~/Games/Arkor/Prefixes`.
    pub prefixes_dir: Option<PathBuf>,
    /// Where store games are installed. `None` = `~/Games/Arkor/Games`.
    pub games_dir: Option<PathBuf>,
    /// Open in console mode (the full-screen gamepad interface).
    pub start_in_console: bool,
    /// Games started from console mode run as they are (not full screen in gamescope).
    pub console_windowed: bool,
    /// Console mode opens without its start-up animation.
    pub console_no_intro: bool,
    /// Steam's downloads are controlled through its developer port (off unless asked for:
    /// any program on the computer can use that port while it is open).
    pub steam_control: bool,
    /// Steam's games without its client where that works, through Aurelia (experimental; off
    /// unless asked for: it is not Valve's).
    pub steam_free: bool,
    /// The pad's middle button brings Steam forward (Steam's own setting, set through its
    /// port while it is controlled).
    pub guide_opens_steam: bool,
    /// Whose button marks console mode shows: `xbox`, `playstation`, `nintendo`
    /// (`None`: as the gamepad in use is).
    pub pad_glyphs: Option<String>,
    /// Saves of Epic and GOG games do not follow the store's cloud (they do unless turned off).
    pub no_cloud_saves: bool,
    /// Copies of every game's saves after it is played are switched off (written only when
    /// set, so older Arkor versions still read the file).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub no_save_backups: bool,
    /// Keeping statuses, ratings, notes and play time the same on several computers.
    #[serde(skip_serializing_if = "SyncSettings::is_off")]
    pub sync: SyncSettings,
    /// The PIN that guards "show hidden games", as `salt:sha256` (`None` = no PIN).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hidden_pin: Option<String>,
    /// How many games the user wants to beat in a year (0 = no goal).
    #[serde(skip_serializing_if = "is_zero")]
    pub beat_goal: u32,
    /// Also a copy every this many minutes while a game runs (0 = only after it ends).
    #[serde(skip_serializing_if = "is_zero")]
    pub save_every_min: u32,
    /// Clips of games (GPU Screen Recorder keeps the last moments while a game runs). Written
    /// only when changed, so older Arkor versions still read the file.
    #[serde(skip_serializing_if = "Clips::is_default")]
    pub clips: Clips,
    /// Emulators: which one plays each system, where the BIOS files are and the emulators'
    /// own options. Written only when changed.
    #[serde(skip_serializing_if = "Emulators::is_default")]
    pub emulators: Emulators,
    /// When downloads may run (see `arkor_launch::downloads::hold`). Written only when changed.
    #[serde(skip_serializing_if = "DownloadRules::is_default")]
    pub download_rules: DownloadRules,
    /// Arkor's games are kept in Sunshine's application list (Moonlight shows them).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub sunshine: bool,
    /// Titles (`library::title_key`) the user said are different games, not copies.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub not_copies: Vec<String>,
    /// No look-ups of games' descriptions, screenshots and the like.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub no_game_info: bool,
    /// The library shows a list instead of covers.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub library_list: bool,
    /// How the library is grouped: `status`, `store`, `genre`, `series`, `year`, `tag`,
    /// `category`; `None` = not grouped.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub library_group: Option<String>,
    /// Views of the library the user saved (filters that stay current by themselves).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub views: Vec<SavedView>,
    /// How loud console mode's own sounds are, in percent (0 = silent, `None` = 70).
    pub console_volume: Option<u8>,
    /// How console mode looks (`None` = the Classic theme).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub console_theme: Option<ConsoleTheme>,
    /// Console mode darkens after this many minutes without input (`None`: 5, 0: never).
    pub console_dim_mins: Option<u32>,
    /// The computer sleeps after this many minutes without input in console mode, when
    /// nothing plays or downloads (`None` or 0: never).
    pub console_sleep_mins: Option<u32>,
    /// Environment for every game (each game's own `env` overrides it).
    pub env: BTreeMap<String, String>,
    /// Close Arkor's window after starting a game.
    pub close_on_launch: bool,
    /// Show a small "Starting <game>…" window while a game starts.
    pub splash: bool,
    /// Keep running in the system tray when the window is closed.
    pub tray: bool,
    /// Start with the desktop session (minimized to the tray).
    pub autostart: bool,
    pub discord: Discord,
    /// SteamGridDB API key (steamgriddb.com/profile/preferences/api) for cover art.
    pub steamgriddb_key: String,
    pub backup: crate::backup::BackupSettings,
    pub appearance: Appearance,
    /// Older switch: no automatic updates at all. Read as `UpdateInterval::Never`.
    pub no_auto_updates: bool,
    /// How often Arkor looks for new versions of what it downloaded (umu-launcher, the
    /// Steam Runtime, anti-cheat, "Latest" Protons, tools and Arkor itself).
    pub update_interval: UpdateInterval,
    /// When it last looked (Unix seconds).
    pub last_update_check: Option<u64>,
    /// What new games start with, and the Proton for games left on "Automatic".
    pub defaults: GameDefaults,
}

/// How often to look for updates.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum UpdateInterval {
    #[default]
    Daily,
    Weekly,
    /// Before each game (like Faugus Launcher).
    OnGameStart,
    Never,
}

impl UpdateInterval {
    pub const ALL: [UpdateInterval; 4] = [
        UpdateInterval::Daily,
        UpdateInterval::Weekly,
        UpdateInterval::OnGameStart,
        UpdateInterval::Never,
    ];
}

impl Global {
    /// The update interval, with the older "no automatic updates" switch respected.
    pub fn update_interval(&self) -> UpdateInterval {
        if self.no_auto_updates {
            UpdateInterval::Never
        } else {
            self.update_interval
        }
    }

    /// Whether a check for updates is due at `now` (Unix seconds): daily or weekly since
    /// the last one. "On game start" and "Never" are not checked on a timer.
    pub fn updates_due(&self, now: u64) -> bool {
        let period = match self.update_interval() {
            UpdateInterval::Daily => 86_400,
            UpdateInterval::Weekly => 7 * 86_400,
            UpdateInterval::OnGameStart | UpdateInterval::Never => return false,
        };
        self.last_update_check
            .is_none_or(|last| now.saturating_sub(last) >= period)
    }

    /// Whether to look for updates right before a game starts.
    pub fn updates_on_launch(&self) -> bool {
        self.update_interval() == UpdateInterval::OnGameStart
    }
}

/// Defaults for games (Settings → Game defaults). `proton` applies at launch to every game
/// whose own Proton is "Automatic"; the rest is copied into a game's profile when it is
/// added (and can be copied into every game with "Apply to all games").
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct GameDefaults {
    /// Proton build name (as in `Profile::proton`). `None` = pick automatically.
    pub proton: Option<String>,
    /// No longer used (see `Profile::gamemode`); read so older files still load.
    #[serde(skip_serializing)]
    pub gamemode: bool,
    pub no_sleep: bool,
    /// Tweak ids switched on for new games (see `tweaks::TWEAKS`).
    pub tweaks: std::collections::BTreeSet<String>,
    pub launch_options: String,
}

impl GameDefaults {
    /// Copies the defaults into a game's profile (its other settings stay).
    pub fn apply_to(&self, profile: &mut Profile) {
        profile.no_sleep = self.no_sleep;
        profile.tweaks.extend(self.tweaks.iter().cloned());
        if profile.launch_options.trim().is_empty() {
            profile.launch_options = self.launch_options.clone();
        }
    }
}

/// Look and feel of Arkor's window.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Appearance {
    pub theme: Theme,
    /// Accent colour as 0xRRGGBB. `None` = Arkor's default violet.
    pub accent: Option<u32>,
    pub grid_size: GridSize,
    /// Short sounds when a game starts or stops, a download finishes, or something fails.
    pub sounds: bool,
    /// How the framed panels and cards look.
    pub glass: Glass,
    /// What is drawn behind the panels.
    pub backdrop: Backdrop,
    /// Base text size in pixels (every size in the window follows it).
    pub font_size: Option<u8>,
    /// Stop the animated backgrounds and other movement.
    pub reduce_motion: bool,
    /// Picture for `Backdrop::Image`.
    pub backdrop_image: Option<PathBuf>,
}

/// What a new install looks like: dark, violet, Crystal panels over the Drift background,
/// with sounds.
impl Default for Appearance {
    fn default() -> Self {
        Self {
            theme: Theme::Dark,
            accent: None,
            grid_size: GridSize::Medium,
            sounds: true,
            glass: Glass::Crystal,
            backdrop: Backdrop::Drift,
            font_size: None,
            reduce_motion: false,
            backdrop_image: None,
        }
    }
}

impl Appearance {
    /// From a little smaller than usual to twice the default (a TV across the room).
    pub const FONT_SIZES: [u8; 10] = [12, 13, 14, 15, 16, 18, 20, 22, 24, 28];

    pub fn font_size(&self) -> u8 {
        self.font_size
            .filter(|s| Self::FONT_SIZES.contains(s))
            .unwrap_or(14)
    }
}

/// Panel and card style (fill, opacity, border, corner radius).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Glass {
    Acrylic,
    #[default]
    Crystal,
    Smoked,
    Soft,
}

impl Glass {
    pub const ALL: [Glass; 4] = [Glass::Acrylic, Glass::Crystal, Glass::Smoked, Glass::Soft];
}

/// Window background behind the panels.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Backdrop {
    /// A glow rising behind the window.
    Nebula,
    Eclipse,
    Pulse,
    Grid,
    /// Animated.
    Aurora,
    /// Animated.
    Tide,
    /// Animated.
    #[default]
    Drift,
    /// Plain background colour.
    Plain,
    /// The user's own picture (`Appearance::backdrop_image`).
    Image,
}

impl Backdrop {
    pub const ALL: [Backdrop; 9] = [
        Backdrop::Nebula,
        Backdrop::Eclipse,
        Backdrop::Pulse,
        Backdrop::Grid,
        Backdrop::Aurora,
        Backdrop::Tide,
        Backdrop::Drift,
        Backdrop::Plain,
        Backdrop::Image,
    ];

    pub fn animated(self) -> bool {
        matches!(self, Backdrop::Aurora | Backdrop::Tide | Backdrop::Drift)
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Theme {
    #[default]
    Dark,
    Light,
    /// Follow the desktop's light / dark setting.
    System,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum GridSize {
    Small,
    #[default]
    Medium,
    Large,
}

impl GridSize {
    pub const ALL: [GridSize; 3] = [GridSize::Small, GridSize::Medium, GridSize::Large];

    /// Cover width in pixels (covers are 2:3).
    pub fn cover_width(self) -> f32 {
        match self {
            GridSize::Small => 110.,
            GridSize::Medium => 150.,
            GridSize::Large => 210.,
        }
    }
}

/// Discord "Playing …" activity while a game runs, through Discord's local IPC socket.
/// Needs a Discord application id (create one at discord.com/developers).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Discord {
    pub enabled: bool,
    pub app_id: String,
}

/// UI language. English is the default; Turkish is the other supported language.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Language {
    #[default]
    En,
    Tr,
}

/// Clips of games: while a game Arkor starts runs, its last moments are kept in memory, and
/// saved to a file (`~/Videos/Arkor/<game>/`) when asked.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Clips {
    pub enabled: bool,
    /// How many seconds a clip holds (`None`: 60).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub seconds: Option<u32>,
    /// The game's sound is left out.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub no_sound: bool,
}

impl Clips {
    pub fn is_default(&self) -> bool {
        *self == Clips::default()
    }

    pub fn seconds(&self) -> u32 {
        self.seconds.unwrap_or(60).clamp(5, 1800)
    }
}

/// When downloads may run.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct DownloadRules {
    /// Not on a metered connection (a phone's hotspot, a mobile line).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub not_metered: bool,
    /// Only between these hours (start, end; 1 and 7 = 01:00 to 07:00; may pass midnight).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hours: Option<(u8, u8)>,
}

impl DownloadRules {
    pub fn is_default(&self) -> bool {
        *self == DownloadRules::default()
    }

    /// Whether `hour` (0–23) is inside the hours downloads may run in.
    pub fn hour_allowed(&self, hour: u8) -> bool {
        match self.hours {
            None => true,
            Some((a, b)) if a == b => true,
            Some((a, b)) if a < b => (a..b).contains(&hour),
            Some((a, b)) => hour >= a || hour < b,
        }
    }
}

/// Emulator settings (see `arkor_launch::emu`).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Emulators {
    /// The emulator each system plays with when a game names none, by system id
    /// (`psx` → `duckstation`, `snes` → `retroarch:snes9x`).
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub defaults: BTreeMap<String, String>,
    /// The folder of the user's BIOS files (`None`: Arkor's own BIOS folder).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bios_dir: Option<PathBuf>,
    /// Emulators started windowed instead of full screen, by emulator id.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub windowed: Vec<String>,
    /// Emulators' own options as set by the user (`retroarch` → `vsync` = `false`), by
    /// emulator id; the manifest's defaults apply to the rest.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub options: BTreeMap<String, BTreeMap<String, String>>,
    /// The version of an emulator Arkor downloaded that games use (`None`: the newest), by
    /// emulator id.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub versions: BTreeMap<String, String>,
    /// ROM folders Arkor keeps reading: new games in them are added, by themselves.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub rom_folders: Vec<PathBuf>,
    /// Games removed from the library that a ROM folder holds (their files), so reading the
    /// folder again does not bring them back.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub removed: Vec<PathBuf>,
    /// Box art for emulator games: libretro's thumbnails (on unless switched off).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub no_covers: bool,
    /// LaunchBox's games database for box art of each game's region (off unless switched
    /// on; it downloads about 100 MB once a week).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub launchbox: bool,
}

impl Emulators {
    pub fn is_default(&self) -> bool {
        *self == Emulators::default()
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct GlobalHud {
    pub enabled: bool,
    pub settings: HudSettings,
}

impl Profile {
    /// Environment variables of the enabled tweaks.
    pub fn tweaks_env(&self) -> Vec<(String, String)> {
        self.tweaks
            .iter()
            .filter_map(|id| crate::tweaks::find(id))
            .flat_map(|t| t.env.iter().map(|(k, v)| (k.to_string(), v.to_string())))
            .collect()
    }

    /// Wrapper commands of the enabled tweaks (e.g. `game-performance`).
    pub fn tweak_wrappers(&self) -> Vec<String> {
        self.tweaks
            .iter()
            .filter_map(|id| crate::tweaks::find(id)?.wrapper)
            .map(String::from)
            .collect()
    }

    pub fn path_for(id: &GameId) -> anyhow::Result<std::path::PathBuf> {
        Ok(paths::profiles_dir()?.join(format!("{}.toml", id.file_stem())))
    }

    /// Loads the profile for `id`, or the default one if it does not exist yet.
    pub fn load(id: &GameId) -> anyhow::Result<Self> {
        Ok(read_toml(&Self::path_for(id)?)?.unwrap_or_default())
    }

    pub fn save(&self, id: &GameId) -> anyhow::Result<()> {
        write_toml(&Self::path_for(id)?, self)?;
        self.lsfg.update_config(&paths::game_config_dir(id)?)
    }

    /// The HUD this game should run with, or `None` for no HUD.
    pub fn effective_hud<'a>(&'a self, global: &'a Global) -> Option<&'a HudSettings> {
        match self.mangohud.mode {
            HudMode::Off => None,
            HudMode::Global => global.mangohud.enabled.then_some(&global.mangohud.settings),
            // Custom without settings yet behaves like the global layout, shown.
            HudMode::Custom => Some(
                self.mangohud
                    .settings
                    .as_ref()
                    .unwrap_or(&global.mangohud.settings),
            ),
        }
    }
}

impl Global {
    pub fn prefixes_dir(&self) -> PathBuf {
        self.prefixes_dir.clone().unwrap_or_else(|| {
            dirs::home_dir()
                .unwrap_or_else(|| PathBuf::from("/tmp"))
                .join("Games/Arkor/Prefixes")
        })
    }

    /// The folder store games are installed in (one subfolder per store).
    pub fn games_dir(&self) -> PathBuf {
        self.games_dir.clone().unwrap_or_else(|| {
            dirs::home_dir()
                .unwrap_or_else(|| PathBuf::from("/tmp"))
                .join("Games/Arkor/Games")
        })
    }

    pub fn path() -> anyhow::Result<std::path::PathBuf> {
        Ok(paths::config_dir()?.join("global.toml"))
    }

    /// Loads global settings. On first run there is no file yet: Arkor adopts the user's
    /// existing setup (MangoHud.conf layout, MANGOHUD=1 in the environment) and saves it,
    /// so nothing changes visually when they start launching through Arkor.
    pub fn load_or_import() -> anyhow::Result<Self> {
        let path = Self::path()?;
        if let Some(global) = read_toml(&path)? {
            return Ok(global);
        }
        let mut global = Self::default();
        global.mangohud.enabled = std::env::var("MANGOHUD").is_ok_and(|v| v == "1");
        if let Some(conf) =
            paths::mangohud_user_config().and_then(|p| std::fs::read_to_string(p).ok())
        {
            global.mangohud.settings = HudSettings::import(&conf);
        }
        global.save()?;
        Ok(global)
    }

    pub fn save(&self) -> anyhow::Result<()> {
        write_toml(&Self::path()?, self)
    }
}

fn read_toml<T: DeserializeOwned>(path: &Path) -> anyhow::Result<Option<T>> {
    match std::fs::read_to_string(path) {
        Ok(text) => toml::from_str(&text)
            .map(Some)
            .with_context(|| format!("invalid {}", path.display())),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e).with_context(|| format!("reading {}", path.display())),
    }
}

/// Writes via temp file + rename so a crash never leaves a half-written file.
pub(crate) fn write_toml<T: Serialize>(path: &Path, value: &T) -> anyhow::Result<()> {
    let dir = path.parent().context("path has no parent")?;
    std::fs::create_dir_all(dir)?;
    let tmp = path.with_extension("toml.tmp");
    std::fs::write(&tmp, toml::to_string_pretty(value)?)?;
    std::fs::rename(&tmp, path).with_context(|| format!("writing {}", path.display()))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_runtime_is_automatic_unless_chosen() {
        let mut p = Profile::default();
        assert_eq!(p.runtime(), None);
        p.linux_runtime = Some(String::new());
        assert_eq!(p.runtime(), None);
        // What was chosen in earlier versions stays.
        for r in ["umu-sniper", NO_RUNTIME, DEFAULT_RUNTIME] {
            p.linux_runtime = Some(r.into());
            assert_eq!(p.runtime(), Some(r));
        }
    }

    #[test]
    fn a_sandbox_without_folders_is_saved_as_before() {
        let mut p = Profile::default();
        p.sandbox.enabled = true;
        let text = toml::to_string(&p).unwrap();
        assert!(!text.contains("folders"), "{text}");
        p.sandbox.folders.push(SharedFolder {
            path: "/games/x".into(),
            write: false,
        });
        let back: Profile = toml::from_str(&toml::to_string(&p).unwrap()).unwrap();
        assert_eq!(back.sandbox, p.sandbox);
    }

    #[test]
    fn update_interval_timing() {
        let mut g = Global::default();
        assert!(g.updates_due(1_000_000), "never checked: due");
        g.last_update_check = Some(1_000_000);
        assert!(!g.updates_due(1_000_000 + 3_600));
        assert!(g.updates_due(1_000_000 + 86_400));
        g.update_interval = UpdateInterval::Weekly;
        assert!(!g.updates_due(1_000_000 + 86_400));
        g.update_interval = UpdateInterval::OnGameStart;
        assert!(!g.updates_due(9_999_999) && g.updates_on_launch());
        g.update_interval = UpdateInterval::Daily;
        g.no_auto_updates = true;
        assert_eq!(g.update_interval(), UpdateInterval::Never);
        assert!(!g.updates_due(9_999_999) && !g.updates_on_launch());
    }

    #[test]
    fn old_lsfg_default_reads_as_off() {
        // "default" (leave it to lsfg-vk's own config) is gone: Arkor manages lsfg-vk.
        let p: Profile = toml::from_str("[lsfg]\nmode = \"default\"\n").unwrap();
        assert_eq!(p.lsfg.mode, LsfgMode::Off);
        assert_eq!(Profile::default().lsfg.mode, LsfgMode::Off);
    }

    use super::*;
    use crate::mangohud::Metric;

    #[test]
    fn defaults_fill_a_new_profile_without_losing_its_own_settings() {
        let defaults = GameDefaults {
            proton: Some("Proton-CachyOS Latest".into()),
            gamemode: true,
            no_sleep: true,
            tweaks: ["wayland".to_string()].into(),
            launch_options: "%command% -dx12".into(),
        };
        let mut fresh = Profile::default();
        defaults.apply_to(&mut fresh);
        assert!(fresh.no_sleep);
        assert!(!fresh.gamemode, "GameMode is no longer used");
        assert!(fresh.tweaks.contains("wayland"));
        assert_eq!(fresh.launch_options, "%command% -dx12");
        // The Proton default applies at launch, not by writing it into the game.
        assert_eq!(fresh.proton, None);

        let mut own = Profile {
            launch_options: "VAR=1 %command%".into(),
            tweaks: ["hdr".to_string()].into(),
            ..Default::default()
        };
        defaults.apply_to(&mut own);
        assert_eq!(own.launch_options, "VAR=1 %command%");
        assert!(own.tweaks.contains("hdr") && own.tweaks.contains("wayland"));
    }

    #[test]
    fn parses_partial_profile() {
        let p: Profile = toml::from_str(
            r#"
            gamemode = true
            [env]
            PROTON_ENABLE_WAYLAND = "1"
            [mangohud]
            mode = "custom"
            settings = { metrics = ["fps"], fps_limit = 144 }
            "#,
        )
        .unwrap();
        // An old file with `gamemode` still loads; it is not written back.
        assert!(!toml::to_string(&p).unwrap().contains("gamemode"));
        assert_eq!(p.env["PROTON_ENABLE_WAYLAND"], "1");
        let hud = p.mangohud.settings.as_ref().unwrap();
        assert_eq!(hud.metrics, [Metric::Fps].into());
        assert_eq!(hud.font_size, 24, "missing fields take defaults");
    }

    #[test]
    fn launch_options_split() {
        let (env, before, after) = parse_launch_options(
            r#"DXVK_ASYNC=1 PROTON_LOG="1 2" strace -f %command% -dx12 'a b'"#,
        );
        assert_eq!(
            env,
            [
                ("DXVK_ASYNC".into(), "1".into()),
                ("PROTON_LOG".into(), "1 2".into())
            ]
        );
        assert_eq!(before, ["strace", "-f"]);
        assert_eq!(after, ["-dx12", "a b"]);
        let (env, before, after) = parse_launch_options("gamemoderun FOO=1");
        assert!(env.is_empty() && after.is_empty());
        assert_eq!(
            before,
            ["gamemoderun", "FOO=1"],
            "KEY=VALUE after a command word is an argument"
        );
        assert_eq!(shell_words(r#"a\ b "c\"d" ''"#), ["a b", "c\"d", ""]);
    }

    #[test]
    fn lsfg_config_targets_game_process() {
        let mut l = Lsfg {
            mode: LsfgMode::On,
            multiplier: 3,
            flow_scale: 75,
            processes: vec!["FarCry6.exe".into(), " ".into()],
            ..Lsfg::default()
        };
        let text = l
            .render_config(Some(Path::new("/ls/Lossless.dll")));
        let parsed: toml::Table = toml::from_str(&text).unwrap();
        assert_eq!(parsed["version"].as_integer(), Some(2));
        assert_eq!(parsed["global"]["dll"].as_str(), Some("/ls/Lossless.dll"));
        let profile = &parsed["profile"].as_array().unwrap()[0];
        let active: Vec<_> = profile["active_in"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_str().unwrap())
            .collect();
        assert_eq!(active, ["FarCry6.exe", "farcry6.exe"]);
        assert_eq!(profile["multiplier"].as_integer(), Some(3));
        assert_eq!(profile["flow_scale"].as_float(), Some(0.75));
        l.processes.clear();
        assert!(!l.names_processes() && !l.render_config(None).contains("active_in"));
    }

    #[test]
    fn a_running_game_gets_new_lsfg_settings() {
        let tmp = tempfile::tempdir().unwrap();
        let path = Lsfg::config_path(tmp.path());
        let mut l = Lsfg {
            mode: LsfgMode::On,
            ..Lsfg::default()
        };
        l.update_config(tmp.path()).unwrap();
        assert!(!path.exists(), "a game never started with it gets no file");
        std::fs::write(&path, l.render_config(Some(Path::new("/ls/lsfg-vk.dll")))).unwrap();
        let read = || -> toml::Table {
            toml::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap()
        };
        l.multiplier = 4;
        l.update_config(tmp.path()).unwrap();
        assert_eq!(read()["profile"][0]["multiplier"].as_integer(), Some(4));
        assert_eq!(read()["global"]["dll"].as_str(), Some("/ls/lsfg-vk.dll"));
        l.mode = LsfgMode::Off;
        l.update_config(tmp.path()).unwrap();
        assert_eq!(read()["profile"][0]["multiplier"].as_integer(), Some(1));
    }

    #[test]
    fn gamescope_args_and_tweaks() {
        let g = Gamescope {
            width: Some(2560),
            height: Some(1440),
            game_width: Some(1920),
            game_height: Some(1080),
            fullscreen: true,
            filter: Some("fsr".into()),
            args: vec!["--expose-wayland".into()],
            ..Default::default()
        };
        assert_eq!(
            g.to_args().join(" "),
            "-W 2560 -H 1440 -w 1920 -h 1080 -f -F fsr --expose-wayland"
        );
        let mut p = Profile::default();
        p.tweaks.insert("hdr".into());
        p.tweaks.insert("game_performance".into());
        p.tweaks.insert("unknown".into());
        assert!(p.tweaks_env().contains(&("DXVK_HDR".into(), "1".into())));
        assert_eq!(p.tweak_wrappers(), ["game-performance"]);
    }

    #[test]
    fn rejects_typos() {
        assert!(toml::from_str::<Profile>("gamemod = true").is_err());
    }

    #[test]
    fn effective_hud_resolution() {
        let mut global = Global::default();
        let mut p = Profile::default();
        assert!(p.effective_hud(&global).is_none(), "global disabled");
        global.mangohud.enabled = true;
        assert_eq!(p.effective_hud(&global), Some(&global.mangohud.settings));

        p.mangohud.mode = HudMode::Off;
        assert!(p.effective_hud(&global).is_none());

        global.mangohud.enabled = false;
        p.mangohud.mode = HudMode::Custom;
        let own = HudSettings {
            fps_limit: 60,
            ..Default::default()
        };
        p.mangohud.settings = Some(own.clone());
        assert_eq!(
            p.effective_hud(&global),
            Some(&own),
            "custom ignores global switch"
        );
    }
}

#[cfg(test)]
mod appearance_default_tests {
    use super::*;

    #[test]
    fn new_installs_look_like_this() {
        let g: Global = toml::from_str("").unwrap();
        let a = g.appearance;
        assert_eq!(
            (a.theme, a.glass, a.backdrop, a.grid_size),
            (
                Theme::Dark,
                Glass::Crystal,
                Backdrop::Drift,
                GridSize::Medium
            )
        );
        assert!(a.sounds && a.accent.is_none() && !a.reduce_motion);
    }
}

#[cfg(test)]
mod download_rules_tests {
    use super::DownloadRules;

    #[test]
    fn hours_may_pass_midnight() {
        let r = |a, b| DownloadRules {
            hours: Some((a, b)),
            ..Default::default()
        };
        assert!(DownloadRules::default().hour_allowed(15));
        assert!(r(1, 7).hour_allowed(3) && !r(1, 7).hour_allowed(7));
        assert!(r(22, 8).hour_allowed(23) && r(22, 8).hour_allowed(2));
        assert!(!r(22, 8).hour_allowed(12));
    }
}

/// The sandbox a game can run in (see `arkor_launch::sandbox`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Sandbox {
    pub enabled: bool,
    /// Let it use the network anyway (online games).
    pub network: bool,
    /// Folders it sees besides its own.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub folders: Vec<SharedFolder>,
}

/// A folder of the user's that a sandboxed game sees.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct SharedFolder {
    /// Without links in it (see `arkor_launch::sandbox::shareable`).
    pub path: std::path::PathBuf,
    /// It may change what is in there, too.
    pub write: bool,
}

impl Sandbox {
    fn is_off(&self) -> bool {
        *self == Sandbox::default()
    }
}

/// A launch preset: the settings of a game saved under a name, to give other games the same
/// (`~/.config/arkor/presets/<name>.toml`). What only fits the game it came from (its umu id,
/// its Steam settings, cloud saves, a second program, the processes frame generation
/// follows) is not taken over.
pub mod presets {
    use super::Profile;
    use anyhow::Context;
    use std::path::PathBuf;

    fn dir() -> anyhow::Result<PathBuf> {
        Ok(crate::paths::config_dir()?.join("presets"))
    }

    fn file_name(name: &str) -> String {
        let safe: String = name
            .trim()
            .chars()
            .map(|c| {
                if c.is_alphanumeric() || c == ' ' || c == '-' {
                    c
                } else {
                    '_'
                }
            })
            .collect();
        format!("{}.toml", safe.trim())
    }

    /// Every preset as (name, settings), by name.
    pub fn list() -> Vec<(String, Profile)> {
        let Ok(rd) = dir().and_then(|d| Ok(std::fs::read_dir(d)?)) else {
            return Vec::new();
        };
        let mut out: Vec<(String, Profile)> = rd
            .flatten()
            .filter(|e| e.path().extension().is_some_and(|x| x == "toml"))
            .filter_map(|e| {
                let name = e.path().file_stem()?.to_string_lossy().into_owned();
                let text = std::fs::read_to_string(e.path()).ok()?;
                Some((name, toml::from_str(&text).ok()?))
            })
            .collect();
        out.sort_by_key(|(n, _)| n.to_lowercase());
        out
    }

    /// Saves `profile`'s settings as the preset `name` (replacing one of that name).
    pub fn save(name: &str, profile: &Profile) -> anyhow::Result<()> {
        anyhow::ensure!(!name.trim().is_empty(), "a preset needs a name");
        let mut p = profile.clone();
        p.forget_game();
        let path = dir()?.join(file_name(name));
        super::write_toml(&path, &p).with_context(|| format!("saving {}", path.display()))
    }

    pub fn remove(name: &str) -> anyhow::Result<()> {
        std::fs::remove_file(dir()?.join(file_name(name)))?;
        Ok(())
    }
}

impl Profile {
    /// Leaves out what belongs to one game only.
    fn forget_game(&mut self) {
        self.umu_id = None;
        self.steam = SteamSettings::default();
        self.cloud_saves = None;
        self.extra_app = ExtraApp::default();
        self.lsfg.processes.clear();
    }

    /// Takes a preset's settings; what belongs to this game only stays.
    pub fn apply_preset(&mut self, preset: &Profile) {
        let keep = self.clone();
        *self = preset.clone();
        self.umu_id = keep.umu_id;
        self.steam = keep.steam;
        self.cloud_saves = keep.cloud_saves;
        self.extra_app = keep.extra_app;
        self.lsfg.processes = keep.lsfg.processes;
    }
}

#[cfg(test)]
mod preset_tests {
    use super::*;

    #[test]
    fn a_preset_keeps_what_belongs_to_the_game() {
        let mut from = Profile {
            launch_options: "-dx11".into(),
            umu_id: Some("umu-1".into()),
            no_sleep: true,
            ..Default::default()
        };
        from.tweaks.insert("hdr".into());
        let mut p = from.clone();
        p.forget_game();
        assert!(p.umu_id.is_none() && p.tweaks.contains("hdr"));
        let mut other = Profile {
            umu_id: Some("umu-2".into()),
            proton_log: true,
            ..Default::default()
        };
        other.apply_preset(&p);
        assert_eq!(other.umu_id.as_deref(), Some("umu-2"));
        assert_eq!(other.launch_options, "-dx11");
        assert!(other.no_sleep && !other.proton_log);
    }
}

fn is_zero(n: &u32) -> bool {
    *n == 0
}

/// How console mode looks: its layout, covers, corners, focus colour and hint bar. Saved in
/// the settings, and as a `.arkor-theme.json` file to share.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ConsoleTheme {
    pub name: String,
    /// The home's layout: `shelves` (a rail of covers over the game it rests on), `cinema`
    /// (the game's picture first, the rail at the bottom), `compact` (shelves of small
    /// covers), `grid` (every game in a grid), `spotlight` (a large card beside a grid),
    /// `minimal` (a grid on a plain room).
    pub layout: String,
    /// Cover size, in percent of the usual.
    pub cover_scale: u32,
    /// Corner radius of covers and lines, in points at 1080p.
    pub corners: u32,
    /// The colour of what is focused (`None` = Arkor's accent).
    pub focus: Option<u32>,
    /// The bar of button hints at the bottom.
    pub hints: bool,
}

impl Default for ConsoleTheme {
    fn default() -> Self {
        Self {
            name: "Classic".into(),
            layout: "shelves".into(),
            cover_scale: 100,
            corners: 14,
            focus: None,
            hints: true,
        }
    }
}

impl ConsoleTheme {
    /// The home's layouts.
    pub const LAYOUTS: [&str; 6] = [
        "shelves",
        "cinema",
        "compact",
        "grid",
        "spotlight",
        "minimal",
    ];

    /// The layout the home uses (themes saved before Cinema and Minimal had their own
    /// layouts are known by their names).
    pub fn home_layout(&self) -> &str {
        match (self.name.as_str(), self.layout.as_str()) {
            ("Cinema", "shelves") => "cinema",
            ("Minimal", "grid") => "minimal",
            (_, l) if Self::LAYOUTS.contains(&l) => l,
            _ => "shelves",
        }
    }

    /// The themes Arkor comes with.
    pub fn builtin() -> Vec<ConsoleTheme> {
        let t = |name: &str, layout: &str, cover_scale, corners, focus, hints| ConsoleTheme {
            name: name.into(),
            layout: layout.into(),
            cover_scale,
            corners,
            focus,
            hints,
        };
        vec![
            ConsoleTheme::default(),
            t("Big covers", "shelves", 135, 18, None, true),
            t("Compact", "compact", 75, 10, None, true),
            t("Grid", "grid", 100, 14, None, true),
            t("Spotlight", "spotlight", 100, 22, Some(0xF5B942), true),
            t("Cinema", "cinema", 115, 8, Some(0xE8E8E8), false),
            t("Minimal", "minimal", 90, 0, Some(0xFFFFFF), false),
        ]
    }

    /// Writes the theme as a file to share.
    pub fn export(&self, path: &Path) -> anyhow::Result<()> {
        std::fs::write(path, serde_json::to_string_pretty(self)?)?;
        Ok(())
    }

    /// Reads a theme file (values out of range are brought back in).
    pub fn import(path: &Path) -> anyhow::Result<ConsoleTheme> {
        let mut t: ConsoleTheme = serde_json::from_str(&std::fs::read_to_string(path)?)
            .map_err(|e| anyhow::anyhow!("not an Arkor theme: {e}"))?;
        t.cover_scale = t.cover_scale.clamp(50, 200);
        t.corners = t.corners.min(40);
        if !Self::LAYOUTS.contains(&t.layout.as_str()) {
            t.layout = "shelves".into();
        }
        if t.name.trim().is_empty() {
            t.name = "Imported".into();
        }
        Ok(t)
    }
}

#[cfg(test)]
mod theme_tests {
    use super::*;

    #[test]
    fn themes_go_out_and_come_back() {
        let tmp = tempfile::tempdir().unwrap();
        let f = tmp.path().join("t.arkor-theme.json");
        let mut t = ConsoleTheme::builtin()[4].clone();
        t.cover_scale = 999;
        t.export(&f).unwrap();
        let back = ConsoleTheme::import(&f).unwrap();
        assert_eq!(back.name, "Spotlight");
        assert_eq!(back.cover_scale, 200, "kept in range");
        std::fs::write(&f, "{}").unwrap();
        assert_eq!(ConsoleTheme::import(&f).unwrap().layout, "shelves");
        std::fs::write(&f, "nope").unwrap();
        assert!(ConsoleTheme::import(&f).is_err());
    }

    #[test]
    fn every_theme_has_its_own_home() {
        let homes: Vec<String> = ConsoleTheme::builtin()
            .iter()
            .map(|t| t.home_layout().to_string())
            .collect();
        assert_eq!(
            homes,
            [
                "shelves",
                "shelves",
                "compact",
                "grid",
                "spotlight",
                "cinema",
                "minimal"
            ]
        );
        // Saved before Cinema and Minimal had their own layouts.
        let mut old = ConsoleTheme::builtin()[5].clone();
        old.layout = "shelves".into();
        assert_eq!(old.home_layout(), "cinema");
    }
}

/// Where the computers meet to sync (see `crate::sync`): a folder they share (Syncthing,
/// Dropbox, a network drive, the other side of a dual boot), or an rclone remote.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct SyncSettings {
    pub folder: Option<PathBuf>,
    /// `name:path` of a remote set up with `rclone config`.
    pub rclone: Option<String>,
}

impl SyncSettings {
    fn is_off(&self) -> bool {
        self.folder.is_none() && self.rclone.is_none()
    }

    pub fn is_on(&self) -> bool {
        !self.is_off()
    }
}

/// The PIN of hidden games: a privacy screen (hidden games stay out of the lists until it
/// is typed), kept as a salted hash.
pub mod pin {
    use sha2::{Digest, Sha256};

    fn hash(salt: &str, pin: &str) -> String {
        let mut h = Sha256::new();
        h.update(salt.as_bytes());
        h.update(b":");
        h.update(pin.trim().as_bytes());
        format!("{:x}", h.finalize())
    }

    /// What to keep for `pin` (digits, at least four).
    pub fn make(pin: &str) -> anyhow::Result<String> {
        let pin = pin.trim();
        anyhow::ensure!(
            pin.len() >= 4 && pin.chars().all(|c| c.is_ascii_digit()),
            "a PIN is at least four digits"
        );
        let salt = format!(
            "{:x}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
                ^ u128::from(std::process::id())
        );
        Ok(format!("{salt}:{}", hash(&salt, pin)))
    }

    /// Whether `pin` is the one `kept` was made from.
    pub fn check(kept: &str, pin: &str) -> bool {
        kept.split_once(':')
            .is_some_and(|(salt, h)| hash(salt, pin) == h)
    }

    #[cfg(test)]
    mod tests {
        #[test]
        fn checks_the_pin() {
            let kept = super::make("2468").unwrap();
            assert!(super::check(&kept, "2468"));
            assert!(super::check(&kept, " 2468 "));
            assert!(!super::check(&kept, "1357"));
            assert!(!kept.contains("2468"));
            assert!(super::make("12").is_err() && super::make("abcd").is_err());
        }
    }
}

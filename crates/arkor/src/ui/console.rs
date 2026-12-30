//! Console mode: the whole of Arkor with a gamepad, for the couch. Everything on a screen is
//! rows of items; the focus moves over them, and choosing an item does its action. Keyboard
//! and mouse work, too. How it looks is in `console_view`, gamepads are in `gamepad`.

mod actions;
mod game_rows;
mod home;
mod input;
mod overlay_rows;
mod pictures;
mod play;
mod screens;
mod store_rows;

use std::collections::HashMap;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use arkor_core::library::{GameKind, LibraryGame};
use arkor_launch::downloads::{self, State};
use arkor_launch::progress;
use arkor_launch::shops::{self, Shop};
use arkor_launch::{steam_api, steam_control, steam_downloads};
use gpui::{Context, KeyBinding, Window, actions};

use super::console_sound::Cue;
use super::console_steam::SteamPage;
use super::console_tools::{AfterDisk, NeedsPassword};
pub(super) use super::gamepad::Nav;
use super::{Library, Selection, cover_art, shops_page};

actions!(
    console,
    [
        ToggleConsole,
        NavUp,
        NavDown,
        NavLeft,
        NavRight,
        NavAccept,
        NavBack,
        NavExtra,
        NavSearch,
        NavPrevTab,
        NavNextTab,
        NavPageUp,
        NavPageDown,
        NavMenu
    ]
);

pub(super) const CONTEXT: &str = "Console";

pub fn bind_keys(cx: &mut gpui::App) {
    let c = Some(CONTEXT);
    cx.bind_keys([
        KeyBinding::new("f11", ToggleConsole, None),
        KeyBinding::new("up", NavUp, c),
        KeyBinding::new("down", NavDown, c),
        KeyBinding::new("left", NavLeft, c),
        KeyBinding::new("right", NavRight, c),
        KeyBinding::new("enter", NavAccept, c),
        KeyBinding::new("escape", NavBack, c),
        KeyBinding::new("tab", NavNextTab, c),
        KeyBinding::new("shift-tab", NavPrevTab, c),
        KeyBinding::new("pageup", NavPageUp, c),
        KeyBinding::new("pagedown", NavPageDown, c),
        KeyBinding::new("delete", NavExtra, c),
        KeyBinding::new("ctrl-f", NavSearch, c),
        KeyBinding::new("f10", NavMenu, c),
    ]);
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(super) enum Screen {
    Home,
    Library,
    Stores,
    Downloads,
    Settings,
    /// A library game, by its id.
    Game(String),
    /// A store game.
    ShopGame(Shop, String),
    /// A library game's settings: their categories.
    GameSettings(String),
    /// One category of a game's settings.
    GameCat(String, super::console_settings::GameCat),
    /// One category of Arkor's settings.
    SettingsCat(super::console_settings::AppCat),
    /// What Steam has about a game.
    Steam(u32, SteamPage),
    /// A library game's saves.
    Saves(String),
    /// A library game's mods.
    Mods(String),
    /// Why a library game did not start.
    Trouble(String),
    /// The quick menu over a running game.
    Quick(String),
    /// Trying a gamepad's buttons.
    PadTest,
    /// Adding games: found ones, from a prefix, a program, a launcher.
    AddGames,
    /// Choosing a game's cover.
    Covers(String),
}

impl Screen {
    /// The sections in the top bar. Settings opens from the gear beside the search.
    pub(super) const TABS: [Screen; 4] = [
        Screen::Home,
        Screen::Library,
        Screen::Stores,
        Screen::Downloads,
    ];
}

/// Which games the library screen shows.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub(super) enum Filter {
    #[default]
    All,
    Recent,
    Category(String),
    Favorites,
    Hidden,
}

/// A switch or choice on the settings or a game's screen.
#[derive(Debug, Clone, PartialEq)]
pub(super) enum Opt {
    /// One of the quick switches of the game page.
    Quick(usize),
    Language,
    Theme,
    /// Console mode's theme (layout, covers, corners, focus colour, hints).
    ConsoleTheme,
    Accent,
    InstallProton,
    InstallMenu,
    InstallDesktop,
    Tray,
    Updates,
    DefaultProton,
    Motion,
    Sounds,
    /// Steam's downloads are controlled through its developer port.
    SteamControl,
    /// Steam without its client.
    SteamFree,
    /// The pad's middle button brings Steam forward.
    GuideSteam,
    /// The computer's own settings (see `console_system`).
    Wifi,
    Bluetooth,
    Volume,
    Muted,
    SoundOutput,
    DisplayMode(String),
    DisplayScale(String),
    Hdr(String),
    Vrr(String),
    Primary(String),
    PowerProfile,
    /// The quick menu's: the game's performance overlay, and its frame limit.
    HudShown,
    FpsLimit,
    /// The quick menu's: the computer stays awake while this game runs.
    KeepAwake,
    /// Whose button marks are shown.
    PadGlyphs,
    /// The screen darkens, the computer sleeps, after so many minutes without input.
    DimAfter,
    SleepAfter,
    /// Steam's library folder a game is installed in.
    SteamFolder,
    /// Console mode's own sounds, and its start-up animation.
    ConsoleVolume,
    ConsoleIntro,
    StartHere,
    Autostart,
    /// Games started from console mode full screen in gamescope.
    FullScreen,
    /// Saves follow the stores' clouds.
    CloudSaves,
    /// Clips of games: on, how long, with sound.
    Clips,
    ClipLength,
    ClipSound,
    GlobalHud,
    /// One of a game's settings.
    Game(super::console_settings::GameOpt),
}

#[derive(Debug, Clone, PartialEq)]
pub(super) enum Act {
    Screen(Screen),
    Play(String),
    Stop(String),
    Filter(Filter),
    ShopTab(Option<Shop>),
    OnlyInstalled,
    Search,
    ClearSearch,
    Login(Shop),
    /// What the login window's message offers.
    LoginAgain,
    LoginBrowser,
    LoginInstall,
    LoginClose,
    SeeDownloads,
    /// Steam updates the game; it is not started afterwards.
    DoNotStart,
    /// A download Steam has not begun or paused.
    SteamDownload(u32),
    /// What Steam began to install is called off; what it paused goes on.
    CallOff(u32),
    SteamGoOn(u32),
    SteamPause(u32),
    /// Its place in Steam's queue.
    SteamPlace(u32, usize),
    /// A game to another of Steam's folders: where to, done, stopped.
    SteamMoveAsk(u32),
    SteamMove(u32, i32),
    SteamMoveMenu,
    SteamMoveCancel,
    /// What a launch asked is answered, or the launch is called off.
    SteamAnswer(u32, String),
    SteamCancelAction(u32),
    /// The licence a launch, an installation waits for.
    SteamLicence(u32),
    Licence(bool),
    ShowSteamWindow,
    /// A game's saves: follow the cloud, now, the question, its answer (this computer's?),
    /// its answer for later.
    SavesToggle,
    SavesSync,
    SavesAsk,
    SavesKeep(String, bool),
    SavesLater(String),
    /// Copies of them.
    SavesCopy,
    SavesAskRestore(String),
    SavesRestore(String),
    /// Copies of any game's saves (Ludusavi): one now; after playing on or off.
    SavesBackup,
    SavesBackupsToggle,
    /// A game's mods: get Amethyst, read them again, use mods for the game, switch one,
    /// its menu (X), move it, the question before removing it and its answer, the Nexus
    /// Mods account, the update check, a FOMOD option picked (step, group, option) and the
    /// answer to the installer (install or not).
    ModsGet,
    ModsReload,
    ModsLink,
    ModsToggle(String),
    /// Mods in the game folder only while the game runs: on or off.
    ModsWhilePlaying,
    ModsMenu(String),
    ModsMove(String, bool),
    ModsAskRemove(String),
    ModsRemove(String),
    ModsSignIn,
    ModsSignOut,
    ModsUpdates,
    ModsPick(String, String, String),
    ModsAnswer(bool),
    /// Arkor's mod browser at a page; the game's mod loader fetched.
    ModsBrowse(String),
    ModsGetLoader,
    /// Networks and Bluetooth devices: look for them, and one of them; a screen setting is kept.
    WifiScan,
    WifiNet(String),
    WifiConnect(String),
    WifiDisconnect(String),
    WifiForget(String),
    BtScan,
    BtDevice(String),
    BtPair(String),
    BtConnect(String),
    BtDisconnect(String),
    BtForget(String),
    DisplayKeep,
    /// The quick menu: back to the game, to Arkor, a screenshot.
    QuickBack,
    QuickHome,
    QuickShot,
    /// Saves a clip of the game.
    QuickClip,
    /// The library: adding games, and a game's own things.
    AddScan,
    AddFound(usize),
    /// A ROM folder found on the computer: its games go into the library.
    EmuAddSuggested(usize),
    /// Opens an emulator on its own (to set its controls up).
    EmuOpen(String),
    AddCandidate(usize),
    AddFile(PathBuf),
    /// Whether games added from a file run in the sandbox.
    AddSandbox,
    AddLauncher(&'static str),
    EditGame(String),
    /// A game's other things (its "…" button): arranging it, Proton, Steam's pages, removing.
    GameMore(String),
    Favorite(String),
    HideGame(String),
    PickCategory(String),
    AskRemoveGame(String),
    RemoveGame(String),
    SetCover(usize),
    AutoCover(String),
    SortLibrary,
    /// Why a game did not start: one of a problem's fixes, the log, the settings as before.
    Fix(usize, usize),
    TroubleLog,
    TroubleUndo,
    /// Keep where the game was tried.
    TroubleKeep,
    SteamDlc(u32, u32, bool),
    WorkshopMenu(u32, String),
    SteamWorkshop(u32, String, bool),
    AskUnsubscribe(u32, String, String),
    Unsubscribe(u32, String),
    ShotMenu(usize),
    ShotShow(PathBuf),
    AskShotDelete(usize),
    ShotDelete(usize),
    /// Steam is controlled through its developer port from now on, or no longer.
    SteamControl(bool),
    /// Before Steam's other downloads.
    SteamFirst(u32),
    /// What can be done with a download of the queue, and its place in it.
    DownloadMenu(String),
    MoveDownload(String, bool),
    FirstDownload(String),
    /// Arkor's own update: look, ask, install.
    CheckArkor,
    /// What is new in it.
    ArkorNotes,
    AskArkor,
    UpdateArkor,
    ShowSteam,
    Shift,
    Symbols,
    Queue(String),
    ToolMenu(String),
    AskRemoveTool(String),
    RemoveTool(String),
    CheckUpdates,
    /// One of the Downloads screen's tabs: what downloads, updates, what is installed.
    DlView(usize),
    UpdateAll,
    ProtonVariant(usize),
    InstallRelease(String),
    InstallTools(Vec<String>),
    Mount(String),
    /// A mounted disk: what can be done with it.
    DiskMenu(String),
    Unmount(String),
    /// The games folder is chosen from here on.
    FolderAt(PathBuf),

    Folder(FolderFor),
    FolderOpen(PathBuf),
    FolderUp,
    FolderPick,
    InstallAnyway,
    Logout(Shop),
    Opt(Opt),
    /// Pick this value of an option (in the picker).
    Pick(Opt, String),
    Platform(bool),
    GameLanguage,
    PickLanguage(String),
    Dlc(String),
    Install,
    AskUninstall(Shop, String),
    Uninstall(Shop, String),
    Repair(Shop, String),
    Update(Shop, String),
    ShopPlay(Shop, String),
    /// A queued download: pause, go on or try again.
    Download(String),
    CancelDownload(String),
    Desktop,
    /// The game's page in the desktop interface.
    DesktopPage(String),
    AskQuit,
    Quit,
    AskPower(Power),
    Power(Power),
    Close,
    /// Keys of the on-screen keyboard.
    Key(char),
    Backspace,
    Done,
    /// Something to read, not to choose.
    Nothing,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum Power {
    Suspend,
    Restart,
    Off,
}

impl Power {
    fn verb(self) -> &'static str {
        match self {
            Power::Suspend => "suspend",
            Power::Restart => "reboot",
            Power::Off => "poweroff",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub(super) enum Art {
    Game(String),
    Shop(Shop, String),
    /// A picture on the computer, and whether it is a wide one.
    File(PathBuf, bool),
}

/// How an item is drawn.
#[derive(Debug, Clone, PartialEq)]
pub(super) enum Look {
    Cover(Art),
    /// A rounded button; `on` is the chosen one of its row.
    Pill {
        icon: &'static str,
        on: bool,
        main: bool,
    },
    /// A line across the screen with its value at the end.
    Line {
        icon: &'static str,
        value: Value,
        art: Option<Art>,
    },
    /// A key of the keyboard (and how many it is wide).
    Key(f32),
}

#[derive(Debug, Clone, PartialEq)]
pub(super) enum Value {
    None,
    Switch(bool),
    Text(String),
    /// One of several: left and right turn it.
    Choice(String),
}

#[derive(Debug, Clone, PartialEq)]
pub(super) struct Item {
    pub(super) act: Act,
    pub(super) label: String,
    pub(super) sub: String,
    pub(super) look: Look,
    pub(super) progress: Option<f32>,
    /// Running or installed: a small mark on the cover.
    pub(super) mark: Option<&'static str>,
    /// A word on the cover's corner ("In queue").
    pub(super) tag: Option<&'static str>,
}

impl Item {
    pub(super) fn pill(act: Act, icon: &'static str, label: impl Into<String>, on: bool) -> Self {
        Item {
            act,
            label: label.into(),
            sub: String::new(),
            look: Look::Pill {
                icon,
                on,
                main: false,
            },
            progress: None,
            mark: None,
            tag: None,
        }
    }

    pub(super) fn main(act: Act, icon: &'static str, label: impl Into<String>) -> Self {
        let mut i = Item::pill(act, icon, label, false);
        i.look = Look::Pill {
            icon,
            on: false,
            main: true,
        };
        i
    }

    pub(super) fn line(
        act: Act,
        icon: &'static str,
        label: impl Into<String>,
        value: Value,
    ) -> Self {
        Item {
            act,
            label: label.into(),
            sub: String::new(),
            look: Look::Line {
                icon,
                value,
                art: None,
            },
            progress: None,
            mark: None,
            tag: None,
        }
    }

    fn key(act: Act, label: impl Into<String>, wide: f32) -> Self {
        Item {
            act,
            label: label.into(),
            sub: String::new(),
            look: Look::Key(wide),
            progress: None,
            mark: None,
            tag: None,
        }
    }
}

/// How the home is laid out (see `ConsoleTheme::layout`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum HomeStyle {
    Rail,
    Cinema,
    Compact,
    Grid,
    Spotlight,
    Minimal,
}

/// How a row is laid out.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Kind {
    /// Covers that scroll sideways.
    Shelf,
    /// One line of a grid of covers.
    Grid,
    Pills,
    Line,
    Keys,
}

#[derive(Debug, Clone, PartialEq)]
pub(super) struct Row {
    pub(super) title: Option<String>,
    pub(super) kind: Kind,
    pub(super) items: Vec<Item>,
}

impl Row {
    pub(super) fn new(kind: Kind, items: Vec<Item>) -> Self {
        Row {
            title: None,
            kind,
            items,
        }
    }

    pub(super) fn titled(title: impl Into<String>, kind: Kind, items: Vec<Item>) -> Self {
        Row {
            title: Some(title.into()),
            kind,
            items,
        }
    }
}

#[derive(Debug, Clone, Default)]
pub(super) struct Focus {
    pub(super) row: usize,
    /// Where each row was left.
    cols: HashMap<usize, usize>,
    /// Eased scroll positions: the screen's, and each shelf's.
    pub(super) scroll: f32,
    pub(super) shelves: HashMap<usize, f32>,
}

impl Focus {
    pub(super) fn col(&self) -> usize {
        self.cols.get(&self.row).copied().unwrap_or(0)
    }

    /// Where the focus is, or was left, in another row.
    pub(super) fn col_of(&self, row: usize) -> usize {
        self.cols.get(&row).copied().unwrap_or(0)
    }

    /// Keeps the focus on something that exists.
    fn clamp(&mut self, rows: &[Row]) {
        self.row = self.row.min(rows.len().saturating_sub(1));
        if let Some(r) = rows.get(self.row) {
            let col = self.col().min(r.items.len().saturating_sub(1));
            self.cols.insert(self.row, col);
        }
    }

    pub(super) fn set(&mut self, row: usize, col: usize) {
        self.row = row;
        self.cols.insert(row, col);
    }

    /// Moves; `true` when the focus is elsewhere now.
    pub(super) fn step(&mut self, rows: &[Row], dx: i32, dy: i32) -> bool {
        self.clamp(rows);
        let Some(here) = rows.get(self.row) else {
            return false;
        };
        let before = (self.row, self.col());
        if dx != 0 {
            let last = here.items.len().saturating_sub(1) as i32;
            let col = (before.1 as i32 + dx).clamp(0, last);
            self.cols.insert(self.row, col as usize);
        }
        if dy != 0 {
            let row = (before.0 as i32 + dy).clamp(0, rows.len() as i32 - 1) as usize;
            if row != before.0 {
                let there = &rows[row];
                // In a grid (or on the keyboard) the column stays; elsewhere a row
                // remembers its own, or starts at what is chosen in it.
                let col = match (here.kind, there.kind) {
                    (Kind::Grid, Kind::Grid) => before.1,
                    (Kind::Keys, Kind::Keys) => {
                        before.1 * there.items.len() / here.items.len().max(1)
                    }
                    _ => self.cols.get(&row).copied().unwrap_or_else(|| {
                        there
                            .items
                            .iter()
                            .position(|i| matches!(i.look, Look::Pill { on: true, .. }))
                            .unwrap_or(0)
                    }),
                };
                self.set(row, col.min(there.items.len().saturating_sub(1)));
            }
        }
        before != (self.row, self.col())
    }
}

/// Something over the screen.
#[derive(Debug, Clone, PartialEq)]
pub(super) enum Overlay {
    Menu,
    Keyboard,
    /// A question: what to say, and what happens on yes.
    Ask(String, String, Act),
    /// Choosing a folder: what for, and where it is now.
    Folder(FolderFor, PathBuf),
    /// A game did not start: which, and the end of its log.
    Failed(String, String, Vec<String>),
    /// A choice: its title and (label, action, chosen).
    Pick(String, Vec<(String, Act, bool)>),
    /// A long text (up and down move it) and what to answer.
    Read(String, String, Vec<(String, Act)>),
    /// A picture over the whole screen.
    Picture(PathBuf),
}

/// What a folder is chosen for.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum FolderFor {
    /// Where a store game is installed.
    Install,
    /// A store game's Wine prefix.
    Prefix,
    /// Where store games go by default.
    Games,
    /// A game's program, to add it.
    GameFile,
    /// A Wine prefix whose programs are added.
    ImportPrefix,
    /// A new library of Steam's.
    SteamLibrary,
    /// A folder of ROMs whose games are added.
    Roms,
    /// The folder of the user's BIOS files.
    Bios,
    /// A folder the sandboxed game may see.
    Sandbox,
}

/// The picture behind the screen.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Behind {
    pub(super) path: PathBuf,
    pub(super) size: cover_art::Size,
}

/// The choice of a new library folder for Steam.
pub(super) const NEW_FOLDER: &str = "new";

/// A key no keyboard has, pressed to make the pointer go (see [`hide_pointer`]).
pub(super) const POINTER_KEY: &str = "f35";

/// Hides the mouse pointer until the mouse moves. The toolkit does that when something is
/// typed and has no other way to ask for it.
fn hide_pointer(window: &mut Window, cx: &mut gpui::App) {
    if cfg!(test) || !cx.is_cursor_visible() || !window.is_window_active() {
        return;
    }
    // Later: whoever calls this is being updated right now.
    window.defer(cx, |window, cx| {
        let key = gpui::KeyDownEvent {
            keystroke: gpui::Keystroke {
                modifiers: Default::default(),
                key: POINTER_KEY.into(),
                key_char: Some(String::new()),
            },
            is_held: false,
            prefer_character_input: false,
        };
        window.dispatch_event(gpui::PlatformInput::KeyDown(key), cx);
    });
}

/// Starts Steam without its window, so it goes on with its downloads (not in tests).
fn let_steam_update() -> anyhow::Result<bool> {
    if cfg!(test) {
        return Ok(true);
    }
    steam_downloads::let_steam_update()
}

/// A game started from console mode.
#[derive(Debug, Clone)]
pub(super) struct Launch {
    /// The library entry.
    pub(super) id: String,
    pub(super) at: Instant,
    /// Its window has come (Arkor was left): the game is on.
    pub(super) playing: bool,
    /// Back in Arkor while it runs, and the "playing" screen was put away.
    pub(super) dismissed: bool,
    /// Steam starts it: its app id. Steam's own windows may come before the game's.
    pub(super) steam: Option<String>,
    /// Steam has started the game itself.
    pub(super) came: bool,
    /// Steam updates it first.
    pub(super) updating: bool,
}

impl Launch {
    /// Steam was asked, the game is not there yet.
    pub(super) fn waits_for_steam(&self) -> bool {
        self.steam.is_some() && !self.came
    }

    /// So long that Steam may be asking something.
    pub(super) fn steam_may_ask(&self) -> bool {
        self.waits_for_steam() && !self.updating && self.at.elapsed() > Duration::from_secs(20)
    }
}

#[derive(Default)]
pub(super) struct Console {
    pub(super) on: bool,
    /// The Downloads screen's tab (see `Act::DlView`).
    pub(super) dl_view: usize,
    /// The sections, with what was opened from them on top.
    stack: Vec<Screen>,
    focus: HashMap<Screen, Focus>,
    pub(super) overlay: Option<Overlay>,
    pub(super) over_focus: Focus,
    pub(super) filter: Filter,
    /// Searching in the library or the stores.
    pub(super) query: String,
    /// The last input came from a gamepad: the hints show its buttons.
    pub(super) pad: bool,
    /// When the focus moved last, and from where (its item shrinks back).
    pub(super) moved: Option<Instant>,
    pub(super) left: Option<(usize, usize)>,
    /// When the screen changed last (it fades in).
    pub(super) entered: Option<Instant>,
    /// What is behind the screen, what was before, and since when.
    pub(super) behind: Option<Behind>,
    pub(super) behind_before: Option<Behind>,
    pub(super) behind_at: Option<Instant>,
    /// A game was started: its id and when.
    pub(super) launching: Option<Launch>,
    /// Columns of the grids, from the window's width.
    pub(super) cols: usize,
    /// When it was drawn last, for the easing.
    pub(super) drawn: Option<Instant>,
    /// Something is still moving: draw again.
    pub(super) unsettled: bool,
    /// The keyboard was typed on with real keys: Enter ends it.
    typed: bool,
    /// What is in focus and since when (its picture is looked up when the focus rests).
    pub(super) behind_art: Option<(Art, Instant)>,
    /// A text of the game's settings on the keyboard (else it types the search).
    pub(super) edit: Option<(super::console_settings::GameOpt, String)>,
    /// The note at the bottom and when it came (it goes by itself).
    pub(super) said: Option<(gpui::SharedString, Instant)>,
    /// Where the bars of downloads are drawn (they glide).
    pub(super) bars: HashMap<String, f32>,
    /// What Steam has about a game, as it was loaded.
    pub(super) steam_page: Option<super::console_steam::Loaded>,
    pub(super) steam_folders: Vec<arkor_launch::steam_api::Folder>,
    /// The question of Steam's that was put last.
    pub(super) asked: Option<String>,
    /// The licence a launch waits for.
    pub(super) licence: Option<(u32, Vec<arkor_launch::steam_api::Eula>)>,
    /// How far a long text was moved.
    pub(super) read_at: f32,
    /// Arkor's own update was looked for in this session.
    pub(super) looked: bool,
    /// When Steam was opened to log in.
    pub(super) steam_wanted: Option<Instant>,
    /// Steam's windows were asked for.
    pub(super) steam_shown: Option<Instant>,
    /// A game that starts when Steam has updated it: which, its app id, since when.
    pub(super) after_update: Option<(String, u32, Instant)>,
    /// The Steam window guard runs.
    guarding: bool,
    /// Steam was told what the pad's middle button does, this session.
    pub(super) guide_told: bool,
    /// The computer's network, Bluetooth, sound, screens and power.
    pub(super) sys: super::console_system::SysState,
    /// The game the quick menu is about.
    pub(super) quick: super::console_quick::QuickState,
    /// What console mode knows for adding and arranging games (see `console_library`).
    pub(super) lib: super::console_library::LibState,
    /// The screen at rest, keeping the desktop awake, words about events (`console_idle`).
    pub(super) idle: super::console_idle::IdleState,
    /// The gamepads' state as console mode knows it (see `console_pads`).
    pub(super) pads: super::console_pads::PadsState,
    /// When the mouse was moved last, and whether that is being watched.
    pointer: Option<Instant>,
    pointer_watched: bool,
    /// Arkor's window was opened full screen: it has no other size yet.
    pub(super) opened_full: bool,
    /// Capitals, and the symbols page, on the keyboard.
    pub(super) shift: bool,
    pub(super) symbols: bool,
    /// The administrator password being typed, and what it is for.
    pub(super) secret: Option<(super::console_tools::NeedsPassword, String)>,
    /// The disks, when they were looked for, and whether one is being mounted.
    pub(super) drives: Vec<arkor_launch::admin::Drive>,
    pub(super) drives_at: Option<Instant>,
    /// All the room of the system's disk, and what is free.
    pub(super) system_space: Option<(u64, u64)>,
    pub(super) mounting: bool,
    /// The start-up animation, while it plays.
    pub(super) intro: Option<super::console_intro::ConsoleIntro>,
    /// It covers the console (which comes in when it opens).
    pub(super) intro_covers: bool,
    /// When the edge of a row was last heard.
    edge_at: Option<Instant>,
    /// The folders of the folder being looked at.
    pub(super) folders: std::cell::RefCell<Option<(PathBuf, Vec<String>)>>,
    /// The screen in device pixels (games started from console mode fill it).
    pub(super) screen_px: (u32, u32),
    /// A game ended: bring Arkor's window to the front again.
    pub(super) come_back: bool,
    /// SteamGridDB's wide pictures of library games, by library id.
    pub(super) game_heroes: HashMap<String, Option<PathBuf>>,
    /// Steam's wide pictures, looked up once.
    heroes: HashMap<String, Option<PathBuf>>,
    /// When the window's leftovers were last cleared.
    pub(super) trimmed: Option<Instant>,
    /// How big library games' folders are (`None` while it is measured, or unknown).
    pub(super) sizes: HashMap<String, Option<u64>>,
    /// The focus is up on the top bar's buttons: search (0) or the settings (1).
    pub(super) top: Option<usize>,
    /// The quick menu keeps the computer awake for a game: its library entry, the holder.
    pub(super) awake: Option<(String, std::process::Child)>,
    /// A button held to be sure (A on a pad): what it does, and since when.
    pub(super) hold: Option<(Act, Instant)>,
    /// The cover the home's focus was on last (the layouts without a rail are about it).
    pub(super) home_game: Option<String>,
    /// The picture of the spotlight home's card.
    pub(super) card: Option<Behind>,
    /// The keyboard shows the games that match as its first row.
    pub(super) found_shown: bool,
    /// Settings' categories asked to be read for their look in the list, and when.
    pub(super) warmed: HashMap<super::console_settings::AppCat, Instant>,
}

impl Console {
    pub(super) fn screen(&self) -> Screen {
        self.stack.last().cloned().unwrap_or(Screen::Home)
    }

    /// The section the screen belongs to.
    pub(super) fn tab(&self) -> Screen {
        self.stack.first().cloned().unwrap_or(Screen::Home)
    }

    pub(super) fn focus(&self) -> Focus {
        self.focus.get(&self.screen()).cloned().unwrap_or_default()
    }

    pub(super) fn focus_mut(&mut self) -> &mut Focus {
        let screen = self.screen();
        self.focus.entry(screen).or_default()
    }

    /// Draw again soon: something moves by itself.
    pub(super) fn moving(&self) -> bool {
        self.on && (self.unsettled || self.intro.is_some())
    }
}

const KEYS: [&str; 4] = ["1234567890", "qwertyuıopğü", "asdfghjklşi", "zxcvbnmöç."];
const KEYS_EN: [&str; 4] = ["1234567890", "qwertyuiop", "asdfghjkl'", "zxcvbnm-.:"];
/// The keyboard's symbols (passwords and e-mail addresses need them).
const SYMBOLS: [&str; 4] = ["1234567890", "@#$%&*-_+=", "!?()[]{}/\\", ".,:;'\"<>|~"];

impl Library {
    // ---- What is on the screen ----

    fn game_item(&self, g: &LibraryGame) -> Item {
        let id = g.game_id().to_string();
        let running = self.running.contains_key(&id);
        let shop = self.entry_shop(g);
        let job = match &g.kind {
            arkor_core::library::GameKind::Steam { appid } => self.shop_job(Shop::Steam, appid),
            _ => shop.as_ref().and_then(|(s, i)| self.shop_job(*s, i)),
        };
        let (played, _) = self.playtime(&g.game_id());
        Item {
            act: Act::Screen(Screen::Game(g.id.clone())),
            label: g.name.clone(),
            sub: if played > 0 {
                self.played_short(played)
            } else {
                self.kind_label(g).to_string()
            },
            look: Look::Cover(Art::Game(g.id.clone())),
            progress: job.and_then(|(_, f)| f),
            mark: running.then_some("play").or(g.favorite.then_some("star")),
            tag: None,
        }
    }

    fn shop_item(&self, shop: Shop, ix: usize) -> Option<Item> {
        let g = self.shops.owned(shop).get(ix)?;
        let installed = self.shops.is_installed(shop, &g.id);
        let job = self.shop_job(shop, &g.id);
        Some(Item {
            act: Act::Screen(Screen::ShopGame(shop, g.id.clone())),
            label: g.title.clone(),
            sub: match &job {
                Some((_, Some(f))) => self.percent(*f),
                Some((_, None)) => self.tr("In queue", "Sırada").into(),
                None if installed => {
                    format!("{} · {}", shop.short_name(), self.tr("installed", "kurulu"))
                }
                None => shop.name().into(),
            },
            look: Look::Cover(Art::Shop(shop, g.id.clone())),
            progress: job.as_ref().and_then(|(_, f)| *f),
            mark: installed.then_some("check"),
            tag: matches!(job, Some((_, None))).then(|| self.tr("In queue", "Sırada")),
        })
    }

    /// How long something was played, in the language's own short words ("34 sa").
    pub(super) fn played_short(&self, secs: u64) -> String {
        let tr = self.global.language == arkor_core::Language::Tr;
        let (h, m) = (secs / 3600, (secs % 3600) / 60);
        match (h, tr) {
            (0, true) => format!("{} dk", m.max(1)),
            (0, false) => format!("{} min", m.max(1)),
            (h, true) => format!("{h} sa"),
            (h, false) => format!("{h} h"),
        }
    }

    /// "18%", "%18" in Turkish.
    pub(super) fn percent(&self, share: f32) -> String {
        self.t().percent((share * 100.) as u32)
    }

    /// The screen's focus; on the first visit it goes to the games, not to the buttons.
    pub(super) fn console_focus(&mut self, rows: &[Row]) -> &mut Focus {
        let screen = self.console.screen();
        // The home starts on its covers, not on its buttons.
        let home = screen == Screen::Home;
        let start = rows
            .iter()
            .position(|r| r.kind == Kind::Grid || (home && r.kind == Kind::Shelf))
            .unwrap_or(0);
        self.console.focus.entry(screen).or_insert_with(|| Focus {
            row: start,
            ..Focus::default()
        })
    }

    /// What has the focus on the screen (not on what is over it).
    pub(super) fn focused_item(&self, rows: &[Row]) -> Option<Item> {
        let f = self.console.focus();
        let row = rows.get(f.row.min(rows.len().saturating_sub(1)))?;
        row.items
            .get(f.col().min(row.items.len().saturating_sub(1)))
            .cloned()
    }
}

//! What happens when something is chosen, and its sound.

use super::*;

impl Library {
    /// How loud console mode's sounds are, 0…1.
    pub(in crate::ui) fn console_volume(&self) -> f32 {
        if !self.global.appearance.sounds {
            return 0.;
        }
        f32::from(self.global.console_volume.unwrap_or(70).min(100)) / 100.
    }

    /// One of console mode's sounds. Silent while a game has the screen.
    pub(in crate::ui) fn cue(&self, cue: Cue) {
        self.cue_at(cue, 0.);
    }

    pub(super) fn cue_at(&self, cue: Cue, pan: f32) {
        if self.console.on {
            crate::ui::console_sound::play(cue, self.console_volume(), pan);
        }
    }

    /// The focus moved, or there was nothing further that way (said once, not for as long
    /// as the direction is held).
    pub(super) fn cue_step(&mut self, moved: bool, pan: f32) {
        if moved {
            self.console.edge_at = None;
            self.cue_at(Cue::Move, pan);
            return;
        }
        let now = Instant::now();
        let again = self
            .console
            .edge_at
            .is_none_or(|t| now - t > Duration::from_millis(350));
        self.console.edge_at = Some(now);
        if again {
            self.cue(Cue::Edge);
        }
    }

    /// What choosing `act` sounds like.
    pub(super) fn act_cue(&self, act: &Act) -> Option<Cue> {
        Some(match act {
            Act::Nothing => Cue::Edge,
            Act::Key(_) | Act::Shift | Act::Symbols => Cue::Key,
            Act::Backspace => Cue::Erase,
            // These come again as `Play`, or say how they went themselves.
            Act::Play(_) | Act::ShopPlay(..) | Act::Desktop | Act::DesktopPage(_) => return None,
            Act::Close | Act::LoginClose | Act::FolderUp | Act::ClearSearch => Cue::Back,
            Act::Search | Act::AskQuit | Act::AskPower(_) | Act::Folder(_) => Cue::Open,
            Act::AskUninstall(..) | Act::AskRemoveTool(_) | Act::ToolMenu(_) => Cue::Open,
            Act::DiskMenu(_) | Act::FolderAt(_) | Act::SteamDownload(_) => Cue::Open,
            Act::DoNotStart | Act::CallOff(_) => Cue::Back,
            Act::DownloadMenu(_) | Act::AskArkor | Act::ArkorNotes => Cue::Open,
            Act::SteamMoveAsk(_) | Act::SteamMoveMenu | Act::WorkshopMenu(..) => Cue::Open,
            Act::ShotMenu(_) | Act::AskShotDelete(_) | Act::AskUnsubscribe(..) => Cue::Open,
            Act::SteamDlc(_, _, on) => {
                if *on {
                    Cue::On
                } else {
                    Cue::Off
                }
            }
            Act::GameLanguage => Cue::Open,
            Act::ShopTab(_) | Act::Filter(_) | Act::ProtonVariant(_) | Act::DlView(_) => Cue::Tab,
            Act::Opt(o) => match self.opt_value(o) {
                Value::Switch(true) => Cue::Off,
                Value::Switch(false) => Cue::On,
                _ => Cue::Open,
            },
            _ => Cue::Accept,
        })
    }

    pub(in crate::ui) fn console_do(&mut self, act: Act, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(cue) = self.act_cue(&act) {
            self.cue(cue);
        }
        match act {
            Act::Nothing => {}
            Act::Screen(s) => {
                // A game found while typing: the keyboard goes.
                if self.console.overlay == Some(Overlay::Keyboard) {
                    self.console.overlay = None;
                }
                self.console_open(s, cx)
            }
            Act::Close => self.console.overlay = None,
            Act::Play(id) => self.console_play(&id, cx),
            Act::ShopPlay(shop, id) => {
                self.shop_show_in_library(shop, &id, cx);
                if let Some(entry) = self.shop_entry(shop, &id)
                    && let Some(g) = self.library.get(&entry)
                {
                    let gid = g.game_id().to_string();
                    self.console_do(Act::Play(gid), window, cx);
                }
            }
            Act::Stop(id) => {
                self.console.overlay = None;
                self.console.launching = None;
                if let Some(ix) = self.games.iter().position(|g| g.id.to_string() == id) {
                    self.select(Selection::Game(ix), cx);
                    self.stop(cx);
                }
            }
            Act::Filter(f) => {
                self.console.filter = f;
                self.console.focus_mut().scroll = 0.;
            }
            Act::ShopTab(t) => {
                self.shops.tab = t;
                self.console.focus_mut().scroll = 0.;
            }
            Act::OnlyInstalled => self.shops.only_installed = !self.shops.only_installed,
            Act::Search => self.console_overlay(Overlay::Keyboard),
            Act::ClearSearch => {
                self.console.query.clear();
                self.search_changed(cx);
            }
            Act::Login(shop) => {
                self.console.overlay = None;
                self.console.over_focus = Focus::default();
                self.shop_login(shop, cx);
            }
            Act::LoginAgain => {
                self.console.over_focus = Focus::default();
                match self
                    .shops
                    .login
                    .as_ref()
                    .map(|l| (l.shop, l.login.is_some()))
                {
                    Some((_, true)) => self.shop_login_window(cx),
                    // The store could not be asked: from the beginning.
                    Some((shop, false)) => self.shop_login(shop, cx),
                    None => {}
                }
            }
            Act::SeeDownloads => {
                self.console.overlay = None;
                self.console_open(Screen::Downloads, cx);
            }
            Act::DoNotStart => {
                self.console.overlay = None;
                self.console.after_update = None;
            }
            Act::SteamDownload(appid) => self.console_steam_download(appid),
            Act::CallOff(appid) => {
                self.console.overlay = None;
                let key = (Shop::Steam, appid.to_string());
                if self.shops.removing.insert(key) {
                    self.steam_do(
                        move || {
                            let done = shops::steam_call_off(appid);
                            steam_downloads::look_again();
                            done
                        },
                        move |this| {
                            let key = (Shop::Steam, appid.to_string());
                            this.shops.removing.remove(&key);
                            Some(this.tr("Called off.", "İptal edildi."))
                        },
                        cx,
                    );
                }
            }
            Act::SteamGoOn(appid) => {
                self.console.overlay = None;
                if !steam_control::on() {
                    self.status = Some(
                        self.tr(
                            "Steam starts in the background and goes on.",
                            "Steam arka planda açılıyor ve devam edecek.",
                        )
                        .into(),
                    );
                }
                self.steam_do(move || shops::steam_go_on(appid), |_| None, cx);
            }
            Act::SteamPause(appid) => {
                self.console.overlay = None;
                self.steam_do(move || steam_control::pause(appid), |_| None, cx);
            }
            Act::SteamPlace(appid, place) => {
                self.console.overlay = None;
                self.steam_do(move || steam_control::place(appid, place), |_| None, cx);
            }
            Act::Fix(p, n) => self.trouble_choose(p, n, cx),
            Act::WifiScan
            | Act::WifiNet(_)
            | Act::WifiConnect(_)
            | Act::WifiDisconnect(_)
            | Act::WifiForget(_)
            | Act::BtScan
            | Act::BtDevice(_)
            | Act::BtPair(_)
            | Act::BtConnect(_)
            | Act::BtDisconnect(_)
            | Act::BtForget(_)
            | Act::DisplayKeep => self.sys_act(act, cx),
            Act::QuickBack | Act::QuickHome | Act::QuickShot | Act::QuickClip => {
                self.quick_act(act, window, cx)
            }
            Act::GameMore(id) => self.game_more(&id),
            Act::EmuAddSuggested(ix) => self.emu_add_suggested(ix, cx),
            Act::EmuOpen(id) => self.emu_open(&id, cx),
            Act::AddScan
            | Act::AddFound(_)
            | Act::AddCandidate(_)
            | Act::AddFile(_)
            | Act::AddSandbox
            | Act::AddLauncher(_)
            | Act::EditGame(_)
            | Act::Favorite(_)
            | Act::HideGame(_)
            | Act::PickCategory(_)
            | Act::AskRemoveGame(_)
            | Act::RemoveGame(_)
            | Act::SetCover(_)
            | Act::AutoCover(_)
            | Act::SortLibrary => self.library_act(act, cx),
            Act::TroubleLog => self.trouble_log(),
            Act::TroubleUndo => self.trouble_undo(cx),
            Act::TroubleKeep => self.trouble_keep(cx),
            Act::SavesToggle
            | Act::SavesSync
            | Act::SavesAsk
            | Act::SavesKeep(..)
            | Act::SavesLater(_)
            | Act::SavesCopy
            | Act::SavesAskRestore(_)
            | Act::SavesRestore(_)
            | Act::SavesBackup
            | Act::SavesBackupsToggle => self.saves_do(act, cx),
            Act::ModsGet
            | Act::ModsReload
            | Act::ModsLink
            | Act::ModsToggle(_)
            | Act::ModsWhilePlaying
            | Act::ModsMenu(_)
            | Act::ModsMove(..)
            | Act::ModsAskRemove(_)
            | Act::ModsRemove(_)
            | Act::ModsSignIn
            | Act::ModsSignOut
            | Act::ModsUpdates
            | Act::ModsPick(..)
            | Act::ModsAnswer(_)
            | Act::ModsBrowse(_)
            | Act::ModsGetLoader => self.mods_act(act, cx),
            Act::SteamMoveAsk(app) => self.steam_move_ask(app, cx),
            Act::SteamMove(app, folder) => self.steam_move(app, folder, cx),
            Act::SteamMoveMenu => self.steam_move_menu(),
            Act::SteamMoveCancel => {
                self.console.overlay = None;
                self.steam_do(steam_api::cancel_move, |_| None, cx);
            }
            Act::SteamAnswer(id, what) => self.steam_answer(id, what, cx),
            Act::SteamCancelAction(id) => self.steam_cancel_action(id, cx),
            Act::SteamLicence(id) => self.steam_accept(id, cx),
            Act::Licence(yes) => {
                self.steam_answered();
                steam_api::answer_licence(yes);
            }
            Act::ShowSteamWindow => {
                // Answered there.
                steam_api::answer_licence(false);
                self.console_show_steam(None, cx);
            }
            Act::SteamDlc(app, dlc, on) => self.steam_set_dlc(app, dlc, on, cx),
            Act::WorkshopMenu(app, id) => self.workshop_menu(app, &id),
            Act::SteamWorkshop(app, id, on) => self.steam_set_workshop(app, id, on, cx),
            Act::AskUnsubscribe(app, id, title) => self.ask_unsubscribe(app, id, &title),
            Act::Unsubscribe(app, id) => self.steam_unsubscribe(app, id, cx),
            Act::ShotMenu(ix) => self.shot_menu(ix),
            Act::ShotShow(path) => self.console_overlay(Overlay::Picture(path)),
            Act::AskShotDelete(ix) => self.ask_shot_delete(ix),
            Act::ShotDelete(ix) => self.shot_delete(ix, cx),
            Act::SteamControl(on) => {
                self.console.overlay = None;
                self.set_steam_control(on, cx);
            }
            Act::SteamFirst(appid) => {
                self.console.overlay = None;
                self.status = Some(self.tr("Steam restarts…", "Steam yeniden başlıyor…").into());
                self.steam_do(
                    move || shops::steam_first(appid),
                    |this| Some(this.tr("It comes first now.", "Artık ilk sırada.")),
                    cx,
                );
            }
            Act::DownloadMenu(key) => self.console_download_menu(&key),
            Act::MoveDownload(key, up) => {
                self.console.overlay = None;
                downloads::shift(&key, up);
            }
            Act::FirstDownload(key) => {
                self.console.overlay = None;
                downloads::move_to_front(&key);
            }
            Act::CheckArkor => self.check_app_update(false, cx),
            Act::ArkorNotes => {
                if let Some(r) = &self.app_update.available {
                    let title = format!("Arkor {}", r.version);
                    let text = crate::ui::console_tools::plain_notes(&r.notes);
                    let options = vec![
                        (self.tr("Update", "Güncelle").to_string(), Act::AskArkor),
                        (self.tr("Close", "Kapat").to_string(), Act::Close),
                    ];
                    self.console.read_at = 0.;
                    self.console_overlay(Overlay::Read(title, text, options));
                }
            }
            Act::AskArkor => {
                if let Some(r) = &self.app_update.available {
                    let text = format!(
                        "Arkor {} ({}): {}",
                        r.version,
                        progress::human_bytes(r.size),
                        self.tr(
                            "download and install it? Arkor restarts; a running game goes on.",
                            "indirilip kurulsun mu? Arkor yeniden başlar; açık oyun çalışmaya devam eder."
                        )
                    );
                    let yes = self.tr("Update", "Güncelle").to_string();
                    self.console_overlay(Overlay::Ask(text, yes, Act::UpdateArkor));
                }
            }
            Act::UpdateArkor => {
                self.console.overlay = None;
                self.install_app_update(cx);
                self.watch_progress(cx);
            }
            Act::ShowSteam => self.console_show_steam(Some("steam://nav/downloads"), cx),
            Act::LoginBrowser => self.shop_login_browser(cx),
            Act::LoginInstall => {
                self.close_shop_windows(cx);
                self.console_install_tools(vec![crate::ui::shops::WEBKIT.into()]);
            }
            Act::LoginClose => {
                self.close_shop_windows(cx);
            }
            Act::Logout(shop) => self.shop_logout(shop, cx),
            Act::Folder(what) => {
                let start = match what {
                    FolderFor::Install => self.shops.game.as_ref().map(|g| g.dir.clone()),
                    FolderFor::Prefix => self
                        .shops
                        .game
                        .as_ref()
                        .and_then(|g| g.prefix.clone())
                        .or_else(|| Some(self.global.prefixes_dir())),
                    FolderFor::Games => Some(self.global.games_dir()),
                    FolderFor::GameFile | FolderFor::Sandbox => dirs::home_dir(),
                    FolderFor::ImportPrefix => Some(self.global.prefixes_dir()),
                    FolderFor::Roms => self.emu_start_folder(),
                    FolderFor::Bios => Some(arkor_launch::emu::bios_dir(&self.global.emulators)),
                    // Other disks are mounted there.
                    FolderFor::SteamLibrary => self
                        .shops
                        .game
                        .as_ref()
                        .and_then(|g| g.steam_new.clone())
                        .or_else(|| {
                            let user = std::env::var("USER").ok()?;
                            Some(PathBuf::from("/run/media").join(user)).filter(|p| p.is_dir())
                        }),
                }
                .unwrap_or_else(|| dirs::home_dir().unwrap_or_default());
                // The nearest folder that exists.
                let start = start
                    .ancestors()
                    .find(|p| p.is_dir())
                    .map(PathBuf::from)
                    .unwrap_or_else(|| PathBuf::from("/"));
                self.console_overlay(Overlay::Folder(what, start));
            }
            Act::FolderOpen(path) => {
                if let Some(Overlay::Folder(what, _)) = self.console.overlay.clone() {
                    self.console_overlay(Overlay::Folder(what, path));
                }
            }
            Act::FolderUp => {
                if let Some(Overlay::Folder(what, dir)) = self.console.overlay.clone()
                    && let Some(up) = dir.parent()
                {
                    self.console_overlay(Overlay::Folder(what, up.to_path_buf()));
                }
            }
            Act::FolderPick => {
                if let Some(Overlay::Folder(what, dir)) = self.console.overlay.take() {
                    match what {
                        FolderFor::Install => {
                            if let Some(g) = self.shops.game.as_mut() {
                                g.dir = dir;
                                g.error = None;
                            }
                        }
                        FolderFor::Prefix => {
                            if let Some(g) = self.shops.game.as_mut() {
                                g.prefix = Some(dir);
                            }
                        }
                        FolderFor::Games => {
                            self.global.games_dir = Some(dir);
                            let r = self.global.save();
                            self.report(r);
                        }
                        FolderFor::GameFile => {}
                        FolderFor::Sandbox => self.sandbox_share(dir),
                        FolderFor::ImportPrefix => self.import_prefix(dir, cx),
                        FolderFor::Roms => self.emu_add_folder(dir, cx),
                        FolderFor::Bios => {
                            self.global.emulators.bios_dir = Some(dir);
                            let r = self.global.save();
                            self.report(r);
                        }
                        FolderFor::SteamLibrary => {
                            if let Some(g) = self.shops.game.as_mut() {
                                g.steam_new = Some(dir);
                                g.steam_folder = None;
                            }
                        }
                    }
                }
            }
            Act::Shift => self.console.shift = !self.console.shift,
            Act::Symbols => self.console.symbols = !self.console.symbols,
            Act::Queue(key) => {
                self.console.overlay = None;
                self.enqueue_download(&key, cx);
            }
            Act::ToolMenu(id) => self.console_tool_menu(&id),
            Act::AskRemoveTool(id) => self.console_ask_remove_tool(&id),
            Act::RemoveTool(id) => {
                self.console.overlay = None;
                self.remove_installed(&id, cx);
            }
            Act::CheckUpdates => self.check_tool_updates(cx),
            Act::DlView(n) => self.console.dl_view = n.min(2),
            Act::UpdateAll => self.downloads_update_all(cx),
            Act::ProtonVariant(i) => {
                if let Some(v) = arkor_launch::proton_dl::Variant::ALL.get(i).copied() {
                    self.protons.variant = v;
                    if !self.protons.releases.contains_key(v.label()) {
                        self.load_releases(v, cx);
                    }
                }
            }
            Act::InstallRelease(tag) => self.console_install_release(&tag, cx),
            Act::InstallTools(packages) => self.console_install_tools(packages),
            Act::Mount(path) => {
                let then = match &self.console.overlay {
                    Some(Overlay::Folder(what, _)) => AfterDisk::Folder(*what),
                    _ => AfterDisk::Stay,
                };
                self.console_mount(&path, then, cx);
            }
            Act::DiskMenu(path) => self.console_disk_menu(&path),
            Act::Unmount(path) => self.console_unmount(&path, cx),
            Act::FolderAt(path) => self.console_overlay(Overlay::Folder(FolderFor::Games, path)),
            Act::InstallAnyway => {
                self.console.overlay = None;
                self.shop_install(cx);
            }
            Act::Opt(o) => self.console_opt(o, cx),
            Act::Pick(Opt::SteamFolder, value) if value == NEW_FOLDER => {
                self.console.overlay = None;
                self.console_do(Act::Folder(FolderFor::SteamLibrary), window, cx);
            }
            Act::Pick(o, value) => {
                self.console.overlay = None;
                self.opt_set(&o, &value);
            }
            Act::Platform(linux) => self.shop_set_platform(linux, cx),
            Act::GameLanguage => {
                if let Some(g) = &self.shops.game
                    && let Some(Ok(info)) = &g.info
                {
                    let options = info
                        .languages
                        .iter()
                        .map(|l| {
                            (
                                shops_page::language_name(l),
                                Act::PickLanguage(l.clone()),
                                *l == g.language,
                            )
                        })
                        .collect();
                    let title = self.tr("Language", "Dil").to_string();
                    self.console_overlay(Overlay::Pick(title, options));
                }
            }
            Act::PickLanguage(l) => {
                self.console.overlay = None;
                if let Some(g) = self.shops.game.as_mut() {
                    g.language = l;
                }
            }
            Act::Dlc(id) => {
                if let Some(g) = self.shops.game.as_mut()
                    && !g.dlcs.remove(&id)
                {
                    g.dlcs.insert(id);
                }
            }
            Act::Install
                if self
                    .shops
                    .game
                    .as_ref()
                    .is_some_and(|g| g.compat.as_ref().is_some_and(|c| c.warns())) =>
            {
                let text = self
                    .tr(
                        "Its anti-cheat does not let it run on Linux: online play will not work, and there is a risk of a ban. Install it anyway?",
                        "Hile koruması Linux'ta çalışmasına izin vermiyor: çevrim içi oyun çalışmaz ve ban riski var. Yine de kurulsun mu?",
                    )
                    .to_string();
                let yes = self.tr("Install anyway", "Yine de kur").to_string();
                self.console_overlay(Overlay::Ask(text, yes, Act::InstallAnyway));
            }
            Act::Install => {
                if self
                    .shops
                    .game
                    .as_ref()
                    .is_some_and(shops_page::can_install)
                {
                    self.shop_install(cx);
                }
            }
            Act::Repair(shop, id) => self.shop_repair(shop, &id, cx),
            Act::Update(shop, id) => downloads::enqueue(&shops::key(shop, &id)),
            Act::AskUninstall(shop, id) => {
                let name = self
                    .shops
                    .installed(shop, &id)
                    .map_or(id.clone(), |g| g.title.clone());
                let text = format!(
                    "{name}: {}",
                    self.tr(
                        "delete the game's files? Saves in its prefix stay.",
                        "oyunun dosyaları silinsin mi? Prefix'indeki kayıtlar kalır."
                    )
                );
                let yes = self.tr("Uninstall", "Kaldır").to_string();
                self.console_overlay(Overlay::Ask(text, yes, Act::Uninstall(shop, id)));
            }
            Act::Uninstall(shop, id) => {
                // Its screens go with it, when it is gone.
                self.console.overlay = None;
                self.shop_uninstall(shop, &id, cx);
            }
            Act::Download(key) => {
                self.console.overlay = None;
                let state = downloads::items()
                    .into_iter()
                    .find(|i| i.key == key)
                    .map(|i| i.state);
                match state {
                    Some(State::Queued) => downloads::pause(&key),
                    Some(State::Paused | State::Failed(_)) => downloads::resume(&key),
                    None => {}
                }
            }
            Act::CancelDownload(key) => {
                self.console.overlay = None;
                // Steam has it, not only Arkor's queue.
                match self.steam_item(&key).filter(|i| !i.update) {
                    Some(i) => self.console_do(Act::CallOff(i.appid), window, cx),
                    None => downloads::cancel(&key),
                }
            }
            Act::Desktop => self.toggle_console(window, cx),
            Act::DesktopPage(id) => {
                self.toggle_console(window, cx);
                if let Ok(id) = id.parse() {
                    self.select_game(&id, cx);
                }
            }
            Act::AskQuit => {
                let text = self.tr("Quit Arkor?", "Arkor'dan çıkılsın mı?").to_string();
                let yes = self.tr("Quit", "Çık").to_string();
                self.console_overlay(Overlay::Ask(text, yes, Act::Quit));
            }
            Act::Quit => cx.quit(),
            Act::AskPower(p) => {
                let (text, yes) = match p {
                    Power::Suspend => (
                        self.tr("Suspend the computer?", "Bilgisayar uyutulsun mu?"),
                        self.tr("Suspend", "Uyut"),
                    ),
                    Power::Restart => (
                        self.tr(
                            "Restart the computer?",
                            "Bilgisayar yeniden başlatılsın mı?",
                        ),
                        self.tr("Restart", "Yeniden başlat"),
                    ),
                    Power::Off => (
                        self.tr("Shut the computer down?", "Bilgisayar kapatılsın mı?"),
                        self.tr("Shut down", "Kapat"),
                    ),
                };
                self.console_overlay(Overlay::Ask(text.into(), yes.into(), Act::Power(p)));
            }
            Act::Power(p) => {
                self.console.overlay = None;
                if !cfg!(test) {
                    let _ = std::process::Command::new("systemctl")
                        .arg(p.verb())
                        .spawn();
                }
            }
            Act::Key(c) => {
                self.typing().push(c);
                self.typed_into(cx);
            }
            Act::Backspace => {
                self.typing().pop();
                self.typed_into(cx);
            }
            Act::Done if self.console.secret.is_some() => {
                self.console.overlay = None;
                if let Some((why, password)) = self.console.secret.take() {
                    self.console_with_password(why, password, cx);
                }
            }
            Act::Done if self.console.edit.is_some() => {
                self.console.overlay = None;
                if let Some((o, text)) = self.console.edit.take() {
                    self.game_opt_write(o, &text);
                }
            }
            Act::Done => {
                self.console.overlay = None;
                // On to the results.
                let rows = self.console_rows();
                if let Some(row) = rows.iter().position(|r| r.kind == Kind::Grid) {
                    self.console.focus_mut().set(row, 0);
                }
            }
        }
        cx.notify();
    }

    pub(super) fn console_opt(&mut self, opt: Opt, cx: &mut Context<Self>) {
        use crate::ui::console_settings::GameOpt;
        match &opt {
            // Asked first: what it opens is said.
            Opt::SteamControl if !self.global.steam_control => {
                let text = self.steam_control_text().to_string();
                let yes = self.tr("Switch it on", "Aç").to_string();
                self.console_overlay(Overlay::Ask(text, yes, Act::SteamControl(true)));
            }
            Opt::SteamControl => self.set_steam_control(false, cx),
            Opt::SteamFree => self.set_steam_free(!self.global.steam_free, cx),
            Opt::Quick(ix) => {
                if let Some((_, _, toggle)) = crate::ui::features::QUICK.get(*ix) {
                    toggle(self);
                    self.save();
                }
            }
            Opt::Game(o @ (GameOpt::Winecfg | GameOpt::Winetricks)) => {
                let (tool, label) = if *o == GameOpt::Winecfg {
                    (arkor_launch::start::PrefixTool::Winecfg, "winecfg")
                } else {
                    (
                        arkor_launch::start::PrefixTool::Winetricks(Vec::new()),
                        "winetricks",
                    )
                };
                self.run_tool(tool, label.into(), cx);
            }
            Opt::Game(GameOpt::Anr) => {
                if self.tools.busy.is_some() || arkor_launch::progress::running("anr") {
                } else if self.tools.anr_manifest.is_some() {
                    self.anr_job("remove", cx);
                } else if self.tools.anr_downloaded.is_some() {
                    self.anr_job("install", cx);
                } else {
                    self.enqueue_download("anr", cx);
                }
            }
            Opt::Game(o) if o.is_text() => {
                let text = self.game_opt_text(*o);
                self.console.edit = Some((*o, text));
                self.console_overlay(Overlay::Keyboard);
            }
            _ => match self.opt_choices(&opt) {
                Some(choices) => {
                    let current = self.opt_key(&opt);
                    let options = choices
                        .into_iter()
                        .map(|(label, key)| {
                            let on = key == current;
                            (label, Act::Pick(opt.clone(), key), on)
                        })
                        .collect();
                    let title = self
                        .focused_item(&self.console_rows())
                        .map(|i| i.label)
                        .unwrap_or_default();
                    self.console_overlay(Overlay::Pick(title, options));
                }
                None => self.opt_toggle(&opt),
            },
        }
        cx.notify();
    }
}

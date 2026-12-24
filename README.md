<p align="center">
  <img src="docs/banner.webp" alt="Arkor: all your games on Linux, in one launcher" width="100%">
</p>

Arkor is a game launcher for Linux. It puts Steam, Epic, GOG, Amazon, emulators and the games
you installed yourself in one library, and gives each game its own Proton, MangoHud, Gamescope
and upscaler settings without a config file to edit. Plug in a gamepad and the same library
becomes a console.

It is a native program written in Rust, with no web view for its interface, in English and
Turkish, and free software under the GPL.

[Download](https://github.com/WinTone01/arkor/releases/latest) ·
[Install](#install) ·
[Games and stores](#games-and-stores) ·
[Settings per game](#settings-per-game) ·
[Console mode](#console-mode) ·
[Emulators](#emulators) ·
[Distributions](#distributions-and-desktops) ·
[Command line](#command-line)

## Install

```bash
curl -fsSL https://raw.githubusercontent.com/WinTone01/arkor/master/packaging/install.sh | bash
```

This puts the latest release into `~/.local`, with a menu entry. It needs no root and builds
nothing; [read the script](packaging/install.sh) first if you like. It works on x86_64
distributions with glibc 2.35 or newer: Arch, CachyOS, Ubuntu 22.04+, Debian 12+, Mint, Fedora,
openSUSE and their relatives.

On its first start Arkor fetches what games need (umu-launcher, the Steam Linux Runtime, the
anti-cheat runtimes, and a Proton if you have none). After that it keeps itself up to date.

<details>
<summary>Arch package, building from source, uninstalling</summary>

<br>

As an Arch package (`arkor-git`; run it again to update):

```bash
git clone https://github.com/WinTone01/arkor.git /tmp/arkor && cd /tmp/arkor/packaging/arch && makepkg -si
```

From source, with Rust from [rustup.rs](https://rustup.rs):

```bash
git clone https://github.com/WinTone01/arkor.git && cd arkor
cargo build --release -p arkor -p arkor-login
./target/release/arkor
```

The window needs Vulkan, `libxkbcommon`, `libxcb`, `wayland` and `fontconfig`. The store login
window needs `webkit2gtk-4.1`; without it, logins open in your browser. At run time Arkor uses
`curl`, `tar` and `python`. Releases are built with `packaging/make-release.sh` in an Ubuntu
22.04 container.

To uninstall (your games, prefixes and settings stay):

```bash
curl -fsSL https://raw.githubusercontent.com/WinTone01/arkor/master/packaging/install.sh | bash -s -- --uninstall
```

</details>

## Games and stores

<p align="center"><img src="docs/screenshots/library.webp" alt="My games: covers from every store in one grid" width="100%"></p>

Log in to Steam, Epic, GOG or Amazon and install what you own from inside Arkor. Games you
already have in Heroic, Lutris, Bottles or Faugus are found by themselves, and so are the ones
inside Battle.net, the EA app, Ubisoft Connect and Rockstar's launcher; Arkor can install those
launchers, too. Before you install a game it shows its ProtonDB rating and whether its
anti-cheat works on Linux.

Have the files, or only a setup file? Arkor makes the game's Wine prefix, runs the installer in
it and lets you pick the program it installed.

<p align="center"><img src="docs/screenshots/add.webp" alt="Adding a game by hand: create its prefix, run its installer" width="100%"></p>

The library sorts, filters and groups by store, genre, series, year, status or Steam tag, and
its search forgives typos. Each game has a page with its description, your rating and progress,
its saves and its settings.

<p align="center"><img src="docs/screenshots/game.webp" alt="A game page" width="100%"></p>

## Settings per game

<p align="center"><img src="docs/screenshots/settings.webp" alt="A game’s settings, with every area listed beside them" width="100%"></p>

Settings are grouped by what you want from the game, and each one says in a sentence what it
does. What needs a certain graphics card says so.

| You want | Arkor has |
| --- | --- |
| A higher frame rate | OptiScaler, DLSS Enabler, HelixSR, newer DLSS files; frame generation with lsfg-vk, MAKO, AFMF, ANR FG and NVIDIA Smooth Motion |
| Less delay, fewer stutters | Reflex, Anti-Lag 2, low-latency frame pacing, NTSYNC, shader cache and CPU settings |
| A better picture | HDR, Wayland, Gamescope, ReShade, vkBasalt, vkSumi |
| The game to work | Proton-CachyOS, GE-Proton, UMU-Proton, Proton-EM and others, kept up to date; DXVK and VKD3D-Proton versions; protonfixes; winecfg and winetricks |
| Control over the start | Steam-style launch options, commands before and after, environment variables, presets, a sandbox without network or home folder |

Set your defaults once and new games start with them. For Steam games Arkor writes the settings
into Steam, so they apply whichever Play button you press.

### The overlay

<p align="center"><img src="docs/screenshots/overlay.webp" alt="The MangoHud editor with a live preview" width="100%"></p>

A full editor for MangoHud with a live preview: what it shows, where, how big, the frame limit
and its keys. One layout for every game, or one of its own for a game. Benchmark runs are
recorded and compared in Arkor.

### When a game does not start

<p align="center"><img src="docs/screenshots/help.webp" alt="The help page of a game" width="100%"></p>

"Why did it not start?" reads the last launch's log, the game's files, its prefix and your
system, says what it found in plain words, and offers fixes that take one press.

## Console mode

<p align="center"><img src="docs/screenshots/console.webp" alt="Console mode: the home screen" width="100%"></p>

Press <kbd>F11</kbd> or the gamepad's middle button. Everything is there from the sofa: the
library, the stores and their logins, downloads, and the computer itself, with Wi-Fi, Bluetooth,
sound, screens and power. An on-screen keyboard comes up where something has to be typed.

<p align="center"><img src="docs/screenshots/console-library.webp" alt="Console mode: the library" width="100%"></p>

While you play, the middle button opens a quick menu over the game for volume, the overlay, a
frame limit, a screenshot, a clip of the last moments, or closing the game. Arkor can also start
in console mode together with the computer.

## Emulators

<p align="center"><img src="docs/screenshots/emulators.webp" alt="The Emulators page" width="100%"></p>

Point Arkor at a folder of ROMs, sorted by system or not, and the games join the library with
their covers. The first time you start one, its emulator is downloaded and set up. MangoHud,
Gamescope, play time and clips work as with any other game, and RetroAchievements show on the
game's page.

You can choose another emulator per game, keep several versions, or add one of your own. Arkor
does not download games or BIOS files; it recognises yours in the BIOS folder by their contents.

<details>
<summary>The 30 systems and their emulators</summary>

<br>

The first emulator is used unless you choose another.

| System | Emulators | BIOS |
| --- | --- | --- |
| Nintendo Entertainment System | RetroArch (Nestopia), RetroArch (Mesen) |  |
| Super Nintendo | RetroArch (Snes9x), RetroArch (bsnes) |  |
| Nintendo 64 | RetroArch (Mupen64Plus-Next), Gopher64 |  |
| Game Boy | RetroArch (Gambatte), RetroArch (mGBA), mGBA |  |
| Game Boy Color | RetroArch (Gambatte), RetroArch (mGBA), mGBA |  |
| Game Boy Advance | RetroArch (mGBA), mGBA |  |
| Nintendo DS | RetroArch (melonDS DS), melonDS |  |
| GameCube | Dolphin |  |
| Wii | Dolphin |  |
| Master System | RetroArch (Genesis Plus GX) |  |
| Mega Drive / Genesis | RetroArch (Genesis Plus GX) |  |
| Game Gear | RetroArch (Genesis Plus GX) |  |
| Mega-CD / Sega CD | RetroArch (Genesis Plus GX) | yes |
| PC Engine / TurboGrafx-16 | RetroArch (Beetle PCE Fast) |  |
| PlayStation | DuckStation, RetroArch (SwanStation) | yes |
| PlayStation Portable | PPSSPP, RetroArch (PPSSPP) |  |
| MS-DOS | DOSBox Staging |  |
| ScummVM adventures | ScummVM |  |
| PlayStation 2 | PCSX2 | yes |
| Nintendo 3DS | Azahar |  |
| Arcade | MAME |  |
| Wii U | Cemu (experimental) |  |
| PlayStation 3 | RPCS3 (experimental) |  |
| Xbox | xemu (experimental) |  |
| PlayStation 4 | shadPS4 (experimental) |  |
| PlayStation 5 | AnyPS5 (experimental) |  |
| Dreamcast | Flycast, RetroArch (Flycast) |  |
| PlayStation Vita | Vita3K (experimental) |  |
| Nintendo Switch | Ryujinx, Eden (experimental) |  |
| DOOM | UZDoom, GZDoom |  |

PlayStation 5 games are converted from a decrypted `eboot.bin` by AnyPS5.

</details>

## Saves, history and the rest

<p align="center"><img src="docs/screenshots/history.webp" alt="Play history: the year in charts" width="100%"></p>

- **Saves.** After you play, Arkor keeps a copy of the game's saves to put back later. It finds
  them through Ludusavi's manifest, in Eden for Switch games, or in a folder you show it. Epic
  and GOG cloud saves are synced around each game.
- **Play history.** Play time, a journal, a yearly goal and a year in review.
- **Clips.** The last moments of a game stay in memory (GPU Screen Recorder); one press saves
  them.
- **Mods** (experimental). Install, order and switch mods, with FOMOD choices and Nexus Mods
  downloads, through [Amethyst Mod Manager](https://github.com/ChrisDKN/Amethyst-Mod-Manager).
- **Downloads.** One queue for games and tools, which can wait for a connection that is not
  metered or for the hours you choose.
- **More than one computer.** Ratings, favourites, notes and play time sync over a shared folder
  or rclone.
- **Also:** Sunshine for Moonlight, Discord status, a PIN for hidden games, and a storage page
  that shows what each game takes.

<p align="center"><img src="docs/screenshots/themes.webp" alt="The dark and the light theme" width="100%"></p>

Dark or light, any accent colour, animated backgrounds or a picture of your own.

## Distributions and desktops

| Distribution | State |
| --- | --- |
| Arch, CachyOS, EndeavourOS, Manjaro | Arkor is made and played on CachyOS; there is an Arch package |
| Ubuntu 22.04+, Debian 12+, Mint, Pop!_OS | Installing checked on Ubuntu 22.04 and Debian 12 |
| Fedora, Nobara | Installing checked on Fedora 42 |
| openSUSE Tumbleweed | Installing checked |
| NixOS, Void and others | Not tested. Alpine (musl) cannot run it |

Missing system tools are installed with the distribution's own package manager.

The window runs on any desktop. Console mode also has to bring itself over a running game, which
each desktop allows in its own way:

| Desktop | Console mode over a game |
| --- | --- |
| KDE Plasma | Works; made and tested here |
| Hyprland, Sway, niri | Written for them, not yet tested on real setups |
| GNOME | Not possible yet |
| Others | Not tested |

## Good to know

- Arkor can control Steam (installing, moving and removing games, achievements, workshop)
  through Steam's developer port. That is optional, in Settings → Connections. While it is on,
  any program on your computer can use that port with your Steam account.
- Steam games can be installed and updated without opening Steam (experimental, off by default,
  in Settings → Connections). This uses [Aurelia](https://github.com/Drackrath/Aurelia), an
  unofficial Steam client that Valve has not approved, at your account's risk. Steam must stay
  installed; games with an anti-cheat or Steam's DRM always start with it, and most others need
  it to run, too. It needs glibc 2.39 or newer.
- Store logins stay on your computer, encrypted where systemd can do it.
- It is developed on an NVIDIA card. Reports from AMD and Intel users are especially welcome:
  `arkor system` prints a report of your computer without names, logins or files, to paste into
  an [issue](https://github.com/WinTone01/arkor/issues/new/choose).

## Command line

Most of it works from a terminal, too. `arkor help` lists every command.

<details>
<summary>The commands</summary>

<br>

| Command | What it does |
| --- | --- |
| `arkor` | Opens the window (`--console` in console mode, `--tray` in the system tray) |
| `arkor open <page or game>` | Opens a page, e.g. `arkor open local:starfall-odyssey#overlay` |
| `arkor list` · `arkor detect` | The library · games found in other launchers |
| `arkor add <exe> [--name N] [--linux]` | Adds a game by hand |
| `arkor launch <id>` | Starts a game with its settings |
| `arkor run <id> -- <command>` | Runs any command with a game's settings |
| `arkor prefix create <name>` · `arkor prefix run <name> <file>` | Makes an empty Wine prefix · runs an installer in it |
| `arkor tool <id> winecfg \| winetricks \| run <file>` | Prefix tools |
| `arkor proton installed \| list \| install` | Proton builds |
| `arkor trouble <id>` | Why a game did not start, and what helps |
| `arkor saves sync \| list \| restore \| places \| backup <id>` | Cloud saves, save backups and their copies |
| `arkor clip` | Saves a clip of the running game (bind it to a key) |
| `arkor url <arkor://… \| heroic://…>` | Follows a link: starts a game or opens a page |
| `arkor steam control on\|off` | Arkor's control of Steam |
| `arkor achievements gog:<id>` | A GOG game's play time and achievements |
| `arkor info <id>` | What is known about a game (description, genres, age ratings) |
| `arkor dxvk [install \| remove <dxvk\|vkd3d> [version]]` | DXVK / VKD3D-Proton versions games can use |
| `arkor roms [--add] [folder…]` | Games in ROM folders (the usual ones without a folder); `--add` adds them |
| `arkor emulators [install \| remove \| open <id> \| core <core> \| bios \| launchbox]` | Emulators: what is installed, getting and opening them, BIOS status, LaunchBox |
| `arkor achievements [login <user> \| logout \| sign-in-emulators \| <id>]` | RetroAchievements of emulator games |
| `arkor nxm <link>` | Installs a mod from Nexus Mods' "Mod Manager Download" |
| `arkor backup create \| restore <file>` | Backs up or restores Arkor's data |
| `arkor system` | A report of the computer, the desktop and Arkor's tools |
| `arkor update [--check]` | Updates Arkor |

</details>

<details>
<summary>Where Arkor keeps things</summary>

<br>

| What | Where |
| --- | --- |
| Settings, library, game profiles | `~/.config/arkor/` |
| Launch logs, download queue | `~/.local/state/arkor/` |
| Runtimes, downloaded tools, store logins (encrypted) | `~/.local/share/arkor/` |
| Copies of saves | `~/.local/share/arkor/saves/` |
| Emulators, RetroArch's cores, the BIOS folder | `~/.local/share/arkor/emulators/` (RetroArch's settings and saves in `home/retroarch/`) |
| Mods (Amethyst's) | `~/Games/Amethyst/`, its settings in `~/.config/AmethystModManager/` |
| Games from stores · Wine prefixes | `~/Games/Arkor/Games/` · `~/Games/Arkor/Prefixes/` (changeable) |
| Proton builds | `~/.local/share/Steam/compatibilitytools.d/` (shared with Steam) |

</details>

## Credits

Arkor is built on the work of others:
[umu-launcher](https://github.com/Open-Wine-Components/umu-launcher) and
[Faugus Launcher](https://github.com/Faugus/faugus-launcher) (whose umu build and anti-cheat
packages Arkor uses), [Heroic Games Launcher](https://github.com/Heroic-Games-Launcher/HeroicGamesLauncher)
(whose way of working with the stores Arkor follows), the mod manager [Amethyst](https://github.com/ChrisDKN/Amethyst-Mod-Manager) (which installs
and places mods for Arkor), [Ludusavi's manifest](https://github.com/mtkennerly/ludusavi-manifest)
(which tells where games keep their saves, from [PCGamingWiki](https://www.pcgamingwiki.com)),
[Irori](https://github.com/irori-app/irori) (whose systems catalog, emulator definitions, BIOS
index, ROM scanning, LaunchBox and RetroAchievements code Arkor's emulator support is built on),
[LaunchBox Games Database](https://gamesdb.launchbox-app.com), [libretro-thumbnails](https://github.com/libretro-thumbnails),
[RetroAchievements](https://retroachievements.org), [AnyPS5](https://github.com/boykopovar/AnyPS5), [RetroArch](https://www.retroarch.com)
and the libretro buildbot, the emulators themselves, and the store helpers
[legendary](https://github.com/legendary-gl/legendary), [Aurelia](https://github.com/Drackrath/Aurelia), [gogdl](https://github.com/Heroic-Games-Launcher/heroic-gogdl)
and [nile](https://github.com/imLinguin/nile),
[GOverlay](https://github.com/benjamimgois/goverlay), [MangoHud](https://github.com/flightlessmango/MangoHud),
[GE-Proton](https://github.com/GloriousEggroll/proton-ge-custom),
[Proton-CachyOS](https://github.com/CachyOS/proton-cachyos),
[lsfg-vk](https://github.com/PancakeTAS/lsfg-vk),
[OptiScaler](https://github.com/optiscaler/OptiScaler) and
[SteamGridDB](https://www.steamgriddb.com). The window is built with
[gpui-kit](https://crates.io/crates/gpui-kit); icons are [Lucide](https://lucide.dev)
(ISC license), the font is [Inter](https://rsms.me/inter/).

Game covers and artwork in the pictures above belong to their publishers.

## License

[GNU General Public License v3.0 or later](LICENSE).

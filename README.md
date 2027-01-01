# Lifestream: Final Fantasy VII (FF7) Reimplementation and Randomizer

Lifestream is a reimplementation of Final Fantasy VII in Rust with the
[Bevy](https://bevyengine.org) game engine. It reads the data files of the
PC release and runs the field, world map, battle, menu and minigame scenes of
the game. It includes an FF7 randomizer for solo games and for
[Archipelago](https://archipelago.gg) multiworld games.

The project has two goals:

- Play the game from the original data files.
- Document the data formats and the internal workings of the game.

Lifestream follows the original closely where the player can see or feel the
difference. It does not reproduce glitches, memory corruption bugs or
precise-movement skips.

Lifestream is in development. Expect bugs and differences to the original
game, and report them as described in [Reporting issues](#reporting-issues).

## Randomizer

Lifestream has a built-in open world randomizer that covers the whole game:

- Every area of the original game that holds items can be reached, from
  Midgar to the Northern Cave.
- Every boss of the original game can be fought, up to Emerald, Ruby and
  Ultimate WEAPON.

A randomizer game starts in Kalm, or in another town if you like, with the
world open. Keys, vehicles and party members decide which areas open, so
each seed takes another route through the world.

You can play it in two modes:

- **Solo:** select `RANDOMIZER` on the `NEW GAME` row of the title screen,
  set the options and start. The game generates the seed itself, so you do
  not need Archipelago or any other program.
- **Archipelago:** select `ARCHIPELAGO` on the `NEW GAME` row and connect to
  an [Archipelago](https://archipelago.gg) multiworld server. The game
  connects to the server itself, so you do not need a separate client. Each
  release has the apworld for Archipelago.

Highlights:

- Sephiroth as a playable party member.
- Shuffled item locations: chests and events, boss drops, Emerald and Ruby
  WEAPON, enemy drops, steals, Enemy Skills, shops, Gold Saucer minigame
  prizes and Huge Materia merges.
- Boss shuffle, enemy shuffle and world map entrance shuffle.
- Keys that lock towns, dungeons and Midgar until you find them.
- Goals: defeat Sephiroth, collect Holy Materia fragments, defeat Emerald and
  Ruby WEAPON, or check a share of the locations. Optional conditions keep
  the crater barrier closed until you find the Huge Materia, and the final
  descent until you defeat the Jenova bosses or other bosses, find Holy
  fragments or party members, or check enough locations.
- Enemy level scaling that follows your party level or your progress.
- An integrated tracker that shows your goal progress, the checks per area
  and the checks that you can reach.

More options change the party, the equipment, the materia, the EXP, gil and
AP gains, the encounter rate, traps, and the music and sounds. Solo games
also have spoiler logs and share codes, so other players can play the same
seed.

[doc/randomizer.md](./doc/randomizer.md) describes all options and how to
start an Archipelago game.

## What is new

Lifestream adds features that the original PC release does not have:

- Analog stick movement on the field and on the world map.
- An Options window with display mode, aspect ratio, resolution,
  anti-aliasing, frame rate, stream API and language.
- A [stream API](./doc/stream-api.md): other programs read the game state and
  trigger traps, gifts and messages, for example for stream overlays and
  viewer rewards.
- Language switching between the installed languages.
- Character rename from the Status screen at any time.
- New Game+ with a selection of what carries over.
- The [randomizer](#randomizer), also for Archipelago multiworld games.

[doc/features.md](./doc/features.md) describes the features.

## Game data

Lifestream does not include the game. You need your own copy of the Steam
release of Final Fantasy VII (2013, or the Steam Edition). The 2013 release
supplies English, French, German and Spanish; the Steam Edition also supplies
Japanese.

Without a path argument, Lifestream starts from the folder of the last
successful start, then from the default Steam library. Libraries on other
drives need the path on the command line once. The path can be the
installation folder, its `data` folder or a folder that contains `ff7/data`.

## Installation

### Windows

Lifestream runs on Windows 10 and later.

1. Download `lifestream-<version>-windows-x86_64.zip` from the
   [releases page](../../releases) and extract it into a folder of your
   choice.
2. Start `lifestream.exe`.
3. If the game is not in the default Steam library
   (`C:\Program Files (x86)\Steam`), drag the game folder onto
   `lifestream.exe`, or start it from a command prompt with the path:

   ```bat
   lifestream.exe "D:\SteamLibrary\steamapps\common\FINAL FANTASY VII"
   ```

   Lifestream remembers the folder for the next start.

### Linux and Steam Deck

Lifestream runs on x86_64 Linux distributions with glibc 2.31 or later and on
SteamOS. It needs a Vulkan driver for your graphics card.

1. Download `lifestream-<version>-linux-x86_64.tar.gz` from the
   [releases page](../../releases) and extract it into a folder of your
   choice.
2. Start `lifestream`. Lifestream finds the game in the default Steam library,
   also in the Flatpak Steam installation. For another folder, such as a
   library on an SD card, give the path once:

   ```bash
   ./lifestream "/path/to/FINAL FANTASY VII"
   ```

   Lifestream remembers the folder for the next start. On the Steam Deck,
   add `lifestream` to Steam with "Add a Non-Steam Game" to start it in Game
   Mode.

### Building on Linux

1. Install Rust with [rustup](https://rustup.rs). `rust-toolchain.toml`
   selects Rust 1.97.1 at the first build.
2. Install the build dependencies of the Bevy engine:

   ```bash
   # Debian and Ubuntu
   sudo apt install g++ pkg-config libx11-dev libasound2-dev libudev-dev \
       libxkbcommon-x11-0 libwayland-dev libxkbcommon-dev
   # Fedora
   sudo dnf install gcc-c++ libX11-devel alsa-lib-devel systemd-devel \
       wayland-devel libxkbcommon-devel
   # Arch Linux
   sudo pacman -S libx11 pkgconf alsa-lib libxcursor libxrandr libxi \
       wayland libxkbcommon
   ```

   The Bevy
   [Linux dependencies page](https://github.com/bevyengine/bevy/blob/main/docs/linux_dependencies.md)
   lists other distributions. You also need a Vulkan driver for your graphics
   card.
3. Build Lifestream in the repository folder:

   ```bash
   git clone https://github.com/kozanryusui/lifestream.git
   cd lifestream
   ./release-lifestream.sh
   ```

   The build takes several minutes and writes `target/release/lifestream`.
4. Start it. Lifestream finds the game in the default Steam library, also in
   the Flatpak Steam installation. For another folder, give the path once:

   ```bash
   ./target/release/lifestream "/path/to/FINAL FANTASY VII"
   ```

## Running

`lifestream --help` lists every option, and
[doc/features.md](./doc/features.md#command-line-options) describes the ones
for players.

Saves default to `saves` in the user data directory
(`~/.local/share/lifestream/saves` on Linux, `%APPDATA%\lifestream\saves` on
Windows). The saves use the format of the PC release, so `--save-dir` can
point at the save folder of the original game. Preferences live in
`~/.config/lifestream/preferences.json` on Linux and in `%APPDATA%\lifestream`
on Windows.

## Development

The default `dev-tools` feature adds the development options: `--debug`
overlays and menus, script and scene traces, input scripts, screenshots,
`--exit-after` and frame statistics. The release scripts build without it.

```bash
# Build and run a development build with the default Steam installation
cargo run -p lifestream

# Run with an explicit installation folder and skip the attract sequence
cargo run -p lifestream -- "/path/to/FINAL FANTASY VII" --skip-intro

# Browse native PC saves (save00.ff7 to save09.ff7) through Continue
cargo run -p lifestream -- ./ff7 --skip-intro --save-dir ./saves

# Start in a field, optionally on disc 2
cargo run -p lifestream -- ./ff7 --field jail2 --disc 2

# Write and load map-transition autosaves
cargo run -p lifestream -- ./ff7 --autosave ./autosaves
cargo run -p lifestream -- ./ff7 --load-save ./autosaves/save.las

# Start a minigame from a field; `--help` lists the minigame names
cargo run -p lifestream -- ./ff7 --field blackbgb --minigame bike

# Build the lgp archive program for Windows
./release-lgp-windows.sh
```

### Releases

`tools/release.sh <version>` builds a release: it sets the workspace version,
which is also the version of the apworld, builds the Windows executable, the
Linux executable and the apworld, packs them into `target/dist` and, after a
confirmation, pushes the release commit and tag and creates a draft release
on GitHub with the [GitHub CLI](https://cli.github.com). The Linux build runs
in the Steam Runtime 3 SDK container and needs docker or podman. The header
of the script lists the steps and options.

Every release has a branch `release/<version>`. A patch release is built on
its own branch and keeps the saves and Archipelago games of the release
before it working.

### Control channel

`--control <PORT>` (development builds) opens a line-based text protocol on
`127.0.0.1:<PORT>`, so a script can drive a running game. Each command gets
one response line, `ok ...` or `error <reason>`. Commands: `press`, `hold` and
`release` with the button names of the input scripts, `wait <ticks>`,
`screenshot <path>`, `state` and `quit`. [lifestream/src/control.rs](./lifestream/src/control.rs)
lists the keys of the `state` response.

```bash
./target/debug/lifestream --skip-intro --control 7777 &
tools/control.sh 7777 "press ok"
tools/control.sh 7777 "wait 30"
tools/control.sh 7777 "screenshot /tmp/a.png"
tools/control.sh 7777 state

# Without the helper script
exec 3<>/dev/tcp/127.0.0.1/7777; echo "state" >&3; read -r line <&3; echo "$line"
```

### Build profiles

| Profile | Use |
| --- | --- |
| `dev` | Default development build with optimized code |
| `dev-fast` | Faster rebuilds: engine crates unoptimized, dependencies optimized. Do not use it to check performance |
| `release` | Distributable build |
| `perf-release` | Release build with ThinLTO and debug symbols for sampling profilers such as `perf` or `samply` |

### Viewers

The scene crates have standalone viewers for development:

```bash
# Battle viewer: formations, commands and effects
cargo run -p lifestream-battle --example battle_stage --features dev-tools -- --help

# Field model viewer
cargo run -p lifestream-field --example field_model --features dev-tools -- --help
```

### Tools

The `tools` binary inspects and checks the game data, dumps field scripts,
runs the script VMs without the engine, generates the tables that only the
executable holds and runs smoke tests:

```bash
cargo run -p tools -- --help
cargo run -p tools -- field-vm dump --field md1stin
cargo run -p tools -- vfs check --fields
```

[tools/README.md](./tools/README.md) describes every command.

The `lgp` binary extracts an LGP archive into a folder and creates an archive
from a folder:

```bash
cargo run -p lgp -- extract ./ff7/battle/battle.lgp
cargo run -p lgp -- create battle.lgp battle
```

## Repository layout

| Path | Content |
| --- | --- |
| [crates/](./crates/README.md) | Library crates: parsers, virtual file system, game state, script VMs, the engine core and the scene crates |
| [lifestream/](./lifestream/README.md) | Game executable |
| [tools/](./tools/README.md) | Inspection, generation and smoke test commands |
| [lgp/](./lgp/src/main.rs) | LGP archive extraction and creation |
| [randomizer/](./randomizer/README.md) | Randomizer definition and field patches |
| [apworld/](./apworld/lifestream/__init__.py) | Archipelago world of the randomizer |
| [test2/](./test2/README.md) | Experimental compiler and decompiler of the modding languages |
| [api/](./doc/stream-api.md) | Generated description of the stream API and an example overlay |
| [doc/](./doc/README.md) | Player documentation and file format documentation |

## Reporting issues

Report bugs, differences to the original game and feature requests on the
[issues page](../../issues). Search the open issues first, and add to an
existing issue instead of opening a duplicate.

- **Differences to the original game:** describe what Lifestream does and
  what the original game does instead. Add screenshots of both if you can.
- **Bugs:** describe what happened, what you expected and the steps that lead
  to the bug. Add screenshots if you can.
- **Feature requests:** describe the feature and why you want it.

Name the Lifestream version, the operating system, the game release (2013 or
Steam Edition) and the game language. For randomizer games, also add the
share code of the seed. A save file from just before the problem helps a lot.

## Contributing

Lifestream does not accept pull requests for bug fixes or features for now.
Report them as issues instead. Pull requests that fix translations are
welcome. [CONTRIBUTING.md](./CONTRIBUTING.md) describes the code rules, the
documentation style and the checks to run before a change.

## License

Lifestream is licensed under the [MIT License](./LICENSE).

## Disclaimer

This project is not affiliated with or endorsed by Square Enix. Final Fantasy
VII is a registered trademark of Square Enix Holdings Co., Ltd.

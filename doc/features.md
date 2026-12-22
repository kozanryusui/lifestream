# Features

This page lists what Lifestream adds to the original PC release and where it
behaves differently on purpose. The [randomizer](randomizer.md) has its own
page.

## Options window

The title screen has an `Options` entry. In the game, Assist on the top rows
of Config opens the same window. Left and Right change a value; Cancel
closes the window. Lifestream saves the settings at once.

| Setting | Values |
| --- | --- |
| Display | Windowed, Borderless (the current monitor at desktop resolution) |
| Aspect ratio | 4:3, 16:10, 16:9, 21:9, 32:9, Monitor (the whole window) |
| Resolution | Sizes of the aspect ratio from 640x480 up to 5120x2160, limited to sizes that fit the monitor. Not used in Borderless |
| Anti-aliasing | Off, 2x, 4x, 8x, limited to what the graphics card supports |
| Frame rate | Unlimited (follows vsync), Original (30 frames per second, 15 in battles before the result screen) |
| Stream API | Off, Read only, Read and actions. OK copies the access token. See [stream-api.md](stream-api.md) |
| Language | English, French, German, Spanish, Japanese |

The defaults are Windowed, 4:3, 1280x960, 2x anti-aliasing, Unlimited and
no stream API.
The game logic runs at 30 updates per second with each frame rate setting.

A language change applies at the next scene change. A language that the
installation does not have plays the error sound and shows a message.

## Analog movement

On the field, the left stick moves the character relative to the camera. The
tilt of the stick sets the speed, from walking to running. The stick has
priority over the direction buttons. Scripts that check the facing of the
character see the nearest of the eight button directions, so scenes and
puzzles work as in the original.

On the world map, the tilt of the stick also sets the speed.

## Character rename

Assist on the Status screen of the party menu opens the name entry for the
character on the screen. All playable characters can get a new name at any
time.

## New Game+

When a save exists from after the party reunion at the bottom of the
Northern Crater, Left and Right on the `NEW GAME` row of the title screen
select `NEW GAME+`. A save browser shows the saves that qualify. After the
selection, a window sets what carries over to the new game; all toggles start
off:

| Toggle | Carries over |
| --- | --- |
| Equipment | Weapons and armor |
| Accessories | Accessories |
| Materia | Materia with its AP |
| Items | Items, without key items |
| Gil | Gil |
| Sources | Stat bonuses of the Sources |
| Levels | Level, experience and base stats |
| Limits | Learned limit breaks |

Cloud, Barret, Tifa, Aerith, Red XIII and Cid always carry over. Yuffie, Cait
Sith and Vincent carry over when the save has them in the PHS. A character
gets the carried progress when they join; Cloud gets it at the start. Item
counts stop at 99, and materia that does not fit is lost.

Randomizer saves do not qualify for New Game+.

## Credits

After the ending credits, Lifestream returns to the title screen. The
original quits instead; `--credits-quit` restores that.

## Command-line options

| Option | Effect |
| --- | --- |
| `GAME_PATH` | Installation folder. Without it, Lifestream uses the folder of the last successful start, then the default Steam libraries |
| `--skip-intro` | Skips the attract sequence before the title screen |
| `--save-dir <DIR>` | Folder of the save files |
| `--load-native <FILE>:<SLOT>` | Loads a save slot (1 to 15) at the start |
| `--window-size <W>x<H>` | Window size until the next change in Options |
| `--no-vsync` | Turns vsync off; uses a full processor core |
| `--credits` | Plays the ending and the credits |
| `--credits-quit` | Quits after the credits |

`--help` lists every option.

## Preferences

Lifestream stores the preferences in `preferences.json` in the user
configuration folder: `~/.config/lifestream` on Linux and
`%APPDATA%\lifestream` on Windows. The file holds the volumes, the controller
and keyboard bindings, the graphics settings, the language and the last
installation folder. Saves do not change it.

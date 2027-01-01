# Randomizer

The randomizer shuffles the items of the game over its locations: chests,
gifts, boss drops, shops and more. It plays on its own, or as a game of an
[Archipelago](https://archipelago.gg) multiworld. A logic makes sure that
every seed can be finished.

Every area that holds items can be reached in a randomizer game, and every
boss can be encountered.
Areas open under different conditions than in the original, such as keys,
vehicles or party members. In your first games, use the reachable checks of
the tracker (see [Playing](#playing)) to learn which conditions open which
areas.

The randomizer and its Archipelago connection are English only for now. They
do not change vanilla games.

## Starting a game

On the title screen, Right on the `NEW GAME` row selects `RANDOMIZER`. The
options window opens with a page per topic and a Seed page:

- The topic pages set the options, as listed below.
- The Seed page sets the seed text, loads, saves and deletes presets, and
  copies or pastes a share code through the clipboard. A share code holds the
  seed and the options, so another player can generate the same game.
- Start generates the game and writes a spoiler log.

| File | Folder |
| --- | --- |
| Presets | `randomizer/presets` in the user configuration folder (`~/.config/lifestream` on Linux, `%APPDATA%\lifestream` on Windows) |
| Spoiler logs | `randomizer/spoilers/<seed>.txt` in the user data folder (`~/.local/share/lifestream` on Linux, `%APPDATA%\lifestream` on Windows) |

A randomizer game starts in Kalm or in another town (see [Start](#start)),
with the world in its late-game state. The start roster is available, all chocobo stables are
rented, and the scenes and tutorials that would block the way are done.

## Options

### Start

- Start location: Kalm (the default), another town, Sector 5 of Midgar, or a
  random one. With Random, a list below the option turns each location on or
  off for the draw. The spoiler log names the location.
- You own the area key of your start location from the beginning, so you can
  always come back in. In Sector 5 this is the Midgar Key. The gate between
  Sector 5 and the world map also needs the Key to Sector 5. With the
  Batteries and the Highwind, the Midgar Raid is a second way out and back.
- The Highwind waits near the start location. The Tiny Bronco waits on
  a shore that you can walk to, where there is one. The Buggy waits on the
  western continent, near a start there. The submarine waits at Junon.
- From some towns you can reach only a few locations without a vehicle, such
  as Mideel, Icicle Inn or Bone Village.

### Goals

| Goal | Condition |
| --- | --- |
| Sephiroth | Defeat Sephiroth at the bottom of the Northern Cave |
| Holy | Collect the needed Holy Materia fragments |
| Weapon Hunt | Defeat Emerald WEAPON, Ruby WEAPON, or both |
| Item Collection | Check a share of the locations |

With Find Huge Materia, the crater barrier stays closed until the needed
Huge Materia are found. Jenova Hunt, Boss Hunt, Holy Hunt, Item Hunt and
Looking for Friends add conditions that open the final descent: defeated
Jenova bosses, defeated bosses, Holy fragments, checked locations or found
party members.

### Locations

- The locations that hold random items: chests and events, boss drops,
  Emerald and Ruby WEAPON, enemy drops (once per enemy), shop checks, Gold
  Saucer minigame prizes and Huge Materia merges.
- Enemy Steals gives a reward for the first successful theft from each
  enemy type in random encounters. Steal, Mug and Steal As Well count.
  You keep the check if you escape. Scripted battles keep their usual
  steal rules. Enemy Drops remains a separate check.
  - Start with Materia puts Steal materia in your inventory.
  - Regular rolls each original steal slot until one succeeds. Enemies
    with no steal slots always give the reward on the first attempt.
    Guaranteed makes every eligible theft succeed.
- Enemy Morphs gives a separate reward the first time Morph deals the
  finishing blow to each eligible enemy type in random encounters, even
  if it normally gives no item. You keep the check if you escape.
  Ghost Ship still gives the Guide Book. Scripted battles keep their
  usual Morph rewards.
  - Start with Materia puts Morph materia in your inventory.
- Enemy Skills adds a check for each of the 24 skills. Win after an enemy
  uses the skill on the party to claim the reward. A battle message marks
  the first contact. The target needs no Enemy Skill materia. Select the
  check under Reachable to see where to find the enemy.
  Some skills require Manipulate or Master Command. For Chocobuckle, feed
  a level 16 or 36 Chocobo Mimett Greens and cast L4 Suicide on it.
  In Items mode, find L4 Suicide as an item first.
- Boss shuffle starts another boss in each boss fight. If Emerald and Ruby
  WEAPON hold random items, two options, off by default, let them take part.
  They can then stand in an early boss fight, so keep the level scaling on.
  Enemy shuffle swaps the random encounters with each other. The Ghost Ship
  below Junon stays in place, because it holds the Guide Book.
- The sale of the villa in Costa del Sol is a location, unless you turn it
  off. The villa is then sold from the start.
- Shop stock keeps the goods of the shops, changes them within their kind or
  lets any shop sell anything.
- Town keys, dungeon keys and the Midgar key lock areas until their key
  arrives. A locked way shows the key that opens it, such as "Locked. The
  Mythril Mine Key opens it.".
- Entrance shuffle: the world map entrances of towns and dungeons lead into
  other towns and dungeons. When you leave, you come out at the entrance you
  went in by. An area keeps its key: the entrance that leads to it needs that
  area's key. The start location, Midgar, the Chocobo Farm and the vehicle
  entrances stay in place. Junon and Costa del Sol take you in on foot only. The desert
  entrance of the Corel Prison takes the Buggy or the gold chocobo: it leads
  to an area that has no other way in, and you leave on the vehicle that you
  came with. The spoiler log lists where each entrance leads.

### Balance

- Experience, gil and AP gains in percent.
- Enemy stats and boss stats in percent, each for its own fights.
- Encounter rate: how often random battles start, from 0 to 500 percent in
  steps of 10. At 0 percent no random battles start, so the enemy checks,
  the battle count checks of the old man's house and the wild chocobos leave
  the game.
- Level scaling: enemies scale toward a level that rises with the items
  received from checks (the default), or toward the highest level of the
  recruited characters. Two options set how far weaker and stronger enemies
  move toward the scaling level, from Off to 100 percent in steps of 5
  (default 100). Further options limit the scaling for strong enemies, for the last
  bosses and for Emerald and Ruby WEAPON. An option, on by default, lets the
  EXP, AP and gil of battles follow the scaled enemy levels. Above level 50,
  EXP growth follows the cost of gaining a level more closely. Scaled Battle
  Square rounds keep double HP and use the same attack stats as field fights.
  Hold both page buttons to forfeit a round and its BP.
- Sense works even on enemies with 30,000 HP or more.

### Party

- The characters that can join, including Cloud and Sephiroth. Characters
  outside the start roster are items to find.
- The starting character, Cloud by default, and the size and other members of
  the start roster. Each can be fixed or random.
- Limit breaks as in the original, as items, as progressive items or as a
  random start set.
- Random equipment when characters join, starting materia and random AP.
  Random equipment strength selects Low, Medium or High once per game.
- Enemy Skill has three modes. Normal starts each materia empty. Random
  gives each materia a fixed number of random skills or a count from zero
  to the selected maximum. Both modes allow learning in battle. Items puts
  all 24 skills in the item pool and disables learning in battle. Each skill
  you find applies to all current and future Enemy Skill materia.
- The copies of Master Command, Master Magic and Master Summon in the pool.
- Extended items: equipment that the original game does not have.

Equipment comes from checks, shops and the start equipment only: enemies never
drop it, and Steal and Morph do not give it. An enemy that holds only equipment
shows "Nothing to steal".

### Extras

- Encounter toggle, off by default: a button turns random battles off and on
  while you walk on a field or the world map. It is F1 or R2 (RT) unless you
  change it in the button settings of Config. A sword with a red cross in
  the bottom left corner shows that they are off. Scripted battles and the
  battle traps still start. Your save keeps the setting. With this option on,
  R2 no longer changes the camera of the world map; L2 still does. Like most
  options, it changes where the items of a seed are.
- Traps: a share of the items are traps that play sounds, cause Sadness or
  Fury, cut the party's HP or reset the limit gauges. Each trap has its own
  weight. The traps that are off by default:
  - Frog, Mini, Poison, Slow and Confusion act on the party in the current
    battle, or in the next battle if none runs.
  - Gil Tax takes half of your gil.
  - AP Drain takes a quarter of the AP of every materia's current level, but
    no materia loses a level.
  - Reverse Controls swaps the movement directions on the field and the world
    map for 30 seconds.
  - Encounter starts a random battle at the next place with random battles.
  - Tonberry starts a Master Tonberry battle that you cannot escape from, at
    the next place with random battles.

  Traps that wait for their moment are kept in your save.
- Death Link (Archipelago games only): a game over of yours ends the games of
  the linked players, and their game overs end yours. In a battle the party
  dies; elsewhere the game over screen opens. A death that arrives on the
  title or the game over screen has no effect.
- Shuffle music: each song that repeats plays another song that repeats. Songs
  that play once stay, because scenes take their timing from them.
- Shuffle sounds: each sound plays another sound, also in the menus. Looping
  sounds, long sounds and short sounds each change among themselves.
- The music and sound shuffles do not change the items or the logic.
- Hints: some townspeople name a progression item and its location. A share
  of the hints are jokes. Hints do not work yet.

## Playing

- Items that you find show in the field dialog. Items from other worlds of an
  Archipelago game show in the top right corner.
- Keys, goal items and vehicles show in the key item menu.
- Assist on the party menu opens the tracker. It shows the goal progress
  with the level that scaled enemies move toward, the checks per area, the
  shuffled entrances that you found (open or locked) with their areas, the
  checks that you can reach, the enemies with drops and the stock of visited
  shops. The lists of reachable checks and enemies
  stay hidden until you open them. The reachable checks show where you can go
  with the items that you have. All lists follow the order of the story, with
  the world map first. An area without open checks is green.
- In the lists of reachable checks and enemies, Switch hides an entry or
  shows it again. Menu shows the hidden entries in grey, or omits them.
  Cyan marks offers you have seen in shops and at the GP and BP exchanges.
  Enemy details include field names for the screens where you can fight
  them. Use Page Up and Page Down to change tabs or page through a list.
- Cancel can skip the ending credits. After the credits, a statistics window
  shows the checks, the play time, the battles and the levels. Its
  "Not found" list shows the locations that you did not check, with their
  items; OK on a location shows the checks that lead to it.

### Party leader

The character in the first PHS slot leads the party: you walk the fields and
the world map as this character. A change in the PHS takes effect at once.
Order in the party menu changes only the battle order. Cloud does not have
to be in the party.

- Some characters wait at a place to help you, such as Barret below the Sector
  5 plate. When such a character leads the party, walk to the place to start
  the scene.
- Movies and some minigames still show Cloud.

## Changes to the original game

Some ways and conditions differ from the original game in a randomizer game:

- Don Corneo's mansion opens once you have Cloud, Tifa or Aerith and the three
  dress-up items. The first of them that you have wears the dress at the gate.
- The trapdoor in Don Corneo's mansion leads to Sector 7 whenever you use
  it.
- When you step onto the trapdoor in Don Corneo's bedroom, a question asks
  whether to drop down. No is the first choice. The question shows again
  only after you step off the trapdoor.
- With the Glacier Map, the sign at the entrance of the Great Glacier takes
  you to Holzoff's hut.
- Holzoff offers a shortcut back to the entrance of the Great Glacier. After
  you clear Gaea's Cliff, he also offers a shortcut to the entrance of the
  Whirlwind Maze.
- The man next to the back exit of Icicle Inn lets you leave the town that
  way.
- The snowboard ride from Icicle Inn to the Great Glacier is off. You
  enter the Great Glacier from the world map; the Snowboard opens nothing.
- The Special Battle of the Battle Square in the Gold Saucer opens once you
  find Cloud and his Ultima Weapon. Cloud fights it alone, whoever leads the
  party.
- Diamond WEAPON appears once you have all Huge Materia items.
- The old man in the cave near Junon gives both of his checks at once when
  the last two digits of your battle count are the same, whether they are
  even or odd.

## Archipelago

1. Download `lifestream-<version>-archipelago-apworld.zip` from the
   [releases page](../../../releases), extract it and copy
   `lifestream.apworld` into the `custom_worlds` folder of Archipelago. The
   apworld of a release belongs to the game of the same release. To build it
   from source instead, run
   `cargo run -p tools -- randomizer apworld`; the command writes
   `randomizer/generated/lifestream.apworld`.
2. Create a player YAML file. The Options Creator of the Archipelago launcher
   shows the options with the pages and help texts of the game. Then generate
   the multiworld with Archipelago. The option names of the YAML file are the
   keys of
   [randomizer/data/options.toml](../randomizer/data/options.toml).
3. In Lifestream, select `ARCHIPELAGO` on the `NEW GAME` row of the title
   screen. Enter the server, the port, the slot name and the password, then
   Connect. The game starts when the connection is made.

A materia in the bottom right corner shows the connection: green when
connected, yellow while connecting, red when disconnected. The game stays
playable without a connection. Checks made offline go to the server after the
next connection, and loading a save connects with its login again.

A room can get a new port, for example when archipelago.gg starts it again.
Open Config, press Assist for Options, and select `Archipelago` there. Change
the server, the port or the password, then Connect. The slot name cannot
change, and the room must have the seed of your game. The next save keeps the
new values.

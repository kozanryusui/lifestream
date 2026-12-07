# Field command reference

This reference lists every command of the `field 1` language. The
[field manual](FIELD.md) explains the execution model, syntax, types, and
control flow that these entries rely on. The
[opcode index](#opcode-index) at the end maps every native instruction to its
source form.

The future command registry generates this reference. Until it exists, this
file is the registry specification. Keep each row in the format below.

## Notation

| Column | Content |
| --- | --- |
| Command | The dotted command name. |
| Arguments | `name: type`. A `*` after the type means the argument also accepts a variable of that type. `= v` is the default; arguments without a default are required. `a \| b` lists choices. `{p \| q}` means exactly one of the argument groups p and q. |
| Timing | `continues`: the next statement runs in the same turn. `waits: X`: the script stays at this command until X. `starts`: continues; a separate wait command observes completion. |
| Behavior | What the command does. The notes below each table give details. |
| Native | The native instructions. [LOWERING.md](LOWERING.md#field-encodings) lists which form the compiler selects. |
| Status | `enabled`, `provisional (Rxx)`, `blocked (Rxx)`, or `absent`. See [statuses](COMMON.md#statuses). |

Argument types:

| Type | Values |
| --- | --- |
| `u8`, `u16`, `i16`, `u24`, `u32`, `character` | See [types](FIELD.md#types). |
| `bool` | `true`, `false` |
| `entity` | An entity name from the entity list in `field.toml` |
| `entry` | An entry name of the target entity. See [entries](FIELD.md#entries). |
| `party_slot` | `0` (leader), `1`, `2` (followers) |
| `window` | A `.window` name or `0` to `3` |
| `model`, `clip`, `text`, `track`, `state`, `layer`, `palette`, `matrix`, `table`, `object` | Field-local names from the field configuration |
| `item`, `materia`, `sound`, `movie`, `field`, `formation`, `shop`, `tutorial` | Native ID of a catalog asset of that kind. See [scopes](FIELD.md#scopes). |
| `angle` | Degrees, multiple of 1.40625. Each angle argument has a `_steps` twin in 256-step turn units: `facing` and `facing_steps`. `angle` and `steps` form the pair for `face` and `turn`. |
| `easing` | `instant`, `linear`, `cosine` |
| `rgb8`, `rgb5` | See [units](FIELD.md#units). |

Unless a section says otherwise, the subject of a command is the entity that
executes it.

## Scheduling and values

| Command | Arguments | Timing | Behavior | Native | Status |
| --- | --- | --- | --- | --- | --- |
| `script.replace` | `entry: entry`, `priority: 0..7` | Continues at the entry | Ends the entity's running entries above `priority` and continues at `entry` instead. | `RETTO` | enabled |
| `wait` | `frames: u16` | waits: frames | Waits `frames` frames. | `WAIT` | enabled |
| `random.byte` | `into: u8` | continues | Stores a random number from 0 to 255. | `RANDOM` | enabled |
| `random.seed` | `value: u8*` | continues | Sets where the random numbers start. | `RDMSD` | enabled |
| `word.compose` | `into: u16 \| i16`, `low: u8*`, `high: u8*` | continues | Stores `high * 256 + low`. | `TWOBYTE` | enabled |
| `sine`, `cosine` | `angle: i16*`, `scale: i16*`, `offset: i16*`, `into: i16` | continues | Stores the sine or cosine of `angle`, times `scale`, plus `offset`. | `SIN`, `COS` | enabled |
| `host.signal` | `id: u16` | continues | Reports `id` to the host. | `SIGNAL` | enabled |
| `host.query` | `query: u16`, `into: u8` | continues | Stores the host answer of `query`; 0 when the host has none. | `QUERY` | enabled |

- `host.signal` and `host.query` are Lifestream commands on opcode bytes that
  the original game does not use. Only Lifestream patches use them: the host
  maps the ids to its own events and state, for example randomizer locations
  and conditions. The original game does not run them.
- Requests are the statements `request`, `start`, and `call`. See
  [requests](FIELD.md#priorities). Their target and priority are fixed. A
  `party[n]` target resolves to its entity when the request runs. An empty
  party slot gives no request.
- `script.replace` ends the executing entity's invocations above the
  requested priority, makes that priority active, and continues at the
  entry. Use it to change behavior permanently; use a request for work that
  returns.
- `random.byte` reads a fixed table of random numbers, so `% N` of the
  result is not exactly even.
- `sine` stores `sin(angle) * scale + offset / 4096`, and `cosine` the
  same with the cosine. `angle` has 4096 steps per turn.
- `return`, `nop`, conditions, jumps, assignments, and arithmetic are
  statements. See the [manual](FIELD.md#control-flow).

## Models, interaction, and control

| Command | Arguments | Timing | Behavior | Native | Status |
| --- | --- | --- | --- | --- | --- |
| `model.bind` | `model: model` | continues | Gives the entity a model. Use it in `init`. | `CHAR` | enabled |
| `character.bind` | `character: character` | continues | Ties the entity to a party character. | `PC` | enabled |
| `model.visible` | `value: bool` | continues | Shows or hides the entity's model. | `VISI` | enabled |
| `collision.enabled` | `value: bool` | continues | Makes other actors collide with the entity, or not. | `SOLID` | enabled |
| `interaction.enabled` | `value: bool` | continues | Lets the player talk to the entity, or not. | `TLKON` | enabled |
| `interaction.radius` | `value: u16*` | continues | Sets how close the player must be to talk to the entity. | `TALKR`, `TLKR2` | enabled |
| `collision.radius` | `value: u8*` | continues | Sets the size of the entity for collisions. | `SLIDR` | enabled |
| `player.control` | `entity: entity` | continues | Makes the player's input move this entity's actor. | `CC` | enabled |
| `player.enabled` | `value: bool` | continues | Allows or stops the player's movement input. | `UC` | enabled |
| `movement.slip` | `value: bool` | continues | Limits sliding along walls. | `SLIP` | enabled |
| `facing.lock` | `value: bool` | continues | Stops scripted turns of the actor. | `FCFIX` | enabled |

- `model.bind` creates the entity's actor with the named model. Bind models in
  init code. The init order of model bindings can decide the default player
  actor; make the choice explicit with `player.control`.
- `character.bind` associates the actor with a party character. The game can
  then hide followers, disable their collision and interaction until a
  scene shows them.
- Visibility, collision, and interaction are independent. They last until a
  command changes them or the field reloads. An interactive entity needs a
  `talk` entry.
- Radii are field units at field scale 512; the game multiplies them by field
  scale / 512. Model binding can overwrite them; set radii after
  `model.bind`.
- `player.control` selects the actor that player input moves. The actor must
  have a model.
- `player.enabled(value=false)` stops movement input. It does not stop menus,
  dialogue, or scripts. Talk and line triggers do not fire while it is false.
- `movement.slip(value=true)` restricts wall sliding. It changes collision
  response only.
- `facing.lock` stops scripted turns of the actor. It does not stop movement.

## Party and roster

| Command | Arguments | Timing | Behavior | Native | Status |
| --- | --- | --- | --- | --- | --- |
| `party.add` | `character: character` | continues | Adds a character to the party. | `PRTYP` | enabled |
| `party.remove` | `character: character` | continues | Removes a character from the party. | `PRTYM` | enabled |
| `party.set` | `members: (character* \| keep \| empty, character* \| keep \| empty, character* \| keep \| empty)` | continues | Sets all three party members at once. | `PRTYE`, `SPTYE` | enabled |
| `party.read` | `into: (character, character, character)` | continues | Stores the three party members. | `GTPYE` | enabled |
| `party.member.read` | `party_slot: party_slot`, `into: character` | continues | Stores the character in a party slot of the menu order. | `GETPC` | enabled |
| `roster.available` | `character: character`, `value: bool` | continues | Makes a character available in the party selection screen, or not. | `MMBUD` | enabled |
| `roster.lock`, `roster.unlock` | `character: character` | continues | Locks or unlocks a character in the party selection screen. | `MMBLK`, `MMBUK` | enabled |
| `party.split` | `first: (x: i16*, y: i16*, facing: angle*)`, `second: (...)`, `frames: u8` 1..255 | waits: both followers moved and turned | Moves the two followers away from the leader to their positions. | `SPLIT` | enabled |
| `party.join` | `frames: u8` 1..255 | waits: both followers arrived and hidden | Moves the two followers back to the leader and hides them. | `JOIN` | enabled |

- `party.add` makes the character available and puts them in the first free
  field-party slot. With a full party, it replaces slot 2. Adding a member
  who is already present refreshes the actor bindings.
- `party.remove` clears the matching slot. It does not move the other
  members.
- `party.set` with `keep` keeps the current member of that position;
  `empty` empties it.
- `party.read` writes `empty` for empty slots. `party.member.read` reads the
  menu party order, which can differ from the field party order.
- Roster availability decides who the party selection screen offers. It does
  not change the party or place a model. A roster lock keeps the party
  selection screen from moving the character. Both are saved.
- `party.split` moves followers 1 and 2 from the leader to their targets,
  then turns them. The game controls player movement during the split and
  restores the previous setting after it. `party.join` turns the followers to
  the leader, moves them there, and hides them. Both need the follower models
  and their stand, walk, and run clips. `frames` is the native movement
  duration; turns add to the total time.

## Position and movement

| Command | Arguments | Timing | Behavior | Native | Status |
| --- | --- | --- | --- | --- | --- |
| `place` | `{x: i16*, y: i16*, z: i16*, triangle: u16* \| point}` | continues | Puts the actor at a position at once. | `XYZI`, `XYI`, `XYZ` | enabled |
| `position.read` | `{entity: entity \| party_slot: party_slot}`, `into: (i16, i16, i16, u16)` or `into: (i16, i16)` | continues | Stores the position of an actor. | `AXYZI`, `PXYZI`, `GETAXY` | enabled |
| `triangle.read` | `entity: entity`, `into: u16` | continues | Stores the walkmesh triangle that an actor stands on. | `GETAI` | enabled |
| `move` | `{x: i16*, y: i16* \| point \| entity: entity \| party_slot: party_slot}`, `animation: automatic \| keep = automatic`, `facing: follow \| keep = follow` | waits: arrival | Walks the actor to a position or to another actor. | `MOVE`, `FMOVE`, `CMOVE`, `MOVA`, `PMOVA` | enabled |
| `move.speed` | `{per_256_frames: u16* \| units_per_second: decimal}` | continues | Sets the walking speed of the actor. | `MSPED` | enabled |
| `jump` | `x: i16*`, `y: i16*`, `triangle: i16*`, `frames: u16*` | waits: landing | Jumps the actor to a position in `frames` frames. | `JUMP` | enabled |
| `ladder` | `x: i16*`, `y: i16*`, `z: i16*`, `triangle: u16*`, `clip: clip`, `facing: angle`, `advance: up \| down \| left \| right`, `slowdown: u8 = 1` | waits: end of the climb | Lets the player climb a ladder to a position. | `LADER` | enabled |
| `offset` | `x: i16*`, `y: i16*`, `z: i16*`, `easing: easing`, `frames: u16*` | starts | Moves the drawn model away from the actor's position, over `frames` frames. | `OFST` | enabled |
| `offset.wait` | | waits: offset complete | Waits until `offset` is done. | `OFSTW` | enabled |

- `place` needs `z`, `triangle`, or both. With `triangle` and no `z`, the
  height comes from the triangle. With `z` and no `triangle`, the triangle
  stays unchanged. The change is visible to later instructions at once.
- `position.read` with four destinations reads X, Y, Z, and triangle; with two
  it reads X and Y. `party_slot` supports only the four-value form. An
  unresolved party actor writes zeros.
- `move` walks toward the target with collision. It does not find a path
  around obstacles; use waypoints. A target that cannot be reached, or a speed
  of zero, keeps the script waiting. `move(point=)` uses only X and Y.
- `animation=keep` keeps the current animation instead of walking or
  running; `facing=keep` keeps the facing. `animation=automatic` with
  `facing=keep` is an error. Entity and party targets follow the moving
  target until they touch it.
- `move.speed` persists on the entity. `per_256_frames=1024` moves 1024 field
  units in 256 frames, 120 units per second, at field scale 512.
- `jump` follows the game's parabola to the target triangle. The game
  computes the height from the duration.
- `ladder` starts player-driven climbing. `advance` names the button that
  climbs toward the end; its opposite climbs back. Non-player actors climb at a
  fixed rate. Do not use it as a cutscene climb.
- `offset` moves the drawn model relative to its position. Collision stays
  at the position. `instant` needs no `frames`.

## Facing

| Command | Arguments | Timing | Behavior | Native | Status |
| --- | --- | --- | --- | --- | --- |
| `face` | `{angle: angle* \| entity: entity \| character: character}` | continues | Turns the actor at once to an angle, an entity, or a character. | `DIR`, `DIRA`, `PDIRA` | enabled |
| `turn` | `{angle: angle*, easing: linear \| cosine \| entity: entity \| party_slot: party_slot}`, `frames: u8` 1..255, `direction: clockwise \| counterclockwise \| closest` | waits: turn complete | Turns the actor to an angle or toward another actor in `frames` frames. | `TURNGEN`, `TURA`, `PTURA` | enabled |
| `turn.unwrapped` | `target: i16*`, `frames: u8`, `easing: linear \| cosine` | waits: turn complete | Turns the actor to `target`, which can be more than one full turn away. | `TURN` | enabled |
| `turn.wait` | | waits: turn complete | Waits until a turn is done. | `TURNW` | enabled |
| `facing.read` | `{entity: entity \| party_slot: party_slot}`, `into: u8` | continues | Stores the facing of an actor. | `GETDIR`, `PGTDR` | enabled |

- `face(entity=)` computes the direction once. `face(character=)` uses the
  character's actor; if the character has no actor, it faces the party
  leader.
- `turn(entity=)` and `turn(party_slot=)` compute the target angle when the
  turn starts and use cosine easing. They do not track a moving target.
- `turn.unwrapped` turns from the current facing to `target` without
  wrapping it to one turn. `target` counts 256 steps per turn, so values
  outside 0 to 255 add full turns: stock `target=0x400` spins four times.
  The sign of `target - facing` selects the direction.
- `turn.wait` has no effect after a turn command, because turns already wait.
  Stock scripts contain it.
- `facing.read` writes 256-step units. Use the value with `steps=`.

## Animation

| Command | Arguments | Timing | Behavior | Native | Status |
| --- | --- | --- | --- | --- | --- |
| `animation.loop` | `clip: clip`, `slowdown: u8 = 1` | continues | Selects the looping animation of the actor. | `DFANM` | enabled |
| `animation.play` | `clip: clip`, `first: u8`, `last: u8`, `slowdown: u8 = 1`, `completion: resume_loop \| hold = resume_loop`, `wait: bool = true` | `wait=true`: waits: last frame shown; else starts | Plays an animation once, all of it or a range of frames. | `ANIME1`, `ANIME2`, `ANIM!1`, `ANIM!2`, `CANIM1`, `CANIM2`, `CANM!1`, `CANM!2` | enabled |
| `animation.wait` | | waits: one-shot complete | Waits until the animation that plays once is done. | `ANIMW` | enabled |
| `animation.stop` | | continues | Stops the animation. | `ANIMB` | enabled |
| `animation.base_rate` | `per_16_frames: u16*` | continues | Sets the animation speed of the actor. | `ASPED` | enabled |
| `animation.action` | `action: stand \| walk \| run`, `clip: clip`, `slowdown: u8 = 1` | continues | Sets the animation for standing, walking, or running. | `CCANM` | enabled |

- A **loop clip** repeats. A **one-shot** plays once. Each actor has a
  selected loop clip and at most one active one-shot.
- `animation.loop` selects the loop clip. Without an active one-shot it
  starts at once. During a one-shot it changes the clip that resumes
  afterward. Loops never complete, so `animation.wait` is not a timer.
- `animation.play` without `first` and `last` plays the full clip. With
  them, it plays the inclusive frame range, counted from zero. `first` must not
  exceed `last`, and both must exist in the clip.
- `completion=resume_loop` returns to the loop clip. `completion=hold` keeps
  the last frame until another animation command.
- `slowdown` divides the actor's base rate. `animation.base_rate` sets that
  base: `per_16_frames=16` is one animation frame per field frame.
- `animation.action` sets the clip that automatic movement uses for standing,
  walking, or running. `model.bind` and other scripts can replace it.

## Dialogue and windows

| Command | Arguments | Timing | Behavior | Native | Status |
| --- | --- | --- | --- | --- | --- |
| `window.layout` | `window: window`, `x: i16`, `y: i16`, `width: u16`, `height: u16` | continues | Sets the position and size of a window for the next text. | `WINDOW` | enabled |
| `window.resize` | `window: window`, `x: i16`, `y: i16`, `width: u16`, `height: u16` | continues | Like `window.layout`, and closes the text that the window shows. | `WSIZW` | enabled |
| `window.move` | `window: window`, `x: i16`, `y: i16` | continues | Moves a window. | `WMOVE` | enabled |
| `window.style` | `window: window`, `style: normal \| borderless \| transparent`, `confirm: bool = true` | continues | Sets the look of a window, and whether the player closes it. | `WMODE` | enabled |
| `window.reset` | `window: window` | continues | Resets a window to its defaults. | `WREST` | enabled |
| `window.rows` | `window: window`, `count: u8` | continues | Sets the height of a window to `count` lines. | `WROW` | enabled |
| `window.close` | `window: window`, `wait: bool = true` | `wait=true`: waits: closed; else continues | Closes a window. | `WCLS`, `WCLSE` | enabled |
| `dialog.show` | `window: window`, `text: text` | waits: confirmed and closed | Shows a text and waits until it closes. | `MESSAGE` | enabled |
| `dialog.choice` | `window: window`, `text: text`, `first: u8`, `last: u8`, `into: u8` | waits: row selected | Shows a text whose lines `first` to `last` are choices, and stores the chosen line. | `ASK` | enabled |
| `dialog.parameter` | `window: window`, `index: u8`, `value: u8* \| u16*` | continues | Sets a value that a text shows. | `MPARA`, `MPRA2` | enabled |
| `window.number` | `window: window`, `value: u32*`, `digits: u8` | continues | Sets the number that `window.special(mode=number)` shows. | `WNUMB` | enabled |
| `window.special` | `window: window`, `mode: none \| clock \| number`, `x: u8`, `y: u8` | continues | Shows a number or the countdown timer in a window. | `WSPCL` | enabled |
| `timer.set` | `hours: u8*`, `minutes: u8*`, `seconds: u8*` | continues | Sets the countdown timer. | `STTIM` | enabled |
| `window.color` | `corner: top_left \| top_right \| bottom_left \| bottom_right`, `color: rgb8*` | continues | Sets the color of a corner of all windows. | `SWCOL` | enabled |
| `window.color.read` | `corner: ...`, `into: (u8, u8, u8)` | continues | Stores the color of a window corner. | `GWCOL` | enabled |

Subject: the window slot. Windows are shared by all entities.

- Window positions and sizes are logical field pixels.
- `window.layout` sets the rectangle for the next text. `window.resize` also
  closes an open dialogue in the slot, so the next text reopens with the new
  rectangle. `window.rows` sets the height to `count * 16 + 9` pixels.
- `window.style(confirm=false)` skips the end-of-text confirmation.
- `dialog.show` waits while the slot is busy, then shows the text and waits
  until it closes. It does not lock player movement; use `player.enabled`.
- `dialog.choice` makes rows `first` to `last` selectable, counted from zero,
  and writes the chosen row. It disables player movement during the choice
  and restores the previous setting afterward.
- `dialog.parameter` with a variable binds the variable, not its value: the
  window shows the value at display time. Texts read parameters with
  `{variable:decimal}`, `{variable:hex}`, or `{variable:padded}`.
- `window.special(mode=number)` shows the `window.number` value;
  `mode=clock` shows the countdown timer. `x` and `y` are pixels inside the
  window.
- `timer.set` changes the game's countdown timer. Other game systems read it.
- Window colors are saved in the configuration and affect every window.

## Inventory, gil, materia, and HP

| Command | Arguments | Timing | Behavior | Native | Status |
| --- | --- | --- | --- | --- | --- |
| `inventory.add`, `inventory.remove` | `item: item`, `count: u8*` | continues | Adds or removes items. | `STITM`, `DLITM` | enabled |
| `inventory.count` | `item: item`, `into: u8` | continues | Stores how many of an item the party has. | `CKITM` | enabled |
| `inventory.clear` | | continues | Removes all items. | `SPECIAL CLITM` | enabled |
| `inventory.fill` | | continues | Adds 99 of every item, as far as there is room. | `SPECIAL FLITM` | enabled |
| `gil.add`, `gil.remove` | `amount: u32*` | continues | Adds or removes gil. | `GOLDU`, `GOLDD` | enabled |
| `gil.read` | `into: u32` | continues | Stores the party's gil. | `CHGLD` | enabled |
| `materia.add` | `materia: materia`, `ap: u24*` | continues | Adds a materia with `ap` AP. | `SMTRA` | enabled |
| `materia.remove` | `materia: materia`, `ap: u24*`, `count: u8` | continues | Does nothing on PC. | `DMTRA` | enabled |
| `materia.fill` | | continues | Adds one of every materia. | `SPECIAL FLMAT` | enabled |
| `party.hp.add`, `party.hp.remove` | `party_slot: party_slot`, `amount: u16*` | continues | Adds or removes HP of a party member. | `HPUP`, `HPDWN` | enabled |
| `party.mp.add`, `party.mp.remove` | `party_slot: party_slot`, `amount: u16*` | continues | Adds or removes MP of a party member. | `MPUP`, `MPDWN` | enabled |
| `party.restore` | | continues | Restores HP and MP of the party. | `HMPMAX1`, `HMPMAX2`, `HMPMAX3` | enabled |
| `characters.restore` | | continues | Restores HP and MP of every character and removes their status changes. | `MHMMX` | enabled |

- Items include weapons, armor, and accessories. Adding equipment does not
  equip it. No message, fanfare, or flag comes with these commands.
- Inventory and gil follow the game's capacity limits. Removal cannot go
  below zero. Test the stock before removal when a purchase needs it.
- `materia.add` creates a materia in the inventory with the given AP. The
  materia's capacity rules restrict the AP values.
- `materia.remove` has no effect on PC: the game's removal helper does
  nothing. Stock `blackbg4` uses it twice.
- `inventory.fill` adds 99 of each item id 0 to 511 in order, up to 99 per
  stack, to the matching stack or the first free of the 320 slots. Ids
  without a free slot are dropped, so with an empty inventory ids 320 and
  above are not added.
- `materia.fill` adds materia ids 0 to 79 with 0 AP to the first free of the
  200 stock slots, also unused ids. It also unlocks two categories of the
  Magic menu.
- HP and MP changes act on a field-party slot. The game rebuilds the
  member's equipment stats first. Additions stop at the maximum, removals at
  zero. Status stays unchanged.
- `party.restore` adds 10000 HP and MP to every active party member, up to the
  maxima. Status stays unchanged.
- `characters.restore` restores HP and MP of every character and clears
  their status.

## Camera and screen

| Command | Arguments | Timing | Behavior | Native | Status |
| --- | --- | --- | --- | --- | --- |
| `camera.player` | | continues | Makes the camera follow the player again. | `SCRCC` | enabled |
| `camera.center` | `{entity: entity \| party_slot: party_slot \| player: true}`, `easing: easing`, `frames: u16*` | starts | Scrolls the camera to an actor or the player. | `SCRLA`, `SCRLP`, `SCRLC` | enabled |
| `camera.scroll` | `x: i16*`, `y: i16*`, `easing: easing`, `frames: u16*` | starts | Scrolls the camera to a position. | `SCR2D`, `SCR2DL`, `SCR2DC` | enabled |
| `camera.wait` | | waits: scroll complete | Waits until the camera scroll is done. | `SCRLW` | enabled |
| `camera.height` | `offset: i16*`, `easing: easing`, `frames: u8*` | starts | Raises or lowers the point that the camera follows. | `VWOFT` | enabled |
| `camera.shake` | `x_amplitude: u8*`, `x_frames: u8*`, `y_amplitude: u8*`, `y_frames: u8*` | starts | Shakes the screen. | `SHAKE` | enabled |
| `camera.shake.stop` | | continues | Stops the screen shake. | `SHAKE` | enabled |
| `fade` | `color: rgb8*`, `mode: mode`, `step: u8` 1..255, `progress: u8 = 0` | starts | Fades the screen to or from a color. | `FADE` | enabled |
| `fade.black` | | continues | Makes the screen black at once. | `FADE` | enabled |
| `fade.tint` | `color: rgb8*`, `blend: subtract \| multiply`, `frames: u16*` | starts | Tints the screen with a color over `frames` frames. | `NFADE` | enabled |
| `fade.clear` | | continues | Ends any fade or tint. | `NFADE` | enabled |
| `fade.wait` | | waits: fade complete | Waits until a fade is done. | `FADEW` | enabled |
| `map.visible` | `value: bool` | continues | Shows or hides the field. | `MPDSP` | enabled |

Subject: global.

- `camera.player` restores normal following of the player actor and snaps
  to it inside the field bounds.
- `camera.center(player=true)` captures the player actor when it starts. Later
  `player.control` changes do not retarget it. Entity scrolls stay inside the
  field bounds; `camera.scroll` uses screen-scroll coordinates and can show
  empty edges.
- `instant` easing needs no `frames`. A new camera command replaces the
  running one.
- `camera.height` adds `offset` (field units; positive is up) to the
  height of the point that the camera follows, so the scene moves down on
  screen. With `linear` or `cosine` easing, the start and target offsets
  must be 0 to 255; `instant` takes any `i16`.
- `camera.shake` shakes the screen on each axis that has arguments; give
  both arguments of an axis or none. Each
  swing goes to a random offset of up to `amplitude` pixels, alternating in
  direction, in `frames + 1` frames. `camera.shake.stop` eases back to 0.
- `fade` adds `step` progress units per frame; `progress` is the start phase.
  Another fade replaces the running one. `mode` selects the overlay:

  | Mode | Overlay |
  | --- | --- |
  | `reveal`, `cover` | Color, blended |
  | `reveal_add`, `cover_add` | Color, added to the scene |
  | `reveal_inverse`, `cover_inverse` | Nothing on PC |
  | `reveal_inverse_add`, `cover_inverse_add` | Inverse color, added to the scene |

  `reveal` modes fade the overlay out; `cover` modes fade it in.
- `fade.black` stops drawing the field scene at once; windows still draw.
  `fade.clear` ends any fade and shows the scene again.
- `fade.tint` moves the tint color linearly from the current tint to
  `color` over `frames` frames. `subtract` subtracts the color from the
  scene; `multiply` darkens the scene by `1 - color`. On PC, `multiply`
  uses only the red channel. `fade.wait` waits until
  `frames` frames have passed.
- `map.visible(value=false)` hides the field presentation, normally around
  movies.

## Backgrounds and palettes

| Command | Arguments | Timing | Behavior | Native | Status |
| --- | --- | --- | --- | --- | --- |
| `background.show`, `background.hide` | `state: state`, `bit: u8*` 0..7 | continues | Shows or hides a set of background tiles. | `BGON`, `BGOFF` | enabled |
| `background.rotate` | `state: state`, `direction: left \| right` | continues | Shifts the visible tile sets of a background state by one. | `BGROL`, `BGROL2` | enabled |
| `background.clear` | `state: state` | continues | Hides all tile sets of a background state. | `BGCLR` | enabled |
| `background.scroll` | `layer: 2 \| 3`, `x: i16*`, `y: i16*` | continues | Scrolls a background layer. | `BGSCR` | enabled |
| `background.depth` | `layer: 2 \| 3`, `value: i16*` | continues | Sets the depth of a background layer. | `BGPDH` | enabled |
| `background.movie` | `value: bool` | continues | Shows the field movie in the background, or not. | `BGMOVIE` | enabled |
| `palette.store` | `source: palette`, `destination: palette`, `first: u8 = 0`, `count: u16` | continues | Copies colors from a visible palette to a working palette. | `STPAL`, `STPLS` | enabled |
| `palette.load` | `source: palette`, `destination: palette`, `first: u8 = 0`, `count: u16` | continues | Copies colors from a working palette to a visible palette. | `LDPAL`, `LDPLS` | enabled |
| `palette.copy` | `source: palette`, `destination: palette`, `source_first: u8 = 0`, `destination_first: u8 = 0`, `count: u16` | continues | Copies colors between working palettes. | `CPPAL`, `CPPAL2` | enabled |
| `palette.add` | `source: palette`, `destination: palette`, `first: u8 = 0`, `count: u16`, `offset: rgb5*` | continues | Adds a color to colors of a working palette. | `ADPAL`, `ADPAL2` | enabled |
| `palette.multiply` | `source: palette`, `destination: palette`, `first: u8 = 0`, `count: u16`, `factors: (decimal, decimal, decimal)` | continues | Multiplies colors of a working palette. | `MPPAL`, `MPPAL2` | enabled |
| `palette.cycle` | `source: palette`, `destination: palette`, `pivot: u8`, `last: u8` | continues | Rotates colors of a working palette. | `RTPAL` | enabled |

Subject: global.

- A background state is a named byte. Each bit shows a set of tiles. `show`
  sets a bit and `hide` clears it; other bits stay. States change pictures
  only, not the walkmesh or exits.
- `rotate` shifts the eight bits by one and wraps the outgoing bit. `clear`
  sets the byte to zero.
- `scroll` offsets are pixels. `depth` sets the drawing depth of the layer;
  changing it can change which actors the layer hides.
- Palettes: **active** palettes are visible; **working** palettes are
  scratch copies. `store` copies active to working, `load` copies working to
  active and makes it visible. `add`, `multiply`, `copy`, and `cycle` change
  working palettes only. Ranges must stay inside 256 entries.
- `palette.add` clamps the result channels to 0..31.
- `palette.multiply` factors are multiples of 1/64, from 0 to 255/64.
  Transparent colors stay transparent.
- `palette.cycle` can duplicate a boundary color. With `pivot=4, last=15`,
  it copies source 0..11 to destination 4..15, then source 11..15 to
  destination 0..4; the second copy overwrites destination 4.

## Model appearance and lighting

| Command | Arguments | Timing | Behavior | Native | Status |
| --- | --- | --- | --- | --- | --- |
| `eyes.blink` | `value: bool` | continues | Lets the model blink, or not. | `BLINK` | enabled |
| `eyes.set` | `left: open \| closed`, `right: open \| closed` | continues | Opens or closes the model's eyes. | `KAWAI` | enabled |
| `eyes.reset` | | continues | Opens both eyes and lets the model blink again. | `KAWAI` | enabled |
| `eyes.manual` | | continues | Stops the blinking and keeps the eyes as they are. | `KAWAI` | enabled |
| `model.translucent` | `value: bool` | continues | Makes the model see-through, or not. | `KAWAI` | enabled |
| `model.objects` | `visibility: ((object, bool), ...)` | continues | Shows or hides parts of the model. | `KAWAI` | enabled |
| `lighting.ambient` | `offset: (i16, i16, i16)` -255..255 | continues | Brightens or darkens the model. | `KAWAI` | enabled |
| `lighting.matrix.store` | `matrix: matrix` | continues | Selects a lighting setup of the model. | `KAWAI` | enabled |
| `lighting.matrix.step` | | continues | Applies the selected lighting setup in every frame. | `KAWAI` | enabled |
| `lighting.tween` | `start: (i16, i16, i16)`, `target: (i16, i16, i16)`, `step: (i16, i16, i16)` | continues | Sets a change of the model's lighting color. | `KAWAI` | enabled |
| `lighting.step` | | continues | Plays the lighting change. | `KAWAI` | enabled |
| `water.splash` | `threshold: i16`, `tint: (i16, i16, i16)`, `control: u8` | continues | Tints the model below the water line. | `KAWAI` | enabled |
| `water.splash.step` | | continues | Keeps the tint and draws splashes in every frame. | `KAWAI` | enabled |
| `model.visuals.stop` | | continues | Stops the running model visual. | `KAWAI` | enabled |
| `shine.initialize`, `shine.step`, `shine.reset` | | continues | Starts, plays, and ends a shine on the model. | `KAWAI` | enabled |
| `model.visuals.reset` | | continues | Resets the model visuals. | `KAWAI` | enabled |
| `model.visuals.wait` | | waits: latest visual job complete | Waits until the model visual is done. | `KAWAIW` | enabled |

- The model must have the eye textures, objects, and lighting data the
  command uses. Binding validation checks this.
- `model.objects` applies assignments in list order; a later duplicate wins.
- `lighting.ambient` adds signed per-channel offsets.
- `lighting.matrix.store` stores the named directional and color matrix of
  the model's lighting configuration; `lighting.matrix.step` applies the
  stored matrix in each frame until another visual command replaces it.
- `lighting.tween` stores a start, a target, and a per-frame step for each
  color channel. A positive step toward a negative target counts down. `lighting.step` applies the current value, advances it,
  and completes when all three channels reach their targets.
- `water.splash` tints the model below the water `threshold` and
  `water.splash.step` reapplies the tint and draws splashes in each frame.
  Both keep the visual job running, so `model.visuals.wait` waits until
  another visual command replaces them.
- `model.visuals.stop` ends the running visual job and completes at once.
- `eyes.manual` stops the automatic blinking without changing the eyes.
- Each model has one visual job. A visual command replaces the running job:
  a running tween, matrix, splash, or shine stops being stepped.

## Music and sound

| Command | Arguments | Timing | Behavior | Native | Status |
| --- | --- | --- | --- | --- | --- |
| `music.play` | `track: track`, `previous: pause \| keep = pause` | continues | Plays a music track. | `MUSIC`, `MUSVT`, `CMUSC` | enabled |
| `music.battle` | `track: track` | continues | Sets the music of later battles. | `BMUSC` | enabled |
| `music.after_battle` | `track: track` | continues | Sets the music that plays after a battle. | `FMUSC` | enabled |
| `music.lock` | `value: bool` | continues | Keeps the music from changing, or allows it again. | `MULCK` | enabled |
| `music.playing` | `into: u8` | continues | Stores 1 while music plays, else 0. | `CHMST` | enabled |
| `music.crossfade` | `track: track`, `audio_ticks: u16*` | continues | Changes to another track with a crossfade. | `CMUSC` | enabled |
| `music.volume` | `value: u8*` 0..127 | continues | Sets the music volume. | `AKAO`, `AKAO2` | enabled |
| `music.volume.fade` | `from: u8*` (optional), `target: u8*`, `audio_ticks: u16*` | continues | Changes the music volume over time. | `AKAO`, `AKAO2` | enabled |
| `music.pause`, `music.resume` | | continues | Pauses or resumes the music. | `AKAO`, `AKAO2` | enabled |
| `music.balance` | `value: u8*` | continues | Sets the music balance. Has no effect on PC. | `AKAO`, `AKAO2` | enabled |
| `music.balance.fade` | `target: u8*`, `audio_ticks: u16*` | continues | Changes the music balance over time. Has no effect on PC. | `AKAO`, `AKAO2` | enabled |
| `music.stop` | | continues | Stops the music. | `AKAO`, `AKAO2` | enabled |
| `audio.pause`, `audio.resume` | | continues | Pauses or resumes music and sounds. | `AKAO`, `AKAO2` | enabled |
| `sound.play` | `sound: sound`, `pan: left \| center \| right \| u8* = center`, `channel: 1..4 = 1` | continues | Plays a sound. | `SOUND`, `AKAO`, `AKAO2` | enabled |
| `sound.play_group` | `sounds: (sound, ...)` 1..4, `pan: ... = center` | continues | Plays up to four sounds at once. | `AKAO`, `AKAO2` | enabled |
| `sound.menu` | `sound: sound` | continues | Plays a menu sound. | `AKAO`, `AKAO2` | enabled |
| `sound.volume`, `sound.pan`, `sound.tempo` | `channel: 1..4 \| all`, `value: u8*` | continues | Sets the volume, pan, or speed of a sound channel. | `AKAO`, `AKAO2` | enabled |
| `sound.volume.fade`, `sound.pan.fade` | `channel: 1..4 \| all`, `target: u8*`, `audio_ticks: u8*` | continues | Changes the volume or pan of a sound channel over time. | `AKAO`, `AKAO2` | enabled |
| `sound.tempo.fade` | `channel: 1..4 \| all`, `target: u8*`, `audio_ticks: u8*` | continues | Changes the speed of a sound channel over time. | `AKAO`, `AKAO2` | enabled |
| `sound.pause`, `sound.resume` | | continues | Pauses or resumes the sounds. | `AKAO`, `AKAO2` | enabled |
| `audio.nop` | `value: u8*` | continues | Does nothing. | `AKAO`, `AKAO2` | enabled |

Subject: global.

- Tracks are field-local music slots that the field configuration binds to
  songs. A track that resolves to song 0 stops music.
- `music.play` also stores the post-battle track. `previous=keep` does not
  pause the previous track.
- While `music.lock` is true, `music.play`, `music.crossfade`, and the volume
  commands do nothing. Unlock before a selection that must play.
- `music.battle` sets the music of later battles. `music.after_battle` sets
  the track that a battle returns to without playing it. Field changes reset
  part of the music state; battles keep it.
- Audio commands start the change and continue. Use `wait` to pause the
  script for the duration.
- `music.stop` stops the streamed and the MIDI music.
- Sound effect fades take a duration of 0 to 255 audio ticks.
- `music.playing` writes 1 while streamed music plays or the MIDI player is
  playing, else 0.
- `music.balance` and `music.balance.fade` have no effect on PC. Stock
  scripts use them; Lifestream applies the balance.
- `audio.nop` does nothing. Stock `fship_25` entity 4 uses it once.
- Volume is 0..127; 127 is full volume. Pan is 0 (left) to 127 (right); 64 is
  center.
- `sound.play` on a channel replaces the sound on that channel. It does not
  wait for the sound to end. `sound.play_group` plays its sounds on channels
  1 to 4 in order.
- `sound.menu` plays on the system channel.
- `sound.tempo` changes speed and pitch. The compiler checks that the value
  maps to the driver's quantized rates.
- `audio.pause` pauses music and sound. It does not pause the field, scripts,
  or movies.

## Battles and movies

| Command | Arguments | Timing | Behavior | Native | Status |
| --- | --- | --- | --- | --- | --- |
| `battle.start` | `formation: formation` | waits: battle returns | Starts a battle and waits until it ends. | `BATTLE` | enabled |
| `battle.result` | `into: u16` | continues | Stores how the last battle ended. | `BTRLD` | enabled |
| `battle.encounters` | `value: bool` | continues | Allows or stops random battles. | `BTLON` | enabled |
| `battle.table` | `table: table` | continues | Selects the random battles of the field. | `BTLTB` | enabled |
| `battle.mode` | `preemptive: bool`, `escape: bool`, `rewards: bool`, `victory_music: bool`, `victory_pose: bool`, `game_over: bool`, `arena: bool`, `timer: bool` | continues | Sets the rules of later battles. | `BTLMD`, `BTMD2` | enabled |
| `battle.lock` | `value: bool` | continues | Keeps the selected battle and music, and stops world map battles. | `SPECIAL BTLLCK` | enabled |
| `movie.prepare` | `movie: movie` | continues | Selects a movie. | `PMVIE` | enabled |
| `movie.play` | | waits: movie end | Plays the selected movie. | `MOVIE` | enabled |
| `movie.frame` | `into: u16` | continues | Stores the frame that the movie shows. | `MVIEF` | enabled |
| `movie.camera` | `value: bool` | continues | Lets the movie move the field camera, or not. | `MVCAM` | enabled |
| `movie.skip` | `value: bool` | continues | Lets the player skip movies, or not. | `SPECIAL MVLCK` | enabled |

Subject: global.

- `battle.start` closes dialogue windows, starts the formation, and waits
  until the battle returns. Defeat can end in game over instead, depending
  on `battle.mode`.
- `battle.result` values: victory 0, defeat 1, timeout 2, escape 8. Test
  them as bits.
- `battle.encounters` switches random battles. It does not affect
  `battle.start`.
- `battle.mode` sets all switches at once, so all are required.
- `battle.lock` keeps the selected formation and music and rejects world
  battle requests. It resets when a field loads.
- `movie.prepare` selects a movie with the release's disc mapping.
  `movie.play` plays the prepared movie; without one, it plays nothing.
- `movie.frame` reads the current frame. Another entity can poll it while
  the movie plays.
- `movie.camera(value=true)` lets the movie camera track drive the field
  camera.

## Fields, exits, and trigger lines

| Command | Arguments | Timing | Behavior | Native | Status |
| --- | --- | --- | --- | --- | --- |
| `field.enter` | `field: field`, `x: i16`, `y: i16`, `triangle: i16`, `facing: angle` | waits: transition | Leaves for another field. | `MAPJUMP` | enabled |
| `world.enter` | `arrival: u8` 1..64 | waits: transition | Leaves for the world map. | `MAPJUMP` | enabled |
| `field.preload` | `field: field` | continues | Does nothing on PC. | `PMJMP` | enabled |
| `field.preload.wait` | | waits: never on PC | Never ends on PC. | `PMJMP2` | enabled |
| `field.previous` | `into: u16` | continues | Stores the field that the player came from. | `LSTMP` | enabled |
| `exit.enabled` | `value: bool` | continues | Allows or stops the field exits. | `MPJPO` | enabled |
| `triangle.lock` | `triangle: u16`, `value: bool` | continues | Blocks or frees a walkmesh triangle. | `IDLCK` | enabled |
| `line.set` | `start: (x: i16*, y: i16*, z: i16*)`, `end: (x: i16*, y: i16*, z: i16*)` | continues | Gives the entity a trigger line. | `LINE`, `SLINE` | enabled |
| `line.enabled` | `value: bool` | continues | Switches the entity's trigger line on or off. | `LINON` | enabled |
| `game.disc` | `value: u8` | waits: requested disc available | Asks for a game disc. | `DSKCG` | enabled |

- `field.enter` records the current field as the previous field, loads the
  destination, and places the player there. Position values belong to the
  destination field. The current field's entities unload; no later statement
  runs.
- `field.preload` has no effect on PC. It is a loading hint of the console
  release.
- `field.preload.wait` never completes on PC. The compiler warns when new
  code uses it.
- `field.previous` writes the map number. The catalog provides named map
  constants for comparisons.
- `exit.enabled(value=false)` stops automatic exit lines. `field.enter` still
  works.
- `triangle.lock` changes shared walkmesh state. Locked triangles can stop
  scripted movement.
- `line.set` gives the executing entity a trigger line in field units. Only
  entities with a line fire the `cross`, `near`, `enter`, and `leave`
  entries.
- `game.disc` sets the disc selector and waits until the matching disc
  volume is available.
- `world.enter` leaves the field for the world map. Map list ids 1 to 64
  (`wm0` to `wm63`) are world arrivals, not fields. The world's `system`
  event reads the arrival as `arrival_destination` and places the player
  for it.

## Menus, tutorials, and game settings

| Command | Arguments | Timing | Behavior | Native | Status |
| --- | --- | --- | --- | --- | --- |
| `menu.open` | `screen: main \| save \| party_select \| credits`, `mode: u8 = 0` (party_select only) | waits: menu closed | Opens the main menu, the save screen, the party selection, or the credits. | `MENU` | enabled |
| `menu.open` | `screen: shop`, `shop: shop` | waits: menu closed | Opens a shop. | `MENU` | enabled |
| `menu.open` | `screen: name`, `character: character` | waits: menu closed | Opens the name entry for a character. | `MENU` | enabled |
| `menu.enabled` | `value: bool` | continues | Lets the player open the menu, or not. | `MENU2` | enabled |
| `materia.yuffie_steal`, `materia.yuffie_return` | | waits: next frame | Takes away or gives back the materia that Yuffie steals. | `MENU 0x0F`, `0x10` | enabled |
| `loadout.return` | `character: character` | waits: next frame | Moves the materia and accessory of a character to the stock. | `MENU 0x11` | enabled |
| `loadout.store_cloud`, `loadout.restore_cloud` | | waits: menu step complete | Saves and removes Cloud's equipment and the party, or restores them. | `MENU 0x12`, `0x13` | enabled |
| `movie.stop` | | waits: next frame | Stops the field movie. | `MENU 0x14` | enabled |
| `party.bike_damage` | | waits: next frame | Reduces the party's HP by the damage taken in the bike game. | `MENU 0x15` | enabled |
| `materia.check_mastered`, `materia.give_master` | `category: magic \| summon \| command \| bahamut` | waits: next frame | Checks for or trades in mastered materia of a category. | `MENU 0x16`, `0x17` | enabled |
| `levels.cache` | | waits: next frame | Stores the characters' levels for the final battle. | `MENU 0x18` | enabled |
| `menu.sync` | | waits: next frame | Does nothing; waits one frame. | `MENU 0x19` | enabled |
| `tutorial.start` | `tutorial: tutorial` | waits: tutorial closed | Plays a menu tutorial. | `TUTOR` | enabled |
| `minigame.start` | `game: bike \| chocobo_race \| snowboard \| condor \| submarine \| speed_square \| snowboard_saucer`, `return: (field: field, x: i16, y: i16, triangle: u16, facing: angle)` | waits: never; the field loads `return` afterward | Starts a minigame; the game returns to a field afterward. | `MINIGAME` | enabled |
| `game.over` | | waits: never returns | Ends the game. | `GAMEOVER` | enabled |
| `field.name` | `text: text` | continues | Sets the location name of the save screen and the menu. | `MPNAM` | enabled |
| `character.name` | `character: character`, `text: text` | continues | Sets the name of a character. | `SPECIAL SPCNM` | enabled |
| `text.speed` | `value: u8*` | continues | Sets the text speed. | `SPECIAL SMSPD` | enabled |
| `text.speed.read` | `into: u8` | continues | Stores the text speed. | `SPECIAL GMSPD` | enabled |
| `player.marker` | `value: bool` | continues | Shows or hides the marker above the player. | `SPECIAL ARROW` | enabled |
| `game.reset_globals` | | continues | Resets the saved data for a new game. | `SPECIAL RSGLB` | enabled |

Subject: global.

- `menu.open` removes the field's dialogue windows, opens the menu, and waits
  until it closes. `shop` must be a shop the executable supports; a field
  script cannot register a new shop. `name` also accepts the target
  `chocobo`. The `party_select` mode selects the flow: 0 or 3 for three
  members, 1 or 2 for that many members, 4 or 5 for two groups, 6 or 7 for
  three groups of three, and 8 for three groups of two.
- `menu.enabled(value=false)` stops the player from opening the main menu.
  Scripts can still use `menu.open`.
- The `MENU` helpers close the dialogue windows like `menu.open`. "Available"
  characters are those in the party-select available mask.
  - `materia.yuffie_steal` collects up to 48 materia of the highest steal
    rank from the available characters' weapons and armor and then the
    stock, removes them, and writes them to the stolen-materia table.
    `materia.yuffie_return` puts each stolen materia into the first free
    socket of the available characters (record 8 down to 0), else into the
    stock; with a full stock it is lost. The table is not cleared.
  - `loadout.return` moves all materia of `character` to the stock (lost
    when the stock is full) and the accessory to the items. Weapon and armor
    stay.
  - `loadout.store_cloud` saves the party, Cloud's weapon, armor and
    materia, and stock materia 0..2, then removes them and sets Cloud's
    weapon to 0. `loadout.restore_cloud` restores the saved state.
  - `movie.stop` stops the playing field movie, also a looping one.
  - `party.bike_damage` scales each party member's HP by the remaining HP
    ratio of the bike game, at least 1 HP.
  - `materia.check_mastered` writes 1 to `bank5[0x6F]` when the available
    characters and the stock hold a mastered materia of every type in the
    category, else 0. `bahamut` only needs Bahamut and Neo Bahamut at any
    AP. `materia.give_master` removes one mastered materia of each type,
    without checking, and adds the master materia (Bahamut ZERO for
    `bahamut`, which removes nothing).
  - `levels.cache` copies the levels of the available characters (except
    Aerith) to `bank2[0xC4]` to `bank2[0xCB]`; the final battle AI reads
    them.
  - `menu.sync` does nothing and completes in the next frame.
- `tutorial.start` removes dialogue windows and waits until the tutorial's
  menu session closes. The tutorial's own language describes its input.
- `minigame.start` ends the field and starts the minigame. When it ends,
  the game loads the `return` field at that position. Each game reads its
  setup from saved
  memory and writes its results there; the field script writes the setup
  before the command.
- `field.name` sets the location name that the save and menu screens show. The
  text must fit the name length.
- `character.name` copies a text to the character's saved name, within the
  name length.
- `text.speed` writes the dialogue-speed setting of the configuration menu.
- `player.marker(value=false)` hides the hand marker above the player.
- `game.reset_globals` is the new-game reset: it clears the saved banks,
  restores their default bytes, sets the party to Cloud, clears the location
  name, restores the text speed, and resets the marker, music lock, movie
  skip, and camera switches. It does not clear the inventory.

## Opcode index

Each native instruction and its source form. The decompiler uses this table.
`absent` instructions have no source form; decompiling them is an error that
names the instruction.

| Byte | Native | Source | Status |
| --- | --- | --- | --- |
| `0x00` | `RET` | `return` | enabled |
| `0x01` | `REQ` | `request(entity.entry, priority=N)` | enabled |
| `0x02` | `REQSW` | `start(entity.entry, priority=N)` | enabled |
| `0x03` | `REQEW` | `call(entity.entry, priority=N)` | enabled |
| `0x04` | `PREQ` | `request(party[n].entry, priority=N)` | enabled |
| `0x05` | `PRQSW` | `start(party[n].entry, priority=N)` | enabled |
| `0x06` | `PRQEW` | `call(party[n].entry, priority=N)` | enabled |
| `0x07` | `RETTO` | `script.replace` | enabled |
| `0x08` | `JOIN` | `party.join` | enabled |
| `0x09` | `SPLIT` | `party.split` | enabled |
| `0x0A` | `SPTYE` | `party.set` with variables | enabled |
| `0x0B` | `GTPYE` | `party.read` | enabled |
| `0x0C` | unused | none | absent |
| `0x0D` | unused | none | absent |
| `0x0E` | `DSKCG` | `game.disc` | enabled |
| `0x0F 0xF5` | `SPECIAL ARROW` | `player.marker` | enabled |
| `0x0F 0xF6` | `SPECIAL PNAME` | none | absent |
| `0x0F 0xF7` | `SPECIAL GMSPD` | `text.speed.read` | enabled |
| `0x0F 0xF8` | `SPECIAL SMSPD` | `text.speed` | enabled |
| `0x0F 0xF9` | `SPECIAL FLMAT` | `materia.fill` | enabled |
| `0x0F 0xFA` | `SPECIAL FLITM` | `inventory.fill` | enabled |
| `0x0F 0xFB` | `SPECIAL BTLLCK` | `battle.lock` | enabled |
| `0x0F 0xFC` | `SPECIAL MVLCK` | `movie.skip` | enabled |
| `0x0F 0xFD` | `SPECIAL SPCNM` | `character.name` | enabled |
| `0x0F 0xFE` | `SPECIAL RSGLB` | `game.reset_globals` | enabled |
| `0x0F 0xFF` | `SPECIAL CLITM` | `inventory.clear` | enabled |
| `0x10` | `JMPF` | `goto`, `break`, `} else {` | enabled |
| `0x11` | `JMPFL` | `goto`, `break`, `} else {` (long) | enabled |
| `0x12` | `JMPB` | `loop @L`, `}` of `loop` | enabled |
| `0x13` | `JMPBL` | `loop @L`, `}` of `loop` (long) | enabled |
| `0x14` | `IFUB` | `if`, `goto ... unless` (u8) | enabled |
| `0x15` | `IFUBL` | `if`, `goto ... unless` (u8, long) | enabled |
| `0x16` | `IFSW` | `if`, `goto ... unless` (i16) | enabled |
| `0x17` | `IFSWL` | `if`, `goto ... unless` (i16, long) | enabled |
| `0x18` | `IFUW` | `if`, `goto ... unless` (u16) | enabled |
| `0x19` | `IFUWL` | `if`, `goto ... unless` (u16, long) | enabled |
| `0x1A` | `SIGNAL` | `host.signal` | enabled |
| `0x1B` | `QUERY` | `host.query` | enabled |
| `0x1C` | unused | none | absent |
| `0x1D` | unused | none | absent |
| `0x1E` | unused | none | absent |
| `0x1F` | unused | none | absent |
| `0x20` | `MINIGAME` | `minigame.start` | enabled |
| `0x21` | `TUTOR` | `tutorial.start` | enabled |
| `0x22` | `BTMD2` | `battle.mode` | enabled |
| `0x23` | `BTRLD` | `battle.result` | enabled |
| `0x24` | `WAIT` | `wait` | enabled |
| `0x25` | `NFADE` | `fade.tint`, `fade.clear` | enabled |
| `0x26` | `BLINK` | `eyes.blink` | enabled |
| `0x27` | `BGMOVIE` | `background.movie` | enabled |
| `0x28` | `KAWAI` | `eyes.*`, `model.translucent`, `model.objects`, `lighting.*`, `water.*`, `shine.*`, `model.visuals.*` | enabled |
| `0x29` | `KAWAIW` | `model.visuals.wait` | enabled |
| `0x2A` | `PMOVA` | `move(party_slot=)` | enabled |
| `0x2B` | `SLIP` | `movement.slip` | enabled |
| `0x2C` | `BGPDH` | `background.depth` | enabled |
| `0x2D` | `BGSCR` | `background.scroll` | enabled |
| `0x2E` | `WCLS` | `window.close(wait=true)` | enabled |
| `0x2F` | `WSIZW` | `window.resize` | enabled |
| `0x30` | `IFKEY` | `if key ... held` | enabled |
| `0x31` | `IFKEYON` | `if key ... pressed` | enabled |
| `0x32` | `IFKEYOFF` | `if key ... released` | enabled |
| `0x33` | `UC` | `player.enabled` | enabled |
| `0x34` | `PDIRA` | `face(character=)` | enabled |
| `0x35` | `PTURA` | `turn(party_slot=)` | enabled |
| `0x36` | `WSPCL` | `window.special` | enabled |
| `0x37` | `WNUMB` | `window.number` | enabled |
| `0x38` | `STTIM` | `timer.set` | enabled |
| `0x39` | `GOLDU` | `gil.add` | enabled |
| `0x3A` | `GOLDD` | `gil.remove` | enabled |
| `0x3B` | `CHGLD` | `gil.read` | enabled |
| `0x3C` | `HMPMAX1` | `party.restore` | enabled |
| `0x3D` | `HMPMAX2` | `party.restore` | enabled |
| `0x3E` | `MHMMX` | `characters.restore` | enabled |
| `0x3F` | `HMPMAX3` | `party.restore` | enabled |
| `0x40` | `MESSAGE` | `dialog.show` | enabled |
| `0x41` | `MPARA` | `dialog.parameter` (u8) | enabled |
| `0x42` | `MPRA2` | `dialog.parameter` (u16) | enabled |
| `0x43` | `MPNAM` | `field.name` | enabled |
| `0x44` | unused | none | absent |
| `0x45` | `MPUP` | `party.mp.add` | enabled |
| `0x46` | unused | none | absent |
| `0x47` | `MPDWN` | `party.mp.remove` | enabled |
| `0x48` | `ASK` | `dialog.choice` | enabled |
| `0x49` | `MENU` | `menu.open`, menu helpers | per command |
| `0x4A` | `MENU2` | `menu.enabled` | enabled |
| `0x4B` | `BTLTB` | `battle.table` | enabled |
| `0x4C` | unused | none | absent |
| `0x4D` | `HPUP` | `party.hp.add` | enabled |
| `0x4E` | unused | none | absent |
| `0x4F` | `HPDWN` | `party.hp.remove` | enabled |
| `0x50` | `WINDOW` | `window.layout` | enabled |
| `0x51` | `WMOVE` | `window.move` | enabled |
| `0x52` | `WMODE` | `window.style` | enabled |
| `0x53` | `WREST` | `window.reset` | enabled |
| `0x54` | `WCLSE` | `window.close(wait=false)` | enabled |
| `0x55` | `WROW` | `window.rows` | enabled |
| `0x56` | `GWCOL` | `window.color.read` | enabled |
| `0x57` | `SWCOL` | `window.color` | enabled |
| `0x58` | `STITM` | `inventory.add` | enabled |
| `0x59` | `DLITM` | `inventory.remove` | enabled |
| `0x5A` | `CKITM` | `inventory.count` | enabled |
| `0x5B` | `SMTRA` | `materia.add` | enabled |
| `0x5C` | `DMTRA` | `materia.remove` | enabled |
| `0x5D` | unused | none | absent |
| `0x5E` | `SHAKE` | `camera.shake`, `camera.shake.stop` | enabled |
| `0x5F` | `NOP` | `nop` | enabled |
| `0x60` | `MAPJUMP` | `field.enter`, `world.enter` | enabled |
| `0x61` | `SCRLO` | none | absent |
| `0x62` | `SCRLC` | `camera.center(player=true)` | enabled |
| `0x63` | `SCRLA` | `camera.center(entity=)` | enabled |
| `0x64` | `SCR2D` | `camera.scroll(easing=instant)` | enabled |
| `0x65` | `SCRCC` | `camera.player` | enabled |
| `0x66` | `SCR2DC` | `camera.scroll(easing=cosine)` | enabled |
| `0x67` | `SCRLW` | `camera.wait` | enabled |
| `0x68` | `SCR2DL` | `camera.scroll(easing=linear)` | enabled |
| `0x69` | `MPDSP` | `map.visible` | enabled |
| `0x6A` | `VWOFT` | `camera.height` | enabled |
| `0x6B` | `FADE` | `fade` | enabled |
| `0x6C` | `FADEW` | `fade.wait` | enabled |
| `0x6D` | `IDLCK` | `triangle.lock` | enabled |
| `0x6E` | `LSTMP` | `field.previous` | enabled |
| `0x6F` | `SCRLP` | `camera.center(party_slot=)` | enabled |
| `0x70` | `BATTLE` | `battle.start` | enabled |
| `0x71` | `BTLON` | `battle.encounters` | enabled |
| `0x72` | `BTLMD` | `battle.mode` | enabled |
| `0x73` | `PGTDR` | `facing.read(party_slot=)` | enabled |
| `0x74` | `GETPC` | `party.member.read` | enabled |
| `0x75` | `PXYZI` | `position.read(party_slot=)` | enabled |
| `0x76` | `PLUS!` | `x += v clamp` (u8) | enabled |
| `0x77` | `PLUS2!` | `x += v clamp_high` (i16) | enabled |
| `0x78` | `MINUS!` | `x -= v clamp` (u8) | enabled |
| `0x79` | `MINUS2!` | none | absent |
| `0x7A` | `INC!` | `x++ clamp` (u8) | enabled |
| `0x7B` | `INC2!` | `x++ clamp_high` (i16) | enabled |
| `0x7C` | `DEC!` | `x-- clamp` (u8) | enabled |
| `0x7D` | `DEC2!` | none | absent |
| `0x7E` | `TLKON` | `interaction.enabled` | enabled |
| `0x7F` | `RDMSD` | `random.seed` | enabled |
| `0x80` | `SETBYTE` | `x = v` (u8) | enabled |
| `0x81` | `SETWORD` | `x = v` (u16, i16) | enabled |
| `0x82` | `BITON` | `set f` | enabled |
| `0x83` | `BITOFF` | `clear f` | enabled |
| `0x84` | `BITXOR` | none | absent |
| `0x85` | `PLUS` | `x += v wrap` (u8) | enabled |
| `0x86` | `PLUS2` | `x += v wrap` (i16) | enabled |
| `0x87` | `MINUS` | `x -= v wrap` (u8) | enabled |
| `0x88` | `MINUS2` | `x -= v wrap` (i16) | enabled |
| `0x89` | `MUL` | `x *= v` (u8) | enabled |
| `0x8A` | `MUL2` | `x *= v` (i16) | enabled |
| `0x8B` | `DIV` | `x /= v` (u8) | enabled |
| `0x8C` | `DIV2` | `x /= v` (i16) | enabled |
| `0x8D` | `MOD` | `x %= v` (u8) | enabled |
| `0x8E` | `MOD2` | `x %= v` (i16) | enabled |
| `0x8F` | `AND` | `x &= v` (u8) | enabled |
| `0x90` | `AND2` | `x &= v` (u16, i16) | enabled |
| `0x91` | `OR` | `x \|= v` (u8) | enabled |
| `0x92` | `OR2` | `x \|= v` (u16, i16) | enabled |
| `0x93` | `XOR` | `x ^= v` (u8) | enabled |
| `0x94` | `XOR2` | none | absent |
| `0x95` | `INC` | `x++ wrap` (u8) | enabled |
| `0x96` | `INC2` | `x++ wrap` (i16) | enabled |
| `0x97` | `DEC` | `x-- wrap` (u8) | enabled |
| `0x98` | `DEC2` | `x-- wrap` (i16) | enabled |
| `0x99` | `RANDOM` | `random.byte` | enabled |
| `0x9A` | `LBYTE` | none | absent |
| `0x9B` | `HBYTE` | none | absent |
| `0x9C` | `2BYTE` | `word.compose` | enabled |
| `0x9D` | `SETX` | none | absent |
| `0x9E` | `GETX` | none | absent |
| `0x9F` | `SEARCHX` | none | absent |
| `0xA0` | `PC` | `character.bind` | enabled |
| `0xA1` | `CHAR` | `model.bind` | enabled |
| `0xA2` | `DFANM` | `animation.loop` | enabled |
| `0xA3` | `ANIME1` | `animation.play` | enabled |
| `0xA4` | `VISI` | `model.visible` | enabled |
| `0xA5` | `XYZI` | `place x, y, z, triangle` | enabled |
| `0xA6` | `XYI` | `place x, y, triangle` | enabled |
| `0xA7` | `XYZ` | `place x, y, z` | enabled |
| `0xA8` | `MOVE` | `move x, y` | enabled |
| `0xA9` | `CMOVE` | `move ... animation=keep, facing=keep` | enabled |
| `0xAA` | `MOVA` | `move(entity=)` | enabled |
| `0xAB` | `TURA` | `turn(entity=)` | enabled |
| `0xAC` | `ANIMW` | `animation.wait` | enabled |
| `0xAD` | `FMOVE` | `move ... animation=keep` | enabled |
| `0xAE` | `ANIME2` | `animation.play` | enabled |
| `0xAF` | `ANIM!1` | `animation.play(completion=hold)` | enabled |
| `0xB0` | `CANIM1` | `animation.play(first=, last=)` | enabled |
| `0xB1` | `CANM!1` | `animation.play(first=, last=, completion=hold)` | enabled |
| `0xB2` | `MSPED` | `move.speed` | enabled |
| `0xB3` | `DIR` | `face(angle=)` | enabled |
| `0xB4` | `TURNGEN` | `turn(angle=)` | enabled |
| `0xB5` | `TURN` | `turn.unwrapped` | enabled |
| `0xB6` | `DIRA` | `face(entity=)` | enabled |
| `0xB7` | `GETDIR` | `facing.read(entity=)` | enabled |
| `0xB8` | `GETAXY` | `position.read(entity=, into=(x, y))` | enabled |
| `0xB9` | `GETAI` | `triangle.read` | enabled |
| `0xBA` | `ANIM!2` | `animation.play(completion=hold)` | enabled |
| `0xBB` | `CANIM2` | `animation.play(first=, last=)` | enabled |
| `0xBC` | `CANM!2` | `animation.play(first=, last=, completion=hold)` | enabled |
| `0xBD` | `ASPED` | `animation.base_rate` | enabled |
| `0xBE` | unused | none | absent |
| `0xBF` | `CC` | `player.control` | enabled |
| `0xC0` | `JUMP` | `jump` | enabled |
| `0xC1` | `AXYZI` | `position.read(entity=)` | enabled |
| `0xC2` | `LADER` | `ladder` | enabled |
| `0xC3` | `OFST` | `offset` | enabled |
| `0xC4` | `OFSTW` | `offset.wait` | enabled |
| `0xC5` | `TALKR` | `interaction.radius` (u8) | enabled |
| `0xC6` | `SLIDR` | `collision.radius` | enabled |
| `0xC7` | `SOLID` | `collision.enabled` | enabled |
| `0xC8` | `PRTYP` | `party.add` | enabled |
| `0xC9` | `PRTYM` | `party.remove` | enabled |
| `0xCA` | `PRTYE` | `party.set` with literals | enabled |
| `0xCB` | `IFPRTYQ` | `if party contains` | enabled |
| `0xCC` | `IFMEMBQ` | `if roster contains` | enabled |
| `0xCD` | `MMBUD` | `roster.available` | enabled |
| `0xCE` | `MMBLK` | `roster.lock` | enabled |
| `0xCF` | `MMBUK` | `roster.unlock` | enabled |
| `0xD0` | `LINE` | `line.set` with literals | enabled |
| `0xD1` | `LINON` | `line.enabled` | enabled |
| `0xD2` | `MPJPO` | `exit.enabled` | enabled |
| `0xD3` | `SLINE` | `line.set` with variables | enabled |
| `0xD4` | `SIN` | `sine` | enabled |
| `0xD5` | `COS` | `cosine` | enabled |
| `0xD6` | `TLKR2` | `interaction.radius` (u16) | enabled |
| `0xD7` | `SLDR2` | none | absent |
| `0xD8` | `PMJMP` | `field.preload` | enabled |
| `0xD9` | `PMJMP2` | `field.preload.wait` | enabled |
| `0xDA` | `AKAO2` | `music.*`, `sound.*`, `audio.*` driver commands | per command |
| `0xDB` | `FCFIX` | `facing.lock` | enabled |
| `0xDC` | `CCANM` | `animation.action` | enabled |
| `0xDD` | `ANIMB` | `animation.stop` | enabled |
| `0xDE` | `TURNW` | `turn.wait` | enabled |
| `0xDF` | `MPPAL` | `palette.multiply(first=)` | enabled |
| `0xE0` | `BGON` | `background.show` | enabled |
| `0xE1` | `BGOFF` | `background.hide` | enabled |
| `0xE2` | `BGROL` | `background.rotate(direction=left)` | enabled |
| `0xE3` | `BGROL2` | `background.rotate(direction=right)` | enabled |
| `0xE4` | `BGCLR` | `background.clear` | enabled |
| `0xE5` | `STPAL` | `palette.store` | enabled |
| `0xE6` | `LDPAL` | `palette.load` | enabled |
| `0xE7` | `CPPAL` | `palette.copy` | enabled |
| `0xE8` | `RTPAL` | `palette.cycle` | enabled |
| `0xE9` | `ADPAL` | `palette.add` | enabled |
| `0xEA` | `MPPAL2` | `palette.multiply` | enabled |
| `0xEB` | `STPLS` | `palette.store(first=)` | enabled |
| `0xEC` | `LDPLS` | `palette.load(first=)` | enabled |
| `0xED` | `CPPAL2` | `palette.copy(source_first=, destination_first=)` | enabled |
| `0xEE` | `RTPAL2` | none | absent |
| `0xEF` | `ADPAL2` | `palette.add(first=)` | enabled |
| `0xF0` | `MUSIC` | `music.play` | enabled |
| `0xF1` | `SOUND` | `sound.play(channel=1)` | enabled |
| `0xF2` | `AKAO` | `music.*`, `sound.*`, `audio.*` driver commands | per command |
| `0xF3` | `MUSVT` | `music.play(previous=keep)` | enabled |
| `0xF4` | `MUSVM` | none | absent |
| `0xF5` | `MULCK` | `music.lock` | enabled |
| `0xF6` | `BMUSC` | `music.battle` | enabled |
| `0xF7` | unused | none | absent |
| `0xF8` | `PMVIE` | `movie.prepare` | enabled |
| `0xF9` | `MOVIE` | `movie.play` | enabled |
| `0xFA` | `MVIEF` | `movie.frame` | enabled |
| `0xFB` | `MVCAM` | `movie.camera` | enabled |
| `0xFC` | `FMUSC` | `music.after_battle` | enabled |
| `0xFD` | `CMUSC` | `music.play`, `music.crossfade` | enabled |
| `0xFE` | `CHMST` | `music.playing` | enabled |
| `0xFF` | `GAMEOVER` | `game.over` | enabled |

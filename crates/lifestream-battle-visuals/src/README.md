# Purpose

Define the visuals of battle actions: Limits, Magic, summons, items, throws and
enemy attacks, as effect scripts that the effect engine runs.

The crate builds against `lifestream_battle::authoring` only. Apps that run
battles add `BattleVisualsPlugin` next to `BattlePlugin`; keys without a
definition play the battle crate's placeholder.

# Responsibilities

- Map action effect keys, including aliases from other command families, to effect scripts.
- Declare each effect's assets and its tick behavior.
- Declare data that no archive member supplies as typed tables in `data` modules.

# Key Files

- [lib.rs](lib.rs) resolves cross-family aliases, routes the other keys to the family `script` functions and installs them through `BattleVisualsPlugin`. Its module docs state the rules that every definition shares.
- [limit/mod.rs](limit/mod.rs) groups the Limits by character.
- [magic/mod.rs](magic/mod.rs), [summon/mod.rs](summon/mod.rs), [enemy_skill/mod.rs](enemy_skill/mod.rs), [enemy/mod.rs](enemy/mod.rs), [throw/mod.rs](throw/mod.rs) and [item/mod.rs](item/mod.rs) group the other families; each family's `script` maps its selectors to scripts.
- [native.rs](native.rs) converts native coordinates and angles with the rounding variants that the definitions match.

# Integration Links

- [Effect engine](../../lifestream-battle/src/effect/README.md) describes how to write effect behaviors.
- [Dispatch](../../lifestream-battle/src/effect/dispatch/mod.rs) loads definitions for action requests; its `PLACEHOLDER` script stands in for keys without a definition.
- [Authoring API](../../lifestream-battle/src/authoring.rs) lists the types that definitions use.
- [Typed tables](../../lifestream-battle/src/effect/asset/table.rs) and the `gen effect-tables` command in [tools](../../../tools/README.md).

## Adding a definition

Place a new indexed definition in the family module of its primary command,
map its selector in that family's `script` function and map aliases from
other command families in [lib.rs](lib.rs). Limits sort into one module per character. Effect files open with
a timeline table that lists their ages. Native values
show their conversion beside the constant that uses them.

Data that only the game executable holds goes into a `data` module beside the
definition (`name/mod.rs` with `name/data.rs`), written by
`cargo run -p tools -- gen effect-tables`.

## Implemented effects

| Effect | Definition | Notes |
| --- | --- | --- |
| Summon start and party restoration (all summons) | [summon](summon/mod.rs) | `Summon` wraps each summon definition: party fade-out, sound `0x29` and the 15-frame cast delay before the definition's age 0; lock, status freeze and the drained restoration guard after it. |
| Shiva (summon 0x01) | [shiva](summon/shiva/mod.rs) | Picks one of two camera programs; the compiled breakup meshes are a typed table in its data module; two-pixel screen particles draw as point pools. Visual comparison remains pending. |
| Titan (summon 0x04) | [titan](summon/titan/mod.rs) | Capture projection, crop and generated receiver topology need visual comparison. |
| Leviathan (summon 0x06) | [leviathan](summon/leviathan/mod.rs) | Picks one of two camera programs; the compiled crest poses are a typed table in its data module. Visual comparison remains pending. |
| Choco/Mog, Ifrit, Ramuh, Kujata, Alexander, Phoenix, Hades (summons 0x00, 0x02, 0x03, 0x08, 0x09, 0x0a, 0x0c) | [summon](summon/mod.rs) | Compiled meshes and tables are typed tables in each summon's `data` module. Each module header lists its differences; visual comparison remains pending. |
| Bahamut (summon 0x07) | [bahamut](summon/bahamut/mod.rs) | The first-cast beam collapse and the ground wind's rotation kept between casts are not reproduced. |
| Neo Bahamut (summon 0x0b) | [neo_bahamut](summon/neo_bahamut/mod.rs) | Lifted arena, sky, sprites, rocks, breath and collapse; the receiver collapse follows the original's records through a fragment path. The breath tube follows the native matrix scale `(-w, w, -d)`. |
| Typhon (summon 0x0d) | [typhon](summon/typhon/mod.rs) | Wind tube and curved smoke (`typhon/tube.rs`, `typhon/smoke.rs`), arena-image fragments with rings (`typhon/fragment.rs`, compiled meshes in `typhon/data.rs`) and recipient falls (`typhon/fall.rs`). |
| Bahamut ZERO (summon 0x0e) | [bahamut_zero](summon/bahamut_zero/mod.rs) | Earth, flight, burst, charge, beam, skies, generated `EXP2` ground wave, streaks and bombs; the bomb table is a typed table in its data module. |
| Knights of the Round (summon 0x0f) | [knights](summon/knights/mod.rs) | Captured sunken arena (`knights/opening.rs`), knights replaying the compiled phase states (`knights/phase.rs`) with compiled impacts, hit sprites and children (`knights/strike.rs`), screen environment and the closing breakup through a fragment path. |
| Fat Chocobo (summon 0x10) | [fat_chocobo](summon/fat_chocobo.rs) | Choco/Mog's alternate outcome. The black rectangle is a depth backdrop at its native view depth; the shadow is the stage shadow mesh growing in X/Z; the model fades additively. |
| Odin (summons 0x05 and 0x11) | [odin_sword](summon/odin_sword/mod.rs), [odin_lance](summon/odin_lance/mod.rs) | Steel-bladed Sword splits keyed recipient images, draws the compiled blade with its snapshots, random recipient cameras, smoke and the ride-off shadow; Gunge Lance plays as the follow-up with the compiled cloud collapse, lance flight and stream smoke. |
| Vincent's form attacks (Limits 0x3f, 0x41, 0x43, 0x45, 0x4e) | [vincent](limit/vincent/mod.rs) | Beast Flare, Livewire, Nightmare and Satan Slam keep the original's child records and draw them at native points; the compiled meshes are typed tables in `data` modules. Satan Slam's second stage waits for the sequence's control-word signals. |
| Item-only trees (items 0x0c, 0x0f, 0x10, 0x14, 0x3e..0x45) | [item](item/mod.rs) | Echo Screen, Remedy, Smoke Bomb, Grenade and the Greens. Items 0x09, 0x0e, 0x29, 0x2a, 0x39, 0x3a and 0x3b alias enemy and magic trees in `find`. |
| Screen grid (magic 0x19) | [screen_grid](magic/screen_grid.rs) | Projection and centroid launch use the engine's pixel basis; visual comparison remains pending. |
| Fire, Blizzard, Bolt | [elemental](magic/elemental.rs) | Fire also serves item and enemy aliases. |
| Death (magic and item 0x18, Limit 0x3d) | [death](magic/death.rs) | Death Sentence expiry plays the single ending. Smoke uses separate records instead of the game's shared ring. |
| Restoration magic and items | [restoration](magic/restoration.rs) | Cure3 and Poisona select texture rows and palettes independently per particle. |
| Life, Life2 (magic 0x07, 0x08; enemy 0x90) | [life](magic/life.rs), [life2](magic/life2.rs) | Life's angel takes the source's facing plus a half turn; Life2's angel takes the facing of the recipient or the source. Angel Whisper (Enemy Skill 0x05) plays Life2's tree with a descending single-recipient variant. |
| ???? and Pandora's Box (Enemy Skill 0x10, 0x17) | [hatena](enemy_skill/hatena/mod.rs), [pandoras_box](enemy_skill/pandoras_box.rs) | The question mark is a typed mesh table split into textured and vertex-colored passes; Pandora's Box draws camera-local meshes and streaks, then breaks the captured screen into tiles through a fragment path. |
| Roulette (Enemy Skill 0x15) | [roulette](enemy_skill/roulette.rs) | The pointer cycles over the living targets bound at the start; the hand pass uses texel alpha. |
| Demi (magic 0x2a, item 0x38) | [demi](magic/demi.rs) | The trail moves in integer native steps from the source. |
| Demi2, Demi3 (magic 0x2b, 0x2c) | [demi2](magic/demi2.rs) | Demi3 draws its converging dark quad slivers with the polygon layer; grouped casts play GRAV5. |
| GRAV5 (grouped magic 0x2c) | [grav5](magic/grav5/mod.rs) | The mask-wide tree with compiled disc and wave meshes and a camera-ray mesh basis. |
| FAIGA3 (grouped magic 0x1d, item 0x1f) | [faiga3](magic/faiga3/mod.rs) | The compiled fire dome is a mesh table; grouped Firaga casts play it. |
| Comet, Comet2 (magic 0x2d, 0x2e; item 0x28; Toy Box limit 0x4c) | [comet](magic/comet.rs) | Each meteor draws the stage `KAGE.DAT` shadow on the ground; meteor dots draw as point pools; Comet2 reveals results in recipient order. |
| Freeze (magic 0x2f) | [freeze](magic/freeze.rs) | The stage color modulates the arena; the flash plane assumes projection distance 512. |
| Tornado (magic 0x31) | [tornado](magic/tornado.rs) | Grey ribbons on their own spirals start with every fifth trail. |
| Confu (magic 0x0c, item 0x1d) | [confu](magic/confu.rs) | The sheets are yaw-turned scene planes; bouncing sheets carry their yaw per frame. |
| Haste (magic 0x13, item 0x11) | [haste](magic/haste/mod.rs) | The compiled body shapes are a typed table; the clocks read the camera on every frame and draw as one-frame clips. |
| DeBarrier (magic 0x16) | [debarrier](magic/debarrier/mod.rs) | The compiled triangle disk is a typed table that breaks apart through a fragment path. |
| Blizzaga (magic 0x20, item 0x21) | [blizzaga](magic/blizzaga/mod.rs) | Single- and multiple-target branches; the compiled breakup triangles use fragment paths, the rings the polygon layer. |
| BRIZAG2 (grouped magic 0x20) | [brizag2](magic/brizag2/mod.rs) | Compiled meshes split by face kind and blend, lens flare sprites from the live camera eye and direction-aligned smoke. |
| DeSpell (magic 0x17, item 0x2f) | [despell](magic/despell/mod.rs) | Every part faces the camera's horizontal direction on every frame; the compiled polygons are a typed table. |
| Bio3 (magic 0x29) | [bioga](magic/bioga/mod.rs) | The compiled model frames are a typed table; the bubbles share Biora's tables. |
| BIO4 (grouped magic 0x29, item 0x27) | [bio4](magic/bio4/mod.rs) | The cloud's compiled shapes are a typed table; the arena modulates toward green. |
| Full Cure (magic 0x33) | [full_cure](magic/full_cure.rs) | The sonic matrix swaps local Y and Z; the quads keep their own records instead of the game's 200-record pool. |
| Shield (magic 0x35) | [shield](magic/shield/mod.rs) | The compiled shell is a typed table whose triangles fly in through a fragment path. |
| Quake (magic 0x24, enemy 0x85) | [quake](magic/quake.rs) | The mesh control keeps all source colors, so the packed color has no effect. |
| Quake2 (magic 0x25, item 0x24, enemy 0x86) | [quake2](magic/quake2/mod.rs) | Single and multiple-target trees; the rock disk faces switch from opaque to additive at their own fade. |
| Quake3 (magic 0x26, item 0x25, enemy 0x87) | [quake3](magic/quake3/mod.rs) | The pillar reads the PlayStation palette rows of `QUEIG01`; its faces switch from opaque to additive at their own fade. |
| Bolt3 (magic 0x23) and THUNDER4 (grouped magic 0x23, item 0x23) | [thundaga](magic/thundaga/mod.rs) | The lightning mesh binds its alternate `THUNDG01` texture on ages 8..=15; the THUNDER4 screen lightning is a camera-local sprite at eight projection distances. |
| Remove (magic 0x1a) | [dejon](magic/dejon.rs) | The `DEJON_1` sheet cycles fourteen derived palette rows; successful recipients contract through a staging lease and commit without presentation. |
| Slow (magic 0x14, item 0x19) | [slow](magic/slow/mod.rs) | The additive clock's frames come from the archive positions at load; the sheared alignment draws through the clip's linear map. |
| Ultima (magic 0x34) | [ultima](magic/ultima/mod.rs) | Camera-local sparks, light and cylinders with screen strips at the original's screen depth. |
| RENMISA (enemy 0x69) | [renmisa](enemy/renmisa.rs) | Recipient branches start four ticks apart; missiles, fragments and exhaust dots follow integer paths. |
| WEAPON3, WEAPON4, DIA_U (enemy 0x98, 0x9a, 0x9b) | [weapon](enemy/weapon/mod.rs) | Owners simulate their children with integer rules and draw one-frame sprites, meshes and strips; WEAPON4 throws the recipients through one-tick staging phases and holds the battle lock for 160 frames. |
| Super Nova (enemy 0x8f) | [s_nova](enemy/s_nova/mod.rs) | Waits for the arena-angle gate, hides arena meshes through leases and breaks `STAGE57.DAT` section 8 under the word camera; the cosmos, captions, comets, planets, breakups, Sun and emitters follow, then the `NOVA` closing, falling points, party offsets, results on 1678 and the arena return. |
| WEAPON2 (enemy 0x95) | [weapon2](enemy/weapon/weapon2/mod.rs) | Lays the captured arena on a sinking radial grid whose image coordinates scale per frame, turns two `ANT1` copies over it, emits projected particles, lowers the other party members by the grid height and spirals the recipient into the center before it vanishes. |
| BEAM1 (enemy 0x99, 0x9c) | [beam](enemy/beam.rs) | Remaining differences to the original are open. |
| DOKUFUKI, DOKUEKI (enemy 0x09, 0x7a, 0x3c) | [dokufuki](enemy/dokufuki.rs) | The variants differ in the attacker point, textures, colors and recipient sprites; the spray basis order is assumed. |
| `BLUE/KAENN` (enemy 0x46, 0x47, 0x60, 0x61, 0x83, 0x8b) | [kaenn](enemy/kaenn.rs) | Recipient, sweep and model point 2 emitters; flame palette rows 0 and 1. Flamethrower (enemy 0x8a) keeps its own definition. |
| ZENBAKU (enemy 0x5d, item 0x16) | [zenbaku](enemy/zenbaku.rs) | Large explosion scales wrap to negative 16-bit values. |
| JIBASIRI (enemy 0x42) | [jibasiri](enemy/jibasiri.rs) | `KEMU1` draws from `seffect1` by texture page, as on the PlayStation. |
| LASBOSS1 (enemy 0x8e) | [lasboss1](enemy/lasboss1.rs) | Fixed native camera program and children in world coordinates; `SMOKE1` reads its own palette row, which matches the PlayStation row 484. |
| WEAPON1 (enemy 0x96, 0x97) | [weapon1](enemy/weapon/weapon1/mod.rs) | Ruby Weapon's tentacles rise or sink: live-posed `ENEMY012.DAT` joint meshes clamped to the ground, persistent hide and height writes; the rise also lays the captured arena on a bulging receiver under a word camera. |
| DEADSEF (enemy 0x93) | [deadsef](enemy/deadsef.rs) | Safer Sephiroth's death: addresses actor 4 directly; the body fracture is a shard pool of `ENEMY331.DAT` posed by its model points; the whiteout outlives the effect. |
| JAMMER2 (enemy 0x89) | [jammer2](enemy/jammer2.rs) | The rainbow arch is camera-local; its fade counter starts at zero on every cast. |
| GEKI2 (enemy 0x19) | [geki2](enemy/geki2.rs) | The `DOMU` and `OKURI` meshes change on every frame as one-frame clips. |
| KAHUN, FROG, ENERGY (enemy 0x3e and 0x7b, 0x7e, 0x65) | [kahun](enemy/kahun.rs), [frog](enemy/frog.rs), [energy](enemy/energy.rs) | Each recipient branch keeps its own dot pool, intensity and direction basis; the original shares them between branches. |
| SHOWER, HO_DEN, B_2, TOBOE2, TANE, COLD1 (enemy 0x50, 0x2b, 0x26, 0x3d, 0x07, 0x08) | [shower](enemy/shower.rs), [ho_den](enemy/ho_den.rs), [b2](enemy/b2.rs), [toboe2](enemy/toboe2.rs), [tane](enemy/tane.rs), [cold1](enemy/cold1.rs) | Parts move in native units and draw as one-tick meshes and sprites; each recipient branch keeps its own basis, intensities and particles. |
| DAIONPA (enemy 0x84) | [daionpa](enemy/daionpa.rs) | JAMMER2's schedule with its own tables, a blue arena tint and a camera-local swirl. |
| TIMEDMG (enemy 0x77) | [timedmg](enemy/timedmg/mod.rs) | Copies the screen around the lowest-identity recipient, bulges and ripples it on a radial grid that follows the live camera, and draws the `TAMA` rings and `HARI` needles in screen space. |
| KOROSI, KAMA2 (enemy 0x78, 0x38) | [korosi](enemy/korosi.rs), [kama2](enemy/kama2.rs) | KOROSI plays on the lowest-identity recipient and commits the others without presentation; KAMA2 sends six sickles per recipient. |
| Card family (enemy 0x2e..0x37) | [card](enemy/card/mod.rs) | One prelude of three cards for every suit; HEART1 and SPADE2 reuse Howling's sparkles, CLUB1 Quake's rock, JOKER1 Death Sentence's model and HEART2 Remove's parts. |
| AYASII (enemy 0x4d) | [ayasii](enemy/ayasii.rs) | Plays the Bad Breath cloud behavior with the `AYASII` table. |
| TUNAMI, GESUI1 (enemy 0x1a, 0x48, 0x49) | [tunami](enemy/tunami.rs) | The water grid is a quad trail that rebuilds its 320 cells on every battle frame; GESUI1 uses its own images and 0x49 reverses the direction rule. |
| KUEISA, ROKET, TRIANGLE, HADOHO, PINK (enemy 0x20, 0x3f, 0x27, 0x45, 0x70) | [kueisa](enemy/kueisa.rs), [roket](enemy/roket.rs), [triangle](enemy/triangle.rs), [hadoho](enemy/hadoho.rs), [pink](enemy/pink.rs) | The behaviors simulate the original's child records and draw one-frame sprites and meshes at native world points through [frames](enemy/frames.rs). |
| SARCHI, SCORP (enemy 0x11, 0x4b) | [sarchi](enemy/sarchi.rs) | One sweep per recipient or one mask-wide sweep; each sweep owns its intensity and direction basis. |
| HITMARK (enemy 0x7d) | [hitmark](enemy/hitmark.rs) | Fixed arena ray sweep with triangle particles and fans; starts the gun-fire emitters of actor 4 through `ActorVisual::Gunfire`. |
| TYOKYU (enemy 0x8d) | [tyokyu](enemy/tyokyu.rs) | Every part stands in a frame captured at the source; the core's chips, rocks and common visuals start at its integer steps. |
| KAEN, GAS (enemy 0x01, 0x6c) | [kaen](enemy/kaen.rs) | The variants differ in mesh scale, sprite banks, fragment count and branch length. |
| SEKIKA (enemy 0x57) | [sekika](enemy/sekika/mod.rs) | Ray workers share their brightness; all breaking shells of a cast read and advance one face displacement bank. |
| HAKUGEK1, HAKUGEK2 (enemy 0x58, 0x59, item 0x36) | [hakugek1](enemy/hakugek1.rs), [hakugek2](enemy/hakugek2.rs) | Ground impact meshes, rising sheets and fragments at each impact center; HAKUGEK1 has two blasts and two centers beside each recipient. |
| KOUDAN2 (enemy 0x39) | [koudan2](enemy/koudan2.rs) | Reuses KOUDAN1's shell placements and light disc; sparkles and glows simulate their native drift. |
| KAKUSAN (enemy 0x8c) | [kakusan](enemy/kakusan.rs) | Mask-wide beam sheets turned by the source-to-mean direction basis and native `Rx * Ry * Rz` angles. |
| ATMIC, REITO, KONA (enemy 0x28, 0x5f, 0x6f) | [atmic](enemy/atmic.rs), [reito](enemy/reito/mod.rs), [kona](enemy/kona.rs) | Each recipient branch simulates its parts in native units and keeps its own shared counters; REITO's compiled ice block falls apart as fragments. |
| OIL, GEKI1 (enemy 0x0f, 0x18) | [oil](enemy/oil.rs), [geki1](enemy/geki1.rs) | OIL shares MIZU's jet dimensions rule; GEKI1's puffs draw from `seffect1` by texture page, as on the PlayStation. |
| MAGMA2 (enemy 0x76) | [magma2](enemy/magma2.rs) | Drops simulate their integer paths at birth; every emitter attempt starts a drop. |
| MIZU (enemy 0x06) | [mizu](enemy/mizu.rs) | Concurrent jets share and change the jet dimensions. |
| DENGEKI (enemy 0x73) | [dengeki](enemy/dengeki/mod.rs) | The flash and ring quads are typed tables; `ELEC_4` reads three pages by key. |
| NONOSI (enemy 0x0a) | [nonosi](enemy/nonosi/mod.rs) | The first branch's last letter starts the executable debris mesh and stops every letter. |
| HIKARI2 (enemy 0x64) | [hikari2](enemy/hikari2.rs) | The stage fade, the blue counter and its overlay workers are simulated for the whole cast at the start. |
| KYUU (enemy 0x17, 0x41) | [kyuu](enemy/kyuu.rs) | The orb cycles five palette rows; the local KYUU2 orb texture is blank. |
| ITO (enemy 0x02) | [ito](enemy/ito.rs) | Threads are one-pixel lines from attacker selector 8; recipients do not share the segment pool. |
| OSEN (enemy 0x14) | [osen](enemy/osen.rs) | Strip rows sit at `floor(127 * r / 8)` texels; the mesh textures span two directories. |
| BAKYU (enemy 0x1b) | [bakyu](enemy/bakyu.rs) | Streaks are vertical trails; each ball shakes the camera focus. |
| HIKARI3 (enemy 0x63) | [hikari](enemy/hikari.rs) | Each branch owns its red overlay and actor-hide lease. |
| DAISENP (enemy 0x55, 0x56, item 0x30) | [daisenp](enemy/daisenp.rs) | Ground particles follow precomputed paths toward the owner point; Great Gale's owner travels. |
| REZA2 (enemy 0x05) | [reza2](enemy/reza2.rs) | Beam ribbons are a polygon pool; hit sprites use the acting actor's selector on the recipient. |
| HUBUKI (enemy 0x3b) | [hubuki](enemy/hubuki.rs) | Screen snow is a camera-local polygon pool that all branches reseed, draw and move; the stage hides behind a black backdrop. |
| SMOG (enemy 0x7c) | [smog](enemy/smog.rs) | Smoke strips are camera-facing strip-wave quads on captured paths. |
| TELE (enemy 0x4c) | [tele](enemy/tele.rs) | The sweep tests recipients by native X; missed recipients reveal on owner age 44. |
| HAKAI (enemy 0x5a, item 0x0d) | [hakai](enemy/hakai.rs) | Sparks sit at random recipient model points. |
| HARRIER (enemy 0x2c) | [harrier](enemy/harrier.rs) | Each branch keeps its own direction basis. |
| YUWAKU (enemy 0x25) | [yuwaku](enemy/yuwaku.rs) | The arena tint fades out after the last branch. |
| RAKU (enemy 0x24, Toy Box limit 0x46) | [raku](enemy/raku.rs) | The stone, halves, bouncing stones and fragments follow integer motion computed at branch start. |
| TURARA (enemy 0x4e, Toy Box limit 0x47) | [turara](enemy/turara.rs) | The blue stage tint fades out after the last target's part. |
| `seffect1` quads (enemy 0x5e, 0x72) | [host_quads](enemy/host_quads.rs) | Sparkles follow the advancing model-point cursor. |
| HADO (enemy 0x2a) | [hado](enemy/hado.rs) | Beam and head draw one-frame clips that follow the cast-wide basis; shared counters replay in branch order. |
| RENBAKU (enemy 0x79, item 0x15) | [renbaku](enemy/renbaku.rs) | The path starts on the camera side of the target-mask center; explosions chase its later points. |
| AWA2 (enemy 0x4f) | [awa2](enemy/awa2.rs) | Every emitter draws and ages the cast-wide bubble pool; the water sheet is a strip-wave quad. |
| UZUMAKI (enemy 0x67) | [uzumaki](enemy/uzumaki.rs) | Branches start 90 ticks apart; ribbons are polygon quads, sparks a compiled quad. |
| JIBAKU2 (enemy 0x43) | [jibaku2](enemy/jibaku2.rs) | Every part stands around the acting enemy; fragments and sparks draw from the tick after their birth. |
| CHIKASUI, ONSEN, MAGMA (enemy 0x51, 0x52, 0x53) | [chikasui](enemy/chikasui.rs) | Emitters draw and age the cast-wide drop pool; ONSEN adds a gray and MAGMA a red screen overlay. |
| Line spiral (enemy 0x5c) | [spiral](enemy/spiral.rs) | Untextured segment quads; overlapping branches age the pool faster and drive the intensity below zero. |
| TOSEKI (enemy 0x92) | [toseki](enemy/toseki/mod.rs) | The stone is a compiled mesh table; each break triangle is its own mesh. |
| KINZAN (enemy 0x54) | [kinzan](enemy/kinzan.rs) | Coins switch from the texture-alpha bank to the additive bank at age 23; the amber overlay word is cast-wide. |
| SYAKU, RE_DO (enemy 0x6d, 0x6e) | [re_do](enemy/re_do.rs) | Every child is simulated in the owner and draws one-frame clips; rocks and shards start below the moving assembly. The module's clip, sprite and overlay helpers serve the simulated enemy definitions below. |
| NAPARM (enemy 0x6b, item 0x37) | [naparm](enemy/naparm.rs) | Each branch keeps its own dome control; the dome's one-vertex morph never shows within a branch. |
| MIZUFUKI (enemy 0x4a) | [mizufuki](enemy/mizufuki.rs) | Each branch keeps its own arrival age and fountain control. |
| TAN, YAMI (enemy 0x03, 0x68) | [tan](enemy/tan.rs), [yami](enemy/yami.rs) | Recipient branches of simulated sprites; YAMI's exhaust sparks are one-tick point pools and its unbound smoke stays undrawn. |
| NADARE (enemy 0x21) | [nadare](enemy/nadare/mod.rs) | The ice field is a compiled mesh table; each triangle is its own mesh moved and darkened by the cast-wide fracture. |
| NOZAN (enemy 0x44) | [nozan](enemy/nozan.rs) | Orbits share the recipients' center; recipient sparks draw from the tick after their birth. |
| SHIELD, PUNCH (enemy 0x7f..=0x82) | [shield](enemy/shield.rs) | Four scripts share one behavior; each branch keeps its own overlay value. |
| JAMMER (enemy 0x71) | [jammer2](enemy/jammer2.rs) | Per-recipient branches reuse JAMMER2's waves, discs and late sprites. |
| S_BLESS, SAIKYO (enemy 0x6a, 0x75) | [s_bless](enemy/s_bless.rs) | Fixed arena points; S_BLESS adds ground domes and sparks, SAIKYO sound waves and a red overlay. |
| NETU, REIKI (enemy 0x12, 0x62) | [netu](enemy/netu.rs) | No scene attack; fixed arena points; NETU adds a red overlay, REIKI an arena darkening and a blue overlay. |
| UTAGOE, MAGEND, null start (enemy 0x74, 0x91, 0x9d) | [utagoe](enemy/utagoe.rs), [magend](enemy/magend.rs), [null_start](enemy/null_start.rs) | No scene attack; UTAGOE uses the source-to-destination distance for the unwritten wobble amplitude, MAGEND branches end only their own drops, `0x9d` releases the recipients without visuals or result display. |
| KIENGIRI (enemy 0x0e) | [kiengiri](enemy/kiengiri.rs) | The blade scale follows the acting enemy's live extent; the flash is a world sheet. |
| HEATBU (enemy 0x66) | [heatbu](enemy/heatbu.rs) | Clouds sit a quarter of their scale toward the camera; the stage tint is an arena modulation. |
| SUNA (enemy 0x0c) | [suna](enemy/suna.rs) | Grains are one-frame dot pools computed from the pool expansion. |
| Cait Sith Slots outcomes (Limit 0x38..0x3b, Toy Box 0x48..0x4b) | [cait_sith](limit/cait_sith/mod.rs) | Combination grows the source and fades the other members persistently; Toy Soldier starts every cast with six waiting flash cells; Toy Box falling meshes skip their terminal draw as the original's bundle window does. |

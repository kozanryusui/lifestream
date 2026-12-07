# Effect text files: `.rsd`, `.hrc`, `.geo`, `.script`

Some members of `battle/magic.lgp` are text files. The catalog keeps them
as native text, unchanged.

| Catalog path | Content | Page |
| --- | --- | --- |
| `effects/**/<name>.rsd` | Part descriptor: mesh and textures | [Part descriptor](../common/rsd.md#effect-rsd-files) |
| `effects/**/<name>.hrc` | Skeleton | [Skeleton](../common/skeleton.md#effect-hrc-files) |
| `effects/**/<name>.geo` | Geometry text of the original tool | This page |
| `effects/**/<name>.script` | Script text of the original tool | This page |

## `.geo` and `.script`

The `.geo` files (`deathlv5.geo`, `deathlv5_sk.geo`) and `script-1.script`
are development leftovers. The game requests none of them, so they have no
effect. The compiler copies them into the archive unchanged.

## Members that the game does not request

The game also requests no file of these members: 69 RSD files, `grav_1.p`,
`kouri1.p`, `magic/grav5/ring_1.p`, `12.tex`, `magic/faiga/1.tex`,
`typhoon1.tex`, `summon/tupon/typhoon2.tex`, `hansya.s`, the `.lmd`
members, and `deathlv5.hrc`. Edits to them have no known effect.

## Rebuild

Identical. The compiler warns when an `.rsd` file names a mesh or texture
that no member of the compiled archive has.

## Sources

- `test2/src/asset/battle_effect.rs`

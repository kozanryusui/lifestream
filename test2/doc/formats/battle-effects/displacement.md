# Displacement: `<name>.ply.displacement`

A displacement array moves the vertices of an [effect mesh](lmesh.md) while
an effect plays. Bahamut ZERO's sky uses two of them to move the vertices
of its sky meshes.

## Location

| Catalog path | Native file | Owning mesh |
| --- | --- | --- |
| `battle_files/sky_b.ply.displacement` | `battle/sky_b.ply` | `sky_a.lmd` |
| `battle_files/sky_d.ply.displacement` | `battle/sky_d.ply` | `sky_c.lmd` |

## Example

```text
displacement 1
d -949 0 120
```

## Records

| Record | Range | Effect |
| --- | --- | --- |
| `d x y z` | Each -32768 to 32767 | Displacement of the next vertex of the owning mesh, in model units. The effect moves the vertex by `displacement * factor`, with a factor that the effect sets (fixed point, 4096 = 1.0); the result wraps at 16 bits. |

## Invariants

- One `d` line per vertex of the owning mesh, in vertex order. The file has
  no count; a shorter array makes the effect read past its end.

## Diagnostics

| Message | Cause |
| --- | --- |
| `` `...` is not a valid displacement record `` | Unknown record or a value out of range |

## Rebuild

Identical.

## Sources

- `test2/src/asset/battle_effect/displacement.rs`

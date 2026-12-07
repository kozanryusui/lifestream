# Walkmesh: `walkmesh.walk`

The floor of a field: the triangles where characters can stand and walk,
and which triangle borders which. Characters stand at the height of the
triangle under them and cannot cross a wall edge.

## Location

| Catalog path | Native file |
| --- | --- |
| `fields/<field>/walkmesh.walk` | Section 4 of the field file in `field/flevel.lgp` |

## Example

```text
walkmesh 1
# index = vertex, vertex, vertex : neighbors (field units; `-` is a wall)
0 = 3784 27544 325, 3778 27434 325, 3751 27410 310 : 26 - 1
1 = 3784 27544 325, 3751 27410 310, 3767 27545 310 : 0 24 -
```

## Structure

`walkmesh 1`, then a line per triangle in triangle order. `#` starts a
comment.

```text
<index> = <x y z>, <x y z>, <x y z> : <n0> <n1> <n2>
```

## Fields

| Field | Range | Effect |
| --- | --- | --- |
| `index` | 0, 1, 2, ... | Triangle number. Scripts and exits refer to triangles by this number (`place(..., triangle=26)`). It must equal the line's position. |
| Vertices | Each coordinate -32768 to 32767 | The three corners, in field units. X and Y span the floor plane; Z is the height, so the floor can slope. A character on the triangle stands at the height of the plane through the three corners. |
| `n0` | Triangle number or `-` | The triangle across the edge from corner 1 to corner 2. A character can walk across into that triangle. `-` makes the edge a wall. |
| `n1` | Triangle number or `-` | The same for the edge from corner 2 to corner 3. |
| `n2` | Triangle number or `-` | The same for the edge from corner 3 to corner 1. |

## Invariants

- At most 512 triangles.
- Each neighbor is a triangle of the walkmesh.
- Two neighboring triangles should list each other across the edge that they
  share, with the same two corners; otherwise characters can cross in one
  direction only or fall through.
- The [camera](camera.md) and the background must show the floor where the
  walkmesh is, so that characters appear to stand on it.
- Exits, triggers, and script positions name triangles by number;
  renumbering triangles breaks them.

## Diagnostics

| Message | Cause |
| --- | --- |
| ``the file needs the header `walkmesh 1` `` | Missing or other header |
| `triangle N needs the index M` | Index differs from the line's position |
| ``a triangle needs `index = x y z, x y z, x y z : n n n` `` | A line of another shape |
| `the walkmesh has N triangles; the game supports at most 512` | Too many triangles |
| `neighbor N is no triangle of this walkmesh` | A neighbor number past the last triangle |

## Rebuild

Each native vertex has a fourth word, which the compiler writes as a copy of
the Z of the triangle's first corner, as in every stock field. Stock files
rebuild identical.

## Sources

- `test2/src/asset/field/walkmesh.rs`

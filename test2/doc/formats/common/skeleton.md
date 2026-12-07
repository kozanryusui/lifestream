# Field and world skeleton: `skeleton.toml` and `.hrc`

A skeleton is the joint tree of a field or world model. It places the
model's parts and gives the joints that [animations](animation.md) rotate.
Battle models use another format; see
[battle model files](../battle/model.md).

## Location

| Catalog path | Native file |
| --- | --- |
| `models/field/<model>/skeleton.toml` | `<native>.hrc` in `field/char.lgp` (`<native>` is in `model.toml`) |
| `models/world/<model>/skeleton.toml` | World model `.hrc` |
| `effects/**/<stem>.hrc` | `.hrc` member of `magic.lgp`, kept as native text |

## Example

```toml
schema_version = 1
name = "godoo_sk"

[[joint]]
name = "hip"
parent = "root"
length = 2.8599215
parts = ["hip"]

[[joint]]
name = "chest"
parent = "hip"
length = 5.7836814
parts = ["chest"]
```

## Structure

`[[joint]]` tables in joint order. The joint order is the channel order of
the animations: animation `joint n` rotates the n-th `[[joint]]`.

## Parameters

| Key | Type and range | Default | Effect |
| --- | --- | --- | --- |
| `name` | String | Required | Skeleton name. No effect in the game. |
| `joint[].name` | String, not `root` | Required | Joint name. Other joints refer to it as their parent. |
| `joint[].parent` | Joint name, or `root` | Required | The joint hangs below this joint; it moves and turns with it. `root` is the model origin. |
| `joint[].length` | Float, or a decimal string | Required | Bone length in model units. The joints below this joint sit this far from it along its local Z axis. A string keeps a stock spelling (`"17.8739405"`) that differs from the shortest float form; it has the same value. |
| `joint[].parts` | List of part names | Empty | The parts that the joint carries. A name is a folder in `parts/` of the model; `@<stem>` is a part in the shared folder (`parts/field/`). The parts move with the joint. |

### Text layout keys

These keys keep the text layout of the native file so that stock files
rebuild byte for byte. They have no effect in the game.

| Key | Default | Content |
| --- | --- | --- |
| `joint[].comments_before_name`, `_parent`, `_length`, `_parts` | Empty | Comment lines (with `#`) before each line of the joint record |
| `joint[].part_line_space` | `true` for a joint without parts, else `false` | The part line ends with a space |
| `file.crlf` | `true` | Lines end with CR LF |
| `file.final_newline` | `true` | The last line has a line ending |
| `file.trailing_blank_lines` | 0 | Blank lines after the last record (0 to 65535) |

## Invariants

- Joint names are unique and none is `root`.
- Each parent is `root` or a joint of the same skeleton, and the parent
  chain reaches `root` without a cycle.
- Define a parent before its children, as every stock skeleton does.
- A skeleton with only a joint named `null` under `root` has no animated
  joints: the compiler writes a bone count of 0, and its animations hold only
  root motion.
- The animations that a model uses need at least as many joint channels as
  the skeleton has joints. Stock data has clips with more channels than
  joints (the extra channels have no joint) and some with fewer.

## Diagnostics

| Message | Cause |
| --- | --- |
| ``a joint needs a `length` `` | Missing length |
| `` `length` needs a number or a decimal string `` | Other type |
| `` `<key>` needs a list of strings `` | `parts` or a comment key is not a list of strings |

## Effect `.hrc` files

The `.hrc` files of `effects/` keep the native text. Its lines are
`:HEADER_BLOCK 2`, `:SKELETON <name>`, `:BONES <count>`, then a record of
four lines per joint (name, parent, length, `<count> <RSD names>`) with the
same meaning as the keys above. The RSD names refer to [part
descriptors](rsd.md) of the same folder. The only effect `.hrc`,
`deathlv5.hrc`, is a development leftover that the game does not request.

## Rebuild

Identical.

## Unknowns

- What the game does when a parent comes after its child, or when a clip has
  fewer channels than the skeleton has joints.

## Sources

- `test2/src/asset/model/skeleton.rs`, `crates/lifestream-formats/src/hrc/parse.rs`

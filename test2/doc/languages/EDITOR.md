# Diagnostics and editor contract

Version: 1. This specification defines the shared analysis required by compiler,
decompiler, viewers, and a future language server. It adds no protocol server
implementation. Source and semantic rules live in [common syntax](COMMON.md)
and the family references.

## Source analysis

The frontend accepts document identity, source contents, and revision, including
unsaved editor contents. Parsing creates a lossless tree with token/trivia spans.
Malformed input still produces a tree and diagnostics. Compilation requires a
valid resolved program; editor analysis can operate on incomplete source.

Internally, spans are UTF-8 byte intervals, end-exclusive. The protocol adapter
converts them to the negotiated LSP position encoding. A document revision is
part of each analysis result; stale results cannot rename or rewrite newer text.

Catalog definitions, owner definitions, entries, text names, and typed memory
symbols form a dependency graph. Changes invalidate their dependents. Native
offset calculation is separate from source-name resolution, so completion and
hover can work before layout succeeds.

## Recovery and formatting

Recovery resumes at a reliable next logical line, label, declaration, or text
block boundary. It does not invent opcode bytes. An incomplete constructor keeps
its known operand type so the editor can suggest valid arguments. Unterminated
strings/tokens receive bounded diagnostics without swallowing every later file.

Canonical assembly formatting uses four-space instruction indentation, labels
at column zero, named arguments in registry order, and line breaks after commas
when a line exceeds the configured width. Behavioral options and comments remain.
Literals keep explicitly selected widths; formatting cannot fold runtime code.
Text block bodies are preserved exactly apart from source newline normalization.
Configuration comments and intentional native ordering remain intact.
`test2 format` implements the indentation, label, blank line, and text
rules; it keeps the argument order and does not break long lines yet.

## Diagnostic records

Each record has code, severity, dialect/profile, stage, message, primary range,
related ranges, typed asset/symbol references, corrective action, and uncertainty
where applicable. CLI and editor present the same records. A rejected code must
identify the violated contract, not merely print a parser's debug struct.

| Code | Trigger | Required explanation |
| --- | --- | --- |
| `L001` | Missing/unsupported header or version | Expected dialect/version |
| `L002` | Invalid token, literal, string, or escape | Location and accepted spelling |
| `L003` | Missing/duplicate/unknown argument | Instruction signature and offending argument |
| `L004` | Invalid constructor or operand kind | Expected type and supplied type |
| `L005` | Constant outside native range | Width, unit, allowed range, no implicit truncation |
| `L006` | Duplicate/unresolved name | Definition or resolution path |
| `L007` | Invalid entry name, shared entry, or memory alias | Related files and names, the native entry table, and the owner |
| `L008` | Missing or invalid entry | Owner, slot, event, or kind, and the entry rule that fails |
| `L009` | Invalid branch boundary/base/direction | Source target and native branch rule |
| `L010` | Branch or arena capacity exceeded | Required size, available limit, backend variant |
| `L011` | Stack underflow/overflow/class mismatch | Relevant paths and stack classes/widths |
| `L012` | Invalid memory/address/width/lifetime | Address domain, bounds, ownership and access |
| `L013` | Unresolved model/clip/action/effect binding | Required dependency and possible dynamic bindings |
| `L014` | Marker/lookahead/cursor validation failed | Actual encoded scan/peek path and source ranges |
| `L015` | Unsupported PC instruction/resource | Profile restriction and supported alternatives |
| `L016` | Unclassified native payload/encoding | Research reference; no byte escape workaround |
| `L017` | Text token/glyph/domain/payload error | Native consumer and accepted values |
| `L018` | Text/entry/packet length exceeded | Encoded length versus native bound |
| `L019` | Known native no-op, unreachable code, broken behavior, or dangerous wait | Native effect and preview difference; warning where encodable |
| `L020` | Dynamic behavior prevents static proof | What is known, what needs a fixture or author choice |
| `L021` | Semantic value/options cannot be represented | Requested domain value, supported combinations, exact conversion failure; no silent rounding or expansion |
| `L022` | Provisional operation (warning) | Research entry and the part of the behavior that is not specified |
| `L023` | Overlapping memory declarations (warning) | Both declarations, their files, the shared bits, and the `alias` or flag form that marks intended overlap |

Codes identify categories; subcodes can refine them without changing meaning.
Errors prevent output publication. Warning suppression, if later added, must name
a code and source region rather than globally disabling compatibility checks.

## Editor operations

| Operation | Required semantic behavior |
| --- | --- |
| Completion | Filter instructions by dialect; arguments by signature; values by type, scope, units, target support |
| Hover | Lead with behavior, operands, units, waits/latches, dependencies and PC support; encoding detail is secondary |
| Signature help | Identify active named argument or constructor component without requiring valid whole-file syntax |
| Go to definition | Navigate entries, labels, declarations, text, assets, memory symbols, executable identifiers |
| Find references | Include scripts/configuration/text and native entry aliases |
| Rename | Update semantic references transactionally; check collisions; preserve comments/strings that are not identities |
| Semantic tokens | Distinguish commands, declarations, entries, labels, asset references, memory references, units, enum values, comments and strings |
| Document symbols | Show entries, labels, declarations, and text blocks |
| Code actions | Offer supported corrections without silently changing timing, random draws, widths, state lifetime, or native IDs |
| Formatting | Use the common formatter with no semantic changes |

Renaming a source label does not renumber a native script slot. Renaming an asset
identity does not reallocate its native ID. Those changes use separate allocation
operations and reviewable diffs. A future language server provides TOML-specific
semantic validation in addition to ordinary TOML syntax services.

## Documentation registry

The future Rust registry is the implementation source of accepted signatures,
enum domains, unit rules, native mappings, state effects, and support statuses.
It drives CLI help, LSP help, and published reference tables. Until implementation,
these documents specify that registry and link its current native definitions.

Semantic signatures and backend bindings are separate records. Completion lists
operations and behavior options, not decoder variants, raw descriptors, or unused
entries. Research records can be queried explicitly but never appear as usable
operations. Help examples contain semantic values such as an amount or color;
encoding explanation output can show their split words/packed fields.

Each enabled entry must have a summary, semantic operands, units, waits/control flow,
state/ownership, references, target restrictions, minimal valid example, and
diagnostics. A documentation check rejects enabled entries with missing fields.
Reference output identifies tool/schema/dialect/profile versions.

Conformance includes incomplete documents, non-ASCII source positions, shared
entries, cross-file references, unchanged text-body formatting, and
editor/CLI diagnostic agreement. This specification does not authorize adding
tests before the repository's requested-test requirement is satisfied.

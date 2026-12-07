# Writing text

This manual defines the `text 1` language for dialogue, battle messages,
and captions of the original English PC release in `./ff7`.

Text files hold named text blocks. Scripts show a text by its name. The
compiler encodes the text for the part of the game that shows it, adds
terminators, and calculates offsets. It reports characters it cannot encode; it never
replaces them.

Read [COMMON.md](COMMON.md) first for files and names.

## A first text file

`fields/md1stin/en.fftext`:

```text
.language text field 1

text greeting {
{name:aerith}
I want to check on my flowers.
}

text question {
Do you want flowers?
{tab.wide}Yes
{tab.wide}No
}
```

- `greeting` and `question` are names that the field scripts use:
  `dialog.show(window=speech, text=greeting)`.
- The line after `{` starts the text; the line before `}` ends it. These
  two line breaks are not part of the text. The line break after
  `{name:aerith}` is part of it.
- `{name:aerith}` shows the name the player gave Aerith.
- `{tab.wide}` indents the choice lines. `dialog.choice` states which lines
  the player can choose.

## Files and domains

The header names the **domain**: the part of the game that shows the text,
which decides the
encoding and the available tokens.

| Domain | File | Used by |
| --- | --- | --- |
| `field` | `fields/<field>/en.fftext` | Field `dialog.show`, `dialog.choice` |
| `world` | `world/en.fftext` | World `message.show`, `message.choice` of all world programs |
| `battle` | `battle/<owner>/en.fftext` | Battle AI `text.show` |
| `kernel` | Catalog text tables | Item, attack, and menu names |
| `tutorial` | `tutorials/en.fftext` | Tutorial `caption` |

The file name is the language. A translation is a file of the same owner
with another language code, such as `de.fftext` next to `en.fftext`.

- `world` uses the [field tokens](#field-token-reference) except
  `{tab.wide}`, `{tab}`, and the ligatures, which the world window shows as
  other characters. An empty party slot (`{party:N}`) shows a different
  character in world text than the `…` of field text. `{variable:...}` and
  `{inline:...}` are not available in world text.
- `tutorial` contains characters only: one line, no tokens, at most 255
  bytes.
- `kernel` (names and descriptions of items, attacks, and menus) contains
  characters and `{window.color:...}`. The menus ignore the window color;
  battle messages that show a kernel name use it. Many magic names start
  with `{window.color:red}`. The battle messages of the kernel use the
  `battle` domain.

A text name is visible in the owner's scripts; names are unique per file.
World text belongs to all three world programs.

## Blocks

- `text name {` starts a block at column zero. `}` alone on a line at
  column zero ends it.
- Inside a block, every character is text: spaces, indentation, and `#`.
  Literal tabs are errors; use `{tab}` or `{tab.wide}`.
- Line breaks inside the body are native line breaks. `{line}` writes a
  line break at the start or end of the body, or without a source line
  break.
- `\{`, `\}`, and `\\` write a visible brace or backslash.
- There is no line break at the end of a text unless the body has one.
- Outside blocks, `#` comments and blank lines are ignored.
- The formatter never changes a block body.

```ebnf
file          = outside_trivia*, header, newline, { text_block | outside_trivia } ;
header        = ".language", space+, "text", space+, domain, space+, "1" ;
text_block    = "text", space+, identifier, space*, "{", newline,
                body, closing_line ;
closing_line  = "}", space*, [ comment ], ( newline | EOF ) ;
body          = { visible_character | escape | newline | token } ;
token         = "{", token_name, [ ":", token_arguments ], "}" ;
token_name    = identifier, { ".", identifier } ;
token_arguments = token_value, { ",", space*, named_token_argument } ;
named_token_argument = identifier, "=", token_value ;
```

## Characters and glyphs

- Ordinary characters map to glyph bytes through the glyph catalog of the
  release. A character without a glyph is an error; the compiler never
  replaces it.
- `{glyph:N}` writes glyph `N` (0 to 223) of the font, for glyphs without a
  Unicode character. Empty glyph slots are errors.

## Field token reference

| Source token | Effect |
| --- | --- |
| `{line}` or a line break | Line break |
| `{tab.wide}`, `{tab}` | 10 or 4 spaces, shown at once |
| `{ligature:comma_space}`, `{ligature:period_quote}`, `{ligature:ellipsis_quote}` | The glyphs of `, `, `."`, `…"`, shown at once |
| `{page}` | Waits for confirmation and starts a new page |
| `{name:CHARACTER}` | The saved name of a character, Cloud to Cid |
| `{party:N}` | The name of party member `N` (0 to 2) when the text shows |
| `{color:grey}` ... `{color:white}` | Text color: grey, blue, red, purple, green, cyan, yellow, white |
| `{color:flash}`, `{color:rainbow}` | Flashing or rainbow text |
| `{color:normal}` | Default text color |
| `{confirm}` | Waits for confirmation, then continues on the same page |
| `{wait:N}` | Pauses the text for `N` frames |
| `{variable:decimal}`, `{variable:hex}`, `{variable:padded}` | Shows the next window parameter in decimal, hexadecimal, or decimal padded to five places |
| `{scroll.confirm}` | Waits for confirmation and scrolls the text up |
| `{inline:OFFSET,length=N}` | Shows `N` bytes of saved memory from byte `OFFSET` |

- Ligatures and tabs appear at once; a typed character costs typing time.
  So `{ligature:comma_space}` and `, ` are not the same text.
- `{name:...}` uses the character order of the saved data, not the party
  order. `{party:N}` reads the party when the text shows.
- The field commands `dialog.parameter` set the values that
  `{variable:...}` shows; the compiler reports a variable token without a
  parameter.

## Battle token reference

| Source token | Effect |
| --- | --- |
| `{line}`, `{tab.wide}`, `{tab}`, `{page}` | As in field text |
| `{name:CHARACTER}` | Saved character name |
| `{item:ITEM}` | Item name (unified item id) |
| `{number:N}` | Unsigned decimal number |
| `{target:ACTOR}` | Battle actor name |
| `{skill:SKILL}` | Name of a kernel skill |
| `{letter:N}` | Letter `N` (0 to 25 are A to Z) |
| `{element:ELEMENT}` | Element name |
| `{text:INDEX,family=FAMILY}` | Text `INDEX` of a text family |
| `{window.color:red}` | Red battle message window; stock text uses only this value |

In AI text (`text.show`), a substitution value can be `next`, for example
`{number:next}`: the game takes the value from the next `text_parameter` of
the AI. A literal 65535 is therefore not possible in AI text.

## Terminators and compression

- The compiler ends each text; the source has no end token.
- The compiler can compress battle and kernel texts. The decompiler always
  writes the text in full.
- In AI text (`text.show`), `{window.color:...}` must be `red`, the only
  color that stock text uses.

## Diagnostics

The compiler reports characters without a glyph, empty glyph slots, tokens
that the domain does not allow, bad token values, `next` outside AI inline
text, unterminated blocks, duplicate names, texts that are too long, and variable tokens without a parameter. Hover shows the bytes,
the parameter source, and the restrictions of the domain.

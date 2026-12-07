//! Parses the shared structure of script files.
//!
//! The parser groups the tokens of [`lexer`] into lines and builds the parts
//! that all script languages share:
//!
//! | Node | Source |
//! | --- | --- |
//! | [`Node::Declaration`] | A line that starts with `.`, such as `.var counter: u8 at bank1[4]` |
//! | [`Node::Label`] | `@name:` |
//! | [`Node::Block`] | A line that ends with `{`, its body, and the closing `}` |
//! | [`Node::Statement`] | Any other line |
//!
//! `} else {` and similar lines close the open block and open the next one.
//! The parser checks the header, block nesting, brackets, and the argument
//! form of statement calls. The statement forms of each language are parsed
//! by the language modules on top of these lines. [`declaration`] splits
//! declaration lines into their parts, and [`expr`] parses the
//! expressions of world and battle AI statements. `.fftext` files have their
//! own structure; see [`text`].

pub mod declaration;
pub mod expr;
pub mod lexer;
pub mod statement;
pub mod text;

use crate::diagnostic::{Code, Diagnostic};
use crate::source::Span;
use lexer::{lex, Token, TokenKind};

/// Lists the script languages that a header can name.
pub const LANGUAGES: [&str; 8] = [
    "field",
    "field_patch",
    "world",
    "battle_ai",
    "actor",
    "camera",
    "tutorial",
    "definitions",
];

/// Lists the statements whose first call argument is a target without a name.
const REQUESTS: [&str; 3] = ["request", "start", "call"];

/// Describes the `.language` header of a file.
#[derive(Debug)]
pub struct Header {
    /// Language name, such as `field`.
    pub language: String,
    /// Version number as written.
    pub version: String,
    /// Byte range of the header line.
    pub span: Span,
}

/// Describes a line as a range of significant tokens.
#[derive(Clone, Debug)]
pub struct Line {
    /// Indexes into [`SyntaxFile::tokens`] of the tokens without spaces and comments.
    pub tokens: Vec<usize>,
    /// Byte range from the first to the last significant token.
    pub span: Span,
}

/// Describes a structural part of a script file.
#[derive(Debug)]
pub enum Node {
    /// A declaration line starting with `.`.
    Declaration(Line),
    /// A label line `@name:`.
    Label(Line),
    /// A statement line.
    Statement(Line),
    /// A block: the line that opens it, its body, and the closing brace.
    Block {
        /// The opening line, ending with `{`.
        head: Line,
        /// Nodes inside the block.
        body: Vec<Node>,
        /// Byte range of the closing `}`; `None` when the file ends first.
        close: Option<Span>,
    },
}

impl Node {
    /// Returns the byte range of the node's first line.
    pub fn span(&self) -> Span {
        match self {
            Self::Declaration(line) | Self::Label(line) | Self::Statement(line) => {
                line.span.clone()
            }
            Self::Block { head, .. } => head.span.clone(),
        }
    }
}

/// Holds the tokens and structure of a script file.
pub struct SyntaxFile {
    /// Every token of the file, including spaces and comments.
    pub tokens: Vec<Token>,
    /// The header; `None` when the first line is not a header.
    pub header: Option<Header>,
    /// Nodes after the header.
    pub nodes: Vec<Node>,
}

impl SyntaxFile {
    /// Returns the text of a token.
    pub fn token_text<'a>(&self, text: &'a str, index: usize) -> &'a str {
        self.tokens
            .get(index)
            .and_then(|token| text.get(token.span.clone()))
            .unwrap_or("")
    }
}

/// Parses a script file and returns its structure and diagnostics.
pub fn parse(text: &str) -> (SyntaxFile, Vec<Diagnostic>) {
    let (tokens, mut diagnostics) = lex(text);
    let lines = split_lines(&tokens);
    let token_text = |index: usize| {
        tokens
            .get(index)
            .and_then(|token| text.get(token.span.clone()))
            .unwrap_or("")
    };

    let mut lines = lines.into_iter().peekable();
    let header = match lines.peek() {
        Some(line) if line.tokens.first().map(|index| token_text(*index)) == Some(".") => {
            let header = parse_header(line, &token_text, &mut diagnostics);
            lines.next();
            header
        }
        Some(line) => {
            diagnostics.push(Diagnostic::error(
                Code::Header,
                line.span.clone(),
                "the file must start with a `.language` header",
            ));
            None
        }
        None => {
            diagnostics.push(Diagnostic::error(
                Code::Header,
                0..0,
                "the file is empty; it must start with a `.language` header",
            ));
            None
        }
    };

    // A stack of open blocks: each entry holds the head line and the body so far.
    let mut stack: Vec<(Line, Vec<Node>)> = Vec::new();
    let mut nodes = Vec::new();
    for line in lines {
        let first = line.tokens.first().map(|index| token_text(*index));
        let last = line.tokens.last().map(|index| token_text(*index));
        check_brackets(&line, &token_text, &mut diagnostics);
        if first == Some("}") {
            let close_span = line
                .tokens
                .first()
                .and_then(|index| tokens.get(*index))
                .map(|token| token.span.clone());
            match stack.pop() {
                Some((head, body)) => {
                    let block = Node::Block {
                        head,
                        body,
                        close: close_span,
                    };
                    push(&mut stack, &mut nodes, block);
                }
                None => diagnostics.push(Diagnostic::error(
                    Code::Syntax,
                    line.span.clone(),
                    "`}` without an open block",
                )),
            }
            // `} else {` opens the next block on the same line.
            let rest: Vec<usize> = line.tokens.iter().skip(1).copied().collect();
            if rest.is_empty() {
                continue;
            }
            let rest = sub_line(&tokens, rest);
            match rest.tokens.last().map(|index| token_text(*index)) {
                Some("{") => stack.push((rest, Vec::new())),
                _ => diagnostics.push(Diagnostic::error(
                    Code::Syntax,
                    rest.span.clone(),
                    "only a block opening can follow `}` on the same line",
                )),
            }
            continue;
        }
        if last == Some("{") {
            stack.push((line, Vec::new()));
            continue;
        }
        let node = match first {
            Some(".") => Node::Declaration(line),
            Some("@") if last == Some(":") && line.tokens.len() == 3 => Node::Label(line),
            _ => {
                check_call(&line, &token_text, &mut diagnostics);
                Node::Statement(line)
            }
        };
        push(&mut stack, &mut nodes, node);
    }
    while let Some((head, body)) = stack.pop() {
        diagnostics.push(Diagnostic::error(
            Code::Syntax,
            head.span.clone(),
            "block is not closed",
        ));
        let block = Node::Block {
            head,
            body,
            close: None,
        };
        push(&mut stack, &mut nodes, block);
    }
    (
        SyntaxFile {
            tokens,
            header,
            nodes,
        },
        diagnostics,
    )
}

/// Adds a node to the innermost open block, or to the file.
fn push(stack: &mut [(Line, Vec<Node>)], nodes: &mut Vec<Node>, node: Node) {
    match stack.last_mut() {
        Some((_, body)) => body.push(node),
        None => nodes.push(node),
    }
}

/// Returns the lines of a token list; lines without significant tokens are left out.
fn split_lines(tokens: &[Token]) -> Vec<Line> {
    let mut lines = Vec::new();
    let mut current = Vec::new();
    for (index, token) in tokens.iter().enumerate() {
        match token.kind {
            TokenKind::Newline => {
                if !current.is_empty() {
                    lines.push(sub_line(tokens, std::mem::take(&mut current)));
                }
            }
            TokenKind::Space | TokenKind::Comment => {}
            _ => current.push(index),
        }
    }
    if !current.is_empty() {
        lines.push(sub_line(tokens, current));
    }
    lines
}

/// Returns a line for a list of significant token indexes.
fn sub_line(tokens: &[Token], indexes: Vec<usize>) -> Line {
    let start = indexes
        .first()
        .and_then(|index| tokens.get(*index))
        .map_or(0, |token| token.span.start);
    let end = indexes
        .last()
        .and_then(|index| tokens.get(*index))
        .map_or(start, |token| token.span.end);
    Line {
        tokens: indexes,
        span: start..end,
    }
}

/// Parses the header line `.language <name> [<domain>] <version>`.
///
/// Text files are parsed by [`text`]; a script file naming `text` is an error.
fn parse_header<'a>(
    line: &Line,
    token_text: &impl Fn(usize) -> &'a str,
    diagnostics: &mut Vec<Diagnostic>,
) -> Option<Header> {
    let words: Vec<&str> = line.tokens.iter().map(|index| token_text(*index)).collect();
    let (language, version) = match words.as_slice() {
        [".", "language", language, version] => (*language, *version),
        _ => {
            diagnostics.push(Diagnostic::error(
                Code::Header,
                line.span.clone(),
                "the header must be `.language <language> <version>`",
            ));
            return None;
        }
    };
    if !LANGUAGES.contains(&language) {
        diagnostics.push(Diagnostic::error(
            Code::Header,
            line.span.clone(),
            format!("unknown language `{language}`"),
        ));
    }
    if version != "1" {
        diagnostics.push(Diagnostic::error(
            Code::Header,
            line.span.clone(),
            format!("unsupported version `{version}`; the supported version is 1"),
        ));
    }
    Some(Header {
        language: language.to_string(),
        version: version.to_string(),
        span: line.span.clone(),
    })
}

/// Reports brackets of a line that do not match.
fn check_brackets<'a>(
    line: &Line,
    token_text: &impl Fn(usize) -> &'a str,
    diagnostics: &mut Vec<Diagnostic>,
) {
    let mut open: Vec<&str> = Vec::new();
    for index in &line.tokens {
        let text = token_text(*index);
        match text {
            "(" | "[" => open.push(text),
            ")" | "]" => {
                let expected = if text == ")" { "(" } else { "[" };
                if open.pop() != Some(expected) {
                    diagnostics.push(Diagnostic::error(
                        Code::Syntax,
                        line.span.clone(),
                        format!("unmatched `{text}`"),
                    ));
                    return;
                }
            }
            _ => {}
        }
    }
    if let Some(bracket) = open.last() {
        diagnostics.push(Diagnostic::error(
            Code::Syntax,
            line.span.clone(),
            format!("`{bracket}` is not closed"),
        ));
    }
}

/// Checks the arguments of a statement that is a single call, such as
/// `dialog.show(window=0, text=greeting)`.
///
/// Every argument must be named. The first argument of `request`, `start`,
/// and `call` is the target and has no name.
fn check_call<'a>(
    line: &Line,
    token_text: &impl Fn(usize) -> &'a str,
    diagnostics: &mut Vec<Diagnostic>,
) {
    let words: Vec<&str> = line.tokens.iter().map(|index| token_text(*index)).collect();
    // A call is a dotted name directly followed by `(`, and the line ends with `)`.
    let mut position = 0;
    while words.get(position).is_some_and(|word| is_identifier(word)) {
        position += 1;
        if words.get(position) != Some(&".") {
            break;
        }
        position += 1;
    }
    if position == 0 || words.get(position) != Some(&"(") || words.last() != Some(&")") {
        return;
    }
    let name = words
        .get(..position)
        .map(|parts| parts.concat())
        .unwrap_or_default();
    let Some(arguments) = words.get(position + 1..words.len() - 1) else {
        return;
    };
    let mut depth = 0usize;
    let mut argument_start = 0;
    let mut argument_index = 0;
    for (offset, word) in arguments.iter().enumerate() {
        match *word {
            "(" | "[" => depth += 1,
            ")" | "]" => depth = depth.saturating_sub(1),
            "," if depth == 0 => {
                let argument = arguments.get(argument_start..offset).unwrap_or(&[]);
                check_argument(&name, argument, argument_index, line, diagnostics);
                argument_start = offset + 1;
                argument_index += 1;
            }
            _ => {}
        }
    }
    let last = arguments.get(argument_start..).unwrap_or(&[]);
    if !(last.is_empty() && argument_index == 0) {
        check_argument(&name, last, argument_index, line, diagnostics);
    }
}

/// Reports an argument that is empty or has no `name=`.
fn check_argument(
    call: &str,
    argument: &[&str],
    index: usize,
    line: &Line,
    diagnostics: &mut Vec<Diagnostic>,
) {
    if argument.is_empty() {
        diagnostics.push(Diagnostic::error(
            Code::Argument,
            line.span.clone(),
            format!("empty argument in `{call}`"),
        ));
        return;
    }
    let named = matches!(argument, [name, "=", _, ..] if is_identifier(name));
    if !named && !(index == 0 && REQUESTS.contains(&call)) {
        diagnostics.push(Diagnostic::error(
            Code::Argument,
            line.span.clone(),
            format!(
                "argument {} of `{call}` has no name; write `name=value`",
                index + 1
            ),
        ));
    }
}

/// Returns whether a token text is an identifier.
pub fn is_identifier(word: &str) -> bool {
    word.chars()
        .next()
        .is_some_and(|first| first.is_ascii_alphabetic() || first == '_')
        && word.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
}

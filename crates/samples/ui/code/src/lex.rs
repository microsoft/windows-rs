//! A Rust lexer for coloring, which runs line by line from a saved state.

use std::ops::Range;

/// Where a line starts: in code, or inside a token that spans lines.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Code,
    /// A block comment, nested to this depth.
    Comment(u32),
    Str,
    /// A raw string closed by a quote and this many `#`.
    Raw(usize),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Token {
    Keyword,
    Type,
    Macro,
    Lifetime,
    String,
    Number,
    Comment,
    Attribute,
}

fn is_keyword(word: &str) -> bool {
    matches!(
        word,
        "as" | "async"
            | "await"
            | "break"
            | "const"
            | "continue"
            | "crate"
            | "dyn"
            | "else"
            | "enum"
            | "extern"
            | "false"
            | "fn"
            | "for"
            | "if"
            | "impl"
            | "in"
            | "let"
            | "loop"
            | "match"
            | "mod"
            | "move"
            | "mut"
            | "pub"
            | "ref"
            | "return"
            | "self"
            | "Self"
            | "static"
            | "struct"
            | "super"
            | "trait"
            | "true"
            | "type"
            | "unsafe"
            | "use"
            | "where"
            | "while"
            | "yield"
    )
}

/// Lexes `text` starting in `state`, reporting each token and, after each newline, the offset of
/// the next line with the state it starts in. A token that spans lines is reported once per
/// line. Returns the state at the end of the text.
pub fn lex(
    text: &str,
    mut state: State,
    mut token: impl FnMut(Range<usize>, Token),
    mut line: impl FnMut(usize, State),
) -> State {
    let bytes = text.as_bytes();
    let at = |index: usize| bytes.get(index).copied().unwrap_or(0);
    let line_end = |from: usize| text[from..].find('\n').map_or(text.len(), |end| from + end);
    let mut i = 0;
    let mut start = 0;
    while i < bytes.len() {
        let b = bytes[i];
        if b == b'\n' {
            if state != State::Code && start < i {
                token(start..i, span_token(state));
            }
            i += 1;
            start = i;
            line(i, state);
            continue;
        }
        match state {
            State::Code => {
                let next = at(i + 1);
                if b == b'/' && next == b'/' {
                    let end = line_end(i);
                    token(i..end, Token::Comment);
                    i = end;
                } else if b == b'/' && next == b'*' {
                    (state, start) = (State::Comment(1), i);
                    i += 2;
                } else if b == b'"' {
                    (state, start) = (State::Str, i);
                    i += 1;
                } else if let Some(quote) = raw_quote(bytes, i) {
                    (state, start) = (State::Raw(quote - i - 1 - usize::from(b == b'b')), i);
                    i = quote + 1;
                } else if b == b'\'' {
                    i = quoted(text, i, &mut token);
                } else if b == b'#' && (next == b'[' || next == b'!' && at(i + 2) == b'[') {
                    // The opening and the attribute's name; its arguments lex as code, so a
                    // string holding a bracket or a newline stays a string.
                    let open = i + if next == b'!' { 3 } else { 2 };
                    let end = ident_end(bytes, open);
                    token(i..end, Token::Attribute);
                    i = end;
                } else if b.is_ascii_digit() {
                    let mut end = i + 1;
                    while end < bytes.len()
                        && (bytes[end].is_ascii_alphanumeric()
                            || bytes[end] == b'_'
                            || bytes[end] == b'.' && at(end + 1).is_ascii_digit())
                    {
                        end += 1;
                    }
                    token(i..end, Token::Number);
                    i = end;
                } else if is_ident_start(b) {
                    let end = ident_end(bytes, i);
                    let word = &text[i..end];
                    if at(end) == b'!' && at(end + 1) != b'=' {
                        token(i..end + 1, Token::Macro);
                        i = end + 1;
                        continue;
                    } else if is_keyword(word) {
                        token(i..end, Token::Keyword);
                    } else if b.is_ascii_uppercase() {
                        token(i..end, Token::Type);
                    }
                    i = end;
                } else {
                    i += 1;
                }
            }
            State::Comment(depth) => {
                if b == b'*' && at(i + 1) == b'/' {
                    i += 2;
                    if depth == 1 {
                        token(start..i, Token::Comment);
                        state = State::Code;
                    } else {
                        state = State::Comment(depth - 1);
                    }
                } else if b == b'/' && at(i + 1) == b'*' {
                    state = State::Comment(depth + 1);
                    i += 2;
                } else {
                    i += 1;
                }
            }
            State::Str => {
                if b == b'\\' && at(i + 1) != b'\n' {
                    i += 2;
                } else if b == b'"' {
                    i += 1;
                    token(start..i, Token::String);
                    state = State::Code;
                } else {
                    i += 1;
                }
            }
            State::Raw(hashes) => {
                if b == b'"'
                    && bytes[i + 1..]
                        .iter()
                        .take(hashes)
                        .filter(|&&h| h == b'#')
                        .count()
                        == hashes
                {
                    i += 1 + hashes;
                    token(start..i, Token::String);
                    state = State::Code;
                } else {
                    i += 1;
                }
            }
        }
    }
    if state != State::Code && start < bytes.len() {
        token(start..bytes.len(), span_token(state));
    }
    state
}

fn span_token(state: State) -> Token {
    match state {
        State::Comment(_) => Token::Comment,
        _ => Token::String,
    }
}

fn is_ident_start(b: u8) -> bool {
    b.is_ascii_alphabetic() || b == b'_' || b >= 0x80
}

fn ident_end(bytes: &[u8], mut end: usize) -> usize {
    while end < bytes.len() && (is_ident_start(bytes[end]) || bytes[end].is_ascii_digit()) {
        end += 1;
    }
    end
}

/// The opening quote of a raw string (`r"`, `r#"`, `br"`) starting at `i`, if one does.
fn raw_quote(bytes: &[u8], i: usize) -> Option<usize> {
    if i > 0 && is_ident_start(bytes[i - 1]) {
        return None;
    }
    let mut j = match (bytes[i], bytes.get(i + 1)) {
        (b'r', _) => i + 1,
        (b'b', Some(b'r')) => i + 2,
        _ => return None,
    };
    while bytes.get(j) == Some(&b'#') {
        j += 1;
    }
    (bytes.get(j) == Some(&b'"')).then_some(j)
}

/// Lexes a character literal or a lifetime at the quote `i`, returning where it ends. It never
/// reads past the end of its line, so each line's state depends only on the text before it.
fn quoted(text: &str, i: usize, token: &mut impl FnMut(Range<usize>, Token)) -> usize {
    let bytes = text.as_bytes();
    let rest = &text[i + 1..];
    if let Some(after) = rest.strip_prefix('\\') {
        // The escaped character can be any character but a newline, so step over it whole.
        let escaped = 1 + after
            .chars()
            .next()
            .filter(|&ch| ch != '\n')
            .map_or(0, char::len_utf8);
        let end = rest[escaped..]
            .find(['\'', '\n'])
            .map_or(text.len(), |end| i + 1 + escaped + end);
        let end = if bytes.get(end) == Some(&b'\'') {
            end + 1
        } else {
            end
        };
        token(i..end, Token::String);
        return end;
    }
    if let Some(ch) = rest.chars().next().filter(|&ch| ch != '\n') {
        let close = i + 1 + ch.len_utf8();
        if bytes.get(close) == Some(&b'\'') {
            token(i..close + 1, Token::String);
            return close + 1;
        }
        if is_ident_start(bytes[i + 1]) {
            let end = ident_end(bytes, i + 1);
            token(i..end, Token::Lifetime);
            return end;
        }
    }
    i + 1
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tokens(text: &str) -> Vec<(&str, Token)> {
        let mut tokens = Vec::new();
        lex(
            text,
            State::Code,
            |range, kind| tokens.push((&text[range], kind)),
            |_, _| {},
        );
        tokens
    }

    #[test]
    fn tokens_are_found() {
        assert_eq!(
            tokens("#[test] pub fn f<'a>(x: &'a Str) { println!(\"{x}\"); 0x1F; 'c'; b'\\n' }"),
            [
                ("#[test", Token::Attribute),
                ("pub", Token::Keyword),
                ("fn", Token::Keyword),
                ("'a", Token::Lifetime),
                ("'a", Token::Lifetime),
                ("Str", Token::Type),
                ("println!", Token::Macro),
                ("\"{x}\"", Token::String),
                ("0x1F", Token::Number),
                ("'c'", Token::String),
                ("'\\n'", Token::String),
            ]
        );
    }

    #[test]
    fn escapes_before_non_ascii_characters_end_their_literal() {
        assert_eq!(tokens("'\\é' x"), [("'\\é'", Token::String)]);
        assert_eq!(tokens("'\\é"), [("'\\é", Token::String)]);
    }

    #[test]
    fn a_quote_never_reads_past_its_line() {
        // Each line start's state depends only on the text before it, as saved states assume.
        let lines = |text: &str| {
            let mut lines = Vec::new();
            lex(
                text,
                State::Code,
                |_, _| {},
                |offset, state| lines.push((offset, state)),
            );
            lines
        };
        assert_eq!(
            lines("x'\n'\"'\nlet a;"),
            [(3, State::Code), (7, State::Code)]
        );
        assert_eq!(lines("'\\\n'\"'\n"), [(3, State::Code), (7, State::Code)]);
        assert_eq!(
            tokens("'\\\nfn"),
            [("'\\", Token::String), ("fn", Token::Keyword)]
        );
    }

    #[test]
    fn strings_in_attributes_are_strings() {
        assert_eq!(
            tokens("#[error(\"bad ]\")]\nfn x() {}\nlet s = \"a\";"),
            [
                ("#[error", Token::Attribute),
                ("\"bad ]\"", Token::String),
                ("fn", Token::Keyword),
                ("let", Token::Keyword),
                ("\"a\"", Token::String),
            ]
        );
        assert_eq!(
            tokens("#![doc = \"one\ntwo\"] fn"),
            [
                ("#![doc", Token::Attribute),
                ("\"one", Token::String),
                ("two\"", Token::String),
                ("fn", Token::Keyword),
            ]
        );
    }

    #[test]
    fn spans_continue_across_lines_from_their_state() {
        let text = "a /* one\n/* two */ still\n*/ b\nr#\"raw \"\n\"# \"s\\\"\"";
        let mut lines = Vec::new();
        let mut found = Vec::new();
        lex(
            text,
            State::Code,
            |range, kind| found.push((&text[range], kind)),
            |offset, state| lines.push((offset, state)),
        );
        assert_eq!(
            found,
            [
                ("/* one", Token::Comment),
                ("/* two */ still", Token::Comment),
                ("*/", Token::Comment),
                ("r#\"raw \"", Token::String),
                ("\"#", Token::String),
                ("\"s\\\"\"", Token::String),
            ]
        );
        assert_eq!(
            lines,
            [
                (9, State::Comment(1)),
                (25, State::Comment(1)),
                (30, State::Code),
                (39, State::Raw(1))
            ]
        );
        // Lexing from a saved line state gives the same tokens as lexing from the start.
        let (offset, state) = lines[1];
        let mut rest = Vec::new();
        lex(
            &text[offset..],
            state,
            |range, kind| rest.push((&text[offset..][range], kind)),
            |_, _| {},
        );
        assert_eq!(rest, found[2..]);
    }
}

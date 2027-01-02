//! Documentation comments, and turning them into a Markdown page.
//!
//! They look like Rust's:
//!
//!     //! About the whole file. Goes at the top.
//!
//!     /// About the definition below it.
//!     ( n double @
//!     /// About the arm below it.
//!     ; . -> n n + @
//!     ) -> @
//!
//! `/*! ... */` and `/** ... */` do the same over several lines. The text is
//! Markdown. A program runs the same with or without them.

use crate::reader::{fail, fail_unfinished, inside, split_sections, split_values, write, Bracket, Error, Item, Position, Symbol, Token};

/// What a documentation comment is about.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum About {
    File,
    Next,
}

#[derive(Debug)]
pub struct Doc {
    pub about: About,
    pub text: String,
    pub at: Position,
    /// How many items come before it, which says what it is next to.
    pub index: usize,
}

/// Reads a comment as documentation, if it is that. As in Rust, `////` and
/// `/***` are ordinary comments. People use those to draw lines.
pub fn parse_comment(comment: &str) -> Option<(About, String)> {
    let is_block = comment.starts_with("/*");
    let body = if is_block { comment[2..].strip_suffix("*/")? } else { &comment[2..] };
    let mark = if is_block { '*' } else { '/' };

    let (about, text) = match body.strip_prefix('!') {
        Some(text) => (About::File, text),
        None => (About::Next, body.strip_prefix(mark).filter(|text| !text.starts_with(mark))?),
    };
    if !is_block {
        return Some((about, text.strip_prefix(' ').unwrap_or(text).trim_end().to_string()));
    }

    // Many people start each line of a block with a `*`. It isn't text.
    let lines: Vec<&str> = text.lines().map(|line| {
        let line = line.trim();
        let line = line.strip_prefix('*').unwrap_or(line);
        line.strip_prefix(' ').unwrap_or(line)
    }).collect();
    Some((about, lines.join("\n").trim_matches('\n').to_string()))
}

/// Makes sure that every documentation comment is about something.
pub fn check_docs(items: &[Item], docs: &[Doc]) -> Result<(), Error> {
    let definitions = find_definitions(items);
    for doc in docs {
        match doc.about {
            About::File if doc.index > 0 => {
                return fail(doc.at, "a comment about the file has to come before all code; use `///` for what follows it");
            }
            About::Next if doc.index == items.len() => {
                return fail_unfinished(doc.at, "this documentation has to come right before a definition or one of its arms");
            }
            About::Next if !definitions.iter().any(|definition| definition.places.contains(&doc.index)) => {
                return fail(doc.at, "this documentation has to come right before a definition or one of its arms");
            }
            _ => {}
        }
    }
    Ok(())
}

/// A definition outside all other code.
struct Definition<'a> {
    /// Its head, followed by its arms.
    sections: Vec<&'a [Item]>,
    /// Where documentation about each of those goes: before the `(`, and
    /// before each `;`.
    places: Vec<usize>,
}

fn find_definitions(items: &[Item]) -> Vec<Definition<'_>> {
    let mut definitions = Vec::new();
    let mut start = 0;
    let values = split_values(items);
    for (index, value) in values.iter().enumerate() {
        let is_symbol = |offset: usize, symbol: Symbol| {
            values.get(index + offset).is_some_and(|value| value[0].token == Token::Symbol(symbol))
        };
        if let Some(inner) = inside(value, Bracket::Round) {
            if is_symbol(1, Symbol::Arrow) && is_symbol(2, Symbol::Call) {
                let sections = split_sections(inner);
                let mut places = vec![start];
                let mut end = start + 1;
                for section in &sections[..sections.len() - 1] {
                    end += section.len();
                    places.push(end);
                    end += 1; // the `;` itself
                }
                definitions.push(Definition { sections, places });
            }
        }
        start += value.len();
    }
    definitions
}

/// Writes the documentation as Markdown. Definitions without any are left out.
pub fn to_markdown(items: &[Item], docs: &[Doc]) -> String {
    let text_at = |about: About, index: usize| -> String {
        let lines: Vec<&str> = docs.iter()
            .filter(|doc| doc.about == about && doc.index == index)
            .map(|doc| doc.text.as_str()).collect();
        lines.join("\n")
    };

    let mut parts = vec![text_at(About::File, 0)];
    for definition in find_definitions(items) {
        let texts: Vec<String> = definition.places.iter().map(|&place| text_at(About::Next, place)).collect();
        if texts.iter().all(String::is_empty) {
            continue;
        }
        // In `( n square @ -> n n * @ )`, only the part before `->` is a heading.
        let section = definition.sections[0];
        let end = crate::function::find_divider(section)
            .filter(|&index| section[index].token == Token::Symbol(Symbol::Arrow))
            .unwrap_or(section.len());
        parts.push(format!("## `{}`", write(&section[..end])));
        parts.push(texts[0].clone());
        let arms: Vec<String> = definition.sections[1..].iter().zip(&texts[1..])
            .filter(|(_, text)| !text.is_empty())
            .map(|(arm, text)| format!("- `{}`: {}", write(arm), text.replace('\n', "\n  ")))
            .collect();
        parts.push(arms.join("\n"));
    }
    parts.retain(|part| !part.is_empty());
    parts.join("\n\n") + "\n"
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::reader::read_with_docs;

    fn markdown(source: &str) -> String {
        let (items, docs) = read_with_docs(source).unwrap();
        to_markdown(&items, &docs)
    }

    fn error(source: &str) -> String {
        read_with_docs(source).unwrap_err().to_string()
    }

    #[test]
    fn which_comments_are_documentation() {
        let parse = |comment| parse_comment(comment);
        assert_eq!(parse("/// a  b "), Some((About::Next, "a  b".into())));
        assert_eq!(parse("//! a"), Some((About::File, "a".into())));
        assert_eq!(parse("///"), Some((About::Next, "".into())));
        assert_eq!(parse("/** a */"), Some((About::Next, "a ".trim().into())));
        assert_eq!(parse("/*!\n * a\n *   b\n */"), Some((About::File, "a\n  b".into())));
        for ordinary in ["// a", "//// a", "/* a */", "/*** a */", "/**/"] {
            assert_eq!(parse(ordinary), None, "{ordinary}");
        }
    }

    #[test]
    fn literal_arrows_do_not_cut_off_the_heading() {
        for pattern in ["_=->", "_=#->", "(_=-> x)"] {
            let page = markdown(&format!("/// Arrow\n( {pattern} arrow @ ? [yes no] ) -> @"));
            assert!(page.contains("->") && page.contains("arrow @"), "{page}");
        }
    }

    #[test]
    fn a_page() {
        let source = "\
//! # Maths
//!
//! Small things.

/// Adds a number
/// to itself.
( n double @ ; . -> n n + @ ) -> @
( x hidden @ ; . -> x ) -> @
( n f @
/// The end.
; 0 -> done
// not documentation
; . -> n 1 - @ f @
) -> @
2 double @";
        assert_eq!(markdown(source), "\
# Maths

Small things.

## `n double @`

Adds a number
to itself.

## `n f @`

- `0 -> done`: The end.
");
    }

    #[test]
    fn misplaced_documentation_is_an_error() {
        assert!(error("1\n//! a").starts_with("line 2, column 1: a comment about the file"));
        assert!(error("/// a\n1").contains("right before a definition"));
        assert!(error("( x f @ ; . -> x ) -> @ /// a").contains("right before a definition"));
        assert!(error("( x f @ ; /// a\n . -> x ) -> @").contains("right before a definition"));
    }
}

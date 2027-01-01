//! The reader: turns source text into a flat list of items.
//!
//! It knows about shapes only. To the reader
//!
//!     ( n <acc := 1> factorial @ ; 0 -> acc ; . -> acc ) -> @
//!
//! is some brackets with words and symbols between them. Deciding that this
//! defines a function is the evaluator's job.
//!
//! Nested code is NOT turned into nested data. A list stays a row of items
//! that starts with `(` and ends with the matching `)`. That keeps recursion
//! out of the interpreter: copying, comparing, printing and freeing a list are
//! all one walk along a row, however deep the brackets go.

use crate::docs::{check_docs, parse_comment, Doc};
use std::borrow::Cow;
use std::fmt;
use std::rc::Rc;

// ---------------------------------------------------------------------------
// What the reader produces
// ---------------------------------------------------------------------------

/// Where something starts in the source. Both numbers count from 1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Position {
    pub line: usize,
    pub column: usize,
}

/// One token, and where it was found.
#[derive(Clone, Debug)]
pub struct Item {
    pub token: Token,
    pub at: Position,
    /// Whether it was written inside `{ }`. A letter in text is never a name,
    /// so `{no}` stays `{no}` even where `n` has a value. It also lets a list
    /// of letters be shown as text again.
    pub from_text: bool,
    /// Whether it is certainly not a name. That goes for letters in text, and
    /// for a value that was put into a definition from outside.
    pub is_data: bool,
}

impl Item {
    pub fn new(token: Token, at: Position) -> Item {
        Item { token, at, from_text: false, is_data: false }
    }

    pub fn from_text(token: Token, at: Position) -> Item {
        Item { token, at, from_text: true, is_data: true }
    }
}

/// Two items are equal when they say the same thing, wherever they were found
/// and however they were written. So `{hi}` equals `(h i)`.
impl PartialEq for Item {
    fn eq(&self, other: &Item) -> bool {
        self.token == other.token
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Token {
    /// `factorial`, `42`, `+`. `Rc` lets copies share one piece of text.
    Word(Rc<str>),
    /// A symbol with a fixed meaning.
    Symbol(Symbol),
    Open(Bracket),
    Close(Bracket),
    /// `;` divides what is inside brackets into sections.
    Semicolon,
    /// A whole value as one item. The reader never makes these.
    Sealed(Sealed),
}

/// A value in brackets that was put into a definition from outside. Nothing in
/// it is a name there, so there is no reason to look inside until the value is
/// reached. Copies share it, so it can be large and cost nothing to pass on.
#[derive(Clone, Debug)]
pub struct Sealed(Rc<Vec<Item>>);

impl Sealed {
    pub fn new(value: &[Item]) -> Sealed {
        Sealed(Rc::new(value.to_vec()))
    }

    pub fn open(&self) -> &[Item] {
        &self.0
    }
}

/// Two are equal if they hold the same value.
impl PartialEq for Sealed {
    fn eq(&self, other: &Sealed) -> bool {
        Rc::ptr_eq(&self.0, &other.0) || unsealed(self.open()).eq(unsealed(other.open()))
    }
}

/// One can hold another, and so on. Without this, letting go of a long chain of
/// them would use the call stack once for each.
impl Drop for Sealed {
    fn drop(&mut self) {
        let mut unused = Rc::get_mut(&mut self.0).map(std::mem::take).unwrap_or_default();
        while let Some(item) = unused.pop() {
            if let Token::Sealed(mut inner) = item.token {
                unused.extend(Rc::get_mut(&mut inner.0).map(std::mem::take).unwrap_or_default());
            }
        }
    }
}

/// Goes over items as if nothing was sealed. It opens each value only when it
/// gets there, so stopping early is cheap.
pub struct Unsealed<'a>(Vec<std::slice::Iter<'a, Item>>);

pub fn unsealed(items: &[Item]) -> Unsealed<'_> {
    Unsealed(vec![items.iter()])
}

impl<'a> Iterator for Unsealed<'a> {
    type Item = &'a Item;

    fn next(&mut self) -> Option<&'a Item> {
        while let Some(items) = self.0.last_mut() {
            match items.next() {
                None => {
                    self.0.pop();
                }
                Some(Item { token: Token::Sealed(value), .. }) => self.0.push(value.open().iter()),
                item => return item,
            }
        }
        None
    }
}

/// Opens every sealed value, and those inside them.
pub fn unseal(items: &[Item]) -> Cow<'_, [Item]> {
    if items.iter().any(|item| matches!(item.token, Token::Sealed(_))) {
        Cow::Owned(unsealed(items).cloned().collect())
    } else {
        Cow::Borrowed(items)
    }
}

/// A value that may be sealed, opened. What is inside it can still be sealed.
pub fn open(value: &[Item]) -> &[Item] {
    match value {
        [Item { token: Token::Sealed(sealed), .. }] => sealed.open(),
        _ => value,
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Bracket {
    Round,  // ( )  a list
    Angle,  // < >  context slots
    Square, // [ ]  a sum type, or the outcomes after `?`
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Symbol {
    Call,    // @    run the thing before it
    Arrow,   // ->   divides a one-way arm; `-> @` defines a function
    TwoWay,  // <->  divides a two-way arm (unification)
    Equals,  // =    the thing before it must equal the thing after it
    Default, // :=   this slot holds this value
    Colon,   // :    type annotation
    Choose,  // ?    divides a pattern from its two outcomes
    Any,     // .    an arm that matches whatever is left; in a list, `f=.` is optional
    Ignore,  // _    stands where a name would, when no name is wanted
    Rest,    // ..   any number of items inside a list
    Recurse, // \    the function being defined
    Same,    // #    the value of an earlier name, as in `_=#b`
}

impl Symbol {
    pub fn text(self) -> &'static str {
        match self {
            Symbol::Call => "@",
            Symbol::Arrow => "->",
            Symbol::TwoWay => "<->",
            Symbol::Equals => "=",
            Symbol::Default => ":=",
            Symbol::Colon => ":",
            Symbol::Choose => "?",
            Symbol::Any => ".",
            Symbol::Ignore => "_",
            Symbol::Rest => "..",
            Symbol::Recurse => "\\",
            Symbol::Same => "#",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Error {
    pub message: String,
    pub at: Position,
    /// Whether more source could still make it right, as after `( a b`.
    pub unfinished: bool,
}

impl fmt::Display for Error {
    fn fmt(&self, out: &mut fmt::Formatter) -> fmt::Result {
        write!(out, "line {}, column {}: {}", self.at.line, self.at.column, self.message)
    }
}

/// Finds the items in part of a program, whose brackets may not match.
#[cfg(test)]
pub fn tokenize_only(source: &str) -> Result<Vec<Item>, Error> {
    Ok(tokenize(source)?.0)
}

/// The items of a text: a list with a one-letter word for each character.
pub fn text_items(text: &str, at: Position) -> Vec<Item> {
    let mut items = vec![Item::from_text(Token::Open(Bracket::Round), at)];
    items.extend(text.chars().map(|c| Item::from_text(Token::Word(c.to_string().into()), at)));
    items.push(Item::from_text(Token::Close(Bracket::Round), at));
    items
}

/// Reads a whole program. Every bracket in the result has its partner.
pub fn read(source: &str) -> Result<Vec<Item>, Error> {
    Ok(read_with_docs(source)?.0)
}

/// Reads a program and its documentation comments. The two are kept apart, so
/// nothing that runs a program has to know about documentation.
pub fn read_with_docs(source: &str) -> Result<(Vec<Item>, Vec<Doc>), Error> {
    let (items, docs) = tokenize(source)?;
    check_brackets(&items)?;
    check_docs(&items, &docs)?;
    Ok((items, docs))
}

// ---------------------------------------------------------------------------
// Text to items
// ---------------------------------------------------------------------------

/// Marks that end a word even with no space around them, so `dup@` is two
/// tokens and `n:int` is three.
///
/// Longer marks come before shorter ones that they start with. That order is
/// what makes `:=` one mark instead of `:` followed by `=`.
const MARKS: [(&str, Token); 14] = [
    ("<->", Token::Symbol(Symbol::TwoWay)),
    ("->", Token::Symbol(Symbol::Arrow)),
    (":=", Token::Symbol(Symbol::Default)),
    (":", Token::Symbol(Symbol::Colon)),
    ("=", Token::Symbol(Symbol::Equals)),
    ("#", Token::Symbol(Symbol::Same)),
    ("@", Token::Symbol(Symbol::Call)),
    ("(", Token::Open(Bracket::Round)),
    (")", Token::Close(Bracket::Round)),
    ("<", Token::Open(Bracket::Angle)),
    (">", Token::Close(Bracket::Angle)),
    ("[", Token::Open(Bracket::Square)),
    ("]", Token::Close(Bracket::Square)),
    (";", Token::Semicolon),
];

/// Ordinary words that would otherwise be cut up by the marks above.
const COMPARISONS: [&str; 4] = ["<=>", "<=", ">=", "=="];

/// Words that are symbols when they stand alone. `\` is one too, but it has a
/// second job, so it is handled separately.
const ALONE: [&str; 4] = ["..", ".", "_", "?"];

/// The mark or comparison that `text` starts with, if any.
fn mark_at(text: &str) -> Option<(&'static str, Token)> {
    if let Some(word) = COMPARISONS.into_iter().find(|word| text.starts_with(word)) {
        return Some((word, Token::Word(word.into())));
    }
    let (mark, token) = MARKS.into_iter().find(|(mark, _)| text.starts_with(mark))?;

    // `a b < @` calls less-than. No context can start with `@`, and calling
    // a context means nothing, so an angle just before `@` is never a bracket.
    let is_angle = matches!(token, Token::Open(Bracket::Angle) | Token::Close(Bracket::Angle));
    if is_angle && text[mark.len()..].trim_start().starts_with('@') {
        return Some((mark, Token::Word(mark.into())));
    }
    Some((mark, token))
}

fn tokenize(source: &str) -> Result<(Vec<Item>, Vec<Doc>), Error> {
    let mut items = Vec::new();
    let mut docs = Vec::new();
    let mut cursor = Cursor { rest: source, at: Position { line: 1, column: 1 } };

    while let Some(next) = cursor.rest.chars().next() {
        let at = cursor.at;
        if next.is_whitespace() {
            cursor.advance(next.len_utf8());
        } else if starts_comment(cursor.rest) {
            let comment = read_comment(&mut cursor)?;
            if let Some((about, text)) = parse_comment(comment) {
                docs.push(Doc { about, text, at, index: items.len() });
            }
        } else if next == '{' {
            items.extend(text_items(&read_text(&mut cursor)?, at));
        } else if next == '}' {
            return fail(at, "`}` closes nothing");
        } else if let Some((mark, token)) = mark_at(cursor.rest) {
            cursor.advance(mark.len());
            items.push(Item::new(token, at));
        } else {
            items.push(Item::new(read_word(&mut cursor)?, at));
        }
    }
    Ok((items, docs))
}

fn starts_comment(text: &str) -> bool {
    text.starts_with("//") || text.starts_with("/*")
}

/// Reads `// ...` up to the end of the line, or `/* ... */`. The second kind
/// can hold more of its kind, so that code with comments in it can be
/// commented out.
fn read_comment<'a>(cursor: &mut Cursor<'a>) -> Result<&'a str, Error> {
    let source = cursor.rest;
    if source.starts_with("//") {
        let end = source.find('\n').unwrap_or(source.len());
        cursor.advance(end);
        return Ok(&source[..end]);
    }

    let start = cursor.at;
    let mut depth = 0;
    while let Some(next) = cursor.rest.chars().next() {
        if cursor.rest.starts_with("/*") {
            depth += 1;
            cursor.advance(2);
        } else if cursor.rest.starts_with("*/") {
            depth -= 1;
            cursor.advance(2);
            if depth == 0 {
                return Ok(&source[..source.len() - cursor.rest.len()]);
            }
        } else {
            cursor.advance(next.len_utf8());
        }
    }
    fail_unfinished(start, "this `/*` is never closed")
}

/// Reads `{ ... }`. Everything inside is kept as it is, spaces and new lines
/// too, apart from what follows a backslash. Braces inside have to come in
/// pairs, or be written `\{` and `\}`.
fn read_text(cursor: &mut Cursor) -> Result<String, Error> {
    let start = cursor.at;
    let mut text = String::new();
    let mut depth = 0;

    while let Some(next) = cursor.rest.chars().next() {
        let at = cursor.at;
        cursor.advance(next.len_utf8());
        match next {
            '{' => depth += 1,
            '}' => depth -= 1,
            _ => {}
        }
        if depth == 0 {
            return Ok(text);
        }
        if next == '{' && depth == 1 {
            continue; // the brace that opens the text is not part of it
        }
        if next == '\r' && cursor.rest.starts_with('\n') {
            continue; // Windows ends lines with two characters; keep only one
        }
        if next != '\\' {
            text.push(next);
            continue;
        }

        let special = cursor.rest.chars().next().filter(|c| ['{', '}', '\\'].contains(c));
        if let Some(c) = special {
            cursor.advance(1);
            text.push(c);
        } else if let Some(c) = read_named_character(cursor) {
            text.push(c);
        } else {
            return fail(at, "in text, `\\` goes before `s`, `n`, `t`, `u{...}`, `{`, `}` or another `\\`");
        }
    }
    fail_unfinished(start, "this `{` is never closed")
}

/// Reads what follows a backslash when it names a character: `s` for a space,
/// `n` for a new line, `t` for a tab, or `u{e9}` for any other by its number.
fn read_named_character(cursor: &mut Cursor) -> Option<char> {
    let simple = [("s", ' '), ("n", '\n'), ("t", '\t')];
    if let Some((name, c)) = simple.into_iter().find(|(name, _)| cursor.rest.starts_with(name)) {
        cursor.advance(name.len());
        return Some(c);
    }
    let (number, _) = cursor.rest.strip_prefix("u{")?.split_once('}')?;
    let c = u32::from_str_radix(number, 16).ok().and_then(char::from_u32)?;
    cursor.advance("u{}".len() + number.len());
    Some(c)
}

/// Reads one word. Five words turn out to be symbols: `.` `..` `_` `?`
/// and `\`. They count only when they stand alone, so `3.14`, `is_zero` and
/// `list?` stay words.
fn read_word(cursor: &mut Cursor) -> Result<Token, Error> {
    let mut word = String::new();
    let mut has_escape = false;

    while let Some(next) = cursor.rest.chars().next() {
        let ends_word = next.is_whitespace()
            || ['{', '}'].contains(&next)
            || starts_comment(cursor.rest)
            || mark_at(cursor.rest).is_some();
        if ends_word {
            break;
        }
        if next != '\\' {
            word.push(next);
            cursor.advance(next.len_utf8());
            continue;
        }

        // A backslash. Alone, it means "the function being defined".
        // Otherwise it strips the special meaning from what follows it.
        let backslash_at = cursor.at;
        cursor.advance(1);
        let ends_here = cursor.rest.chars().next().map_or(true, char::is_whitespace);
        if ends_here && word.is_empty() && !has_escape {
            return Ok(Token::Symbol(Symbol::Recurse));
        }
        has_escape = true;
        if let Some(c) = read_named_character(cursor) {
            word.push(c);
            continue;
        }
        let escaped = escapable_at(cursor.rest).ok_or_else(|| Error {
            message: "`\\` goes before a special symbol, or `s`, `n`, `t` or `u{...}`".to_string(),
            at: backslash_at,
            unfinished: false,
        })?;
        word.push_str(escaped);
        cursor.advance(escaped.len());
    }

    Ok(match word.as_str() {
        "." if !has_escape => Token::Symbol(Symbol::Any),
        ".." if !has_escape => Token::Symbol(Symbol::Rest),
        "_" if !has_escape => Token::Symbol(Symbol::Ignore),
        "?" if !has_escape => Token::Symbol(Symbol::Choose),
        _ => Token::Word(word.into()),
    })
}

/// The special symbol that `text` starts with, for use after a backslash.
fn escapable_at(text: &str) -> Option<&'static str> {
    if let Some((mark, _)) = mark_at(text) {
        return Some(mark);
    }
    ALONE.into_iter().chain(["\\", "{", "}", "//", "/*"]).find(|symbol| text.starts_with(symbol))
}

/// The text not read yet, and the position it starts at.
struct Cursor<'a> {
    rest: &'a str,
    at: Position,
}

impl Cursor<'_> {
    /// Moves past `bytes` bytes, keeping the line and column right.
    fn advance(&mut self, bytes: usize) {
        let (passed, rest) = self.rest.split_at(bytes);
        for c in passed.chars() {
            if c == '\n' {
                self.at.line += 1;
                self.at.column = 1;
            } else {
                self.at.column += 1;
            }
        }
        self.rest = rest;
    }
}

// ---------------------------------------------------------------------------
// Checking brackets
// ---------------------------------------------------------------------------

/// Makes sure that every bracket has a partner of the same kind.
fn check_brackets(items: &[Item]) -> Result<(), Error> {
    let mut unclosed: Vec<(Bracket, Position)> = Vec::new();

    for item in items {
        match item.token {
            Token::Open(bracket) => unclosed.push((bracket, item.at)),
            Token::Close(bracket) => match unclosed.pop() {
                None => return fail(item.at, format!("`{}` closes nothing", close_text(bracket))),
                Some((open, at)) if open != bracket => {
                    return fail(item.at, format!(
                        "`{}` cannot close the `{}` from line {}, column {}",
                        close_text(bracket), open_text(open), at.line, at.column
                    ));
                }
                Some(_) => {}
            },
            Token::Semicolon if unclosed.is_empty() => {
                return fail(item.at, "`;` only has a meaning inside brackets");
            }
            _ => {}
        }
    }

    match unclosed.last() {
        Some((open, at)) => fail_unfinished(*at, format!("this `{}` is never closed", open_text(*open))),
        None => Ok(()),
    }
}

pub fn fail<T>(at: Position, message: impl Into<String>) -> Result<T, Error> {
    Err(Error { message: message.into(), at, unfinished: false })
}

/// Fails because the source stops too early.
pub fn fail_unfinished<T>(at: Position, message: impl Into<String>) -> Result<T, Error> {
    Err(Error { message: message.into(), at, unfinished: true })
}

fn open_text(bracket: Bracket) -> &'static str {
    match bracket {
        Bracket::Round => "(",
        Bracket::Angle => "<",
        Bracket::Square => "[",
    }
}

fn close_text(bracket: Bracket) -> &'static str {
    match bracket {
        Bracket::Round => ")",
        Bracket::Angle => ">",
        Bracket::Square => "]",
    }
}

// ---------------------------------------------------------------------------
// Finding the parts of a row of items
// ---------------------------------------------------------------------------

/// Splits a row into values. A value is one word, one symbol, or everything
/// from an opening bracket to its partner. `a (b c) d` holds three.
pub fn split_values(items: &[Item]) -> Vec<&[Item]> {
    let mut values = Vec::new();
    let mut start = 0;
    let mut depth = 0;
    for (index, item) in items.iter().enumerate() {
        match item.token {
            Token::Open(_) => depth += 1,
            Token::Close(_) => depth -= 1,
            _ => {}
        }
        if depth == 0 {
            values.push(&items[start..=index]);
            start = index + 1;
        }
    }
    values
}

/// Splits a row at each `;` that is not inside a further bracket.
/// There is always at least one section, which may be empty.
pub fn split_sections(items: &[Item]) -> Vec<&[Item]> {
    let mut sections = Vec::new();
    let mut start = 0;
    let mut depth = 0;
    for (index, item) in items.iter().enumerate() {
        match item.token {
            Token::Open(_) => depth += 1,
            Token::Close(_) => depth -= 1,
            Token::Semicolon if depth == 0 => {
                sections.push(&items[start..index]);
                start = index + 1;
            }
            _ => {}
        }
    }
    sections.push(&items[start..]);
    sections
}

/// The alternatives of a sum type, given what is inside its brackets.
/// `[a b]` and `[a ; b]` both have two. `None` means that one of them is not a
/// single value, as in `[a b ; c]`.
pub fn alternatives(items: &[Item]) -> Option<Vec<&[Item]>> {
    let sections = split_sections(items);
    if sections.len() == 1 {
        return Some(split_values(items));
    }
    let all_single = sections.iter().all(|section| split_values(section).len() == 1);
    all_single.then_some(sections)
}

/// What is inside a value's brackets, if it has brackets of this kind.
pub fn inside(value: &[Item], bracket: Bracket) -> Option<&[Item]> {
    match open(value) {
        [first, inner @ .., _] if first.token == Token::Open(bracket) => Some(inner),
        _ => None,
    }
}

// ---------------------------------------------------------------------------
// Items back to text
// ---------------------------------------------------------------------------

/// Writes items back as source that reads as the same items. A list of letters
/// is written as text if any of them came from text.
pub fn write(items: &[Item]) -> String {
    let items = unseal(items);
    let mut parts = Vec::new();
    let mut rest = &items[..];
    while let Some((item, after)) = rest.split_first() {
        rest = after;
        if let Some((text, length)) = text_at_start(item, after) {
            parts.push(write_text(&text));
            rest = &after[length..];
        } else {
            parts.push(write_item(item));
        }
    }
    parts.join(" ")
}

/// Writes a value the way it is printed: the letters of text or a word as they
/// are, and the contents of a list with spaces in between.
pub fn write_plainly(value: &[Item]) -> String {
    let value = &unseal(value)[..];
    let plain = |value: &[Item]| match value {
        [Item { token: Token::Word(word), .. }] => word.to_string(),
        [open, rest @ ..] => text_at_start(open, rest).map_or_else(|| write(value), |(text, _)| text),
        [] => String::new(),
    };
    match inside(value, Bracket::Round) {
        Some(items) if text_at_start(&value[0], &value[1..]).is_none() => {
            split_values(items).into_iter().map(plain).collect::<Vec<_>>().join(" ")
        }
        _ => plain(value),
    }
}

/// Writes items without using `{ }`, so that text is shown as the list it is.
pub fn write_as_lists(items: &[Item]) -> String {
    unseal(items).iter().map(write_item).collect::<Vec<_>>().join(" ")
}

fn write_item(item: &Item) -> String {
    match &item.token {
        Token::Word(word) => escape(word),
        Token::Symbol(symbol) => symbol.text().to_string(),
        Token::Open(bracket) => open_text(*bracket).to_string(),
        Token::Close(bracket) => close_text(*bracket).to_string(),
        Token::Semicolon => ";".to_string(),
        Token::Sealed(value) => write(value.open()),
    }
}

/// If a list of letters starts here, and at least one of them came from text,
/// gives the text and how many items after the `(` it takes up.
fn text_at_start(open: &Item, after: &[Item]) -> Option<(String, usize)> {
    if open.token != Token::Open(Bracket::Round) {
        return None;
    }
    let mut text = String::new();
    let mut any_from_text = open.from_text; // so that `{}` stays `{}`
    for (index, item) in after.iter().enumerate() {
        match &item.token {
            Token::Word(word) if word.chars().count() == 1 => text.push_str(word),
            Token::Close(_) if any_from_text => return Some((text, index + 1)),
            _ => return None,
        }
        any_from_text |= item.from_text;
    }
    None
}

fn escape(word: &str) -> String {
    if ALONE.contains(&word) {
        return format!("\\{word}");
    }
    if COMPARISONS.contains(&word) {
        return word.to_string();
    }
    let mut out = String::new();
    let mut rest = word;
    while let Some(next) = rest.chars().next() {
        if next.is_whitespace() {
            out.push_str(&name_character(next));
            rest = &rest[next.len_utf8()..];
            continue;
        }
        let is_special = mark_at(rest).is_some() || starts_comment(rest) || ['\\', '{', '}'].contains(&next);
        let length = match escapable_at(rest) {
            Some(symbol) if is_special => {
                out.push('\\');
                symbol.len()
            }
            _ => next.len_utf8(),
        };
        out.push_str(&rest[..length]);
        rest = &rest[length..];
    }
    out
}

fn write_text(text: &str) -> String {
    let mut out = String::from("{");
    for c in text.chars() {
        match c {
            ' ' => out.push(c),
            '{' | '}' | '\\' => out.extend(['\\', c]),
            _ if c.is_whitespace() => out.push_str(&name_character(c)),
            _ => out.push(c),
        }
    }
    out + "}"
}

/// The opposite of `read_named_character`.
fn name_character(c: char) -> String {
    match c {
        ' ' => "\\s".to_string(),
        '\n' => "\\n".to_string(),
        '\t' => "\\t".to_string(),
        _ => format!("\\u{{{:x}}}", u32::from(c)),
    }
}

/// Draws one item per line, indented by depth, so the shape is easy to see.
pub fn outline(items: &[Item]) -> String {
    let mut out = String::new();
    let mut section_numbers: Vec<usize> = Vec::new(); // one for each open bracket

    for (index, item) in items.iter().enumerate() {
        let indent = |depth: usize| "    ".repeat(depth);
        let depth = section_numbers.len();
        match &item.token {
            // The whole text is drawn at its `(`.
            Token::Word(_) | Token::Close(_) if item.from_text => continue,
            Token::Open(_) if item.from_text => {
                let length = items[index + 1..].iter().take_while(|item| matches!(item.token, Token::Word(_))).count();
                let text = write(&items[index..index + length + 2]);
                out.push_str(&format!("{}text {}\n", indent(depth), if length == 0 { "{}" } else { &text }));
                continue;
            }
            Token::Word(_) => out.push_str(&format!("{}word {}\n", indent(depth), write_item(item))),
            Token::Close(_) => {
                section_numbers.pop();
            }
            Token::Open(bracket) => {
                let name = match bracket {
                    Bracket::Round => "list",
                    Bracket::Angle => "context",
                    Bracket::Square => "sum",
                };
                out.push_str(&format!("{}{name}\n", indent(depth)));
                section_numbers.push(0);
            }
            Token::Symbol(symbol) => out.push_str(&format!("{}{}\n", indent(depth), symbol.text())),
            Token::Semicolon | Token::Sealed(_) => {}
        }

        // An opening bracket and a `;` both begin a new section.
        if matches!(item.token, Token::Open(_) | Token::Semicolon) {
            let is_empty = matches!(items[index + 1].token, Token::Close(_) | Token::Semicolon);
            let depth = section_numbers.len();
            let number = section_numbers.last_mut().expect("a section is always inside a bracket");
            *number += 1;
            let note = if is_empty { " (empty)" } else { "" };
            out.push_str(&format!("{}  section {number}{note}\n", indent(depth - 1)));
        }
    }
    out
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    /// Reads the source and writes it back with standard spacing.
    fn normal(source: &str) -> String {
        write(&read(source).unwrap_or_else(|e| panic!("{source:?}: {e}")))
    }

    /// The first thing in the source.
    fn first(source: &str) -> Token {
        read(source).unwrap()[0].token.clone()
    }

    fn error(source: &str) -> String {
        read(source).expect_err("should not have been readable").to_string()
    }

    #[test]
    fn marks_do_not_need_spaces() {
        assert_eq!(normal("1 dup@"), "1 dup @");
        assert_eq!(normal("(0->acc)"), "( 0 -> acc )");
        assert_eq!(normal("n:int"), "n : int");
        assert_eq!(normal("<a:int:=1>"), "< a : int := 1 >");
    }

    #[test]
    fn patterns_read_the_same_with_or_without_spaces() {
        assert_eq!(normal("_=digit"), "_ = digit");
        assert_eq!(normal("d:digit=[0 1 2]"), "d : digit = [ 0 1 2 ]");
        assert_eq!(normal("w=(f b=.. l)"), "w = ( f b = .. l )");
        assert_eq!(normal("0<->acc"), "0 <-> acc");
        assert_eq!(normal("_=#b"), "_ = # b");
    }

    #[test]
    fn dot_and_underscore_are_symbols_only_when_alone() {
        assert_eq!(first("."), Token::Symbol(Symbol::Any));
        assert_eq!(first("_"), Token::Symbol(Symbol::Ignore));
        assert_eq!(first(".."), Token::Symbol(Symbol::Rest));
        assert_eq!(first("..."), Token::Word("...".into()));
        assert_eq!(first("3.14"), Token::Word("3.14".into()));
        assert_eq!(first("is_zero"), Token::Word("is_zero".into()));
        assert_eq!(first("?"), Token::Symbol(Symbol::Choose));
        assert_eq!(first("list?"), Token::Word("list?".into()));
    }

    #[test]
    fn words_are_written_without_needless_escapes() {
        for word in ["3.14", "is_zero", "list?", "<=", "\\.", "\\?", "\\<", "a\\@b"] {
            assert_eq!(normal(word), word);
        }
    }

    #[test]
    fn alternatives_of_a_sum_type() {
        let count = |source: &str| {
            alternatives(inside(&read(source).unwrap(), Bracket::Square).unwrap()).map(|found| found.len())
        };
        assert_eq!(count("[a (b c)]"), Some(2));
        assert_eq!(count("[a ; (b c)]"), Some(2));
        assert_eq!(count("[]"), Some(0));
        assert_eq!(count("[a b ; c]"), None);
        assert_eq!(count("[a ; ]"), None);
    }

    #[test]
    fn an_angle_before_a_call_is_a_comparison() {
        assert_eq!(first("< @"), Token::Word("<".into()));
        assert_eq!(first(">@"), Token::Word(">".into()));
        assert_eq!(first("<=>"), Token::Word("<=>".into()));
        // The first `<` and the last `>` are brackets; the middle one is not.
        assert_eq!(normal("<a b < @>"), "< a b \\< @ >");
    }

    #[test]
    fn backslash_escapes_or_recurses() {
        assert_eq!(first("\\->"), Token::Word("->".into()));
        assert_eq!(first("1\\@1"), Token::Word("1@1".into()));
        assert_eq!(first("\\<="), Token::Word("<=".into()));
        assert_eq!(first("\\."), Token::Word(".".into()));
        assert_eq!(first("\\ @"), Token::Symbol(Symbol::Recurse));
    }

    #[test]
    fn empty_sections_are_kept() {
        let items = read("<4;;2>").unwrap();
        let sections = split_sections(inside(&items, Bracket::Angle).unwrap());
        let sizes: Vec<usize> = sections.iter().map(|section| section.len()).collect();
        assert_eq!(sizes, [1, 0, 1]);
    }

    #[test]
    fn values_keep_their_brackets_together() {
        let items = read("a (b (c) d) <e ; f> g").unwrap();
        let values: Vec<String> = split_values(&items).into_iter().map(write).collect();
        assert_eq!(values, ["a", "( b ( c ) d )", "< e ; f >", "g"]);
    }

    #[test]
    fn outlines() {
        assert_eq!(outline(&read("<4;;(a)> f").unwrap()), "\
context
  section 1
    word 4
  section 2 (empty)
  section 3
    list
      section 1
        word a
word f
");
    }

    #[test]
    fn the_older_arm_style_still_reads() {
        normal("((n) is_zero (0 -> true) (false)) -> @");
        normal("((w) -> (w -> \\ -> @)) -> @");
    }

    #[test]
    fn errors_say_where() {
        assert_eq!(error("(a"), "line 1, column 1: this `(` is never closed");
        assert_eq!(error("a\n )"), "line 2, column 2: `)` closes nothing");
        assert_eq!(error("(a>"), "line 1, column 3: `>` cannot close the `(` from line 1, column 1");
        assert_eq!(error("a ; b"), "line 1, column 3: `;` only has a meaning inside brackets");
        assert!(error("a\\x").starts_with("line 1, column 2: `\\` goes before a special symbol"));
    }

    #[test]
    fn a_million_brackets_are_fine() {
        let source = "(".repeat(1_000_000) + &")".repeat(1_000_000);
        let items = read(&source).unwrap();
        assert_eq!(items, items.clone());
        assert_eq!(read(&write(&items)).unwrap(), items);
    }

    /// Every Rust snippet in the walkthrough must be copied from the source, so
    /// the two cannot drift apart.
    #[test]
    fn the_walkthrough_quotes_real_code() {
        let code = [
            include_str!("docs.rs"),
            include_str!("reader.rs"),
            include_str!("pattern.rs"),
            include_str!("range.rs"),
            include_str!("types.rs"),
            include_str!("function.rs"),
            include_str!("fill.rs"),
            include_str!("back.rs"),
            include_str!("check.rs"),
            include_str!("evaluate.rs"),
            include_str!("evaluate/line.rs"),
            include_str!("integer.rs"),
        ].concat();
        let walkthrough = include_str!("../WALKTHROUGH.md");
        let snippets: Vec<&str> = walkthrough.split("```rust\n").skip(1)
            .map(|rest| rest.split("```").next().unwrap()).collect();
        assert!(!snippets.is_empty());
        for snippet in snippets {
            assert!(code.contains(snippet), "not in the source:\n{snippet}");
        }
    }

    #[test]
    fn sealed_values() {
        let seal = |code: &str| Item::new(Token::Sealed(Sealed::new(&read(code).unwrap())), Position { line: 1, column: 1 });
        let mut outer = read("(1 2)").unwrap();
        outer.insert(2, seal("(a (b) {hi})"));
        assert_eq!(write(&outer), "( 1 ( a ( b ) {hi} ) 2 )");
        assert_eq!(split_values(inside(&outer, Bracket::Round).unwrap()).len(), 3);
        assert_eq!(seal("(a b)"), seal("(a b)"));
        assert_ne!(seal("(a b)"), seal("(a c)"));
        assert_ne!(seal("(a b)"), seal("(a b c)"));

        // Letting go of a very long chain doesn't need a deep call stack.
        let mut chain = seal("()");
        for _ in 0..300_000 {
            chain = Item::new(Token::Sealed(Sealed::new(&[chain])), Position { line: 1, column: 1 });
        }
        drop(chain);
    }

    #[test]
    fn comments_are_skipped() {
        assert_eq!(normal("1 // two\n3"), "1 3");
        assert_eq!(normal("1 // two"), "1");
        assert_eq!(normal("1 /* 2\n // */ 3 /**/ 4"), "1 3 4");
        assert_eq!(normal("a /* b /* c */ d */ e"), "a e");
        assert_eq!(normal("a//b"), "a");
        assert_eq!(normal("a/b / *"), "a/b / *");
        assert_eq!(normal("a\\//b"), "a\\//b");
        assert_eq!(read("// x\n  /* y\n */ z").unwrap()[0].at, Position { line: 3, column: 5 });
        assert_eq!(error("1 /* 2 /* */"), "line 1, column 3: this `/*` is never closed");
    }

    #[test]
    fn text_is_a_list_of_letters() {
        assert_eq!(read("{hi you}").unwrap(), read("(h i \\s y o u)").unwrap());
        assert_eq!(read("{}").unwrap(), read("()").unwrap());
        assert_eq!(read("{a@}").unwrap(), read("(a \\@)").unwrap());
        assert_eq!(read("{a\nb\\tc}").unwrap(), read("(a \\n b \\t c)").unwrap());
        assert_eq!(read("{a\r\nb}").unwrap(), read("{a\nb}").unwrap());
        assert_eq!(read("{\\u{e9}}").unwrap(), read("{\u{e9}}").unwrap());
        assert_eq!(split_values(&read("{hello world} x").unwrap()).len(), 2);
    }

    #[test]
    fn text_is_written_as_it_was_read() {
        for text in ["{hello  world}", "{(c // d; @}", "{\\{ \\} \\\\}", "{a\\nb\\tc}", "{a\\u{a0}b}"] {
            assert_eq!(normal(text), text);
        }
        assert_eq!(normal("{a {b} c}"), "{a \\{b\\} c}");
        assert_eq!(normal("(h i)"), "( h i )");
        assert_eq!(normal("a{b}c"), "a {b} c");
        assert_eq!(write_as_lists(&read("{a b}").unwrap()), "( a \\s b )");
        assert_eq!(normal("a\\sb"), "a\\sb");
        assert_eq!(outline(&read("{a b} {}").unwrap()), "text {a b}\ntext {}\n");
    }

    #[test]
    fn text_mistakes() {
        assert_eq!(error("x {a {b}"), "line 1, column 3: this `{` is never closed");
        assert_eq!(error("{a}}"), "line 1, column 4: `}` closes nothing");
        assert!(error("{a \\x}").contains("line 1, column 4"));
        assert!(error("{\\u{zz}}").contains("in text"));
        assert!(error("{\\u{d800}}").contains("in text"));
    }

    /// Tries every string of up to 5 characters over two alphabets of awkward
    /// ones. None may crash, and any that reads must survive being written out
    /// and read again.
    #[test]
    fn every_short_program_survives_a_round_trip() {
        let marks = ['a', ' ', '(', ')', '<', '>', ';', ':', '=', '-', '.', '_', '\\', '@', '[', ']', '#', '?'];
        let text = ['a', 'n', 's', ' ', '\n', '{', '}', '\\', '/', '*', '(', ')'];
        assert!(round_trips(&marks) > 100_000);
        assert!(round_trips(&text) > 10_000);
    }

    /// Returns how many programs could be read.
    fn round_trips(alphabet: &[char]) -> usize {
        let mut programs = vec![String::new()];
        let mut readable = 0;
        for _ in 0..5 {
            let mut longer = Vec::with_capacity(programs.len() * alphabet.len());
            for program in &programs {
                for c in alphabet {
                    let next = format!("{program}{c}");
                    if let Ok(items) = read(&next) {
                        readable += 1;
                        let once = write(&items);
                        let again = read(&once).unwrap_or_else(|e| panic!("{next:?} {once:?} {e}"));
                        assert_eq!(items, again, "{next:?}");
                    }
                    longer.push(next);
                }
            }
            programs = longer;
        }
        readable
    }
}

//! Types, and whether a value belongs to one.
//!
//! A type is a sum type: a row of alternatives in `[ ]`. Inside a type a bare
//! word is itself, and `name:type` is a *hole* that any value of that type can
//! fill:
//!
//!     [true false]       two words
//!     [0 (s n:nat)]      zero, or `s` with any nat
//!     [d:digit _:bool]   anything that is a digit or a bool
//!     [0 .. 9]           any integer from 0 to 9
//!     [.. -1 ; 1 ..]     any integer except 0
//!     [a .. z]           any of these letters
//!
//! A hole can refer to the type it is in. So types are not copied into each
//! other. They are kept in one table, and a hole holds the key of its type.

use crate::pattern::{is_number, Names};
use crate::range::Range;
use crate::reader::{fail, inside, split_sections, split_values, unseal, unsealed, write_as_lists, Bracket, Error, Item, Position, Symbol, Token};
use std::borrow::Cow;
use std::collections::HashMap;
use std::rc::Rc;

/// How a type is looked up: its name, or its source if it was written out,
/// as in `d:[0 1]`.
pub type Key = Rc<str>;

/// One alternative of a type, as a flat row.
pub type Shape = Vec<Piece>;

#[derive(Clone, Debug, PartialEq)]
pub enum Piece {
    /// This exact token.
    Exact(Token),
    /// `n:nat`, any one value of that type. Its name is only for the reader.
    Hole(Key),
    /// `0 .. 9`, any one word in the range.
    Between(Option<End>, Option<End>),
}

/// The end of a range. In a pattern it can be `#a`, the value of a name.
#[derive(Clone, Debug, PartialEq)]
pub enum End {
    Word(Rc<str>),
    SameAs(Rc<str>),
}

#[derive(Default)]
pub struct Types {
    known: HashMap<Key, Vec<Shape>>,
}

/// The key of a type, given what follows its `:`. `None` if that is neither a
/// name nor a sum type.
pub fn key_of(value: &[Item]) -> Option<Key> {
    match value {
        [Item { token: Token::Word(word), .. }] if !is_number(word) => Some(word.clone()),
        _ if inside(value, Bracket::Square).is_some() => Some(write_as_lists(value).into()),
        _ => None,
    }
}

impl Types {
    pub fn is_known(&self, key: &str) -> bool {
        self.known.contains_key(key)
    }

    pub fn alternatives(&self, key: &str) -> &[Shape] {
        &self.known[key]
    }

    /// Finds a small value of each type. A type that has none is left out.
    ///
    /// A shape can be filled once there is a value for each of its holes. So
    /// this starts with shapes that have no holes, and goes over the types
    /// again until a round finds nothing new.
    pub fn examples(&self, at: Position) -> HashMap<Key, Vec<Item>> {
        let mut found: HashMap<Key, Vec<Item>> = HashMap::new();
        loop {
            let mut new = Vec::new();
            for (key, shapes) in &self.known {
                if found.contains_key(key) {
                    continue;
                }
                let fill = |piece: &Piece| match piece {
                    Piece::Exact(token) => Some(vec![Item::new(token.clone(), at)]),
                    Piece::Hole(key) => found.get(key).cloned(),
                    Piece::Between(from, to) => {
                        let range = fixed_range(from, to)?;
                        Some(vec![Item::new(Token::Word(range.example().into()), at)])
                    }
                };
                let example = shapes.iter().find_map(|shape| shape.iter().map(fill).collect::<Option<Vec<_>>>());
                if let Some(example) = example {
                    new.push((key.clone(), example.concat()));
                }
            }
            if new.is_empty() {
                return found;
            }
            found.extend(new);
        }
    }

    /// Adds a type, and returns the types that its holes need, as source.
    pub fn add(&mut self, key: Key, sum: &[Item]) -> Result<Vec<Vec<Item>>, Error> {
        let inner = inside(sum, Bracket::Square).expect("the caller checked that this is a sum type");
        let mut shapes = Vec::new();
        let mut needed = Vec::new();

        // Alternatives are divided by spaces, or by `;`.
        let sections = split_sections(inner);
        for section in &sections {
            let parts = split_parts(section);
            if sections.len() > 1 && parts.len() != 1 {
                return fail(sum[0].at, "each alternative of a type has to be a single value");
            }
            for part in parts {
                let is_range = split_values(part).iter().any(|value| value[0].token == Token::Symbol(Symbol::Rest));
                shapes.push(if is_range { parse_range(part)? } else { parse_shape(part, &mut needed)? });
            }
        }
        self.known.insert(key, shapes);
        Ok(needed)
    }
}

/// Splits a row into alternatives, keeping each `name:type` and each range
/// together.
fn split_parts(items: &[Item]) -> Vec<&[Item]> {
    let mut parts = Vec::new();
    let mut start = 0;
    let mut end = 0;
    let mut joins = false; // whether the next value belongs with the last one
    for value in split_values(items) {
        let is_link = matches!(value[0].token, Token::Symbol(Symbol::Colon | Symbol::Rest));
        if !is_link && !joins && end > start {
            parts.push(&items[start..end]);
            start = end;
        }
        joins = is_link || value[0].token == Token::Symbol(Symbol::Same);
        end += value.len();
    }
    if end > start {
        parts.push(&items[start..end]);
    }
    parts
}

/// Reads `0 .. 9`, where either end can be left out.
fn parse_range(items: &[Item]) -> Result<Shape, Error> {
    let at = items[0].at;
    let middle = items.iter().position(|item| item.token == Token::Symbol(Symbol::Rest));
    let (before, after) = items.split_at(middle.expect("the caller found one"));

    let parse_end = |items: &[Item]| match items {
        [] => Ok(None),
        [Item { token: Token::Word(word), .. }] => Ok(Some(End::Word(word.clone()))),
        [same, Item { token: Token::Word(name), .. }] if same.token == Token::Symbol(Symbol::Same) => {
            Ok(Some(End::SameAs(name.clone())))
        }
        _ => fail(at, "a range goes from one word to another, as in `0 .. 9`"),
    };
    let (from, to) = (parse_end(before)?, parse_end(&after[1..])?);

    // With a name at one end, this can only be checked when it is used.
    if !matches!((&from, &to), (Some(End::SameAs(_)), _) | (_, Some(End::SameAs(_)))) {
        match range_of_words(&from, &to) {
            None => return fail(at, "the ends of a range are two integers or two letters"),
            Some(range) if range.is_empty() => return fail(at, "this range is backwards, so nothing is in it"),
            Some(_) => {}
        }
    }
    Ok(vec![Piece::Between(from, to)])
}

fn range_of_words(from: &Option<End>, to: &Option<End>) -> Option<Range> {
    let word = |end: &Option<End>| match end {
        Some(End::Word(word)) => Some(word.clone()),
        _ => None,
    };
    Range::new(word(from).as_deref(), word(to).as_deref())
}

/// A range that doesn't depend on any name.
pub fn fixed_range(from: &Option<End>, to: &Option<End>) -> Option<Range> {
    let has_name = |end: &Option<End>| matches!(end, Some(End::SameAs(_)));
    if has_name(from) || has_name(to) { None } else { range_of_words(from, to) }
}

/// Turns the source of one alternative into pieces.
fn parse_shape(items: &[Item], needed: &mut Vec<Vec<Item>>) -> Result<Shape, Error> {
    let mut shape = Shape::new();
    let mut index = 0;
    while index < items.len() {
        let is_hole = items.get(index + 1).is_some_and(|next| next.token == Token::Symbol(Symbol::Colon));
        if !is_hole {
            if items[index].token == Token::Symbol(Symbol::Colon) {
                return fail(items[index].at, "a `:` in a type needs a name before it, as in `n:nat`");
            }
            if matches!(items[index].token, Token::Symbol(Symbol::Rest | Symbol::Same)) {
                return fail(items[index].at, "inside a list, a range needs a name and brackets, as in `(s n:[0 .. 9])`");
            }
            shape.push(Piece::Exact(items[index].token.clone()));
            index += 1;
            continue;
        }

        let colon = &items[index + 1];
        if !matches!(items[index].token, Token::Word(_) | Token::Symbol(Symbol::Ignore)) {
            return fail(colon.at, "a `:` in a type needs a name before it, as in `n:nat`");
        }
        let source = first_value(&items[index + 2..]);
        let Some(key) = key_of(source) else {
            return fail(colon.at, "expected a type after `:`, such as `[0 1 2]` or the name of one");
        };
        index += 2 + source.len();
        if items.get(index).is_some_and(|next| next.token == Token::Symbol(Symbol::Equals)) {
            return fail(items[index].at, "`=` after a type is not built yet inside another type");
        }
        needed.push(source.to_vec());
        shape.push(Piece::Hole(key));
    }
    Ok(shape)
}

/// The value at the front of a row. It is empty if a list ends there.
pub fn first_value(items: &[Item]) -> &[Item] {
    let mut depth = 0;
    for (index, item) in items.iter().enumerate() {
        match item.token {
            Token::Close(_) | Token::Semicolon if depth == 0 => return &[],
            Token::Open(_) => depth += 1,
            Token::Close(_) => depth -= 1,
            _ => {}
        }
        if depth == 0 {
            return &items[..=index];
        }
    }
    &[]
}

// ---------------------------------------------------------------------------
// Values that are not fully known
// ---------------------------------------------------------------------------

/// The answer to a question about a value.
///
/// While a program runs, values are known and the answer is yes or no. The
/// checker in `check.rs` asks the same questions about values it only knows
/// the type of, and then the answer can depend on what the value turns out
/// to be.
#[derive(Clone, Debug, PartialEq)]
pub enum Answer {
    Yes,
    No,
    Depends(Unsure),
}

/// Why there is no answer yet.
#[derive(Clone, Debug, PartialEq)]
pub struct Unsure {
    /// The unknown that it depends on.
    pub name: Rc<str>,
    /// If the unknown is in a range, the part of it that would give another
    /// answer than the rest. `None` if there is no such part to point to.
    pub part: Option<Range>,
    /// If the unknown could be anything, the type that it may or may not belong to.
    pub of_type: Option<Key>,
}

impl From<bool> for Answer {
    fn from(yes: bool) -> Answer {
        if yes { Answer::Yes } else { Answer::No }
    }
}

/// What is known about a value that isn't known.
#[derive(Clone, Debug, PartialEq)]
pub enum Unknown {
    /// It could be anything, and no part of the program mentions it. It doesn't
    /// belong to any of these types, which have been tried by themselves.
    ///
    /// Every test refuses it. That is safe where a refusal only means that an arm
    /// doesn't match: if a later arm takes this, it takes every other value too. It
    /// isn't safe where a refusal decides how values are shared out, because that
    /// can make an arm match. `World::fits_optional` asks about the type there.
    Anything(Vec<Key>),
    Of(Key),
    Within(Range),
}

/// Words that stand for unknown values.
pub type Unknowns = HashMap<Rc<str>, Unknown>;

/// An escaped word in the source can have the same spelling as a placeholder.
/// Only clones of the checker’s own word represent the unknown.
pub(crate) fn unknown_in<'a>(unknowns: &'a Unknowns, item: &Item) -> Option<(&'a Rc<str>, &'a Unknown)> {
    let Token::Word(word) = &item.token else { return None };
    unknowns.get_key_value(word).filter(|(key, _)| Rc::ptr_eq(key, word))
}

/// What is needed to answer questions about values.
#[derive(Clone, Copy)]
pub struct World<'a> {
    pub types: &'a Types,
    pub unknowns: &'a Unknowns,
}

impl World<'_> {
    /// If an item stands for an unknown, its name and what is known about it.
    pub fn unknown(&self, item: &Item) -> Option<(&Rc<str>, &Unknown)> {
        unknown_in(self.unknowns, item)
    }

    /// Whether a value is exactly this token.
    pub fn is_token(&self, value: &[Item], token: &Token) -> Answer {
        let [item] = value else { return Answer::No };
        match (self.unknown(item), token) {
            (None, _) => (item.token == *token).into(),
            (Some((name, Unknown::Of(_))), _) => depends(name, None),
            (Some((name, Unknown::Within(range))), Token::Word(word)) => match range.part_with_word(word) {
                Some(part) => depends(name, Some(part)),
                None => Answer::No,
            },
            _ => Answer::No,
        }
    }

    /// Whether two values are the same.
    pub fn is_same(&self, a: &[Item], b: &[Item]) -> Answer {
        let (mut a, mut b) = (unsealed(a), unsealed(b));
        let (x, y) = loop {
            match (a.next(), b.next()) {
                (None, None) => return Answer::Yes,
                (Some(x), Some(y)) if x == y && self.unknown(x).is_some() == self.unknown(y).is_some() => {}
                (Some(x), Some(y)) => break (x, y),
                _ => return Answer::No,
            }
        };
        // Everything up to here is equal, so this is where it is decided. If
        // one list ends here, no value can make up for that.
        if matches!(x.token, Token::Close(_)) || matches!(y.token, Token::Close(_)) {
            return Answer::No;
        }
        match (self.unknown(x), self.unknown(y)) {
            (None, _) => self.is_token(std::slice::from_ref(y), &x.token),
            (_, None) => self.is_token(std::slice::from_ref(x), &y.token),
            (Some((_, Unknown::Anything(_))), _) | (_, Some((_, Unknown::Anything(_)))) => Answer::No,
            (Some((_, Unknown::Within(a))), Some((_, Unknown::Within(b)))) if a.overlap(b).is_none() => Answer::No,
            (Some((_, Unknown::Within(_))), Some((name, _))) | (Some((name, _)), _) => depends(name, None),
        }
    }

    /// Whether an item is a word in the range.
    fn is_between(&self, item: &Item, range: &Range) -> Answer {
        match (self.unknown(item), &item.token) {
            (None, Token::Word(word)) => range.contains(word).into(),
            (Some((name, Unknown::Of(_))), _) => depends(name, None),
            (Some((name, Unknown::Within(all))), _) => match all.overlap(range) {
                None => Answer::No,
                Some(part) if part == *all => Answer::Yes,
                Some(part) => depends(name, Some(part)),
            },
            _ => Answer::No,
        }
    }

    /// Works out a range whose ends may be names. The error is an unknown that
    /// it depends on. `None` if the ends can't make a range.
    fn find_range(&self, from: &Option<End>, to: &Option<End>, names: &Names) -> Result<Option<Range>, Unsure> {
        let mut words: [Option<Rc<str>>; 2] = [None, None];
        for (word, end) in words.iter_mut().zip([from, to]) {
            let name = match end {
                None => continue,
                Some(End::Word(end)) => {
                    *word = Some(end.clone());
                    continue;
                }
                Some(End::SameAs(name)) => name,
            };
            let Some([item]) = names.get(name).map(Vec::as_slice) else { return Ok(None) };
            match (self.unknown(item), &item.token) {
                (Some((_, Unknown::Anything(_))), _) => return Ok(None),
                (Some((name, _)), _) => return Err(Unsure { name: name.clone(), part: None, of_type: None }),
                (None, Token::Word(value)) => *word = Some(value.clone()),
                _ => return Ok(None),
            }
        }
        Ok(Range::new(words[0].as_deref(), words[1].as_deref()))
    }
}

fn depends(name: &Rc<str>, part: Option<Range>) -> Answer {
    Answer::Depends(Unsure { name: name.clone(), part, of_type: None })
}

// ---------------------------------------------------------------------------
// Belonging to a type
// ---------------------------------------------------------------------------

/// "Does this value belong to this type?", and how far we are with it.
struct Question<'a> {
    value: &'a [Item],
    key: &'a str,
    next_shape: usize,
    /// What the holes of the current shape still have to answer. `None` when
    /// no shape is being tried.
    holes: Option<Vec<(&'a [Item], &'a Key)>>,
}

impl<'a> World<'a> {
    /// Whether a value belongs to a type.
    ///
    /// A value belongs if it fits *any* of the shapes, and it fits a shape if
    /// *all* of its holes are filled by values that belong. Each hole is a
    /// question of the same kind, so the questions wait in a list, with the
    /// one being answered at the end.
    ///
    /// `names` is for ranges that end in a name, as in `[#a ..]`.
    pub fn belongs(&self, value: &'a [Item], key: &'a str, names: &Names) -> Answer {
        if let Cow::Owned(open) = unseal(value) {
            let world: World = *self; // one that needn't last as long
            return world.belongs(&open, key, names);
        }
        let mut questions: Vec<Question> = Vec::new();
        let mut to_ask = Some((value, key));
        let mut answered = None; // the answer to the question that just ended

        loop {
            if let Some((value, key)) = to_ask.take() {
                match self.quick_answer(value, key, &questions) {
                    Some(Answer::Depends(unsure)) => return Answer::Depends(unsure),
                    Some(answer) => answered = Some(answer == Answer::Yes),
                    None => questions.push(Question { value, key, next_shape: 0, holes: None }),
                }
            }
            let Some(question) = questions.last_mut() else {
                return answered.expect("a question that ended has an answer").into();
            };

            // One wrong hole rules out the shape.
            if answered.take() == Some(false) {
                question.holes = None;
            }
            if let Some(holes) = &mut question.holes {
                match holes.pop() {
                    Some((value, key)) => to_ask = Some((value, key)),
                    None => {
                        questions.pop();
                        answered = Some(true);
                    }
                }
                continue;
            }

            let Some(shape) = self.types.alternatives(question.key).get(question.next_shape) else {
                questions.pop();
                answered = Some(false);
                continue;
            };
            question.next_shape += 1;
            match self.fit(question.value, shape, names) {
                Ok(holes) => question.holes = holes,
                Err(unsure) => return Answer::Depends(unsure),
            }
        }
    }

    /// Whether a `.` with a type takes this value. If it doesn't, the value goes to the
    /// next part of the pattern, so for an unknown value both have to be tried.
    pub fn fits_optional(&self, value: &'a [Item], key: &'a Key) -> Answer {
        match self.unknown(&value[0]) {
            Some((name, Unknown::Anything(not))) if !not.contains(key) => {
                Answer::Depends(Unsure { name: name.clone(), part: None, of_type: Some(key.clone()) })
            }
            _ => self.belongs(value, key, &Names::new()),
        }
    }

    /// Answers that need no look at the type's shapes.
    fn quick_answer(&self, value: &[Item], key: &str, asked: &[Question]) -> Option<Answer> {
        if let [item] = value {
            if let Some((name, Unknown::Of(its_key))) = self.unknown(item) {
                return Some(if &**its_key == key { Answer::Yes } else { depends(name, None) });
            }
        }
        // In a type like `[x:t]` called `t`, a value belongs if it belongs.
        // That gives no reason to say yes, and asking again would never end.
        let same_value = |question: &&Question| std::ptr::eq(question.value, value);
        let going_round = asked.iter().rev().take_while(same_value).any(|question| question.key == key);
        going_round.then_some(Answer::No)
    }

    /// Lays a value along a shape. Gives back what is in each hole, or `None`
    /// if the rest doesn't fit, or an unknown that it depends on.
    fn fit(&self, value: &'a [Item], shape: &'a Shape, names: &Names) -> Result<Option<Vec<(&'a [Item], &'a Key)>>, Unsure> {
        let mut holes = Vec::new();
        let mut rest = value;
        for piece in shape {
            match piece {
                Piece::Hole(key) => {
                    let filling = first_value(rest);
                    if filling.is_empty() {
                        return Ok(None);
                    }
                    holes.push((filling, key));
                    rest = &rest[filling.len()..];
                }
                Piece::Exact(token) => {
                    let Some(item) = rest.first() else { return Ok(None) };
                    // An unknown can't be the end of a list.
                    if matches!(token, Token::Close(_)) && item.token != *token {
                        return Ok(None);
                    }
                    match self.is_token(&rest[..1], token) {
                        Answer::Yes => rest = &rest[1..],
                        Answer::No => return Ok(None),
                        Answer::Depends(unsure) => return Err(unsure),
                    }
                }
                Piece::Between(from, to) => {
                    let Some(item) = rest.first() else { return Ok(None) };
                    let Some(range) = self.find_range(from, to, names)? else { return Ok(None) };
                    match self.is_between(item, &range) {
                        Answer::Yes => rest = &rest[1..],
                        Answer::No => return Ok(None),
                        Answer::Depends(unsure) => return Err(unsure),
                    }
                }
            }
        }
        Ok(rest.is_empty().then_some(holes))
    }
}

/// The values of a type, if it has no holes.
pub fn plain_values(shapes: &[Shape], at: Position) -> Option<Vec<Vec<Item>>> {
    let plain = |piece: &Piece| match piece {
        Piece::Exact(token) => Some(Item::new(token.clone(), at)),
        Piece::Hole(_) | Piece::Between(..) => None,
    };
    shapes.iter().map(|shape| shape.iter().map(plain).collect()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::reader::{read, write};

    fn table(types: &[(&str, &str)]) -> Types {
        let mut table = Types::default();
        let mut waiting = Vec::new();
        for (name, sum) in types {
            waiting.extend(table.add((*name).into(), &read(sum).unwrap()).unwrap());
        }
        while let Some(source) = waiting.pop() {
            let key = key_of(&source).unwrap();
            if !table.is_known(&key) {
                waiting.extend(table.add(key, &source).unwrap());
            }
        }
        table
    }

    fn check(types: &Types, value: &str, key: &str) -> bool {
        let world = World { types, unknowns: &Unknowns::new() };
        world.belongs(&read(value).unwrap(), key, &Names::new()) == Answer::Yes
    }

    #[test]
    fn plain_types() {
        let types = table(&[("bool", "[true false]"), ("odd-ones", "[() ; (a b) ; [x]]"), ("none", "[]")]);
        assert!(check(&types, "true", "bool"));
        assert!(!check(&types, "(true)", "bool"));
        assert!(check(&types, "(a b)", "odd-ones") && check(&types, "[x]", "odd-ones") && check(&types, "()", "odd-ones"));
        assert!(!check(&types, "(a)", "odd-ones"));
        assert!(!check(&types, "x", "none"));
        let types = table(&[("digit", "[0 1 2]"), ("greeting", "[{hi} {yo}]")]);
        assert!(check(&types, "{hi}", "greeting") && check(&types, "(y o)", "greeting") && !check(&types, "hi", "greeting"));
    }

    #[test]
    fn ranges() {
        let types = table(&[("t", "[0 .. 9 x]"), ("not0", "[.. -1 1 ..]"), ("int", "[..]"), ("l", "[a .. z ; (n:[1 ..])]")]);
        assert!(check(&types, "9", "t") && check(&types, "x", "t") && !check(&types, "10", "t") && !check(&types, "(5)", "t"));
        assert!(check(&types, "-7", "not0") && check(&types, "7", "not0") && !check(&types, "0", "not0"));
        assert!(check(&types, "-7", "int") && !check(&types, "x", "int") && !check(&types, "()", "int"));
        assert!(check(&types, "q", "l") && check(&types, "(3)", "l") && !check(&types, "(0)", "l"));
    }

    #[test]
    fn types_that_refer_to_themselves() {
        let types = table(&[
            ("nat", "[0 (s n:nat)]"),
            ("tree", "[leaf (left:tree v:nat right:tree)]"),
        ]);
        assert!(check(&types, "0", "nat") && check(&types, "(s (s 0))", "nat"));
        assert!(!check(&types, "(s 1)", "nat") && !check(&types, "(s)", "nat") && !check(&types, "(s 0 0)", "nat"));
        assert!(check(&types, "((leaf 0 leaf) (s 0) leaf)", "tree"));
        assert!(!check(&types, "((leaf 0 leaf) leaf leaf)", "tree"));
        let deep = "(s ".repeat(300) + "0" + &")".repeat(300);
        assert!(check(&types, &deep, "nat"));
    }

    #[test]
    fn types_that_refer_to_each_other() {
        let types = table(&[
            ("even", "[0 (s n:odd)]"),
            ("odd", "[(s n:even)]"),
            ("either", "[a:even ; b:odd ; c:[x y]]"),
        ]);
        assert!(check(&types, "(s (s 0))", "even") && !check(&types, "(s (s 0))", "odd"));
        assert!(check(&types, "(s 0)", "either") && check(&types, "y", "either") && !check(&types, "z", "either"));
    }

    #[test]
    fn a_later_shape_is_tried_when_a_hole_fails() {
        let types = table(&[("t", "[(a x:[0]) (a x:[1])]")]);
        assert!(check(&types, "(a 0)", "t") && check(&types, "(a 1)", "t") && !check(&types, "(a 2)", "t"));
    }

    #[test]
    fn going_round_in_circles_is_a_no() {
        let types = table(&[("t", "[x:t 5]"), ("a", "[x:b]"), ("b", "[x:a]")]);
        assert!(check(&types, "5", "t") && !check(&types, "6", "t") && !check(&types, "6", "a"));
    }

    #[test]
    fn examples_of_types() {
        let types = table(&[
            ("odd", "[(s n:even)]"), ("even", "[0 (s n:odd)]"), ("bad", "[(s n:bad)]"), ("worse", "[(a b) (x:bad y:odd)]"),
        ]);
        let examples = types.examples(Position { line: 1, column: 1 });
        let show = |key: &str| examples.get(key).map(|value| write(value));
        assert_eq!(show("even").as_deref(), Some("0"));
        assert_eq!(show("odd").as_deref(), Some("( s 0 )"));
        assert_eq!(show("bad"), None);
        assert_eq!(show("worse").as_deref(), Some("( a b )"));
    }

    #[test]
    fn mistakes_are_explained() {
        let error = |sum: &str| Types::default().add("t".into(), &read(sum).unwrap()).unwrap_err().message;
        assert!(error("[a b ; c]").contains("single value"));
        assert!(error("[a ; ]").contains("single value"));
        assert!(error("[(:nat)]").contains("name before it"));
        assert!(error("[(s n:)]").contains("expected a type"));
        assert!(error("[a .. 10]").contains("two integers or two letters"));
        assert!(error("[9 .. 0]").contains("backwards"));
        assert!(error("[1 .. .. 3]").contains("from one word to another"));
        assert!(error("[(0 .. 9)]").contains("needs a name and brackets"));
        assert!(error("[(s n:5)]").contains("expected a type"));
        assert!(error("[(r:nat=..)]").contains("not built yet"));
    }
}

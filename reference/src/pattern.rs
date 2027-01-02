//! Patterns: the left side of an arm.
//!
//!     0            the number zero
//!     x            anything, named x
//!     _            anything, not named
//!     x=add        the word "add", named x
//!     _=add        the word "add"
//!     {hi there}   the text "hi there"
//!     _=#b         the same value as the earlier name b
//!     d:[0 1 2]    a value that is 0, 1 or 2, named d
//!     n:[1 ..]     an integer that is 1 or more
//!     n:[#a ..]    an integer that is at least the earlier name a
//!     (f b l)      a list of exactly three
//!     (f b=.. l)   a list of two or more; b is everything in the middle
//!     (f l=.)      a list of one or two; l is optional
//!     w=(f r=..)   the same idea, with a name for the whole list
//!     ()           the empty list
//!     [a b]        a sum type with exactly two alternatives
//!
//! A bare word is always a new name, so a specific word needs `=`. Numbers,
//! text and brackets cannot be names, so they can stand alone. Inside brackets the
//! same rules apply again.

use crate::reader::{self, alternatives, fail, inside, split_sections, split_values, Bracket, Error, Item, Position, Symbol, Token};
use crate::types::{first_value, key_of, Answer, Key, Unknown, Unsure, World};
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

/// What each name stands for. Usually that is one value. A `.` name can stand
/// for none, and a `..` name for any number.
pub type Names = HashMap<Rc<str>, Vec<Item>>;

/// The patterns of one arm.
///
/// A list pattern holds more patterns, which would normally mean data nested
/// in data. Instead all lists sit side by side in `lists`, and a pattern
/// refers to a list by its place there. List 0 is the arm itself, because the
/// inputs of a call are a row of values, just like the inside of a list. List 1
/// is for the context slots.
pub struct Patterns {
    lists: Vec<Vec<Pattern>>,
    /// Which slot each part of list 1 is for.
    slots: Vec<usize>,
}

/// The places of the two lists that every arm has.
const INPUTS: usize = 0;
const SLOTS: usize = 1;

/// One part of a list pattern: `f`, `f=.`, `f=..`, or something with a test.
struct Pattern {
    name: Option<Rc<str>>, // `None` for `_`, and when there is no `=`
    /// `d:digit` or `d:[0 1 2]`: each value it takes has to belong to this type.
    of_type: Option<Key>,
    takes: Takes,
    test: Test, // `Anything`, unless it takes one value
}

enum Test {
    Anything,
    Exact(Token), // a word, a number, a symbol, or the `;` in `(a ; r=..)`
    SameAs(Rc<str>),
    /// `_=#(a b)`: exactly this. It is what `_=#x` becomes when `x` is filled in.
    Value(Vec<Item>),
    Inside(Bracket, usize), // its place in `lists`
}

// ---------------------------------------------------------------------------
// Sharing out a row of values
// ---------------------------------------------------------------------------

/// How many values one part of a pattern takes, or one input in a head.
#[derive(Clone, Copy, PartialEq)]
pub enum Takes {
    One,
    Optional,
    Rest,
}

/// How many values a row may have.
#[derive(Clone, Copy)]
pub struct Size {
    pub least: usize,
    pub most: Option<usize>, // `None` if there is no limit
}

impl Size {
    pub fn exactly(count: usize) -> Size {
        Size { least: count, most: Some(count) }
    }

    pub fn of(parts: &[Takes]) -> Size {
        let count = |kind| parts.iter().filter(|part| **part == kind).count();
        let least = count(Takes::One);
        let most = (count(Takes::Rest) == 0).then_some(least + count(Takes::Optional));
        Size { least, most }
    }

    pub fn allows(self, count: usize) -> bool {
        count >= self.least && self.most.is_none_or(|most| count <= most)
    }

    /// Whether every row that `other` allows is allowed here too.
    pub fn covers(self, other: Size) -> bool {
        self.least <= other.least && match (self.most, other.most) {
            (None, _) => true,
            (Some(_), None) => false,
            (Some(mine), Some(theirs)) => mine >= theirs,
        }
    }

    /// Whether some row is allowed by both.
    pub fn overlaps(self, other: Size) -> bool {
        self.allows(self.least.max(other.least)) && other.allows(self.least.max(other.least))
    }
}

impl std::fmt::Display for Size {
    fn fmt(&self, out: &mut std::fmt::Formatter) -> std::fmt::Result {
        match self.most {
            Some(most) if most == self.least => write!(out, "{most}"),
            Some(most) => write!(out, "{} to {most}", self.least),
            None => write!(out, "{} or more", self.least),
        }
    }
}

/// Works out how many values each part gets. `Err` says why it can't be done:
/// there are too few values or too many, or it depends on an unknown one.
///
/// Required parts always get one. Optional ones share what is left, starting
/// from the outside: from the left up to the `..`, and then from the right. One
/// takes a value only if it `fits`, which is asked with the places of the part
/// and the value. The `..` gets whatever remains after that.
pub fn share_out(
    parts: &[Takes], available: usize, mut fits: impl FnMut(usize, usize) -> Answer,
) -> Result<Vec<usize>, Answer> {
    let size = Size::of(parts);
    if !size.allows(available) {
        return Err(Answer::No);
    }
    let mut extra = available - size.least;
    let mut share = |part: usize, value: usize| match parts[part] {
        Takes::Optional if extra == 0 => Ok(0),
        Takes::Optional => match fits(part, value) {
            Answer::Yes => {
                extra -= 1;
                Ok(1)
            }
            Answer::No => Ok(0),
            unsure => Err(unsure),
        },
        _ => Ok(1),
    };

    let rest = parts.iter().position(|part| *part == Takes::Rest);
    let mut shares = vec![0; parts.len()];
    let (mut start, mut end) = (0, available); // the values that are still free
    for part in 0..rest.unwrap_or(parts.len()) {
        shares[part] = share(part, start)?;
        start += shares[part];
    }
    for part in (rest.map_or(parts.len(), |rest| rest + 1)..parts.len()).rev() {
        shares[part] = share(part, end.wrapping_sub(1))?;
        end -= shares[part];
    }
    match rest {
        Some(rest) => shares[rest] = end - start,
        None if start < end => return Err(Answer::No),
        None => {}
    }
    Ok(shares)
}

/// Whether a word is a number, such as `7`, `-7` or `7.5`.
pub fn is_number(word: &str) -> bool {
    let digits = |text: &str| !text.is_empty() && text.bytes().all(|b| b.is_ascii_digit());
    let unsigned = word.strip_prefix('-').unwrap_or(word);
    match unsigned.split_once('.') {
        Some((whole, fraction)) => digits(whole) && digits(fraction),
        None => digits(unsigned),
    }
}

// ---------------------------------------------------------------------------
// Items to patterns
// ---------------------------------------------------------------------------

impl Patterns {
    /// Reads the patterns of one arm. `slots` has the pattern for each slot, if
    /// the arm gives one, and `known` holds the names from the head.
    pub fn parse(inputs: &[Item], slots: &[Option<&[Item]>], known: &HashSet<Rc<str>>) -> Result<Patterns, Error> {
        let mut patterns = Patterns { lists: vec![Vec::new(), Vec::new()], slots: Vec::new() };
        let mut own_names = HashSet::new();
        if matches!(inputs, [only] if only.token == Token::Symbol(Symbol::Any)) {
            // `.` is short for `_=..`: any inputs, however many there are.
            patterns.lists[INPUTS].push(Pattern { name: None, of_type: None, takes: Takes::Rest, test: Test::Anything });
        } else {
            patterns.parse_row(INPUTS, inputs, known, &mut own_names)?;
        }
        for (place, slot) in slots.iter().enumerate() {
            let Some(items) = slot else { continue };
            patterns.slots.push(place);
            patterns.parse_row(SLOTS, items, known, &mut own_names)?;
            if patterns.lists[SLOTS].len() != patterns.slots.len() {
                return fail(items[0].at, "a slot holds one value, so it takes one pattern");
            }
        }
        Ok(patterns)
    }

    /// Reads a row of patterns, and adds them to one of the lists.
    fn parse_row(
        &mut self, place: usize, items: &[Item], known: &HashSet<Rc<str>>, own_names: &mut HashSet<Rc<str>>,
    ) -> Result<(), Error> {
        let lists = &mut self.lists;
        let mut open = vec![place]; // the lists we are inside, innermost last
        let mut brackets = Vec::new(); // and what each of them is written with
        let mut rest = items; // what has not been read yet

        while let Some((item, after)) = rest.split_first() {
            rest = after;
            let current = *open.last().expect("the reader checked the brackets");

            // First, the things that need no name.
            let name = match &item.token {
                // In `(a ; r=..)`, each section is a row of its own.
                Token::Semicolon if current > SLOTS && matches!(brackets.last(), Some(Bracket::Round)) => {
                    lists[current].push(Pattern { name: None, of_type: None, takes: Takes::One, test: Test::Exact(Token::Semicolon) });
                    continue;
                }
                Token::Close(_) => {
                    open.pop();
                    brackets.pop();
                    continue;
                }
                Token::Open(bracket @ (Bracket::Round | Bracket::Square)) => {
                    open.push(add_list(lists, current, None, None, *bracket));
                    brackets.push(*bracket);
                    continue;
                }
                Token::Word(word) if item.is_data || is_number(word) => {
                    lists[current].push(Pattern { name: None, of_type: None, takes: Takes::One, test: Test::Exact(item.token.clone()) });
                    continue;
                }
                Token::Word(word) => Some(word.clone()),
                Token::Symbol(Symbol::Ignore) => None,
                other => return fail(item.at, not_a_pattern(other)),
            };
            if let Some(name) = &name {
                if !own_names.insert(name.clone()) {
                    return fail(item.at, format!(
                        "`{name}` is already a name in this arm; to compare with it, write `_=#{name}`"
                    ));
                }
            }
            let mut of_type = None;
            if let [colon, after @ ..] = rest {
                if colon.token == Token::Symbol(Symbol::Colon) {
                    let (key, after) = parse_type(after, colon.at)?;
                    let source = &rest[1..rest.len() - after.len()];
                    for pair in source.windows(2).filter(|pair| pair[0].token == Token::Symbol(Symbol::Same)) {
                        check_earlier(&pair[1], name.as_ref(), known, own_names)?;
                    }
                    of_type = Some(key);
                    rest = after;
                }
            }
            match rest {
                [equals, after @ ..] if equals.token == Token::Symbol(Symbol::Equals) => rest = after,
                _ => {
                    lists[current].push(Pattern { name, of_type, takes: Takes::One, test: Test::Anything });
                    continue;
                }
            }

            // There was an `=`, so what follows it is the test.
            let Some((value, after)) = rest.split_first() else {
                return fail(item.at, "nothing follows the `=`");
            };
            rest = after;
            let test = match &value.token {
                Token::Word(_) => Test::Exact(value.token.clone()),
                Token::Open(bracket @ (Bracket::Round | Bracket::Square)) => {
                    open.push(add_list(lists, current, name, of_type, *bracket));
                    brackets.push(*bracket);
                    continue;
                }
                Token::Symbol(Symbol::Same) => {
                    let source = first_value(rest);
                    rest = &rest[source.len()..];
                    match source {
                        [] => return fail(value.at, "`#` needs a name after it"),
                        [earlier] if matches!(earlier.token, Token::Word(_)) => Test::SameAs(check_earlier(earlier, name.as_ref(), known, own_names)?),
                        _ => Test::Value(reader::open(source).to_vec()),
                    }
                }
                Token::Symbol(Symbol::Any | Symbol::Rest) if current == SLOTS => {
                    return fail(value.at, "a slot always holds exactly one value");
                }
                Token::Symbol(Symbol::Any) => {
                    if of_type.as_ref().is_some_and(|key| key.contains('#')) {
                        return fail(value.at, "a type with `#` on a `.` name is not built yet");
                    }
                    lists[current].push(Pattern { name, of_type, takes: Takes::Optional, test: Test::Anything });
                    continue;
                }
                Token::Symbol(Symbol::Rest) if last_section(&lists[current]).iter().any(|part| part.takes == Takes::Rest) => {
                    return fail(value.at, "a list can only have one `..`, or the split would be a guess");
                }
                Token::Symbol(Symbol::Rest) => {
                    lists[current].push(Pattern { name, of_type, takes: Takes::Rest, test: Test::Anything });
                    continue;
                }
                Token::Symbol(symbol) if *symbol != Symbol::Colon => Test::Exact(value.token.clone()),
                _ => return fail(value.at, "expected a word, a list, a sum type or `#name` after `=`"),
            };
            lists[current].push(Pattern { name, of_type, takes: Takes::One, test });
        }
        Ok(())
    }

    /// How many values each of the outermost patterns takes.
    pub fn takes(&self) -> Vec<Takes> {
        self.lists[INPUTS].iter().map(|part| part.takes).collect()
    }

    /// How many inputs these patterns can match.
    pub fn size(&self) -> Size {
        Size::of(&self.takes())
    }

    /// Whether these match any inputs at all, as long as there are the right
    /// number of them.
    pub fn have_no_tests(&self) -> bool {
        self.lists[INPUTS].iter().chain(&self.lists[SLOTS])
            .all(|part| part.of_type.is_none() && matches!(part.test, Test::Anything))
    }

    /// A typed optional can change the bindings without changing coverage.
    /// An untyped rest takes whatever it leaves, provided nothing else tests
    /// those values or bindings (including the slots).
    pub fn covers_by_size(&self) -> bool {
        let inputs = &self.lists[INPUTS];
        let has_rest = inputs.iter().any(|part| part.takes == Takes::Rest);
        inputs.iter().chain(&self.lists[SLOTS]).all(|part| {
            matches!(part.test, Test::Anything)
                && (part.of_type.is_none() || (has_rest && part.takes == Takes::Optional))
        })
    }

    /// Whether these match every call of a function that takes `inputs`.
    pub fn match_anything(&self, inputs: Size) -> bool {
        self.have_no_tests() && self.size().covers(inputs)
    }

    pub fn names(&self) -> impl Iterator<Item = &Rc<str>> {
        self.lists.iter().flatten().filter_map(|part| part.name.as_ref())
    }

    /// Names that have no value when the match fails. Those are the ones inside
    /// brackets. The outermost ones stand for whole inputs, so they do have a
    /// value, unless the match can fail before it is known which is which.
    pub fn lost_names(&self, inputs: Size) -> HashSet<&Rc<str>> {
        let choosy = |part: &Pattern| part.takes == Takes::Optional && part.of_type.is_some();
        let unclear = !self.size().covers(inputs) || self.lists[INPUTS].iter().any(choosy);
        let inputs_too = unclear.then_some(&self.lists[INPUTS]);
        self.lists[SLOTS + 1..].iter().chain(inputs_too).flatten().filter_map(|part| part.name.as_ref()).collect()
    }

    /// Gives the outermost names their values without matching anything.
    pub fn bind_inputs(&self, inputs: &[Vec<Item>], slots: &[Vec<Item>], names: &mut Names) {
        if let Ok(shares) = share_out(&self.takes(), inputs.len(), |_, _| Answer::Yes) {
            let mut inputs = inputs.iter();
            for (part, share) in self.lists[INPUTS].iter().zip(shares) {
                bind(part.name.as_ref(), inputs.by_ref().take(share).flatten().cloned().collect(), names);
            }
        }
        for (part, &place) in self.lists[SLOTS].iter().zip(&self.slots) {
            bind(part.name.as_ref(), slots[place].clone(), names);
        }
    }
}

/// Makes sure that what follows a `#` already has a value: it is a name from
/// the head or from further left. `own` is the name now being given one.
fn check_earlier(
    item: &Item, own: Option<&Rc<str>>, known: &HashSet<Rc<str>>, own_names: &HashSet<Rc<str>>,
) -> Result<Rc<str>, Error> {
    let Token::Word(name) = &item.token else {
        return fail(item.at, "`#` needs a name after it");
    };
    if !known.contains(name) && (own == Some(name) || !own_names.contains(name)) {
        return fail(item.at, format!(
            "`{name}` is not a name yet; `#` compares with a name from the head or further left"
        ));
    }
    Ok(name.clone())
}

/// The parts after the last `;`, or all of them if there is none.
fn last_section(parts: &[Pattern]) -> &[Pattern] {
    parts.rsplit(is_divider).next().expect("a split has at least one piece")
}

fn is_divider(part: &Pattern) -> bool {
    matches!(part.test, Test::Exact(Token::Semicolon))
}

/// Adds an empty list pattern, refers to it from `parent`, and says where it is.
fn add_list(
    lists: &mut Vec<Vec<Pattern>>, parent: usize, name: Option<Rc<str>>, of_type: Option<Key>, bracket: Bracket,
) -> usize {
    let place = lists.len();
    lists.push(Vec::new());
    lists[parent].push(Pattern { name, of_type, takes: Takes::One, test: Test::Inside(bracket, place) });
    place
}

/// Reads the type after a `:`, and returns it with what comes after it.
pub fn parse_type(items: &[Item], at: Position) -> Result<(Key, &[Item]), Error> {
    let source = first_value(items);
    match key_of(source) {
        Some(key) => Ok((key, &items[source.len()..])),
        None => fail(at, "expected a type after `:`, such as `[0 1 2]` or the name of one"),
    }
}

fn not_a_pattern(token: &Token) -> &'static str {
    match token {
        Token::Symbol(Symbol::Rest) => "`..` needs a name, as in `r=..` or `_=..`",
        Token::Symbol(Symbol::Same) => "`#` goes after an `=`, as in `_=#name`",
        Token::Symbol(Symbol::Any) => "`.` has to be the whole left side of an arm; use `_` for one value",
        Token::Semicolon => "a pattern cannot contain `;`",
        Token::Open(Bracket::Angle) => "a context goes last in a pattern, after the patterns for the inputs",
        _ => "expected a name, a number or brackets here",
    }
}

// ---------------------------------------------------------------------------
// Matching
// ---------------------------------------------------------------------------

/// One thing left to do while matching.
enum Task<'a> {
    Test(&'a Pattern, &'a [Item]),
    Belongs(&'a Key, &'a [Item]),
    Bind(Option<&'a Rc<str>>, Vec<&'a [Item]>),
}

impl Patterns {
    /// Matches the inputs of a call from left to right, and then its slots.
    /// Names are added to `names`, which already holds the ones from the head.
    pub fn match_values(&self, inputs: &[Vec<Item>], slots: &[Vec<Item>], names: &mut Names, world: World) -> Answer {
        // The next task is always the last one in the list, so tasks go in
        // backwards. Opening a list puts its parts next in line.
        let mut tasks: Vec<Task> = Vec::new();
        let in_slots = self.slots.iter().map(|&place| slots[place].as_slice()).collect();
        let inputs = inputs.iter().map(Vec::as_slice).collect();
        for (place, row) in [(SLOTS, in_slots), (INPUTS, inputs)] {
            match add_parts(&self.lists[place], row, &mut tasks, world) {
                Answer::Yes => {}
                other => return other,
            }
        }

        while let Some(task) = tasks.pop() {
            let (pattern, value) = match task {
                Task::Test(pattern, value) => (pattern, reader::open(value)),
                Task::Belongs(key, value) => match world.belongs(value, key, names) {
                    Answer::Yes => continue,
                    other => return other,
                },
                Task::Bind(name, values) => {
                    bind(name, values.into_iter().flat_map(|value| reader::open(value)).cloned().collect(), names);
                    continue;
                }
            };
            if let Some(key) = &pattern.of_type {
                match world.belongs(value, key, names) {
                    Answer::Yes => {}
                    other => return other,
                }
            }
            let answer = match &pattern.test {
                Test::Anything => Answer::Yes,
                Test::Exact(token) => world.is_token(value, token),
                Test::Value(expected) => world.is_same(expected, value),
                Test::SameAs(name) => match names.get(name) {
                    Some(earlier) => world.is_same(earlier, value),
                    None => Answer::No,
                },
                Test::Inside(bracket, place) => match inside(value, *bracket) {
                    Some(inner) => add_sections(&self.lists[*place], inner, *bracket, &mut tasks, world),
                    // It has no brackets, unless it is not known yet.
                    None => match world.unknown(&value[0]) {
                        Some((name, Unknown::Of(_))) => Answer::Depends(Unsure { name: name.clone(), part: None }),
                        _ => Answer::No,
                    },
                },
            };
            if answer != Answer::Yes {
                return answer;
            }
            bind(pattern.name.as_ref(), value.to_vec(), names);
        }
        Answer::Yes
    }
}

/// Adds the tasks for what is inside brackets. Each `;` in the pattern of a list
/// stands for the next `;` in the list. The last section of the pattern gets all
/// that is left, so in `(a ; r=..)` and `(r=..)` the `..` can take more `;`s.
fn add_sections<'a>(
    parts: &'a [Pattern], inner: &'a [Item], bracket: Bracket, tasks: &mut Vec<Task<'a>>, world: World,
) -> Answer {
    if bracket == Bracket::Square {
        return match alternatives(inner) {
            Some(values) => add_parts(parts, values, tasks, world),
            None => Answer::No,
        };
    }
    let patterns: Vec<&[Pattern]> = parts.split(is_divider).collect();
    let mut sections = split_sections(inner);
    if sections.len() < patterns.len() {
        return Answer::No;
    }
    let earlier: usize = sections[..patterns.len() - 1].iter().map(|section| section.len() + 1).sum();
    sections.truncate(patterns.len() - 1);
    sections.push(&inner[earlier..]);

    // The next task is the last one, so the sections go in backwards.
    for (pattern, section) in patterns.into_iter().zip(sections).rev() {
        match add_parts(pattern, split_values(section), tasks, world) {
            Answer::Yes => {}
            other => return other,
        }
    }
    Answer::Yes
}

/// Shares out a row of values among the parts of its pattern, and adds the tasks
/// for each part. Anything but `Yes` means that the row doesn't fit.
fn add_parts<'a>(parts: &'a [Pattern], values: Vec<&'a [Item]>, tasks: &mut Vec<Task<'a>>, world: World) -> Answer {
    let takes: Vec<Takes> = parts.iter().map(|part| part.takes).collect();
    let fits = |part: usize, value: usize| match &parts[part].of_type {
        _ if values[value][0].token == Token::Semicolon => Answer::No,
        Some(key) => {
            // Skipping an optional can move later tests to different values.
            // An untyped placeholder failing this test proves only one alignment.
            if let Some((name, Unknown::Anything)) = world.unknown(&values[value][0]) {
                return Answer::Depends(Unsure { name: name.clone(), part: None });
            }
            world.belongs(values[value], key, &Names::new())
        }
        None => Answer::Yes,
    };
    let shares = match share_out(&takes, values.len(), fits) {
        Ok(shares) => shares,
        Err(answer) => return answer,
    };

    let mut new_tasks = Vec::new();
    let mut start = 0;
    for (part, share) in parts.iter().zip(shares) {
        let own = &values[start..start + share];
        start += share;
        if part.takes == Takes::One {
            // Only a `..` can take a `;`. It is not a value.
            if own[0][0].token == Token::Semicolon {
                return Answer::No;
            }
            new_tasks.push(Task::Test(part, own[0]));
            continue;
        }
        if let (Some(key), Takes::Rest) = (&part.of_type, part.takes) {
            new_tasks.extend(own.iter().map(|value| Task::Belongs(key, value)));
        }
        new_tasks.push(Task::Bind(part.name.as_ref(), own.to_vec()));
    }
    tasks.extend(new_tasks.into_iter().rev());
    Answer::Yes
}

fn bind(name: Option<&Rc<str>>, items: Vec<Item>, names: &mut Names) {
    if let Some(name) = name {
        names.insert(name.clone(), items);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fill::Template;
    use crate::reader::{read, write};
    use crate::types::{Types, Unknowns};

    fn parse(pattern: &str) -> Result<Patterns, Error> {
        Patterns::parse(&read(pattern).unwrap(), &[], &HashSet::new())
    }

    /// The types that are written out in a pattern.
    fn types_in(pattern: &str) -> Types {
        let items = read(pattern).unwrap();
        let mut types = Types::default();
        for (index, item) in items.iter().enumerate() {
            if item.token == Token::Symbol(Symbol::Colon) {
                let source = first_value(&items[index + 1..]);
                types.add(key_of(source).unwrap(), source).unwrap();
            }
        }
        types
    }

    fn match_names(pattern: &str, values: &str) -> Option<Names> {
        let patterns = parse(pattern).unwrap();
        let values: Vec<Vec<Item>> = split_values(&read(values).unwrap())
            .into_iter().map(<[Item]>::to_vec).collect();
        let mut names = Names::new();
        let world = World { types: &types_in(pattern), unknowns: &Unknowns::new() };
        (patterns.match_values(&values, &[], &mut names, world) == Answer::Yes).then_some(names)
    }

    /// The pattern matches, and these are the names it makes.
    fn yes(pattern: &str, values: &str, expected: &str) {
        let names = match_names(pattern, values).unwrap_or_else(|| panic!("{pattern} does not match {values}"));
        let mut shown: Vec<String> = names.iter().map(|(n, v)| format!("{n}:{}", write(v))).collect();
        shown.sort();
        assert_eq!(shown.join(" "), expected, "{pattern} {values}");
    }

    fn no(pattern: &str, values: &str) {
        assert!(match_names(pattern, values).is_none(), "{pattern} {values}");
    }

    fn fill_in(template: &str, names: &Names) -> Vec<Item> {
        Template::new(&read(template).unwrap()).fill_in(names, &[])
    }

    fn error(pattern: &str) -> String {
        match parse(pattern) {
            Ok(_) => panic!("{pattern} should be an error"),
            Err(error) => error.message,
        }
    }

    #[test]
    fn single_values() {
        yes("0", "0", "");
        no("0", "1");
        yes("x", "0", "x:0");
        yes("x", "(a b)", "x:( a b )");
        yes("_", "0", "");
        yes("x=add", "add", "x:add");
        no("x=add", "sub");
        yes("n=5", "5", "n:5");
        yes("t={a b}", "{a b}", "t:{a b}");
        yes("{a b}", "(a \\s b)", "");
        no("{a}", "a");
        no("_=a", "{a}");
        no("{ab}", "{ac}");
    }

    #[test]
    fn exact_lists() {
        yes("(f b l)", "(1 2 3)", "b:2 f:1 l:3");
        yes("_=(f b l)", "(1 2 3)", "b:2 f:1 l:3");
        yes("w=(f b l)", "(1 2 3)", "b:2 f:1 l:3 w:( 1 2 3 )");
        no("(f b l)", "(1 2)");
        no("(f b l)", "(1 2 3 4)");
        no("(f b l)", "word");
        no("(f b l)", "[1 2 3]");
        yes("()", "()", "");
        yes("w=()", "()", "w:( )");
        no("()", "(1)");
        no("(a)", "(1 ; 2)");
    }

    #[test]
    fn lists_with_a_rest() {
        yes("(f b=.. l)", "(1 2)", "b: f:1 l:2");
        yes("(f b=.. l)", "(1 (2 3) 4 5)", "b:( 2 3 ) 4 f:1 l:5");
        no("(f b=.. l)", "(1)");
        yes("(f r=..)", "(1)", "f:1 r:");
        no("(f r=..)", "()");
        yes("(r=..)", "()", "r:");
        yes("(r=..)", "(1 2)", "r:1 2");
        yes("(_=.. l)", "(1 2 3)", "l:3");
    }

    #[test]
    fn optional_items() {
        yes("(f=.)", "()", "f:");
        yes("(f=.)", "(1)", "f:1");
        no("(f=.)", "(1 2)");
        // Required items first, then optional ones from the left, then `..`.
        yes("(a=. b)", "(1)", "a: b:1");
        yes("(a=. b c=.)", "(1 2)", "a:1 b:2 c:");
        yes("(a=. r=.. c=.)", "(1 2)", "a:1 c:2 r:");
        yes("(a=. r=.. c=.)", "(1 2 3 4)", "a:1 c:4 r:2 3");
        no("(a=. _=#a)", "(1)");
    }

    #[test]
    fn types_on_any_number_of_items() {
        yes("(ds:[0 .. 9]=..)", "(1 2 3)", "ds:1 2 3");
        yes("(ds:[0 .. 9]=..)", "()", "ds:");
        no("(ds:[0 .. 9]=..)", "(1 x 3)");
        yes("(low _:[#low ..]=..)", "(2 3 4)", "low:2");
        no("(low _:[#low ..]=..)", "(2 3 1)");
        // An optional item with a type is left out if it doesn't belong.
        let number = "(sign:[-]=. d:[0 .. 9] ds:[0 .. 9]=..)";
        yes(number, "{-42}", "d:4 ds:2 sign:-");
        yes(number, "{42}", "d:4 ds:2 sign:");
        yes(number, "{7}", "d:7 ds: sign:");
        no(number, "{-}");
        no(number, "{4-2}");
        yes("(_=.. d end:[!]=.)", "{hi!}", "d:i end:!");
        yes("(_=.. d end:[!]=.)", "{hi}", "d:i end:");
        yes("(a:[x]=. b)", "(x)", "a: b:x");
        no("(a:[x]=. b)", "(y z)");
        // The items can have a shape, so a whole group can repeat.
        yes("(pairs:[(a 0) (a 1)]=..)", "((a 1) (a 0))", "pairs:( a 1 ) ( a 0 )");
        no("(pairs:[(a 0) (a 1)]=..)", "((a 1) (b 0))");
        assert!(error("a b:[#a ..]=.").contains("not built yet"));
    }

    /// With these, a program can take apart code.
    #[test]
    fn symbols_and_sections() {
        yes("(_=@ r=..)", "(@ 1)", "r:1");
        no("(_=@ r=..)", "(\\@ 1)");
        yes("(x _=\\ _=@ _=-> r=..)", "(n \\ @ -> n)", "r:n x:n");
        yes("(_=_ _=#= _=#.. _=#(a))", "(_ = .. (a))", "");
        yes("(a ; b)", "(1 ; 2)", "a:1 b:2");
        no("(a ; b)", "(1 2)");
        no("(a ; b)", "(1 ; 2 ; 3)");
        no("(a b)", "(1 ; 2)");
        no("(a ; b c d)", "(1 ; 2 ; 3)");
        yes("(a=.. ; b=..)", "(1 2 ; 3 ; 4 (5 ; 6))", "a:1 2 b:3 ; 4 ( 5 ; 6 )");
        yes("(a=.. ; b=..)", "( ; )", "a: b:");
        yes("(a ; b=.. ; c=..)", "(1 ; ; 2)", "a:1 b: c:2");
        no("(a ; b=.. ; c=..)", "(1 ; 2)");
        // Only a `..` can take a `;`.
        yes("(a=..)", "(1 ; 2)", "a:1 ; 2");
        yes("(a r=..)", "(1 ; 2)", "a:1 r:; 2");
        yes("( ; r=..)", "( ; 2 ; 3)", "r:2 ; 3");
        no("(a r=..)", "( ; 2)");
        no("(a _ b)", "(1 ; 2)");
        no("(a b=. c)", "(1 ; 2)");
    }

    /// Outside brackets there is a row of values too, and `match_names` gives
    /// it all of them.
    #[test]
    fn the_same_patterns_work_outside_brackets() {
        yes("", "", "");
        no("", "1");
        yes("s=..", "", "s:");
        yes("s=..", "1 (2 3) 4", "s:1 ( 2 3 ) 4");
        yes("bottom _=..", "1 2 3", "bottom:1");
        no("bottom _=..", "");
        yes("a=. b", "1", "a: b:1");
        yes("a=. b", "1 2", "a:1 b:2");
        no("a=. b", "1 2 3");
        yes(".", "1 2 3", "");
        yes("(f _=..) _=.. l", "(1 2) 3 4", "f:1 l:4");
    }

    #[test]
    fn of_type_a_set() {
        yes("d:[0 1 2]", "1", "d:1");
        no("d:[0 1 2]", "3");
        no("d:[0 1 2]", "[0 1 2]");
        yes("_:[true ; (a b)]", "(a b)", "");
        yes("w:[() (a)]=(x=.)", "(a)", "w:( a ) x:a");
        no("w:[() (a)]=(x=.)", "(b)");
        no("d:[]", "0");
    }

    #[test]
    fn comparing_with_ranges() {
        yes("n:[1 ..]", "7", "n:7");
        no("n:[1 ..]", "0");
        no("n:[1 ..]", "x");
        yes("a b:[#a ..]", "3 3", "a:3 b:3");
        no("a b:[#a ..]", "3 2");
        yes("(low high) _:[#low .. #high]", "(1 5) 3", "high:5 low:1");
        no("(low high) _:[#low .. #high]", "(1 5) 6");
        no("(low high) _:[#low .. #high]", "(5 1) 3");
        yes("a _:[#a ..]", "b c", "a:b");
        no("a _:[#a ..]", "(b) c");
        assert!(error("b:[#a ..] a").contains("not a name yet"));
        assert!(error("a:[#a ..]").contains("not a name yet"));
    }

    #[test]
    fn taking_a_sum_type_apart() {
        yes("[a b]", "[true false]", "a:true b:false");
        yes("t=[a b]", "[true ; false]", "a:true b:false t:[ true ; false ]");
        yes("[f r=..]", "[1 (2) 3]", "f:1 r:( 2 ) 3");
        no("[a b]", "[1 2 3]");
        no("[a b]", "(1 2)");
        no("[a b]", "[1 2 ; 3]");
        no("t=[0 1]", "1");
    }

    #[test]
    fn list_patterns_work_on_text() {
        yes("(f r=..)", "{hello}", "f:h r:e l l o");
        yes("(d:[0 1 2] _=.. l)", "{1 up}", "d:1 l:p");
        yes("({ab} x)", "({ab} c)", "x:c");
        let names = match_names("(f r=..)", "{hello}").unwrap();
        assert_eq!(write(&fill_in("(r f)", &names)), "{elloh}");
        // Letters inside text are never names.
        assert_eq!(write(&fill_in("{for} f", &names)), "{for} h");
    }

    #[test]
    fn patterns_nest() {
        yes("(_=add (x r=..) 0)", "(add (1 2) 0)", "r:2 x:1");
        yes("(((a) b) c) d", "(((1) 2) 3) 4", "a:1 b:2 c:3 d:4");
        no("(_=add (x r=..) 0)", "(sub (1 2) 0)");
    }

    #[test]
    fn hash_compares_with_an_earlier_name() {
        yes("x _=#x", "7 7", "x:7");
        no("x _=#x", "7 8");
        no("x _=x", "7 7");
        yes("(q _=.. _=#q)", "(a b a)", "q:a");
        yes("(q) y=#q", "((1 2)) (1 2)", "q:( 1 2 ) y:( 1 2 )");
        yes("w=(a) _=#w", "(1) (1)", "a:1 w:( 1 )");
        yes("_=#(a b)", "(a b)", "");
        no("_=#(a b)", "(a c)");
    }

    #[test]
    fn mistakes_are_explained() {
        assert!(error("a a").contains("write `_=#a`"));
        assert!(error("(a ..)").contains("needs a name"));
        assert!(error("(a=.. b=..)").contains("only have one"));
        assert!(error("d:5").contains("expected a type"));
        assert!(error("d:").contains("expected a type"));
        assert!(error("a=.. b=..").contains("only have one"));
        assert!(error("5=x").contains("expected a name"));
        assert!(error("a=").contains("nothing follows"));
        assert!(error("_=#b b").contains("not a name yet"));
        assert!(error("x=#x").contains("not a name yet"));
        assert!(error("#b").contains("goes after an `=`"));
        assert!(error("[a ; b]").contains("cannot contain `;`"));
        assert!(error("(a=.. b=.. ; c)").contains("only have one"));
        assert!(error("_=:").contains("expected a word"));
    }

    #[test]
    fn numbers() {
        assert!(["0", "42", "-7", "3.14", "-0.5"].into_iter().all(is_number));
        assert!(!["", "-", ".", "1.", ".5", "1a", "--1", "1.2.3"].into_iter().any(is_number));
    }

    #[test]
    fn generating_undoes_matching() {
        let names = match_names("(f b=.. l)", "(1 2 (3) 4)").unwrap();
        assert_eq!(fill_in("(f b l)", &names), read("(1 2 (3) 4)").unwrap());
        assert_eq!(fill_in("l b (f)", &names), read("4 2 (3) (1)").unwrap());
        assert_eq!(fill_in("<f := f>", &names), read("<f := 1>").unwrap());
    }

    #[test]
    fn very_deep_patterns_are_fine() {
        let deep = |middle: &str| "(".repeat(5_000) + middle + &")".repeat(5_000);
        yes(&deep("x"), &deep("7"), "x:7");
    }
}

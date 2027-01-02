//! Functions: reading a definition, and choosing which arm to use.

use crate::back::Back;
use crate::check::check_arms;
use crate::pattern::{
    is_number, parse_type, share_out, Names, Patterns, Size, Takes,
};
use crate::fill::Template;
use crate::reader::{
    fail, inside, split_sections, split_values, write, Bracket, Error, Item, Position, Symbol, Token,
};
use crate::types::{first_value, plain_values, Answer, Key, Types, Unknowns, Unsure, World};
use std::collections::HashSet;
use std::rc::Rc;

/// One word, one symbol, or one bracketed run of items.
pub type Value = Vec<Item>;

// ---------------------------------------------------------------------------
// Reading definitions
// ---------------------------------------------------------------------------

pub struct Function {
    pub inputs: Vec<Input>,
    pub slots: Vec<Slot>,
    pub arms: Vec<Arm>,
    pub types: Types,
    /// How it was written, for showing it. Brackets are left out.
    pub definition: Vec<Item>,
}

/// `b`, `b:[0 1]`, `b=.` or `b=..`
pub struct Input {
    pub name: Option<Rc<str>>, // `None` where the head says `_`
    pub of_type: Option<Key>,  // of each value it takes
    pub takes: Takes,
}

/// `acc := 1`
pub struct Slot {
    pub name: Rc<str>,
    pub default: Vec<Item>,
}

pub struct Arm {
    pub left: Patterns,
    pub right: Right,
    /// For `<->`: how to go from the result to the inputs.
    pub back: Option<Back>,
    pub at: Position,
}

impl Arm {
    /// Whether its result is always an error.
    pub fn always_stops(&self) -> bool {
        matches!(&self.right, Right::Result(result) if result.always_stops())
    }
}

pub enum Right {
    /// `-> result`. If the left side doesn't match, the next arm is tried.
    Result(Template),
    /// `? [matched otherwise]`. This settles it either way.
    Outcomes { matched: Template, otherwise: Template },
}

impl Function {
    /// The whole definition, with each arm on a line of its own.
    pub fn write_definition(&self) -> String {
        let sections: Vec<String> = split_sections(&self.definition).into_iter().map(write).collect();
        let end = if sections.len() == 1 { " " } else { "\n" };
        format!("( {}{end}) -> @", sections.join("\n; "))
    }
}

/// Turns `a b <c := 1> name @ ; arm ; arm` into a function and its name.
/// `types` already holds every type that the definition mentions.
pub fn parse_function(definition: &[Item], types: Types, at: Position) -> Result<(Rc<str>, Function), Error> {
    let sections = split_sections(definition);
    let (head, result) = sections[0].split_at(find_divider(sections[0]).unwrap_or(sections[0].len()));
    if result.first().is_some_and(|divider| divider.token == Token::Symbol(Symbol::Choose)) {
        return parse_short_function(&sections, head.len(), types, at);
    }

    let head = parse_head(head, at)?;
    let inputs = parse_inputs(head.inputs)?;
    let mut names = slot_names(&head.slots)?;
    for name in inputs.iter().filter_map(|input| input.name.as_ref()) {
        if !names.insert(name.clone()) {
            return fail(at, format!("the head uses the name `{name}` twice"));
        }
    }
    check_defaults(&head.slots, &names)?;

    let mut function = Function { inputs, slots: head.slots, arms: Vec::new(), types, definition: definition.to_vec() };

    // `( n square @ -> n n * @ )` has a result and no arms, and `( a drop @ )`
    // has neither. Both are a single arm that matches anything, so there is
    // nothing to check.
    if sections.len() == 1 || !result.is_empty() {
        if let Some(extra) = sections[1..].iter().flat_map(|section| section.first()).next() {
            return fail(extra.at, "this arm can never run; a `->` in the head already covers everything");
        }
        let back = match result {
            [divider, right @ ..] if divider.token == Token::Symbol(Symbol::TwoWay) => {
                Some(parse_back(&function, head.inputs, right, &HashSet::new(), at)?)
            }
            _ => None,
        };
        let any = [Item::new(Token::Symbol(Symbol::Any), at)];
        let left = Patterns::parse(&any, &[], &names)?;
        let right = Right::Result(Template::new(result.get(1..).unwrap_or_default()));
        function.arms.push(Arm { left, right, back, at });
        return Ok((head.name, function));
    }

    for section in &sections[1..] {
        let arm = parse_arm(section, &function, &names, at)?;
        function.arms.push(arm);
    }
    check_arms(&head.name, &function, at)?;
    Ok((head.name, function))
}

/// The short form, `a _=#a eq @ ? [true false]`. Its inputs are patterns, and
/// it is a function with a single arm.
fn parse_short_function(sections: &[&[Item]], divider: usize, types: Types, at: Position) -> Result<(Rc<str>, Function), Error> {
    if let Some(extra) = sections[1..].iter().flat_map(|section| section.first()).next() {
        return fail(extra.at, "this arm can never run; a `?` in the head already covers everything");
    }
    let (before, after) = sections[0].split_at(divider);
    let head = parse_head(before, at)?;
    let slots = slot_names(&head.slots)?;
    let patterns = Patterns::parse(head.inputs, &[], &slots)?;

    let mut names = slots.clone();
    for name in patterns.names() {
        if !names.insert(name.clone()) {
            return fail(at, format!("the head uses the name `{name}` twice"));
        }
    }
    check_defaults(&head.slots, &names)?;

    // The patterns do the naming. A type here is part of the question that `?`
    // asks, not a promise about the input.
    let inputs = patterns.takes().into_iter().map(|takes| Input { name: None, of_type: None, takes }).collect();
    let right = parse_outcomes(&patterns, patterns.size(), after, &types)?;
    let arms = vec![Arm { left: patterns, right, back: None, at }];
    Ok((head.name, Function { inputs, slots: head.slots, arms, types, definition: sections[0].to_vec() }))
}

/// `? [matched otherwise]` or `? :bool`, starting from the `?`. `inputs` is how
/// many inputs the function takes.
fn parse_outcomes(patterns: &Patterns, inputs: Size, items: &[Item], types: &Types) -> Result<Right, Error> {
    let at = items[0].at;
    if patterns.match_anything(inputs) {
        return fail(at, "the second outcome can never run, because this always matches; use `->`");
    }

    // `? :bool` uses the two values of a type, in the order it lists them.
    if let Some(colon) = items.get(1).filter(|item| item.token == Token::Symbol(Symbol::Colon)) {
        let (key, extra) = parse_type(&items[2..], colon.at)?;
        let values = plain_values(types.alternatives(&key), colon.at);
        return match values.as_deref() {
            Some([matched, otherwise]) if extra.is_empty() => {
                Ok(Right::Outcomes { matched: Template::new(matched), otherwise: Template::new(otherwise) })
            }
            Some([_, _]) => fail(extra[0].at, "nothing can follow the type after `?`"),
            _ => fail(colon.at, format!("`? :{key}` needs a type with exactly two plain values")),
        };
    }

    let Some(inner) = inside(&items[1..], Bracket::Square).filter(|_| split_values(&items[1..]).len() == 1) else {
        return fail(at, "expected two outcomes after `?`, as in `? [true false]`");
    };

    // `[true false]` and `[true ; false]` mean the same. An outcome longer
    // than one value needs the `;`.
    let sections = split_sections(inner);
    let outcomes = if sections.len() > 1 { sections } else { split_values(inner) };
    let [matched, otherwise] = outcomes.as_slice() else {
        return fail(at, format!(
            "`?` needs two outcomes, but this has {}; divide longer ones with `;`", outcomes.len()
        ));
    };

    // When the match fails, some names have nothing to stand for.
    let lost_names = patterns.lost_names(inputs);
    let (matched, otherwise) = (Template::new(matched), Template::new(otherwise));
    if let Some((word, item)) = otherwise.free_words().find(|(word, _)| lost_names.contains(word)) {
        return fail(item.at, format!("`{word}` has no value here, because the match failed"));
    }
    Ok(Right::Outcomes { matched, otherwise })
}

/// The name of a function and how many inputs it takes, from its definition alone.
/// `None` if that isn't right. Only `parse_function` looks for every mistake.
pub fn definition_size(definition: &[Item]) -> Option<(Rc<str>, Size)> {
    let first = split_sections(definition)[0];
    let (head, result) = first.split_at(find_divider(first).unwrap_or(first.len()));
    let head = parse_head(head, first.first()?.at).ok()?;
    let size = if result.first().is_some_and(|divider| divider.token == Token::Symbol(Symbol::Choose)) {
        Patterns::parse(head.inputs, &[], &slot_names(&head.slots).ok()?).ok()?.size()
    } else {
        let takes: Vec<Takes> = parse_inputs(head.inputs).ok()?.iter().map(|input| input.takes).collect();
        Size::of(&takes)
    };
    Some((head.name, size))
}

/// Stands where a function's name would be, in `( n \ @ -> n n * @ )`.
pub const NO_NAME: &str = "\\";

/// Whether the inside of a list is a definition. `after` is what follows it.
///
/// The first `@` ends the head, and an arm or a result comes next. In a list
/// to run, `f @ -> -> @` can look the same, so two symbols in a row don't count.
/// A head on its own is a definition only if the list has `-> @` after it.
pub fn is_definition(inner: &[Item], after: &[Item]) -> bool {
    let head = split_sections(inner)[0];
    let Some(call) = find_symbol(head, Symbol::Call) else { return false };
    if find_divider(head).is_some_and(|divider| divider < call) {
        return false; // a list of arms, such as `(x -> x f @ ; y -> y)`
    }
    let has_name = call.checked_sub(1).is_some_and(|before| {
        matches!(inner[before].token, Token::Word(_) | Token::Symbol(Symbol::Recurse))
    });
    let is_arrow = |item: Option<&Item>| item.is_some_and(|item| item.token == Token::Symbol(Symbol::Arrow));
    let is_call = |item: Option<&Item>| item.is_some_and(|item| item.token == Token::Symbol(Symbol::Call));
    has_name && match inner.get(call + 1).map(|item| &item.token) {
        Some(Token::Semicolon | Token::Symbol(Symbol::Choose | Symbol::TwoWay)) => true,
        Some(Token::Symbol(Symbol::Arrow)) => !is_arrow(inner.get(call + 2)) && !is_call(inner.get(call + 2)),
        Some(_) => false,
        None => is_arrow(after.first()) && is_call(after.get(1)),
    }
}

/// Whether a value is a function without a name, which `@` can call as it is.
pub fn is_nameless(value: &[Item]) -> bool {
    inside(value, Bracket::Round).is_some_and(|inner| {
        is_definition(inner, &[]) && find_symbol(inner, Symbol::Call)
            .is_some_and(|call| inner[call - 1].token == Token::Symbol(Symbol::Recurse))
    })
}

struct Head<'a> {
    name: Rc<str>,
    inputs: &'a [Item],
    slots: Vec<Slot>,
}

/// `a b <c := 1> name @`
fn parse_head(head: &[Item], at: Position) -> Result<Head<'_>, Error> {
    let [before @ .., name, call] = head else {
        return fail(at, "a definition starts with its inputs, its name and `@`");
    };
    if call.token != Token::Symbol(Symbol::Call) {
        return fail(call.at, "expected `@` after the function's name");
    }
    let name = match name_in(std::slice::from_ref(name)) {
        Some(name) => name,
        None if name.token == Token::Symbol(Symbol::Recurse) => NO_NAME.into(),
        None => return fail(name.at, "expected the function's name here, or `\\` if it has none"),
    };

    // Slots, if there are any, come right before the name.
    match split_values(before).last() {
        Some(last) if is_context(last) => {
            let inputs = &before[..before.len() - last.len()];
            Ok(Head { name, inputs, slots: parse_slots(last)? })
        }
        _ => Ok(Head { name, inputs: before, slots: Vec::new() }),
    }
}

/// The inputs of a function with separate arms: names, perhaps with types, and
/// perhaps with `=.` or `=..` for a number of values other than one.
fn parse_inputs(items: &[Item]) -> Result<Vec<Input>, Error> {
    let mut inputs = Vec::new();
    let mut values = split_values(items).into_iter().peekable();
    while let Some(value) = values.next() {
        let at = value[0].at;
        let name = match name_in(value) {
            Some(name) => Some(name),
            None if value[0].token == Token::Symbol(Symbol::Ignore) => None,
            None if is_context(value) => return fail(at, "context slots go right before the function's name"),
            None => return fail(at, "expected an input's name here; a head can only match if it ends in `? [ ]`"),
        };
        let of_type = match values.next_if(|next| next[0].token == Token::Symbol(Symbol::Colon)) {
            None => None,
            Some(colon) => {
                let source = values.next().unwrap_or_default();
                if let Some(same) = source.iter().find(|item| item.token == Token::Symbol(Symbol::Same)) {
                    return fail(same.at, "an input's type cannot depend on another input yet");
                }
                Some(parse_type(source, colon[0].at)?.0)
            }
        };
        let takes = match values.next_if(|next| next[0].token == Token::Symbol(Symbol::Equals)) {
            None => Takes::One,
            Some(_) => {
                let takes = match values.next() {
                    Some([only]) if only.token == Token::Symbol(Symbol::Any) => Takes::Optional,
                    Some([only]) if only.token == Token::Symbol(Symbol::Rest) => Takes::Rest,
                    _ => return fail(at, "a head can only match a value if it ends in `? [ ]`; before that, use `=.` or `=..`"),
                };
                if takes == Takes::Rest && inputs.iter().any(|input: &Input| input.takes == Takes::Rest) {
                    return fail(at, "a head can only have one `..`, or the split would be a guess");
                }
                takes
            }
        };
        inputs.push(Input { name, of_type, takes });
    }
    Ok(inputs)
}

fn slot_names(slots: &[Slot]) -> Result<HashSet<Rc<str>>, Error> {
    let mut names = HashSet::new();
    for slot in slots {
        if !names.insert(slot.name.clone()) {
            return fail(slot.default[0].at, format!("the head uses the name `{}` twice", slot.name));
        }
    }
    Ok(names)
}

fn check_defaults(slots: &[Slot], names: &HashSet<Rc<str>>) -> Result<(), Error> {
    for item in slots.iter().flat_map(|slot| &slot.default) {
        if matches!(&item.token, Token::Word(word) if !item.is_data && names.contains(word)) {
            return fail(item.at, "a slot's default cannot use the function's inputs or slots");
        }
    }
    Ok(())
}

/// `<a := 3 ; b := 2>`
fn parse_slots(context: &[Item]) -> Result<Vec<Slot>, Error> {
    let at = context[0].at;
    let mut slots = Vec::new();
    for section in split_sections(inside(context, Bracket::Angle).expect("the caller checked")) {
        match section {
            [name, assign, default @ ..]
                if assign.token == Token::Symbol(Symbol::Default) && !default.is_empty() =>
            {
                let Some(name) = name_in(std::slice::from_ref(name)) else {
                    return fail(name.at, "expected a slot's name here");
                };
                slots.push(Slot { name, default: default.to_vec() });
            }
            _ => return fail(at, "each slot needs a name and a default, as in `<acc := 1>`"),
        }
    }
    Ok(slots)
}

/// Where a symbol is in a row of items, ignoring any that are inside brackets. One
/// that a pattern looks for doesn't count, as in `_=->` and `_=#->`.
fn find_symbol(items: &[Item], symbol: Symbol) -> Option<usize> {
    let mut index = 0;
    let mut values = split_values(items).into_iter().peekable();
    while let Some(value) = values.next() {
        if value[0].token == Token::Symbol(symbol) {
            return Some(index);
        }
        index += value.len();
        if value[0].token == Token::Symbol(Symbol::Equals) {
            index += values.next_if(|next| next[0].token == Token::Symbol(Symbol::Same)).map_or(0, <[Item]>::len);
            index += values.next().map_or(0, <[Item]>::len);
        }
    }
    None
}

/// Where a section's pattern ends: at its `->`, `?` or `<->`.
pub fn find_divider(section: &[Item]) -> Option<usize> {
    let dividers = [Symbol::Arrow, Symbol::Choose, Symbol::TwoWay];
    dividers.into_iter().filter_map(|symbol| find_symbol(section, symbol)).min()
}

/// Finds the types that a definition mentions, as in `d:digit`, `d:[0 1]` and
/// `? :bool`. Only the head, the patterns and `? :` count. A result may hold a
/// definition of its own, whose types are looked up when that one runs.
pub fn find_types(definition: &[Item]) -> Vec<&[Item]> {
    let mut found = Vec::new();
    for section in split_sections(definition) {
        let end = find_divider(section).unwrap_or(section.len());
        let mut index = 0;
        while index < end {
            index += 1;
            let is_literal = index > 1 && section[index - 2].token == Token::Symbol(Symbol::Same);
            if section[index - 1].token == Token::Symbol(Symbol::Colon) && !is_literal {
                let source = first_value(&section[index..]);
                found.push(source);
                index += source.len();
            }
        }
        if let [question, colon, after @ ..] = &section[end..] {
            if question.token == Token::Symbol(Symbol::Choose) && colon.token == Token::Symbol(Symbol::Colon) {
                found.push(first_value(after));
            }
        }
    }
    found
}

/// `pattern pattern -> result` or `pattern pattern ? [matched otherwise]`.
/// `function` is the one this arm is for, with everything except its arms.
fn parse_arm(section: &[Item], function: &Function, names: &HashSet<Rc<str>>, function_at: Position) -> Result<Arm, Error> {
    let at = section.first().map_or(function_at, |item| item.at);
    let Some(divider) = find_divider(section) else {
        let is_divider = |item: &Item| matches!(item.token, Token::Symbol(Symbol::Arrow | Symbol::Choose | Symbol::TwoWay));
        if let Some(wanted) = section.windows(2).find(|pair| pair[0].token == Token::Symbol(Symbol::Equals) && is_divider(&pair[1])) {
            let symbol = write(&wanted[1..]);
            return fail(wanted[1].at, format!("this `{symbol}` is what the `=` looks for; the arm needs another `->` or `?` after its pattern"));
        }
        return fail(at, "an arm needs `->` or `?` after its pattern");
    };
    let (mut left, right) = section.split_at(divider);
    let symbol = &right[0];
    let whole_left = left;

    // A context in a pattern looks just like one in a call.
    let mut slots = Vec::new();
    if let Some(context) = split_values(left).last().filter(|last| is_context(last)) {
        slots = place_slots(&function.slots, context)?;
        left = &left[..left.len() - context.len()];
    }

    let patterns = Patterns::parse(left, &slots, names)?;
    let (own, wanted) = (patterns.size(), function.size());
    if !own.overlaps(wanted) {
        return fail(at, format!("this arm has {own} patterns, but the function has {wanted} inputs"));
    }
    let back = match symbol.token {
        Token::Symbol(Symbol::TwoWay) => Some(parse_back(function, whole_left, &right[1..], names, at)?),
        _ => None,
    };
    let right = if symbol.token == Token::Symbol(Symbol::Choose) {
        parse_outcomes(&patterns, wanted, right, &function.types)?
    } else {
        Right::Result(Template::new(&right[1..]))
    };
    Ok(Arm { left: patterns, right, back, at })
}

fn parse_back(function: &Function, left: &[Item], right: &[Item], names: &HashSet<Rc<str>>, at: Position) -> Result<Back, Error> {
    if !function.slots.is_empty() {
        return fail(at, "a function with slots cannot have two-way arms yet");
    }
    Back::parse(left, right, names, at)
}

/// Works out which slots a context fills, in the order in which it is written. It may
/// say nothing about a slot. Then a call uses the default, and a pattern doesn't look at it.
///
/// `<4 ; ; 2>` goes by position and `<c := 2>` by name. Names can follow
/// positions, but not the other way round.
pub fn place_slots<'a>(slots: &[Slot], context: &'a [Item]) -> Result<Vec<(usize, &'a [Item])>, Error> {
    let at = context[0].at;
    let mut filled: Vec<(usize, &[Item])> = Vec::new();
    let mut names_started = false;

    for (index, section) in split_sections(inside(context, Bracket::Angle).expect("a context")).into_iter().enumerate() {
        let (place, value) = match section {
            [name, assign, value @ ..] if assign.token == Token::Symbol(Symbol::Default) => {
                names_started = true;
                let is_named = |slot: &Slot| name.token == Token::Word(slot.name.clone());
                let Some(place) = slots.iter().position(is_named) else {
                    return fail(name.at, format!("there is no slot called `{}`", write(std::slice::from_ref(name))));
                };
                (place, value)
            }
            _ if names_started => return fail(at, "a slot filled by position cannot follow one filled by name"),
            _ if index >= slots.len() => {
                return fail(at, format!("this fills {} slots, but the function has {}", index + 1, slots.len()));
            }
            value => (index, value),
        };
        if value.is_empty() {
            continue;
        }
        if filled.iter().any(|(other, _)| *other == place) {
            return fail(at, format!("the slot `{}` is filled twice", slots[place].name));
        }
        filled.push((place, value));
    }
    Ok(filled)
}

/// The word in a value, if it is one that can be a name.
pub fn name_in(value: &[Item]) -> Option<Rc<str>> {
    match value {
        [Item { token: Token::Word(word), .. }] if !is_number(word) => Some(word.clone()),
        _ => None,
    }
}

pub fn is_context(value: &[Item]) -> bool {
    value[0].token == Token::Open(Bracket::Angle)
}

// ---------------------------------------------------------------------------
// Applying functions
// ---------------------------------------------------------------------------

impl Function {
    /// How many inputs it takes.
    pub fn size(&self) -> Size {
        Size::of(&self.takes())
    }

    /// Every name that stands for something it was given.
    pub fn names(&self) -> HashSet<Rc<str>> {
        let head = self.inputs.iter().filter_map(|input| input.name.clone());
        let slots = self.slots.iter().map(|slot| slot.name.clone());
        let arms = self.arms.iter().flat_map(|arm| arm.left.names().cloned());
        head.chain(slots).chain(arms).collect()
    }

    fn takes(&self) -> Vec<Takes> {
        self.inputs.iter().map(|input| input.takes).collect()
    }

    /// Shares out the inputs of a call among the inputs in the head.
    pub fn share_inputs<'a, T>(&self, mut values: &'a [T]) -> Vec<(&Input, &'a [T])> {
        let shares = share_out(&self.takes(), values.len(), |_, _| Answer::Yes)
            .unwrap_or_else(|_| unreachable!("a call takes a number of inputs that fits"));
        self.inputs.iter().zip(shares).map(|(input, share)| {
            let (own, others) = values.split_at(share);
            values = others;
            (input, own)
        }).collect()
    }
}

/// Which arm to use, whether its pattern matched, and what each name means.
pub struct Choice {
    pub arm: usize,
    pub matched: bool,
    pub names: Names,
}

/// What happens when a function looks for an arm.
pub enum Choosing {
    Found(Choice),
    NoneFits,
    /// It depends on an unknown value. Only the checker sees this.
    Depends(Unsure),
}

impl Function {
    /// Finds the first arm that gives a result. `slots` has a value for every
    /// slot.
    pub fn choose(&self, inputs: &[Value], slots: &[Value], unknowns: &Unknowns) -> Choosing {
        let world = World { types: &self.types, unknowns };
        let mut from_head = Names::new();
        for (input, values) in self.share_inputs(inputs) {
            if let Some(name) = &input.name {
                from_head.insert(name.clone(), values.concat());
            }
        }
        for (slot, value) in self.slots.iter().zip(slots) {
            from_head.insert(slot.name.clone(), value.clone());
        }

        for (index, arm) in self.arms.iter().enumerate() {
            // Each arm starts fresh, so a failed one leaves no names behind.
            let mut names = from_head.clone();
            let matched = match arm.left.match_values(inputs, slots, &mut names, world) {
                Answer::Yes => true,
                Answer::No => false,
                Answer::Depends(unsure) => return Choosing::Depends(unsure),
            };
            if matched {
                return Choosing::Found(Choice { arm: index, matched, names });
            }
            if let Right::Outcomes { .. } = &arm.right {
                // Names from a failed match are dropped, except those that
                // stand for whole inputs.
                arm.left.bind_inputs(inputs, slots, &mut from_head);
                return Choosing::Found(Choice { arm: index, matched, names: from_head });
            }
        }
        Choosing::NoneFits
    }

    /// Runs the arm that fits, and returns its result with the names filled in.
    /// `itself` is what `\` stands for.
    pub fn apply(&self, inputs: &[Value], slots: &[Value], itself: &[Item]) -> Option<Vec<Item>> {
        let Choosing::Found(choice) = self.choose(inputs, slots, &Unknowns::new()) else {
            return None;
        };
        let result = match &self.arms[choice.arm].right {
            Right::Result(result) => result,
            Right::Outcomes { matched, .. } if choice.matched => matched,
            Right::Outcomes { otherwise, .. } => otherwise,
        };
        Some(result.fill_in(&choice.names, itself))
    }

    /// Whether a call with these inputs is allowed, and uses this arm.
    pub fn leads_to(&self, inputs: &[Value], arm: usize) -> bool {
        let position = self.arms[arm].at;
        self.size().allows(inputs.len()) && self.check_inputs("", inputs, position).is_ok()
            && matches!(self.choose(inputs, &[], &Unknowns::new()), Choosing::Found(choice) if choice.arm == arm && choice.matched)
    }

    /// Makes sure that each input belongs to its declared type.
    pub fn check_inputs(&self, name: &str, inputs: &[Value], at: Position) -> Result<(), Error> {
        let world = World { types: &self.types, unknowns: &Unknowns::new() };
        let shares = self.share_inputs(inputs).into_iter();
        for (number, (input, value)) in shares.flat_map(|(input, own)| own.iter().map(move |value| (input, value))).enumerate() {
            let Some(key) = &input.of_type else { continue };
            if world.belongs(value, key, &Names::new()) != Answer::Yes {
                return fail(at, format!(
                    "input {} of `{name}` has to be a `{key}`, but it is `{}`", number + 1, write(value)
                ));
            }
        }
        Ok(())
    }
}

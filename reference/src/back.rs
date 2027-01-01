//! Two-way arms: `left <-> right`, and running a function backwards.
//!
//!     ( a b add @
//!     ; 0 n       <-> n
//!     ; (_=s m) n <-> m n add @ next @
//!     ) -> @
//!
//! Forwards, `<->` is the same as `->`. Backwards, a function starts with a list
//! of what it gave, and finds every row of inputs that gives it:
//!
//!     ((s 0)) add <-> @      leaves      ( ( 0 (s 0) ) ( (s 0) 0 ) )
//!
//! The right side of an arm is a row of steps: put a value on the stack, or call
//! a function. To undo a row of steps, undo each one, from last to first. A value
//! is taken off the stack and matched, and a call is run backwards. That gives
//! all the names their values, and then the left side can be built.

use crate::fill::Template;
use crate::function::{is_context, is_definition, Function, Value};
use crate::integer::Integer;
use crate::pattern::{is_number, Names, Patterns, Takes};
use crate::reader::{fail, inside, split_values, Bracket, Error, Item, Position, Symbol, Token};
use crate::types::{first_value, Answer, Unknowns, World};
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

/// How to go back through one arm.
pub struct Back {
    /// What to do to the stack, in order. This is the right side in reverse.
    steps: Vec<Step>,
    /// Builds the inputs.
    left: Template,
}

enum Step {
    /// Take one value and match it.
    Take(Patterns),
    /// Undo a call. `None` is `\ @`, the function itself.
    Undo(Option<Rc<str>>, Position),
    /// Undo `3 + @`, `3 - @` or `3 * @`.
    Calculate(Rc<str>, Integer),
}

/// What is known about a name in a left side.
struct Name {
    takes: Takes,
    of_type: Vec<Item>, // `: type`, or nothing
}

// ---------------------------------------------------------------------------
// Reading a two-way arm
// ---------------------------------------------------------------------------

impl Back {
    /// `head_names` are the names in the function's head, which can't be used on
    /// the right, because there is nothing to give them a value when going back.
    pub fn parse(left: &[Item], right: &[Item], head_names: &HashSet<Rc<str>>, at: Position) -> Result<Back, Error> {
        let (left, names) = read_left(left, at)?;
        for (index, item) in right.iter().enumerate() {
            let value = first_value(&right[index..]);
            if inside(value, Bracket::Round).is_some_and(|inner| is_definition(inner, &right[index + value.len()..])) {
                return fail(item.at, "a two-way arm cannot give a function yet");
            }
            if let Token::Word(word) = &item.token {
                if !item.is_data && head_names.contains(word) && !names.contains_key(word) {
                    return fail(item.at, format!("`{word}` is a name from the head; a two-way arm has to name it on its left"));
                }
            }
        }

        let mut steps = Vec::new();
        let mut seen = HashSet::new();
        let mut rest = split_values(right);
        while let Some(value) = rest.pop() {
            if is_symbol(value, Symbol::Call) {
                steps.push(undo_call(&mut rest, &names, value[0].at)?);
            } else {
                steps.push(Step::Take(Patterns::parse(&as_pattern(value, &names, &mut seen)?, &[], &seen)?));
                seen.extend(value.iter().filter_map(|item| name_of(item, &names)).cloned());
            }
        }
        if let Some(lost) = names.keys().filter(|name| !seen.contains(*name)).min() {
            return fail(at, format!("`{lost}` is not on the right of the `<->`, so going back would lose it"));
        }
        Ok(Back { steps, left: Template::new(&left) })
    }
}

fn is_symbol(value: &[Item], symbol: Symbol) -> bool {
    matches!(value, [item] if item.token == Token::Symbol(symbol))
}

/// The word in an item, if it is one of these names.
fn name_of<'a>(item: &'a Item, names: &HashMap<Rc<str>, Name>) -> Option<&'a Rc<str>> {
    match &item.token {
        Token::Word(word) if !item.is_data && names.contains_key(word) => Some(word),
        _ => None,
    }
}

/// Turns the patterns on the left into something that builds what they match.
/// So `(_=s m)` becomes `(s m)`.
fn read_left(items: &[Item], at: Position) -> Result<(Vec<Item>, HashMap<Rc<str>, Name>), Error> {
    let mut out: Vec<Item> = Vec::new();
    let mut names = HashMap::new();
    let mut rest = items;
    if is_symbol(items, Symbol::Any) {
        return fail(items[0].at, "a two-way arm has to name its inputs, so that it can go back to them");
    }
    while let Some((item, after)) = rest.split_first() {
        rest = after;
        let name = match &item.token {
            Token::Word(word) if !item.is_data && !is_number(word) => Some(word.clone()),
            Token::Symbol(Symbol::Ignore) => None,
            Token::Open(Bracket::Angle) => return fail(item.at, "a two-way arm cannot match slots yet"),
            _ => {
                out.push(item.clone());
                continue;
            }
        };

        let mut of_type = Vec::new();
        if rest.first().is_some_and(|next| next.token == Token::Symbol(Symbol::Colon)) {
            let length = 1 + first_value(&rest[1..]).len();
            of_type = rest[..length].to_vec();
            rest = &rest[length..];
            if of_type.iter().any(|item| item.token == Token::Symbol(Symbol::Same)) {
                return fail(item.at, "a type with `#` does not work in a two-way arm yet");
            }
        }
        let mut takes = Takes::One;
        if let [equals, value, after @ ..] = rest {
            if equals.token == Token::Symbol(Symbol::Equals) {
                takes = match value.token {
                    Token::Symbol(Symbol::Any) => Takes::Optional,
                    Token::Symbol(Symbol::Rest) => Takes::Rest,
                    _ => Takes::One,
                };
                if takes != Takes::One {
                    rest = after;
                } else if name.is_some() || !of_type.is_empty() {
                    return fail(item.at, "in a two-way arm, only `_` can have a value after `=`");
                } else {
                    // `_=word`, `_=(...)`, `_=#name` and `_=#(...)` are what is
                    // after the `=`. A list is read like any other.
                    rest = &rest[1..];
                    if value.token == Token::Symbol(Symbol::Same) {
                        let value = first_value(after);
                        let is_name = matches!(value, [Item { token: Token::Word(_), .. }]);
                        out.extend(value.iter().map(|item| Item { is_data: !is_name, ..item.clone() }));
                        rest = &after[value.len()..];
                    } else if !matches!(value.token, Token::Open(_)) {
                        out.push(Item { is_data: true, ..value.clone() });
                        rest = after;
                    }
                    continue;
                }
            }
        }
        let Some(name) = name else {
            return fail(at, "a two-way arm cannot ignore a value with `_`, because going back would lose it");
        };
        out.push(item.clone());
        names.insert(name, Name { takes, of_type });
    }
    Ok((out, names))
}

/// Turns a value on the right into a pattern for it. `seen` has the names that
/// already have a value at this point.
fn as_pattern(value: &[Item], names: &HashMap<Rc<str>, Name>, seen: &HashSet<Rc<str>>) -> Result<Vec<Item>, Error> {
    let mut out = Vec::new();
    let mut seen = seen.clone();
    if is_context(value) {
        return fail(value[0].at, "a two-way arm cannot use slots yet");
    }
    for item in value {
        let symbol = |symbol| Item::new(Token::Symbol(symbol), item.at);
        if let Some(word) = name_of(item, names) {
            let name = &names[word];
            if name.takes != Takes::One && value.len() == 1 {
                return fail(item.at, format!("`{word}` can stand for any number of values, so it has to be in a list here"));
            }
            if !seen.insert(word.clone()) {
                if name.takes != Takes::One {
                    return fail(item.at, format!("`{word}` can stand for any number of values, so it can only be used once here"));
                }
                out.extend([symbol(Symbol::Ignore), symbol(Symbol::Equals), symbol(Symbol::Same), item.clone()]);
                continue;
            }
            out.push(item.clone());
            out.extend(name.of_type.iter().cloned());
            match name.takes {
                Takes::One => {}
                Takes::Optional => out.extend([symbol(Symbol::Equals), symbol(Symbol::Any)]),
                Takes::Rest => out.extend([symbol(Symbol::Equals), symbol(Symbol::Rest)]),
            }
            continue;
        }
        match &item.token {
            Token::Word(word) if !item.is_data && !is_number(word) => {
                out.extend([symbol(Symbol::Ignore), symbol(Symbol::Equals), item.clone()]);
            }
            Token::Symbol(_) => {
                out.extend([symbol(Symbol::Ignore), symbol(Symbol::Equals), symbol(Symbol::Same), item.clone()]);
            }
            _ => out.push(item.clone()),
        }
    }
    Ok(out)
}

/// Reads the step that undoes a call. The `@` is already off the end of `rest`.
fn undo_call(rest: &mut Vec<&[Item]>, names: &HashMap<Rc<str>, Name>, at: Position) -> Result<Step, Error> {
    let target = rest.pop().unwrap_or_default();
    let word = match target {
        [Item { token: Token::Symbol(Symbol::Recurse), .. }] => return Ok(Step::Undo(None, at)),
        [item @ Item { token: Token::Word(word), .. }] if name_of(item, names).is_none() => word.clone(),
        _ => return fail(at, "a two-way arm can only call functions by name"),
    };
    match &*word {
        "+" | "-" | "*" => {
            let number = match rest.last() {
                Some([Item { token: Token::Word(number), .. }]) => Integer::parse(number),
                _ => None,
            };
            let Some(number) = number.filter(|number| &*word != "*" || number.to_string() != "0") else {
                return fail(at, format!("to go back through `{word}`, the number before it has to be written out, as in `n 2 {word} @`"));
            };
            rest.pop();
            Ok(Step::Calculate(word, number))
        }
        "!" | "?!" => fail(at, format!("`{word}` cannot be undone")),
        _ => Ok(Step::Undo(Some(word), at)),
    }
}

// ---------------------------------------------------------------------------
// Going back
// ---------------------------------------------------------------------------

/// Give up after this many steps, or this many calls inside each other. Some
/// searches never end.
const MAX_STEPS: usize = 1_000_000;
const MAX_DEPTH: usize = 10_000;

/// One arm that is being undone.
#[derive(Clone)]
struct Active {
    function: Rc<Function>,
    arm: usize,
    next: usize, // which step
    names: Names,
    /// The arm whose call this one undoes. Different ways to go on share it.
    around: Option<Rc<Active>>,
    depth: usize,
}

/// Lets go of the chain one call at a time. Otherwise each would let go of the
/// next, and a long chain would use up the call stack.
impl Drop for Active {
    fn drop(&mut self) {
        let mut next = self.around.take();
        while let Some(around) = next {
            next = Rc::try_unwrap(around).ok().and_then(|mut around| around.around.take());
        }
    }
}

/// One way that things could have gone.
#[derive(Clone)]
struct State {
    stack: Vec<Value>,
    active: Option<Rc<Active>>, // the innermost call
}

/// Finds every row of inputs for which a function gives `outputs`.
pub fn go_back(
    function: Rc<Function>, name: &str, outputs: Vec<Value>, at: Position, find: impl Fn(&str) -> Option<Rc<Function>>,
) -> Result<Vec<Vec<Value>>, Error> {
    let start = State { stack: outputs, active: None };
    let mut answers = Vec::new();
    let mut to_try = each_arm(start, &function, name, at)?;

    for _ in 0..MAX_STEPS {
        // The next one is the last, so the arms are tried in order.
        let Some(mut state) = to_try.pop() else { return Ok(answers) };
        let Some(active) = state.active.take() else {
            answers.push(state.stack);
            continue;
        };
        let mut active = Rc::unwrap_or_clone(active);
        let function = active.function.clone();
        let back = function.arms[active.arm].back.as_ref().expect("each_arm chose it for this");

        let Some(step) = back.steps.get(active.next) else {
            // The arm is undone, and its left side gives the inputs. They only
            // count if they lead to this arm, and not to an earlier one.
            let inputs: Vec<Value> = split_values(&back.left.fill_in(&active.names, &[])).into_iter().map(<[Item]>::to_vec).collect();
            let uses_everything = active.around.is_some() || state.stack.is_empty();
            if function.leads_to(&inputs, active.arm) && uses_everything {
                state.stack.extend(inputs);
                state.active = active.around.take();
                to_try.push(state);
            }
            continue;
        };
        active.next += 1;
        match step {
            Step::Take(pattern) => {
                let Some(value) = state.stack.pop() else { continue };
                let world = World { types: &function.types, unknowns: &Unknowns::new() };
                if pattern.match_values(&[value], &[], &mut active.names, world) == Answer::Yes {
                    state.active = Some(Rc::new(active));
                    to_try.push(state);
                }
            }
            Step::Calculate(name, by) => {
                let Some(result) = state.stack.pop().and_then(|value| number_in(&value)) else { continue };
                if let Some(before) = undo_calculation(name, &result, by) {
                    state.stack.push(vec![Item::new(Token::Word(before.to_string().into()), at)]);
                    state.active = Some(Rc::new(active));
                    to_try.push(state);
                }
            }
            Step::Undo(name, call_at) => {
                if active.depth == MAX_DEPTH {
                    break;
                }
                let (inner, name) = match name {
                    None => (Some(function.clone()), "\\"),
                    Some(name) => (find(name), &**name),
                };
                let Some(inner) = inner else {
                    return fail(*call_at, format!("there is no function called `{name}`"));
                };
                state.active = Some(Rc::new(active));
                to_try.extend(each_arm(state, &inner, name, *call_at)?);
            }
        }
    }
    fail(at, format!("going back through `{name}` does not seem to come to an end"))
}

/// One state for each arm that could have been used, the first arm last.
fn each_arm(state: State, function: &Rc<Function>, name: &str, at: Position) -> Result<Vec<State>, Error> {
    let mut states = Vec::new();
    for (arm, source) in function.arms.iter().enumerate().rev() {
        if source.back.is_some() {
            let around = state.active.clone();
            let depth = around.as_ref().map_or(1, |around| around.depth + 1);
            let active = Active { function: function.clone(), arm, next: 0, names: Names::new(), around, depth };
            states.push(State { stack: state.stack.clone(), active: Some(Rc::new(active)) });
        } else if !source.always_stops() {
            return fail(at, format!("`{name}` cannot go back, because its arm on line {} only goes one way", source.at.line));
        }
    }
    Ok(states)
}

fn number_in(value: &[Item]) -> Option<Integer> {
    match value {
        [Item { token: Token::Word(word), .. }] => Integer::parse(word),
        _ => None,
    }
}

/// The number for which `number by + @` gives `result`, if there is one.
fn undo_calculation(name: &str, result: &Integer, by: &Integer) -> Option<Integer> {
    match name {
        "+" => Some(result.subtract(by)),
        "-" => Some(result.add(by)),
        _ => result.divide_exactly(by),
    }
}

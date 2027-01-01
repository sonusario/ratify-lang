//! Filling in results: a copy of an arm's right side, with every name replaced
//! by what it stands for.
//!
//! A result can hold a definition, and that has names of its own:
//!
//!     ( n add @ -> ( x \ @ -> x n + @ ) )
//!
//! Here `n` belongs to `add` and is filled in, giving `( x \ @ -> x 5 + @ )`.
//! `x` belongs to the inner function, so it stays, even if `add` has an `x` too.
//! Before anything is filled in, each item gets a role that says which it is.

use crate::function::{find_divider, is_context, is_definition};
use crate::pattern::{is_number, Names};
use crate::reader::{inside, split_sections, split_values, Bracket, Item, Sealed, Symbol, Token};
use crate::types::first_value;
use std::collections::HashSet;
use std::rc::Rc;

/// The right side of an arm.
pub struct Template {
    items: Vec<Item>,
    roles: Vec<Role>,
}

/// What to do with an item, if it is a word that is a name.
#[derive(Clone, Copy, PartialEq)]
enum Role {
    /// It isn't a name here, or it belongs to a definition inside.
    Leave,
    Fill,
    /// The same, but in the result of a definition inside.
    FillInside,
    /// `_=#x` in a pattern of a definition inside: this exact value.
    Compare,
    /// Any other `#x` in a definition inside: put it in as code.
    Splice,
    /// `\`, the function that this result belongs to.
    Itself,
    /// A sealed value that has been reached.
    Open,
}

/// Whether the word at `index` says which slot to fill, as `acc` does in
/// `<acc := 5>`. Such a word is left alone, even if it is also a name.
fn names_a_slot(items: &[Item], index: usize) -> bool {
    items.get(index + 1).is_some_and(|next| next.token == Token::Symbol(Symbol::Default))
}

impl Template {
    pub fn new(items: &[Item]) -> Template {
        Template { items: items.to_vec(), roles: roles(items) }
    }

    /// The words that will be replaced if they are names.
    pub fn free_words(&self) -> impl Iterator<Item = (&Rc<str>, &Item)> {
        self.items.iter().zip(&self.roles).filter_map(|(item, role)| match &item.token {
            Token::Word(word) if *role != Role::Leave => Some((word, item)),
            _ => None,
        })
    }

    /// Whether this ends with an error, as in `{oh no} ?! @`.
    pub fn always_stops(&self) -> bool {
        matches!(self.items.as_slice(), [.., stop, call]
            if stop.token == Token::Word("?!".into()) && call.token == Token::Symbol(Symbol::Call))
    }

    /// Copies the result, putting in what each name stands for. `itself` is
    /// what `\` stands for: the name of the function, or its definition if it
    /// has no name.
    ///
    /// This mirrors matching. `(f r=..)` takes a list apart, and `(f r)` puts it
    /// back together, because `r` stands for the items and not for a list.
    pub fn fill_in(&self, names: &Names, itself: &[Item]) -> Vec<Item> {
        let mut out: Vec<Item> = Vec::new();
        for (item, role) in self.items.iter().zip(&self.roles) {
            let value = match &item.token {
                Token::Sealed(value) if *role == Role::Open => {
                    out.extend(value.open().iter().cloned());
                    continue;
                }
                Token::Word(word) if *role != Role::Leave => names.get(word),
                _ if *role == Role::Itself => {
                    out.extend(itself.iter().cloned());
                    continue;
                }
                _ => None,
            };
            let Some(value) = value else {
                out.push(item.clone());
                continue;
            };
            match role {
                Role::FillInside => out.extend(as_data(value)),
                Role::Splice => {
                    out.pop(); // the `#`
                    out.extend(value.iter().cloned());
                }
                Role::Compare => {
                    // `_=#5` is `_=5`, but `_=#(a b)` can't be `_=(a b)`, which
                    // would match any two items and name them.
                    if matches!(value.as_slice(), [Item { token: Token::Word(_), .. }]) {
                        out.pop();
                    }
                    out.extend(as_data(value));
                }
                _ => out.extend(value.iter().cloned()),
            }
        }
        out
    }
}

/// Turns values into data. They are about to become part of an inner definition,
/// and a word in them may happen to be spelled like a name there, or a `\` may
/// look like that function. Anything in brackets is sealed, and the rest is marked.
fn as_data(values: &[Item]) -> Vec<Item> {
    split_values(values).into_iter().map(|value| match value {
        [item] => Item { is_data: true, ..item.clone() },
        _ => Item { is_data: true, ..Item::new(Token::Sealed(Sealed::new(value)), value[0].at) },
    }).collect()
}

/// A stretch of items that belongs to a definition inside.
struct Scope {
    from: usize,
    to: usize,
    names: HashSet<Rc<str>>,
    is_pattern: bool,
}

/// Works out the role of each item.
fn roles(items: &[Item]) -> Vec<Role> {
    let mut scopes: Vec<Scope> = Vec::new();
    let mut roles = Vec::with_capacity(items.len());
    let is_symbol = |index: Option<usize>, symbol: Symbol| {
        index.and_then(|index| items.get(index)).is_some_and(|item| item.token == Token::Symbol(symbol))
    };
    for (index, item) in items.iter().enumerate() {
        scopes.retain(|scope| index < scope.to);
        if item.token == Token::Open(Bracket::Round) {
            add_scopes(items, index, &mut scopes);
        }
        // The innermost scope comes last, because it was added last.
        let around: Vec<&Scope> = scopes.iter().filter(|scope| scope.from <= index).collect();
        let before = index.checked_sub(1);
        roles.push(match &item.token {
            Token::Sealed(_) if around.is_empty() => Role::Open,
            Token::Symbol(Symbol::Recurse) if around.is_empty() && !item.is_data => Role::Itself,
            Token::Word(_) if item.is_data || names_a_slot(items, index) => Role::Leave,
            Token::Word(_) if around.is_empty() => Role::Fill,
            Token::Word(word) if around.iter().any(|scope| scope.names.contains(word)) => Role::Leave,
            Token::Word(_) => {
                let is_pattern = around.last().is_some_and(|scope| scope.is_pattern);
                if is_symbol(before, Symbol::Same) {
                    let compares = is_pattern && is_symbol(index.checked_sub(2), Symbol::Equals);
                    if compares { Role::Compare } else { Role::Splice }
                } else if !is_pattern {
                    Role::FillInside
                } else if is_symbol(before, Symbol::Colon) {
                    Role::Fill // the name of a type
                } else {
                    Role::Leave
                }
            }
            _ => Role::Leave,
        });
    }
    roles
}

/// If a definition starts at `open`, adds the stretches that it consists of.
fn add_scopes(items: &[Item], open: usize, scopes: &mut Vec<Scope>) {
    let value = first_value(&items[open..]);
    let inner = inside(value, Bracket::Round).expect("it starts with a `(`");
    if !is_definition(inner, &items[open + value.len()..]) {
        return;
    }
    let mut add = |from: usize, length: usize, names, is_pattern| {
        scopes.push(Scope { from, to: from + length, names, is_pattern });
    };
    let sections = split_sections(inner);

    // The names in the head belong to every arm.
    let head = &sections[0][..find_divider(sections[0]).unwrap_or(sections[0].len())];
    let before_name = &head[..head.len() - 2];
    let context = split_values(before_name).last().map_or(0, |last| if is_context(last) { last.len() } else { 0 });
    let (inputs, context) = before_name.split_at(before_name.len() - context);
    let slots = (0..context.len()).filter(|&index| names_a_slot(context, index)).filter_map(|index| word(&context[index]));
    add(open + 1, inner.len(), pattern_names(inputs).chain(slots).collect(), false);
    add(open + 1, inputs.len(), HashSet::new(), true);

    let mut from = open + 1 + sections[0].len() + 1;
    for arm in &sections[1..] {
        let pattern = &arm[..find_divider(arm).unwrap_or(arm.len())];
        add(from, arm.len(), pattern_names(pattern).collect(), false);
        add(from, pattern.len(), HashSet::new(), true);
        from += arm.len() + 1; // and the `;`
    }
}

fn word(item: &Item) -> Option<Rc<str>> {
    match &item.token {
        Token::Word(word) if !item.is_data && !is_number(word) => Some(word.clone()),
        _ => None,
    }
}

/// The names that a pattern gives a value to. A type can't, and neither can
/// what follows `=` or `#`, or the name of a slot.
fn pattern_names(items: &[Item]) -> impl Iterator<Item = Rc<str>> + '_ {
    let mut type_ends = 0;
    items.iter().enumerate().filter_map(move |(index, item)| {
        if item.token == Token::Symbol(Symbol::Colon) && index >= type_ends {
            type_ends = index + 1 + first_value(&items[index + 1..]).len();
        }
        let before = index.checked_sub(1).map(|before| &items[before].token);
        let is_value = matches!(before, Some(Token::Symbol(Symbol::Equals | Symbol::Same)));
        if index < type_ends || is_value || names_a_slot(items, index) { None } else { word(item) }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::reader::{read, write};

    /// Fills in a result where `x` is 5, `w` is the word "n", `l` is `(a n)`, `r`
    /// is the loose items `1 2`, and the function is called `me`.
    fn filled(template: &str) -> String {
        let value = |code: &str| read(code).unwrap();
        let names = [("x", "5"), ("w", "n"), ("l", "(a n)"), ("r", "1 2"), ("f", "( n \\ @ -> n k )")];
        let names = names.into_iter().map(|(name, code)| (name.into(), value(code))).collect();
        write(&Template::new(&value(template)).fill_in(&names, &value("me")))
    }

    fn becomes(template: &str, expected: &str) {
        assert_eq!(filled(template), write(&read(expected).unwrap()), "{template}");
    }

    #[test]
    fn names_are_replaced() {
        becomes("x (x l) (r) y", "5 (5 (a n)) (1 2) y");
        becomes("<x := x> {x}", "<x := 5> {x}");
        becomes("1 \\ @ (\\ map @)", "1 me @ (me map @)");
    }

    #[test]
    fn inner_definitions_keep_their_own_names() {
        becomes("( x \\ @ -> x ) x", "( x \\ @ -> x ) 5");
        becomes("( n \\ @ -> n x )", "( n \\ @ -> n 5 )");
        becomes("( n f2 @ ; x -> x ; . -> x ) -> @", "( n f2 @ ; x -> x ; . -> 5 ) -> @");
        becomes("( (x n) \\ @ ? [x w] )", "( (x n) \\ @ ? [x n] )");
        becomes("( n <x := x> \\ @ ; 0 <l> -> l x ; . -> l )", "( n <x := x> \\ @ ; 0 <l> -> l x ; . -> (a n) )");
        // Its `\\` is its own, and it ends where the definition does.
        becomes("( n \\ @ -> n \\ @ ) \\ @", "( n \\ @ -> n \\ @ ) me @");
        becomes("( n \\ @ -> ( x \\ @ -> x w ) x )", "( n \\ @ -> ( x \\ @ -> x n ) 5 )");
        // The name of a definition can come from outside.
        becomes("( n w @ -> n ) -> @", "( n n @ -> n ) -> @");
    }

    #[test]
    fn patterns_of_inner_definitions() {
        // A bare word is a name, and a word after `=` is a literal.
        becomes("( n \\ @ ; _=x -> x )", "( n \\ @ ; _=x -> 5 )");
        becomes("( n \\ @ ; _=#x -> x )", "( n \\ @ ; _=5 -> 5 )");
        becomes("( n \\ @ ; _=#l -> x )", "( n \\ @ ; _=#(a n) -> 5 )");
        becomes("( n \\ @ ; _:[#x ..] -> x )", "( n \\ @ ; _:[5 ..] -> 5 )");
        becomes("( n:w \\ @ ; m:[x] -> m )", "( n:n \\ @ ; m:[x] -> m )");
        // `#` puts something in as code.
        becomes("( #r \\ @ -> n )", "( 1 2 \\ @ -> n )");
    }

    #[test]
    fn a_value_is_never_mistaken_for_a_name() {
        // `w` is the word "n", which is also a name in the inner function.
        let names: Names = [("w".into(), read("n").unwrap()), ("f".into(), read("( n \\ @ -> n k )").unwrap())].into();
        let inner = Template::new(&read("( n k \\ @ -> n w f )").unwrap()).fill_in(&names, &[]);
        let sections = split_sections(inside(&inner, Bracket::Round).unwrap());
        let result = &sections[0][find_divider(sections[0]).unwrap() + 1..];
        let names: Names = [("n".into(), read("1").unwrap()), ("k".into(), read("2").unwrap())].into();
        // Even the `k` in `f`, which was never a name.
        assert_eq!(write(&Template::new(result).fill_in(&names, &[])), write(&read("1 n ( n \\ @ -> n k )").unwrap()));
    }

    /// Code can be data too. Its `\` must not turn into the function it is put in.
    #[test]
    fn a_loose_self_reference_is_data() {
        let names: Names = [("x".into(), read("(\\ @)").unwrap())].into();
        let inner = Template::new(&read("( n \\ @ -> x \\ )").unwrap()).fill_in(&names, &[]);
        let result = &inner[inner.len() - 3..inner.len() - 1];
        assert_eq!(write(&Template::new(result).fill_in(&Names::new(), &read("me").unwrap())), "( \\ @ ) me");
    }

    #[test]
    fn lists_that_only_look_like_definitions() {
        becomes("(x \\ @)", "(5 me @)");
        becomes("(x f2 @ -> -> @)", "(5 f2 @ -> -> @)");
        becomes("(x f2 @)", "(5 f2 @)");
        // Arms without a head.
        becomes("(a -> x \\ @ ; x -> x)", "(a -> 5 me @ ; 5 -> 5)");
        becomes("(a -> a ; x -> x f2 @ ; x)", "(a -> a ; 5 -> 5 f2 @ ; 5)");
    }
}

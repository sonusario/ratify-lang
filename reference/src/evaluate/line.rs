//! A running program written as one line, and what each call in it is waiting for.
//!
//!     5 1 - @ f @ 5 2 - @ f @ + @
//!
//! The first call is next. `5 2 - @` takes two values that are both there already, so it
//! could run at the same time. Each `f @` takes the result of a call that hasn't run, and
//! so does `+ @`. Nothing has to run to find this out. It is enough to walk along the line
//! once with a stack of what would be there.
//!
//! Each call is looked at by itself. All that a function does is to take its inputs and put
//! the result of an arm in its place. Calls in that result are calls of their own, and get a
//! color of their own once they are in the line.
//!
//! Which `@` will run also follows from the line:
//!
//! - `(1 2 + @)` is only a value. The `@` in it isn't a call.
//! - `(1 2 + @) @` runs the list, so it is. The list has a stack of its own, so nothing in it
//!   can take a value from outside.
//! - `<1 2 + @>` always runs, and has a stack of its own as well.

use super::*;
use crate::function::{definition_size, NO_NAME};
use std::borrow::Cow;
use std::collections::HashSet;

/// How many items a line shows on each side of the next call, and in one value.
const LINE_ITEMS: usize = 150;

pub struct Line {
    pub parts: Vec<Part>,
    /// Every call in the line, in the order in which they come. The first is next.
    pub calls: Vec<Ready>,
    /// The name of the function that is called next, if it has one.
    pub next: String,
    /// The innermost stack by itself.
    pub stack: Vec<String>,
    /// How many lists and contexts the program is inside of.
    pub depth: usize,
}

/// A value, a bracket, or a piece of a call.
pub struct Part {
    pub text: String,
    /// The call that it is a piece of: its `@`, or what comes right before that.
    pub call: Option<usize>,
    /// The call that will take it. An `@` stands for what that call will give.
    pub taken_by: Option<usize>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Ready {
    /// It is the next one to run.
    Next,
    /// All that it takes is there. It could run now, before the ones in front of it.
    Now,
    /// All that it takes is there, but the order matters: it prints, reads or defines, or
    /// it uses functions while one is still to be defined.
    InTurn,
    /// It takes something that another call still has to give.
    Later,
}

impl Line {
    /// The line as text, with the next call in `[ ]`.
    pub fn text(&self) -> String {
        let is_next = |part: Option<&Part>| part.is_some_and(|part| part.call == Some(0));
        let mut out = Vec::new();
        for (index, part) in self.parts.iter().enumerate() {
            let starts = is_next(Some(part)) && !(index > 0 && is_next(self.parts.get(index - 1)));
            let ends = is_next(Some(part)) && !is_next(self.parts.get(index + 1));
            out.push(format!("{}{}{}", if starts { "[" } else { "" }, part.text, if ends { "]" } else { "" }));
        }
        out.join(" ")
    }
}

/// What a line is made of. Each piece becomes one part.
enum Piece<'a> {
    Value(Cow<'a, [Item]>),
    Call,
    /// The start of a list or context that runs. Those that have started have a frame.
    Open(Bracket, Option<usize>),
    Close(Bracket),
    /// `;` and `:=` in a context, and the sections that are done. Each starts a new stack.
    Divider(Cow<'a, [Item]>),
    /// Something was left out here.
    Cut,
}

/// What would be on the stack. The numbers are those of the pieces.
enum Entry {
    Value(usize),
    /// What the call at this `@` gives, however many values that is.
    Result(usize),
    Context { open: usize, close: usize, has_calls: bool },
    List { open: usize, close: usize, waits: bool },
    Cut,
}

/// A list or context, while walking through it.
struct Scope {
    open: usize,
    frame: usize,
    running: bool,
    has_calls: bool,
    stack: Vec<Entry>,
    /// The functions that calls in this line will define.
    defined: Vec<(Rc<str>, Size)>,
    /// What the calls in front of it may do.
    before: Effects,
}

/// What a call does besides giving a result.
///
/// For a call that wants to go first, only what it does itself counts. For those in front
/// of it, the calls that may still come out of them count as well.
#[derive(Clone, Copy, Default)]
struct Effects {
    prints: bool, // or reads, or stops with an error
    defines: bool,
    looks_up: bool,
}

impl Effects {
    const LOOKS_UP: Effects = Effects { prints: false, defines: false, looks_up: true };
    const ANY: Effects = Effects { prints: true, defines: true, looks_up: true };

    fn and(self, other: Effects) -> Effects {
        Effects {
            prints: self.prints || other.prints,
            defines: self.defines || other.defines,
            looks_up: self.looks_up || other.looks_up,
        }
    }

    /// Whether it can't change places with a later one.
    fn comes_before(self, later: Effects) -> bool {
        self.prints && later.prints || self.defines && (later.looks_up || later.defines) || self.looks_up && later.defines
    }
}

impl Machine {
    /// The line, for a machine that is settled. Far parts of a long one are left out.
    pub fn line(&self) -> Line {
        let pieces = self.pieces();
        let parts = pieces.iter().map(|piece| Part { text: piece.write(), call: None, taken_by: None }).collect();
        let base = Scope::new(0, 0, true);
        let mut walk = Walk { machine: self, pieces: &pieces, parts, calls: Vec::new(), scopes: vec![base], earlier: Effects::default() };
        for index in 0..pieces.len() {
            walk.step(index);
        }
        let Walk { parts, calls, .. } = walk;

        let next = pieces.iter().zip(&parts).find_map(|(piece, part)| match piece {
            Piece::Value(value) if part.call == Some(0) => name_in(value),
            _ => None,
        });
        let inner = self.frames.last().expect("there is always a frame");
        Line {
            next: next.map_or(String::new(), |name| name.to_string()),
            parts,
            calls,
            stack: inner.stack.iter().map(|value| write_start(value).0).collect(),
            depth: self.frames.len() - 1,
        }
    }

    fn pieces(&self) -> Vec<Piece<'_>> {
        // What is done, from the innermost stack outwards.
        let (mut pieces, mut room) = (Vec::new(), LINE_ITEMS);
        'done: for (index, frame) in self.frames.iter().enumerate().rev() {
            for value in frame.stack.iter().rev() {
                if room == 0 {
                    pieces.push(Piece::Cut);
                    break 'done;
                }
                room = room.saturating_sub(length(value));
                pieces.push(Piece::Value(value.into()));
            }
            match &frame.kind {
                Kind::List => pieces.push(Piece::Open(Bracket::Round, Some(index))),
                Kind::Context { done, .. } => {
                    if !done.is_empty() {
                        pieces.push(Piece::Divider(done.into()));
                    }
                    pieces.push(Piece::Open(Bracket::Angle, Some(index)));
                }
                Kind::Program | Kind::Type(..) => {}
            }
            room = room.saturating_sub(1);
        }
        pieces.reverse();

        // What is left to do, also from the innermost outwards.
        let mut room = LINE_ITEMS;
        for frame in self.frames.iter().rev() {
            add_to_do(frame, &mut pieces, &mut room);
            if room == 0 {
                pieces.push(Piece::Cut);
                break;
            }
            match &frame.kind {
                Kind::List => pieces.extend([Piece::Close(Bracket::Round), Piece::Call]),
                Kind::Context { .. } => pieces.push(Piece::Close(Bracket::Angle)),
                Kind::Program | Kind::Type(..) => {}
            }
        }
        pieces
    }

    /// What running this may do, judged by every function that is mentioned in it, by
    /// those mentioned in these, and so on. It can be wrong only by being too careful.
    fn effects(&self, start: &[Item], frame: usize) -> Effects {
        let mut effects = Effects { looks_up: true, ..Effects::default() };
        let mut seen = HashSet::new();
        let mut functions: Vec<Rc<Function>> = Vec::new();
        let mut look = |items: &[Item], own: &HashSet<Rc<str>>, functions: &mut Vec<Rc<Function>>| {
            let items: Vec<&Item> = unsealed(items).collect();
            effects.defines |= defines(&items);
            for item in items.iter().filter(|item| !item.from_text) {
                let Token::Word(word) = &item.token else { continue };
                effects.prints |= matches!(&**word, "!" | "?!");
                if !own.contains(word) && seen.insert(word.clone()) {
                    functions.extend(self.find_from(word, frame));
                }
            }
        };
        look(start, &HashSet::new(), &mut functions);
        while let Some(function) = functions.pop() {
            look(&function.definition, &function.names(), &mut functions);
        }
        effects
    }

    fn find_from(&self, name: &str, frame: usize) -> Option<Rc<Function>> {
        self.frames[..=frame].iter().rev().find_map(|frame| frame.functions.get(name)).cloned()
    }
}

/// Whether there is a `( ... ) -> @` in this that gives a function a name.
fn defines(items: &[&Item]) -> bool {
    let is = |index: usize, symbol| items.get(index).is_some_and(|item| item.token == Token::Symbol(symbol));
    (2..items.len()).filter(|&at| is(at, Symbol::Call) && is(at - 1, Symbol::Arrow) && !is(at - 2, Symbol::Arrow)).any(|at| {
        let mut depth = 0;
        let start = (0..at - 1).rev().find(|&index| {
            match items[index].token {
                Token::Close(_) => depth += 1,
                Token::Open(_) => depth -= 1,
                _ => {}
            }
            depth <= 0
        });
        let value: Vec<Item> = items[start.unwrap_or(0)..at - 1].iter().map(|item| (*item).clone()).collect();
        !is_nameless(&value)
    })
}

/// Divides what a frame has left to do into pieces.
fn add_to_do<'a>(frame: &Frame, pieces: &mut Vec<Piece<'a>>, room: &mut usize) {
    // Like `to_do` itself, this is backwards.
    let mut rest = frame.to_do[frame.to_do.len().saturating_sub(4 * LINE_ITEMS)..].to_vec();
    let mut open = Vec::from_iter(matches!(frame.kind, Kind::Context { .. }).then_some(Bracket::Angle));
    while let Some(item) = rest.pop() {
        if *room == 0 {
            return;
        }
        let piece = match &item.token {
            Token::Symbol(Symbol::Call) => Piece::Call,
            Token::Close(bracket) => {
                open.pop();
                Piece::Close(*bracket)
            }
            Token::Semicolon | Token::Symbol(Symbol::Default) if open.last() == Some(&Bracket::Angle) => {
                Piece::Divider(vec![item].into())
            }
            Token::Open(_) | Token::Sealed(_) => {
                let value = match &item.token {
                    Token::Sealed(value) => value.open().to_vec(),
                    _ => take_group(item, &mut rest),
                };
                let is_call = |item: &Item| item.token == Token::Symbol(Symbol::Call);
                let runs = match &value[0].token {
                    Token::Open(Bracket::Angle) => value.iter().any(is_call),
                    _ => rest.last().is_some_and(is_call) && is_program(&value),
                };
                match value[0].token {
                    Token::Open(bracket) if runs => {
                        rest.extend(value.into_iter().skip(1).rev());
                        open.push(bracket);
                        Piece::Open(bracket, None)
                    }
                    _ => Piece::Value(value.into()),
                }
            }
            _ => Piece::Value(vec![item].into()),
        };
        *room = room.saturating_sub(match &piece {
            Piece::Value(value) => length(value),
            _ => 1,
        });
        pieces.push(piece);
    }
}

/// Takes the rest of a bracketed value, or all there is if its end was left out.
fn take_group(first: Item, rest: &mut Vec<Item>) -> Value {
    let (mut value, mut depth) = (vec![first], 1);
    while let Some(item) = rest.pop() {
        match item.token {
            Token::Open(_) => depth += 1,
            Token::Close(_) => depth -= 1,
            _ => {}
        }
        value.push(item);
        if depth == 0 {
            break;
        }
    }
    value
}

/// Whether `@` runs this as a program, and not as a function.
pub(super) fn is_program(value: &[Item]) -> bool {
    !is_nameless(value) && inside(value, Bracket::Round).is_some_and(|list| split_sections(list).len() == 1)
}

impl Piece<'_> {
    fn write(&self) -> String {
        match self {
            Piece::Value(items) | Piece::Divider(items) => write_start(items).0,
            Piece::Call => "@".into(),
            Piece::Open(Bracket::Angle, _) => "<".into(),
            Piece::Open(..) => "(".into(),
            Piece::Close(Bracket::Angle) => ">".into(),
            Piece::Close(_) => ")".into(),
            Piece::Cut => "\u{2026}".into(),
        }
    }
}

/// How much room a value takes. It doesn't matter how far it goes past a whole line.
fn length(items: &[Item]) -> usize {
    unsealed(items).take(LINE_ITEMS).count()
}

/// Writes items, but no more than fit in a line. Also says how many there were.
fn write_start(items: &[Item]) -> (String, usize) {
    let mut start: Vec<Item> = unsealed(items).take(LINE_ITEMS + 1).cloned().collect();
    let length = start.len();
    if length <= LINE_ITEMS {
        return (write(&start), length);
    }
    start.truncate(LINE_ITEMS);
    (write(&start) + " \u{2026}", length)
}

impl Scope {
    fn new(open: usize, frame: usize, running: bool) -> Scope {
        Scope { open, frame, running, has_calls: false, stack: Vec::new(), defined: Vec::new(), before: Effects::default() }
    }
}

struct Walk<'a> {
    machine: &'a Machine,
    pieces: &'a [Piece<'a>],
    parts: Vec<Part>,
    calls: Vec<Ready>,
    scopes: Vec<Scope>, // never empty
    /// What the calls so far may do.
    earlier: Effects,
}

impl<'a> Walk<'a> {
    fn scope(&mut self) -> &mut Scope {
        self.scopes.last_mut().expect("there is always a scope")
    }

    fn step(&mut self, index: usize) {
        match &self.pieces[index] {
            Piece::Value(_) => self.scope().stack.push(Entry::Value(index)),
            Piece::Cut => self.scope().stack = vec![Entry::Cut],
            Piece::Divider(_) => self.scope().stack.clear(),
            Piece::Open(_, frame) => {
                let mut scope = Scope::new(index, frame.unwrap_or(self.scope().frame), frame.is_some());
                scope.before = self.earlier;
                // Nothing outside sees what is defined in here.
                self.earlier.looks_up = false;
                self.scopes.push(scope);
            }
            Piece::Close(bracket) => {
                if self.scopes.len() == 1 {
                    // It was opened in a part that was left out.
                    self.scope().stack = vec![Entry::Cut];
                    return;
                }
                let done = self.scopes.pop().expect("there are two");
                // What is defined in a list or context is gone after it.
                self.earlier.defines = done.before.defines;
                self.earlier.looks_up |= done.before.looks_up;
                self.scope().has_calls |= done.has_calls;
                self.scope().stack.push(match bracket {
                    Bracket::Angle => Entry::Context { open: done.open, close: index, has_calls: done.has_calls },
                    _ => Entry::List { open: done.open, close: index, waits: done.running && done.has_calls },
                });
            }
            Piece::Call => self.call(index),
        }
    }

    fn call(&mut self, at: usize) {
        let id = self.calls.len();
        self.parts[at].call = Some(id);
        self.scope().has_calls = true;
        let (ready, effects, gives) = self.look_at_call(id);
        // A function itself is only looked up. It is the calls in its result that print or
        // define. Built-ins and definitions do that themselves.
        let is_own = self.pieces.iter().zip(&self.parts).any(|(piece, part)| part.call == Some(id) && match piece {
            Piece::Value(value) => match &value[0].token {
                Token::Word(name) => BUILT_INS.contains(&&**name),
                token => *token == Token::Symbol(Symbol::Arrow),
            },
            Piece::Close(_) => true,
            _ => false,
        });
        let ready = match ready {
            _ if id == 0 => Ready::Next,
            Ready::Now if self.earlier.comes_before(if is_own { effects } else { Effects::LOOKS_UP }) => Ready::InTurn,
            ready => ready,
        };
        self.calls.push(ready);
        self.earlier = self.earlier.and(effects);
        if gives {
            // How many values it gives isn't known, so nothing below can be counted on.
            self.scope().stack = vec![Entry::Result(at)];
        }
    }

    /// Finds what a call takes. Also says whether it may give something.
    fn look_at_call(&mut self, id: usize) -> (Ready, Effects, bool) {
        let target = match self.scope().stack.pop() {
            Some(Entry::Value(target)) => target,
            Some(Entry::List { open, close, waits }) => {
                self.parts[close].call = Some(id);
                self.parts[open].taken_by = Some(id);
                self.parts[close].taken_by = Some(id);
                // What is in it was looked at by itself.
                return (if waits { Ready::Later } else { Ready::Now }, Effects::default(), true);
            }
            Some(Entry::Result(call)) => {
                self.parts[call].taken_by = Some(id);
                return (Ready::Later, Effects::ANY, true);
            }
            _ => return (Ready::Later, Effects::ANY, true),
        };
        let value = self.value(target);
        let frame = self.scope().frame;
        match &value[0].token {
            Token::Word(name) => {
                self.parts[target].call = Some(id);
                let size = match &**name {
                    "+" | "-" | "*" => Some(Size::exactly(2)),
                    "!" | "?!" => Some(Size::exactly(1)),
                    _ => self.size_of(name),
                };
                let Some(size) = size else { return (Ready::Later, Effects::ANY, true) };
                let (ready, taken) = self.take(size, id);
                if BUILT_INS.contains(&&**name) {
                    let prints = matches!(&**name, "!" | "?!");
                    let only_prints = prints && taken.iter().any(|&taken| inside(self.value(taken), Bracket::Round).is_some());
                    return (ready, Effects { prints, ..Effects::default() }, !only_prints);
                }
                (ready, self.effects_of_call(value, &taken, frame), true)
            }
            Token::Symbol(Symbol::Arrow) => {
                self.parts[target].call = Some(id);
                let second = match self.scopes.last().and_then(|scope| scope.stack.last()) {
                    Some(&Entry::Value(second)) if is_arrow(self.value(second)) => Some(second),
                    _ => None,
                };
                if let Some(second) = second {
                    // `-> -> @` takes a word apart, or puts one together.
                    self.scope().stack.pop();
                    self.parts[second].call = Some(id);
                    return (self.take(Size::exactly(1), id).0, Effects::default(), true);
                }
                let (ready, taken) = self.take(Size::exactly(1), id);
                let Some(definition) = taken.first().map(|&taken| self.value(taken)) else {
                    return (ready, Effects::ANY, true);
                };
                let sized = inside(definition, Bracket::Round).and_then(definition_size);
                let is_named = sized.as_ref().is_some_and(|(name, _)| &**name != NO_NAME);
                if let Some(sized) = sized.filter(|_| is_named) {
                    self.scope().defined.push(sized);
                }
                // A name for a type is looked up, and the function may be used from here on.
                (ready, Effects { defines: is_named, looks_up: true, prints: false }, !is_named)
            }
            Token::Symbol(Symbol::TwoWay) => {
                self.parts[target].call = Some(id);
                let Some(&Entry::Value(function)) = self.scope().stack.last() else { return (Ready::Later, Effects::ANY, true) };
                self.scope().stack.pop();
                if self.value(function).len() == 1 {
                    self.parts[function].call = Some(id);
                } else {
                    self.parts[function].taken_by = Some(id);
                }
                let (ready, taken) = self.take(Size::exactly(1), id);
                (ready, self.effects_of_call(self.value(function), &taken, frame), true)
            }
            Token::Open(Bracket::Round) => {
                let sized = inside(value, Bracket::Round).filter(|_| is_nameless(value)).and_then(definition_size);
                let Some((_, size)) = sized else { return (Ready::Later, Effects::ANY, true) };
                self.parts[target].taken_by = Some(id);
                let (ready, taken) = self.take(size, id);
                (ready, self.effects_of_call(value, &taken, frame), true)
            }
            _ => (Ready::Later, Effects::ANY, true), // an error, once it gets here
        }
    }

    /// Takes the inputs of a call: as many as there are, up to the most it can take.
    fn take(&mut self, size: Size, id: usize) -> (Ready, Vec<usize>) {
        let mut taken = Vec::new();
        let context = match self.scopes.last().and_then(|scope| scope.stack.last()) {
            Some(Entry::Context { .. }) => true,
            Some(&Entry::Value(value)) => is_context(self.value(value)),
            _ => false,
        };
        let most = size.most.map_or(usize::MAX, |most| most + usize::from(context));
        while taken.len() < most {
            match self.scope().stack.pop() {
                Some(Entry::Value(value)) => {
                    self.parts[value].taken_by = Some(id);
                    taken.push(value);
                }
                Some(Entry::Context { open, close, has_calls }) => {
                    self.parts[open].taken_by = Some(id);
                    self.parts[close].taken_by = Some(id);
                    if has_calls {
                        return (Ready::Later, taken);
                    }
                    taken.push(open);
                }
                Some(Entry::Result(call)) => {
                    self.parts[call].taken_by = Some(id);
                    return (Ready::Later, taken);
                }
                Some(Entry::List { .. } | Entry::Cut) => {
                    self.scope().stack.push(Entry::Cut);
                    return (Ready::Later, taken);
                }
                None => break,
            }
        }
        // With too few it is an error, and that has to wait for its turn.
        let enough = taken.len() >= size.least + usize::from(context);
        (if enough { Ready::Now } else { Ready::Later }, taken)
    }

    /// The items of a value. Other pieces have none.
    fn value(&self, index: usize) -> &'a [Item] {
        match &self.pieces[index] {
            Piece::Value(value) => value,
            _ => &[],
        }
    }

    /// How many inputs a function takes, be it defined already or by a call in this line.
    fn size_of(&self, name: &str) -> Option<Size> {
        let coming = self.scopes.iter().rev().flat_map(|scope| scope.defined.iter().rev());
        let coming = coming.into_iter().find(|(defined, _)| &**defined == name).map(|(_, size)| *size);
        let frame = self.scopes.last().expect("there is always a scope").frame;
        coming.or_else(|| self.machine.find_from(name, frame).map(|function| function.size()))
    }

    /// A function can also call what it is given, so that counts too.
    fn effects_of_call(&self, function: &[Item], taken: &[usize], frame: usize) -> Effects {
        taken.iter().map(|&taken| self.value(taken)).chain([function])
            .fold(Effects::default(), |effects, items| effects.and(self.machine.effects(items, frame)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::reader::read;

    const FUNCTIONS: &str = "
        ( n fib @ ; 0 -> 0 ; 1 -> 1 ; . -> n 1 - @ fib @ n 2 - @ fib @ + @ ) -> @
        ( a dup @ -> a a ) -> @  ( a b swap @ -> b a ) -> @  ( a drop @ ) -> @
        ( n=.. all @ -> (n) ) -> @  ( a b=. one-or-two @ -> (a b) ) -> @
        ( n <k := 10> add @ -> n k + @ ) -> @  ( x f twice @ -> x f @ f @ ) -> @
        ( a show @ -> (a) ! @ a ) -> @  ( a make @ -> ( b g @ -> a b + @ ) -> @ ) -> @";

    fn session() -> Session {
        let mut session = Session::default();
        session.run(read(FUNCTIONS).unwrap(), &mut std::io::empty(), &mut std::io::sink()).unwrap();
        session
    }

    fn settle(machine: &mut Machine) -> Result<(), Error> {
        while !machine.is_settled() {
            machine.run(1)?;
        }
        Ok(())
    }

    /// Each call in the first line of a program: its name, whether it can run, and what
    /// it takes.
    fn calls(code: &str) -> Vec<String> {
        let mut machine = session().start(read(code).unwrap());
        settle(&mut machine).unwrap();
        let line = machine.line();
        line.calls.iter().enumerate().map(|(id, ready)| {
            let join = |is: &dyn Fn(&Part) -> bool| -> String {
                line.parts.iter().filter(|part| is(part)).map(|part| part.text.as_str()).collect::<Vec<_>>().join(" ")
            };
            format!("{} {ready:?}: {}", join(&|part| part.call == Some(id)), join(&|part| part.taken_by == Some(id)))
                .trim_end().to_string()
        }).collect()
    }

    #[test]
    fn what_calls_take_and_wait_for() {
        assert_eq!(calls("5 1 - @ fib @ 5 2 - @ fib @ + @"), [
            "- @ Next: 5 1", "fib @ Later: @", "- @ Now: 5 2", "fib @ Later: @", "+ @ Later: @",
        ]);
        // One value is there, and the other is not.
        assert_eq!(calls("1 2 + @ 3 * @"), ["+ @ Next: 1 2", "* @ Later: @ 3"]);
        // The function itself can be what is missing.
        assert_eq!(calls("1 2 + @ @"), ["+ @ Next: 1 2", "@ Later: @"]);
        // `..` takes everything there is, and `=.` one more if it can.
        assert_eq!(calls("1 2 3 all @ 4 all @"), ["all @ Next: 1 2 3", "all @ Later: @ 4"]);
        assert_eq!(calls("1 1 + @ 2 3 one-or-two @ 4 one-or-two @"), [
            "+ @ Next: 1 1", "one-or-two @ Now: 2 3", "one-or-two @ Later: @ 4",
        ]);
        assert_eq!(calls("hello -> -> @ hi -> -> @"), ["-> -> @ Next: hello", "-> -> @ Now: hi"]);
        assert_eq!(calls("1 2 + @ 5 ( n \\ @ -> n ) @"), ["+ @ Next: 1 2", "@ Now: 5 ( n \\ @ -> n )"]);
        // Too few values is an error, which has to wait.
        assert_eq!(calls("1 2 + @ nobody @")[1], "nobody @ Later:");
    }

    #[test]
    fn calls_in_lists_and_contexts() {
        // In a list that is a value, nothing is a call.
        assert_eq!(calls("1 1 + @ (2 2 + @) drop @"), ["+ @ Next: 1 1", "drop @ Now: ( 2 2 + @ )"]);
        // One that is run has its own stack. Only its brackets are marked.
        assert_eq!(calls("1 1 + @ (2 3 * @ 4 + @) @"), [
            "+ @ Next: 1 1", "* @ Now: 2 3", "+ @ Later: @ 4", ") @ Now: ( )",
        ]);
        // Once it has started, its end waits for the calls in it.
        assert_eq!(calls("(2 3 * @ 4 5 + @) @"), ["* @ Next: 2 3", "+ @ Now: 4 5", ") @ Later: ( )"]);
        assert_eq!(calls("((1 2 + @) @ 7) @")[1..], [") @ Later: ( )", ") @ Later: ( )"]);
        // Nothing in a context can take a value from outside either.
        assert_eq!(calls("1 1 + @ 4 <2 3 + @> add @ 4 <5> add @"), [
            "+ @ Next: 1 1", "+ @ Now: 2 3", "add @ Later: < >", "add @ Now: 4 < 5 >",
        ]);
    }

    #[test]
    fn calls_that_have_to_keep_their_order() {
        assert_eq!(calls("{a} ! @ {b} ! @ 1 2 + @"), ["! @ Next: {a}", "! @ InTurn: {b}", "+ @ Now: 1 2"]);
        // `show` doesn't print by itself. It gives `(1) ! @`, and that is another call.
        assert_eq!(calls("{a} ! @ 1 show @"), ["! @ Next: {a}", "show @ Now: 1"]);
        // So what comes after it has to let that go first, also if it is only given `show`.
        assert_eq!(calls("1 show @ {b} ! @"), ["show @ Next: 1", "! @ InTurn: {b}"]);
        assert_eq!(calls("1 show twice @ {b} ! @"), ["twice @ Next: 1 show", "! @ InTurn: {b}"]);
        assert_eq!(calls("1 dup twice @ {b} ! @"), ["twice @ Next: 1 dup", "! @ Now: {b}"]);
        // Its definition is yet to come, but what it takes is known already.
        assert_eq!(calls("( a b f @ -> a ) -> @ 1 2 f @ 3 4 + @"), ["-> @ Next: ( a b f @ -> a )", "f @ InTurn: 1 2", "+ @ Now: 3 4"]);
        // `make` defines something, so what comes after it can't look anything up yet.
        assert_eq!(calls("1 make @ 2 dup @"), ["make @ Next: 1", "dup @ InTurn: 2"]);
        // A list can start, even if something in it has to wait.
        assert_eq!(calls("{a} ! @ ({b} ! @ 1 2 + @) @")[1..], ["! @ InTurn: {b}", "+ @ Now: 1 2", ") @ Now: ( )"]);
        // What is defined in a list is gone after it.
        assert_eq!(calls("1 1 + @ (1 make @) @ 2 dup @")[3], "dup @ Now: 2");
    }

    /// What `Now` promises: making such a call first, and putting what it gives in its
    /// place, changes nothing about how the program ends or what it prints. What it gives
    /// can have more calls in it. Those are not made yet, because they are calls of their own.
    #[test]
    fn running_a_call_early_changes_nothing() {
        let pieces = [
            "1", "2", "3", "4", "+ @", "* @", "- @", "dup @", "swap @", "drop @", "all @", "fib @", "one-or-two @", "add @",
            "<1 2 + @> add @", "<7> add @", "show @", "{a} ! @", "{b} ! @", "dup twice @", "show twice @", "(", "(", ") @", ") @", ")",
            "( n \\ @ -> n n * @ ) @", "-> -> @", "+ @ @", "( a f @ -> a 1 + @ ) -> @", "( a b f @ -> a b * @ ) -> @", "f @",
            "make @", "g @", "( n \\ @ -> n f @ ) twice @", "f twice @",
        ];
        let run = |session: &mut Session, code: &str| -> Result<String, Error> {
            let mut printed = Vec::new();
            let mut machine = session.start(read(code)?);
            for _ in 0..3_000 {
                let progress = machine.run(1)?;
                printed.extend(machine.take_printed().into_bytes());
                if let Progress::Done = progress {
                    session.finish(machine);
                    return Ok(String::from_utf8(printed).unwrap());
                }
            }
            fail(Position { line: 1, column: 1 }, "it takes too long")
        };
        let mut random: u32 = 7;
        let (mut checked, mut lists, mut defining) = (0, 0, 0);
        for _ in 0..15_000 {
            let mut code = String::from("1 2 3 ");
            for _ in 0..12 {
                random ^= random << 13;
                random ^= random >> 17;
                random ^= random << 5;
                code += pieces[random as usize % pieces.len()];
                code.push(' ');
            }
            let mut whole = session();
            let Ok(all_printed) = run(&mut whole, &code) else { continue };
            let result = write(&whole.stack.concat());

            let mut machine = session().start(read(&code).unwrap());
            let (mut printed, mut seen) = (String::new(), None);
            loop {
                if machine.is_settled() && seen != Some(machine.changes()) && machine.frames.len() == 1 {
                    seen = Some(machine.changes());
                    let line = machine.line();
                    for id in (0..line.calls.len()).filter(|&id| line.calls[id] == Ready::Now) {
                        let is_its = |part: &Part| part.call == Some(id) || part.taken_by == Some(id);
                        let last = line.parts.iter().rposition(|part| part.call == Some(id)).unwrap();
                        // A call that prints can be between the others. What is in the
                        // brackets of a list that it runs belongs to it.
                        let mut inside = false;
                        let (mut call, mut before) = (Vec::new(), Vec::new());
                        for part in &line.parts[..=last] {
                            let own = is_its(part);
                            inside |= own && matches!(part.text.as_str(), "(" | "<");
                            if own || inside { &mut call } else { &mut before }.push(part.text.as_str());
                            inside &= !(own && matches!(part.text.as_str(), ")" | ">"));
                        }
                        let call = call.join(" ");
                        let after = line.parts[last + 1..].iter().map(|part| part.text.as_str()).collect::<Vec<_>>().join(" ");

                        let mut other = Session { stack: Vec::new(), functions: machine.scopes().next().unwrap().clone() };
                        if call.ends_with(") @") && line.parts[last - 1].call == Some(id) {
                            lists += 1; // starting a list changes nothing yet
                            continue;
                        }
                        let mut one = other.start(read(&call).unwrap());
                        while one.changes() == 0 {
                            one.run(1).unwrap_or_else(|error| panic!("{code}\n{}\n{call}: {error}", line.text()));
                        }
                        let early = one.take_printed();
                        // Values are moved to the stack, so that the line is complete.
                        let given = match settle(&mut one) {
                            Ok(()) => one.line().parts.iter().map(|part| part.text.as_str()).collect::<Vec<_>>().join(" "),
                            Err(error) => panic!("{code}\n{call}: {error}"),
                        };
                        other.functions = one.frames[0].functions.clone();
                        // A function that is defined in a list is only known there, which
                        // putting the results back in as text can't show.
                        let depth = before.iter().filter(|text| **text == "(").count() - before.iter().filter(|text| **text == ")").count();
                        let old = machine.scopes().next().unwrap();
                        if depth > 0 && other.functions.iter().any(|(name, new)| !old.get(name).is_some_and(|old| Rc::ptr_eq(old, new))) {
                            continue;
                        }
                        let rest = format!("{} {given} {after}", before.join(" "));
                        let late = run(&mut other, &rest).unwrap_or_else(|error| panic!("{code}\n{}\n{call}: {error}", line.text()));
                        assert_eq!(
                            (write(&other.stack.concat()), format!("{printed}{early}{late}")), (result.clone(), all_printed.clone()),
                            "{code}\n{}\n{call}", line.text(),
                        );
                        checked += 1;
                        defining += usize::from(call.contains("-> @"));
                    }
                }
                let progress = machine.run(1).unwrap();
                printed += &machine.take_printed();
                if let Progress::Done = progress {
                    break;
                }
            }
        }
        assert!(
            checked > 3_000 && lists > 50 && defining > 100,
            "only {checked} calls, {lists} lists and {defining} definitions",
        );
    }
}

//! The evaluator: runs a program that has been read.
//!
//! Everything in a program is inert until `@`. Values are moved to the stack
//! one at a time, and each `@` acts on whatever is on top:
//!
//!     ( ... ) -> @    define a function
//!     name @          call a function
//!     (5) name <-> @  find every row of inputs for which it gives 5
//!     ( n \ @ -> n n * @ ) @    call a function that has no name
//!     ( ... ) @       run the list by itself, leaving a list of its results
//!     42 -> -> @      take a word apart into its letters, giving `{42}`
//!     {42} -> -> @    join letters into a word, giving `42`
//!     {hi} ! @        print
//!     line ! @        read a line of input
//!     {oh no} ?! @    stop with an error
//!
//! Context slots are the one thing that runs without an `@` of its own:
//! `<2 3 + @>` becomes `<5>` before it reaches the stack.

use crate::back::go_back;
use crate::function::{
    find_types, is_context, is_nameless, name_in, parse_function, place_slots, Function, Value, NO_NAME,
};
use crate::integer::Integer;
use crate::pattern::Size;
use crate::reader::{fail, inside, split_sections, split_values, text_items, unsealed, write, write_plainly, Bracket, Error, Item, Position, Symbol, Token};
use crate::types::{key_of, Types};
use std::collections::HashMap;
use std::io::{BufRead, Write};
use std::rc::Rc;

/// What stays between one program and the next: the stack, and the functions.
/// The REPL runs each line as a program in the same session.
#[derive(Default)]
pub struct Session {
    pub stack: Vec<Value>,
    pub functions: Functions,
}

pub type Functions = HashMap<Rc<str>, Rc<Function>>;

impl Session {
    /// Runs a program, which can read from `input` and print to `output`. If it
    /// fails, the session stays as it was, though what was printed can't be
    /// taken back.
    pub fn run(&mut self, program: Vec<Item>, input: &mut dyn BufRead, output: &mut dyn Write) -> Result<(), Error> {
        let mut machine = self.start(program);
        loop {
            let progress = machine.run(1_000);
            // What was printed comes first, even if the program then failed.
            output.write_all(machine.take_printed().as_bytes())
                .or_else(|problem| fail(machine.last_used, format!("could not print: {problem}")))?;
            match progress? {
                Progress::More => {}
                Progress::WantsLine => {
                    let mut line = String::new();
                    // What has been printed so far may be the question being answered.
                    match output.flush().and_then(|()| input.read_line(&mut line)) {
                        Ok(0) => machine.give_line(None),
                        Ok(_) => machine.give_line(Some(line.trim_end_matches(['\r', '\n']))),
                        Err(problem) => return fail(machine.last_used, format!("could not read a line: {problem}")),
                    }
                }
                Progress::Done => {
                    self.finish(machine);
                    return Ok(());
                }
            }
        }
    }

    /// Gets a program ready to run. Nothing in the session changes until `finish`.
    pub fn start(&self, program: Vec<Item>) -> Machine {
        Machine::new(program, self.stack.clone(), self.functions.clone())
    }

    /// Takes over what a machine that is done has left.
    pub fn finish(&mut self, mut machine: Machine) {
        let last = machine.frames.pop().expect("there is always a frame");
        (self.stack, self.functions) = (last.stack, last.functions);
    }

    /// The names of the functions that have been defined, in order.
    pub fn names(&self) -> Vec<&str> {
        let mut names: Vec<&str> = self.functions.keys().map(|name| &**name).collect();
        names.sort();
        names
    }
}

// ---------------------------------------------------------------------------
// Built-in functions
// ---------------------------------------------------------------------------

/// The names of the functions that are built in. A program can't define these.
pub const BUILT_INS: [&str; 5] = ["+", "-", "*", "!", "?!"];

/// Runs `+`, `-` or `*`. `None` means the name is none of these.
fn calculate(name: &str, stack: &mut Vec<Value>, at: Position) -> Option<Result<Value, Error>> {
    if !["+", "-", "*"].contains(&name) {
        return None;
    }
    Some(take_inputs(name, Size::exactly(2), stack, at).and_then(|inputs| {
        let mut numbers = Vec::new();
        for input in &inputs {
            match input.as_slice() {
                [Item { token: Token::Word(word), .. }] => match Integer::parse(word) {
                    Some(number) => numbers.push(number),
                    None => return fail(at, format!("`{name}` works on integers, but `{word}` is not one")),
                },
                _ => return fail(at, format!("`{name}` works on integers, but this is `{}`", write(input))),
            }
        }
        let (a, b) = (&numbers[0], &numbers[1]);
        let answer = match name {
            "+" => a.add(b).to_string(),
            "-" => a.subtract(b).to_string(),
            _ => a.multiply(b).to_string(),
        };
        Ok(vec![Item::new(Token::Word(answer.into()), at)])
    }))
}

/// Takes a word apart into its letters. A list of letters is what text is, so
/// the result is text.
fn rip(value: &[Item]) -> Result<Value, Error> {
    let at = value[0].at;
    match &value[0].token {
        Token::Word(word) => Ok(text_items(word, at)),
        _ => fail(at, format!("`-> -> @` needs a word or a list of words, but this is `{}`", write(value))),
    }
}

/// Joins a list of words into one word. An empty list stays as it is, because
/// there is no such thing as a word without letters.
fn stitch(list: &[Item]) -> Result<Value, Error> {
    let at = list[0].at;
    let inner = inside(list, Bracket::Round).expect("the caller checked");
    let mut joined = String::new();
    for item in inner {
        match &item.token {
            Token::Word(word) => joined.push_str(word),
            _ => return fail(at, format!("`-> -> @` can only join words, but this is `{}`", write(list))),
        }
    }
    if joined.is_empty() {
        return Ok(list.to_vec());
    }
    Ok(vec![Item::new(Token::Word(joined.into()), at)])
}

/// Takes the inputs of a call off the stack: as many as there are, up to the
/// most that the function can take.
fn take_inputs(name: &str, wanted: Size, stack: &mut Vec<Value>, at: Position) -> Result<Vec<Value>, Error> {
    if stack.len() < wanted.least {
        let inputs = if wanted.least == 1 && wanted.most == Some(1) { "input" } else { "inputs" };
        return fail(at, format!("`{name}` needs {wanted} {inputs}, but only {} are here", stack.len()));
    }
    let count = wanted.most.map_or(stack.len(), |most| most.min(stack.len()));
    let inputs = stack.split_off(stack.len() - count);
    match inputs.iter().find(|input| is_context(input) || input[0].token == Token::Semicolon) {
        Some(input) if is_context(input) => {
            fail(input[0].at, "a context goes right before the name of the function it is for")
        }
        Some(divider) => fail(divider[0].at, format!("`{name}` got a `;`, which is not a value")),
        None => Ok(inputs),
    }
}

// ---------------------------------------------------------------------------
// The machine
// ---------------------------------------------------------------------------

/// Programs being run inside programs, deeper than this, are an error. The
/// machine could go on, but this is nearly always a loop that never ends.
const MAX_FRAMES: usize = 10_000;

/// One program being run. A list or a context starts another on top of it.
struct Frame {
    kind: Kind,
    to_do: Vec<Item>, // backwards, so the next item is the last one
    stack: Vec<Value>,
    functions: Functions,
    at: Position,
    hidden: bool, // it is looking up a type, which a `Line` doesn't show
}

enum Kind {
    Program,
    /// `( ... ) @`
    List,
    /// `< ... ; ... >`, with the sections that are already done. `labeled` is
    /// whether the current one started with a slot's name, as in `<acc := 1>`.
    Context { done: Vec<Item>, labeled: bool },
    /// The name of a type, being run. A definition is waiting for it.
    Type(Item, Waiting),
}

/// A definition whose types are being looked up.
struct Waiting {
    definition: Value, // with its brackets
    then: Then,
    types: Types,         // the ones found so far
    needed: Vec<Vec<Item>>, // the source of the ones still to look at
}

/// What to do with a function once it has been read and checked.
#[derive(Clone, Copy)]
enum Then {
    Define,
    /// It has no name. Leave it on the stack.
    Keep,
    /// It has no name. Call it.
    Call,
    /// It has no name. Run it backwards.
    GoBack,
}

/// A program being run. It does nothing by itself: whoever owns it lets it take a
/// number of steps, shows what it printed, and gives it a line when it wants one.
/// So it can be stopped at any moment, and it never has to wait for anything.
pub struct Machine {
    frames: Vec<Frame>, // never empty while running
    printed: String,
    wants_line: bool,
    last_used: Position, // where the last `! @` is
    changes: usize,
}

pub enum Progress {
    More,
    WantsLine,
    Done,
}

impl Machine {
    /// Takes at most this many steps.
    pub fn run(&mut self, steps: usize) -> Result<Progress, Error> {
        for _ in 0..steps {
            if self.wants_line {
                return Ok(Progress::WantsLine);
            }
            if self.step()? {
                return Ok(Progress::Done);
            }
        }
        Ok(Progress::More)
    }

    /// What was printed since the last time.
    pub fn take_printed(&mut self) -> String {
        std::mem::take(&mut self.printed)
    }

    pub fn wants_line(&self) -> bool {
        self.wants_line
    }

    /// Answers `line ! @`. `None` means that there are no more lines.
    pub fn give_line(&mut self, line: Option<&str>) {
        if !std::mem::take(&mut self.wants_line) {
            return; // it didn't ask
        }
        let at = self.last_used;
        self.top().stack.push(match line {
            Some(line) => text_items(line, at),
            None => vec![Item::new(Token::Word("end".into()), at)],
        });
        self.changed();
    }

    fn new(program: Vec<Item>, stack: Vec<Value>, functions: Functions) -> Machine {
        let start = Position { line: 1, column: 1 };
        let mut machine = Machine { frames: Vec::new(), printed: String::new(), wants_line: false, last_used: start, changes: 0 };
        machine.push_frame(Kind::Program, program, start);
        let frame = machine.top();
        (frame.stack, frame.functions) = (stack, functions);
        machine
    }

    fn push_frame(&mut self, kind: Kind, mut program: Vec<Item>, at: Position) {
        program.reverse();
        let hidden = matches!(kind, Kind::Type(..)) || self.frames.last().is_some_and(|below| below.hidden);
        self.frames.push(Frame { kind, to_do: program, stack: Vec::new(), functions: HashMap::new(), at, hidden });
    }

    fn start_inner(&mut self, kind: Kind, program: Vec<Item>, at: Position) -> Result<(), Error> {
        if self.frames.len() == MAX_FRAMES {
            return fail(at, format!("programs run inside each other more than {MAX_FRAMES} deep"));
        }
        self.push_frame(kind, program, at);
        Ok(())
    }

    fn top(&mut self) -> &mut Frame {
        self.frames.last_mut().expect("there is always a frame")
    }

    /// Handles one item. Returns whether the whole program is done.
    fn step(&mut self) -> Result<bool, Error> {
        let Some(item) = self.top().to_do.pop() else {
            if self.frames.len() == 1 {
                return Ok(true);
            }
            self.finish_frame()?;
            return Ok(false);
        };
        match item.token {
            Token::Symbol(Symbol::Call) => {
                let depth = self.frames.len();
                self.call(item.at)?;
                if self.frames.len() == depth && !self.wants_line {
                    self.changed();
                }
            }
            // Anywhere else it is only passed on, as when `(r)` puts a list back
            // together that has a `;` in it.
            Token::Semicolon if matches!(self.top().kind, Kind::Context { .. }) => {
                self.top().finish_section()?;
                self.top().add_divider(item);
            }
            Token::Open(Bracket::Angle) => {
                let context = self.top().take_brackets(item);
                let inner = inside(&context, Bracket::Angle).expect("a context").to_vec();
                self.start_inner(Kind::Context { done: Vec::new(), labeled: false }, inner, context[0].at)?;
            }
            Token::Open(_) => {
                let value = self.top().take_brackets(item);
                self.top().stack.push(value);
            }
            Token::Sealed(value) => self.top().stack.push(value.open().to_vec()),
            Token::Symbol(Symbol::Default) if self.top().take_label(&item) => {}
            _ => self.top().stack.push(vec![item]),
        }
        Ok(false)
    }

    /// Hands what a finished program left to the one below.
    fn finish_frame(&mut self) -> Result<(), Error> {
        if matches!(self.top().kind, Kind::Context { .. }) {
            self.top().finish_section()?;
        }
        let frame = self.frames.pop().expect("there is always a frame");
        let (bracket, items) = match frame.kind {
            Kind::Program => unreachable!("nothing is below the whole program"),
            Kind::List => (Bracket::Round, frame.stack.concat()),
            Kind::Context { done, .. } => (Bracket::Angle, done),
            Kind::Type(name, waiting) => {
                let depth = self.frames.len();
                self.finish_type(&name, frame.stack.concat(), waiting)?;
                if self.frames.len() == depth {
                    self.changed(); // it was the last type, so the definition is done
                }
                return Ok(());
            }
        };

        let mut value = vec![Item::new(Token::Open(bracket), frame.at)];
        value.extend(items);
        value.push(Item::new(Token::Close(bracket), frame.at));
        self.top().stack.push(value);
        if bracket == Bracket::Round {
            self.changed(); // the `@` after the list is gone
        }
        Ok(())
    }

    /// Acts on `@`.
    fn call(&mut self, at: Position) -> Result<(), Error> {
        let Some(target) = self.top().stack.pop() else {
            return fail(at, "there is nothing here for `@` to call");
        };
        let target_at = target[0].at;
        if is_nameless(&target) {
            return self.start_definition(target, Then::Call);
        }
        if let Some(list) = inside(&target, Bracket::Round) {
            if split_sections(list).len() > 1 {
                return fail(target_at, "a definition needs `->` before its `@`");
            }
            return self.start_inner(Kind::List, list.to_vec(), target_at);
        }
        match &target[0].token {
            Token::Symbol(Symbol::Arrow) => self.define(target_at),
            Token::Symbol(Symbol::TwoWay) => self.call_backwards(target_at),
            Token::Word(name) => self.call_word(name, target_at),
            Token::Symbol(Symbol::Recurse) => fail(target_at, concat!(
                "`\\ @` calls the function that it is in, but this isn't in one. ",
                "If it is meant to be a function that gives nothing back, write `( ... \\ @ -> )`",
            )),
            _ => fail(target_at, "`@` cannot call this"),
        }
    }

    /// Acts on `-> -> @`. The arrows are already off the stack.
    fn rip_or_stitch(&mut self, at: Position) -> Result<(), Error> {
        let target = self.top().stack.pop().unwrap_or_default();
        if target.is_empty() {
            return fail(at, "`-> -> @` needs a word or a list of words before it");
        }
        if is_arrow(&target) {
            return fail(at, "more than two arrows have no meaning yet; to print, use `! @`");
        }
        let result = if inside(&target, Bracket::Round).is_some() { stitch(&target)? } else { rip(&target)? };
        self.top().stack.push(result);
        Ok(())
    }

    /// Acts on `! @`. A list is printed. A word says what to read, and `line`
    /// is the only thing there is to read so far. If these were not different
    /// kinds of value, printing empty text would wait for someone to type.
    fn print_or_read(&mut self, at: Position) -> Result<(), Error> {
        let value = take_inputs("!", Size::exactly(1), &mut self.top().stack, at)?.concat();
        self.last_used = at;
        if inside(&value, Bracket::Round).is_some() {
            self.printed.push_str(&write_plainly(&value));
            return Ok(());
        }
        if !matches!(&value[0].token, Token::Word(word) if &**word == "line") {
            let shown = write(&value);
            return fail(at, format!("`!` prints a list, or reads a `line`; to print this, use `({shown}) ! @`"));
        }
        self.wants_line = true;
        Ok(())
    }

    fn define(&mut self, at: Position) -> Result<(), Error> {
        let value = self.top().stack.pop().unwrap_or_default();
        if is_arrow(&value) {
            return self.rip_or_stitch(at);
        }
        if inside(&value, Bracket::Round).is_none() {
            return fail(at, "`-> @` needs a definition in `( )` before it");
        }
        let then = if is_nameless(&value) { Then::Keep } else { Then::Define };
        self.start_definition(value, then)
    }

    fn start_definition(&mut self, definition: Value, then: Then) -> Result<(), Error> {
        let inner = inside(&definition, Bracket::Round).expect("the callers checked");
        let needed = find_types(inner).into_iter().map(<[Item]>::to_vec).collect();
        self.look_up_types(Waiting { definition, then, types: Types::default(), needed })
    }

    /// Goes through the types a definition needs. One that is given by name
    /// has to be run, so then the definition waits in a frame. When none are
    /// left, the function is ready.
    fn look_up_types(&mut self, mut waiting: Waiting) -> Result<(), Error> {
        let at = waiting.definition[0].at;
        while let Some(source) = waiting.needed.pop() {
            let Some(key) = key_of(&source) else {
                return fail(at, "expected a type after each `:`, such as `[0 1 2]` or the name of one");
            };
            if waiting.types.is_known(&key) {
                continue;
            }
            if inside(&source, Bracket::Square).is_some() {
                let more = waiting.types.add(key, &source)?;
                waiting.needed.extend(more);
                continue;
            }
            let name = source[0].clone();
            let call = Item::new(Token::Symbol(Symbol::Call), name.at);
            return self.start_inner(Kind::Type(name.clone(), waiting), vec![name.clone(), call], name.at);
        }

        let inner = inside(&waiting.definition, Bracket::Round).expect("the callers checked");
        let (name, function) = parse_function(inner, waiting.types, at)?;
        match waiting.then {
            Then::Call => return self.call_function(&function, NO_NAME, &waiting.definition, at),
            Then::GoBack => return self.go_back(Rc::new(function), NO_NAME, at),
            Then::Keep => self.top().stack.push(waiting.definition),
            Then::Define if &*name == NO_NAME => {
                return fail(at, "a function without a name needs a `->`, even if it gives nothing back");
            }
            Then::Define if BUILT_INS.contains(&&*name) => {
                return fail(at, format!("`{name}` is built in, so it cannot be defined again"));
            }
            Then::Define => {
                self.top().functions.insert(name, Rc::new(function));
            }
        }
        Ok(())
    }

    /// Records what the name of a type gave, and goes on with the definition.
    fn finish_type(&mut self, name: &Item, result: Vec<Item>, mut waiting: Waiting) -> Result<(), Error> {
        let source = std::slice::from_ref(name);
        if split_values(&result).len() != 1 || inside(&result, Bracket::Square).is_none() {
            return fail(name.at, format!(
                "`{}` is not a type; it gave `{}`, not a sum type", write(source), write(&result)
            ));
        }
        if let Some(same) = result.iter().find(|item| item.token == Token::Symbol(Symbol::Same)) {
            return fail(same.at, "`#` only works in a pattern, where names have values");
        }
        // A type can mention itself. It is in the table by the time its holes
        // are looked at, so it isn't run again.
        let more = waiting.types.add(key_of(source).expect("it was a name"), &result)?;
        waiting.needed.extend(more);
        self.look_up_types(waiting)
    }

    /// Acts on `<-> @`. The `<->` is already off the stack.
    fn call_backwards(&mut self, at: Position) -> Result<(), Error> {
        let target = self.top().stack.pop().unwrap_or_default();
        if is_nameless(&target) {
            return self.start_definition(target, Then::GoBack);
        }
        let Some(name) = name_in(&target) else {
            return fail(at, "`<-> @` needs a function before it");
        };
        match self.find(&name) {
            Some(function) => self.go_back(function, &name, at),
            None if BUILT_INS.contains(&&*name) => fail(at, format!("`{name}` cannot go back by itself")),
            None => fail(at, format!("there is no function called `{name}`")),
        }
    }

    /// Takes a list of what a function gave, and leaves a list with every row of
    /// inputs that gives it.
    fn go_back(&mut self, function: Rc<Function>, name: &str, at: Position) -> Result<(), Error> {
        let given = take_inputs(name, Size::exactly(1), &mut self.top().stack, at)?.concat();
        let Some(outputs) = inside(&given, Bracket::Round) else {
            return fail(at, format!("to go back through `{name}`, give it a list of its results, as in `(5) {name} <-> @`"));
        };
        let outputs = split_values(outputs).into_iter().map(<[Item]>::to_vec).collect();
        let answers = go_back(function, name, outputs, at, |name| self.find(name))?;

        let list = |items: Vec<Item>| {
            let mut value = vec![Item::new(Token::Open(Bracket::Round), at)];
            value.extend(items);
            value.push(Item::new(Token::Close(Bracket::Round), at));
            value
        };
        let answers = answers.into_iter().flat_map(|inputs| list(inputs.concat())).collect();
        self.top().stack.push(list(answers));
        Ok(())
    }

    /// Finds a function. An inner program can see those of the ones around it.
    fn find(&self, name: &str) -> Option<Rc<Function>> {
        self.frames.iter().rev().find_map(|frame| frame.functions.get(name)).cloned()
    }

    fn call_word(&mut self, name: &Rc<str>, at: Position) -> Result<(), Error> {
        if let Some(function) = self.find(name) {
            let itself = [Item::new(Token::Word(name.clone()), at)];
            return self.call_function(&function, name, &itself, at);
        }
        match &**name {
            "!" => self.print_or_read(at),
            "?!" => {
                let value = take_inputs(name, Size::exactly(1), &mut self.top().stack, at)?.concat();
                fail(at, write_plainly(&value))
            }
            _ => match calculate(name, &mut self.top().stack, at) {
                None => fail(at, format!("there is no function called `{name}`")),
                Some(answer) => {
                    self.top().stack.push(answer?);
                    Ok(())
                }
            },
        }
    }

    /// Calls a function. `itself` is how it can be called again: by its name, or
    /// if it has none, by its whole definition.
    fn call_function(&mut self, function: &Function, name: &str, itself: &[Item], at: Position) -> Result<(), Error> {
        let frame = self.top();
        let filled = match frame.stack.pop_if(|value| is_context(value)) {
            Some(context) => place_slots(&function.slots, &context)?.into_iter()
                .map(|value| value.map(<[Item]>::to_vec)).collect(),
            None => vec![None; function.slots.len()],
        };

        // If a slot is still empty, put its default in and make the call
        // again. The context then runs like any other, defaults included.
        if filled.contains(&None) {
            let again = with_defaults(function, filled, itself, at);
            frame.to_do.extend(again.into_iter().rev());
            return Ok(());
        }

        let slots: Vec<Value> = filled.into_iter().flatten().collect();
        let inputs = take_inputs(name, function.size(), &mut frame.stack, at)?;
        function.check_inputs(name, &inputs, at)?;

        // The result is not pushed as finished values. It goes to the front
        // of what is left to do, so any `@` in it runs next.
        frame.to_do.extend(function.apply(&inputs, &slots, itself).into_iter().rev());
        Ok(())
    }
}

// ---------------------------------------------------------------------------
// Watching it run
// ---------------------------------------------------------------------------

/// How many items a line shows on each side of the next call, and in one value.
const LINE_ITEMS: usize = 150;

/// A running program written as one line: the stack, then what is left to do.
///
///     3 factorial @
///     3 3 1 - @ factorial @ * @
///     3 2 factorial @ * @
///
/// Moving a value to the stack changes nothing here, so a line stands for many steps.
pub struct Line {
    pub before: String,
    pub next: String, // the call that comes next, empty at the end
    pub after: String,
    /// The innermost stack by itself.
    pub stack: Vec<String>,
    /// How many lists and contexts the program is inside of.
    pub depth: usize,
}

/// How much was left to do at some moment.
pub struct Left {
    frames: usize,
    items: usize,
}

impl Machine {
    fn changed(&mut self) {
        if !self.top().hidden {
            self.changes += 1;
        }
    }

    /// The functions that were defined in each program that is running, the innermost
    /// first. That is the order in which a name is looked up.
    pub fn scopes(&self) -> impl Iterator<Item = &Functions> {
        self.frames.iter().rev().map(|frame| &frame.functions)
    }

    /// How many times the line has changed.
    pub fn changes(&self) -> usize {
        self.changes
    }

    /// Whether the next step changes the line, or ends the program. Values that only
    /// have to be moved to the stack are there by then.
    pub fn is_settled(&self) -> bool {
        let frame = self.frames.last().expect("there is always a frame");
        if frame.hidden || self.wants_line {
            return false;
        }
        match frame.to_do.last() {
            None => !matches!(frame.kind, Kind::Context { .. }),
            Some(item) if item.token == Token::Symbol(Symbol::Call) => {
                // `(1 2 + @) @` starts with what is in the list.
                let starts_list = |value: &Value| !is_nameless(value)
                    && inside(value, Bracket::Round).is_some_and(|list| split_sections(list).len() == 1);
                !frame.stack.last().is_some_and(starts_list)
            }
            Some(_) => false,
        }
    }

    /// What will be left once the next call is done, its own calls included.
    pub fn after_next_call(&self) -> Left {
        let frame = self.frames.last().expect("there is always a frame");
        Left { frames: self.frames.len(), items: frame.to_do.len().saturating_sub(1) }
    }

    pub fn has_reached(&self, left: &Left) -> bool {
        let items = self.frames.last().expect("there is always a frame").to_do.len();
        self.frames.len() < left.frames || self.frames.len() == left.frames && items <= left.items
    }

    /// The line, for a machine that is settled. Far parts of a long one are left out.
    pub fn line(&self) -> Line {
        let inner = self.frames.last().expect("there is always a frame");
        let mut stack = &inner.stack[..];
        let calls = inner.to_do.last().is_some_and(|item| item.token == Token::Symbol(Symbol::Call));
        let ends_list = inner.to_do.is_empty() && matches!(inner.kind, Kind::List);
        let mut next = String::new();
        if calls {
            next.push('@');
            if let Some((name, others)) = stack.split_last().filter(|(target, _)| target.len() == 1) {
                next = format!("{} @", write_start(name).0);
                stack = others;
            }
        } else if ends_list {
            next.push_str(") @");
        }

        // From the next call outwards, in both directions.
        let (mut before, mut room) = (Vec::new(), LINE_ITEMS);
        let (mut after, mut skip) = (Vec::new(), usize::from(calls));
        for (index, frame) in self.frames.iter().enumerate().rev() {
            let values = if index + 1 == self.frames.len() { stack } else { &frame.stack[..] };
            for value in values.iter().rev() {
                if room > 0 {
                    let (text, length) = write_start(value);
                    before.push(text);
                    room = room.saturating_sub(length);
                    if room == 0 {
                        before.push("\u{2026}".into());
                    }
                }
            }
            let (open, close) = match &frame.kind {
                Kind::List => ("(", &[Token::Close(Bracket::Round), Token::Symbol(Symbol::Call)][..]),
                Kind::Context { done, .. } => {
                    if room > 0 && !done.is_empty() {
                        before.push(write_start(done).0);
                    }
                    ("<", &[Token::Close(Bracket::Angle)][..])
                }
                Kind::Program | Kind::Type(..) => ("", &[][..]),
            };
            if room > 0 && !open.is_empty() {
                before.push(open.into());
            }
            if after.len() <= LINE_ITEMS {
                let to_do = frame.to_do.iter().rev().skip(std::mem::take(&mut skip));
                let items = to_do.flat_map(|item| unsealed(std::slice::from_ref(item)));
                after.extend(items.take(LINE_ITEMS + 1 - after.len()).cloned());
                if !(ends_list && index + 1 == self.frames.len()) {
                    after.extend(close.iter().map(|token| Item::new(token.clone(), frame.at)));
                }
            }
        }
        before.reverse();
        Line {
            before: before.join(" "),
            next,
            after: write_start(&after).0,
            stack: inner.stack.iter().map(|value| write_start(value).0).collect(),
            depth: self.frames.len() - 1,
        }
    }
}

/// Writes items, but no more than fit in a line. Also gives how many there were.
fn write_start(items: &[Item]) -> (String, usize) {
    let mut start: Vec<Item> = unsealed(items).take(LINE_ITEMS + 1).cloned().collect();
    let length = start.len();
    if length <= LINE_ITEMS {
        return (write(&start), length);
    }
    start.truncate(LINE_ITEMS);
    (write(&start) + " \u{2026}", length)
}

/// Writes out a call with every slot filled, such as `<acc := 1> factorial @`.
/// The names make a default that leaves nothing an error. Without them the slot
/// would look empty again, and the call would be made again forever.
fn with_defaults(function: &Function, filled: Vec<Option<Value>>, itself: &[Item], at: Position) -> Vec<Item> {
    let item = |token| Item::new(token, at);
    let mut call = vec![item(Token::Open(Bracket::Angle))];
    for (index, (slot, value)) in function.slots.iter().zip(filled).enumerate() {
        if index > 0 {
            call.push(item(Token::Semicolon));
        }
        call.extend([item(Token::Word(slot.name.clone())), item(Token::Symbol(Symbol::Default))]);
        call.extend(value.unwrap_or_else(|| slot.default.clone()));
    }
    call.push(item(Token::Close(Bracket::Angle)));
    call.extend(itself.iter().cloned());
    call.push(item(Token::Symbol(Symbol::Call)));
    call
}

fn is_arrow(value: &[Item]) -> bool {
    matches!(value, [item] if item.token == Token::Symbol(Symbol::Arrow))
}

impl Frame {
    /// Takes the rest of a bracketed value from what is left to do.
    fn take_brackets(&mut self, open: Item) -> Value {
        let mut value = vec![open];
        let mut depth = 1;
        while depth > 0 {
            let item = self.to_do.pop().expect("the reader checked the brackets");
            match item.token {
                Token::Open(_) => depth += 1,
                Token::Close(_) => depth -= 1,
                _ => {}
            }
            value.push(item);
        }
        value
    }

    /// Moves a slot's name off the stack when its `:=` is reached. A function
    /// that takes the whole stack would otherwise take the name as well.
    fn take_label(&mut self, assign: &Item) -> bool {
        let Kind::Context { done, labeled: labeled @ false } = &mut self.kind else { return false };
        let is_label = matches!(self.stack.as_slice(), [name] if name_in(name).is_some());
        if is_label {
            done.extend(self.stack.drain(..).flatten());
            done.push(assign.clone());
            *labeled = true;
        }
        is_label
    }

    /// Ends one section of a context. It must have left one value, or nothing
    /// at all if there is no name.
    fn finish_section(&mut self) -> Result<(), Error> {
        let Kind::Context { done, labeled } = &mut self.kind else {
            unreachable!("`;` only runs inside a context");
        };
        let value = match self.stack.as_slice() {
            [] if !*labeled => None,
            [value] => Some(value),
            [] => return fail(self.at, "each slot takes one value, but this one was left with nothing"),
            _ => return fail(self.at, format!(
                "each slot takes one value, but this one has `{}`", write(&self.stack.concat())
            )),
        };
        *labeled = false;
        match value.map(|value| &value[0].token) {
            Some(Token::Symbol(Symbol::Any)) => return fail(self.at, "solving for a slot with `.` is not built yet"),
            Some(Token::Symbol(Symbol::Default) | Token::Open(Bracket::Angle)) => {
                return fail(self.at, "a slot cannot hold this");
            }
            _ => {}
        }
        done.extend(self.stack.drain(..).flatten());
        Ok(())
    }

    /// Records the `;` between two sections of a context.
    fn add_divider(&mut self, semicolon: Item) {
        if let Kind::Context { done, .. } = &mut self.kind {
            done.push(semicolon);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::reader::{read, tokenize_only};

    /// The example functions, and a few more.
    fn library() -> Vec<Item> {
        let mut items = read(include_str!("../examples/basics.ry")).unwrap();
        items.extend(read(
            "( n <acc := 1> factorial @ ; 0 -> acc ; . -> n 1 - @ <n acc * @> factorial @ ) -> @
             ( <a := 3 ; b := 1 1 + @ ; c := 1> abc @ ; . -> (a b c) ) -> @",
        ).unwrap());
        items
    }

    fn run_with_library(code: &str) -> Result<Vec<Item>, Error> {
        let mut items = library();
        items.extend(read(code).unwrap());
        run(items)
    }

    /// Runs code after loading the example functions.
    fn result(code: &str) -> String {
        match run_with_library(code) {
            Ok(stack) => write(&stack),
            Err(error) => panic!("{code}: {error}"),
        }
    }

    fn error(code: &str) -> String {
        run(read(code).unwrap()).expect_err(code).to_string()
    }

    fn library_error(code: &str) -> String {
        run_with_library(code).expect_err(code).to_string()
    }

    #[test]
    fn nothing_runs_without_a_call() {
        assert_eq!(result("1 dup"), "1 dup");
        assert_eq!(result("(1 dup @)"), "( 1 dup @ )");
        assert_eq!(result("(1 dup @) @"), "( 1 1 )");
    }

    #[test]
    fn the_first_functions_from_the_readme() {
        assert_eq!(result("q is_zero @ 1 is_zero @ 0 is_zero @"), "false false true");
        assert_eq!(result("Hello dup @"), "Hello Hello");
        assert_eq!(result("World Hello swap @"), "Hello World");
        assert_eq!(result("a a eq @ a b eq @ (1 (2)) (1 (2)) eq @"), "true false true");
        assert_eq!(result("0 0 nand @ 0 1 nand @ 1 0 nand @ 1 1 nand @"), "1 1 1 0");
    }

    #[test]
    fn list_functions() {
        assert_eq!(result("(a b c) first @"), "a");
        assert_eq!(result("(a b c) rest @"), "( b c )");
        assert_eq!(result("a (b) c () cons @ cons @ cons @"), "( a ( b ) c )");
        assert_eq!(result("(a (b c) d e) reverse @"), "( e d ( b c ) a )");
        assert_eq!(result("(a) reverse @ () reverse @"), "( a ) ( )");
        assert_eq!(result("hello list? @ () list? @"), "false true");
        assert_eq!(result("(r a d a r) palindrome? @ (a b) palindrome? @"), "true false");
    }

    #[test]
    fn a_catch_all_can_give_the_input_back() {
        assert_eq!(result("hello first @"), "hello");
    }

    #[test]
    fn arithmetic() {
        assert_eq!(result("2 3 + @ 2 3 - @ -2 3 * @"), "5 -1 -6");
        assert_eq!(result("-1 0 < @ 0 0 < @ 1 0 < @"), "true false false"); // from basics.ry
        assert!(error("1 x + @").contains("`x` is not one"));
        assert!(error("1 (2) + @").contains("this is `( 2 )`"));
        assert!(error("1 + @").contains("needs 2 inputs"));
        assert!(error("( a b + @ ; . -> mine ) -> @").contains("built in"));
    }

    #[test]
    fn factorial_and_resuming_it() {
        assert_eq!(result("0 factorial @ 5 factorial @"), "1 120");
        // 5! stopped halfway: n is 4 and 5 has already been multiplied in.
        assert_eq!(result("4 <5> factorial @"), "120");
        assert_eq!(result("4 <acc := 5> factorial @"), "120");
        assert_eq!(result("4 <2 3 + @> factorial @"), "120");
        assert_eq!(result("30 factorial @"), "265252859812191058636308480000000");
    }

    #[test]
    fn slots_by_position_and_by_name() {
        assert_eq!(result("abc @"), "( 3 2 1 )");
        assert_eq!(result("<> abc @"), "( 3 2 1 )");
        assert_eq!(result("<4 ; ; 5> abc @"), "( 4 2 5 )");
        assert_eq!(result("<4> abc @"), "( 4 2 1 )");
        assert_eq!(result("<; 7> abc @"), "( 3 7 1 )");
        assert_eq!(result("<c := 5> abc @"), "( 3 2 5 )");
        assert_eq!(result("<4 ; c := (x y)> abc @"), "( 4 2 ( x y ) )");
    }

    #[test]
    fn a_function_can_fill_its_own_slot_by_name() {
        assert_eq!(result("( n <t := 0> sum @ ; 0 -> t ; . -> n 1 - @ <t := t n + @> sum @ ) -> @ 4 sum @"), "10");
    }

    #[test]
    fn short_definitions() {
        let same = "( a _=#a same @ ? [true false] ) -> @";
        assert_eq!(result(&format!("{same} 1 1 same @ 1 2 same @")), "true false");
        let fact = "( n=0 <acc := 1> fact @ ? [acc ; n 1 - @ <n acc * @> fact @] ) -> @";
        assert_eq!(result(&format!("{fact} 5 fact @ 4 <5> fact @")), "120 120");
        let head = "( w=(f _=..) head @ ? [f w] ) -> @";
        assert_eq!(result(&format!("{head} (a b) head @ () head @ a head @")), "a ( ) a");
    }

    #[test]
    fn an_arm_can_give_both_outcomes() {
        let sign = "( n sign @ ; 0 -> zero ; 1 ? [one (many n)] ) -> @";
        assert_eq!(result(&format!("{sign} 0 sign @ 1 sign @ 7 sign @")), "zero one ( many 7 )");
        assert_eq!(result("( n f @ ; 1 ? [ ; no] ) -> @ 1 f @ 2 f @"), "no");
    }

    #[test]
    fn a_sum_type_is_data_unless_it_follows_a_question_mark() {
        assert_eq!(result("( x f @ ; . -> [true x] ) -> @ 1 f @"), "[ true 1 ]");
        let digit = "( d:[0 1 2] digit? @ ? [true false] ) -> @";
        assert_eq!(result(&format!("{digit} 2 digit? @ 3 digit? @")), "true false");
        let first = "( t=[f r=..] one @ ? [([r]) t] ) -> @";
        assert_eq!(result(&format!("{first} [a b c] one @ (a) one @")), "( [ b c ] ) ( a )");
    }

    /// A missing optional item leaves nothing behind. Putting the name in a
    /// list keeps "nothing" and "something" apart.
    #[test]
    fn optional_items_leave_nothing_or_one_thing() {
        let maybe = "( w=(f=. _=..) maybe @ ? [(f) w] ) -> @";
        assert_eq!(result(&format!("{maybe} () maybe @ (a b) maybe @ (()) maybe @")), "( ) ( a ) ( ( ) )");
        assert_eq!(result(&format!("{maybe} ((a maybe @ b c d) @) @ maybe @")), "( ( a b c d ) )");
    }

    #[test]
    fn outcome_mistakes() {
        assert!(error("( n=0 f @ ? [a] ) -> @").contains("two outcomes, but this has 1"));
        assert!(error("( n=0 f @ ? [a b c] ) -> @").contains("but this has 3"));
        assert!(error("( n=0 f @ ? a ) -> @").contains("expected two outcomes"));
        assert!(error("( n=0 f @ ? [a b] c ) -> @").contains("expected two outcomes"));
        assert!(error("( n f @ ? [a b] ) -> @").contains("always matches"));
        assert!(error("( n f @ ; . ? [a b] ) -> @").contains("always matches"));
        assert!(error("( n=0 f @ ? [a b] ; . -> c ) -> @").contains("can never run"));
        assert!(error("( n f @ ; 0 ? [a b] ; . -> c ) -> @").contains("can never run"));
        assert!(error("( (f) g @ ? [f f] ) -> @").contains("`f` has no value here"));
        assert!(error("( w g @ ; (f=.) ? [f f] ) -> @").contains("`f` has no value here"));
        assert!(error("( n=0 <n := 1> f @ ? [a b] ) -> @").contains("`n` twice"));
        assert!(error("( n=0 f @ ; . -> a ) -> @").contains("ends in `? [ ]`"));
    }

    fn run(program: Vec<Item>) -> Result<Vec<Item>, Error> {
        let mut session = Session::default();
        session.run(program, &mut std::io::empty(), &mut std::io::sink())?;
        Ok(session.stack.concat())
    }

    const TYPES: &str = "( bool @ ; . -> [true false] ) -> @ ( digit @ ; . -> [0 1 2 3 4 5 6 7 8 9] ) -> @";

    #[test]
    fn typed_inputs_need_no_catch_all() {
        let flip = "( b:[0 1] flip @ ; 0 -> 1 ; 1 -> 0 ) -> @";
        assert_eq!(result(&format!("{flip} 0 flip @ 1 flip @")), "1 0");
        assert!(error(&format!("{flip} 7 flip @")).contains("input 1 of `flip` has to be a `[ 0 1 ]`, but it is `7`"));

        let and = "( a:bool b:bool and @ ; _=true _=true -> true ; _=false _ -> false ; _ _=false -> false ) -> @";
        assert_eq!(result(&format!("{TYPES} {and} true true and @ true false and @")), "true false");

        // One input has a type, and the other can be anything.
        let pick = "( a b w:bool pick @ ; _ _ _=true -> a ; _ _ _=false -> b ) -> @";
        assert_eq!(result(&format!("{TYPES} {pick} x (y) false pick @")), "( y )");
        assert_eq!(result("( w:[() (a)] f @ ; () -> none ; (x) -> x ) -> @ () f @ (a) f @"), "none a");
    }

    #[test]
    fn missing_and_useless_arms_are_found() {
        let type_error = |code: &str| error(&format!("{TYPES} {code}"));
        assert!(type_error("( b:bool f @ ; _=true -> 1 ) -> @").contains("no arm for `false`"));
        assert!(type_error("( b:bool x f @ ; _=true _ -> 1 ; _ 0 -> 2 ) -> @").contains("no arm for `false (anything)`"));
        assert!(type_error("( b:bool f @ ; _=true -> 1 ; _=false -> 2 ; . -> 3 ) -> @").contains("can never run"));
        assert!(type_error("( b:bool f @ ; 0 -> 1 ; . -> 2 ) -> @").contains("no input of the declared types"));
        assert!(type_error("( b:bool f @ ; b:bool ? [1 2] ) -> @").contains("one of these outcomes"));
        // Comparing two inputs that could be anything can always fail.
        assert!(error("( a b f @ ; _=#b _ -> 1 ) -> @").contains("does not cover"));
        assert_eq!(result("( a:[0 1] b:[0 1] f @ ; x _=#x -> same ; . -> differ ) -> @ 1 1 f @ 0 1 f @"), "same differ");
    }

    #[test]
    fn a_type_is_a_function_that_gives_a_sum_type() {
        let digit = "( x f @ ; d:digit -> (small d) ; (d:digit r=..) -> (starts d) ; . -> no ) -> @";
        assert_eq!(result(&format!("{TYPES} {digit} 3 f @ (4 a) f @ 12 f @")), "( small 3 ) ( starts 4 ) no");
        assert_eq!(result(&format!("{TYPES} ( d:digit is-digit @ ? [true false] ) -> @ 3 is-digit @ x is-digit @")), "true false");
        // The type can be worked out, and can use other functions.
        let code = "( a b pair @ ; . -> [a b] ) -> @ ( bit @ ; . -> 0 1 pair @ ) -> @ ( b:bit f @ ; 0 -> z ; 1 -> o ) -> @ 1 f @";
        assert_eq!(result(code), "o");
        // A function can define another one for a type it is given.
        let code = "( t make @ ; . -> ( x:t in-t @ ? [true false] ) -> @ ) -> @ [a b] make @ b in-t @ c in-t @";
        assert_eq!(result(code), "true false");
        // The empty type has no values, so no arms are needed.
        assert_eq!(result("( x:[] absurd @ ) -> @"), "");
        assert!(error("( x:[] absurd @ ) -> @ 1 absurd @").contains("has to be a"));
    }

    #[test]
    fn type_mistakes() {
        assert!(error("( x:nope f @ ; . -> 1 ) -> @").contains("no function called `nope`"));
        assert!(error("( t @ ; . -> 5 ) -> @ ( x:t f @ ; . -> 1 ) -> @").contains("`t` is not a type; it gave `5`"));
        assert!(error("( t @ ; . -> [a b ; c] ) -> @ ( x:t f @ ; . -> 1 ) -> @").contains("single value"));
        assert!(error("( x:5 f @ ; . -> 1 ) -> @").contains("expected a type"));
        assert!(error("( t @ ; . -> [a] [b] ) -> @ ( x:t f @ ; . -> 1 ) -> @").contains("is not a type"));
        assert!(error("( t @ ; . -> [x : t] ) -> @ ( x:t f @ ; . -> 1 ) -> @").contains("can never run"));
        // Inputs are only split where an arm looks, so this stays small.
        let many = "( d @ ; . -> [0 1 2 3 4 5 6 7 8 9] ) -> @ ( a:d b:d c:d e:d g:d f @ ; 0 0 0 0 0 -> 1 ";
        assert!(error(&format!("{many} ) -> @")).contains("no arm for `1 0 0 0 0`"));
        assert_eq!(result(&format!("{many} ; . -> 2 ) -> @ 0 0 0 0 1 f @")), "2");
    }

    const NAT: &str = "( nat @ ; . -> [0 (s n:nat)] ) -> @ ( even @ ; . -> [0 (s n:odd)] ) -> @ ( odd @ ; . -> [(s n:even)] ) -> @ \
        ( a:nat b:nat plus @ ; 0 _ -> b ; (_=s n) _ -> n (s b) plus @ ) -> @";

    #[test]
    fn types_that_refer_to_themselves() {
        let nat = |code: &str| result(&format!("{NAT} {code}"));
        assert_eq!(nat("(s (s 0)) (s 0) plus @"), "( s ( s ( s 0 ) ) )");
        assert_eq!(nat("( n:nat half @ ; 0 -> 0 ; (_=s 0) -> 0 ; (_=s (_=s m)) -> (s m half @) @ ) -> @ (s (s (s (s 0)))) half @"), "( s ( s 0 ) )");
        assert_eq!(nat("( x parity @ ; e:even -> even-one ; o:odd -> odd-one ; . -> neither ) -> @ (s (s 0)) parity @ (s 0) parity @ (s x) parity @"), "even-one odd-one neither");
        // A list type, and a function on it that covers everything.
        assert_eq!(nat("( nats @ ; . -> [() (first:nat rest:nats)] ) -> @ ( l:nats sum @ ; () -> 0 ; (f r) -> f r sum @ plus @ ) -> @ ((s 0) ((s (s 0)) ())) sum @"), "( s ( s ( s 0 ) ) )");
    }

    #[test]
    fn arms_on_types_that_refer_to_themselves_are_checked() {
        let nat = |code: &str| error(&format!("{NAT} {code}"));
        assert!(nat("( n:nat f @ ; 0 -> a ) -> @").contains("no arm for `( s 0 )`"));
        assert!(nat("( n:nat f @ ; 0 -> a ; (_=s 0) -> b ) -> @").contains("no arm for `( s ( s 0 ) )`"));
        assert!(nat("( n:nat f @ ; (_=s m) -> a ; 0 -> b ; . -> c ) -> @").contains("can never run"));
        assert!(nat("( n:nat f @ ; 0 -> a ; 5 -> b ; . -> c ) -> @").contains("no input of the declared types"));
                assert!(nat("( a:nat b:nat f @ ; x _=#x -> same ) -> @").contains("no arm for `0 ( s 0 )`"));
        assert!(nat("(s 5) 0 plus @").contains("input 1 of `plus` has to be a `nat`"));
        // Every nat is even or odd, but no finite number of cases shows it.
        assert!(nat("( n:nat f @ ; e:even -> a ; o:odd -> b ) -> @").contains("could not check every input"));
        assert_eq!(result(&format!("{NAT} ( n:nat f @ ; e:even -> a ; . -> b ) -> @ (s 0) f @")), "b");
        // A type with no way to finish building a value has no values, so it
        // needs no arms, and an arm for it is useless.
        let bad = "( bad @ ; . -> [(s n:bad)] ) -> @";
        assert_eq!(result(&format!("{bad} ( x:bad f @ ) -> @")), "");
        assert!(nat(&format!("{bad} ( x:bad f @ ; . -> 1 ) -> @")).contains("can never run"));
    }

    #[test]
    fn numbers_are_compared_by_asking_for_a_range() {
        let sign = "( n:[..] sign @ ; _:[.. -1] -> negative ; 0 -> zero ; _:[1 ..] -> positive ) -> @";
        assert_eq!(result(&format!("{sign} -5 sign @ 0 sign @ 7 sign @")), "negative zero positive");
        assert_eq!(result("3 5 max @ 5 3 max @ 4 4 max @"), "5 5 4");
        assert_eq!(result("( n _:[1 .. #n] fits @ ? [yes no] ) -> @ 5 5 fits @ 5 6 fits @"), "yes no");
        assert!(error("( n:[0 ..] f @ ; 0 -> a ; . -> b ) -> @ -1 f @").contains("has to be a `[ 0 .. ]`, but it is `-1`"));
    }

    #[test]
    fn arms_with_ranges_are_checked() {
        assert!(error("( n:[..] f @ ; _:[.. -1] -> a ; _:[1 ..] -> b ) -> @").contains("no arm for `0`"));
        assert!(error("( n:[0 .. 9] f @ ; _:[0 .. 4] -> a ; _:[6 .. 9] -> b ) -> @").contains("no arm for `5`"));
        assert!(error("( n:[0 .. 9] f @ ; _:[0 .. 9] -> a ; . -> b ) -> @").contains("can never run"));
        assert!(error("( n:[0 ..] f @ ; _:[.. -1] -> a ; . -> b ) -> @").contains("no input of the declared types"));
        assert!(error("( l:[a .. z] f @ ; _:[a .. m] -> x ; _:[o .. z] -> y ) -> @").contains("no arm for `n`"));
        assert_eq!(result("( l:[! .. ~] f @ ; _:[0 .. 9] -> digit ; . -> other ) -> @ 5 f @ x f @"), "digit other");
        assert_eq!(result("( n:[0 ..] f @ ; _:[0 .. 9] -> letter ; _:[10 ..] -> word ) -> @ 9 f @ 10 f @"), "letter word");
        assert!(error("( (n:[1 ..]) f @ ; . -> a ) -> @").contains("expected an input's name"));
        assert!(error("( w:[() (n:[1 ..])] f @ ; () -> a ; (_:[1 .. 5]) -> b ) -> @").contains("no arm for `( 6 )`"));
        // Comparing two unknown numbers can't be settled by examples.
        assert!(error("( a:[..] b:[..] f @ ; _ _:[#a ..] -> x ; _:[#b ..] _ -> y ) -> @").contains("could not check"));
        assert!(error("( a b:[#a ..] f @ ; . -> x ) -> @").contains("cannot depend on another input"));
        assert!(error("( a t @ ; . -> [\\#a ..] ) -> @ ( n:t f @ ; . -> x ) -> @").contains("needs 1 input,"));
        assert!(error("( t @ ; . -> [#a ..] ) -> @ ( n:t f @ ; . -> x ) -> @").contains("only works in a pattern"));
    }

    #[test]
    fn a_session_keeps_its_stack_and_functions() {
        let mut session = Session::default();
        let mut line = |code: &str| session.run(read(code).unwrap(), &mut std::io::empty(), &mut std::io::sink()).map(|_| write(&session.stack.concat())).map_err(|e| e.message);
        assert_eq!(line("( a dup @ ; . -> a a ) -> @ 5").unwrap(), "5");
        assert_eq!(line("dup @").unwrap(), "5 5");
        assert!(line("( x bad @ ; . -> x ) -> @ + @ nope @").unwrap_err().contains("nope"));
        assert_eq!(line("+ @").unwrap(), "10");
        assert!(line("bad @").unwrap_err().contains("no function called `bad`"));
    }

    #[test]
    fn outcomes_from_a_type() {
        let code = "( a _=#a eq @ ? :bool ) -> @ 1 1 eq @ 1 2 eq @";
        assert_eq!(result(&format!("{TYPES} {code}")), "true false");
        assert_eq!(result(&format!("{TYPES} ( x f @ ; 0 -> zero ; 1 ? :bool ) -> @ 0 f @ 1 f @ 2 f @")), "zero true false");
        assert_eq!(result("( n=0 f @ ? :[yes no] ) -> @ 0 f @ 1 f @"), "yes no");
        // The order is the one in the type.
        assert_eq!(result("( loob @ ; . -> [false true] ) -> @ ( n=0 f @ ? :loob ) -> @ 0 f @"), "false");
        assert!(error(&format!("{TYPES} ( n=0 f @ ? :digit ) -> @")).contains("exactly two plain values"));
        assert!(error(&format!("{NAT} ( n=0 f @ ? :nat ) -> @")).contains("exactly two plain values"));
        assert!(error(&format!("{TYPES} ( n=0 f @ ? :bool x ) -> @")).contains("nothing can follow"));
        assert!(error("( n=0 f @ ? : ) -> @").contains("expected a type"));
    }

    #[test]
    fn text_works_like_any_list() {
        assert_eq!(result("{hello} first @ {hello} rest @"), "h {ello}");
        assert_eq!(result("{hello world} reverse @"), "{dlrow olleh}");
        assert_eq!(result("{racecar} palindrome? @ {hi} (h i) eq @"), "true true");
        assert_eq!(result("( t f @ ; {yes} -> {no} ; (n r=..) -> {n} n ; . -> none ) -> @ {yes} f @ {abc} f @"), "{no} {n} a");
        let digits = "( digit @ ; . -> [0 1 2 3 4 5 6 7 8 9] ) -> @ ( t lead @ ; (d:digit r=..) -> d (r) ; . -> t ) -> @";
        assert_eq!(result(&format!("{digits} {{42 apples}} lead @")), "4 {2 apples}");
    }

    #[test]
    fn words_can_be_taken_apart_and_joined() {
        assert_eq!(result("42 -> -> @ {42} -> -> @ 1 + @"), "{42} 43");
        assert_eq!(result("(1 2 8) -> -> @ (hello \\s world) -> -> @"), "128 hello\\sworld");
        assert_eq!(result("hello\\sworld -> -> @ {} -> -> @"), "{hello world} {}");
        assert_eq!(result("( a b join @ ; (x=..) (y=..) -> (x y) ; . -> a b ) -> @ {total: } 42 -> -> @ join @"), "{total: 42}");
        assert!(error("((a) b) -> -> @").contains("can only join"));
        assert!(error("[a b] -> -> @").contains("needs a word"));
        assert!(error("-> -> @").contains("needs a word"));
    }

    /// What `examples/tokens.ry` should give, worked out from the real reader.
    fn tokens_as_ratify_shows_them(source: &str) -> Vec<Item> {
        let at = Position { line: 1, column: 1 };
        let items = tokenize_only(source).unwrap();
        let mut rest = items.as_slice();
        let mut out = vec![Item::new(Token::Open(Bracket::Round), at)];
        while let Some(item) = rest.first() {
            let single = std::slice::from_ref(item);
            let (kind, letters, used) = if item.from_text {
                let length = split_values(rest)[0].len();
                ("text", rest[..length].to_vec(), length)
            } else {
                let is_alone = |symbol: &Symbol| {
                    matches!(symbol, Symbol::Any | Symbol::Rest | Symbol::Ignore | Symbol::Choose | Symbol::Recurse)
                };
                match &item.token {
                    Token::Word(word) => ("word", text_items(word, at), 1),
                    Token::Symbol(symbol) if is_alone(symbol) => ("symbol", text_items(&write(single), at), 1),
                    _ => ("mark", text_items(&write(single), at), 1),
                }
            };
            out.push(Item::new(Token::Open(Bracket::Round), at));
            out.push(Item::new(Token::Word(kind.into()), at));
            out.extend(letters);
            out.push(Item::new(Token::Close(Bracket::Round), at));
            rest = &rest[used..];
        }
        out.push(Item::new(Token::Close(Bracket::Round), at));
        out
    }

    /// Ratify's own tokenizer agrees with this one on every example, itself
    /// included.
    #[test]
    fn ratify_can_find_its_own_tokens() {
        let mut sources: Vec<String> = [
            include_str!("../examples/basics.ry"), include_str!("../examples/compare.ry"),
            include_str!("../examples/factorial.ry"), include_str!("../examples/nat.ry"),
            include_str!("../examples/patterns.ry"), include_str!("../examples/text.ry"),
            include_str!("../examples/tokens.ry"), LISP, BYRD, RATIFY, SELF, TWO_WAY, IN_LISP, include_str!("../examples/notes.ry"),
        ].map(String::from).to_vec();
        sources.push("1\\@1 a\\sb \\-> \\<=> \\. .. ... _ _a ? a? \\ @ {a {b\\n} \\} c} {} /* /* */ */ 1 < @ < x > <-> a<=b ==".into());

        for source in sources {
            // One line at a time where possible, because long lists are slow.
            let mut piece = String::new();
            for line in source.split_inclusive('\n') {
                piece.push_str(line);
                if tokenize_only(&piece).is_err() {
                    continue;
                }
                let mut program = read(include_str!("../examples/tokens.ry")).unwrap();
                program.extend(text_items(&piece, Position { line: 1, column: 1 }));
                program.extend(read("tokens @").unwrap());
                let found = run(program).unwrap();
                assert!(found == tokens_as_ratify_shows_them(&piece), "{piece}\n{}", write(&found));
                piece.clear();
            }
            assert!(piece.is_empty(), "{piece}");
        }
    }

    #[test]
    fn printing() {
        let printed = |code: &str| {
            let mut output = Vec::new();
            let mut session = Session::default();
            session.run(read(code).unwrap(), &mut std::io::empty(), &mut output).unwrap();
            assert!(session.stack.is_empty());
            String::from_utf8(output).unwrap()
        };
        assert_eq!(printed("{hello world\\n} ! @"), "hello world\n");
        assert_eq!(printed("(42) ! @ (a\\sb) ! @"), "42a b");
        assert_eq!(printed("({total:} 42 (a {b c}) \\@) ! @"), "total: 42 ( a {b c} ) @");
        assert_eq!(printed("{} ! @ () ! @"), "");
        assert_eq!(printed("( t print @ ; . -> t ! @ ) -> @ {a} print @ {b} print @"), "ab");
        assert!(error("! @").contains("needs 1 input,"));
        assert!(error("42 ! @").contains("use `(42) ! @`"));
        assert!(error("{hi} -> -> -> @").contains("to print, use `! @`"));
    }

    #[test]
    fn reading_lines() {
        let answers = |code: &str, mut input: &[u8]| {
            let mut session = Session::default();
            session.run(read(code).unwrap(), &mut input, &mut std::io::sink()).unwrap();
            write(&session.stack.concat())
        };
        assert_eq!(answers("line ! @ line ! @ line ! @", b"one two\r\n\nlast"), "{one two} {} {last}");
        assert_eq!(answers("line ! @ line ! @", b"\n"), "{} end");
    }

    #[test]
    fn the_examples_run() {
        let show = |document: &str| write(&run(read(document).unwrap()).unwrap());
        assert_eq!(show(include_str!("../examples/factorial.ry")), "120 120");
        assert_eq!(show(include_str!("../examples/compare.ry")), "( 1 1 3 4 5 9 ) b c-minus true");
        assert_eq!(show(include_str!("../examples/nat.ry")), "( s ( s ( s 0 ) ) ) ( s ( s ( s 0 ) ) )");
        assert_eq!(show(include_str!("../examples/text.ry")), "{dlrow olleh} true {42} { apples} {total: 50}");
        assert!(show(include_str!("../examples/patterns.ry")).starts_with("the-word ( digit 3 )"));
    }

    /// The functions that keep coming back in the notes.
    #[test]
    fn functions_from_the_notes() {
        let mut start = Session::default();
        for file in [include_str!("../examples/basics.ry"), include_str!("../examples/notes.ry")] {
            start.run(read(file).unwrap(), &mut std::io::empty(), &mut std::io::sink()).unwrap();
        }
        let shown = |code: &str, mut input: &[u8]| {
            let mut session = Session { stack: Vec::new(), functions: start.functions.clone() };
            let mut output = Vec::new();
            session.run(read(code).unwrap(), &mut input, &mut output).unwrap_or_else(|error| panic!("{code}: {error}"));
            (write(&session.stack.concat()), String::from_utf8(output).unwrap())
        };
        let gives = |code: &str, expected: &str| assert_eq!(shown(code, b"").0, expected, "{code}");

        for cls in ["cls", "cls-by-one"] {
            gives(&format!("a (2 3) d {cls} @"), "");
            gives(&format!("{cls} @ 1"), "1");
            // In a list, only that list is emptied.
            gives(&format!("x (a (2 3) d {cls} @ 4 f g) @"), "x ( 4 f g )");
        }
        gives("mt_stk @", "true");
        gives("1 2 mt_stk @", "1 2 false");
        gives("1 (2) grab-stack @", "1 ( 2 ) ( 1 ( 2 ) )");
        assert_eq!(shown("hello (a b) print-stack @", b""), ("hello ( a b )".into(), "hello ( a b ) \n".into()));
        gives("1 2 3 copy_bottom_to_top @", "1 2 3 1");
        gives("1 2 3 move_bottom_to_top @", "2 3 1");
        gives("1 2 3 copy_top_to_bottom @", "3 1 2 3");
        gives("1 2 3 move_top_to_bottom @", "3 1 2");
        gives("(1 2 3) 0 (x) move_lb_ft @", "( 1 2 ) 0 ( 3 x )");
        gives("1 2 over @ dover2 @", "1 2 1 2 2");
        gives("x a xax @", "x a x");

        for (a, b) in [(0, 0), (0, 1), (1, 0), (1, 1)] {
            gives(&format!("{a} {b} AND @ {a} {b} OR @ {a} {b} XOR @"), &format!("{} {} {}", a & b, a | b, a ^ b));
        }
        for a in 0..16 {
            for b in 0..16 {
                let bits = |n: i32, count: i32| (0..count).map(|bit| (n >> bit & 1).to_string()).collect::<Vec<_>>().join(" ");
                gives(&format!("{} {} 4BIT_ADD @", bits(a, 4), bits(b, 4)), &bits(a + b, 5));
            }
        }

        gives("(1 (2)) rp @ (1) quote @ () atom @ (1) atom @", "1 ( 2 ) ( ( 1 ) ) true false");
        gives("(((1 2 eq @) no) ((() atom @) yes) ((nope @) never)) cond @", "yes");
        gives("(1 2 3) square map @", "( 1 4 9 )");
        gives("(0 5 0 7) is_zero filter @", "( 0 0 )");
        gives("5 (square dup) chain @", "25 25");
        gives("(1 2 3 4) (dup *) map-all @", "( 1 4 9 16 )");
        gives("5 fac @", "120");
        gives("() suc @ (s s) (s) plus @ (s s) (s s s) star @", "( s ) ( s s s ) ( s s s s s s )");
        gives("(100 200 () 50 500 () 3) aoc_d1a @", "550");
        gives("b @ 7 mod-b @ b @", "1 7");
        gives("thisCar Tesla Roadster 2077 makeCar @ model thisCar @", "Roadster");
        gives("(1 (2 ()) 3) ( n \\ @ -> n n * @ ) map-tree @", "( 1 ( 4 ( ) ) 9 )");
        assert_eq!(shown("echo @", b"hi\n").1, "> hi \n> bye\n");
    }

    #[test]
    fn a_loose_divider() {
        let f = "( v rest @ ; (a ; r=..) -> r ; . -> no ) -> @ ";
        assert_eq!(result(&format!("{f} ((1 ; 2 ; 3) rest @) @")), "( 2 ; 3 )");
        assert!(error(&format!("{f} (1 ; 2 ; ) rest @ ( x \\ @ -> x ) @")).contains("which is not a value"));
    }

    /// `_=#:` is not the start of a type.
    #[test]
    fn code_can_be_matched() {
        let f = "( code f @ ; (n _=#: t) -> (n t) ; (a=.. ; b=..) -> (b) ; . -> no ) -> @ ";
        assert_eq!(result(&format!("{f} (x : int) f @ (1 ; 2) f @ (1 2) f @")), "( x int ) ( 2 ) no");
    }

    #[test]
    fn slots_in_patterns() {
        let f = "( x <a := 1 ; b := (2 3)> f @
                 ; 0 <0>               -> both
                 ; _ <b := (_ l)>      -> l
                 ; n <_=#n ; ()>       -> same
                 ; . <_=add>           -> adding
                 ; . -> (x a b) ) -> @ ";
        for (call, expected) in [
            ("0 <0> f @", "both"), ("0 f @", "3"), ("5 <5 ; ()> f @", "same"), ("5 <add ; ()> f @", "adding"),
            ("5 <6 ; ()> f @", "( 5 6 () )"), ("5 <2 3 + @ ; ()> f @", "same"),
        ] {
            assert_eq!(result(&format!("{f}{call}")), expected.replace("()", "( )"), "{call}");
        }
        // A name for a whole slot has a value even if the match fails.
        assert_eq!(result("( x <a := 1> f @ ; 0 <n> ? [zero ; n x] ) -> @ 5 f @"), "1 5");
        assert!(error("( x <a := 1> f @ ; 0 <(n)> ? [zero ; n] ) -> @").contains("`n` has no value here"));
        assert!(error("( x <a := 1> f @ ; 0 <1 2> -> a ; . -> x ) -> @").contains("one pattern"));
        assert!(error("( x <a := 1> f @ ; 0 <n=..> -> a ; . -> x ) -> @").contains("exactly one value"));
        assert!(error("( x <a := 1> f @ ; 0 <c := 1> -> a ; . -> x ) -> @").contains("no slot called `c`"));
        assert!(error("( x <a := 1> f @ ; <0> 0 -> a ; . -> x ) -> @").contains("goes last"));
        assert!(error("( x f @ ; 0 <1> -> 1 ; . -> x ) -> @").contains("function has 0"));
        assert!(error("( x <a := 1> f @ ; x <0> -> a ) -> @").contains("does not cover"));
    }

    #[test]
    fn numbers_of_inputs() {
        assert_eq!(result("( a b=. f @ ; . -> (a) (b) ) -> @ (1 f @) @ (1 2 f @) @ 0 1 2 f @"),
            "( ( 1 ) ( ) ) ( ( 1 ) ( 2 ) ) 0 ( 1 ) ( 2 )");
        assert_eq!(result("( s=.. count @ ; -> 0 ; _ r=.. -> r count @ 1 + @ ) -> @ a b (c d) count @"), "3");
        assert!(error("( v=. f @ ; _ -> 1 ) -> @").contains("no arm for when there are no inputs"));
        assert!(error("( v=. f @ ; -> 1 ) -> @").contains("no arm for `(anything)`"));
        assert!(error("( v=. f @ ; -> 1 ; _ -> 2 ; . -> 3 ) -> @").contains("can never run"));
        assert!(error("( v=. f @ ; x y -> 1 ; . -> 2 ) -> @").contains("has 2 patterns, but the function has 0 to 1"));
        assert!(error("( v=. f @ ; x ? [x ; x] ) -> @").contains("`x` has no value here"));
        assert!(error("( a b=.. f @ ; . -> 1 ) -> @ f @").contains("needs 1 or more inputs"));
        assert!(error("( a=.. b=.. f @ ; . -> 1 ) -> @").contains("only have one"));
        // A type on `=.` or `=..` is about every value.
        let bits = "( bits:[0 1]=.. count @ ; -> 0 ; _ r=.. -> r count @ 1 + @ ) -> @ ";
        assert_eq!(result(&format!("{bits} (1 0 1 count @) @")), "( 3 )");
        assert!(error(&format!("{bits} 1 7 0 count @")).contains("input 2 of `count` has to be a `[ 0 1 ]`, but it is `7`"));
        assert_eq!(result("( v=.. f @ ; _:[0 1]=.. -> bits ; . -> other ) -> @ (0 1 f @) @ (0 2 f @) @"), "( bits ) ( other )");
        assert!(error("( v:[0 1]=.. f @ ; _:[0]=.. -> 0 ; _:[1]=.. -> 1 ) -> @").contains("no arm for `0 1`"));
        assert!(error("( v=. f @ ? [1 2] ) -> @").contains("always matches"));
        assert!(error("<1> ( s=.. f @ ; . -> ) -> @ 2 f @").contains("right before the name"));
    }

    /// The definitions in an example file, without the calls at its end.
    fn definitions(file: &str) -> &str {
        &file[..file.rfind(") -> @").unwrap() + 6]
    }

    /// Runs code after the definitions in an example file.
    fn result_with(file: &str, code: &str) -> String {
        match run(read(&format!("{}\n{code}", definitions(file))).unwrap()) {
            Ok(stack) => write(&stack),
            Err(error) => panic!("{code}: {error}"),
        }
    }

    const BYRD: &str = include_str!("../examples/byrd.ry");
    const LISP: &str = include_str!("../examples/lisp.ry");
    const RATIFY: &str = include_str!("../examples/ratify.ry");
    const TWO_WAY: &str = include_str!("../examples/two-way.ry");
    const IN_LISP: &str = include_str!("../examples/ratify-in-lisp.ry");
    const SELF: &str = include_str!("../examples/self.ry");

    /// Runs one program on Lisp in Ratify, and on Lisp in Lisp in Ratify.
    #[test]
    fn lisp() {
        for (code, expected) in [
            ("(quote (a (b)))", "( a ( b ) )"),
            ("(atom (quote a))", "t"),
            ("(atom (quote (a)))", "( )"),
            ("(atom (quote ()))", "t"),
            ("(eq (quote a) (quote b))", "( )"),
            ("(cons (car (quote (a b))) (cdr (quote (c d))))", "( a d )"),
            ("(cond ((eq (quote a) (quote b)) (quote one)) ((quote t) (quote two)))", "two"),
            ("((lambda (x y) (cons y (cons x (quote ())))) (quote a) (quote b))", "( b a )"),
            // A function can be an input, and it remembers where it was made.
            ("((lambda (f) (f (quote (b c)))) (lambda (x) (cons (quote a) x)))", "( a b c )"),
            ("(((lambda (x) (lambda (y) (cons x y))) (quote a)) (quote (b)))", "( a b )"),
            ("((lambda (x) ((lambda (f) ((lambda (x) (f (quote d))) (quote b))) (lambda (y) x))) (quote a))", "a"),
            ("((label last (lambda (l) (cond ((atom (cdr l)) (car l)) ((quote t) (last (cdr l)))))) (quote (a b c)))", "c"),
        ] {
            assert_eq!(result_with(LISP, &format!("{code} lisp @")), expected, "{code}");
            assert_eq!(result_with(LISP, &format!("{code} lisp-in-lisp @ lisp-on @")), expected, "{code}");
        }
        // Byrd's Lisp, where names stand for themselves.
        let small = "((((lambda (f) (lambda (g) (lambda (x) (f (g x))))) (lambda (x) x)) (lambda (y) (lambda (z) y))) a)";
        assert_eq!(result_with(BYRD, &format!("(({small} b) itself eval @) @")), "( a )");
        // The files end with two calls each.
        assert_eq!(write(&run(read(LISP).unwrap()).unwrap()), "( a b c d ) ( a b c d )");
        assert_eq!(write(&run(read(BYRD).unwrap()).unwrap()), "a a");
        assert_eq!(write(&run(read(RATIFY).unwrap()).unwrap()), "( ( a b c d ) ) ( a b c d )");
        // Both files have an `eval`, and this uses the second.
        let both = format!("{}{}", definitions(BYRD), LISP.replace("//!", "//"));
        assert_eq!(result_with(&both, "(((lambda (x) (lambda (y) x)) a) b) byrd-in-lisp @ lisp-on @"), "no-value");
    }

    /// Runs the same programs on this interpreter, and on the ones in Ratify.
    #[test]
    fn ratify_in_ratify() {
        for code in [
            "(a ( n \\ @ -> n n ) @)",
            "(b a ( x \\ @ -> ( y \\ @ -> x y ) ) @ @)",
            "(b a ( x \\ @ -> ( x \\ @ -> x ) ) @ @)",
            "(z ( y \\ @ -> y ) ( w \\ @ -> w w ) ( f \\ @ -> ( g \\ @ -> ( x \\ @ -> x g @ f @ ) ) ) @ @ @)",
        ] {
            let interpreted = result_with(BYRD, &format!("({code} itself run-small @) @"));
            assert_eq!(interpreted, result(&format!("{code} @")), "{code}");
        }
        for code in [
            "(a (b c) 1)",
            "((a) ( v \\ @ ; (x) -> x (x x) ; . -> v ) @ d)",
            "(plus ( v \\ @ ; _=minus -> no ; _=plus -> (yes v) ; . -> other ) @)",
            "((quote (a (b))) ( e \\ @ ; (_=quote x) -> x ; . -> e ) @)",
            "((a) ( v \\ @ ; () -> none ; (x y) -> two ; (x) -> (one x) ; . -> v ) @)",
            "((a (b c d) e) ( v \\ @ ; (x (y ys=..) z) -> ys (z x) y ; . -> v ) @)",
            "((a b) ( v \\ @ ; (x=..) -> x (x) ; . -> v ) @)",
            // `\` by itself, and a function that remembers a name.
            "((s s s) ( v \\ @ ; () -> zero ; (_ r=..) -> (r) \\ @ ; . -> v ) @)",
            "((b) (a) ( x \\ @ ; (y) -> ( z \\ @ ; (w) -> (y w z) ; . -> z ) ; . -> x ) @ @)",
            // A pattern that fails must not match its own parts to the values.
            "((a b c d) ( v \\ @ ; (_=q x) -> bad ; . -> good ) @)",
            // Two numbers made of `s`, multiplied.
            "(((s s) (s s s)) ( v \\ @ ; (() n) -> () ; ((_ m=..) (n=..)) -> ((m) (n)) \\ @ \
              ( l \\ @ ; (l=..) -> (n l) ; . -> l ) @ ; . -> v ) @)",
        ] {
            for (file, name) in [(RATIFY, "ratify"), (SELF, "self")] {
                let interpreted = result_with(file, &format!("({code} {name} @) @"));
                assert_eq!(interpreted, result(&format!("{code} @")), "{name}: {code}");
            }
        }
        let nothing_fits = read(&format!("{} (a ( v \\ @ ; _=b -> v ) @) ratify @", definitions(RATIFY))).unwrap();
        assert!(run(nothing_fits).unwrap_err().message.contains("nothing fits a"));
    }

    /// `ratify-in-lisp.ry` runs the same programs as `ratify.ry`.
    #[test]
    fn ratify_in_lisp() {
        let library = format!("{}{}", definitions(LISP), IN_LISP.replace("//!", "//"));
        for code in [
            "((a) ( v \\ @ ; (x) -> (x (x x)) ; . -> v ) @)",
            "(plus ( v \\ @ ; _=minus -> no ; _=plus -> (yes v) ; . -> other ) @)",
            "((a (b c d) e) ( v \\ @ ; (x (y ys=..) z) -> (ys (z x) y) ; . -> v ) @)",
            "(((a) c) ( v \\ @ ; (() y) -> y ; . -> v ) @)",
            "((b) (a) ( x \\ @ ; (y) -> ( z \\ @ ; (w) -> (y w z) ; . -> z ) ; . -> x ) @ @)",
            "((a b c d) ( v \\ @ ; (_=q x) -> bad ; . -> good ) @)",
            "(((a b) (c d)) ( v \\ @ ; (() y) -> y ; ((x xs=..) y) -> ((xs) y) \\ @ \
              ( l \\ @ ; (l=..) -> (x l) ; . -> l ) @ ; . -> v ) @)",
        ] {
            // Every symbol becomes a word, which is what Lisp has.
            let as_words: Vec<Item> = read(code).unwrap().into_iter().map(|item| match &item.token {
                Token::Symbol(symbol) => Item::new(Token::Word(symbol.text().into()), item.at),
                Token::Semicolon => Item::new(Token::Word(";".into()), item.at),
                _ => item,
            }).collect();
            let program = format!("{library} ratify-in-lisp @ {} on-lisp @", write(&as_words));
            assert_eq!(write(&run(read(&program).unwrap()).unwrap()), result(&format!("{code} @")), "{code}");
        }
    }

    #[test]
    fn going_back() {
        let back = |code: &str| result_with(TWO_WAY, code);
        assert_eq!(back("(1 2) swap <-> @"), "( ( 2 1 ) )");
        assert_eq!(back("(1 1) dup <-> @ (1 2) dup <-> @"), "( ( 1 ) ) ( )");
        assert_eq!(back("(341) line <-> @"), "( )");
        assert_eq!(back("(340) line <-> @ (-20) line <-> @"), "( ( 20 ) ) ( ( -20 ) )");
        assert_eq!(back("((s (s 0))) add <-> @"), "( ( 0 ( s ( s 0 ) ) ) ( ( s 0 ) ( s 0 ) ) ( ( s ( s 0 ) ) 0 ) )");
        assert_eq!(back("((a b)) append <-> @"), "( ( ( ) ( a b ) ) ( ( a ) ( b ) ) ( ( a b ) ( ) ) )");
        assert_eq!(back("((1 2 + 3 4 - *)) postfix <-> @"), "( ( ( ( 1 + 2 ) * ( 3 - 4 ) ) ) )");
        assert_eq!(back("((1 2 + *)) postfix <-> @"), "( )");
        // A result that nothing gives, or too many results.
        assert_eq!(back("(0) next <-> @ () next <-> @ ((s 0) 1) next <-> @"), "( ) ( ) ( )");
        // Without a name, with `\\ @`, and from inside a function.
        assert_eq!(back("((s 0)) ( n \\ @ <-> (s n) ) <-> @"), "( ( 0 ) )");
        assert_eq!(back("((s (s 0))) ( n \\ @ ; 0 <-> 0 ; (_=t m) <-> m \\ @ next @ ; . -> {no} ?! @ ) <-> @"), "( ( ( t ( t 0 ) ) ) )");
        assert_eq!(back("( n before @ -> (n) next <-> @ ) -> @ (s (s 0)) before @"), "( ( ( s 0 ) ) )");
        // The inputs have to lead to the arm that was undone, and be of the right type.
        assert_eq!(back("( x f @ ; 1 <-> a ; n <-> (n b) ) -> @ (a) f <-> @ ((1 b)) f <-> @ ((2 b)) f <-> @"), "( ( 1 ) ) ( ) ( ( 2 ) )");
        assert_eq!(back("( n:[0 .. 5] up @ <-> n 1 + @ ) -> @ (3) up <-> @ (9) up <-> @"), "( ( 2 ) ) ( )");
        assert_eq!(back("( l ends @ ; (f m=.. l) <-> (l m f) ; (x=.) <-> (x) ; . -> {no} ?! @ ) -> @ \
            ((1 2 3 4)) ends <-> @ (()) ends <-> @ ((1)) ends <-> @"), "( ( ( 4 2 3 1 ) ) ) ( ( ( ) ) ) ( ( ( 1 ) ) )");
        assert_eq!(back("( v f @ ; _=yes <-> {no} ; (_=#(a) _=x) <-> x ; . -> {} ?! @ ) -> @ ({no}) f <-> @ (x) f <-> @"),
            "( ( yes ) ) ( ( ( ( a ) x ) ) )");
    }

    /// Runs functions forwards on every small input, and then back. What went in
    /// has to be among the answers, and every answer has to lead to the same result.
    #[test]
    fn forwards_and_backwards_agree() {
        let nats = ["0", "(s 0)", "(s (s 0))", "(s (s (s 0)))"];
        let lists = ["()", "(a)", "(b a)", "(a (b) a)", "(a a a a)"];
        let sums = ["1", "(1 + 2)", "((1 - 2) * 1)", "(1 - (2 * 1))", "((1 + 1) + (1 + 1))"];
        let pairs = |values: &[&str]| -> Vec<String> {
            values.iter().flat_map(|a| values.iter().map(move |b| format!("{a} {b}"))).collect()
        };
        let singles = |values: &[&str]| values.iter().map(|value| value.to_string()).collect::<Vec<_>>();
        for (name, inputs) in [
            ("swap", pairs(&lists)), ("add", pairs(&nats)), ("append", pairs(&lists)), ("dup", singles(&lists)),
            ("postfix", singles(&sums)), ("line", singles(&["0", "-7", "123456789012345678901234567890"])),
        ] {
            for input in inputs {
                let given = result_with(TWO_WAY, &format!("({input} {name} @) @"));
                let answers = result_with(TWO_WAY, &format!("{given} {name} <-> @"));
                let answers = read(&answers).unwrap();
                let answers = split_values(inside(&answers, Bracket::Round).unwrap());
                let input = read(&format!("({input})")).unwrap();
                assert_eq!(answers.iter().filter(|answer| **answer == &input[..]).count(), 1, "{name} {given}");
                for answer in answers {
                    let inner = write(inside(answer, Bracket::Round).unwrap());
                    assert_eq!(result_with(TWO_WAY, &format!("({inner} {name} @) @")), given, "{name} {inner}");
                }
            }
        }
    }

    #[test]
    fn mistakes_with_two_way_arms() {
        for (code, message) in [
            ("( x f @ <-> y ) -> @", "`x` is not on the right"),
            ("( x f @ ; y <-> x y ) -> @", "`x` is a name from the head"),
            ("( x f @ ; _ <-> 1 ) -> @", "cannot ignore a value"),
            ("( x f @ ; . <-> x ) -> @", "has to name its inputs"),
            ("( x f @ ; w=(a) <-> a w ) -> @", "only `_` can have a value"),
            ("( x f @ ; (r=..) <-> r ) -> @", "has to be in a list"),
            ("( x f @ ; (r=..) <-> (r) (r) ) -> @", "only be used once"),
            ("( x <a := 1> f @ <-> x ) -> @", "with slots"),
            ("( x f @ <-> x x + @ ) -> @", "written out"),
            ("( x f @ <-> x 0 * @ ) -> @", "written out"),
            ("( x f @ <-> (x) ! @ ) -> @", "cannot be undone"),
            ("( x f @ <-> x (x) @ ) -> @", "only call functions by name"),
            ("( x f @ <-> ( y \\ @ -> x ) ) -> @", "cannot give a function"),
            ("( x f @ ; 0 <-> 1 ) -> @", "does not cover"),
            ("( x f @ -> x ) -> @ (1) f <-> @", "only goes one way"),
            ("( x f @ <-> x g @ ) -> @ (1) f <-> @", "no function called `g`"),
            ("( x f @ <-> x f @ ) -> @ (1) f <-> @", "come to an end"),
            ("(5) + <-> @", "cannot go back by itself"),
            ("( x f @ <-> x ) -> @ 5 f <-> @", "give it a list of its results"),
            ("(1) nope <-> @", "no function called `nope`"),
            ("1 <-> @", "needs a function"),
        ] {
            let found = error(code);
            assert!(found.contains(message), "{code}: {found}");
        }
    }

    /// Programs for the interpreter that can run itself.
    const FOR_SELF: [&str; 5] = [
        "(a (b @) b)",
        "((a b) ( v \\ @ ; () -> 1 ; (x r=..) -> (r x) ; . -> v ) @)",
        "(( v pair @ ; x -> (x x) ) -> @ q pair @ pair @)",
        "((2 3 + @) @ 4)",
        "((->) ( v \\ @ ; (_=#->) -> yes ; . -> v ) @)",
    ];

    /// The source of the interpreter, without its documentation, and a program that
    /// takes some code from the stack and runs it.
    fn self_source() -> String {
        let source = write(&read(definitions(SELF)).unwrap());
        // `self` is a function without arms, which is not in the part that it runs.
        source.replace("( code self @ -> ( code ( ) ( ) ) run @ go @ ) -> @", "( code self @ ; . -> ( code ( ) ( ) ) run @ go @ ) -> @")
    }

    #[test]
    fn a_ratify_that_runs_itself() {
        let source = self_source();
        for code in FOR_SELF {
            let expected = result(&format!("{code} @"));
            assert_eq!(result_with(SELF, &format!("({code} self @) @")), expected, "{code}");
            // The same again, on the interpreter running on itself.
            assert_eq!(result_with(SELF, &format!("({code} ({source} self @) self @) @")), expected, "itself: {code}");
        }
        // A list with a `;` has to come from outside.
        let code = "( v \\ @ ; (a ; r=..) -> (r) ; . -> v ) @";
        assert_eq!(result_with(SELF, &format!("(1 ; 2 @ ; 3) ({code}) self @")), "( 2 @ ; 3 )");
        assert_eq!(result_with(SELF, &format!("(1 ; 2 @ ; 3) ({code}) ({source} self @) self @")), "( 2 @ ; 3 )");
        let joined = result_with(SELF, &format!("(((a b) (c d)) ( v \\ @ ; (() y) -> y \
            ; ((x xs=..) y) -> ((xs) y) \\ @ ( l \\ @ ; (l=..) -> (x l) ; . -> l ) @ ; . -> v ) @) ({source} self @) self @"));
        assert_eq!(joined, "( a b c d )");
        assert_eq!(write(&run(read(SELF).unwrap()).unwrap()), "( a b c d )");
    }

    /// A function in a function in a function. Each holds the one before as a single
    /// item, so this is neither slow nor too deep.
    #[test]
    fn long_chains_of_functions_are_fine() {
        let chain = "( f n deepen @ ; _ 0 -> f ; . -> ( x \\ @ ; 0 -> n ; . -> x f @ ) n 1 - @ deepen @ ) -> @ ";
        assert_eq!(result(&format!("{chain} 0 done 30000 deepen @ @")), "1");
        assert_eq!(result(&format!("{chain} 7 ( x \\ @ -> (x end) ) 300 deepen @ @")), "( 7 end )");
    }

    /// The point of these interpreters is how short they are. A bracket, a word and
    /// a symbol each count as one. The Ratify versions include everything that they
    /// define, such as `car`, and the Lisp ones get those for nothing.
    #[test]
    fn the_sizes_of_the_interpreters() {
        let size = |file: &str, names: &[&str]| -> usize {
            let items = read(file).unwrap();
            let is_named = |value: &&[Item]| inside(value, Bracket::Round).is_some_and(|inner| {
                let call = inner.iter().position(|item| item.token == Token::Symbol(Symbol::Call));
                call.is_some_and(|call| call > 0 && matches!(&inner[call - 1].token, Token::Word(name) if names.contains(&&**name)))
            });
            split_values(&items).into_iter().filter(is_named).map(|value| value.len() + 2).sum()
        };
        // What a name for the Lisp programs adds: `( name @ -> ... ) -> @`
        let as_data = 7;
        let sizes = [
            size(BYRD, &["eval"]),
            size(BYRD, &["byrd-in-lisp"]) - as_data,
            size(BYRD, &["run-small"]),
            size(LISP, &["atom", "eq", "car", "cdr", "cons", "eval"]),
            size(LISP, &["lisp-in-lisp"]) - as_data,
            size(RATIFY, &["run", "try", "match"]),
            size(IN_LISP, &["ratify-in-lisp"]) - as_data,
            size(SELF, &["look", "match", "skip", "go", "run"]),
        ];
        assert_eq!(sizes, [69, 119, 105, 355, 577, 460, 841, 711]);
    }

    #[test]
    fn functions_without_a_name() {
        assert_eq!(result("5 ( n \\ @ -> n n * @ ) @"), "25");
        assert_eq!(result("( \\ @ -> 5 ) @"), "5");
        assert_eq!(result("5 ( n=0 \\ @ ? [zero ; n 1 - @ \\ @] ) @"), "zero");
        assert_eq!(result("5 ( n <acc := 1> \\ @ ; 0 -> acc ; . -> n 1 - @ <n acc * @> \\ @ ) @"), "120");
        assert_eq!(result("5 <2> ( n <acc := 1> \\ @ -> n acc * @ ) @"), "10");
        // It can be kept, and `-> @` checks it first.
        assert_eq!(result("4 ( n \\ @ -> n n * @ ) -> @ @"), "16");
        assert!(error("( n \\ @ ; 0 -> 1 ) -> @").contains("does not cover"));
        assert!(error("1 ( n:[0] \\ @ -> 1 ) @").contains("has to be a"));
        // Types are looked up where it is called.
        assert_eq!(result("( bit @ -> [0 1] ) -> @ 1 ( b:bit \\ @ -> (b) ) @"), "( 1 )");
        // `\` is the nearest function around it, with or without a name, even in a list.
        assert_eq!(result("( n f @ ; 0 -> () ; . -> (n (n 1 - @ \\ @) @) ) -> @ 2 f @"), "( 2 ( n 1 - @ f @ ) @ )".replace("n 1", "2 1"));
        assert_eq!(result("(1 (2 (3 4)) 5) ( t \\ @ ; (x r=..) -> x \\ @ (r) \\ @ + @ ; () -> 0 ; . -> t ) @"), "15");
        // A function can be made with what another was given.
        assert_eq!(result("( n adder @ -> ( x \\ @ -> x n + @ ) ) -> @ 3 5 adder @ @"), "8");
        assert_eq!(result("x ( v \\ @ -> ( x \\ @ -> (x v) ) ) @ 1 swap @ @"), "( 1 x )");
        assert_eq!(result("(a b) ( v \\ @ -> (a b) ( x \\ @ ; _=#v ? [same other] ) @ ) @"), "same");
        assert!(error("\\ @").contains("isn't in one"));
        assert!(error("( x \\ @ ) -> @").contains("needs a `->`"));
        assert_eq!(result("5000 ( n \\ @ ; 0 -> done ; . -> n 1 - @ \\ @ ) @"), "done");
    }

    #[test]
    fn results_instead_of_errors() {
        let half = "( n half @ ; 6 -> (ok 3) ; 8 -> (ok 4) ; 4 -> (ok 2) ; . -> (error (n is odd)) ) -> @ ";
        assert_eq!(result(&format!("{half} 8 half @ half then @")), "( ok 2 )");
        assert_eq!(result(&format!("{half} 6 half @ half then @ half then @")), "( error ( 3 is odd ) )");
        assert_eq!(result(&format!("{half} 6 half @ ( n \\ @ -> (ok (n n)) ) then @")), "( ok ( 3 3 ) )");
    }

    /// What a web page does: a few steps at a time, and a line when there is one.
    #[test]
    fn a_program_can_be_paused() {
        let program = "{name? } ! @ line ! @ {hi } ! @ ! @ line ! @ ( n f @ ; 0 -> () ; . -> n 1 - @ f @ ) -> @ 100 f @";
        let mut session = Session::default();
        let mut machine = session.start(read(program).unwrap());
        let (mut printed, mut pauses) = (String::new(), 0);
        let mut lines = vec![None, Some("Ada")];
        loop {
            let progress = machine.run(3).unwrap();
            printed.push_str(&machine.take_printed());
            match progress {
                Progress::More => pauses += 1,
                Progress::WantsLine => machine.give_line(lines.pop().expect("it asks twice")),
                Progress::Done => break,
            }
        }
        assert!(session.stack.is_empty(), "nothing changes before the end");
        session.finish(machine);
        assert_eq!((write(&session.stack.concat()), printed.as_str()), ("end ( )".into(), "name? hi Ada"));
        assert!(pauses > 100);

        // One that never ends can simply be dropped.
        let mut machine = session.start(read("( f @ -> f @ ) -> @ f @").unwrap());
        assert!(matches!(machine.run(10_000), Ok(Progress::More)));
    }

    /// Every line that a program goes through, with the next call in `[ ]`.
    fn lines(code: &str) -> Vec<String> {
        let mut machine = Session::default().start(read(code).unwrap());
        let (mut lines, mut seen) = (Vec::new(), None);
        loop {
            if machine.is_settled() && seen != Some(machine.changes()) {
                seen = Some(machine.changes());
                assert_eq!(seen, Some(lines.len()), "no line is skipped");
                let Line { before, next, after, .. } = machine.line();
                let next = if next.is_empty() { next } else { format!("[{next}]") };
                lines.push([before, next, after].into_iter().filter(|part| !part.is_empty()).collect::<Vec<_>>().join(" "));
            }
            match machine.run(1) {
                Ok(Progress::More) => {}
                Ok(Progress::WantsLine) => machine.give_line(Some("Ada")),
                Ok(Progress::Done) | Err(_) => return lines,
            }
        }
    }

    #[test]
    fn a_program_as_lines() {
        assert_eq!(lines("1 2 3 + @ * @"), ["1 2 3 [+ @] * @", "1 5 [* @]", "5"]);
        assert_eq!(lines("( n f @ ; 0 -> 1 ; . -> n n 1 - @ f @ * @ ) -> @ 2 f @")[1..], [
            "2 [f @]", "2 2 1 [- @] f @ * @", "2 1 [f @] * @", "2 1 1 1 [- @] f @ * @ * @",
            "2 1 0 [f @] * @ * @", "2 1 1 [* @] * @", "2 1 [* @]", "2",
        ]);
        // Lists and contexts run in place.
        assert_eq!(lines("x (1 1 + @ y) @ z"), ["x ( 1 1 [+ @] y ) @ z", "x ( 2 y [) @] z", "x ( 2 y ) z"]);
        assert_eq!(lines("( n <a := 1 ; b := 2> f @ -> (n a b) ) -> @ 0 <b := 3 4 + @> f @")[1..], [
            "0 < b := 3 4 [+ @] > f @", "0 < b := 7 > [f @]",
            "0 < a := 1 ; b := 7 > [f @]", "( 0 1 7 )",
        ]);
        assert_eq!(lines("5 ( n \\ @ -> n n ) @"), ["5 ( n \\ @ -> n n ) [@]", "5 5"]);
        // Looking up a type is part of the definition.
        assert_eq!(lines("( bool @ -> [t f] ) -> @ ( x:bool g @ -> x ) -> @ t g @").len(), 4);
        assert_eq!(lines("line ! @ -> -> @"), ["line [! @] -> -> @", "{Ada} -> [-> @]", "Ada"]);
        // The last line before an error is the one with the mistake.
        assert_eq!(lines("1 1 + @ x + @"), ["1 1 [+ @] x + @", "2 x [+ @]"]);
        // A long line is cut off on both sides.
        let long = lines(&format!("{0} 1 1 + @ {0}", "a ".repeat(1_000))).remove(0);
        assert!(long.starts_with("\u{2026} a") && long.contains("1 1 [+ @] a") && long.ends_with("\u{2026}") && long.len() < 1_000);
    }

    #[test]
    fn stepping_over_a_call() {
        let mut machine = Session::default().start(read("( n f @ ; 0 -> 1 ; . -> n n 1 - @ f @ * @ ) -> @ 4 f @ 1 + @").unwrap());
        let mut until = |count: usize, goal: Option<Left>| -> (String, usize, Left) {
            while !(machine.is_settled() && machine.changes() >= count && goal.as_ref().is_none_or(|goal| machine.has_reached(goal))) {
                machine.run(1).unwrap();
            }
            let Line { before, next, .. } = machine.line();
            (format!("{before} [{next}]"), machine.changes(), machine.after_next_call())
        };
        let (line, _, left) = until(1, None);
        assert_eq!(line, "4 [f @]");
        let (line, changes, _) = until(2, Some(left));
        assert_eq!((line.as_str(), changes), ("24 1 [+ @]", 14));
    }

    #[test]
    fn errors() {
        assert_eq!(error("1\n{oh no} ?! @"), "line 2, column 9: oh no");
        assert_eq!(error("(x is 5) ?! @"), "line 1, column 10: x is 5");
        assert!(error("( x ?! @ -> x ) -> @").contains("built in"));
    }

    #[test]
    fn functions_without_arms() {
        assert_eq!(result("( n square @ -> n n * @ ) -> @ 5 square @"), "25");
        assert_eq!(result("( a b drop2 @ ) -> @ 1 2 3 drop2 @"), "1");
        assert_eq!(result("( _=.. cls @ ) -> @ 1 (2) 3 cls @ 4"), "4");
        assert_eq!(result("( n <by := 1> up @ -> n by + @ ) -> @ 5 up @ 5 <3> up @"), "6 8");
        // The first `->` is the head's own. The rest are part of the result.
        assert_eq!(result("( v set @ -> ( b @ -> v ) -> @ ) -> @ 7 set @ b @"), "7");
        assert_eq!(result("( bit @ -> [0 1] ) -> @ ( b:bit f @ -> (b) ) -> @ 1 f @"), "( 1 )");
        assert!(error("( b:[0 1] f @ -> b ) -> @ 2 f @").contains("has to be a"));
    }

    #[test]
    fn slot_mistakes() {
        assert!(library_error("<1 ; 2 ; 3 ; 4> abc @").contains("fills 4 slots, but the function has 3"));
        assert!(library_error("<a := 1 ; 2> abc @").contains("cannot follow one filled by name"));
        assert!(library_error("<1 ; a := 2> abc @").contains("filled twice"));
        assert!(library_error("<z := 1> abc @").contains("no slot called `z`"));
        assert!(library_error("<1 2> abc @").contains("one value"));
        assert!(library_error("<.> abc @").contains("not built yet"));
        assert!(error("( _=.. cls @ ; . -> ) -> @ ( <a := cls @> f @ ; . -> a ) -> @ f @").contains("one value"));
        // What fills a slot can't see the slot's name.
        assert_eq!(run_with_library("( s=.. all @ ; . -> (s) ) -> @ <c := 5 all @> abc @").map(|stack| write(&stack)).unwrap(),
            "( 3 2 ( 5 ) )");
        assert!(library_error("5 <1> dup @").contains("fills 1 slots, but the function has 0"));
        assert!(library_error("<1> 5 swap @").contains("right before the name"));
        assert!(error("( <a> f @ ; . -> a ) -> @").contains("name and a default"));
        assert!(error("( <a := 1> x f @ ; . -> a ) -> @").contains("go right before"));
        assert!(error("( x <a := x> f @ ; . -> a ) -> @").contains("cannot use the function's inputs"));
        assert!(error("( a <a := 1> f @ ; . -> a ) -> @").contains("`a` twice"));
    }

    #[test]
    fn functions_defined_in_a_list_stay_there() {
        assert_eq!(result("((x id @ ; . -> x) -> @ 5 id @) @"), "( 5 )");
        assert!(error("((x id @ ; . -> x) -> @) @ 5 id @").contains("no function called `id`"));
    }

    #[test]
    fn long_loops_and_deep_lists_are_fine() {
        assert_eq!(result("3000 count-down @"), "done");
        assert_eq!(result("a 5000 wrap @ 5000 unwrap @"), "a");
    }

    #[test]
    fn definitions_are_checked() {
        assert!(error("(x f @ ; 0 -> a) -> @").contains("does not cover every input"));
        assert!(error("(0 f @) -> @").contains("can only match if it ends in"));
        assert!(error("(x f @ -> x ; . -> x) -> @").contains("can never run"));
        assert!(error("(x f @ ; flase -> a ; . -> b) -> @").contains("can never run"));
        assert!(error("(x f @ ; a b -> a) -> @").contains("2 patterns, but the function has 1"));
        assert!(error("(x f @ ; . a) -> @").contains("needs `->` or `?`"));
        assert!(error("(x x f @ ; . -> a) -> @").contains("`x` twice"));
        assert!(error("(f) -> @").contains("starts with its inputs"));
    }

    #[test]
    fn calls_are_checked() {
        assert_eq!(error("1\n  nope @"), "line 2, column 3: there is no function called `nope`");
        assert!(error("(a b f @ ; . -> a) -> @ 1 f @").contains("needs 2 inputs, but only 1"));
        assert!(error("@").contains("nothing here"));
        assert!(error("(x f @ ; . -> (x f @) @) -> @ 1 f @").contains("deep"));
    }

    /// Runs 200,000 programs made of random pieces. Most are nonsense; the
    /// point is that nonsense gives an error and never a crash.
    #[test]
    fn nonsense_never_crashes() {
        let pieces = [
            "(", "(", ")", ")", ";", ";", "->", "->", "@", "@", "-> @", ") -> @", "x", "f", "f @",
            "( x f @ ;", "( x <s := 1> f @ ;", ". ->", "0", "=", "_", "..", "(f r=..)", "r", "<", ">",
            "<1>", "<s := x>", ":=", "+ @", "[", "]", "?", "? [x x]", "n=0", "x=.", "x:[0 1]", "( x:[0 1] f @ ;", "( f @ ;", "x:f", "[0 1]", "x:[1 ..]", "x:[.. #s]", "[0 ..]", "[0 (s n:f)]", "? :f", ":f", "{a}", "_={a}", "-> -> @", "( v=. f @ ;", "( s=.. f @ ;", "( x v=. <s := 1> f @ ;", "; ->", "( x \\ @ ;", "( v \\ @ ->", ") @", "\\ @", "?! @", "_=@", "_=->", "_=#..", "_=;", "<-> @", "f <-> @", "( x f @ <->", "; x <->", "(x) f <-> @", "(a ; b=..)", "(_=\\ ; _)", "( x f @ ->", "( v:[0 1]=.. f @ ;", "x:[0 1]=.", "x:[0 1]=..", "<0>", "<s := 0>", "s=..", "! @", "line", "// x\n", "/* x */", "<->", ":", "\\", "#", "#x", ".",
        ];
        let mut random: u32 = 1;
        let mut finished = 0;
        for _ in 0..200_000 {
            let mut program = String::new();
            for _ in 0..12 {
                random ^= random << 13;
                random ^= random >> 17;
                random ^= random << 5;
                program.push_str(pieces[random as usize % pieces.len()]);
                program.push(' ');
            }
            let Ok(items) = read(&program) else { continue };
            let mut machine = Machine::new(items, Vec::new(), Functions::new());
            if let Ok(Progress::Done) = machine.run(100) {
                finished += 1;
            }
        }
        assert!(finished > 100, "only {finished} programs finished");
    }
}

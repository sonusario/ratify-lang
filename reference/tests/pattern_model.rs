//! A second, much simpler pattern matcher, to compare the real one with.
//!
//! It is written from the rules in WALKTHROUGH.md and shares no code with the interpreter.
//! It sees only whole values, and knows nothing about unknowns. Definitions are made up as
//! trees, so nothing is read back from text either. The comparison has two parts:
//!
//! - For a row of inputs, a program has to pick the arm that the model picks.
//! - If the checker accepts a definition, the model has to find an arm for every row that
//!   is tried. If it refuses one, the model has to find a row that shows why.
//!
//! `RATIFY_MODEL_RUNS` and `RATIFY_MODEL_SEED` change how many are made and which. With
//! `RATIFY_MODEL_SHOW`, it prints what is complete but could not be checked.

use ratify_reference::evaluate::Session;
use ratify_reference::reader::{read, write, Error};
use std::collections::HashMap;

#[derive(Clone, Debug, PartialEq)]
enum Val {
    Word(String),
    List(Vec<Val>),
}

#[derive(Clone, Debug)]
enum Type {
    Set(Vec<Val>),
    /// Each end is a word, or open.
    Range(Option<String>, Option<String>),
    /// `[#name ..]`
    From(String),
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Takes {
    One,
    Optional,
    Rest,
}

#[derive(Clone, Debug)]
enum Test {
    Anything,
    Is(Val),
    SameAs(String),
    List(Vec<Part>),
}

/// An input in a head, or a pattern.
#[derive(Clone, Debug)]
struct Part {
    name: Option<String>,
    takes: Takes,
    of_type: Option<Type>,
    test: Test,
}

struct Arm {
    inputs: Vec<Part>,
    /// The place of each slot that has a pattern, in the order of writing.
    slots: Vec<(usize, Part)>,
}

struct Definition {
    head: Vec<Part>,
    arms: Vec<Arm>,
}

type Names = HashMap<String, Vec<Val>>;

// ---------------------------------------------------------------------------
// The rules
// ---------------------------------------------------------------------------

fn number(word: &str) -> Option<i64> {
    word.parse::<i64>().ok().filter(|number| number.to_string() == word)
}

fn letter(word: &str) -> Option<char> {
    let mut letters = word.chars();
    letters.next().filter(|_| letters.next().is_none())
}

fn in_range(from: Option<&str>, to: Option<&str>, word: &str) -> bool {
    fn between<T: PartialOrd>(read: impl Fn(&str) -> Option<T>, from: Option<&str>, to: Option<&str>, word: &str) -> Option<bool> {
        let from = match from { Some(end) => Some(read(end)?), None => None };
        let to = match to { Some(end) => Some(read(end)?), None => None };
        Some(read(word).is_some_and(|it| from.is_none_or(|from| from <= it) && to.is_none_or(|to| it <= to)))
    }
    between(number, from, to, word).or_else(|| between(letter, from, to, word)).unwrap_or(false)
}

fn belongs(val: &Val, of_type: &Type, names: &Names) -> bool {
    match (of_type, val) {
        (Type::Set(all), _) => all.contains(val),
        (Type::Range(from, to), Val::Word(word)) => in_range(from.as_deref(), to.as_deref(), word),
        (Type::From(name), Val::Word(word)) => match names.get(name).map(Vec::as_slice) {
            Some([Val::Word(from)]) => in_range(Some(from), None, word),
            _ => false,
        },
        _ => false,
    }
}

/// How many values each part gets. A `.` takes one if there is one to spare, and if it
/// belongs. Parts before a `..` go first, from the left, and then those after it, from the
/// right. `typed` is false for a head, where a type is a promise and not a choice.
fn share(parts: &[Part], vals: &[Val], typed: bool) -> Option<Vec<usize>> {
    let mut spare = vals.len().checked_sub(parts.iter().filter(|part| part.takes == Takes::One).count())?;
    let rest = parts.iter().position(|part| part.takes == Takes::Rest).unwrap_or(parts.len());
    let mut given = vec![1; parts.len()];
    let (mut left, mut right) = (0, vals.len());
    let order: Vec<(usize, bool)> = (0..rest).map(|part| (part, true)).chain((rest + 1..parts.len()).rev().map(|part| (part, false))).collect();
    for (part, from_left) in order {
        if parts[part].takes == Takes::Optional {
            let wanted = spare > 0 && {
                let val = &vals[if from_left { left } else { right - 1 }];
                !typed || parts[part].of_type.as_ref().is_none_or(|of_type| belongs(val, of_type, &Names::new()))
            };
            given[part] = usize::from(wanted);
            spare -= usize::from(wanted);
        }
        if from_left { left += given[part] } else { right -= given[part] }
    }
    if rest < parts.len() {
        given[rest] = right - left;
    } else if left != right {
        return None;
    }
    Some(given)
}

fn fits_row(parts: &[Part], vals: &[Val], names: &mut Names) -> bool {
    let Some(given) = share(parts, vals, true) else { return false };
    let mut vals = vals.iter();
    parts.iter().zip(given).all(|(part, count)| {
        let own: Vec<Val> = vals.by_ref().take(count).cloned().collect();
        let fits = own.iter().all(|val| {
            part.of_type.as_ref().is_none_or(|of_type| belongs(val, of_type, names)) && match &part.test {
                Test::Anything => true,
                Test::Is(wanted) => val == wanted,
                Test::SameAs(name) => names.get(name).is_some_and(|earlier| *earlier == [val.clone()]),
                Test::List(inner) => match val {
                    Val::List(vals) => fits_row(inner, vals, names),
                    Val::Word(_) => false,
                },
            }
        });
        if let (true, Some(name)) = (fits, &part.name) {
            names.insert(name.clone(), own);
        }
        fits
    })
}

impl Definition {
    /// The arm that a call gets to. The error is a call that the head doesn't allow.
    fn choose(&self, row: &[Val], slots: &[Val]) -> Result<Option<usize>, ()> {
        let given = share(&self.head, row, false).ok_or(())?;
        let (mut names, mut vals) = (Names::new(), row.iter());
        for (input, count) in self.head.iter().zip(given) {
            let own: Vec<Val> = vals.by_ref().take(count).cloned().collect();
            if !own.iter().all(|val| input.of_type.as_ref().is_none_or(|of_type| belongs(val, of_type, &names))) {
                return Err(());
            }
            names.extend(input.name.clone().map(|name| (name, own)));
        }
        Ok(self.arms.iter().position(|arm| {
            let mut names = names.clone();
            fits_row(&arm.inputs, row, &mut names) && arm.slots.iter().all(|(place, part)| {
                fits_row(std::slice::from_ref(part), &slots[*place..=*place], &mut names)
            })
        }))
    }
}

// ---------------------------------------------------------------------------
// Writing it down
// ---------------------------------------------------------------------------

fn show(val: &Val) -> String {
    match val {
        Val::Word(word) => word.clone(),
        Val::List(vals) => format!("({})", show_all(vals)),
    }
}

fn show_all(vals: &[Val]) -> String {
    vals.iter().map(show).collect::<Vec<_>>().join(" ")
}

fn show_part(part: &Part) -> String {
    let name = part.name.as_deref().unwrap_or("_");
    let of_type = match &part.of_type {
        None => String::new(),
        Some(Type::Set(all)) => format!(":[{}]", show_all(all)),
        Some(Type::Range(from, to)) => format!(":[{} .. {}]", from.as_deref().unwrap_or(""), to.as_deref().unwrap_or("")),
        Some(Type::From(name)) => format!(":[#{name} ..]"),
    };
    let end = match (part.takes, &part.test) {
        (Takes::Optional, _) => "=.".to_string(),
        (Takes::Rest, _) => "=..".to_string(),
        (Takes::One, Test::Anything) => String::new(),
        (Takes::One, Test::Is(Val::Word(word))) => format!("={word}"),
        (Takes::One, Test::Is(list)) => format!("=#{}", show(list)), // without `#`, the words in it are names
        (Takes::One, Test::SameAs(name)) => format!("=#{name}"),
        (Takes::One, Test::List(inner)) => format!("=({})", show_parts(inner)),
    };
    format!("{name}{of_type}{end}")
}

fn show_parts(parts: &[Part]) -> String {
    parts.iter().map(show_part).collect::<Vec<_>>().join(" ")
}

const SLOTS: [&str; 2] = ["s", "t"];

impl Definition {
    fn start(&self) -> String {
        let arms = self.arms.iter().enumerate().map(|(index, arm)| {
            let slots = arm.slots.iter().map(|(place, part)| format!("{} := {}", SLOTS[*place], show_part(part))).collect::<Vec<_>>();
            let slots = if slots.is_empty() { String::new() } else { format!("< {} >", slots.join(" ; ")) };
            format!("\n; {} {slots} -> arm-{index}", show_parts(&arm.inputs))
        });
        format!("( {} <s := 1 ; t := 2> f @{}", show_parts(&self.head), arms.collect::<String>())
    }
}

// ---------------------------------------------------------------------------
// Making them up
// ---------------------------------------------------------------------------

struct Random(u64);

impl Random {
    fn below(&mut self, limit: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 11) as usize % limit
    }

    fn one_in(&mut self, count: usize) -> bool {
        self.below(count) == 0
    }

    fn pick<T: Clone>(&mut self, from: &[T]) -> T {
        from[self.below(from.len())].clone()
    }
}

fn word(text: &str) -> Val {
    Val::Word(text.into())
}

/// The checker calls its unknowns `unknown 0` and so on. The first two stand for the slots.
const LIKE_UNKNOWN: &str = r"unknown\s2";

/// How many of the values can be mentioned in a definition. The others never are, so that
/// inputs can all differ.
const MENTIONED: usize = 11;

fn values() -> Vec<Val> {
    let mut all: Vec<Val> = ["-", "+", "0", "1", "2", "a", "b", LIKE_UNKNOWN].map(word).to_vec();
    all.extend([Val::List(vec![]), Val::List(vec![word("-")]), Val::List(vec![word("0"), word("1")])]);
    all.extend(["hello", "bye", "so", "-1", "10", "7", "z", "B", r"unknown\s3"].map(word));
    all
}

fn a_type(random: &mut Random) -> Type {
    let end = |word: &str| Some(word.to_string());
    let values = values();
    match random.below(9) {
        0 => Type::Range(end("0"), end("2")),
        1 => Type::Range(end("1"), None),
        2 => Type::Range(end("a"), end("b")),
        3 => Type::Range(None, end("1")),
        4 => Type::Range(end("0"), end("b")), // letters, and digits are letters too
        _ => Type::Set((0..1 + random.below(2)).map(|_| random.pick(&values[..MENTIONED])).fold(Vec::new(), |mut all, val| {
            if !all.contains(&val) { all.push(val) }
            all
        })),
    }
}

/// `names` are those that a `#` may ask for. What is in a list comes later than what is
/// in front of it, and a name is only used for one thing.
fn a_row(random: &mut Random, most: usize, deep: bool, names: &mut Vec<String>) -> Vec<Part> {
    let mut parts: Vec<Part> = Vec::new();
    for _ in 0..random.below(most + 1) {
        let kind = random.below(12);
        let takes = match kind {
            0..=2 => Takes::Optional,
            3..=5 if parts.iter().all(|part| part.takes != Takes::Rest) => Takes::Rest,
            _ => Takes::One,
        };
        let mut of_type = (if takes == Takes::One { random.one_in(5) } else { !random.one_in(3) }).then(|| a_type(random));
        if takes != Takes::Optional && random.one_in(12) && !names.is_empty() {
            of_type = Some(Type::From(random.pick(names)));
        }
        let test = match random.below(9) {
            _ if takes != Takes::One || of_type.is_some() => Test::Anything,
            0..=2 => Test::Is(random.pick(&values()[..MENTIONED])),
            3..=4 if !names.is_empty() => Test::SameAs(random.pick(names)),
            5 if !deep => Test::List(a_row(random, 2, true, names)),
            _ => Test::Anything,
        };
        let name = (!random.one_in(4)).then(|| format!("n{}", random.below(1 << 30)));
        names.extend(name.clone());
        parts.push(Part { name, takes, of_type, test });
    }
    parts
}

fn size(parts: &[Part]) -> (usize, usize) {
    let count = |takes| parts.iter().filter(|part| part.takes == takes).count();
    let least = count(Takes::One);
    (least, if count(Takes::Rest) > 0 { usize::MAX } else { least + count(Takes::Optional) })
}

fn a_definition(random: &mut Random) -> Definition {
    let mut head = Vec::new();
    for place in 0..1 + random.below(3) {
        let takes = match random.below(6) {
            0 => Takes::Optional,
            1 if head.iter().all(|part: &Part| part.takes != Takes::Rest) => Takes::Rest,
            _ => Takes::One,
        };
        let of_type = random.one_in(2).then(|| a_type(random));
        head.push(Part { name: Some(format!("h{place}")), takes, of_type, test: Test::Anything });
    }
    let names: Vec<String> = head.iter().filter_map(|part| part.name.clone()).collect();
    let arms = (0..1 + random.below(4)).map(|_| {
        let mut names = names.clone();
        // The numbers of inputs have to overlap, or it is an error of another kind.
        let inputs = loop {
            let mut more = names.clone();
            let inputs = a_row(random, 4, false, &mut more);
            let ((least, most), (from, to)) = (size(&inputs), size(&head));
            if least <= to && from <= most {
                names = more;
                break inputs;
            }
        };
        let mut places = vec![0, 1];
        if random.one_in(2) { places.reverse() }
        let slots = places.into_iter().filter_map(|place| {
            let mut more = names.clone();
            let part = random.one_in(8).then(|| a_row(random, 1, false, &mut more).pop()).flatten()?;
            // A slot holds one value.
            (part.takes == Takes::One).then(|| {
                names = more;
                (place, part)
            })
        }).collect();
        Arm { inputs, slots }
    }).collect();
    Definition { head, arms }
}

/// Rows to try: every short one, and some longer ones with few different values.
fn rows(random: &mut Random, definition: &Definition) -> Vec<(Vec<Val>, Vec<Val>)> {
    let all = values();
    let mut short: Vec<Vec<Val>> = vec![vec![]];
    // There are few of the shortest, so each gets other values in its slots several times.
    let mut from = 0;
    for _ in 0..3 {
        let to = short.len();
        for row in from..to {
            short.extend(all.iter().map(|val| [short[row].as_slice(), std::slice::from_ref(val)].concat()).collect::<Vec<_>>());
        }
        from = to;
    }
    for _ in 0..20 {
        short.extend_from_within(0..1 + all.len());
    }
    for _ in 0..2_500 {
        let some: Vec<Val> = (0..1 + random.below(5)).map(|_| random.pick(&all)).collect();
        let length = 3 + random.below(9);
        short.push((0..length).map(|_| random.pick(&some)).collect());
    }
    // A row that fits no head says nothing, so values for a typed one are put in their place.
    short.into_iter().map(|mut row| {
        if let Some(given) = share(&definition.head, &row, false) {
            let mut place = 0;
            for (input, count) in definition.head.iter().zip(given) {
                for val in &mut row[place..place + count] {
                    if let Some(of_type) = &input.of_type {
                        let allowed: Vec<Val> = all.iter().filter(|val| belongs(val, of_type, &Names::new())).cloned().collect();
                        if !allowed.contains(val) { *val = random.pick(&allowed) }
                    }
                }
                place += count;
            }
        }
        (row, vec![random.pick(&all), random.pick(&all)])
    }).collect()
}

fn setting(name: &str, usual: u64) -> u64 {
    std::env::var(name).ok().and_then(|value| value.parse().ok()).unwrap_or(usual)
}

#[test]
fn the_interpreter_and_the_checker_agree_with_a_simple_model() {
    let mut random = Random(setting("RATIFY_MODEL_SEED", 2027));
    let (mut accepted, mut refused, mut unused, mut unsure, mut needless, mut calls) = (0, 0, 0, 0, 0, 0);

    for _ in 0..setting("RATIFY_MODEL_RUNS", 250) {
        let definition = a_definition(&mut random);
        let start = definition.start();
        let rows = rows(&mut random, &definition);
        let chosen: Vec<_> = rows.iter().filter_map(|(row, slots)| Some((row, slots, definition.choose(row, slots).ok()?))).collect();
        let run = |session: &mut Session, code: &str| -> Result<String, Error> {
            session.stack.clear();
            session.run(read(code).unwrap(), &mut std::io::empty(), &mut std::io::sink())?;
            Ok(write(&session.stack.concat()))
        };
        // Every definition can be run with an arm at the end for what is left, except if
        // that one is never needed.
        let mut session = Session::default();
        let whole = run(&mut session, &format!("{start}\n) -> @"));
        let missing = chosen.iter().find(|(_, _, arm)| arm.is_none());
        let message = whole.as_ref().err().map(|error| error.message.clone()).unwrap_or_default();

        let works = if whole.is_ok() {
            accepted += 1;
            if let Some((row, slots, _)) = missing {
                panic!("accepted, but there is no arm for {} <{} ; {}>\n{start}", show_all(row), show(&slots[0]), show(&slots[1]));
            }
            true
        } else if message.contains("no arm for") || message.contains("does not cover") {
            refused += 1;
            assert!(missing.is_some(), "refused, but every row has an arm\n{start}\n{message}");
            run(&mut session, &format!("{start}\n; . -> extra ) -> @")).is_ok()
        } else if message.contains("could not check") {
            unsure += 1;
            needless += usize::from(missing.is_none());
            if missing.is_none() && std::env::var("RATIFY_MODEL_SHOW").is_ok() {
                println!("complete, but not checked: {start}");
            }
            run(&mut session, &format!("{start}\n; . -> extra ) -> @")).is_ok()
        } else {
            assert!(message.contains("can never run"), "{start}\n{message}");
            unused += 1;
            let arm = whole.unwrap_err().at.line - 2;
            assert!(chosen.iter().all(|(_, _, chosen)| *chosen != Some(arm)), "arm {arm} does run\n{start}\n{message}");
            false
        };
        if !works { continue }
        for _ in 0..30.min(chosen.len()) {
            let (row, slots, arm) = random.pick(&chosen);
            let call = format!("{} < {} ; {} > f @", show_all(row), show(&slots[0]), show(&slots[1]));
            let expected = arm.map_or("extra".to_string(), |arm| format!("arm-{arm}"));
            match run(&mut session, &call) {
                Ok(result) => assert_eq!(result, expected, "{start}\n{call}"),
                Err(error) => panic!("{start}\n{call}\n{error}"),
            }
            calls += 1;
        }
    }
    println!("{accepted} accepted, {refused} refused, {unused} with an unused arm, {unsure} unsure ({needless} of them complete), {calls} calls");
    assert!(accepted > 10 && refused > 100 && unused > 10 && calls > 1_000);
}

//! Checks a function's arms when it is defined: every possible input needs an
//! arm, and every arm needs an input that gets to it.
//!
//! The check runs the function's own matching on inputs that are not known
//! yet. Take a function on `n:nat` with the arms `0` and `(_=s m)`. The first
//! arm can't say yes or no until it is known which kind of nat `n` is. So `n`
//! is split into the alternatives of its type, and each is tried:
//!
//!     n    ->    0        fits the first arm
//!                (s ?)    fits the second arm, whatever ? is
//!
//! Values are only split when an arm asks, so this ends even though there are
//! infinitely many nats. An integer is split in the same way, into the part of
//! its range that an arm asks about, and what is below and above it.
//!
//! An input without a type is only split for a `.` with one, as in `s:[-]=. x`. What
//! the `.` doesn't take goes to `x`, so the same arm means two different things. One case
//! is a value that the `.` takes, and the other is one that it leaves.

use crate::function::{Arm, Choosing, Function, Right, Value};
use crate::pattern::Takes;
use crate::reader::{fail, write, Error, Item, Position, Token};
use crate::range::Range;
use crate::types::{fixed_range, Key, Piece, Types, Unknown, Unknowns, Unsure};
use std::collections::{HashMap, HashSet, VecDeque};
use std::rc::Rc;

/// Give up after this many cases, and ask for a catch-all.
const MAX_CASES: usize = 1_000;

pub fn check_arms(name: &str, function: &Function, at: Position) -> Result<(), Error> {
    let counts = input_counts(function);
    let has_catch_all = find_unused_arm(function, &counts)?;
    let mut maker = Maker { unknowns: Unknowns::new(), at };
    let slots: Vec<Value> = function.slots.iter().map(|_| maker.unknown(Unknown::Anything(Vec::new()))).collect();
    // One case for each number of inputs, all of them unknown.
    let first_cases = counts.iter().map(|&count| {
        let places = vec![(); count];
        function.share_inputs(&places).into_iter().flat_map(|(input, own)| {
            let known = input.of_type.clone().map_or(Unknown::Anything(Vec::new()), Unknown::Of);
            own.iter().map(|_| maker.unknown(known.clone())).collect::<Vec<_>>()
        }).collect()
    }).collect::<VecDeque<Vec<Value>>>();

    // One value of each type. A type without one has no values at all, so any
    // case that needs one can't happen.
    let examples = function.types.examples(at);

    // Two things can stop the check. There may be too many cases, or a case may
    // depend on how two unknown numbers compare, and no split settles that.
    let give_up = || if has_catch_all {
        Ok(())
    } else {
        fail(at, format!("could not check every input of `{name}`; end it with an arm like `; . -> ...`"))
    };

    // Simple cases come first, so the first problem found is a simple one.
    let mut cases = first_cases;
    let mut used: HashSet<(usize, bool)> = HashSet::new();
    let mut tried = 0;

    while let Some(case) = cases.pop_front() {
        let Some(example) = maker.complete(&case, &examples) else { continue };
        tried += 1;
        if tried > MAX_CASES {
            return give_up();
        }
        let unsure = match function.choose(&case, &slots, &maker.unknowns) {
            Choosing::Found(choice) => {
                used.insert((choice.arm, choice.matched));
                continue;
            }
            Choosing::Depends(unsure) => unsure,
            Choosing::NoneFits if case.is_empty() => {
                return fail(at, format!("`{name}` has no arm for when there are no inputs; add one like `; -> ...`"));
            }
            Choosing::NoneFits if counts.len() == 1 && function.inputs.iter().all(|input| input.of_type.is_none()) => {
                // If it takes a certain value to get here, show it.
                let is_unknown = |value: &Value| matches!(value.as_slice(), [item] if maker.is_unknown(item));
                let example = if example.iter().all(is_unknown) {
                    String::new()
                } else {
                    format!(", such as `{}`", maker.show(&example))
                };
                return fail(at, format!("`{name}` does not cover every input{example}; end it with an arm like `; . -> ...`"));
            }
            Choosing::NoneFits => return fail(at, format!("`{name}` has no arm for `{}`", maker.show(&example))),
        };
        match maker.split(&case, &unsure, &function.types) {
            Some(more) => cases.extend(more),
            None => return give_up(),
        }
    }

    // Every case has now been seen, unless something could be anything.
    if function.slots.is_empty() && function.inputs.iter().all(|input| input.of_type.is_some()) {
        for (index, arm) in function.arms.iter().enumerate() {
            let (matched, otherwise) = (used.contains(&(index, true)), used.contains(&(index, false)));
            if !matched && !otherwise {
                return fail(arm.at, "this arm can never run, because no input of the declared types gets to it");
            }
            if matches!(arm.right, Right::Outcomes { .. }) && !(matched && otherwise) {
                return fail(arm.at, "one of these outcomes can never run with the declared types; use `->`");
            }
        }
    }
    Ok(())
}

/// The numbers of inputs to try. When there is no upper limit, a few more than
/// the arms mention are enough. If a longer row has no arm, a shorter one doesn't
/// either:
///
/// - Every arm fails because of the first few inputs, the last few, or one that
///   its `..` can't take.
/// - So all the others can be left out, and the arms fail for the same reasons.
///
/// If the head doesn't give the extra inputs a type, they are all alike, and a
/// single one stands for them.
fn input_counts(function: &Function) -> Vec<usize> {
    let size = function.size();
    let mentioned = |arm: &Arm| arm.left.takes().iter().filter(|takes| **takes != Takes::Rest).count();
    let longest = function.arms.iter().map(mentioned).max().unwrap_or(0).max(size.least);
    let extra_have_type = function.inputs.iter().any(|input| input.takes == Takes::Rest && input.of_type.is_some());
    let enough = if extra_have_type { 2 * longest + function.arms.len() + 1 } else { longest + 1 };
    (size.least..=size.most.unwrap_or(enough)).collect()
}

/// Reports an arm that can never run, because the ones before it already cover
/// every number of inputs that it is for. Returns whether every number is
/// covered in the end, whatever the inputs are.
fn find_unused_arm(function: &Function, counts: &[usize]) -> Result<bool, Error> {
    let mut open = counts.to_vec(); // the numbers that are not covered yet
    let mut name = None; // one from an arm that covers them
    for arm in &function.arms {
        let size = arm.left.size();
        if !open.iter().any(|&count| size.allows(count)) {
            // `; true -> 1 ; false -> 0` looks as if it asks for two words.
            let hint = name.map_or(String::new(), |name| {
                format!(". There, `{name}` is a name that fits any value; to look for that word, write `_={name}`")
            });
            return fail(arm.at, format!("this arm can never run; the arms before it already cover everything it could match{hint}"));
        }
        if matches!(arm.right, Right::Outcomes { .. }) {
            open.clear();
        } else if arm.left.covers_by_size() {
            open.retain(|&count| !size.allows(count));
            name = name.or(arm.left.first_bare_name());
        }
    }
    Ok(open.is_empty())
}

/// Makes words that stand for unknown values, and keeps track of them.
struct Maker {
    unknowns: Unknowns,
    at: Position,
}

impl Maker {
    /// A new unknown. No word in a program can contain a space, so it is
    /// different from everything the program mentions.
    fn unknown(&mut self, known: Unknown) -> Value {
        let word: Rc<str> = format!("unknown {}", self.unknowns.len()).into();
        self.unknowns.insert(word.clone(), known);
        vec![Item::new(Token::Word(word), self.at)]
    }

    /// An unknown in a range, or the word itself if there is only one.
    fn within(&mut self, range: Range) -> Value {
        match range.only_word() {
            Some(word) => vec![Item::new(Token::Word(word.into()), self.at)],
            None => self.unknown(Unknown::Within(range)),
        }
    }

    /// Replaces an unknown with each thing it could be, giving one case for
    /// each. `None` if there is no way to split it that helps.
    fn split(&mut self, case: &[Value], unsure: &Unsure, types: &Types) -> Option<Vec<Vec<Value>>> {
        let mut fillings = Vec::new();
        match self.unknowns[&unsure.name].clone() {
            // It belongs to the type, or it is anything else.
            Unknown::Anything(mut not) => {
                let key = unsure.of_type.clone()?;
                fillings.push(self.unknown(Unknown::Of(key.clone())));
                not.push(key);
                fillings.push(self.unknown(Unknown::Anything(not)));
            }
            Unknown::Within(range) => {
                for piece in range.split_around(unsure.part.as_ref()?) {
                    fillings.push(self.within(piece));
                }
            }
            // One for each alternative. Its holes become new unknowns.
            Unknown::Of(key) => {
                for shape in types.alternatives(&key) {
                    let mut filling = Vec::new();
                    for piece in shape {
                        match piece {
                            Piece::Exact(token) => filling.push(Item::new(token.clone(), self.at)),
                            Piece::Hole(key) => filling.extend(self.unknown(Unknown::Of(key.clone()))),
                            Piece::Between(from, to) => filling.extend(self.within(fixed_range(from, to)?)),
                        }
                    }
                    fillings.push(filling);
                }
            }
        }
        Some(fillings.iter().map(|filling| {
            case.iter().map(|value| replace(value, &unsure.name, filling)).collect()
        }).collect())
    }

    /// Fills in every unknown that has a type, to get a case that can really
    /// happen. `None` if one of the types has no values.
    fn complete(&self, case: &[Value], examples: &HashMap<Key, Value>) -> Option<Vec<Value>> {
        let fill = |item: &Item| match &item.token {
            Token::Word(word) => match self.unknowns.get(word) {
                Some(Unknown::Of(key)) => examples.get(key).cloned(),
                Some(Unknown::Within(range)) => Some(vec![Item::new(Token::Word(range.example().into()), item.at)]),
                _ => Some(vec![item.clone()]),
            },
            _ => Some(vec![item.clone()]),
        };
        case.iter().map(|value| Some(value.iter().map(fill).collect::<Option<Vec<_>>>()?.concat())).collect()
    }

    fn is_unknown(&self, item: &Item) -> bool {
        matches!(&item.token, Token::Word(word) if self.unknowns.contains_key(word))
    }

    /// Writes a case for an error message. An unknown is a value that the program doesn't
    /// mention. So it is some value, and not any value.
    fn show(&self, case: &[Value]) -> String {
        let show_item = |item: &Item| {
            if self.is_unknown(item) { "(something)".to_string() } else { write(std::slice::from_ref(item)) }
        };
        case.iter().flatten().map(show_item).collect::<Vec<_>>().join(" ")
    }
}

fn replace(value: &Value, unknown: &Rc<str>, filling: &[Item]) -> Value {
    let mut out = Value::new();
    for item in value {
        match &item.token {
            Token::Word(word) if word == unknown => out.extend(filling.iter().cloned()),
            _ => out.push(item.clone()),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use crate::evaluate::Session;
    use crate::reader::read;

    fn run(code: &str) -> Result<String, String> {
        let mut session = Session::default();
        session.run(read(code).unwrap(), &mut std::io::empty(), &mut std::io::sink()).map_err(|error| error.message)?;
        Ok(crate::reader::write(&session.stack.concat()))
    }

    #[test]
    fn a_word_that_is_really_a_name_gets_a_hint() {
        for head in ["b", "b:[true false]"] {
            let message = run(&format!("( {head} f @ ; true -> 1 ; false -> 0 ) -> @")).unwrap_err();
            assert!(message.contains("to look for that word, write `_=true`"), "{message}");
        }
        // `.` and `_` are no names.
        assert!(!run("( b f @ ; _ -> 1 ; 0 -> 0 ) -> @").unwrap_err().contains("is a name"));
    }

    #[test]
    fn typed_optionals_can_move_a_later_test() {
        // An untyped value can either take the optional or skip it. Test
        // both directions of sharing, and a literal as well as a reference.
        for (head, pattern, missing, skipped, taken) in [
            ("a b c", "s:[-]=. _ _=#b r=..", "such as `- (something) (something)`", "hello 2 3", "- 2 3"),
            ("a b c", "r=.. _=#b _ s:[-]=.", "such as `(something) (something) -`", "3 2 hello", "3 2 -"),
            ("a b:[2] c:[3]", "s:[-]=. _ 2 r=..", "no arm for `- 2 3`", "hello 2 3", "- 2 3"),
        ] {
            let start = format!("( {head} f @ ; {pattern} -> yes");
            let message = run(&format!("{start} ) -> @")).unwrap_err();
            assert!(message.contains(missing), "{message}");
            for (row, expected) in [(skipped, "yes"), (taken, "no")] {
                assert_eq!(run(&format!("{start} ; . -> no ) -> @ {row} f @")).unwrap(), expected);
            }
        }
    }

    #[test]
    fn typed_optionals_need_no_fallback_if_every_case_has_an_arm() {
        let start = "( a b:[0 1] f @ ; s:[-]=. x=.. 0 -> (s) ; x 1 -> one ) -> @";
        for (row, expected) in [("- 0", "( - )"), ("q 0", "( )"), ("- 1", "one"), ("q 1", "one")] {
            assert_eq!(run(&format!("{start} {row} f @")).unwrap(), expected);
        }
        // Each of two optionals can take a value or leave it.
        let two = "( a b f @ ; s:[-]=. t:[+]=. -> both ; _=- x -> minus ; x _ -> neither ) -> @";
        for (row, expected) in [("- +", "both"), ("- -", "minus"), ("+ +", "neither")] {
            assert_eq!(run(&format!("{two} {row} f @")).unwrap(), expected);
        }
    }

    #[test]
    fn optional_and_unrestricted_rest_still_cover_every_input() {
        let split = "( all=.. f @ ; s:[-]=. r=.. -> (s) (r) ) -> @";
        for (row, expected) in [("", "( ) ( )"), ("1 2", "( ) ( 1 2 )"), ("- 2", "( - ) ( 2 )")] {
            assert_eq!(run(&format!("{split} {row} f @")).unwrap(), expected);
        }
    }

    /// Makes up thousands of functions on small ranges, and compares what the
    /// checker says about each with simply trying every input.
    #[test]
    fn the_checker_agrees_with_trying_everything() {
        let mut random: u32 = 7;
        let mut next = |limit: u32| {
            random ^= random << 13;
            random ^= random >> 17;
            random ^= random << 5;
            random % limit
        };
        let patterns = [
            "0", "3", "9", "_:[0 .. 4]", "_:[5 ..]", "_:[.. 2]", "_:[2 .. 7]", "_:[! .. ~]", "_:[a .. m]", "_:[n ..]", "x",
            "_=x", "_:[.. 4 6 ..]", "_:[3 .. 3 x]",
        ];
        let inputs = [
            ("[0 .. 9]", vec!["0", "1", "2", "3", "4", "5", "6", "7", "8", "9"]),
            ("[0 .. 5 x]", vec!["0", "1", "2", "3", "4", "5", "x"]),
            ("[a .. z]", ('a'..='z').map(|c| &*c.to_string().leak()).collect()),
        ];
        let mut outcomes = [0; 3];
        for _ in 0..6_000 {
            let (kind, values) = &inputs[next(3) as usize];
            let arms: Vec<&str> = (0..1 + next(4)).map(|_| patterns[next(patterns.len() as u32) as usize]).collect();

            // What each value gives, worked out one arm at a time.
            let fits = |arm: &str, value: &str| {
                run(&format!("( v f @ ; {arm} -> yes ; . -> no ) -> @ {value} f @")).unwrap_or("yes".into()) == "yes"
            };
            let chosen: Vec<Option<usize>> = values.iter()
                .map(|value| arms.iter().position(|arm| fits(arm, value))).collect();
            let missing = chosen.contains(&None);
            let unused = (0..arms.len()).any(|index| !chosen.contains(&Some(index)));

            let body: String = arms.iter().enumerate().map(|(index, arm)| format!("; {arm} -> arm-{index} ")).collect();
            let definition = format!("( v:{kind} f @ {body}) -> @");
            match run(&definition) {
                Err(message) if message.contains("no arm for") => {
                    assert!(missing, "{definition}: {message}");
                    let example = message.split('`').nth(3).unwrap();
                    let index = values.iter().position(|value| *value == example);
                    assert_eq!(index.map(|index| chosen[index]), Some(None), "{definition}: {message}");
                    outcomes[0] += 1;
                }
                Err(message) => {
                    assert!(message.contains("can never run") && unused, "{definition}: {message}");
                    outcomes[1] += 1;
                }
                Ok(_) => {
                    assert!(!missing && !unused, "{definition} was accepted");
                    for (value, arm) in values.iter().zip(&chosen) {
                        let result = run(&format!("{definition} {value} f @")).unwrap();
                        assert_eq!(result, format!("arm-{}", arm.unwrap()), "{definition} {value}");
                    }
                    outcomes[2] += 1;
                }
            }
        }
        assert!(outcomes.iter().all(|&count| count > 100), "too few of some outcome: {outcomes:?}");
    }

    /// Whether a row of values fits some patterns. It tries every way to share
    /// them out, so it has nothing in common with the real matcher.
    fn fits(parts: &[&str], row: &[&str]) -> bool {
        let Some((part, parts)) = parts.split_first() else { return row.is_empty() };
        let most = if part.ends_with("=..") { row.len() } else { 1 };
        let least = if part.contains("=.") { 0 } else { 1 };
        (least..=most.min(row.len())).any(|taken| {
            let test = match *part {
                "0" => row[0] == "0",
                "(x)" => row[0] == "(other)",
                "zeros=.." => row[..taken].iter().all(|value| *value == "0"),
                "ones=.." => row[..taken].iter().all(|value| *value == "1"),
                "1" => row[0] == "1",
                _ => true,
            };
            test && fits(parts, &row[taken..])
        })
    }

    /// The same comparison for heads that take different numbers of inputs, and
    /// for arms that look at a slot.
    #[test]
    fn the_checker_is_right_about_empty_stacks_and_slots() {
        let mut random: u32 = 3;
        let mut next = |limit: usize| {
            random ^= random << 13;
            random ^= random >> 17;
            random ^= random << 5;
            random as usize % limit
        };
        let heads = ["", "a", "a b", "a=.", "a=..", "a b=.", "a=. b", "a b=..", "a=.. b", "a=. b=.", "a=. b=.. c"];
        let lefts = ["", "", "x", "0", "x=.", "x=..", "x y", "0 x=..", "x=.. 0", "x=. y", "x=. y=..", "x y=. z=..", "(x)", "(x) y=.."];
        let slots = ["", "", "", "0", "n", "_:[0 1]", "_=#s"];

        // Every row of up to four of these. No pattern mentions `other`.
        let mut rows: Vec<Vec<&str>> = vec![Vec::new()];
        for from in 0..40 {
            for value in ["0", "other", "(other)"] {
                rows.push(rows[from].iter().copied().chain([value]).collect());
            }
        }

        let mut outcomes = [0; 4];
        for _ in 0..3_000 {
            let head = heads[next(heads.len())];
            let arms: Vec<(&str, &str)> = (0..1 + next(4))
                .map(|_| (lefts[next(lefts.len())], slots[next(slots.len())])).collect();
            let split = |parts: &'static str| parts.split_whitespace().collect::<Vec<_>>();

            let calls: Vec<(&Vec<&str>, &str)> = rows.iter().filter(|row| fits(&split(head), row))
                .flat_map(|row| [(row, "0"), (row, "other")]).collect();
            let chosen: Vec<Option<usize>> = calls.iter().map(|(row, slot)| arms.iter().position(|(left, wanted)| {
                fits(&split(left), row) && (*slot == "0" || !["0", "_:[0 1]"].contains(wanted))
            })).collect();
            let is_used = |arm: usize| chosen.contains(&Some(arm));

            let body: String = arms.iter().enumerate()
                .map(|(index, (left, slot))| format!("; {left} <{slot}> -> arm-{index} ")).collect();
            let definition = format!("( {head} <s := 0> f @ {body}) -> @");
            match run(&definition) {
                Ok(_) => {
                    for ((row, slot), arm) in calls.iter().zip(&chosen).step_by(7) {
                        let result = run(&format!("{definition} {} <{slot}> f @", row.join(" "))).unwrap();
                        let arm = arm.unwrap_or_else(|| panic!("{definition} was accepted, but has no arm for {row:?}"));
                        assert_eq!(result, format!("arm-{arm}"), "{definition} {row:?} {slot}");
                    }
                    assert!(!chosen.contains(&None), "{definition} was accepted");
                    outcomes[0] += 1;
                }
                Err(message) if message.contains("no arm for") || message.contains("does not cover") => {
                    assert!(chosen.contains(&None), "{definition}: {message}");
                    outcomes[1] += 1;
                }
                Err(message) if message.contains("can never run") => {
                    assert!((0..arms.len()).any(|arm| !is_used(arm)), "{definition}: {message}");
                    outcomes[2] += 1;
                }
                Err(message) => {
                    assert!(message.contains("patterns, but the function has"), "{definition}: {message}");
                    assert!((0..arms.len()).any(|arm| !is_used(arm)), "{definition}: {message}");
                    outcomes[3] += 1;
                }
            }
        }
        assert!(outcomes.iter().all(|&count| count > 100), "too few of some outcome: {outcomes:?}");
    }

    /// And for `=..` with a type, where a row can fail anywhere in the middle.
    #[test]
    fn the_checker_is_right_about_types_that_repeat() {
        let mut random: u32 = 5;
        let mut next = |limit: usize| {
            random ^= random << 13;
            random ^= random >> 17;
            random ^= random << 5;
            random as usize % limit
        };
        let lefts = ["", "0", "1", "x", "0 1", "zeros=..", "ones=..", "0 zeros=..", "zeros=.. 1", "x ones=..", "1 x=.. 1", "0 x=..", "x=.. 0"];
        let rows: Vec<Vec<&str>> = (0..9).flat_map(|length| (0..1 << length).map(move |bits| {
            (0..length).map(|place| if bits >> place & 1 == 1 { "1" } else { "0" }).collect()
        })).collect();

        let mut outcomes = [0; 4];
        for _ in 0..250 {
            // Chance alone hardly ever covers every row, so many get arms that
            // do. These may still lose one of them, or come in too late.
            let mut arms: Vec<&str> = (0..1 + next(3)).map(|_| lefts[next(lefts.len())]).collect();
            let endings: [&[&str]; 4] = [&[], &["", "0 x=..", "1 x=.."], &["zeros=..", "x=.. 0", "x=.. 1"], &["ones=..", "0 x=..", "1 x=.. 0", "1 x=.. 1"]];
            arms.extend(endings[next(4)]);
            let chosen: Vec<Option<usize>> = rows.iter().map(|row| arms.iter().position(|left| {
                fits(&left.split_whitespace().collect::<Vec<_>>(), row)
            })).collect();

            let body: String = arms.iter().enumerate().map(|(index, left)| {
                let left = left.replace("zeros", "_:[0]").replace("ones", "_:[1]");
                format!("; {left} -> arm-{index} ")
            }).collect();
            let definition = format!("( bits:[0 1]=.. f @ {body}) -> @");
            match run(&definition) {
                Ok(_) => {
                    assert!(!chosen.contains(&None), "{definition} was accepted");
                    for (row, arm) in rows.iter().zip(&chosen).step_by(17) {
                        let result = run(&format!("{definition} {} f @", row.join(" "))).unwrap();
                        assert_eq!(result, format!("arm-{}", arm.unwrap()), "{definition} {row:?}");
                    }
                    outcomes[0] += 1;
                }
                Err(message) if message.contains("no arm for") => {
                    assert!(chosen.contains(&None), "{definition}: {message}");
                    outcomes[1] += 1;
                }
                Err(message) if message.contains("can never run") => {
                    assert!((0..arms.len()).any(|arm| !chosen.contains(&Some(arm))), "{definition}: {message}");
                    outcomes[2] += 1;
                }
                Err(message) => {
                    assert!(message.contains("could not check"), "{definition}: {message}");
                    outcomes[3] += 1;
                }
            }
        }
        assert!(outcomes[..3].iter().all(|&count| count > 10), "too few of some outcome: {outcomes:?}");
    }

    /// For a `.` with a type, which decides where everything after it goes. Here the
    /// programs themselves are the judge. What the checker accepts has to run for every
    /// row, and for what it refuses, some row has to get to an extra arm at the end.
    #[test]
    fn the_checker_is_right_about_typed_optionals() {
        let mut random: u32 = 11;
        let mut next = |limit: usize| {
            random ^= random << 13;
            random ^= random >> 17;
            random ^= random << 5;
            random as usize % limit
        };
        let heads = ["a", "a b", "a b", "a b c", "a b c", "a b:[- +]", "a:[- 2] b", "a:[- +] b:[0 1]", "a b=.", "a=. b=.", "a b=.."];
        // `N` gives each name a number of its own.
        let optionals = ["sN:[-]=.", "sN:[-]=.", "sN:[+ 2]=.", "sN:[0 ..]=."];
        let parts = ["xN", "xN", "xN", "_=-", "0", "_=#a", "_=#b", "_=#b", "_=#x0", "_:[- 2]", "xN=.", "sN:[+]=.", "qN:[-]=.."];
        let slots = ["", "", "", "<_=#a>", "<_=- >", "<yN>", "<_=#x0>"];
        // `hello`, `bye` and `so` are never mentioned, so that three inputs can all differ.
        let values = ["-", "+", "2", "0", "1", "hello", "bye", "so", "(hello)"];
        let mut rows: Vec<Vec<&str>> = vec![Vec::new()];
        for from in 0..1 + 9 + 81 {
            for value in values {
                rows.push(rows[from].iter().copied().chain([value]).collect());
            }
        }

        let mut outcomes = [0; 4];
        for _ in 0..3_000 {
            let head = heads[next(heads.len())];
            let inputs: Vec<&str> = head.split(' ').filter(|part| part.starts_with(['a', 'b', 'c'])).collect();
            let least = inputs.iter().filter(|input| !input.contains('=')).count();
            let most = if head.contains("..") { 3 } else { inputs.len() };
            let calls: Vec<String> = rows.iter().filter(|row| row.len() >= least && row.len() <= most)
                .flat_map(|row| ["-", "hello"].map(|slot| format!("{} <{slot}>", row.join(" ")))).collect();

            let arms: Vec<String> = (0..1 + next(3)).map(|arm| {
                // Most have a `.` with a type at one end, and a `..` at the other.
                let mut left: Vec<&str> = (0..next(4)).map(|_| parts[next(parts.len())]).collect();
                if next(4) > 0 {
                    left.insert(0, optionals[next(4)]);
                    if next(3) > 0 && !left.contains(&"qN:[-]=..") { left.push("rN=.."); }
                    if next(3) == 0 { left.reverse(); }
                }
                let left: Vec<String> = left.iter().enumerate().map(|(place, part)| part.replace('N', &place.to_string())).collect();
                format!("; {} {} -> arm-{arm} ", left.join(" "), slots[next(slots.len())].replace('N', "9"))
            }).collect();
            let start = format!("( {head} <s := 1> f @ {}", arms.concat());

            // Rows that aren't of the declared types are errors, and don't count.
            let give = |definition: &str| -> Vec<Result<String, String>> {
                let mut session = Session::default();
                let mut run = |code: &str| {
                    session.stack.clear();
                    session.run(read(code).unwrap(), &mut std::io::empty(), &mut std::io::sink()).map_err(|error| error.message)?;
                    Ok(crate::reader::write(&session.stack.concat()))
                };
                match run(definition) {
                    Err(message) => vec![Err(message)],
                    Ok(_) => calls.iter().map(|call| run(&format!("{call} f @"))).filter(|result| {
                        !matches!(result, Err(message) if message.contains("has to be a"))
                    }).collect(),
                }
            };
            let accepted = give(&format!("{start}) -> @"));
            match accepted.first() {
                Some(Err(message)) if message.contains("no arm for") || message.contains("does not cover") => {
                    let results = give(&format!("{start}; . -> extra ) -> @"));
                    assert!(results.contains(&Ok("extra".into())), "{start}: {message}");
                    outcomes[1] += 1;
                }
                Some(Err(message)) if message.contains("could not check") => outcomes[2] += 1,
                // Then whatever that arm fits by itself has to go to one before it.
                Some(Err(message)) if message.contains("already cover everything") => {
                    let give_by = |arms: &[String]| {
                        let whole = format!("( {head} <s := 1> f @ {}", arms.concat());
                        let results = give(&format!("{whole}; . -> extra ) -> @"));
                        if results[0].is_ok() { results } else { give(&format!("{whole}) -> @")) }
                    };
                    let is_unused = |arm: usize| {
                        let (alone, before) = (give_by(&arms[arm..=arm]), give_by(&arms[..arm]));
                        let extra = Ok("extra".to_string());
                        alone.iter().zip(&before).all(|(alone, before)| *alone == extra || before.is_ok() && *before != extra)
                    };
                    assert!((1..arms.len()).any(is_unused), "{start}: {message}");
                    outcomes[3] += 1;
                }
                // Names that don't exist, and too many patterns.
                Some(Err(message)) if !message.contains("no arm of") => {}
                _ => {
                    for result in &accepted {
                        assert!(result.is_ok(), "{start}) was accepted, but: {result:?}");
                    }
                    outcomes[0] += 1;
                }
            }
        }
        assert!(outcomes[0] > 100 && outcomes[1] > 300 && outcomes[2] == 0 && outcomes[3] > 100, "{outcomes:?}");
    }
}

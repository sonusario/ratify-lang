# How the Ratify interpreter works

This walks through the interpreter in the order it runs, one small part at a
time. Each chapter starts with the problem, then shows the code that solves it.
Every Rust snippet is copied from the files in `src`, and a test fails if they
stop matching.

| File | Job | Chapters |
|---|---|---|
| `reader.rs` | source text to a row of items | 1 to 4 |
| `pattern.rs` | matching | 5 |
| `fill.rs` | what goes where in a result | 5 |
| `evaluate.rs` | running programs | 6 and 8 |
| `evaluate/line.rs` | showing a running program, and which calls could run at the same time | 6 |
| `function.rs` | reading definitions, and choosing an arm | 6 and 8 |
| `types.rs` | what a type is, and which values belong to it | 7 |
| `range.rs` | ranges such as `[0 .. 9]` | 7 |
| `check.rs` | checking that the arms cover every input | 7 |
| `back.rs` | two-way arms, and running functions backwards | 11 |
| `docs.rs` | documentation comments | 3 |
| `repl.rs` | running one line at a time | 6 |
| `lib.rs`, `main.rs` | the parts, and the program for the terminal | |
| `integer.rs` | whole numbers of any size, positive or negative | 9 |

Try things as you read, from the `reference` folder:

```
echo '( a dup @ -> a a ) -> @  5 dup @' | cargo run
cargo run -- examples/factorial.ry
cargo run -- --tree examples/factorial.ry
cargo test
```

## 1. From text to items

An interpreter receives a string of characters and has to act on what they
mean. Doing that in one jump is hard, so the text is first cut into *tokens*.

As text, `1 (2 dup@)` is ten characters, and nothing marks where `dup` ends. As
tokens it is `1`, `(`, `2`, `dup`, `@`, `)`, and the pieces are clear.

```rust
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
```

An `Item` is a token plus the line and column where it was found, which is what
lets an error say where it happened.

Notice what is missing: no "function", no "arm", no "type". The reader sees
`( n f @ ; 0 -> a ) -> @` as brackets with words and symbols in between. Knowing
that this *defines* something is the evaluator's job. A reader that only knows
shapes doesn't have to change each time the language gains a meaning.

## 2. Marks

The easy way to find tokens is to split at spaces. The 2023 interpreter did nearly
that, and so read `dup@` as a single word that no function was named after.

Instead, some marks end a word by themselves:

```rust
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
```

The order matters. `:=` starts with `:`, so if `:` were tried first, `:=` could
never be found. Trying longer marks first is called *longest match*, and nearly
every language does it.

The main loop is then short. At each step there is a space to skip, a mark to
record, or a word to read.

```rust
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
```

### Is `<` a bracket or less-than?

`<5>` fills a context slot, but `<` is also the natural name for less-than. Other
languages have the same clash with generics. Rust makes you write
`parse::<i32>()` in expressions so that `<` isn't taken for a comparison. Go
avoided the question by using `[ ]`.

Ratify has no built-in less-than (chapter 7 shows what it has instead), but a program
can define one, as `examples/basics.ry` does. Postfix order makes room for that. A function
is something you *call*, so an `@` comes straight after its name: `a b < @`. A context never starts with `@`, and
calling a context means nothing. So one look ahead settles it:

```rust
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
```

To push less-than *without* calling it, such as to pass it to a sort, write `\<`.

## 3. Words

A word runs until a space or a mark. Two details need care.

**Some words are symbols, but only when alone.** `.`, `..`, `_` and `?` have
meanings, yet `3.14`, `is_zero` and `list?` must stay ordinary words. So the check happens after the
whole word has been read:

```rust
    Ok(match word.as_str() {
        "." if !has_escape => Token::Symbol(Symbol::Any),
        ".." if !has_escape => Token::Symbol(Symbol::Rest),
        "_" if !has_escape => Token::Symbol(Symbol::Ignore),
        "?" if !has_escape => Token::Symbol(Symbol::Choose),
        _ => Token::Word(word.into()),
    })
```

**A backslash has two jobs.** In front of a special symbol it removes the special
meaning, so `\->` is a word that happens to look like an arrow. That is what
`has_escape` tracks. Alone, a backslash will mean "the function being defined",
which is how an unnamed function can call itself. (That part isn't built yet.)

### Text and comments

`{hi}` is a short way to write the list `(h i)`. There is no separate kind of value for
text, so everything that works on lists works on text: `(f r=..)` takes `{hello}` apart, and
`(r f)` gives `{elloh}`.

A space needs a name, because a space in a list only divides its items. It is written
`\s`, so `{a b}` is `(a \s b)`. A new line is `\n`, and a tab is `\t`.

Inside the braces nothing has a special meaning, so the usual loop can't be used. Text
gets its own, which ends at the brace that matches the first one:

```rust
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
```

It counts braces, so `{a {b} c}` works without any escapes. The letters then become
ordinary items:

```rust
/// The items of a text: a list with a one-letter word for each character.
pub fn text_items(text: &str, at: Position) -> Vec<Item> {
    let mut items = vec![Item::from_text(Token::Open(Bracket::Round), at)];
    items.extend(text.chars().map(|c| Item::from_text(Token::Word(c.to_string().into()), at)));
    items.push(Item::from_text(Token::Close(Bracket::Round), at));
    items
}
```

Each of them remembers that it came from text. This doesn't change the value, and `{hi}`
equals `(h i)`. It is used in two places:

- **For names.** In the result `{no}`, the letter `n` must stay an `n`, even when there is
  an input called `n`.
- **For showing results.** `(1 2 3)` should be shown as it was written, not as `{123}`. So
  a list of letters is shown as text only if at least one of them came from text. The mark
  travels with the letter, which is why `{hello}` is still shown as text after a function
  has turned it around. `--lists` shows everything as lists.

Comments are `// ...` and `/* ... */`. They are skipped like spaces. The second kind can be
nested, by counting in the same way, so code that already has comments can be commented
out.

**Documentation comments** look like Rust's. `///` is about the definition or arm below it,
and `//!` is about the whole file. They could have been treated as ordinary comments and
forgotten. Instead the reader hands them over separately from the code, along with their
place:

```rust
pub struct Doc {
    pub about: About,
    pub text: String,
    pub at: Position,
    /// How many items come before it, which says what it is next to.
    pub index: usize,
}
```

Nothing that runs a program ever sees them, so they can't change what it does. `--docs`
puts them back together with the definitions they are about, as a Markdown page:

```
cargo run -- --docs examples/factorial.ry
```

One that isn't next to anything is an error. It was probably left behind when the code
around it moved.

## 4. Why there is no tree

Brackets nest, so the usual next step is to build nested data: a list that holds
items, some of which are lists that hold items. That shape has a cost. Code that
walks it is naturally *recursive*, with a function that calls itself for each
inner list, and each of those calls uses some of the machine's own stack. An
earlier version of this interpreter worked that way, and a list nested about 3,000
deep crashed it.

So nested code stays flat here. A list is a run of items that starts with `(` and
ends with its partner:

```
a (b (c) d) e      ->      a  (  b  (  c  )  d  )  e
```

Copying, comparing, printing and freeing a list are now each a single walk along a
row, at any depth. Finding the parts only takes a counter that goes up at an
opening bracket and down at a closing one. When it is back to zero, one whole
value has gone by:

```rust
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
```

This relies on every bracket having a partner, so the reader checks that once at
the start. The last bracket opened must be the first one closed, which is exactly
how a stack behaves:

```rust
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
```

`split_sections` does the same walk to cut at each `;`. `<4;;2>` has three
sections, the middle one empty, and that is how "use the default for this slot" is
written.

**What it costs:** finding the tenth item of a list means walking past the first
nine, and lists get copied often. Very long or very deep lists are slow. That is a
fair trade for a reference interpreter, whose job is to be right and easy to check.

## 5. Patterns: matching and generating

Ratify makes decisions in one place, the left side of an arm.

| Pattern | Matches | Names |
|---|---|---|
| `0` | the number zero | none |
| `x` | anything | `x` |
| `_` | anything | none |
| `_=add` | the word "add" | none |
| `_=#b` | the same value as `b` | none |
| `d:[0 1 2]` | a value that is 0, 1 or 2 | `d` |
| `n:[1 ..]` | an integer that is 1 or more | `n` |
| `n:[#a ..]` | an integer that is at least `a` | `n` |
| `(f b l)` | a list of exactly three | each item |
| `(f b=.. l)` | a list of two or more | `b` is everything in the middle |
| `(f l=.)` | a list of one or two | `l` may stand for nothing |
| `w=(f r=..)` | a list of one or more | `w` is the whole list |
| `()` | the empty list | none |
| `[a b]` | a sum type with exactly two alternatives | each alternative |

A bare word is always a *new* name, so a specific word needs `=`. Numbers and
brackets can't be names, so they can stand alone. `_=(f r=..)` also works, as the long
way to write `(f r=..)`.

The `#` keeps two meanings apart. `_=b` is the word "b", and `_=#b` is whatever `b`
stands for. Without it, renaming an input could silently change what an arm
matches. A `#` in front of something that isn't a name yet is an error.

`:` and `=` ask different questions about a sum type. `d:[0 1]` matches a value that is
one of the alternatives. `t=[0 1]` matches the type itself, as a piece of data.

### Patterns inside patterns, without nesting

A list pattern holds more patterns, so this looks like it needs nested data after
all. Instead, all the lists sit side by side, and a pattern refers to a list by
its place in that row. The first list is the arm itself (see "The stack is a row too"):

```rust
pub struct Patterns {
    lists: Vec<Vec<Pattern>>,
    /// Which slot each part of list 1 is for.
    slots: Vec<usize>,
}
```

```rust
enum Test {
    Anything,
    Exact(Token), // a word, a number, a symbol, or the `;` in `(a ; r=..)`
    SameAs(Rc<str>),
    /// `_=#(a b)`: exactly this. It is what `_=#x` becomes when `x` is filled in.
    Value(Vec<Item>),
    Inside(Bracket, usize), // its place in `lists`
}
```

### A to-do list in place of recursion

Matching `((a) b)` means testing the inner list before moving on to `b`. A
recursive matcher would call itself and pick up where it left off afterwards. This
one keeps its own list of what is left:

```rust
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
                        Some((name, Unknown::Of(_))) => Answer::Depends(Unsure { name: name.clone(), part: None, of_type: None }),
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
```

The next task is always the last in the list. Opening a list puts its parts there,
so they are finished before anything that was already waiting. That is what
recursion does behind the scenes, only here the list is ours: it can be as long as
memory allows.

The order matters too. Because everything goes from left to right, `_=#q` can rely
on `q` already having a value.

### Sharing out a list

Each part of a list pattern takes a certain number of items:

```rust
/// One part of a list pattern: `f`, `f=.`, `f=..`, or something with a test.
struct Pattern {
    name: Option<Rc<str>>, // `None` for `_`, and when there is no `=`
    /// `d:digit` or `d:[0 1 2]`: each value it takes has to belong to this type.
    of_type: Option<Key>,
    takes: Takes,
    test: Test, // `Anything`, unless it takes one value
}
```

The shares are worked out before anything is matched. Required parts get one item
each. Optional ones share what is left, starting from the outside: from the left up to the
`..`, and then from the right. `..` takes whatever remains after that.

```rust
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
```

Nothing here is a guess, so nothing ever has to be undone. That is why a list can only
have one `..`. With two, `(a=.. b=..)` could split `(1 2 3)` in four ways, and the
matcher would have to try one and back up if it failed. Many regular expression
engines do exactly that, and it is why some expressions become extremely slow.

Either kind can have a type. `ds:digit=..` takes any number of items and matches only if each
is a digit. `sign:[-]=.` takes a `-` if there is one, and otherwise takes nothing:

```
(sign:[-]=. d:digit ds:digit=..)
```

That matches the text `{-42}` and the text `{42}`, but not `{-}`. It also shows how to ask for
"one or more": one, and then any number. These are all the amounts there are:

| Amount | Pattern |
|---|---|
| none | `()`, or nothing before the `->` of an arm |
| one | `x` |
| one or none | `x=.` |
| any number | `x=..` |
| one or more | `x xs=..` |
| any number of a type | `ds:digit=..` |

An optional item with a type looks at one value to decide, so this is still not a guess.

### The stack is a row too

How does a function notice that the stack is empty? It needs no special symbol. What sits
on the stack is a row of values, and so is the inside of a list, so the same patterns work
on both. A head says how many values to take:

| Head | Takes |
|---|---|
| `a b f @` | exactly two |
| `v=. f @` | one, or none if the stack is empty |
| `s=.. f @` | everything |
| `bottom s=.. f @` | everything, and names the lowest one |

An arm then matches what was taken. An arm with nothing before its `->` matches when nothing
was, just as `()` matches a list with nothing in it. That gives two ways to empty a stack:

```
( _=.. cls @ ) -> @

( v=. cls-by-one @
;   ->
; _ -> cls-by-one @
) -> @
```

The first takes everything and gives back nothing. The second takes one value at a time
until there are none, which is how the README did it. A `.` as a whole arm is short for
`_=..`.

In the code this added very little. The inputs became the first of the lists in `Patterns`,
and the function that shares out a list's items now shares out a call's inputs as well.

"The whole stack" means the stack of the program that is running. `( ... ) @` has one of its
own, so `(a b cls @ c) @` gives `(c)` and touches nothing outside.

There is a price. A call to an ordinary function touches as many values as its head has
names. A function that takes `..` reaches everything its caller had, and so does any
function that calls it. Nothing in the caller's head shows that yet.

### Taking code apart

A list can hold a program, so a pattern has to be able to say `@` or `->`. After `=`, a symbol
stands for itself: `(_=@ r=..)` is a list that starts with `@`. Four of them mean something
else there, and need a `#` first: `_=#.`, `_=#..`, `_=#:` and `_=##`. `#` says "exactly this", as
it does in `_=#(a b)`.

One trap: `==` is a word. To match a single `=`, write `_=#=`.

`->`, `?` and `<->` also end a pattern. One that comes right after the `=` doesn't, so an arm that
looks for an arrow has two: `; _=-> -> arrow`.

A pattern can have a `;` too. `(arm=.. ; rest=..)` splits a list at its first `;`. Each section
of the pattern can have a `..`, and the last one takes any `;` that is left. So splitting is still
never a guess.

### The right side is the same idea in reverse

Matching takes a value apart into names. The result puts names back together:

```rust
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
```

A `..` name stands for *items*, not for a list of them. So `(f r=..)` takes a list
apart, and `(f r)` rebuilds the same list. Write `(r)` to get the rest as a list, or
`r` to put its items straight on the stack.

An optional name works the same way: it stands for one item or for none. There is no
special "none" value. If there were, a list could contain it, and then "the first
item is none" and "there is no first item" would look alike. A list keeps them apart:
`(f)` is either `()` or a list holding the item.

Be careful with a bare `f` in a result when `f` may be missing. It leaves one value on
the stack at some times and nothing at others, and whatever runs next may then pick up
something it shouldn't.

### A definition inside a result

A result can define a function, and that function has names of its own:

```
( n add @ -> ( x \ @ -> x n + @ ) ) -> @
```

`5 add @` has to give `( x \ @ -> x 5 + @ )`. The `n` is filled in, because it belongs to
`add`. The `x` has to stay, even if `add` has an `x` too. So before anything is filled in,
every item gets a role:

```rust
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
```

An inner definition's own names are the ones that its head and its patterns give a value to.
Its patterns keep their meaning: a bare word is a new name, and `_=make` is the word "make".
To use a value from outside there, write `#`, as in `_=#n`.

There is a second trap. Suppose `n` stands for the *word* "x". Then filling it in gives
`( x \ @ -> x x + @ )`, and the second `x` is now taken for the name. So a word that is put into
an inner definition is marked as data, and data is never a name. Letters in text already worked
that way.

A value in brackets could be marked too, one word at a time. Instead the whole value becomes a
single item, a `Sealed` one:

```rust
/// A value in brackets that was put into a definition from outside. Nothing in
/// it is a name there, so there is no reason to look inside until the value is
/// reached. Copies share it, so it can be large and cost nothing to pass on.
#[derive(Clone, Debug)]
pub struct Sealed(Rc<Vec<Item>>);
```

When the inner function gives its result, the items in it are opened again. So sealed values
are only ever inside definitions, and almost nothing else has to know about them.

This is also what makes functions that hold functions fast. In `examples/self.ry`, Ratify runs a
Ratify interpreter that runs a Ratify interpreter. Marking every word took more than 280 seconds
for a small program there. Sealing takes less than one.

## 6. Running a program

The evaluator keeps two things: items still to do, and a stack. It takes the next
value and, unless it is `@`, moves it to the stack. That is the whole meaning of
"everything is inert until `@`".

```rust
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
```

`changed` only counts, for showing the steps of a program. That is explained at the end of
this chapter.

`@` looks at what is on top of the stack:

| On top | Meaning |
|---|---|
| `->` | define the function in the list below it |
| a word | call that function |
| a list | run it by itself and leave a list of what it produced |

### Calling

A call takes its inputs off the stack, finds the first arm that matches, and fills
in the result. The interesting part is where the result goes:

```rust
        let Some(result) = function.apply(&inputs, &slots, itself) else {
            return fail(at, format!("no arm of `{name}` fits this call, which is a mistake in Ratify: the definition should have been refused"));
        };

        // The result is not pushed as finished values. It goes to the front
        // of what is left to do, so any `@` in it runs next.
        frame.to_do.extend(result.into_iter().rev());
```

It goes to the front of the work still to do, not onto the stack. Follow
`5 dup @ swap @` and watch the work shrink and grow:

| Stack | Still to do |
|---|---|
| | `5 dup @ swap @` |
| `5 dup` | `@ swap @` |
| | `5 5 swap @` |
| `5 5 swap` | `@` |
| | `5 5` |
| `5 5` | |

A function that ends by calling itself therefore uses no extra room for each call.
By the time the new call starts, the earlier one is gone; only its result remains.
Most languages need a special optimization for this.

### Functions without a name

`\` in place of a name means that there isn't one. Such a function is an ordinary value until
`@` calls it, so it can be given to another function:

```
(1 2 3) ( n \ @ -> n n * @ ) map @
```

It needs no `-> @`, which is for giving a function a name. (With `-> @` it is checked at once
and left on the stack.)

In a result, `\` is the function itself, so `\ @` calls it again:

```
5 ( n <acc := 1> \ @
; 0 -> acc
; . -> n 1 - @ <acc n * @> \ @
) @
```

Nothing remembers which function is running. When the result is filled in, `\` is replaced by
the function's name, or by its whole definition if it has no name. After one step this is
`4 <5> ( n <acc := 1> \ @ ... ) @`, which is a complete program. So it can still be stopped
and resumed, and it still uses no extra room.

**What it costs:** a definition without a name is read and checked again at every call. A loop
takes about three times as long as one with a name.

A list to run can look almost the same. `(5 \ @) @`, in a result, runs a call to this function.
What makes something a definition is the `->`, `?` or `;` right after its first `@`.

### Running a list

`( ... ) @` needs its own stack, so it gets its own `Frame`. Frames are kept in a
list, for the same reason that matching keeps a list of tasks. The limit of 10,000
isn't there to protect the interpreter. It turns a loop that never ends into an
error message.

### Words and letters

Text needs nothing special here, because it is a list. One thing is left over: the word
`42` and the text `{42}` are different values. `-> -> @` turns a word into its letters, and
letters into a word. `{42} -> -> @` gives a number that can be added to, and
`42 -> -> @` gives text that can be put in a sentence. See `examples/text.ry`.

### Printing

`!` prints and reads. Given a list, it prints it: `{hello\n} ! @`. Given the word `line`, it
reads one: `line ! @` leaves what was typed as text, or the word `end` when there is no more.

It is tempting to let an empty list ask for input, as the README did. But `{}` is an empty
list, so a program that prints some text would stop and wait whenever that text happened to
be empty. A list and a word can't be mistaken for each other.

The machine doesn't touch the screen or the keyboard itself. It keeps what was printed, and
says when it wants a line. Whoever runs it does the rest, a number of steps at a time:

```rust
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
```

So a program can be stopped between any two steps. A web page needs this: it can't wait for
someone to type, and it needs a Stop button for programs that never end. This was a small
change because the interpreter doesn't use recursion. Everything about a running program is
in `frames`, and nothing is left on Rust's own stack.

Printing is the first thing a program does that can't be undone. If a line fails in the REPL,
the stack goes back to how it was, but what was printed stays printed.

### Errors

`{oh no} ?! @` stops the program and shows the message. Nothing can catch it, so it is for a
mistake in the program itself.

A failure that a program should deal with is a value, as in Rust: `(ok value)` or
`(error reason)`. An arm matches it like anything else. `then`, in `examples/basics.ry`, hands
the value to the next function, or passes the error on:

```
8 half @ half then @
```

### Checking a definition

Three mistakes are caught when a function is defined, before it is ever called.

**Something isn't covered.** Any word can be an input, so a list of specific cases is
never complete. Unless the inputs have types (chapter 7), the last arm must match
everything. If a function can take different numbers of inputs, each number needs an arm,
including none.

**An arm can never run.** This is a typing mistake waiting to happen:

```
( x f @
; flase -> a
; .     -> b
) -> @
```

The author meant `_=false`. Instead `flase` is a new name that matches everything, so
the second arm is dead, and the error says so.

**A name has no value.** This one belongs to the short form, below.

### One line at a time

The REPL reads a line, runs it, shows the stack, and waits for the next. It has very little
to do, because everything that should last from one line to the next is in one place:

```rust
pub struct Session {
    pub stack: Vec<Value>,
    pub functions: Functions,
}
```

Running a program starts from a *copy* of these, and puts the new ones back only if it
succeeds. So a line with a mistake in it changes nothing:

```rust
    /// Gets a program ready to run. Nothing in the session changes until `finish`.
    pub fn start(&self, program: Vec<Item>) -> Machine {
        Machine::new(program, self.stack.clone(), self.functions.clone())
    }

    /// Takes over what a machine that is done has left.
    pub fn finish(&mut self, mut machine: Machine) {
        let last = machine.frames.pop().expect("there is always a frame");
        (self.stack, self.functions) = (last.stack, last.functions);
    }
```

Code can go on over several lines. The REPL doesn't look for that itself. The reader already
knows when a bracket was never closed, so its error says whether more source could still
make it right.

### Watching it run

A running program can be written as one line: the stack, and then what is left to do.

```
3 factorial @
3 3 1 - @ factorial @ * @
3 2 factorial @ * @
```

Moving a value to the stack doesn't change that line, since the value is only on the other side
of an invisible divider. Only a call changes it, or the end of a list that was run. So a *step*,
for someone who is watching, is not a step of the machine but a change of the line. `changes`
counts them.

The line is shown when everything before the next call is already on the stack:

```rust
    /// Whether the next step changes the line, or ends the program. Values that only
    /// have to be moved to the stack are there by then.
    pub fn is_settled(&self) -> bool {
```

Stepping *over* a call means going on until its result has been worked out. In most languages
that takes a look at the call stack. Here a result goes to the front of what is left to do, so
it is done when no more is left than there was before the call:

```rust
    pub fn has_reached(&self, left: &Left) -> bool {
        let items = self.frames.last().expect("there is always a frame").to_do.len();
        self.frames.len() < left.frames || self.frames.len() == left.frames && items <= left.items
    }
```

### Which calls could run at the same time

```
5 1 - @ fib @ 5 2 - @ fib @ + @
```

`5 1 - @` is next. But `5 2 - @` has both of its values already, so it doesn't have to wait for
anything. The first `fib @` does, since what it takes is under an `@` that hasn't run.

`evaluate/line.rs` finds this out without running anything. It walks along the line once with a
stack of what *would* be there. A value goes onto it. A call takes off as many entries as the
function has inputs, and leaves one entry that says "what this call gives":

```rust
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
```

It isn't known how many values a call will give, so a call that comes across such an entry has to
wait, and nothing below the entry counts.

**Lists.** The `@` in `(1 2 + @)` is part of a value, so it isn't a call. In `(1 2 + @) @` it is,
because the `@` after the list runs it. The list then gets a stack of its own in the walk, just as
it does when it runs, so nothing in it can wait for something outside.

**One call at a time.** `( n f @ -> n + @ )` takes one value, and its `+` takes two. That isn't a
contradiction. `f` only puts `n + @` in its place, and the `+` is a call of its own, with a color of
its own in the next line. If its second value isn't there yet, it has to wait, and `f` didn't. So a
call that has everything it needs can always be made early, whatever comes out of it.

**Order.** Two calls that print can't change places, even if neither takes anything from the
other. Nor can a definition and a call that may use it. For the call that wants to go first, only
what it does itself counts. But the ones in front of it can still turn into calls that print. So a
function in front counts as printing if any function that is mentioned in it does, or in what it is
given.

### Leaving out the arms

Many functions have one result, whatever their inputs are. They need no arms:

```
( n square @ -> n n * @ ) -> @
( a drop @ ) -> @
```

The first is short for a single `; . ->` arm. The second leaves out the result as well, so it
gives nothing back. Neither can miss an input, because the head takes anything.

As soon as there are arms, they have to cover everything. A missing arm could have meant
"give nothing" there too, but then a misspelled pattern would quietly take its inputs off the
stack. Whatever ran next would use the wrong values, and the mistake would show up far from
where it was made.

### Two outcomes

Many functions ask one question and have two answers. `?` says that directly:

```
( a _=#a eq @ ? [true false] ) -> @
```

The pattern sits in the head. The bracket holds what to give if it matches, and what to
give otherwise. The same form can end a longer function, taking the place of the last
two arms:

```
; (q m=.. _=#q) ? [(m) palindrome? @ ; false]
```

Outcomes are divided by spaces when each is a single value, and by `;` when one is
longer.

A type with two values can stand in for the bracket, so `? :bool` means
`? [true false]`. The outcomes are taken in the order the type lists them.

Everywhere else, `[ ]` is a sum type, and is only data. `-> [true false]` gives back the
type; `? [true false]` picks from it.

When the match fails, some names still have a value and some don't. In `n=0`, `n` is the
input, whatever it was. In `(f r=..)`, there may have been no list to take `f` from.
Using `f` in the second outcome is therefore an error, caught when the function is
defined:

```rust
    // When the match fails, some names have nothing to stand for.
    let lost_names = patterns.lost_names(inputs);
    let (matched, otherwise) = (Template::new(matched), Template::new(otherwise));
    if let Some((word, item)) = otherwise.free_words().find(|(word, _)| lost_names.contains(word)) {
        return fail(item.at, format!("`{word}` has no value here, because the match failed"));
    }
```

## 7. Types

A type is a function that gives back a sum type. There is no separate way to declare
one:

```
( bool @ -> [true false] ) -> @

( b:bool not @
; _=true  -> false
; _=false -> true
) -> @
```

`not` has no catch-all. `b` can only be one of two values, both have an arm, and the
interpreter can tell.

### Types that refer to themselves

A list of every number would never end, but a *description* of every number is short:

```
( nat @ -> [0 (s n:nat)] ) -> @
```

"A nat is `0`, or `s` with a nat." Inside a type a bare word is itself, and `n:nat` is a
hole that any nat can fill. `(s (s 0))` is a nat, standing for 2.

`nat` can't be replaced by its own contents, because that would never finish. So all the
types that a function needs are kept in one table, and a hole only holds a key to it:

```rust
pub enum Piece {
    /// This exact token.
    Exact(Token),
    /// `n:nat`, any one value of that type. Its name is only for the reader.
    Hole(Key),
    /// `0 .. 9`, any one word in the range.
    Between(Option<End>, Option<End>),
}
```

### Comparing with ranges

`[0 .. 9]` is a type too. It has ten values, and `[1 ..]` has no end of them. Both ends
belong to the range, and either can be left out.

This is also how Ratify compares numbers:

```
( n:[..] sign @
; _:[.. -1] -> negative
; 0         -> zero
; _:[1 ..]  -> positive
) -> @
```

In many languages a comparison gives `true` or `false`, and something else then turns that
into a decision. Here the arm *is* the decision, and there is nothing in between.

An end can be the value of an earlier name, so `; _ _:[#a ..] -> b` asks if the second
input is at least `a`.

Letters work the same way: `[a .. z]` uses the order Unicode puts them in. The two kinds meet
in the ten digits, which are both letters and numbers, so `5` is in `[! .. ~]` and in
`[0 .. 9]`.

### Looking up a type

`n:nat` means "run `nat`, and use what it gives". That has to happen before the
definition can be checked, so defining a function may mean running others first. Calling
the evaluator from inside itself would be recursion. Instead, the definition waits in a
frame while the type runs:

```rust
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
```

A type goes into the table before its holes are looked at. When `nat` turns out to need
`nat`, it is already there.

### Does a value belong?

A value belongs to a type if it fits *any* of the alternatives, and it fits one if *all*
of the holes are filled by values that belong. The holes ask the same question again
about a smaller value. As before, the open questions wait in a list:

```rust
struct Question<'a> {
    value: &'a [Item],
    key: &'a str,
    next_shape: usize,
    /// What the holes of the current shape still have to answer. `None` when
    /// no shape is being tried.
    holes: Option<Vec<(&'a [Item], &'a Key)>>,
}
```

`(s (s 0))` belongs to `nat` if `(s 0)` does, which it does if `0` does, which it does.
Each answer goes back to the question before it.

### Checking arms on values that aren't known

There are infinitely many nats, so the arms can't be checked by trying them all. The
trick is to try values that are only partly known, and to look closer only when an arm
needs it. Take these arms:

```
( n:nat f @
; 0      -> a
; (_=s m) -> b
) -> @
```

| Case | What happens |
|---|---|
| `?` | the first arm asks if it is `0`, and that depends. Split `?` into the alternatives of `nat` |
| `0` | fits the first arm |
| `(s ?)` | fits the second arm, whatever `?` is |

Every case has an arm, so every nat has an arm. If the second arm were `(_=s 0)`, then
`(s ?)` would depend on `?` again, and splitting it would find `(s (s 0))`, which nothing
fits. The error names that value.

The checker uses the same matching code that runs programs. The only difference is that
a question about an unknown has a third answer:

```rust
pub enum Answer {
    Yes,
    No,
    Depends(Unsure),
}
```

Numbers are split a little differently. `[0 ..]` has no alternatives to try, so the arm
says where to cut. If an arm asks for `[5 ..]`, the unknown becomes two: `0` to `4`, and `5`
and up. Each piece then has one answer. If an arm is missing for `0` in `sign`, the pieces
below and above it are covered, and `0` is what is left.

An input without a type is an unknown too. It stands for a value that no part of the
program mentions, so an arm that asks for something specific refuses it. That is safe: if
a later arm takes this value, it doesn't ask for anything, so it takes every other value too.

It is only safe as long as a refusal can't make an arm match. With a `.` that has a type, it can:

```
( a b c f @
; s:[-]=. _ _=#b r=.. -> yes
) -> @
```

If the first value isn't a `-`, then `s` leaves it, `_` takes it, and `_=#b` compares the second input
with itself. So an unfamiliar word always fits this arm. But a `-` goes to `s`, and everything
after it moves up by one. Now `_=#b` looks at the third input.

So here the unknown does split, into a value of the type and a value that isn't one:

| Case | What happens |
|---|---|
| `? ? ?` | `s` depends on whether the first one is a `[-]` |
| `- ? ?` | `s` takes it. The third input isn't the same as the second, so nothing fits |
| (not a `[-]`) `? ?` | `s` leaves it, and the arm fits |

The second case has no arm, and the error shows it. It writes `(something)` for a value that isn't
known, because for *some* values there is no arm. There can be others for which there is one, such
as `- 5 5`.

The same run shows which arms were never used. If every input has a type, those can
never run, and that is an error too.

Comparing two unknown numbers gives no single place to cut. For a finite range
the checker can try one endpoint at a time, so `[0 .. 1]` works like `[0 1]`.
For two unbounded ranges it asks for a catch-all. It does so for large ranges too, since there
are too many cases. So where numbers had to be tried like this, a catch-all that isn't needed is
no error. Otherwise, a change from `[0 .. 300]` to `[0 .. 99]` would turn an arm that has to be there
into one that must not.

Some functions need endless splitting. With `even` and `odd` types, the arms `e:even` and
`o:odd` do cover every nat, but no number of examples shows it. That takes a proof. After
1,000 cases the checker gives up and asks for a catch-all.

### Types with no values

`( bad @ -> [(s n:bad)] ) -> @` says that building a bad needs a bad you already
have. So there are none. The checker finds this by looking for one example of each type,
starting with alternatives that have no holes and working up from there. A function on
such an input can never be called, so it has nothing to cover.

### When a value doesn't fit

Calling `not` with `7` is an error at the call. An interpreter only finds out when the
call happens. The compiler should find many of these earlier.

In the short form, a type asks a question and promises nothing. `( d:digit is-digit @ ?
[true false] )` accepts any input, and the type decides which outcome it gets.

## 8. Context slots

```
( n <acc := 1> factorial @
; 0 -> acc
; . -> n 1 - @ <n acc * @> factorial @
) -> @
```

`<...>` does different work in the two places it appears:

- **In the head** it declares a slot and its default.
- **Before a call** it is run at once, and what it leaves fills the slot.

Running it means a frame of its own, the same as for a list. The only addition is
that each `;` ends one slot and clears the stack for the next.

Three details are worth seeing.

**Defaults reuse the normal path.** When a call leaves a slot empty, the call is
written out again with the default in place. `5 factorial @` turns into
`5 <acc := 1> factorial @`, and then runs like any other call. So a default can be any
code, such as `<b := 1 1 + @>`, with no extra rules.

**Slot names are left alone.** In `<acc := n acc * @>`, the first `acc` says which
slot to fill, and the second is a value. `fill_in` skips a word that comes right
before `:=`. Otherwise it would write something like `<5 := 4 5 * @>`.

**It can resume.** All the state of `factorial` is in `n` and `acc`. Stopping
`5 factorial @` after one step leaves `4 <5> factorial @`, and running that line
gives the same 120.

### Matching a slot

An arm can look at slots as well as inputs. The pattern has the shape of the call, with the
context last:

```
( list keep? <kept := ()> filter @
; ()       _          -> kept
; (x r=..) _ <(k=..)> -> (r) keep? <x (k) x keep? @ add-if @> filter @
; .                   -> kept
) -> @
```

The second arm takes `kept` apart to build a longer list. Slots go by position or by name
here too, so `<(k=..)>` and `<kept := (k=..)>` are the same, and a slot that isn't mentioned
isn't looked at. Each slot holds exactly one value, so each gets one pattern.

The code that works out which slot is meant is the same for a call and for a pattern:

```rust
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
```

A slot has no type, so for the checker it could hold anything. When an arm tests a slot,
another arm therefore has to cover the calls that fail the test.

A slot's name is taken off the stack as soon as its `:=` is reached. Otherwise
`<kept := cls @>` would empty the stack that the word `kept` was still sitting on.

## 9. Integers

30! has 33 digits, more than Rust's 64-bit numbers can hold. `integer.rs` does what
you would do on paper: it keeps a row of digits and carries from one to the next.
The only trick is that each "digit" runs from 0 to 999,999,999, so there are fewer
of them.

`+ - *` are built in. A program can't define functions with those names, so `+` means the
same thing everywhere.

## 10. How do we know it works?

Example tests check cases someone thought of. Ten tests go further:

- **The reader** gets every string of up to five characters from an alphabet of the
  18 most awkward ones, about 2 million programs. Each must be refused with an
  error or survive being written out and read again. A second alphabet does the same for
  text and comments.
- **The evaluator** gets 200,000 programs made of random pieces. Most are nonsense,
  and nonsense has to end in an error, never a crash.
- **The tokenizer in Ratify**, `examples/tokens.ry`, has to find the same tokens as
  `reader.rs` in every example, its own source included.
- **The checker** is compared with trying every input, on 6,000 made-up functions.
- **All of matching** is compared with a second matcher in `tests/pattern_model.rs`. It is written from
  the rules alone and shares no code, so it also notices if the checker and the programs make the same
  mistake. It makes up 250 definitions, and every verdict needs a reason: no row without an arm for
  one that is accepted, and a row that shows what is missing for one that is refused.
- **A `.` with a type** gets 3,000 definitions, and the programs themselves are the judge. What the
  checker accepts has to run for every row. What it refuses gets an extra arm at the end, and some
  row has to get there.
- **Empty stacks, slots and types that repeat** get 3,250 more, compared with a second,
  much simpler matcher that is only in the tests.
- **Two-way functions** run forwards on every small input and then back. The input has to be
  among the answers, and every answer has to give the same result.
- **Calls that could run at the same time** are made early in 15,000 random programs, with the
  result put in their place. The program has to end in the same way and print the same.
- **Integers** are compared with Rust's own on about 42,000 pairs of numbers.

This is a small version of the differential testing in the milestone plan, where
compiled programs will be compared with this interpreter. None of it is a proof.

The interpreters in the next chapter are tests as well. The same programs run here and on them,
and have to give the same results.

## 11. Going back

`( a b swap @ <-> b a )` works in both directions. Forwards, `<->` is the same as `->`. Backwards,
the function gets a list of results, and leaves a list with every row of inputs that gives them:

```
(1 2) swap <-> @            leaves  ( ( 2 1 ) )
(1 2) dup <-> @             leaves  ( )
((s (s 0))) add <-> @       leaves  ( ( 0 (s (s 0)) ) ( (s 0) (s 0) ) ( (s (s 0)) 0 ) )
```

There is always an answer, even if it is an empty list, so nothing has to be made up for results
that no input gives.

In most languages, undoing `f(g(x), 3)` means turning the expression inside out. Here the right
side of an arm is a row of steps, so it is undone by undoing each step, from last to first:

| Step | Undone by |
|---|---|
| a value | taking a value off the stack, and matching it |
| `name @` | going back through that function |
| `3 + @` | `3 - @` |

When that is done, every name on the left has a value, and the inputs can be built. That is why a
name can't be on the left only, and why the left can't have a `_`.

A call can have several answers, and a function can have several arms. Each of these is one way
to go on. They wait in a list, and the search takes the last one, goes on for one step, and puts
back what it finds:

```rust
/// One way that things could have gone.
#[derive(Clone)]
struct State {
    stack: Vec<Value>,
    active: Option<Rc<Active>>, // the innermost call
}
```

One check is needed at the end. In `( x f @ ; 1 <-> a ; n <-> (n b) )`, going back from `(1 b)`
through the second arm gives 1. But `1 f @` uses the first arm, and gives `a`. So the inputs only
count if they lead to the arm that was undone:

```rust
    /// Whether a call with these inputs is allowed, and uses this arm.
    pub fn leads_to(&self, inputs: &[Value], arm: usize) -> bool {
        let position = self.arms[arm].at;
        self.size().allows(inputs.len()) && self.check_inputs("", inputs, position).is_ok()
            && matches!(self.choose(inputs, &[], &Unknowns::new()), Choosing::Found(choice) if choice.arm == arm && choice.matched)
    }
```

`examples/two-way.ry` turns `((1 + 2) * 3)` into `(1 2 + 3 *)` in three arms. Backwards, the same
three arms are a parser.

Some searches never end, so there is a limit on the number of steps.

## 12. Interpreters in Ratify

A pattern that takes a program apart is most of an interpreter. This one is from William Byrd's
talk "The Most Beautiful Program Ever Written", and runs a Lisp with names, functions of one
input, and calls:

```
( e env eval @
; (_=lambda (x) body) _ -> ( v \ @ -> body ( y \ @ ; _=#x -> v ; . -> y env @ ) eval @ )
; (f a) _               -> a env eval @ f env eval @ @
; .                     -> e env @
) -> @
```

`env` is itself a function, from a name to its value. A Lisp function becomes a Ratify function
that runs the body in a larger `env`.

Three files in `examples` go on from there:

- `byrd.ry` has this one, the same as a Lisp program, and the same for a small part of Ratify.
- `lisp.ry` does all of Paul Graham's "The Roots of Lisp" in ten arms. It then runs the same
  interpreter written in Lisp.
- `ratify.ry` runs a part of Ratify that can do as much, patterns included.
- `ratify-in-lisp.ry` is the interpreter of `ratify.ry` again, as a program for `lisp.ry`.
- `self.ry` runs enough of Ratify to run itself.

A test counts the brackets, words and symbols in each:

| | in Ratify | in Lisp |
|---|---|---|
| Byrd's Lisp | 69 | 119 |
| "The Roots of Lisp" | 355 | 577 |
| Ratify, as small as Byrd's Lisp | 105 | |
| Ratify, as capable as "The Roots of Lisp" | 460 | 841 |
| Ratify that can run itself | 711 | (577) |

So Ratify is the shorter one for running Lisp, and for running a part of Ratify that can do as
much. It is **not** shorter when each has to run itself. The Lisp in Lisp can already do that at
577, because it uses so few operators. The Ratify one uses named functions and patterns, so it
has to define both, and matching alone is 323. Some care is needed with these
numbers:

- The Lisp programs here use only the operators that they define. With `cadr` and the like
  they would be 104, 475 and 799. Ratify in Ratify is then level with Lisp in Lisp at the small
  size (105) and just ahead at the large. Running the same language, Ratify stays well ahead.
- Byrd's own version uses `pmatch`, which brings patterns to Lisp, and is much closer to the one
  above. But `pmatch` has to be written first. `ratify.ry` includes its own matching.
- The two languages are not the same. This part of Ratify has no numbers or slots, a function
  takes one input, and only `_=word` compares.

## 13. In a web page

The `web` folder puts the same interpreter in a page. Three parts are between them:

- `web/src/workspace.rs` keeps the functions of every loaded file apart, and those that were
  typed in as well. Unloading a file takes its functions away, and brings back any that it
  had replaced. It also unloads the files that need it.
- `web/src/lib.rs` is what the page can call. WebAssembly functions only take and give
  numbers, so text is written to and read from the interpreter's memory.
- `web/site/worker.js` runs the steps on a thread of its own, for 30 milliseconds at a time.
  In between it can hear that Stop was pressed, so the page never freezes.

The page also shows the *environment*: every function there is, grouped by where it came from and
in the order in which a name is looked up. That order is lists being run, then the program, then
what was typed in, then the files, the last one loaded first. A function that can't be reached,
because a nearer one has its name, is crossed out. A function keeps the code it was made from only
so that this can show it.

There is a debugger as well. Going *back* a step sounds as if every earlier state has to be kept. But
a program always does the same when it starts from the same place and is given the same lines, so
`workspace.rs` runs it again from the start and stops one step earlier. The steps of a program
that has ended are found in the same way, a hundred at a time, and only if someone opens them.

`web/site/sw.js` keeps the page for use without a connection. All files of a version are kept
together, so a new page never runs with an old interpreter.

## 14. What comes next

A complete Ratify in Ratify, one part at a time. Going back with values that are not known yet.
Then types that take inputs, such as a list of any given type, and a check that recursive
functions end.

## Exercises

1. Predict the outline of `<a;>` and `<a>`, then check with
   `echo '<a;>' | cargo run -- --tree`. Should they mean the same thing?
2. Move `:` above `:=` in `MARKS` and run the tests. Which fail, and why?
3. `a//b` reads as just `a`. Would it be better if `//` only started a comment after a
   space? What would `http://x` read as in each case?
4. Write `last` and `drop-last` in the short form.
5. Write `fibonacci` with two slots, so that it can be resumed the way `factorial`
   can.
6. Write `clamp`, which takes a number, a low end and a high end, and gives the nearest
   number between them.
7. `(a=. b=.)` gives a single item to `a`. Write a pattern that would give it to `b`
   instead.
8. `( x:[] absurd @ ; 0 -> 1 ) -> @` is refused, but `( x:[] absurd @ ) -> @` is not. What
   happens when you call the second one?
9. Write a `tree` type whose branches hold a nat, and a function that adds up all of
   them.
10. Why does `( a:nat b:nat f @ ; x _=#x -> same ) -> @` give the example `0 ( s 0 )`,
    and not `0 0`?
11. Write `depth`, which says how many values are on the stack and leaves them there.
12. Write `fold`, so that `(1 2 3) 0 + fold @` gives 6. It should also take a function without a
    name in place of `+`.
13. Why does `( x \ @ ) @` say that `\ @` isn't in a function, and `( x \ @ -> ) @` work?
14. Write `count`, which gives the number of items in a list. Does it work on text?

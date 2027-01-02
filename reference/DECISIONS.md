# Ratify syntax decisions

Newer syntax wins where it conflicts with the README and notes, both those on `main`
(2021-2023) and the newer ones on the `no-recursion` branch (2024). "The README" here is that
older one, now `notes/README-2024.md`. The branches are those of the repository that came before
this one; their code is in `archive`.
Older ideas are kept below until each one is adopted or dropped on purpose.

## Decided by Sonus

| Topic | Decision |
|---|---|
| Names in patterns | A bare word binds, with or without a type: `x`, `d:digit` |
| Values in patterns | The left side of `=` is always `name[:type]`, or `_` for no name: `_=digit` |
| Numbers in patterns | `0 -> acc` matches zero with no `=` |
| Earlier names | `_=#b` compares with the value of `b`; `_=b` is always the word "b" |
| Exact lists | `(f b l)` matches exactly three items; `w=(f b l)` also names the list |
| Rest of a list | `b=..`, as in `(f b=.. l)` or `(r=..)`; `()` is empty |
| Optional items | `f=.` takes one item or none, as in `(f=. r=..)` |
| Sum types | `[a b]` is a sum type. In a pattern, `=` takes one apart (`[f r=..]`) and `:` asks if a value is one of its alternatives (`d:[0 1 2]`) |
| Two outcomes | `? [matched otherwise]`, after the last arm's pattern or after the head: `( a _=#a eq @ ? [true false] ) -> @` |
| Types | A type is a function that gives a sum type. `b:bool` runs `bool` and uses the result |
| Outcomes by name | `? :bool` uses the two values of a type as the outcomes |
| Values outside a type | An error, at compile time where possible and otherwise when the call runs |
| Errors | `value ?! @` stops the program, for a mistake in it. Nothing catches it. A failure to be dealt with is a value, `(ok value)` or `(error reason)`, as in Rust |
| No name, and calling itself | `\` for both, for now. `.:: @` (2024) would fit once there are paths such as `factorial::fac` |
| No "none" value | Having nothing on the stack is not a value |
| Arms | `->` divides a one-way arm, `<->` a two-way arm (unification) |
| Slot default | `:=`, as in `<acc := 1>` (replaces `<acc @ 1>`) |
| Slot call | Positional `<4;;2>` or named `<c := 5>`; an empty slot uses the default |
| `<...>` in an arm's result | Evaluated, then injected into the next call |
| Coverage | Arms must cover every input or the program does not compile |
| Missing arms | An error when a function has arms. `; . ->` says that nothing is meant |
| Numbers | Integers are built in |
| Built-ins | Can't be defined again |
| Printing and reading | `!`, as in `{hello} ! @` (replaces `-> -> -> @`) |
| Comparing | Belongs in patterns and types, not in operators that give `true` or `false` |
| REPL | Can load files first, or start empty |
| Text | `{hi there}` is a short way to write the list `(h i \s t h e r e)`. List patterns work on it, and there is no second pattern syntax |
| Comments | `// ...` and `/* ... */` |
| Documentation | Comments like Rust's: `///` and `/** */` for what follows, `//!` and `/*! */` for the file |
| File extension | `.ry` |
| The interpreter | Avoids recursion wherever it can |
| What a function takes | Only what its head asks for. It pushes the result of the arm that matched, and that is all it does. A call in that result is a call of its own, and what it takes has nothing to do with the function that put it there. So `( n f @ -> n + @ )` takes one value, and the `+` takes two |

## Suggested by Sonus, still being explored

- A way to declare functions, or whole libraries, as fixed. Today a function looks up other
  functions when it runs. If a program loads `examples/basics.ry` and then defines its own
  `onto`, `reverse` stops working, because it uses the new one.
- Backburner: a "category checker" that recognizes when a program's own functions
  have the same structure as arithmetic, and runs them as machine arithmetic. The
  README's Naive Musings describe the same idea.
- **Which function a name means.** Importing would have a flag that allows shadowing, and
  a bare import would not allow it. Later, a library could declare a contract that allows
  shadowing when the types of the functions match, and anything else would need a "force"
  flag as well.
- **Several patterns for one arm, and "starts with this text".** Open. What is known so far:
  - `;` isn't needed between the choices, because parentheses already group each one.
    `;` could still be allowed.
  - `[(_:space _=..) ()]` as a pattern would be ambiguous. It already means a sum type with
    these two alternatives, matched by its structure. A choice of patterns needs a form of
    its own.
  - A type covers many of the cases: `(f:[atom car cdr] x)` in `examples/lisp.ry` is one arm for
    three words. What is missing is a choice between patterns that name different things.
  - Text to match goes on the right of `=`, and a list can only have one `=..`. So
    `({<=>}=.. r=..)` is wrong on both counts.
- Too few items for a call: compile error, no-op, a partial function, or an arm
  that handles it. Different contexts may want different ones.

## Proposed, waiting for a yes or no

| Topic | Proposal |
|---|---|
| Functions without a name | `\` stands where the name would be: `( n \ @ -> n n * @ ) @`. From the README, which reserved `\` for this. It is a plain value, so `map` can take it, and `@` calls it. `-> @` checks it and leaves it on the stack |
| Calling itself | `\ @` in a result calls the function that it is in, with or without a name. A bare `\` there is the function as a value |
| Matching code | After `=`, a symbol stands for itself: `(_=@ r=..)`. `#` before one means exactly this: `_=#..`, `_=#:`, `_=#=`. `(a=.. ; r=..)` matches a list at its first `;`, and `(r=..)` also matches a list that has some. Right after `=`, `->`, `?` and `<->` are looked for and don't end the pattern: `; _=-> -> arrow` |
| Names inside inner definitions | See "Definitions inside results" |
| No arms | `( n square @ -> n n * @ )` is short for one `; . ->` arm. `( a drop @ )` gives nothing back |
| Leaving out `->` | Not allowed. `( a b swap @ b a )` could be read, since the first `@` ends the head, but a missing `;` would then be hard to notice |
| Return types | Not built. The notes write `name @ -> type`, but `->` now starts a result there. `( a b eq @ :bool ; ... )` would match how `:` is used elsewhere |
| Repeating | `ds:digit=..` is any number of items that are each a digit, and `s:[-]=.` takes an item only if it belongs. "One or more" is `d:digit ds:digit=..`, with no form of its own |
| The bar | No `\|`. See "What `\|` could be" |
| `_` and `.` | `_` ignores one input; `.` is a whole arm that matches anything, short for `_=..` |
| The empty stack | The inputs of a call are a row of values, so list patterns work on them. In a head, `v=.` takes one value or none, and `s=..` takes the whole stack. An arm with nothing before its `->` matches when there are no inputs |
| Matching slots | A context goes last in an arm's pattern and looks like one in a call: `; 0 <acc> -> ...`, `; _ <done := (d=..)> -> ...`. A slot that isn't mentioned isn't looked at. They are read in the order in which they are written, so `<b := x ; a := _=#x>` works whatever the order in the head is, and a `#` can only look to the left |
| What `!` does | A list is printed. The word `line` reads a line as text, or gives the word `end` when there are no more. Any other word is an error, which leaves room for reading other things |
| A `..` name | Stands for the items, not a list: `(r)` is the rest as a list |
| A missing `f=.` | Stands for no items, as an empty `r=..` does. `(f)` is then `()` or `(x)` |
| A failed match | In the second outcome, a name for a whole input keeps its value; using a name from inside brackets is an error |
| Dividing outcomes | Spaces between single values; `;` when one is longer |
| Words inside a type | A bare word is itself, and `name:type` is a hole for any value of that type: `[0 (s n:nat)]`. Accepted for now, until a case shows it to be awkward |
| Ranges | Comparing is belonging to a range: `[0 .. 9]`, `[1 ..]`, `[..]`, `[a .. z]`. Both ends are included. In a pattern an end can be a name: `b:[#a ..]` |
| Less-than | Not built in. `examples/basics.ry` defines `<` with ranges |
| Two-way arms | `left <-> right`. Forwards, the same as `->`. The right side may call other two-way functions, and do arithmetic with a number that is written out. Every name has to be on both sides, and nothing can be ignored |
| Going back | `(results) name <-> @` leaves a list with every row of inputs that gives those results: `(16) f <-> @` could leave `((-4) (4))`. The form of the answer is from `grammer_and_logical.txt` |
| Arms that only go one way | A function with a `->` arm can't go back, unless that arm always ends in `?! @` |
| Unknown slot | `.` asks unification to solve for it: `<4;.;2>` |

## Choices the reader makes (easy to change)

- `( ) < > [ ] ; @ # : := = -> <->` end a word without needing spaces. The README
  describes this for its own symbols, but the 2023 interpreter only did it for `( )`.
- `.`, `..`, `_` and `?` are symbols only when they stand alone.
- `<` or `>` just before `@` is a comparison. Anywhere else it is a bracket, and
  `\<` is the word. `<=`, `>=`, `<=>` and `==` are always words.
- Unbalanced brackets are errors. The README turned them into plain words.
- `\s`, `\n` and `\t` are a space, a new line and a tab, in text and in words. `\u{e9}` is any
  character by its number. `\` before another ordinary character is an error.
- In text, `\{`, `\}` and `\\` are themselves. Braces that come in pairs need no `\`.
- Letters remember that they came from text. It doesn't affect equality, but a letter in
  text is never a name.
- A list of letters is shown as text if at least one of them came from text. Text
  that a program has emptied is shown as `( )`. `--lists` shows all text as lists.
- `/* ... */` can be nested. `//` starts a comment even in the middle of a word.
- `///` goes before a definition or the `;` of an arm, and `//!` before all code. Anywhere
  else they are errors.

## Choices the evaluator makes (easy to change)

- `-> -> @` takes a word apart into letters, and joins a list of words into one word, as in
  the README. `{42} -> -> @` gives the number 42.
- A character is a Unicode code point, so some emoji and accented letters are several.
- Calling a name that isn't a function is an error. The README left the word in place.
- Too few inputs is an error. The 2023 interpreter filled the gap with nothing, which
  is how the README's `cls` stops.
- Types given by name are looked up once, when the function is defined.
- With `?` in the head, a type asks a question and is not a promise: `d:digit is-digit @
  ? [true false]` accepts any input.
- With types on every input, an arm that can never run is an error, including a catch-all
  that isn't needed. The one exception is a catch-all after a comparison of two numbers from
  ranges. Whether that one is needed depends on how large the ranges are, so it may be there.
- Arms are checked by splitting unknown inputs into the alternatives of their type, only
  where an arm asks. After 1,000 cases a catch-all is required. An input without a type is only
  split for a `.` with one, into what the `.` takes and what it leaves.
- `? :bool` takes the outcomes in the order the type lists them, so `[false true]` would
  give the opposite answers. As types, the two are the same.
- Belonging is checked at every call, so functions that call themselves on large values
  are slow.
- `!` adds no new line. The README also read input when given an empty list, but then
  printing empty text would wait for the user, so a word asks for input instead.
- Three or more arrows before `@` are an error.
- The whole stack means that of the program being run. A list that is run has its own, so
  `(a b cls @ c) @` gives `(c)`.
- Inputs are shared out as in a list: single ones first, then `=.` from the outside, then
  `=..`. A head can have one `=..`.
- In a head, a type on `=.` or `=..` is a promise about each value, as it is for one value. It
  doesn't decide how many are taken. In a pattern it is a question, and an optional item that
  doesn't belong is left for the next part.
- A type on `=.` can't use `#`.
- With `?`, an arm's own names for its inputs only have a value in the second outcome if
  the match can't fail because of the number of inputs.
- A slot's name leaves the stack when its `:=` is reached, so what fills the slot can't
  take it. A default that leaves nothing is an error.
- A list is printed as its contents with spaces between them.
- `007` and `-0` are words, not numbers, so they are in no range of numbers.
- A range is over letters if its ends are letters. Digits are both, and `[0 .. 9]` is over
  numbers.
- Comparisons of two inputs can be checked for small finite ranges. Comparing two unbounded ranges still needs a catch-all.
- An input's type can't depend on another input: `b:[#a ..]` is an error in the head.
- In the REPL, a line that fails changes nothing. Files that are loaded leave their results
  on the stack.
- `[a b]` and `[a ; b]` match the same patterns, but `#` sees them as different values.
- A name used twice in one arm is an error. A name in an arm may reuse one from the head.
- Integers can be any size. The built-in operations are `+ - *`.
- Numbers in patterns are compared as text, so `007` does not match `7`. Arithmetic
  always gives the plain form.
- Slots go right before the function's name, in the head and in a call. Positions come
  before names, as in `<4 ; c := 5>`.
- A slot holds exactly one value. Its default runs at each call that needs it, and
  cannot use the inputs.
- An error shows where the `?!` is, not where the call came from.
- Functions that are defined in a list stay there.
- A function without a name is read and checked at every call.

## Definitions inside results

- Names from outside are filled in, as in 2023, except where the inner definition has a name of
  its own with that spelling. That one hides the outer one, as in most languages.
- In the inner patterns, a bare word is always a new name, and `_=make` is always the word
  "make". Before this, an outer `make` would have replaced both.
- `_=#x` in an inner pattern compares with the outer `x`. It becomes `_=5`, or `_=#(a b)` for a
  list, which is a new form: `#` before a list means exactly this value.
- Other values are put in as data, so a word in them is never taken for one of the inner names.
  A value in brackets is put in as a single sealed item, and opened when it is reached.
- `#x` anywhere else in an inner definition puts `x` in as code, for building functions out of
  parts. In the arm `(ps=..) (bs=..) -> ( #ps \ @ -> #bs )`, the inner function gets its inputs and its
  result from two lists. Not used yet.

## Toward the calculus of inductive constructions

What Ratify has, and what each part corresponds to:

| Calculus | Ratify |
|---|---|
| Inductive type | `[true false]`, `[0 (s n:nat)]` |
| Case analysis that must be complete | arms on a typed input |
| The empty type and its eliminator | `[]` or `[(s n:bad)]`, and a function that can never be called |
| Types computed by functions | `b:bool` runs `bool` |

What is missing: types that take inputs or depend on another input, a check that
recursive functions end, and levels of types (a type of all types that contains itself
makes the logic inconsistent).

## What writing the tokenizer showed

`examples/tokens.ry` is the first longer program. These were awkward:

- A pattern can't say "starts with this text". `{<=>}` at the front of a list has to be
  written `(_=\< _=\= _=\> r=..)`.
- Several patterns can't share one result. `read-word` had eight that differ only in
  what they match. Types cover some of these, and four are left.
- `<...>` can't use what is on the stack around it, so passing on a result takes a helper
  function (`add`).
- There is no type for "any list", so most functions need a catch-all that never runs.

## What the functions in the notes showed

`examples/notes.ry` has the functions that come up most often in the notes on all three
branches, in the current syntax. `cls`, `eq`, `NAND`, `cons`, `cond`, `map`, `reverse`, `dup`
and `swap` are each in several files. What came up while writing them:

- A function that takes `=..` reaches the whole stack of whatever called it. Any function
  that calls `cls` does so too, and its head doesn't say so.
- Slots have no types, so an arm that matches one always needs a catch-all after it.
- The brainf\*\*\* interpreter and `rtfy` are not written yet.

## What the interpreters showed

The aim is the shortest clear interpreter, because taking programs apart is what patterns are
for. The first Lisp here had a prompt, `define`, arithmetic and error messages. It was replaced,
because that is a Lisp product and says little about Ratify.

- `(f:[atom car cdr] x)` handles three operators in one arm, since they are also the names of
  functions.
- `env` as a function is shorter than a list of pairs, and needs no code to search it.
- Ratify in Ratify needed patterns for `@`, `->` and `;`, which are now there.
- It also turned up two mistakes in this interpreter. A list of arms could be taken for a
  definition, and a `\` inside a value was replaced when the value was put in a function.
- 6 of the 32 arms are only there to cover everything.
- Ratify that runs itself (`self.ry`) takes 711, and Lisp that does takes 577. Of the 711, 323 are
  for matching.
- A name can stand for loose code. `r` in a result then runs it, and `(r)` keeps it as data. An
  interpreter in Ratify has to use the second one everywhere.
- `_==` looks like `_` and `=` and `=`, but `==` is a word. Easy to get wrong.
- Two `..` with a known symbol in between, `(p=.. _=-> body=..)`, would be as certain as two
  sections with a `;`, by always taking the first one. Not built.

Ideas for later:

- Catching a mistake in code that a program runs. An editor or a Ratify prompt written in Ratify
  needs that. `!?` did it for a short time and was removed.
- `eval` that runs backwards, as in the second half of Byrd's talk. Two-way arms can't do it,
  because `(_=quote x) env -> x` drops `env`. That needs a value that is not known yet, which is
  what `.` was meant for: `(. 0) nand @`.

## Toward Ratify in Ratify

A complete Ratify in Ratify is the way to compile itself one day. It is also a test of the
language: what is awkward there is a reason to change something.

| Part | In Ratify so far |
|---|---|
| Text to tokens | `tokens.ry`, all of it |
| Tokens to lists | nothing yet |
| Matching, filling in, running | `self.ry`, for functions of one input with arms |
| Several inputs, `=.`, slots, `?`, heads without arms | nothing yet |
| Types, ranges, checking that arms cover everything | nothing yet |
| Two-way arms | nothing yet |

Going through these in order, each part can be tested against the interpreter in Rust.

## What `|` could be

The notes use `|` for three things that don't go together:

1. A divider between arms (`__And_back_again.md`). `;` does this now.
2. A line between the values a function takes and those it only looks at (`_NEW_SYNTAX.md`):
   `((a|b) eq (.|a => true) ...)` leaves `a` on the stack.
3. "Or", in types (`about_damn_types.txt`) and grammars.

The second is only a shorter way to write something. `( a| b f @ ; ... -> r )` would mean
`( a b f @ ; ... -> a r )`. Naming the value and giving it back says the same, and it shows in
the result what is left on the stack. It would need a `|` in every arm, and a function could
say in two ways what it does to the stack. It would not warn about functions that call `cls`.

The third has no other form today, so if `|` is ever used, that is the better use: a choice
between patterns, `; (_:space _=..) | () -> done`. Every choice would have to give the same
names. The tokenizer is the one place so far that wants it. `read-word` had eight arms with
the same result. Types brought that down to four, and `|` would make it one.

## Known limit

- Lists are copied often, so very long or deeply nested ones are slow. Wrapping a value
  20,000 lists deep and unwrapping it takes about a minute.

## Older ideas kept, not yet placed

- `.ry` files as Markdown documents with code in blocks. Tried and set aside in favor of
  documentation comments.
- `?` queries, such as `((? square @ -> 16)) ? @`. `?` now divides outcomes, so these
  would need `<->` and `.`
- Lists where the next-to-last name takes the leftovers, `(F B L)`, with `_F` / `F_`.
  Exact lists now use that spelling, and `b=..` covers the need
- `-> -> -> @` for printing, now `!`
- Get Spec (`name -> @`), and running a list in its own scope
  (`-> -> -> -> @`)
- Types as sets of alternatives: `bool:::(t f)`
- `<=>` total order (total_order.txt)
- Anonymous functions as `((params) -> (...))`, now `( params \ @ -> ... )`
- `.:: @` for a call to itself (`_NEW_SYNTAX.md`), now `\ @` as in the README
- An interpreter written as arms over a window of tokens (repl.txt)

### From the `no-recursion` branch (2024)

- Repetition inside patterns: `? * +` for zero or one, any number, and at least one. `f=.`
  and `r=..` cover the first two, `x xs=..` is at least one, and a type covers repeating a
  group (`+#(conds => outs)`), as in `arms:arm=..`.
- Types as a grammar: `[0 :Nzd]:Digit`, `{-? :Nzd :Digit*}:Int`. Holes and ranges cover part of
  this. Repetition in a type is missing.
- Leaving a value out of a type: `:digit!0` or `digit~0`.
- Types with inputs: `<T>`, as in `option<T>` and `lst<T>`.
- `{ }` for joining the parts of a product into one word, against `( )` for keeping them apart.
- Seeing the rest of the stack from a pattern without taking it: `( .. | a b name @ )`.
  `s=..` can take it and put it back.
- Helper functions that belong to one function, and paths to them: `factorial::fac`.
- Functions that hold named values, as in `model-of myCar @`.
- Active functions, which run on every value that reaches the stack.

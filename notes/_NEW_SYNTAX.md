# r@tify's Syntax

The following is a work-in-progress attempt at providing a comprehensive guide to r@tify's syntax. This is a living document and will be updated as the language evolves.

## Table of Contents
<!--Numbered list starting at zero-->
0. [Introduction](#introduction)
1. [Table of Patterns](#table-of-patterns)
    1. [Key, Word/Structure/Symbol, Patterns](#key-wordstructuresymbol-patterns)
    2. [Key Patterns, Continued](#key-patterns-continued)
2. [Comments](#comments)

## Introduction

## Table of Patterns

### Key, Word/Structure/Symbol, Patterns

| Pattern | Example(s) | Description |
| :-----: | ---------- | ----------- |
| `@` | `cls @` | Function call |
| `(`...`)` | `(a 3 b 2)` | List enclosure |
| `-> @` | `((v) cls (. => cls @)) -> @` | Function definition |
| `=>` | `((v) cls (. => cls @)) -> @` | Function match arm delimiter |
| Match wildcards |||
| `.` | `((v) cls (. => cls @)) -> @` | Match wildcard, exactly one |
| `_` | `((v) mt_stk (_ => t) (. => v f)) -> @` | Match wildcard, none |
| `?` | `((v) to_lst (? => (v))) -> @` | Match wildcard, zero or one |
| `*` | `((v) cls (* =>)) -> @` | Match wildcard, zero or more |
| `+` | `((v) cls (+ =>)) -> @` | Match wildcard, one or more |
| ----- |<p style="text-align: center;">----------</p>|<p style="text-align: center;">-----------</p>|
| `#` | `((#) cls (+ => cls @)) -> @` | Don't associate argument with parameter name |
| `#` | `((a b) arg0_is_b (#b . => t) (.. => f)) -> @` | Match value, instead of parameter arg. |
| `#` | `((lst) rest ((? cdr#*) => (cdr))) -> @` | Specify alias (only uses `*` and `+` wildcards) |
| `\|`| `((#\|) mt_stk (_ \| => t) (. \| => f)) -> @` <br> `((b #\|) copy_bottom (. + \| => b)) -> @` | Stack \| Args. delimiter <br> (only args. are popped from the stack) |
| `->` | `((a # -> bool) eq (. a => t) (. . => f)) -> @` | Specify return type |
| `->` | `((a # -> bool) -> (. a => t) (. . => f)) -> @` | Lambda `->` Instead of function name |
| `:` | `((#:bool #:bool -> bool) NAND (t t => f) (. . => t)) -> @` | Specify value types |
| `<`...`>` | `((# #:T) eq_types<T> (.:T . => t) (=> f)) -> @` | Specify generic types |
| `[`...`]` | `((#) one_of_abc ([a b c] => t) (. => f)) -> @` | Match several values |
| `{`...`}` | `((n {acc#1}) fac` ... `) -> @` | [Default arguments](#default-arguments)|
| `{`...`}` | `((n) factorial (. => n 1 fac @)) {` ... `} -> @` | [Helper functions](#helper-functions) |
| `::` | `3 1 factorial::fac @` | Path namespace qualifier |
| `.:: @` | `((#) cls (+ => cls:: @))` | Path qualified recursive call |
| `.:: @` | `((#) cls (+ => .:: @))` | Unnamed recursive call |
| `.:: @` | `((#) -> (. => .:: @))` | Anonymous recursive call |
| `+#` | ... | [Repetition matching](#repetition-matching) |

### Key Patterns, Continued

#### Default Arguments

In this instance, the `{`...`}` syntax is used to specify default arguments. The `#` symbol is used to specify the name of the default argument. Here, the `acc#1` argument follows the `n` argument. The `acc#1` argument is initialized to `1` if it is not positionally present in the function call, denoted by `{`...`}` containing the value to be used in place of the default. The compiler/interpreter will reject the function specification if it cannot determine how to handle the arguments being passed to the function. (e.g. passing `9 3 {4}` to `(({a#5} b {c#2}) foo ...` works, with a=5 (because there is no `{`...`}` around `9`), b=3, and c=4, but passing `9 {3} {4}` to `(({a#5} b {c#2}) foo ...` will not work, as the function expects the pattern `{.} . {.}`, but got `. {.} {.}`).

```Ratify
((n {acc#1}) fac                  // include acc# with a default value of 1
 (0 => acc)                       // omit `{`...`}`
 (. => n 1 - @ {n acc * @} fac @) // set acc# to value other than the default
) -> @
```

Here is an approximation of the stack trace for `3 fac @`:

```text
3 fac @
---
3 1 - @ {3 1 * @} fac @
2 {3 1 * @} fac @
2 {3} fac @

2 1 - @ {2 3 * @} fac @
1 {2 3 * @} fac @
1 {6} fac @

1 1 - @ {1 6 * @} fac @
0 {1 6 * @} fac @
0 {6} fac @
===
6
```

#### Helper Functions

```Ratify
((n) factorial (. => n 1 fac @) {
    ((n acc) fac
     (0 . => acc)
     (. . => n 1 - @ n acc * @ fac @)
    ) -> @
}) -> @
```

```text
3 factorial @
---
3 1 factorial::fac @
3 1 - @ 3 1 * @ factorial::fac @
2 3 1 * @ factorial::fac @
2 3 factorial::fac @
2 1 - @ 2 3 * @ factorial::fac @
1 2 3 * @ factorial::fac @
1 6 factorial::fac @
1 1 - @ 1 6 * @ factorial::fac @
0 1 6 * @ factorial::fac @
0 6 factorial::fac @
===
6
```

#### Repetition Matching

```Ratify
(( fn:@ -> @ ) wrap
 ( (param_lst#. . +#(conds#* => outs#*))
   => (param_lst -> #(conds => (outs))) -> @
 )
) -> @
```

## Comments

Pragmatically speaking, I should include default types (or have a way to build them that maintains parity with native types).

```Ratify
((n) factorial (0 => 1) (. => n fac @) {
    ((n {acc#1}) fac
     (. => acc)
     (. . => n 1 - @ n acc * @ fac @)
    ) -> @
}) -> @
```

```Ratify
factorial#(
    (n#:int -> :int)
    (0  => 1)
    (. => n 1 -@ @ n *@ @ factorial@ @)
):<>

quote#(()(=>)):<>

atom#((#)((+) => t) (. => ())):<>

eq#((# b# -> :bool)(b@ . => t)(.. => false)):<>

car#((#)((f# #* => f@))):<>

cdr#((#)((? r#*) => (r@))):<>

cons#((a# # -> :(T*))(. (r#*) => (a@ r@))):<T>

append#((a# # -> :(T*))(. (r#*) => (r@ a@))):<T>

cond#(
    (#)
    (((c#* o#*) r#*) => ((r) cond@ @) o@ c@ @ .#if@ @)
    {
        if#(
            (# o# #)
            ((r#*) . () => r@)
            (. . t => o@)
        ):<>
    }
):<>

((#) cond (((c#+ o#.) r#*) =>
        ((r) cond @) o c @
        ((. . .) ->
            (. (out#*) t => out)
            ((cont#*) .. => cont)
        ) -> @ @
)) -> @
```

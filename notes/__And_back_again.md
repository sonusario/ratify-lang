# Ratify wasn't so Bad

```Redux
quote atom eq car cdr cons cond

Looking for ways of breaking apart products that don't have named fields (think stitch and rip).
Need to identify names vs types vs terms, all of which need to be products that can be broken down into the parts that compose them

(
; \s#x -> :x
):quote





((val) myCar
 (make-of  ->    Ford)
 (model-of -> Mustang)
 (year-of  ->    1969)
) -> @

make-of myCar @
---
===
Ford




((obj-name make model year) makeCar
    (->
        ((val) obj-name
         (make-of  ->  make)
         (model-of -> model)
         (year-of  ->  year)
        ) -> @
    )
) -> @


thisCar Tesla Roadster 2077 makeCar @ model-of thisCar @
---
((val) thisCar
 (make-of  ->    Tesla)
 (model-of -> Roadster)
 (year-of  ->     2077)
) -> @ model-of thisCar @

model-of thisCar @
===
Roadster








x:(=> 3)
3:(
    Digit => 3
    Char => 3
)
Digit:(
    0 => 0 |
    1 => 1 |
    2 => 2 |
    3 => 3 |
    4 => 4 |
    5 => 5 |
    6 => 6 |
    7 => 7 |
    8 => 8 |
    9 => 9 |
)

( '<x> => <x> )

'5 => 5

function modification rules
stack modification rules
stack functions

//idk about this one, mainly because I don't like implicit syntax
(<x> x# eq @ Bool true; false)

(<x> eq @ (x# => Bool true; . => Bool false) @)        // [. ? * +] == [1 maybe 0+ 1+]

(<x> x# eq @ (Bool true); . . eq @ Bool false)

(
    <x> x# eq @ Bool  true;
    .  .   eq @ Bool false;
)

(a b c) // product "abc"

(=> a b c) // anonymous function that takes no arguments returns "a b c"

// This needs some work. It is obvious to me that it forms a sum type, but the syntax is not clear.
(Bool @ true; Bool @ false) // function Bool that takes no arguments and returns true or false

(<a> Point @ <a> <a> Point) // function Point that takes one argument and returns a Point 

(<a> Maybe @ Nothing; <a> Maybe @ a# Some)


eq car cdr cons cond

(<x> x# eq @ t) // if no match arms match, then `()` is returned, otherwise `t` is returned
((<f> *) car @ f#)
((? <r*>) cdr (r#))
(<f> (<r*>) cons @ (f# r#))

(
    <n> factorial @ => 1 n# (
        <acc>  0  help @ -> acc#;
        <acc> <x> help @ -> acc# x# * @ x# 1 - @ help @
    ) -> @ @ // anonymous helper function with the internal name of `help`
) => @ // tail-recursive factorial function

// -> // The single arrow denotes an anonymous function, but uses a name for the sake of recursion
// => // The double arrow denotes a named function

```

```Ratify
privacy scope
method path access
repetitious pattern matching

// (a b c) => (a b c)
// {a b c} => abc
// ((a b c)) => (a b c)
// {{a b c}} => abc
// (()) => ()
// {} <==> ()
// (() a b c) => (a b c)
// {() a b c} => abc
// {{} a b c} => abc

(Bool @ [true false])

(Nzd @ [1 2 3 4 5 6 7 8 9])

(Digit @ [Nzd: 0])

(<t> ? @ [() t#])
(<t> + @ {t# t# *:})
(<t> * @ {t# +: ?:})

(<x> x# eq @ Bool:)
((<f> <*:>) car @ f#)
((<?:> <r *:>) cdr @ (r#))
(<f> (<r *:>) cons @ (f# r#))

(Int @ {- ?: Nzd: Digit: *:})

(-) - (-) => subtract (manage sign)
(-) - (+) => add (negative result)
(-) + (-) => add (negative result)
(-) + (+) => subtract (manage sign)
(+) - (-) => add (positive result)
(+) - (+) => subtract (manage sign)
(+) + (-) => subtract (manage sign)
(+) + (+) => add (positive result)

{[a b] [c d e]} => [ac ad ae bc bd be]
[[a b] [c d e]] => [a b c d e]
[[a b] [{c d} e]] => [a b cd e]


// <acc # 1> indicates that the function does not take acc as an argument that
// matches the value of 1 but instead is a default value of 1
(
; <acc #      1     >  0  factorial @ => acc#
; <acc # acc# n# * @> <n> factorial @ => acc# n# 1 - @ factorial @
)
// This factorial never accepts two arguments when being called externally.
// Calling itself allows for the acceptance of two arguments. For this reason,
// we would call `acc#` an associated argument of function `factorial` of `n#`

(
; <a #    1     >  0  ! @ => a#
; <a # a# n# * @> <n> ! @ => a# n# 1 - @ ! @
)
```

```Ratify
// [De]structures and [Re]structures
{...} // chars
[...] // sums
(...) // products
<...> // locality and generic types

// Pattern matching
_ // wildcard
_ = val // wildcard for specific value
.. // wildcard for multiple values
.. = val0 ... valN ; // wildcard for multiple values
id // identifier for any value
id = val // identifier for specific value
id = .. // identifier for multiple values
id = 
```

```Ratify
(
; <acc #  1       > =0 factorial # -> acc
; <acc # acc n * @>  n factorial # -> acc n 1 - @ factorial @
) -> @

(
| <acc        # 1> =0 factorial # -> acc
| <acc # <acc # 1>  n * @> n factorial # -> acc n 1 - @ factorial @
) -> @

(
| <acc        # 1> =0 factorial # acc
| <acc # <acc # 1>  n * @> n factorial # acc n 1 - @ factorial @
) -> @

(
| <acc #  1       > =0 factorial # acc
| <acc # acc n * @>  n factorial # acc n 1 - @ factorial @
) -> @

(acc#1 n factorial =>
|   _         0 -> acc
| <acc n * @> _ -> acc n 1 - @ factorial @
)

(
; <a #   1    > =0 ! # -> a
; <a # a n * @>  n ! # -> a n 1 - @ ! @
) -> @

(
|  a#1    n=0 ! -> a
| <a n * @> _ ! -> a n 1 - @ ! @
) -> @

(
| acc#1     n=0 factorial -> acc
| <acc n * @> _ factorial -> acc n 1 - @ factorial @
) -> @

(factorial
| acc#1     n=0 -> acc
| <acc n * @> _ -> acc n 1 - @ factorial @
) -> @
```


```Ratify
((obj-name make model year) makeCar
    (->
        ((val) obj-name
         (make-of  ->  make)
         (model-of -> model)
         (year-of  ->  year)
        ) -> @
    )
) -> @

(
| name make model year makeCar #
    (
    | =make-of  name # make
    | =model-of name # model
    | =year-of  name # year
    | =
    ) -> @
)

(
| name make model year makeCar ->
    (
    | =make-of  name -> make
    | =model-of name -> model
    | =year-of  name -> year
    ) -> @
) -> @
```
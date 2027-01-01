# r@tify

Ratify is a self-proclaimed [Turing "anti-tarpit"](https://en.wikipedia.org/wiki/Turing_tarpit), where everything is possible and _anything_ of interest is easy!

This programming language is born out of a novice's
_frustration_ with [lambda calculus](https://en.wikipedia.org/wiki/Lambda_calculus) notation,
_hubris_ of striving to use fewer primitive functions than described in Paul Graham's [The Roots of Lisp](http://languagelog.ldc.upenn.edu/myl/llog/jmc.pdf),
_strange desire_ to use fewer special symbols than [bf](https://en.wikipedia.org/wiki/Brainfuck),
and _enjoyment_ induced by the simplicity of [Forth](https://en.wikipedia.org/wiki/Forth_(programming_language)).

It should be noted that this is a toy language which most closely resembles [Forth](https://en.wikipedia.org/wiki/Forth_(programming_language)), and that all of the links in the above paragraph are likely a prerequisite to finding Ratify interesting. It should also be noted that I am very naive regarding an understanding of the depths to which the languages inspiring Ratify may leave no room for improvement in their own respective areas. As such, naming them as inspirations for Ratify is likely an offence to all of them.

Special symbols for the language are: `\`, `_`, `->`, `@`, `(` , and `)`. [Turing completeness](https://en.wikipedia.org/wiki/Turing_completeness) is achievable without `\` and `_`, but they are included for some... quality of life reasons.

---
---

## [Table of Contents](#Table-of-Contents)
0. [Why](#Why)
1. [Language Structure](#Language-Structure)
2. [Defining a Function](#Defining-a-Function)
3. [Evaluating Lists](#Evaluating-Lists)
4. [To NAND and Beyond](#To-NAND-and-Beyond)
5. [Listed Function Parameters](#Listed-Function-Parameters)
6. [Ratifying Some Primitive Lisp Functions](#Ratifying-Some-Primitive-Lisp-Functions)
7. [Backing Up a Bit](#Backing-Up-a-Bit)
8. [Defining a Variable](#Defining-a-Variable)
#
9. [Intermission](#Intermission)
10. [Anonymous Functions](#Anonymous-Functions)
11. [Listed Function Parameters Continued](#Listed-Function-Parameters-Continued)
12. [Backslash](#Backslash)
13. [Reference Modification](#Reference-Modification)
14. [Get Spec](#Get-Spec)
15. [To Infinity](#To-Infinity)
#
16. [Future Considerations](#Future-Considerations)
17. [Naive Musings](#Naive-Musings)
18. [Rusty](#Rusty)
19. [BF Interpreter](#BF-Interpreter)
20. [The History of Ratify](#The-History-of-Ratify)

---
---

## [Why](#Table-of-Contents)
Having discovered [lambda calculus](https://en.wikipedia.org/wiki/Lambda_calculus) and [Lisp](https://en.wikipedia.org/wiki/Lisp_(programming_language)), I had a realization regarding _my struggle_ in adjusting to the prefix notation. You have the function on the left, and the inputs on the right. Do a google image search for "[logic gate](https://www.google.com/search?q=logic+gate&tbm=isch)" and you will find the inputs on the left, the gate in the middle, and the output on the right.

Yes... the initial push toward coding this programming language was spurred by a _personal_ irritation regarding the _aesthetics of text_. The second push came after discovering [Forth](https://en.wikipedia.org/wiki/Forth_(programming_language)). I found [Forth](https://en.wikipedia.org/wiki/Forth_(programming_language)) had the visual appeal, with the inputs on the left, but there where two things that irked me.

* Every time I wanted to grab an item on the stack and use it in several places, I would have to duplicate it as many times as needed _and_ perform the needed rotations/swaps to place the data I wanted to operate on at the top of the stack.
* I could not provided a function as input to another function, because a defined word is automatically run once pushed to the stack.

I understand, to a certain extent, that my issues with [Lisp](https://en.wikipedia.org/wiki/Lisp_(programming_language)) start breaking away from the beauty of [s-expressions](https://en.wikipedia.org/wiki/S-expression), and that my issues with [Forth](https://en.wikipedia.org/wiki/Forth_(programming_language)) start breaking away from the simplicity of the stack, but two questions got stuck in my head.

* Can the so-called "primitive" functions, described in [The Roots of Lisp](http://languagelog.ldc.upenn.edu/myl/llog/jmc.pdf), be _defined_ rather than included in the language?
* Can some of the basic operations in [Forth](https://en.wikipedia.org/wiki/Forth_(programming_language)), like "DUP" and "SWAP", be _defined_ rather than included?

Ratify answers those questions with a "yes", and, _while maintaining expressiveness_, does so using fewer special symbols than [bf](https://en.wikipedia.org/wiki/Brainfuck) (Yes, [combinators](https://en.wikipedia.org/wiki/SKI_combinator_calculus) exist, but I had no desire to approach the minimalism of [Jot](https://esolangs.org/wiki/Jot)). I feel like I cheated, but I'll leave that judgement to the court of public opinion. Cue naivety in 3, 2, 1... 

---
---

## [Language Structure](#Table-of-Contents)
1. Statements and Expressions
	* An _expression_ is a word or a list.
	* Language statements, which modify a stack of zero or more expressions, are comprised of one or more expressions.
	* Every non empty statement adds expressions to the stack unless there has been a function call or a specification for a function definition.
	* There are no invalid language statements. Any sequence of characters is valid.
		* A `(` with out a matching `)` will turn into `\(`.
		* A `)` with out a matching `(` will turn into `\)`.
		* Rather than halting, a built in function applied to input upon which the function is undefined will return either nothing or the input the function was applied to.
2. Atoms, Words, Lists & White-Space
	* A word is is a string of one or more characters not separated by white-space or a special symbol.
		* `1+1` is a one word expression, `1 +1` is two expressions, `1 + 1` is three expressions, and `1@1` is three expressions.
		* `1\@1` is one expression, `1\(1` is one expression, and `1(1)` is two expressions (escaping a special symbol reverts it to a regular word).
		* Because quotations marks of any kind are not special `" hello"` is two expressions, `"` and `hello"` (yes that second double quote is a part of the second expression).
	* An atom is a single character word, thus all atoms are words, but not all words are atoms.
	* A list is a set of zero or more expressions enclosed with `(` and `)`.
	* Excess white-spaces (eg. spaces, tabs, and newlines) are ignored so code can be formatted to your heart's content.
3. Special Symbols: `\`, `_`, `->`, `@`, `(` , and `)`
	* `\`, in addition to escaping special symbols it is used as a recursive operator.
	* `_`, is used as a don't-care parameter value and a reference modifier.
	* `->` is used to define functions and delimit certain parts of a list in forming a valid function definition structure. It has some other uses too...
	* `@` is the function call symbol. It has special use cases when applied to `\`, `_`, `->`, and lists.
		* All expressions are inert without it, meaning that a function name appearing in the stack is not run unless it is immediately followed by an `@`.
		* An `@` inside a list is also inert.
	* `(` and a matching `)` form lists. Lists can be empty.
4. Language Constraints and [Turing Complete](https://en.wikipedia.org/wiki/Turing_completeness) Primitive Functions
	* There is no type system or any basic math implemented in this language as specified.
		* Any word using only numerical characters is just like a word only using alphabetic characters.
		* Ratify, as implemented here, is effectively just a "_fancy_" string manipulator.
		* There are no boolean types, so no t/true or f/false (they may be used as function input or output, but they are just strings).
	* A sub-set of the specified language only requires three primitive operations to be [Turing complete](https://en.wikipedia.org/wiki/Turing_completeness) (while still retaining its self-proclaimed "anti-tar-pit" status):
		* The function define operation, specified as `-> @`.
		* The function call operation, specified as a word followed by `@`.
		* The evaluate list operation, specified as a list followed by `@`.

(I wonder if we could remove one of those three primative operations and still be [Turing complete](https://en.wikipedia.org/wiki/Turing_completeness)... stay tuned)

---
---

## [Defining a Function](#Table-of-Contents)

A function is defined by a list matching a valid definition structure followed by `-> @`. A valid definition structure is comprised of a list containing: A list of _parameters_, a _function name_, and then one or more lists of _condition and output_ (in that order).

```
((n) is_zero
 (0 -> true)
 (    false)
) -> @
 
 q is_zero @
 1 is_zero @
 0 is_zero @
```

In the above block of code a function called `is_zero` is defined.

The first line starts by specifying that the function will pop one expression off of the top of the stack as input and will refer to it as `n`. The end of first line gives the function name `is_zero`.

The second line provides a _condition and output_ list which attempts to match `n` against `0`, and upon a match will push `true` to the stack. The condition is delimited from the output using `->`.

The third line provides another _condition and output_ list which does not provide a matching condition. So it will always match if all prior conditions have not matched, and it will push `false` to the stack. Note: When a condition is provided, the number of expressions in that condition must match the number of expressions in the parameter list. When a condition is not provided the `->` is optional, except for cases in which an `->` is desired as output to be pushed the stack.

At the end of the third line we see `-> @`, which tells Ratify to pop any list preceding it that matches a valid definition structure off the stack and use it to define a function. The subsequent lines are various applications of the function on words `q`, `1`, and `0`, each time being called with `@`.

The following steps through what occurs in the stack when the block of code from above is entered. The top cell is the top of the stack. Note that after no new expressions are added to the stack, and no more `@`'s appear in the stack, the program halts.

t1   |t2   |t3   |t4   |t5   |t6   |t7   |t8   |t9   |t10  |t11  |t12  |t13  |t14  |t15  |t16
--- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | ---
|((n) is_zero (0 -> true) (false))|->|@||q|is_zero|@|false|1|is_zero|@|false|0|is_zero|@|true
||((n) is_zero (0 -> true) (false))|->|||q|is_zero||false|1|is_zero|false|false|0|is_zero|false
|||((n) is_zero (0 -> true) (false))||||q|||false|1||false|false|0|false
|||||||||||false|||false|false|
|||||||||||||||false|

> [!NOTE]
We will not be using the above format to indicate what is occurring on the stack going forward. I find it too difficult to read, so instead, to indicate what occurs, it will be shown line by line. Formatting, which will not be entirely representative of the stack, will be added for readability.

After `is_zero` is defined, if the stack contains the following...
```
r is_zero
```
...nothing happens because `is_zero` is not called with `@`. The result is the same:
```
r is_zero
```
---
Of note:
```
1 is_one @
```
Result:
```
1 is_one
```
In this instance, `is_one` remains on the stack and nothing else happens because `is_one` has not been otherwise specified as a function name. Another way to think of this is that `is_one` is a function name for a function that takes no input and returns `is_one`.

---
The following defines a common Forth function and runs it on an input:
```
((a) dup (a a)) -> @

Hello dup @
```
This results in...
```
Hello Hello
```
The function duplicated its input onto the stack! Let's do another Forth function:
```
((a b) swap (b a)) -> @

World! Hello, swap @
```
Which results in...
```
Hello, World!
```
A swapping function! Now let's define another extremely useful function:
```
((a b) eq
 (b a -> true)
 (    -> false)
) -> @
```
This function takes two inputs and pushes `true` to the stack if they are equivalent and `false` otherwise. In the first _condition and output_ list, ordinarily the inputs would be matched against "b" and "a", but because `a` and `b` appear in the parameter list, the `b` and `a` in the condition take on the input values. Since the condition swaps the parameters, `a` gets matched against `b` and `b` gets matched against `a`.

An equivalent function would be the following:
```
((a b) eq
 (a a -> true)
 (    -> false)
) -> @
```
Hear `a` is matched against itself and `b` is matched against `a`. Both must still carry the same value in order for the condition to pass.

It is becoming increasingly clear that all functions taking inputs remove from the stack as many expressions as they have parameters specified in their definitions. The stack will be shortened if a function outputs fewer expressions than it takes off the stack, and the stack will be lengthened if a function outputs more expressions than it takes off the stack.

The following...
```
((1 2 3 4 5) take5 ()) -> @

a b c d e f g h take5 @
```
...leaves this as the resulting stack:
```
a b c
```
What happens if it runs twice...
```
a b c d e f g h take5 @ take5 @
```
After the first function call there is still this:
```
a b c take5 @
```
And after the second...?
```

```
Nothing. Interesting...

Had the function not run, it would have left the preceding expressions on the stack. What is more important to note here might be more clear with a different function.

Aside from seeing that we have the ability to package unlisted expressions into a list, look closely at this next function to determine which expressions taken off the stack get assigned to which parameters.

Input Statements:
```
((1 2 3 4 5) group1245 ( (1 2 4 5) )) -> @

a b c group1245 @ a b c d e group1245 @
```
After the first call of the `group1245` function:
```
(b c) a b c d e group1245 @
```
After the second call:
```
(b c) (a b d e)
```

Notice expressions taken off of the stack by a function have a certain position in the stack relative to the function being called. These positions line up with the positions of the parameters relative to the function name in the specification of that function's definition. If the expressions a function attempts to take off of the stack are not there, nothing is assigned to that function's corresponding parameters.

This is starting to lead into ideas for another very useful function, but two more ingredients need to be added into the mix. Recursion, and an understanding of matching against a parameter that has not been assigned a value.

Here is the function:
```
((w) cls (w -> cls @)) -> @
```

We see that this function takes in one input, matches that input against its own value, and pushes a call to itself onto the stack. On the face of it, it appears as though the condition should always match, but the condition has one unique feature to it which defies this intuition: Even if the parameters for a function have not been assign a value, a non-empty match condition will still expect something, regardless if it is only matching against the parameters themselves. Thus a terminating condition occurs with this function attempting to take an expression off the stack _when there is not one to take_. This, in _this_ instance, prevents us from getting stuck in an endless recursive loop.

Enter the "clear stack" function:
```
a (2 3) d cls @
```
```
a (2 3) cls @
```
```
a cls @
```
```
cls @
```
```
 
```
---
---

## [Evaluating Lists](#Table-of-Contents)

An `@` inside a list will not automatically call a function like it does when outside a list.

So
```
(a (2 3) d cls @ 4 f g)
```
is static and will not change. However, if we follow that list with an `@` in the following example...
```
(a (2 3) d cls @ 4 f g) @
```
this results in:
```
(a (2 3) cls @ 4 f g)
```
```
(a cls @ 4 f g)
```
```
(cls @ 4 f g)
```
```
(4 f g)
```
Thus we can evaluate the contents of a list, and confine the result to that list. The scope of evaluation remains inside of a list that was followed by an `@` so long as there is an `@` inside that list not enclosed by a inner list. When we must go deeper, we just need an `@` applied to the inner list.

---
---

## [To NAND and Beyond](#Table-of-Contents)

By now you should be able to figure out how this function operates.

```
((a b) NAND
 (0 0 -> 1)
 (0 1 -> 1)
 (1 0 -> 1)
 (1 1 -> 0)
) -> @
```
Here is a shorter version with fewer match cases:
```
((a b) NAND
 (a 0 -> 1)
 (0 b -> 1)
 (1 1 -> 0)
) -> @
```
And even shorter:
```
((a b) NAND
 (1 1 -> 0)
 (    -> 1)
) -> @
```

An input statement following the definition:
```
0 0 NAND @ 0 1 NAND @ 1 0 NAND @ 1 1 NAND @
```
And the final result:
```
1 1 1 0
```
Let fire off a few definitions composed with NAND.
```
((b) NOT (b b NAND @)) -> @

((a b) AND (a b NAND @ NOT @)) -> @

((a b) OR (a NOT @ b NOT @ NAND @)) -> @

((a b) XOR (a b OR @ a b NAND @ AND @)) -> @
```
The adders will return results from left to right, so instead of binary 2 being `1 0` it will show up as `0 1`, and instead of 4 being `1 0 0` it will show up as `0 0 1`. Since functions are always called from the right of their inputs this makes implementing an n-bit adder much more elegant as the full add function will have direct access to the carry from the addition before.
```
((a b) ADD
	(
		a b XOR @
		a b AND @
	)
) -> @

((c a b) FULL_ADD
	(
		a b XOR @ c XOR @
		a b XOR @ c AND @
		a b AND @ OR @
	)
) -> @

((a0 a1 a2 a3 b0 b1 b2 b3) 4BIT_ADD
	(
		a0 b0 ADD @
		a1 b1 FULL_ADD @
		a2 b2 FULL_ADD @
		a3 b3 FULL_ADD @
	)
) -> @
```
Reading out binary backwards is still a bit of a pain. If you wanted to reverse n-bits so they could be read normally, then from what we've covered so far you would have to make a swap function the same length as the bits you want to flip! That just won't do. Also things are getting crowded with the expressions we are taking from the stack. At the very least, for the sake of organization it might make sense to start grouping expressions together in lists. We've touched on them above but it's time to really get into it.

---
---

## [Listed Function Parameters](#Table-of-Contents)

Observe:
```
(( (lst_data) ) rp ( -> lst_data)) -> @

hello rp @ (a b c d e) rp @
```
Result:
```
a b c d e
```
Oh boy more parentheses! What is going on here? For starters we have a function defined with one parameter, but that parameter is a list. So what value is `lst_data` assigned? In this instance `lst_data` will refer to the content of the entire list. Since the function returns `lst_data` without parentheses around it, the parentheses are removed. But what happened to `hello`. The parameter is a list, so the function expects a list. If the function is handed a word, then the listed parameter will not be assign that value (There will be more on how to retrieve that value later).

This function is particularly useful when dealing with `@`s inside a list, that one may want outside of a list, such as `((hello world) rp @)`. Recall that an `@` inside a list will not automatically call a function like it does when outside a list.

So
```
((hello world) rp @)
```
is static and will not change, where as
```
((hello world) rp @) rp @
```
results in:
```
(hello world) rp @
```
```
hello world
```

Let's look at another listed-parameter function:
```
(((lst_data)) list?
 ((lst_data) ->  true)
 (           -> false)
) -> @

list? @ hello list? @ () list? @ (a b c d e) list? @
```
Result:
```
false false true true
```
What occurs here is fairly straight forward. The `list?` function takes in one input. If that input is a list then its contents are assigned to `lst_data`. The first _condition and output_ list matches the input against `(lst_data)`. If the input is a list, empty or not, the first condition holds and the function returns `true`. The second _condition and output_ does not have a matching condition so if the first condition is not met the function returns `false`.

We'll move onto the next section, but it will continue our explorations of listed function parameters... 😈

---
---

## [Ratifying Some Primitive Lisp Functions](#Table-of-Contents)

Following Paul Graham's [The Roots of Lisp](http://languagelog.ldc.upenn.edu/myl/llog/jmc.pdf), we'll rapid fire off the first three functions as they are pretty simple.

```
((x) quote (x)) -> @

(( (x) ) atom
 ( ( ) -> TRUE )
 ( (x) -> FALSE)
 (     -> TRUE )
) -> @

((a b) eq
 (b a -> TRUE )
 (    -> FALSE)
) -> @
```

We see that `quote` is very bare bones and really is not needed as everything is already "quoted"/inert in Ratify unless there is an `@`. The `atom` function is similar to our `list?` function from earlier, and we've already seen `eq`.

Next comes a function specification that really begins to show what you can ratify.
```
(( (F r) ) first (F)) -> @

(a b c) first @
```
Result:
```
a
```

Here we see a function with parameters similar to the functions in the previous section, but this time there are two expressions in the list parameter. These listed parameters could be considered sub-parameters, and what they do is take on different parts of the content of a list that has been given as input for the function. In this instance, `F` is assigned the _first_ expression of that list and `r` is assigned the _rest_ of that list's expressions.

Another function:
```
(( (f R) ) rest ( (R) )) -> @

(a b c) rest @
```
Result:
```
(b c)
```

An unsurprising observation. Of note, there is an extra set of parentheses around `R` that were not around `F` in the `first` function. This is done simply to group all the expressions which were assigned to `R`. Even though those expressions came from a list, `R` does not hold them as a list with parentheses. We first would have noticed this with our `rp` (remove parentheses) function from from the previous section.

Let's keep going:
```
((F (R)) cons ((F R))) -> @
a (b) c () cons @ cons @ cons @
```
Results:
```
a (b) (c) cons @ cons @
```
```
a ((b) c) cons @
```
```
(a (b) c)
```

Here we see `cons` being used to construct a list. It expects two inputs, with any expression for the first and a list expression for the second. The first input is assigned to `F`, and the contents of a list received for the second input get assigned to `R`. `F` and `R` are then grouped together inside of parentheses giving a new list with the first input prepended with the contents listed in the second input.

Using previously defined functions and some new helper functions we compose `cond`:
```
(((a) (b)) TRUE  (a)) -> @
(((a) (b)) FALSE (b)) -> @


(( (F R) ) cond 
 ( (   ) -> )
 (       -> F rest @ ((R) cond @) F first @ rp @ @ )
) -> @


(((a b eq @) first-cond) ((a atom @) second-cond)) cond @
```
Final result (This one is a doozy. For each step, just follow the first `@` not in a list):
```
second-cond
```

So, `cond` takes a list of sub-lists. Those sub-lists contain another sub-list with a boolean function and an output to be returned if the boolean function returns `TRUE`. The `TRUE`/`FALSE` that gets returned is used as a function to: continue the recursive application of `cond` in the case of `FALSE` being return by the boolean function; and returning the output of the sub-list if `TRUE` is returned by the boolean function.

How `cond` operates
1. `cond` checks to see if the list it was given was empty. If it was, then it returns nothing to the stack.
2. If the list `cond` received was not empty, it:
	* places the first expression of that list on the stack;
	* followed by `rest @`; (which results in an expression that will be pushed to the stack if the boolean function returns `TRUE`)
	* followed by a new list containing 1) a list of all expressions, except for the first, from the input list, and 2) `cond @` ; (which results in an expression that will be pushed to the stack if the boolean function returns `FALSE`)
	* followed by another instance of the first expression from the input list;
	* followed by `first @`; (which pushes the boolean function sub-list to the stack)
	* followed by `rp @`; (which takes the boolean function out of the list allowing it to be called)
	* followed by `@`; (which calls the `TRUE`/`FALSE` result of the boolean function)

---
---

## [Backing Up a Bit](#Table-of-Contents)

Now we've seen enough to produce a function that can fix our backwards binary!
We will also use our `rp` (remove parentheses) function from earlier, utilizing an `@` following the lists produced that contain expressions we wish to evaluate.
```
(( (lst_data) ) rp (lst_data)) -> @

(( (f r) ) reverse
 ( (   ) -> (                    )   )
 (       -> ((r) reverse @ rp @ f) @ )
) -> @

(a b c d) reverse @
```
Results:
```
((b c d) reverse @ rp @ a) @
```
```
(((c d) reverse @ rp @ b) @ rp @ a)
```
```
((((d) reverse @ rp @ c) @ rp @ b) rp @ a)
```
```
((((() reverse @ rp @ d) @ rp @ c) rp @ b) rp @ a)
```
```
((((() rp @ d) rp @ c) rp @ b) rp @ a)
```
```
((((d) rp @ c) rp @ b) rp @ a)
```
```
(((d c) rp @ b) rp @ a)
```
```
((d c b) rp @ a)
```
```
(d c b a)
```

Here is another version utilizing fewer function calls.

```
(( (f r) (lst_data) ) reverse
 ( (f  ) (lst_data) ->     (f lst_data)          )
 (                  -> (r) (f lst_data) reverse @)
) -> @

(a b c d) () reverse @
```
Results:
```
(b c d) (a) reverse @
```
```
(c d) (b a) reverse @
```
```
(d) (c b a) reverse @
```
```
(d c b a)
```

This `reverse` function expects two lists for input. The first list contains the expressions to be reversed, and the second list is where the reversed expressions are stored. The function's first _condition and output_ checks to see if the first input list is an empty list, because there is nothing left to do if it is. If the first input list is not empty, then it takes the first expression out of that list, prepends that expression into the second list, and preforms a recursive call of the `reverse` function.

Something bothersome about this function specification is the need to provide an empty list when first calling the function. We can remedy this via making another function, let's name it `rev`, which will be the dominate function that uses `reverse` as a helper.
```
((lst) rev (lst () reverse @)) -> @
```
Now you only need to call `(a b c d) rev @`, and `rev` will hand `reverse` the empty list for you.

---
---

## [Defining a Variable](#Table-of-Contents)

Oh, you wanted variables too...

```
(() x (2)) -> @
(() y (x @)) -> @
```

Surprise!... Variables are just no-input functions! This also allows for intuiting about a pass-by-reference versus a pass-by-value.

```
Pass-by-Reference result: x y eq @ --- Pass-by-Value result: x @ y @ eq @
```
```
Pass-by-Reference result: FALSE --- Pass-by-Value result: x @ y @ eq @
```
```
Pass-by-Reference result: FALSE --- Pass-by-Value result: 2 y @ eq @
```
```
Pass-by-Reference result: FALSE --- Pass-by-Value result: 2 x @ eq @
```
```
Pass-by-Reference result: FALSE --- Pass-by-Value result: 2 2 eq @
```
Final Result:
```
Pass-by-Reference result: FALSE --- Pass-by-Value result: TRUE
```
Using the same definitions for `x` and `y` above, if we look at `z`...
```
(() z (y)) -> @
```
we see that the value of `z` is a reference to `y` rather than the value of `y`. The value of `y` is a function call on `x`, so the value of `y` is effectively the value of `x`. If we wanted to retrieve the value of `y` from `z` (which would be the value of `x`) we would write `z @ @`, resulting in: `y @` -> `x @` -> `2`.


Now... how _might_ we modify a "variable"?:
```
(() b (TRUE)) -> @

((bool) mod-b ( -> (() b (bool)) -> @ )) -> @

b @ FALSE AND @ mod-b @ b @
```
Results:
```
TRUE FALSE AND @ mod-b @ b @
```
```
FALSE mod-b @ b @
```
```
(() b (FALSE)) -> @ b @
```
```
b @
```
```
FALSE
```
The only thing that may appear new hear is the value of the parameter being inserted into another function specification. What could be seen as interesting here is that modifying functions just to mutate variables ___feels so wrong___. So, while Ratify is not a purely functional language, using functions as mutable variables is likely to give one pause regarding their life choices. I'd imagine watching coders squirm in attempts to make use of variables this way would make purely-functional programmers happy.

What about something "similar" to Object-Oriented Programming?... More functions!
```
((val) myCar
 (make-of  ->    Ford)
 (model-of -> Mustang)
 (year-of  ->    1969)
) -> @

make-of myCar @
```
Result:
```
Ford
```
Here we have used a function as an object, and we access its properties by providing the property name to the function. The property name will be match against the function's conditions and return the output from the resulting match.

To wrap up this section, we'll produce an "object" constructor that will return a function specification to serve as an object.

Constructor-like example:
```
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
```
Results:
```
((val) thisCar
 (make-of  ->    Tesla)
 (model-of -> Roadster)
 (year-of  ->     2077)
) -> @ model-of thisCar @
```
```
model-of thisCar @
```
```
Roadster
```

---
---

## [Intermission](#Table-of-Contents)

By now it should already be evident that Ratify is [Turing complete](https://en.wikipedia.org/wiki/Turing_completeness). This is most obviously indicated by our ability to produce functions that perform boolean logic operations. Throw in some recursion and you're staring at all of the ingredients you require. If you need to see it to believe it, then stay tuned because we'll be writing a [bf](https://en.wikipedia.org/wiki/Brainfuck) interpreter.

As for the self-proclaimed "anti-tar-pit" status, I contend this may be deserved given Ratify's ease of function composition. While the number of built-in operations are small, coding up a set of frequently used functions is easy. On top of that, the uniform structure used to specify functions make them easily readable (a given if care has been allocated to tasteful spacing).

It should be noted that we've made it through all of the above sections while being careful to follow the restriction specified at the end of the [Language Structure](#Language-Structure) section (the [bf](https://en.wikipedia.org/wiki/Brainfuck) interpreter will maintain this restriction). To reiterate:

* A sub-set of the specified language only requires three primitive operations to be [Turing complete](https://en.wikipedia.org/wiki/Turing_completeness) (while still retaining its self-proclaimed "anti-tar-pit" status):
	* The function define operation, specified as `-> @`.
	* The function call operation, specified as a word followed by `@`.
	* The evaluate list operation, specified as a list followed by `@`.

Notably, we could remove that last operation and still be [Turing complete](https://en.wikipedia.org/wiki/Turing_completeness) given that we produced our boolean functions without its use. (I wonder if we could remove another one beyond that... stay tuned)

On the other hand, when it comes to _adding_ operations, we've not yet seen what occurs...
* when `->` is used for the name of a function
* when there are more than two listed parameters in a function specification
* when `\` is used in various contexts
* when `_` is used in various contexts
* when `-> @` is applied to a word
* when `-> @` is applied to `->`

In part these things have been avoided for the sake of minimalism, but also because the language design choices get more opinionated from here on. Let's do this...

---
---

## [Anonymous Functions](#Table-of-Contents)
### Using `->` for the name of a function

Observe:
```
hello ((a) -> (An anonymous a world)) -> @
```
Result:
```
An anonymous hello world
```
Using `->` in the function specification, where the function name would ordinarily be given, results in `-> @` performing a function call rather than defining a function.

Say we take our NAND from before and make it anonymous:
```
((w x) ->
 (1 1 -> 0)
 (    -> 1)
)
```
Rather than run it with `-> @` we follow it up with this:
```
((NAND) ->
 (->
    NAND
    ((  z) -> (-> z z NAND -> @))
    ((y z) -> (-> y z NAND -> @ y z NAND -> @ NAND -> @))
    ((y z) -> (-> y y NAND -> @ z z NAND -> @ NAND -> @))
 )
) -> @

((NAND NOT AND OR) ->
 (->
    NAND NOT AND OR
    ((p q) -> (-> p q OR -> @ p q NAND -> @ AND -> @))
 )
) -> @

((NAND NOT AND OR XOR) ->
 (->
    NAND NOT AND OR XOR
    ((r s) ->
     (->
        r s XOR -> @
        r s AND -> @
     )
    )
 )
) -> @

((NAND NOT AND OR XOR ADD) ->
 (->
    NAND NOT AND OR XOR ADD
    ((c a b) ->
     (->
        a b XOR -> @ c XOR -> @
        a b XOR -> @ c AND -> @
        a b AND -> @ OR -> @
     )
    )
 )
) -> @

((NAND NOT AND OR XOR ADD FULL_ADD) ->
 (->
    You can see where this is going...
 )
) -> @
```
So, what is going on in that wall of code we just looked at?
After putting down our un-run anonymous NAND, we picked it up with another anonymous function and use it to specify anonymous NOT, AND, and OR. When we picked up the anonymous NAND it was assign to the NAND parameter, so it looks like we are using a defined function, but we are not. NAND is anonymous (this is why all of the function calls to NAND are followed by `-> @` instead of just `@`).

The anonymous specification for NAND is pushed back onto the stack next to the anonymous specifications for NOT, AND, and OR, which are picked up by the next anonymous function to be used in the production of an anonymous XOR. All of those functions get pushed back onto the stack with XOR to be picked up for the production of ADD, and following that FULL_ADD.

This allows us to build up a library of anonymous functions that we can use as though they were defined (Just remember to use `-> @` everywhere). One thing to be weary of when making heavy use of anonymous functions is parameter naming collision. Nested anonymous functions using the same parameters names as the function they are nested in will take the values that get input into the parent function as parameter names.

Notably:
* If you are restricted to anonymous functions, ratify is purely functional.
* Using only anonymous functions will use up a lot of memory with my implementation of ratify (I might be able to shore it up with references rather than repeated copies of expressions on the stack)
* Ratify is [Turing complete](https://en.wikipedia.org/wiki/Turing_completeness) with `-> @` as its only operator, and it still isn't overly cumbersome to conceptualize. 

---
---

## [Listed Function Parameters Continued](#Table-of-Contents)
### Using 3+ listed parameters in a function specification

Observe (Note the continued use of anonymous functions):
```
(a b c d e f g)
(( (f m l) ) -> (first:(f) middle:(m) last:(l))) -> @
```
Result:
```
first: (a) middle: (b c d e f) last: (g)
```

More:
```
(a b c d e f g)
(( (f s m l) ) -> (first:(f) second:(s) middle:(m) last:(l))) -> @
```
Result:
```
first: (a) second: (b) middle: (c d e f) last: (g)
```
MORE:
```
(a b c d e f g)
(( (f s t m l) ) -> (first:(f) second:(s) third:(t) middle:(m) last:(l))) -> @
```
Result:
```
first: (a) second: (b) third: (c) middle: (d e f) last: (g)
```
So, each successive expression of listed parameters gives us more of the input list to choose from.

The following highlights some very important things to take into account.
```
(a)
(( (f m l) ) -> ( (f l) )) -> @
```
Result:
```
(a a)
```
First, note that `f` and `l` are both assigned "a", because in this instance "a" is the first and last expression of the input list.

Second, note that `m` is not assigned "a". An aggregating listed parameter such as `m` will never be assigned any part of the list if the number of expressions in that list is less than the number of listed parameters.

This edge case, of a list containing only one expression that gets assigned to two listed parameters, is frustrating enough to merit providing some functionality that aides in dealing with it. This will be covered in an upcoming section.

---
---

## [Backslash](#Table-of-Contents)
### Anonymous recursion, simplified

From point 3 of [Language Structure](#Language-Structure):
* `\`, in addition to escaping special symbols it is used as a recursive operator.

Let us take a look at both of these use cases.

---

Let's say you wanted to check if the input to a function was an `->`:
```
((input) arrow?
 (\-> -> t)
 (    -> f)
) -> @

abc arrow? @ -> arrow? @
```
```
f t
```
Because `->` is the delimiter for a _condition and output_ list, you need to escape it.

#

For recursion, we know it can already be done by using the name of a function in its output. This does not work for anonymous functions because... they're anonymous. So, sans using a [combinator](https://en.wikipedia.org/wiki/Fixed-point_combinator), we can use a stand alone backslash.

```
((w) cls (w -> cls @)) -> @

((w) -> (w -> \ -> @)) -> @
```

Here we see specifications for `cls` and an anonymous function. Both perform the same operation, but the anonymous function, having no name, uses a stand alone `\`. This backslash will be replaced with the specification for the anonymous function, allowing the anonymous function to be called again.

What is also fun with this format is the anonymous function not automatically being called unless it is explicitly stated.

So this...
```
hello world ((w) -> (w -> \ )) -> @
```
results in:
```
hello ((w) -> (w -> \ ))
```

### NOTE!: The space between `\` and `)` is very important. Without it the parenthesis would be escaped and we would be without a valid function specification!

---
---

## [Reference Modification](#Table-of-Contents)
### Dealing with listed parameter edge cases

From point 3 of [Language Structure](#Language-Structure):
* `_`, is used as a don't-care parameter value and a reference modifier.

Let's say you don't care about one of the inputs:
```
((inputA _) eq
 (inputA inputA -> t)
 (              -> f)
) -> @
```
The above function specification specifies our 'ol `eq` function. We only need to assign one of the two inputs to a parameter for comparing, so here we've indicated that we don't care about assigning the second input to a parameter.

What if don't care about what an input gets matched against?:
```
((inputA inputB) eq
 (_ inputA -> t)
 (         -> f)
) -> @
```
Using `eq` again, this time in the first condition, we only need to match against one of the inputs, so we indicate our preference to not care about the first match case of the first condition.

For this function, we can actually combine the two above cases:
```
((inputA _ ) eq
 (_ inputA -> t)
 (         -> f)
) -> @
```
The first input will get matched against the second, but we never assigned the second input to a parameter.

---
## [REMOVE the this ref mod section, pertaining to full list reference. Full list reference to be automatically provided (see notes/grammar_and_logic.txt)]

### [Of note: going from word parameter to listed parameter(s) is to be considered]

The next important use of `_` is as a reference modifier which comes in two flavors.
* It takes on the input of a function parameter where a list would have been expected.
* It allows the handling of cases where listed parameters reference the same input expression.

Say you have a function as follows:
```
(((f r)) tst-fn
 ((   ) ->     mt     )
 ((f r) -> F:(f) R:(r))
 ( _n   ->     _n     )
) -> @

() tst-fn @
(1 2 3 4) tst-fn @
hello_there tst-fn @
```
Now we can clearly see what is occurring for the first two _conditions and output_, but that last one looks like it is attempting to match against "_n". What actually happens is the capturing of whatever input was given to the function that is not a list, and assigning of it to `_n`. `_` being the indicator that we would like to do this.

Final result:
```
mt F:(1) R:(2 3 4) hello_there
```

If we did not have the ability to capture an input in some fashion upon the discovering that it was not a list, we would have to do extra work to preserve it before calling the function. Where as here we do not have to do that, and we can start operating with the result right away.

---

The next stage of reference modification comes in handy for dealing with listed parameters when there are three or more of them (two or more non-aggregate listed parameters).

Consider the following functions for reversing a list that accesses the first and last expressions of the list:
```
(((F B L)) reverse
 ((     ) ->                  )
 (        -> L (B) reverse @ F)
) -> @

((lst) rev ((lst reverse @) @)) -> @

(a b c d) rev @
```
```
((a b c d) reverse @) @
```
```
(d (b c) reverse @ a)
```
```
(d c () reverse @ b a)
```
```
(d c b a)
```
So far so good... let's attempt another.
```
(a b c d e) rev @
```
```
((a b c d e) reverse @) @
```
```
(e (b c d) reverse @ a)
```
```
(e d (c) reverse @ b a)
```
```
(e d c () reverse @ c b a)
```
```
(e d c c b a)
```
Oops... Recall that when there is one expression left in a list, it is both the first and last expression. To aid in handling this all listed parameters come with a counterpart that shares the same name preceded with an `_`. So the proper `reverse` function in this scenario should look something like this:
```
(((F B L)) reverse
 ((     ) ->                   )
 (        -> _L (B) reverse @ F)
) -> @
```
Here, `_L` will only contain a value if there is more than one expression in the input list.

It could _also_ look like this:
```
(((F B L)) reverse
 ((     ) ->                   )
 (        -> L (B) reverse @ _F)
) -> @
```
Here, `_F` will only contain a value if there is more than one expression in the input list.

Let's look at another example where you want to take out the last expression from a list, leaving the other expressions alone.
```
(((F S B L)) foo
	( -> (F S B) L)
) -> @

(1 2) foo @
(3) foo @
```
In the first function call, the list's second and last expressions are the same expression. In the second function call, the list's first and last expressions are the same expression. So the result is...
```
(1 2) 2 (3) 3
```
If the input lists only contained three or more expressions, this wouldn't be an issue. To correct for this we write:
```
(((F S B L)) foo
	( -> (_F _S B) L)
) -> @

(1 2) foo @ (3) foo @
```
Result:
```
(1) 2 () 3
```
The aggregate parameter `B` never needs an underscore because it will only be assigned expressions if there are as many expressions in the input list as there are in the listed parameters list. Aside from the indifference to the aggregate parameter, the thing to remember essentially is that an underscored listed parameter will only be assigned an expression if there is no overlap between its corresponding listed parameter and some other listed parameter.

The last idea central to the handling the overlapping assignments of listed parameters comes with applying a similar format to the conditions of a function.

Say you wanted to check a list of bits to see if the last expression was a `1`. You'd simply write:

```
(((F B L)) foo
 ((_F B 1) -> t)
 (         -> f)
) -> @
```

If you omitted the `_` from `_F` in the condition, then `(1) foo @` would _not_ return `t`. This would be owed to `F` causing `foo` to match the input `(1)` against `(1 1)` which would return `f`. Matching with `_F` instead prevents this overlapping problem.

---

We've been looking at something rather ugly from the very begining, and with reference modification, we can address it.

Let's look at that reverse function again...

```
(((F B L)) reverse
 ((     ) ->                   )
 (        -> _L (B) reverse @ F)
) -> @
```
Every instance where we do nothing upon recieving empty list requires a matching condition to check for it. Here, we make that go away.
```
(((F  B L)) reverse
 ((F_ B L) -> _L (B) reverse @ F)
) -> @
```
Here we've employed the `_` again, but this time it succeeds the listed parameter name. The successive `_` is only used in condition matching, and this notation indicates that the matching condition requires a listed parameter that has a value. (Note: Recall that non-listed-parameters would not need the `_` to require a value in the match condition because, for them, it is already required). The `_` could have followed `L` as well to the same effect.

Placing it after all three listed paramaters like the following...
```
(((F  B  L )) reverse
 ((F_ B_ L_) -> _L (B) reverse @ F)
) -> @
```
but this would not work for our reverse funciton though, because this match conditional, since it requires a value for each parameter, requires three or more expressions in the inputted list. The result is returned too early, possibly eliminating two expressions from the list we are reversing!

Warning! Placement after just `B`, as in using `B_`, also would require three or more expressions in the input list in order to match. Remember that the aggregating parameter `B` will not hold data unless the input list contains three or more expressions.

---

So, umm... I wish I could say that is where it ends for `_`, but it does not. So far `_` is only viewed as a special symbol when taking up a parameter/condition position. What about elsewhere? Well, if used directly on the stack or as output, it does nothing unless you `@` it. In which case, it runs as a function that accepts a single expression as input. Now the intuition here plays on underscore's role in the "don't care" theme.

Here is what occurs when `_ @` is applied to an expression:
* Applied to a word, there is a probability of 0.5 in which that word is returned to the stack and a probability of 0.5 in which an empty list is return to the stack 
* Applied to a list, there is a probability of 1/n for each expression in that list being returned to the stack (where n is the number of expressions in that list)

---
---

## [Get Spec](#Table-of-Contents)
### Using `-> @` on a word

Observe:
```
(() hello (world)) -> @
hello -> @
```
Result:
```
(() hello (world))
```
Ordinarily `-> @` is applied to a list, but when applied to a word used for a function name it returns the specification for that function. If it is applied to a word not used for a function name, it just returns that word. See the following.

```
world -> @
```
Result:
```
world
```

On a related note, again, observe:
```
(() hello (hello)) -> @
hello -> @
```
Result:
```
hello
```
Wait, what? shouldn't that have returned `(() hello (hello))`? In this instance, no. In the very specific instance, where a function has been specified with no inputs and a single output which only returns its name, it gets deallocated.

Thus after the above function definition, `hello` is no longer interpreted as a function name for a sophisticated enough function to merit the allocation for its specification. It defaults to the same functionality as described in our look at calling `is_one` in [Defining a Function](#Defining-a-Function), where a call with `@` on a word that has not been otherwise specified as a function name just returns that word.

---
---

## [To Infinity](#Table-of-Contents)
### Using `-> @` on `->`

It would be nice if we had more helpful builtin functions to work with, but any addition would require dealing with a new special symbol/keyword... We shall now extend the language without adding any special symbols. Bring on "_the cheating_".

Observe:
```
(1 2 8) -> -> @ 42 -> -> @
```
Results:
```
128 42 -> -> @
```
```
128 (4 2)
```
Here, applying `-> @` to `->` results in another function call with different functionality. Enter the "stitch" and "rip" functions.

A deeper look:
```
(1 23 456 (7891 01112)) -> -> @ -> -> @ -> -> @ -> -> @ () -> -> @
```
```
(1 23 456 789101112) -> -> @ -> -> @ -> -> @ () -> -> @
```
```
123456789101112 -> -> @ -> -> @ () -> -> @
```
```
(1 2 3 4 5 6 7 8 9 1 0 1 1 1 2) -> -> @ () -> -> @
```
```
123456789101112 () -> -> @
```
```
123456789101112 ()
```
So, applying `-> -> @` to a list stitches the expressions of that list into a word, and applying `-> -> @` to a word rips that word into a list of atomic words. If the list `-> -> @` is applied to has inner lists, it returns that list with the deepest inner list stitched. Calling on an empty list with `-> -> @` returns an empty list.

Foreshadowing:
```
\-> -> -> @ -> -> @
```
```
(- >) -> -> @
```
```
\->
```

---
### Using `-> -> @` on `->`

It may have gotten lost in the depths of what we have covered so far, but the results given so far only indicate what the stack looks like after a function call or series of function calls. The stack is not the console, so the results have not been console outputs...

Observe:
```
((hello)\nworld) -> -> -> @
```
Stack result:
```

```
Console output:
```
(hello)
world
```
Stop the presses! We have a print function!

Getting tired of those arrows? No problem!
```
(() print (-> -> -> -> @)) -> @
(hello world!) print @
```
Don't forget _arrows are delimiters_, so you have to increase your arrow count to decrease your arrow count.

Stack results:
```
(hello world!) -> -> -> @
```
```

```
Console output:
```
hello world!
```

Want to print the stack?!
```
((expr (lst_exprs)) grab-stack
 (expr (lst_exprs) -> (expr lst_exprs) grab-stack @)
 (                 -> lst_exprs (lst_exprs))
) -> @

(() print-stack (() grab-stack @ print @)) -> @

hello (printable stack) world print-stack @
```
Stack results:
```
hello (printable stack) world () grab-stack @ print @
```
```
hello (printable stack) (world) grab-stack @ print @
```
```
hello ((printable stack) world) grab-stack @ print @
```
```
(hello (printable stack) world) grab-stack @ print @
```
```
hello (printable stack) world (hello (printable stack) world) print @
```
```
hello (printable stack) world (hello (printable stack) world) -> -> -> @
```
```
hello (printable stack) world
```
Console output:
```
hello (printable stack) world
```
I've noticed you would like to see a quine since we have the ability to print now. Here you go:
```
(() -> (-> (\ -> @) -> -> -> @)) -> @
```
The first expression returned by the anonymous function is a list containing `\`, which is a reference to the anonymous function itself, followed by `-> @` which doesn't run because the list does not get evaluated. The next four expressions returned, `-> -> -> @`, prints the contents of the list. Since `\` gets replaced with the anonymous function spec, having the `-> @` after it results in the exact statement we began with being printed.

#

Be careful with your triple arrows though, because they do something else when applied to an empty list or a word. Applied to an empty list `-> -> -> @` will prompt the user for input and store the input in that list. Applied to a word `-> -> -> @` will prompt the user for input and define a function with that word as its name, and the user input will be the function's output. So, you might want to consider doing a check for a non-empty list when planing to `print`. If a text prompt is desired, just print it before prompting for input.

---

### Using `-> -> -> @` on `->`

If we wanted to write an interpreter for Ratify in Ratify, we could do that relatively simply. What if we cheated instead...? Instead `-> -> -> -> @` applied to a list will evaluate that list in its own scope, without use of any previously defined functions. Applying `-> -> -> -> @` to a word will just return that word.

Observe:
```
(((lst_data)) rp (lst_data)) -> @
((a b) swap (b a)) -> @

(
	((a b c) drop-c (a b)) -> @
	world hello swap @
	drop-c @
) -> -> -> -> @

rp @ swap @
```
Stack results:
* `rp` and `swap` have been defined, and the list is to be evaluated in a new scope
```
(
	((a b c) drop-c (a b)) -> @
	world hello swap @
	drop-c @
) -> -> -> -> @

rp @ swap @
```
* `drop-c` has been defined in new scope, and `swap` will be called.
```
(
	world hello swap @
	drop-c @
)

rp @ swap @
```
* Since `swap` was not defined in this scope, the call to it will return `swap`.
```
(
	world hello swap
	drop-c @
)

rp @ swap @
```
* `drop-c` was defined in this scope, so the call to it will remove `swap` from this stack
* After the call to `drop-c`, there will be no more `@`s in the list, so the list evaluation for this scope will conclude.
```
(world hello)
rp @ swap @
```
* The call to `rp` will take `world hello` out of the list.
```
world hello swap @
```
* `swap` was defined in this scope, so `world` and `hello` are swapped.
```
hello world
```

How might we bring a function that we've defined into this isolated scope? One way would be to just redefine any function we want to include, but the easier way will be... to redefine any function we want to include without rewriting its specification. Recall that `-> @` applied to a word used as a function name will return that functions specification.

Observe:
```
(((F R) (fn-set) (mapped-exprs)) map
 ((   )  _        _ ->              (mapped-exprs         )      )
 (                  -> (R) (fn-set) (mapped-exprs F fn-set) map @)
) -> @

(((a_lst_data) (b_lst_data)) concat ( (a_lst_data   b_lst_data) )) -> @
(((lst_data)) rp (lst_data)) -> @
((a b) swap (b a)) -> @

(
	concat -> @
	rp -> @
	swap -> @
) @ (-> @) () map @

((world) (hello) concat @ rp @ swap @) concat @

-> -> -> -> @
```
Final result:
```
(hello world)
```

After the initial definitions:
* A list of the function names for functions we want to bring into the new scope are provided, each followed by `-> @`.
* That list is then evaluated, returning the list containing the specifications for those functions.
* The map function adds `-> @` to the end of each of those function specifications. Doing it this way prevents them from being defined before we are inside the new scope, which wouldn't define them for the new scope.
* Then our function specification list is concatenated to the front of the list of expressions we want to evaluate in the new scope.
* Then `-> -> -> -> @` is applied to that list, evaluating it in its own scope.
* The specifications for the functions we wanted to have are included in the evaluation, so they get defined and are available for use in the new scope.
* Those functions are called, and the program halts.

#

Here, for now, our journey ends. Calling any more arrows after the fourth constitutes an undefined function call and will just return what ever it was applied to. Expanding Ratify in the future to include more built-in functions will just require add more arrows. Defining functions with names describing what those sets of arrows do would be the first thing a standard library/package should implement.

Ignoring the handling of various input cases, the simplest function specifications for our arrow functions could appear like so (remember, the first arrow is a _condition and output_ delimiter, and the actual functionality varies based on if these functions are applied to words or lists):
```
(() define	(-> -> @)) -> @
(() stitch	(-> -> -> @)) define @
(() print	(-> -> -> -> @)) define @
(() ratify	(-> -> -> -> -> @)) define @
```
## Thank you for your consideration of r@tify.
---
---

## [Future Considerations](#Table-of-Contents)
A list of things on my mind that require much more thought before implementation (No Promises. Ratify is still a toy):
* Type constructing (with ability to produce ordinal types)
* File I/O
* Network I/O
* Multithreading/Async
* Restriction modes for things like:
	* Requiring types
	* Making functions immutable
	* Being able to restrict the use of specified functions
* Logical inferencing  (á la [Prolog](https://en.wikipedia.org/wiki/Prolog))
* Database building/querying
* Debugging
* Packaging implementation
* Packaging culture
	* One that aims for standardization to reduce DSLs that do the same thing
		* For packages that exist to optimize for different things, then there should be standardizations which take those varying optimizations into account where possible
	* One that aims to reduce technical debt (looks at flattening the dependency stack)
	* One that aims to reduce environment setup for a package/library
* Scripting
* Compiling
	* Have an option for deadline-based optimization (enter a limit of 1 minute and the compiler will spend 1 minute attempting to optimize)
* IDE
	* Automated function testing
		* Provides a function with a handful of random lists/words for input
		* Provided input can be shuffled
	* Graphical tooling for:
		* Graphics
		* Any timeline related use cases
		* Diagraming relationships and/or transformations 
	* Project management
		* Version control
		* Production vs Development environments
		* Location of project components (not just on the local machine)
		* Project metrics
		* Project security
		* Project deployment
	* Blockchain integration for:
		* Tracking deployed, revenue generating, code to allocate some of that revenue to the coder
		* Building record keeping systems

---
---

## [Naive Musings](#Table-of-Contents)

A list of things that come to mind when I allow my thoughts to drift outside the realm of my knowledge.
* Is defining a function in Ratify effectively just defining a dynamic dictionary/hashmap?
* Through the manipulation of word and list expressions, arithmetic can be manually implemented. Given this constitutes arithmetic only through the manipulation of strings, this would assuredly be a slow way to do math. Could a compiler be told "_this set of instructions implements arithmetic_" such that, when compiling these or other sets of instructions, if it determines that some program is structurally isomorphic to arithmetic, it is able to: translate the program into arithmetic; compute the program results mathematically; and, translate the numerical expression(s) back into the desired symbols?

---
---

## [Rusty](#Table-of-Contents)

Have any thoughts that you'd like to share with me regarding Ratify? Just `@` me. 😉

I'd also very much be open to discussions on refactoring the code and a compiled future. This is literally my first [Rust](https://en.wikipedia.org/wiki/Rust_(programming_language)) project. Everything else I've done in [Rust](https://en.wikipedia.org/wiki/Rust_(programming_language)) has just been scratch paper programs to learn the language. I'd be unsurprised to find out there exists a much simpler way of implementing Ratify. If not simpler, then certainly faster... I think.

Outside of that, I will be able to finally put this project out of my mind. (Says the guy who has been working on it off and on for two years...)

---
---

## [BF Interpreter](#Table-of-Contents)

//bf interpreter

---
---

## [Math from Strings](#Table-of-Contents)

//Church encoding
//Stich&Rip number construction

---
---

## [Lisp Interpreter](#Table-of-Contents)

//Lisp interpreter

---
---

## [Rasp Interpreter](#Table-of-Contents)
### A Ratify dialect of Lisp

//Rasp interpreter

---
---

## [The History of Ratify](#Table-of-Contents)

//History












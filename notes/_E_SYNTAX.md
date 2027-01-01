# r@tify's Syntax

The following is a work-in-progress attempt at providing a comprehensive guide to r@tify's syntax. This is a living document and will be updated as the language evolves.

```Ratify
Hello World! @
---
===
World!

Hello\ World! @
---
===
Hello World!

text#Hello\ World! text @
---
===
text

text#Hello\ World! text@ @
---
===
Hello World!

value // value "value"
name# // reference "name"
name#value // reference "name" with value "value"
name#value:type // reference "name" with value {"value" of type "type"}
struct#{field1#value1 field2#value2} // struct with fields "field1" and "field2" with values "value1" and "value2"
enum#[untagged_variant tagged_variant#value] // enum with untagged variant and tagged variant with value "value"
recursive_enum#[variant#recursive_enum] // recursive enum with variant "variant" and recursive enum

bool#[false true] // boolean enum
nz#[1 2 3 4 5 6 7 8 9]
digit#[0 :nz] // digit enum
int#{-? :digit!0 :digit*} // integer struct, where `:digit!0` is a digit enum excluding 0
int#{-? :nz :digit*} // alternative integer struct

node#{value#:int left#:node? right#:node?} // binary tree node struct

x#{value#3:int}:node // x with value 3 of type int, and type node

x@ // x's value
---
===
{value#3:int left#:node? right#:node?}:node

x@>value@ // value of x's field "value"
---
===
3:int

x@>left@ // value of x's field "left"
---
===
#:node?

x@>left#{value#4:int}:node? // set x's field "left" to a new node with value 4 of type int

x@>right#x@< // set x's field "right" to x, where x@< is x itself
// `x@>right#x@` would set x's field "right" to the same value as x, but not x itself

x@>right@
---
===
{value#3:int left#{value#4:int}:node? right#.@<:node?}:node

run#{((f#)(.=>#f@@)):<> @}

cls#((#)(+ => cls@ @)):<> // cls with a recursive call to itself
// also
((#)(+ => .@ @)):<> // cls with an unnamed recursive call to itself

//idea: structured types -- name#value:{}???


#bool=[false true]

x:int=3

#eqn<T:Number>:
    (a:T :T ->  bool) =
    ( .  a@ =>  true)
    ( .  .  => false)
;



tag "eqn", with type parameter "T" (a kind of "Number"),
    as being of the type function which: 
        // arguments are popped reverse to how they are written
          pops argument, to be matched, as untagged of type "T"
        & pops argument, to be matched, as parameter tagged "a" of type "T"
        & returns a boolean,
    with the value of the function being such that:
        if "a" contains a singular value and the second argument matches the value of "a", then true
        else if "a" contains a singular value and the second argument contains a singular value, then false
;


(a:T :T eqn<T:Number> -> :bool)
( .  a@ eqn =>  true)
( .  .  eqn => false)


(#eqn<T:Number>
    :(a:T :T -> :bool)
    =( .  a@ =>  true)
    =( .  .  => false)
)
```

syntax // specified by a grammar
semantics // specified by denotational semantics
evaluation // specified by operational semantics

This programming language allows for the specification of syntax, semantics, and evaluation of programs.
As a result, the language is minimal, but powerful, as it allows for the specification of the language itself.

For a type system, types are specified by a grammar, and the type system is specified by denotational semantics.

//.5↓..10↓..15↓..20↓..25↓..30↓..35↓..40↓..45↓..50↓..55↓..60↓..65↓..70↓..75↓..80↓
//.5↓..10↓..15↓..20↓..25↓..30↓..35↓..40↓..45↓..50↓..55↓..60↓..65↓..70↓..75↓..80↓
//.5↓..10↓..15↓..20↓..25↓..30↓..35↓..40↓..45↓..50↓..55↓..60↓..65↓..70↓..75↓..80↓
//.5↓..10↓..15↓..20↓..25↓..30↓..35↓..40↓..45↓..50↓..55↓..60↓..65↓..70↓..75↓..80↓
//.5↓..10↓..15↓..20↓..25↓..30↓..35↓..40↓..45↓..50↓..55↓..60↓..65↓..70↓..75↓..80↓
//.5↓..10↓..15↓..20↓..25↓..30↓..35↓..40↓..45↓..50↓..55↓..60↓..65↓..70↓..75↓..80↓
//.5↓..10↓..15↓..20↓..25↓..30↓..35↓..40↓..45↓..50↓..55↓..60↓..65↓..70↓..75↓..80↓

EBNF

```plaintext
#lower[a b c d e f g h i j k l m n o p q r s t u v w x y z]
#upper[A B C D E F G H I J K L M N O P Q R S T U V W X Y Z]
#letter[:lower :upper]
#digit[0 1 2 3 4 5 6 7 8 9]
#space[\ ]
#eBNF_symbol[\\ \# \& \: \@ \[ \] \{ \} \= \( \) \; \< \> \? \* \+ \- :space]
#symbol[" $ % ' , . / :eBNF_symbol]
#S{*[:space \n \t \r \f \b]}
#char[:letter :digit :symbol _ \s]
#name{:letter *[:letter :digit _]}
#mutable_tag{\# :name}
#immutable_tag{\& :name}
#reference{\: :name}

// `...` are a TODO items

#sum{\[ ... \]}
#product{\{ ... \}}
#function{\= *{\( ... \)} \;}

#type[:sum :product :function]
#rule{:tag :type}
#grammar[*{:S :rule :S}]
```

//.5↓..10↓..15↓..20↓..25↓..30↓..35↓..40↓..45↓..50↓..55↓..60↓..65↓..70↓..75↓..80↓
//.5↓..10↓..15↓..20↓..25↓..30↓..35↓..40↓..45↓..50↓..55↓..60↓..65↓..70↓..75↓..80↓
//.5↓..10↓..15↓..20↓..25↓..30↓..35↓..40↓..45↓..50↓..55↓..60↓..65↓..70↓..75↓..80↓
//.5↓..10↓..15↓..20↓..25↓..30↓..35↓..40↓..45↓..50↓..55↓..60↓..65↓..70↓..75↓..80↓
//.5↓..10↓..15↓..20↓..25↓..30↓..35↓..40↓..45↓..50↓..55↓..60↓..65↓..70↓..75↓..80↓
//.5↓..10↓..15↓..20↓..25↓..30↓..35↓..40↓..45↓..50↓..55↓..60↓..65↓..70↓..75↓..80↓
//.5↓..10↓..15↓..20↓..25↓..30↓..35↓..40↓..45↓..50↓..55↓..60↓..65↓..70↓..75↓..80↓

Other considerations

```Ratify
#bool[false true]
#int{?\- +:digit}

/* For the following function definition of `eqi` (equality of integers):
    The `#` symbol is used to tag the first argument under the alias 'a'.
    The `:int` symbol is used to specify the type of the first argument as an integer.
    Given that a could be any particular integer, 'a' as a type would be equivalent
    to #a[<the exact value of a>], thus `:a` is used to specify the type of the
    second argument as `a` itself, not the type of `a`. Therefore, the type of the 
    second argument is not only of type `:int`, but it is also of type `a`, which is a
    particular integer. Thus this first match arm is accepted if both arguments
    are the same integer. If the first match arm is not accepted, then the second
    match arm is accepted, but only if the arguments are both integers.
    
    A language design note: It may be prudent to require that all possible match
    cases are dealt with. If it is not required, then it must be decided if the
    program will simply panic, or if it will return its arguments to the stack.

    What follows the `->` symbol is what that match arm returns. In this case, the
    first match arm returns `true`, and the second match arm returns `false`, both
    of which are subtypes of `:bool`.
    
    Thus, the type of `eqi` is `(:int :int -> :bool)`.
*/
#eqi[
    (#a:int #:a    -> :bool:true)
    (  :int  :int  -> :bool:false)
]

/*
    Why does `eqi` inclose its match arms between `[` and `]`, which is supposed to 
    indicate the creation of a sum type? The reason is that the match arms are
    themselves a type, and the type of `eqi` is a sum type of the types of its match
    arms. This is a way to specify the type of a function, and it is a way to specify
    the type of a function in a way that is consistent with the rest of the language.
    Note that in the special case of using parentheses, which is a way to specify
    the type of a function (with each match arm almost being a function in
    its own right), the match arms must all have the same type signature. Should
    they differ, then the compiler/interpreter will reject the function specification
    unless the items are tagged
*/

#eq= // A generic equality function
    (#a: #:a -> :bool:true)
    (  :  : -> :bool:false)
;


#new_user=
    (
        #instance_tag:#
        #active_value:bool
        #username_value:string
        #email_value:string
        #sign_in_count_value:u64
        ->
        #:instance_tag{                         \n\t // not needed, but will look nice when printed
            #active:active_value                \n\t
            #username:username_value            \n\t
            #email:email_value                  \n\t
            #sign_in_count:sign_in_count_value  \n
        }
    )
;

user1:#
:bool:true
:string:someusername123
:string:someone@example.com
:u64:1
:new_user @

```

Reduction notation:
given `\x->b` and `a:A`, then `(\x->b) a` reduces to `b[x:=a]`, meaning
all instances of `x` in `b` are replaced with `a`.

Going forward:
    sum types are denoted by `#typename[variant1 variant2 ...]` // can optionally alias variants
    product types are denoted by `#typename{#field1:type1 #field2:type2 ...}` // field names are optional
    function types are denoted by `#case1(#arg1:type1 #arg2:type2 ... -> #return_type1 #return_type2 ...) #case2(...) ... ;` // argument names are optional

Create direct reference aliases with `&`:
    #bool[&false &true]
    :false => :bool:false
// Direct reference aliases are not mutable, and are not the same as references to values

```Ratify
#x:int:-3 :x @ => :x @ => :int:-3

#x[:int:c] // Does not compile

#x[:int:-3] == #x{:int:-3} == #x(-> :int:-3)

#x[:int:-3 :int:4] == #x(-> :int:-3 :int:-4)

:x => [:int:-3] | {:int:-3} | (-> :int:-3)

:x @ => :int:-3 // nope, unless we are actually considering the randomized variant syntax

:x @ @ => :int:-3 @ => :int:-3 // definitely not
```

```Ratify
#eq
    (#a #:a -> :bool:true)
    ( -> :bool:false)
;

:int[-3] :int:4 :eq @
---
(#a:int:-3=[] #:a -> :bool:true)
===

```

```Ratify
#bool[&false &true]
:bool => [false true]
:false => :bool:false

&t:bool:true
:t => :bool:true

#true:bool:false
:true => :bool:false

#false:bool:true
:false => :bool:true

#x:bool:true
:x => :bool:true =/= :bool:bool:false

#x{:bool:true :true} => #x{:bool:true :bool:false}
:x => {:bool:true :bool:false}

#fool:bool => #fool[false true] ??
#b:bool:true => #b[true] ??

#altbool[#false:true #true:false]
:altbool:false => :altbool:false:true

#altbool[false:true true:false] // not sure I need the `#` for variants. It seems like it would be redundant
:altbool:false => :altbool:false:true

#user{
    #active:bool // would make active the same as bool as opposed to being a field that holds a variant
}

#new_user[(
    #instance_tag:#
    #active_value:bool
    #username_value:string
    #email_value:string
    #sign_in_count_value:u64
    ->
    #:instance_tag{                         \n\t
        #active:active_value                \n\t
        #username:username_value            \n\t
        #email:email_value                  \n\t
        #sign_in_count:sign_in_count_value  \n
    }
)]

#digit[0 1 2 3 4 5 6 7 8 9]
#int{?\- +:digit}

:int    => {?\- +:digit}
:int @  => :int:.
:int:-3 => :int:-3

#option<#T>[#some:T none]

#option<#T>[some:T none]

#x:option<int>:-3
#y:option<int>:none

#unwrap<#T>=
    (:option<T>:some:#content -> :content )
    (:option<T>:none          -> {unwrapped on option:none}:panic! @)
;

//////#lst<#T>{#first:option<T> #rest:option<lst<T>>} // has to use options to handle empty lists

//////:lst<int>:{:option<int>:none :option<lst<int>>:none}

#lst<T>[{first: rest:{}} {first:T rest:lst}]

#empty_list:lst<int>:{first: rest:{}}

#three_list:lst<int>:{first:int:1 rest:{first:int:2 rest:{first:int:3 rest:{}}}}

#string:lst<char>

#int_lst:lst<int>

#stack<#T>{
    rest:option<stack<T>>
    top:option<T>
    push<T>=
        (value:T -> :stack<T>:{ /// NEEDS WORK /// have to take options into account
                rest:option.
                top:some:value
                push<T>:.:push<T>
                pop<T>:.:pop<T>
            }
        )
    ;
    pop<T>=
        (-> :stack<T>:{
                rest:.:rest:rest
                top:.:rest:top
                push<T>:.:push<T>
                pop<T>:.:pop<T>
            } 
        )
    ;
}

```

```Ratify
#ztf[0 1 2 3 4]
#ftn[5 6 7 8 9]

#digit[ztf ftn]
// accepts :digit:ztf and :digit:ftn instead of digits 0-9 because the reference syntax was not used


#digit[:ztf :ftn] => #digit[[0 1 2 3 4] [5 6 7 8 9]] => #digit[0 1 2 3 4 5 6 7 8 9]
/* accepts:
    :digit:0
    :digit:1
    :digit:2
    :digit:3
    :digit:4
    :digit:5
    :digit:6
    :digit:7
    :digit:8
    :digit:9
    instead of :digit:ztf and :digit:ftn because the reference syntax was used
*/

#digit[0 1] // allows digits 0 and 1
#digit[:digit 2 3] => #digit[0 1 2 3] // allows digits 0, 1, 2, and 3
#digit[:digit 4 5] => #digit[0 1 2 3 4 5] // allows digits 0, 1, 2, 3, 4, and 5
#digit[:digit 6 7] => #digit[0 1 2 3 4 5 6 7] // allows digits 0, 1, 2, 3, 4, 5, 6, and 7
#digit[:digit 8 9] => #digit[0 1 2 3 4 5 6 7 8 9] // allows digits 0, 1, 2, 3, 4, 5, 6, 7, 8, and 9
```

```Ratify
#digit[ff[0 1 2 3 4] lf[5 6 7 8 9]]
#x:digit:ff // invalid, expected variant of :digit:ff
```

```Ratify
// Rambling thoughts

#lst<T>[{first: rest:{}} {first:T rest:lst}]

#mt:lst<int>:{first: rest:{}}

#123:lst<int>:{first:int:1 rest:{first:int:2 rest:{first:int:3 rest:{}}}}

{{[false true]}{[false true]}{[false true]}{[false true]}}

bool#[false true]:

b#bool:true

digit#[0 1 2 3 4 5 6 7 8 9]

digit hashed as sum of 0 or 1 or ... or 9

int#{-? digit~0 digit:*}

x#int:(-3)

int hashed as product of ['-' &] non-zero digit product & a digit product

lst<T>#[{} {first:T rest:lst<T>:}]

x@lst<int>:{first:-3 rest:lst<int>:{}}

x:

x::first: => int:-3

#y:2

:y => 2

#:y => y

#z:y:

:z => y

::z => :y => 2 | #a::z, ::a => :y => 2

#z::y

:z => 2
```

```Ratify
//                              #<Type>~<Term> // Needs work

#<:Type>?[:Type {}]
#<:Type>*[{:Type :<:Type>*} {}]
#<:Type>+{:Type :<Type>*}

#<Term>?[Term {}]
#<Term>*[{Term :<Term>*} {}]
#<Term>+{Term :<Term>*}

#nzd[9 8 7 6 5 4 3 2 1]
#digit[:nzd 0]
#int{:<->? :<:digit>*}

#digit*:<digit>*




"quoted" product == concatenated product == flattend(ish) product (i.e. a simple char list structure)
{eval} product
"{quasi-eval} quasi-quoted" product
```

|I or E \ Type| Sum | Product | Function |
|---|---|---|---|
| Construct | Pick | Combine | Define |
| Destruct | Match case | Projection Map | Application |

A terminal with a type is a type value which is terminal.

```Ratify
[some:T none] option<T:> #

[true false] bool #

[t _] <t>? #
[T:* T:] <T:>* #

[9 8 7 6 5 4 3 2 1] nzd #
[nzd: 0] digit #
[<->? nzd: digit:] int #

[{} {first:T rest:lst<T>:}] lst<T> #
```

```Ratify
((d -> Digit) Digit
 ([0 1 2 3 4 5 6 7 8 9] => d:Digit)
 (.. => {})
) # @

// Which is equivalent to
((d -> Digit) Digit
 (0 -> 0:Digit)
 (1 -> 1:Digit)
 (2 -> 2:Digit)
 (3 -> 3:Digit)
 (4 -> 4:Digit)
 (5 -> 5:Digit)
 (6 -> 6:Digit)
 (7 -> 7:Digit)
 (8 -> 8:Digit)
 (9 -> 9:Digit)
 (.. => {})
) #

(<d>:[0 1 2 3 4 5 6 7 8 9] => d:Digit) #

x 3 Digit @ # // or x 3:Digit # // or x=3:Digit 
x => x
x @ => 3 // meaning x is ((-> Digit) x (=> 3:Digit)) -> @

((i -> Int) Int
 ({[- {}] (0 => {}):Digit [{}]} -> i:Int=i)
)
```

```Ratify
In `x=3:Digit...
    , x is a term variable name of 3:Digit
    , 3:Digit is a type value
    , where...
        , 3 is a term variant of Digit
        , Digit is a type variable name for [0 1 2 3 4 5 6 7 8 9]
        , and [0 1 2 3 4 5 6 7 8 9] is a sum type with containing term variants.
    , thus 3 is a term variant of [0 1 2 3 4 5 6 7 8 9]
```

```Ratify
<t>?:[{} t] # // Zero or one of some term t
<t>*:[{} {t t*}] # // Zero or more of some term t
<t>+:{t t*} # // One or more of some term t

// There is a chance that these are redundant...
<T>?[{} :T] # // Zero or one of some type T
<T>*:[{} {:T :T*}] # // One or more of some type T
<T>+:{:T :T*} # // One or more of some type T

{<t>:Digit}:[0:Digit 1:Digit 2:Digit 3:Digit 4:Digit 5:Digit 6:Digit 7:Digit 8:Digit 9:Digit] # // A digit
[0 1 2 3 4 5 6 7 8 9]:Digit # // A digit
(<d>:[0 1 2 3 4 5 6 7 8 9] => d:Digit) # // A digit
(<i>:{-? (0 => {}):Digit :Digit*} => i:Int) # // An integer

{
    [{} -]
    
    [1 2 3 4 5 6 7 8 9]
    
    [{} {[0 1 2 3 4 5 6 7 8 9] :Digits}]:Digits
}:Int

[1 2 3 4 5 6 7 8 9]:Nzd

[0 :Nzd]:Digit

[{} T]:<T>? // Zero or one of some type or term T
[{} {T :<T>*}]:<T>* // Zero or more of some type or term T
{T :<T>*}:<T>+ // One or more of some type or term T

Q: in `xyz:<x>*` is `xyz` a term in the type `:<x>*`? A: No, because <x> is restricted to the term x.
Q: (given `[x y z]:x`) in `xyz:x` is `xyz` a term in the type `:x`? A: No, because `xyz` is not a term in the type `:x`.
Q: (given `[x y z]:x`) in `xyz:<x>*` is `xyz` a term in the type `:<x>*`? A: No, because <x> is restricted to the term x.
Q: (given `[x y z]:x`) in `xyz:<:x>*` is `xyz` a term in the type `:<:x>*`? A: Yes, because `xyz` is a term in the type `:<:x>*`.
```

```Ratify

[1 2 3 4 5 6 7 8 9]:Nzd

[0 :Nzd]:Digit

{:<->? :Nzd :<:Digit>*}:Int

```

```Ratify
```

```Ratify
```

```Ratify
[(<T> <E> => [:E :T]:Env #):Env]:Env #
x :Env # // Add a reference or type to the environment
```

```Ratify
```

```Ratify
```

```Ratify
```

I'm working on understanding the "use" vs. "mention" vs. "reference" vs. "return" distinctions.

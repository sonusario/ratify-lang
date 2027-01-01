# Grand Unified Type Theory (Not Actually)

```plaintext
[a b c d e f g h i j k l m n o p q r s t u v w x y z]:Lower
[A B C D E F G H I J K L M N O P Q R S T U V W X Y Z]:Upper
[:Lower :Upper]:Letter
[1 2 3 4 5 6 7 8 9]:Nzd
[0 :Nzd]:Digit

[\\ \: \[ \] \{ \} \< \>]
```

```testing some stuff
Though we can make the type digit via the following:
[0 1 2 3 4 5 6 7 8 9]:Digit
3:[0 1 2 3 4 5 6 7 8 9] is also valid

[a b c ]:abc

(<x>:<T> => <y:[x]>:<U> => )
```

```Functional thoughts
():f

So I don't forget

When checking whether a term is a variant of a sum type, it matches the term
being checked to the first term in the sum type. If it matches, then it is a
variant of the sum type. If it does not match, then it checks the next term in
the sum type, and so on.

Say you have the following sum type, and you check to see if a term is `t` or has
type `T`.
[
    t:T     // matches if the term is `t` and has type `T`
    t       // only matches if the term is `t`, regardless of type
    <t>:T   // matches if the term has type `T`, regardless of value
]

In
[
    <t> // always matches
    ... // any variants that come after <t> will never be checked
]

[
    <t> => 
]
```

## Maybe, One or More, and Zero or More

```Basic types

[
    #None
    t:T #Some
]:<t T>?

{
    {t:T}:first
    {:<t T>*}:rest
}:<t><T>+

{:<:<t T>+>?}:<t T>*

{
    :<->?
    :Nzd
    :<:Digit>*
}:Int

{
    :Int
    ({{:<->?} ..}=:Int)
}
```

```Integers
{
    :<->?#sign
    :Nzd#first
    :<:Digit>*#rest
}:Int

{
    {:<->?}:sign
    {:Nzd}:first
    {:<:Digit>*}:rest
}:Int

{-537:Int}.sign => -
{-537:Int}.first => 5
{-537:Int}.rest => 37

-537:{:Int.sign} // Invalid, because -537 is not a valid term of type :Int.sign
-:{:Int.sign} // Valid, because - is a valid term of type :Int.sign

-537:{:Int.first} // Invalid, because -537 is not a valid term of type :Int.first
-:{:Int.first} // Invalid, because - is not a valid term of type :Int.first
5:{:Int.first} // Valid, because 5 is a valid term of type :Int.first
0:{:Int.first} // Invalid, because 0 is not a valid term of type :Int.first

-537:{:Int.rest} // Invalid, because -537 is not a valid term of type :Int.rest
-:{:Int.rest} // Invalid, because - is not a valid term of type :Int.rest
5:{:Int.rest} // Valid, because 5 is a valid term of type :Int.rest
0:{:Int.rest} // Valid, because 0 is a valid term of type :Int.rest

-537:{:Int} // Valid, because -537 is a valid term of type :Int (:{:<T>} => :T)

(
    {..}:x <y:[x]> eq @  true:Bool ;
      :   :     eq @ false:Bool ;
):eq

(
; <x> <y:[x]> eq @  true:Bool
;   :   :     eq @ false:Bool
):eq

({{..}:term ..} => :term):get_term
({.. : {..}:type} => :type):get_type

-537:Int get_term @ => -537
-537:Int get_type @ => :Int

(
    0:Int factorial @ 1:Int ;
    <n>:Int factorial @ {n n 1 - @ factorial @ * @}=:Int ;
):factorial


(){}[]<>:;@.
```

```Omnify
t:Bool // pushes t:Bool to the stack which is nothing atm

(
; t T @ <= <t>:<T>
; t     <= <t>
) @ // an active function (denoted by the `<=`) that will operate on values as they enter the stack

(
; t T @ <= #t:#T
; t     <= #t
) @

[t f]#Bool

t:Bool // checks t against [t f]

{:Bool :Bool :Bool :Bool :Bool}#B5


ffftf:B5 flipA @ tttft
ffftf:B5 flipB @ ftfff

~{A B} => [~A ~B]

[- 0 +]#Tern

{:Tern :Tern :Tern}#T3

-+0:T3 flipA @ +-0 // A flip of type variants
-+0:T3 flipB @ 0+- // A flip of composing terms

-+0:T3 NegateA @ {[0 +] [- 0] [- +]}:T3

hello world (#f#r #g#t => {g r} {f t}) @
---
({h#f ello#r} {w#g orld#t} => {g r} {f t}) @
(=> {w ello} {h orld})
===
wello horld




(
; t:T => {Some t}:<T>?
;     =>     None:<T>?
)#<T>?

x=:<:Digit>?

x => None:<:Digit>?

x=3:Digit:? || x=3:<:Digit>?





[]
```

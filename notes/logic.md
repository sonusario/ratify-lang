# Logic to English

## The Common Connectives: OR, AND, IMPLIES

### Disjunction: `(A || B)` You can correctly state "I have A, or I have B"

* Conjunction from Disjunction:
  * `~(~A && ~B)` You cannot correctly state "I don't have A, and I don't have B".
* Implication from Disjunction:
  * `(~A => B)` You can correctly state "If I don't have A, I have B"
  * `(~B => A)` You can correctly state "If I don't have B, I have A"

### Conjuntion `(A && B)`: You do, have A and have B

* Disjunction from Conjunction:
  * `~(~A || ~B)` You cannot correctly state "I don't have A, or I don't have B".
* Implication from Conjunction:
  * `~(A => ~B)` You cannot correctly state "If I have A, I don't have B"
  * `~(B => ~A)` You cannot correctly state "If I have B, I don't have A"

### Implication `(A => B)`: If you do have A, then you have B

* Disjunction from Implication:
  * `(~A || B)` You can correctly state "I don't have A, or I have B"
* Conjunction from Implication:
  * `~(A && ~B)` You cannot correctly state "I have A, and I don't have B"

## Sixteen Possible Combinations of Two Propositions

The table

| Signature | (0 op 0) | (0 op 1) | (1 op 0) | (1 op 1) | Gate Equivalent | Description     |
|:---------:|:--------:|:--------:|:--------:|:--------:|:---------------:|:---------------:|
| `0000`    | 0        | 0        | 0        | 0        |     `False`     | Constant False  |
| `0001`    | 0        | 0        | 0        | 1        |  `( A &&  B)`   | A and B         |
| `0010`    | 0        | 0        | 1        | 0        |  `( A && ~B)`   | A and not B     |
| `0011`    | 0        | 0        | 1        | 1        |    `A`          | A               |
| `0100`    | 0        | 1        | 0        | 0        |  `(~A &&  B)`   | B and not A     |
| `0101`    | 0        | 1        | 0        | 1        |          `B`    | B               |
| `0110`    | 0        | 1        | 1        | 0        |  `( A +'  B)`   | A xor B         |
| `0111`    | 0        | 1        | 1        | 1        |  `( A \|\|  B)` | A or B          |
| `1000`    | 1        | 0        | 0        | 0        |  `(~A && ~B)`   | A nor B         |
| `1001`    | 1        | 0        | 0        | 1        |  `( A *' ~B)`   | A xand B        |
| `1010`    | 1        | 0        | 1        | 0        |         `~B`    | not B           |
| `1011`    | 1        | 0        | 1        | 1        |  `( B =>  A)`   | B implies B     |
| `1100`    | 1        | 1        | 0        | 0        |   `~A`          | not A        |

<span style="text-decoration:overline">A</span> Ā

| ⋁ | `0` | `B` | `1` |
| :-: | :-: | :-: | :-: |
| `0` | 0 | B | 1 |
| `A` | A | ⋁ | 1 |
| `1` | 1 | 1 | 1 |

| ⋀ | `0` | `B` | `1` |
| :-: | :-: | :-: | :-: |
| `0` | 0 | 0 | 0 |
| `A` | 0 | ⋀ | A |
| `1` | 0 | B | 1 |

| → | `0` | `B` | `1` |
| :-: | :-: | :-: | :-: |
| `0` | 1 | B | 1 |
| `A` | ¬A | → | 1 |
| `1` | 0 | 1 | 1 |

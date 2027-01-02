//! Ranges: `[0 .. 9]`, `[1 ..]`, `[a .. z]`.
//!
//! This is how Ratify compares things. "Is n at least 1?" is the question
//! "does n belong to `[1 ..]`?", and an arm asks it like any other:
//!
//!     ; n:[1 ..] -> positive
//!
//! No value such as `true` comes out of a comparison. The arm is the answer.
//!
//! A range is over integers, or over letters in the order Unicode puts them.
//! Both are kept as integers here. Both ends belong to the range.

use crate::integer::Integer;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    Numbers,
    Letters,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Range {
    pub kind: Kind,
    /// `None` when that end is open.
    pub from: Option<Integer>,
    pub to: Option<Integer>,
}

/// The codes of `0` and `9`. These ten words are both letters and numbers.
const ZERO: i64 = 48;
const NINE: i64 = 57;

/// The number that a word stands for. Only the plain form counts, so `007` is
/// a word and not a number. Otherwise `007` would be in `[0 .. 9]`, and yet
/// match none of the arms `0` to `9`.
fn number(word: &str) -> Option<Integer> {
    Integer::parse(word).filter(|number| number.to_string() == word)
}

fn letter_code(word: &str) -> Option<Integer> {
    let mut letters = word.chars();
    let letter = letters.next()?;
    letters.next().is_none().then(|| Integer::from(i64::from(u32::from(letter))))
}

impl Range {
    /// Builds a range from the words at its ends. They have to be two
    /// integers, or two letters. `None` if they are neither.
    pub fn new(from: Option<&str>, to: Option<&str>) -> Option<Range> {
        let ends = |kind: Kind, read: fn(&str) -> Option<Integer>| {
            let from = match from { Some(word) => Some(read(word)?), None => None };
            let to = match to { Some(word) => Some(read(word)?), None => None };
            Some(Range { kind, from, to })
        };
        ends(Kind::Numbers, number).or_else(|| {
            // An open character range still ends at the limits of Unicode.
            let mut range = ends(Kind::Letters, letter_code)?;
            range.from.get_or_insert_with(|| Integer::from(0));
            range.to.get_or_insert_with(|| Integer::from(i64::from(u32::from(char::MAX))));
            Some(range)
        })
    }

    /// The range that holds only this word.
    fn only(kind: Kind, word: &str) -> Option<Range> {
        let value = match kind {
            Kind::Numbers => number(word)?,
            Kind::Letters => letter_code(word)?,
        };
        Some(Range { kind, from: Some(value.clone()), to: Some(value) })
    }

    /// The part of this range that is the given word, if there is one.
    pub fn part_with_word(&self, word: &str) -> Option<Range> {
        Range::only(self.kind, word).and_then(|only| self.overlap(&only))
    }

    pub fn contains(&self, word: &str) -> bool {
        self.part_with_word(word).is_some()
    }

    /// What two ranges have in common, as a range of this one's kind. `None`
    /// if that is nothing.
    pub fn overlap(&self, other: &Range) -> Option<Range> {
        self.overlap_same_kind(&other.as_kind(self.kind)?)
    }

    /// The members of this range that also have the other kind. Between numbers
    /// and letters, those are the ten digits.
    fn as_kind(&self, kind: Kind) -> Option<Range> {
        if self.kind == kind {
            return Some(self.clone());
        }
        let digits = |from: i64, to: i64| Range { kind: self.kind, from: Some(Integer::from(from)), to: Some(Integer::from(to)) };
        let (shared, shift) = match self.kind {
            Kind::Numbers => (digits(0, 9), ZERO),
            Kind::Letters => (digits(ZERO, NINE), -ZERO),
        };
        let found = self.overlap_same_kind(&shared)?;
        let move_end = |end: Option<Integer>| end.map(|end| end.add(&Integer::from(shift)));
        Some(Range { kind, from: move_end(found.from), to: move_end(found.to) })
    }

    fn overlap_same_kind(&self, other: &Range) -> Option<Range> {
        // An open end limits nothing, so only the ends that exist count.
        let from = self.from.iter().chain(&other.from).max().cloned();
        let to = self.to.iter().chain(&other.to).min().cloned();
        let range = Range { kind: self.kind, from, to };
        (!range.is_empty()).then_some(range)
    }

    pub fn is_empty(&self) -> bool {
        matches!((&self.from, &self.to), (Some(from), Some(to)) if from > to)
    }

    /// Splits this range around a part of it: what is below, the part itself,
    /// and what is above. Empty ones are left out.
    pub fn split_around(&self, part: &Range) -> Vec<Range> {
        // Surrogates are not characters. U+D7FF and U+E000 are neighbours.
        let step = |end: &Integer, edge| {
            if self.kind == Kind::Letters && end == &Integer::from(edge) {
                Integer::from(0x801)
            } else {
                Integer::from(1)
            }
        };
        let mut pieces = Vec::new();
        if let Some(from) = &part.from {
            pieces.push(Range { kind: self.kind, from: self.from.clone(), to: Some(from.subtract(&step(from, 0xe000))) });
        }
        pieces.push(part.clone());
        if let Some(to) = &part.to {
            pieces.push(Range { kind: self.kind, from: Some(to.add(&step(to, 0xd7ff))), to: self.to.clone() });
        }
        pieces.retain(|piece| !piece.is_empty());
        pieces
    }

    /// The word of a range that has only one.
    pub fn only_word(&self) -> Option<String> {
        (self.from.is_some() && self.from == self.to).then(|| self.example())
    }

    /// Some word in the range. It must not be empty.
    pub fn example(&self) -> String {
        let value = self.from.clone().or(self.to.clone());
        match self.kind {
            Kind::Numbers => value.unwrap_or(Integer::from(0)).to_string(),
            Kind::Letters => {
                let code = value.and_then(|value| value.to_string().parse().ok());
                code.and_then(char::from_u32).unwrap_or('?').to_string()
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn range(from: &str, to: &str) -> Range {
        let end = |word: &'static str| (!word.is_empty()).then_some(word);
        let (from, to) = (from.to_string().leak(), to.to_string().leak());
        Range::new(end(from), end(to)).unwrap()
    }

    #[test]
    fn what_belongs() {
        assert!(range("0", "9").contains("0") && range("0", "9").contains("9"));
        assert!(!range("0", "9").contains("10") && !range("0", "9").contains("-1"));
        assert!(range("1", "").contains("99999999999999999999999999"));
        assert!(range("", "-1").contains("-5") && !range("", "-1").contains("0"));
        assert!(range("", "").contains("-3") && !range("", "").contains("x"));
        assert!(range("a", "z").contains("q") && !range("a", "z").contains("Q") && !range("a", "z").contains("qq"));
        assert!(range("!", "~").contains("5") && !range("!", "~").contains("55"));
        assert!(!range("0", "9").contains("007") && !range("0", "9").contains("-0"));
        assert!(Range::new(Some("a"), Some("10")).is_none() && Range::new(Some("ab"), None).is_none());
    }

    #[test]
    fn overlaps_between_kinds_are_digits() {
        assert_eq!(range("5", "").overlap(&range("!", "~")), Some(range("5", "9")));
        assert_eq!(range("!", "~").overlap(&range("7", "")).unwrap().example(), "7");
        assert_eq!(range("a", "z").overlap(&range("", "")), None);
        assert_eq!(range("0", "5").overlap(&range("6", "")), None);
    }

    #[test]
    fn splitting() {
        let pieces = |whole: Range, part: Range| whole.split_around(&whole.overlap(&part).unwrap());
        assert_eq!(pieces(range("", ""), range("0", "0")), [range("", "-1"), range("0", "0"), range("1", "")]);
        assert_eq!(pieces(range("0", "9"), range("5", "")), [range("0", "4"), range("5", "9")]);
        assert_eq!(pieces(range("0", ""), range("", "")), [range("0", "")]);
    }

    /// Every way of combining small ranges agrees with checking word by word.
    #[test]
    fn overlap_agrees_with_membership() {
        let ends = ["", "-2", "0", "3", "9", "12"];
        let words: Vec<String> = (-5..16).map(|n| n.to_string()).chain(["a", "/", ":", "x"].map(String::from)).collect();
        let mut ranges = vec![range("!", "~"), range("0", "9"), range("a", "z"), range("/", "5")];
        for from in ends {
            for to in ends {
                ranges.push(range(from, to));
            }
        }
        for a in &ranges {
            for b in &ranges {
                let overlap = a.overlap(b);
                for word in &words {
                    let in_both = a.contains(word) && b.contains(word);
                    assert_eq!(overlap.as_ref().is_some_and(|o| o.contains(word)), in_both, "{a:?} {b:?} {word}");
                }
            }
        }
    }
}

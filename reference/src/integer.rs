//! Integers of any size, so that `factorial` never overflows.
//!
//! A number is kept as a sign and a row of "digits", the way it is written on
//! paper, except that each digit runs from 0 to 999,999,999. Using a power of
//! ten makes reading and printing easy. The methods are the ones taught in
//! school: carry, borrow, and long multiplication.

use std::cmp::Ordering;
use std::fmt;

const BASE: u64 = 1_000_000_000;
const DIGITS_PER_PART: usize = 9;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Integer {
    negative: bool,  // never true for zero
    parts: Vec<u32>, // smallest first, with no zeros at the end; zero is empty
}

impl Integer {
    /// Reads text such as `42` or `-7`.
    pub fn parse(text: &str) -> Option<Integer> {
        let (negative, digits) = match text.strip_prefix('-') {
            Some(rest) => (true, rest),
            None => (false, text),
        };
        if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        let parts = digits.as_bytes().rchunks(DIGITS_PER_PART)
            .map(|chunk| chunk.iter().fold(0, |sum, b| sum * 10 + u32::from(b - b'0')))
            .collect();
        Some(Integer::new(negative, parts))
    }

    fn new(negative: bool, mut parts: Vec<u32>) -> Integer {
        while parts.last() == Some(&0) {
            parts.pop();
        }
        Integer { negative: negative && !parts.is_empty(), parts }
    }

    pub fn add(&self, other: &Integer) -> Integer {
        if self.negative == other.negative {
            return Integer::new(self.negative, add_sizes(&self.parts, &other.parts));
        }
        // Different signs: take the smaller size from the larger one, and
        // keep the sign of the larger.
        match compare_sizes(&self.parts, &other.parts) {
            Ordering::Less => Integer::new(other.negative, subtract_sizes(&other.parts, &self.parts)),
            _ => Integer::new(self.negative, subtract_sizes(&self.parts, &other.parts)),
        }
    }

    pub fn subtract(&self, other: &Integer) -> Integer {
        self.add(&Integer::new(!other.negative, other.parts.clone()))
    }

    pub fn multiply(&self, other: &Integer) -> Integer {
        let mut parts = vec![0; self.parts.len() + other.parts.len()];
        for (i, &a) in self.parts.iter().enumerate() {
            let mut carry = 0;
            for (j, &b) in other.parts.iter().enumerate() {
                let sum = u64::from(a) * u64::from(b) + u64::from(parts[i + j]) + carry;
                parts[i + j] = (sum % BASE) as u32;
                carry = sum / BASE;
            }
            parts[i + other.parts.len()] = carry as u32;
        }
        Integer::new(self.negative != other.negative, parts)
    }

    /// Divides, if nothing is left over. This is long division: bring down one
    /// part at a time, and see how often the divisor fits.
    pub fn divide_exactly(&self, by: &Integer) -> Option<Integer> {
        if by.parts.is_empty() {
            return None;
        }
        let by_size = Integer::new(false, by.parts.clone());
        let mut left_over = Integer::new(false, Vec::new());
        let mut parts = Vec::new(); // largest first
        for &part in self.parts.iter().rev() {
            let mut brought_down = vec![part];
            brought_down.extend(&left_over.parts);
            left_over = Integer::new(false, brought_down);

            // Look for the largest number of times that is not too much.
            let (mut fits, mut too_much) = (0, BASE as i64);
            while too_much - fits > 1 {
                let middle = (fits + too_much) / 2;
                if by_size.multiply(&Integer::from(middle)) <= left_over { fits = middle } else { too_much = middle }
            }
            left_over = left_over.subtract(&by_size.multiply(&Integer::from(fits)));
            parts.push(fits as u32);
        }
        parts.reverse();
        left_over.parts.is_empty().then(|| Integer::new(self.negative != by.negative, parts))
    }
}

impl From<i64> for Integer {
    fn from(number: i64) -> Integer {
        Integer::parse(&number.to_string()).expect("every i64 is an integer")
    }
}

impl Ord for Integer {
    fn cmp(&self, other: &Integer) -> Ordering {
        match (self.negative, other.negative) {
            (true, false) => Ordering::Less,
            (false, true) => Ordering::Greater,
            (false, false) => compare_sizes(&self.parts, &other.parts),
            (true, true) => compare_sizes(&other.parts, &self.parts),
        }
    }
}

impl PartialOrd for Integer {
    fn partial_cmp(&self, other: &Integer) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

fn compare_sizes(a: &[u32], b: &[u32]) -> Ordering {
    // More parts means a larger number. Otherwise the largest part decides.
    a.len().cmp(&b.len()).then_with(|| a.iter().rev().cmp(b.iter().rev()))
}

fn add_sizes(a: &[u32], b: &[u32]) -> Vec<u32> {
    let mut parts = Vec::new();
    let mut carry = 0;
    for i in 0..a.len().max(b.len()) {
        let part = |number: &[u32]| u64::from(number.get(i).copied().unwrap_or(0));
        let sum = part(a) + part(b) + carry;
        parts.push((sum % BASE) as u32);
        carry = sum / BASE;
    }
    parts.push(carry as u32);
    parts
}

/// Works out `a - b`, where `a` is at least as large as `b`.
fn subtract_sizes(a: &[u32], b: &[u32]) -> Vec<u32> {
    let mut parts = Vec::new();
    let mut borrow = 0;
    for (i, &part) in a.iter().enumerate() {
        let taken = u64::from(b.get(i).copied().unwrap_or(0)) + borrow;
        let part = u64::from(part);
        borrow = u64::from(part < taken);
        parts.push((part + borrow * BASE - taken) as u32);
    }
    parts
}

impl fmt::Display for Integer {
    fn fmt(&self, out: &mut fmt::Formatter) -> fmt::Result {
        let Some((largest, others)) = self.parts.split_last() else {
            return write!(out, "0");
        };
        if self.negative {
            write!(out, "-")?;
        }
        write!(out, "{largest}")?;
        for part in others.iter().rev() {
            write!(out, "{part:09}")?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn int(text: &str) -> Integer {
        Integer::parse(text).unwrap()
    }

    #[test]
    fn reads_and_prints() {
        for text in ["0", "7", "-7", "1000000000", "-123456789000000000000000001"] {
            assert_eq!(int(text).to_string(), text);
        }
        assert_eq!(int("007").to_string(), "7");
        assert_eq!(int("-0").to_string(), "0");
        assert!(["", "-", "1.5", "1a", "--1", "+1"].into_iter().all(|t| Integer::parse(t).is_none()));
    }

    /// Compares every operation with Rust's own 128-bit numbers.
    #[test]
    fn agrees_with_rust() {
        let mut samples: Vec<i128> = vec![0, 1, -1, 999_999_999, 1_000_000_000, -1_000_000_000];
        let mut random: u64 = 1;
        for i in 0..200 {
            random ^= random << 13;
            random ^= random >> 7;
            random ^= random << 17;
            samples.push(i128::from(random as i64 >> (i % 64)));
        }
        for &a in &samples {
            for &b in &samples {
                let (x, y) = (int(&a.to_string()), int(&b.to_string()));
                assert_eq!(x.add(&y).to_string(), (a + b).to_string(), "{a} + {b}");
                assert_eq!(x.subtract(&y).to_string(), (a - b).to_string(), "{a} - {b}");
                assert_eq!(x.multiply(&y).to_string(), (a * b).to_string(), "{a} * {b}");
                assert_eq!(x.cmp(&y), a.cmp(&b), "{a} compared with {b}");
            }
        }
    }

    #[test]
    fn dividing_undoes_multiplying() {
        let numbers = ["0", "1", "-1", "7", "999999999", "1000000000", "-123456789012345678901234567890"];
        for a in numbers {
            for b in &numbers[1..] {
                let (a, b) = (Integer::parse(a).unwrap(), Integer::parse(b).unwrap());
                let product = a.multiply(&b);
                assert_eq!(product.divide_exactly(&b), Some(a));
                let one_more = product.add(&Integer::from(1));
                assert_eq!(one_more.divide_exactly(&b).is_some(), matches!(&*b.to_string(), "1" | "-1"));
            }
        }
        assert_eq!(Integer::from(5).divide_exactly(&Integer::from(0)), None);
        for a in -30..30 {
            for b in (-7..8).filter(|b| *b != 0) {
                let expected = (a % b == 0).then(|| Integer::from(a / b));
                assert_eq!(Integer::from(a).divide_exactly(&Integer::from(b)), expected, "{a} / {b}");
            }
        }
    }
}

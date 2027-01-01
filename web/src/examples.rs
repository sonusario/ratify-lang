//! The examples that the page offers. The files themselves are in
//! `reference/examples`, and become part of the program when it is built.

pub struct Example {
    pub name: &'static str,
    pub source: &'static str,
    /// The files that have to be loaded first.
    pub needs: &'static [&'static str],
    /// Lines to try once it is loaded.
    pub tries: &'static [&'static str],
}

macro_rules! example {
    ($name:literal, needs $needs:expr, try $tries:expr) => {
        Example {
            name: $name,
            source: include_str!(concat!("../../reference/examples/", $name)),
            needs: &$needs,
            tries: &$tries,
        }
    };
}

/// Lines that work without any file.
pub const FIRST_TRIES: &[&str] = &[
    "2 3 + @",
    "( n square @ -> n n * @ ) -> @  5 square @",
    "5 ( n \\ @ -> n n * @ ) @",
    "( n=.. sum @ ; -> 0 ; f r=.. -> r sum @ f + @ ) -> @  (1 2 3 4 sum @) @",
    "{What is your name? } ! @ line ! @ ( name \\ @ -> ({Hello,} name \\n) ! @ ) @",
    "( n bad @ ; 0 -> zero ) -> @",
];

/// In the order in which the page shows them.
pub const EXAMPLES: &[Example] = &[
    example!("basics.ry", needs [], try ["1 2 swap @", "(1 2 3) reverse @", "3 3 eq @ 3 4 eq @"]),
    example!("factorial.ry", needs [], try ["5 factorial @", "4 <5> factorial @", "30 factorial @"]),
    example!("patterns.ry", needs [], try ["(a b c) kind @", "7 kind @", "true not @"]),
    example!("nat.ry", needs [], try ["(s (s 0)) (s 0) plus @"]),
    example!("compare.ry", needs [], try ["(3 1 2) sort @", "85 grade @", "120 grade @"]),
    example!("text.ry", needs [], try ["{hello} backwards @", "{42 apples} digits @"]),
    example!("notes.ry", needs ["basics.ry"], try [
        "(1 2 3) ( n \\ @ -> n n * @ ) map @",
        "(1 (2 ()) 3) ( n \\ @ -> n n * @ ) map-tree @",
        "a b c cls @",
        "thisCar Tesla Roadster 2077 makeCar @ model thisCar @",
    ]),
    example!("two-way.ry", needs [], try [
        "((s (s 0))) add <-> @",
        "((a b c)) append <-> @",
        "((1 2 + 3 *)) postfix <-> @",
    ]),
    example!("byrd.ry", needs [], try [
        "(((lambda (x) (lambda (y) x)) a) b) itself eval @",
        "(5 ( x \\ @ -> x x ) @) itself run-small @",
    ]),
    example!("lisp.ry", needs [], try [
        "(car (quote (a b))) lisp @",
        "(car (quote (a b))) lisp-in-lisp @ lisp-on @",
    ]),
    example!("ratify.ry", needs [], try ["(5 ( x \\ @ ; n -> (n n) ; . -> x ) @) ratify @"]),
    example!("self.ry", needs [], try ["(5 ( x \\ @ ; n -> (n n) ; . -> x ) @) self @"]),
    example!("ratify-in-lisp.ry", needs ["lisp.ry"], try ["ratify-in-lisp @ (a (b c) d) on-lisp @"]),
    example!("tokens.ry", needs [], try ["{5 dup @} tokens @"]),
];

pub fn find(name: &str) -> Option<&'static Example> {
    EXAMPLES.iter().find(|example| example.name == name)
}

impl Example {
    /// The title and the first paragraph of its documentation.
    pub fn title_and_summary(&self) -> (String, String) {
        let mut lines = self.source.lines().map_while(|line| line.strip_prefix("//!")).map(str::trim);
        let title = lines.next().unwrap_or(self.name).trim_start_matches("# ").to_string();
        let summary = lines.skip_while(|line| line.is_empty()).take_while(|line| !line.is_empty());
        (title, summary.collect::<Vec<_>>().join(" "))
    }
}

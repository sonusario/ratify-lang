mod environment;
mod error;
mod eval;
mod expr;
mod function;
mod prnt;
mod read;

use {environment::*, error::*, eval::*, prnt::*, read::*};

fn main() {
    repl();
}

fn repl() {
    let mut envs: Vec<Environment> = vec![Environment::new()];

    loop {
        let result: Result<(), RatifyError> = read(&mut envs).and_then(eval).and_then(prnt);

        match result {
            Ok(()) => {}
            Err(e) => e.notify(),
        }
    }
}

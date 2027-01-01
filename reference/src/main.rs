//! Runs Ratify programs and prints the stack.
//!
//!     cargo run                                   start a REPL
//!     cargo run -- --repl examples/basics.ry      start one with files loaded
//!     cargo run -- examples/factorial.ry          run a file
//!     cargo run -- examples/basics.ry mine.ry     run files, one after another
//!     echo '2 3 + @' | cargo run                  run what is piped in
//!
//! Options that go before the files:
//!
//!     --repl     start a REPL after running the files
//!     --lists    run, and show text as the lists of letters it is
//!     --tree     show the shape of the source instead of running it
//!     --docs     turn documentation comments into a Markdown page

use ratify_reference::evaluate::Session;
use ratify_reference::reader::{self, read, read_with_docs, write, write_as_lists};
use ratify_reference::{docs, repl};
use std::io::{IsTerminal, Read};
use std::process::ExitCode;

fn main() -> ExitCode {
    let mut arguments = std::env::args().skip(1).peekable();
    let option = arguments.next_if(|argument| argument.starts_with("--"));
    let files: Vec<String> = arguments.collect();

    let nothing_to_run = files.is_empty() && std::io::stdin().is_terminal();
    let result = match option.as_deref() {
        Some("--repl") => start_repl(&files),
        None if nothing_to_run => start_repl(&files),
        None => run(&files, write),
        Some("--lists") => run(&files, write_as_lists),
        Some("--tree") => for_each_source(&files, |source| {
            print!("{}", reader::outline(&read(source)?));
            Ok(())
        }),
        Some("--docs") => for_each_source(&files, |source| {
            let (items, docs) = read_with_docs(source)?;
            print!("{}", docs::to_markdown(&items, &docs));
            Ok(())
        }),
        Some(other) => Err(format!("there is no option `{other}`; try `--repl`, `--lists`, `--tree` or `--docs`")),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("{message}");
            ExitCode::FAILURE
        }
    }
}

fn start_repl(files: &[String]) -> Result<(), String> {
    repl::repl(std::io::stdin().lock(), std::io::stdout(), files).map_err(|problem| problem.to_string())
}

/// Runs the files in one session, so that later ones can use earlier ones.
fn run(files: &[String], show: fn(&[reader::Item]) -> String) -> Result<(), String> {
    let mut session = Session::default();
    for_each_source(files, |source| {
        session.run(read(source)?, &mut std::io::stdin().lock(), &mut std::io::stdout())
    })?;
    if !session.stack.is_empty() {
        println!("{}", show(&session.stack.concat()));
    }
    Ok(())
}

/// Does something with each file, or with standard input if there are none.
fn for_each_source(files: &[String], mut action: impl FnMut(&str) -> Result<(), reader::Error>) -> Result<(), String> {
    if files.is_empty() {
        let mut source = String::new();
        std::io::stdin().read_to_string(&mut source).map_err(|problem| problem.to_string())?;
        return action(&source).map_err(|error| error.to_string());
    }
    for file in files {
        let source = std::fs::read_to_string(file).map_err(|problem| format!("could not read {file}: {problem}"))?;
        action(&source).map_err(|error| format!("{file}, {error}"))?;
    }
    Ok(())
}

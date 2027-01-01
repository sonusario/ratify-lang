//! The REPL: read a line, run it, show the stack, and start again.
//!
//! The stack and the functions stay from one line to the next. A line that
//! fails changes nothing, so a mistake never costs any work.
//!
//! No Ratify program can start with `:`, so lines that do are commands.

use crate::evaluate::Session;
use crate::reader::{read, write, Error, Item};
use std::io::{BufRead, Result, Write};

const HELP: &str = "\
Type Ratify code to run it. The stack is shown after each line.
Code can go on over several lines. An empty line gives up on it.

  :load file.ry   run a file
  :names          list the functions that are defined
  :clear          empty the stack
  :help           show this
  :quit           leave (so does the end of the input, Ctrl-D)
";

pub fn repl(mut input: impl BufRead, mut output: impl Write, files: &[String]) -> Result<()> {
    let mut session = Session::default();
    writeln!(output, "Ratify. Type :help for help.")?;
    for file in files {
        load(file, &mut session, &mut input, &mut output)?;
    }
    show_stack(&session, &mut output)?;

    let mut code = String::new(); // what has been typed and is not complete yet
    loop {
        write!(output, "{}", if code.is_empty() { "> " } else { ". " })?;
        output.flush()?;
        let mut line = String::new();
        if input.read_line(&mut line)? == 0 {
            return writeln!(output);
        }

        if code.is_empty() && line.starts_with(':') {
            match line.trim().split_once(' ').unwrap_or((line.trim(), "")) {
                (":quit", _) => return Ok(()),
                (":help", _) => write!(output, "{HELP}")?,
                (":names", _) => writeln!(output, "{}", session.names().join(" "))?,
                (":clear", _) => session.stack.clear(),
                (":load", file) if !file.is_empty() => {
                    load(file.trim(), &mut session, &mut input, &mut output)?;
                    show_stack(&session, &mut output)?;
                }
                _ => writeln!(output, "that is not a command; try :help")?,
            }
            continue;
        }

        let gives_up = line.trim().is_empty();
        code.push_str(&line);
        let result = match read(&code) {
            Err(error) if error.unfinished && !gives_up => continue,
            Err(error) => Err(error),
            Ok(items) => run(items, &mut session, &mut input, &mut output)?,
        };
        match result {
            Ok(()) => show_stack(&session, &mut output)?,
            Err(error) => writeln!(output, "{error}")?,
        }
        code.clear();
    }
}

/// Runs some code. What it prints is kept on lines of its own.
fn run(
    items: Vec<Item>, session: &mut Session, input: &mut impl BufRead, output: &mut impl Write,
) -> Result<std::result::Result<(), Error>> {
    let mut lines = Lines { output, unfinished: false };
    let result = session.run(items, input, &mut lines);
    if lines.unfinished {
        writeln!(output)?;
    }
    Ok(result)
}

/// Passes on what is written, and notes whether the last line has an end.
struct Lines<'a, W> {
    output: &'a mut W,
    unfinished: bool,
}

impl<W: Write> Write for Lines<'_, W> {
    fn write(&mut self, bytes: &[u8]) -> Result<usize> {
        if let Some(last) = bytes.last() {
            self.unfinished = *last != b'\n';
        }
        self.output.write(bytes)
    }

    /// The machine does this before it reads a line. Whoever types that line
    /// ends it by pressing Enter.
    fn flush(&mut self) -> Result<()> {
        self.unfinished = false;
        self.output.flush()
    }
}

fn load(file: &str, session: &mut Session, input: &mut impl BufRead, output: &mut impl Write) -> Result<()> {
    let source = match std::fs::read_to_string(file) {
        Ok(source) => source,
        Err(problem) => return writeln!(output, "could not read {file}: {problem}"),
    };
    let result = match read(&source) {
        Ok(items) => run(items, session, input, output)?,
        Err(error) => Err(error),
    };
    match result {
        Ok(()) => writeln!(output, "loaded {file}"),
        Err(error) => writeln!(output, "{file}, {error}"),
    }
}

fn show_stack(session: &Session, output: &mut impl Write) -> Result<()> {
    if session.stack.is_empty() {
        return Ok(());
    }
    writeln!(output, "{}", write(&session.stack.concat()))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Types some lines, and returns everything that was shown.
    fn typing(lines: &str, files: &[&str]) -> String {
        let files: Vec<String> = files.iter().map(|file| file.to_string()).collect();
        let mut output = Vec::new();
        repl(lines.as_bytes(), &mut output, &files).unwrap();
        String::from_utf8(output).unwrap().replacen("Ratify. Type :help for help.\n", "", 1)
    }

    #[test]
    fn lines_share_a_stack_and_functions() {
        assert_eq!(typing("1 2\n+ @\n", &[]), "> 1 2\n> 3\n> \n");
        assert_eq!(typing("( a dup @\n; . -> a a\n) -> @\n5 dup @\n", &[]), "> . . > 5 5\n> \n");
    }

    #[test]
    fn a_mistake_changes_nothing() {
        let shown = typing("1 2\n+ @ nope @\n+ @\n", &[]);
        assert_eq!(shown, "> 1 2\n> line 1, column 5: there is no function called `nope`\n> 3\n> \n");
    }

    #[test]
    fn unfinished_code_can_be_given_up() {
        assert_eq!(typing("( a\n\n1\n", &[]), "> . line 1, column 1: this `(` is never closed\n> 1\n> \n");
        assert_eq!(typing("/// Twice.\n( a dup @ ; . -> a a ) -> @\n", &[]), "> . > \n");
        assert_eq!(typing(")\n", &[]), "> line 1, column 1: `)` closes nothing\n> \n");
    }

    #[test]
    fn printing_has_lines_of_its_own() {
        assert_eq!(typing("5 {hi} ! @\n", &[]), "> 5\n> \n".replacen("5", "hi\n5", 1));
        assert_eq!(typing("{hi\\n} ! @\n", &[]), "> hi\n> \n");
    }

    #[test]
    fn a_program_can_read_what_is_typed_next() {
        assert_eq!(typing("{name? } ! @ line ! @\nAda\n1\n", &[]), "> name? {Ada}\n> {Ada} 1\n> \n");
    }

    #[test]
    fn commands() {
        assert_eq!(typing("1\n:clear\n2\n:quit\n3\n", &[]), "> 1\n> > 2\n> ");
        assert_eq!(typing("( b @ ; . -> 1 ) -> @ ( a @ ; . -> 1 ) -> @\n:names\n", &[]), "> > a b\n> \n");
        assert!(typing(":nope\n", &[]).contains("not a command"));
        assert!(typing(":load nowhere.ry\n", &[]).contains("could not read nowhere.ry"));
    }

    #[test]
    fn files_can_be_loaded_first() {
        let basics = concat!(env!("CARGO_MANIFEST_DIR"), "/examples/basics.ry");
        let shown = typing("(a b c) reverse @\n", &[basics]);
        assert_eq!(shown, format!("loaded {basics}\n> ( c b a )\n> \n"));
    }
}

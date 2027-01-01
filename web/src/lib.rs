//! The functions that the page can call.
//!
//! WebAssembly can only pass numbers, so text goes through memory. To send some,
//! the page asks `input` for room, writes UTF-8 there, and calls a function with
//! the length. Every function answers with the length of a reply, which is at
//! `reply_start`. A reply is a JSON object, described at `reply`.

pub mod examples;
pub mod workspace;

use examples::{EXAMPLES, FIRST_TRIES};
use ratify_reference::evaluate::{Line, Ready, BUILT_INS};
use std::cell::RefCell;
use workspace::{News, Place, Status, Workspace};

#[derive(Default)]
struct Page {
    workspace: Workspace,
    before_reset: Workspace,
    input: Vec<u8>,
    reply: String,
}

thread_local! {
    static PAGE: RefCell<Page> = RefCell::default();
}

// ---------------------------------------------------------------------------
// What the page calls
// ---------------------------------------------------------------------------

#[no_mangle]
pub extern "C" fn input(length: usize) -> *mut u8 {
    PAGE.with_borrow_mut(|page| {
        page.input = vec![0; length];
        page.input.as_mut_ptr()
    })
}

#[no_mangle]
pub extern "C" fn reply_start() -> *const u8 {
    PAGE.with_borrow(|page| page.reply.as_ptr())
}

/// The list of examples, which never changes.
#[no_mangle]
pub extern "C" fn examples() -> usize {
    PAGE.with_borrow_mut(|page| {
        let examples = EXAMPLES.iter().map(|example| {
            let (title, summary) = example.title_and_summary();
            object(&[
                ("name", text(example.name)),
                ("title", text(&title)),
                ("summary", text(&summary)),
                ("source", text(example.source)),
                ("needs", list(example.needs.iter().map(|name| text(name)))),
                ("tries", list(example.tries.iter().map(|code| text(code)))),
            ])
        });
        let first = list(FIRST_TRIES.iter().map(|code| text(code)));
        let built_ins = list(BUILT_INS.iter().map(|name| text(name)));
        page.reply = object(&[("examples", list(examples)), ("firstTries", first), ("builtIns", built_ins)]);
        page.reply.len()
    })
}

#[no_mangle]
pub extern "C" fn run() -> usize {
    act(|workspace, code| workspace.run(code))
}

#[no_mangle]
pub extern "C" fn load() -> usize {
    act(|workspace, name| workspace.load(name))
}

#[no_mangle]
pub extern "C" fn unload() -> usize {
    act(|workspace, name| workspace.unload(name))
}

#[no_mangle]
pub extern "C" fn go_on(steps: usize) -> usize {
    act(|workspace, _| workspace.go_on(steps))
}

#[no_mangle]
pub extern "C" fn give_line() -> usize {
    act(|workspace, line| workspace.give_line(Some(line)))
}

#[no_mangle]
pub extern "C" fn end_input() -> usize {
    act(|workspace, _| workspace.give_line(None))
}

#[no_mangle]
pub extern "C" fn step_through() -> usize {
    act(|workspace, code| workspace.step_through(code))
}

#[no_mangle]
pub extern "C" fn step() -> usize {
    act(|workspace, _| workspace.step())
}

#[no_mangle]
pub extern "C" fn step_over() -> usize {
    act(|workspace, _| workspace.step_over())
}

#[no_mangle]
pub extern "C" fn finish() -> usize {
    act(|workspace, _| workspace.finish())
}

#[no_mangle]
pub extern "C" fn go_to(step: usize) -> usize {
    act(|workspace, _| workspace.go_to(step))
}

#[no_mangle]
pub extern "C" fn show_steps(id: usize, from: usize) -> usize {
    act(|workspace, _| workspace.show_steps(id, from))
}

#[no_mangle]
pub extern "C" fn stop() -> usize {
    act(|workspace, _| workspace.stop())
}

#[no_mangle]
pub extern "C" fn clear_stack() -> usize {
    act(|workspace, _| workspace.clear_stack())
}

/// Starts all over. `undo_reset` brings everything back.
#[no_mangle]
pub extern "C" fn reset() -> usize {
    PAGE.with_borrow_mut(|page| page.before_reset = std::mem::take(&mut page.workspace));
    act(|workspace, _| workspace.stop())
}

#[no_mangle]
pub extern "C" fn undo_reset() -> usize {
    PAGE.with_borrow_mut(|page| page.workspace = std::mem::take(&mut page.before_reset));
    act(|workspace, _| workspace.stop())
}

/// Does something with the text that was sent, and writes the reply.
fn act(action: impl FnOnce(&mut Workspace, &str) -> Status) -> usize {
    PAGE.with_borrow_mut(|page| {
        let input = String::from_utf8_lossy(&std::mem::take(&mut page.input)).into_owned();
        let status = action(&mut page.workspace, &input);
        page.reply = reply(&mut page.workspace, status);
        page.reply.len()
    })
}

// ---------------------------------------------------------------------------
// Replies
// ---------------------------------------------------------------------------

/// `status` is `ready`, `busy`, `line`, `paused` or `unfinished`. `news` says what
/// happened, happened, in order. The rest how things are now: everything when ready,
/// and when paused the number of the step, its line, the innermost stack, and the
/// functions.
fn reply(workspace: &mut Workspace, status: Status) -> String {
    let news = std::mem::take(&mut workspace.news).into_iter().map(|news| match news {
        News::Printed(printed) => object(&[("kind", text("printed")), ("text", text(&printed))]),
        News::Stopped => object(&[("kind", text("stopped"))]),
        News::Failed { message, line, column, file } => object(&[
            ("kind", text("failed")), ("message", text(&message)),
            ("line", line.to_string()), ("column", column.to_string()), ("file", text(file.unwrap_or_default())),
        ]),
        News::Loaded { file, left, replaced } => object(&[
            ("kind", text("loaded")), ("file", text(file)), ("left", text(&left)),
            ("replaced", list(replaced.iter().map(|name| text(name)))),
        ]),
        News::Ran { id, steps } => object(&[("kind", text("ran")), ("id", id.to_string()), ("steps", steps.to_string())]),
        News::Steps { id, from, lines } => object(&[
            ("kind", text("steps")), ("id", id.to_string()), ("from", from.to_string()),
            ("lines", list(lines.iter().map(line))),
        ]),
        News::Unloaded(file) => object(&[("kind", text("unloaded")), ("file", text(file))]),
    });
    let name = match status {
        Status::Ready => "ready",
        Status::Busy => "busy",
        Status::WantsLine => "line",
        Status::Paused => "paused",
        Status::Unfinished => "unfinished",
    };
    let mut parts = vec![("status", text(name)), ("news", list(news))];
    if status == Status::Ready {
        let loaded = EXAMPLES.iter().filter(|example| workspace.is_loaded(example.name)).map(|example| text(example.name));
        parts.extend([
            ("stack", list(workspace.stack().iter().map(|value| text(value)))),
            ("loaded", list(loaded)),
            ("environment", environment(workspace)),
        ]);
    }
    if let Some((step, now)) = workspace.position() {
        parts.extend([
            ("step", step.to_string()),
            ("line", line(&now)),
            ("stack", list(now.stack.iter().map(|value| text(value)))),
            ("depth", now.depth.to_string()),
            ("environment", environment(workspace)),
        ]);
    }
    object(&parts)
}

/// The scopes, the nearest first. `place` is `list`, `program`, `typed` or `file`.
fn environment(workspace: &Workspace) -> String {
    list(workspace.environment().iter().map(|scope| {
        let (place, file) = match scope.place {
            Place::List => ("list", ""),
            Place::Program => ("program", ""),
            Place::Typed => ("typed", ""),
            Place::File(name) => ("file", name),
        };
        let functions = scope.functions.iter().map(|known| object(&[
            ("name", text(&known.name)), ("definition", text(&known.definition)), ("covered", known.covered.to_string()),
        ]));
        object(&[("place", text(place)), ("file", text(file)), ("functions", list(functions))])
    }))
}

/// The parts of a line, each as its text, the call that it is a piece of, and the call that
/// takes it. Calls are numbers that go with `calls`, and -1 is none.
fn line(line: &Line) -> String {
    let number = |call: Option<usize>| call.map_or("-1".to_string(), |call| call.to_string());
    object(&[
        ("parts", list(line.parts.iter().map(|part| list([text(&part.text), number(part.call), number(part.taken_by)].into_iter())))),
        ("calls", list(line.calls.iter().map(|ready| text(match ready {
            Ready::Next => "next",
            Ready::Now => "now",
            Ready::InTurn => "turn",
            Ready::Later => "later",
        })))),
        ("next", text(&line.next)),
    ])
}

fn object(parts: &[(&str, String)]) -> String {
    let parts: Vec<String> = parts.iter().map(|(name, value)| format!("{}:{value}", text(name))).collect();
    format!("{{{}}}", parts.join(","))
}

fn list(values: impl Iterator<Item = String>) -> String {
    format!("[{}]", values.collect::<Vec<_>>().join(","))
}

/// Text in JSON. Quotes, backslashes and control characters need a code.
fn text(value: &str) -> String {
    let mut out = String::from("\"");
    for letter in value.chars() {
        match letter {
            '"' | '\\' => out.extend(['\\', letter]),
            _ if letter < ' ' => out.push_str(&format!("\\u{:04x}", letter as u32)),
            _ => out.push(letter),
        }
    }
    out.push('"');
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn replies_are_json() {
        assert_eq!(text("a\"b\\c\nd\u{e9}"), "\"a\\\"b\\\\c\\u000ad\u{e9}\"");
        let mut workspace = Workspace::default();
        workspace.run("{hi\\n} ! @ 1 (2)");
        let status = workspace.go_on(100);
        assert_eq!(reply(&mut workspace, status), concat!(
            r#"{"status":"ready","news":[{"kind":"printed","text":"hi\u000a"},{"kind":"ran","id":1,"steps":1}],"#,
            r#""stack":["1","( 2 )"],"loaded":[],"environment":[]}"#,
        ));
        workspace.step_through("3 + @ x");
        let status = workspace.go_on(100);
        assert_eq!(reply(&mut workspace, status), concat!(
            r#"{"status":"paused","news":[],"step":0,"line":{"parts":["#,
            r#"["1",-1,-1],["( 2 )",-1,0],["3",-1,0],["+",0,-1],["@",0,-1],["x",-1,-1]],"calls":["next"],"next":"+"},"#,
            r#""stack":["1","( 2 )","3","+"],"depth":0,"environment":[]}"#,
        ));
    }
}

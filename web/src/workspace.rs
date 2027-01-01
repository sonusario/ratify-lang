//! What the page is working on: the files that are loaded, the functions that were
//! typed in, the stack, and the program that is running, if there is one.
//!
//! Every file keeps its functions apart. That is what makes unloading simple: the
//! file is taken out of the list, and the functions that it replaced are back.
//!
//! A program always does the same when it starts from the same place and gets the same
//! lines. So to go back a step, or to show the steps of a program that is done, it is
//! run again from its start. Nothing has to be kept while it runs the first time.

use crate::examples::{self, Example};
use ratify_reference::evaluate::{Functions, Left, Line, Machine, Progress, Session};
use ratify_reference::function::Function;
use ratify_reference::reader::{read, write, Error, Item};
use std::collections::{HashSet, VecDeque};
use std::rc::Rc;

#[derive(Default)]
pub struct Workspace {
    stack: Session, // only its stack is used
    files: Vec<Loaded>, // in the order in which they were loaded
    typed: Functions,
    running: Option<Running>,
    to_load: VecDeque<&'static Example>,
    /// What was typed in lately, so that its steps can be shown.
    past: VecDeque<Rc<Past>>,
    runs: usize,
    /// What has happened since the page last asked.
    pub news: Vec<News>,
}

struct Loaded {
    example: &'static Example,
    functions: Functions,
}

struct Running {
    machine: Machine,
    work: Work,
    goal: Goal,
    /// It has reached its goal, and waits to be told what to do.
    paused: bool,
}

enum Work {
    /// A file, and the functions that it started with. Any that differ at the end are new.
    File(&'static Example, Functions),
    /// Code that was typed in.
    Typed(Typed),
    /// Going through a program that was run before, to show some of its steps.
    Steps { past: Rc<Past>, lines: VecDeque<Option<String>>, from: usize, to: usize, seen: Vec<Line> },
}

struct Typed {
    start: Start,
    /// The lines it was given.
    lines: Vec<Option<String>>,
    /// How many of them it has asked for, since it last started.
    asked: usize,
    /// How many letters it has printed since it last started, and how many were shown.
    printed: usize,
    shown: usize,
}

/// Where a program started.
struct Start {
    program: Vec<Item>,
    stack: Vec<Vec<Item>>,
    functions: Functions,
}

struct Past {
    id: usize,
    start: Start,
    lines: Vec<Option<String>>,
    steps: usize,
}

enum Goal {
    End,
    Step(usize),
    /// Past the next call, which was made at this step.
    Over(usize, Left),
}

/// Programs with at most this many steps show them without being asked.
const FEW_STEPS: usize = 12;
/// How many programs can still show their steps, and how many steps at a time.
const MOST_PAST: usize = 30;
const MOST_STEPS: usize = 100;

/// Something to show.
pub enum News {
    Printed(String),
    Stopped,
    Failed { message: String, line: usize, column: usize, file: Option<&'static str> },
    /// What a file left on its own stack, and the names that it took over.
    Loaded { file: &'static str, left: String, replaced: Vec<String> },
    Unloaded(&'static str),
    /// Code that was typed in has ended, one way or another.
    Ran { id: usize, steps: usize },
    /// Some of its steps, and the number of the first.
    Steps { id: usize, from: usize, lines: Vec<Line> },
}

/// Functions that come from the same place.
pub struct Scope {
    pub place: Place,
    pub functions: Vec<Known>,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Place {
    /// A list that is being run. They are gone when it ends.
    List,
    /// The program that is being stepped through. They are kept if it gets to its end.
    Program,
    Typed,
    File(&'static str),
}

pub struct Known {
    pub name: String,
    pub definition: String,
    /// A nearer scope has one with the same name, so this one can't be called.
    pub covered: bool,
}

/// What the page should do next.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Status {
    Ready,
    /// Call `go_on` again.
    Busy,
    /// The program wants a line.
    WantsLine,
    /// A program is being stepped through. `position` says where it is.
    Paused,
    /// The code that was typed in is not complete yet.
    Unfinished,
}

impl Workspace {
    /// Starts some code. `go_on` does the work.
    pub fn run(&mut self, code: &str) -> Status {
        self.start(code, Goal::End)
    }

    /// Starts some code, and pauses before its first call.
    pub fn step_through(&mut self, code: &str) -> Status {
        self.start(code, Goal::Step(0))
    }

    fn start(&mut self, code: &str, goal: Goal) -> Status {
        if self.status() != Status::Ready {
            return self.status();
        }
        match read(code) {
            Ok(program) => {
                let start = Start { program, stack: self.stack.stack.clone(), functions: self.functions() };
                let machine = start.machine();
                let typed = Typed { start, lines: Vec::new(), asked: 0, printed: 0, shown: 0 };
                self.running = Some(Running { machine, work: Work::Typed(typed), goal, paused: false });
            }
            Err(error) if error.unfinished => return Status::Unfinished,
            Err(error) => self.failed(error, None),
        }
        self.status()
    }

    /// Makes one call.
    pub fn step(&mut self) -> Status {
        self.go(|machine| Goal::Step(machine.changes() + 1))
    }

    /// Makes one call, and all the calls in its result.
    pub fn step_over(&mut self) -> Status {
        self.go(|machine| Goal::Over(machine.changes(), machine.after_next_call()))
    }

    /// Runs to the end without pausing again.
    pub fn finish(&mut self) -> Status {
        self.go(|_| Goal::End)
    }

    /// Goes to a step by its number. An earlier one is reached from the start.
    pub fn go_to(&mut self, step: usize) -> Status {
        if let Some(Running { machine, work: Work::Typed(typed), paused: true, .. }) = &mut self.running {
            if step < machine.changes() {
                *machine = typed.start.machine();
                (typed.asked, typed.printed) = (0, 0);
            }
        }
        self.go(|_| Goal::Step(step))
    }

    fn go(&mut self, goal: impl FnOnce(&Machine) -> Goal) -> Status {
        if let Some(running) = self.running.as_mut().filter(|running| running.paused) {
            running.goal = goal(&running.machine);
            running.paused = false;
        }
        self.status()
    }

    /// Where a paused program is: the number of the step, and the line.
    pub fn position(&self) -> Option<(usize, Line)> {
        let running = self.running.as_ref().filter(|running| running.paused)?;
        Some((running.machine.changes(), running.machine.line()))
    }

    /// Shows some steps of a program that has ended.
    pub fn show_steps(&mut self, id: usize, from: usize) -> Status {
        let past = self.past.iter().find(|past| past.id == id).filter(|past| from <= past.steps).cloned();
        if let (Some(past), Status::Ready) = (past, self.status()) {
            self.start_steps(past, from);
        }
        self.status()
    }

    fn start_steps(&mut self, past: Rc<Past>, from: usize) {
        let machine = past.start.machine();
        let (lines, to) = (past.lines.clone().into(), past.steps.min(from + MOST_STEPS - 1));
        let work = Work::Steps { past, lines, from, to, seen: Vec::new() };
        self.running = Some(Running { machine, work, goal: Goal::Step(from), paused: false });
    }

    /// Loads an example, after any files that it needs.
    pub fn load(&mut self, name: &str) -> Status {
        if self.status() == Status::Ready {
            if let Some(example) = examples::find(name) {
                let needed = example.needs.iter().filter_map(|needed| examples::find(needed));
                self.to_load = needed.chain([example]).filter(|example| !self.is_loaded(example.name)).collect();
                self.start_next_file();
            }
        }
        self.status()
    }

    /// Takes out an example, and any file that needs it.
    pub fn unload(&mut self, name: &str) -> Status {
        if self.status() == Status::Ready {
            let goes = |file: &Loaded| file.example.name == name || file.example.needs.contains(&name);
            for file in self.files.iter().rev().filter(|file| goes(file)) {
                self.news.push(News::Unloaded(file.example.name));
            }
            self.files.retain(|file| !goes(file));
        }
        self.status()
    }

    /// Takes at most this many of the machine's steps.
    pub fn go_on(&mut self, steps: usize) -> Status {
        let Some(running) = self.running.as_mut().filter(|running| !running.paused) else { return self.status() };
        let progress = running.go_on(steps);
        let printed = running.machine.take_printed();
        let unseen = match &mut running.work {
            Work::File(..) => printed,
            Work::Steps { .. } => String::new(),
            Work::Typed(typed) => typed.not_shown(&printed),
        };
        if !unseen.is_empty() {
            self.news.push(News::Printed(unseen));
        }
        match progress {
            Ok(Progress::More) => self.status(),
            Ok(Progress::WantsLine) => Status::WantsLine,
            Ok(Progress::Done) => {
                self.done();
                self.status()
            }
            Err(error) => {
                let Some(Running { machine, work, .. }) = self.running.take() else { return self.status() };
                self.to_load.clear();
                match work {
                    Work::File(example, _) => self.failed(error, Some(example)),
                    Work::Typed(typed) => {
                        self.failed(error, None);
                        self.ended(typed, machine.changes());
                    }
                    // It was there the first time as well.
                    Work::Steps { past, from, seen, .. } => {
                        self.news.push(News::Steps { id: past.id, from, lines: seen });
                    }
                }
                self.status()
            }
        }
    }

    /// Answers a program that wants a line. `None` is the end of the input.
    pub fn give_line(&mut self, line: Option<&str>) -> Status {
        if let Some(running) = &mut self.running {
            if running.machine.wants_line() {
                if let Work::Typed(typed) = &mut running.work {
                    typed.lines.push(line.map(String::from));
                    typed.asked += 1;
                }
                running.machine.give_line(line);
            }
        }
        self.status()
    }

    /// Drops what is running. The stack and the functions stay as they were.
    pub fn stop(&mut self) -> Status {
        if let Some(Running { machine, work, .. }) = self.running.take() {
            self.to_load.clear();
            match work {
                Work::File(..) => self.news.push(News::Stopped),
                Work::Typed(typed) => {
                    self.news.push(News::Stopped);
                    self.ended(typed, machine.changes());
                }
                Work::Steps { past, from, seen, .. } => {
                    self.news.push(News::Steps { id: past.id, from, lines: seen });
                }
            }
        }
        self.status()
    }

    pub fn clear_stack(&mut self) -> Status {
        self.stack.stack.clear();
        self.status()
    }

    pub fn stack(&self) -> Vec<String> {
        self.stack.stack.iter().map(|value| write(value)).collect()
    }

    pub fn is_loaded(&self, name: &str) -> bool {
        self.files.iter().any(|file| file.example.name == name)
    }

    /// Every function there is now. A name is looked up in the first scope that has it.
    pub fn environment(&self) -> Vec<Scope> {
        let mut scopes: Vec<(Place, Vec<(&Rc<str>, &Rc<Function>)>)> = Vec::new();
        if let Some(Running { machine, work: Work::Typed(typed), paused: true, .. }) = &self.running {
            let mut running: Vec<_> = machine.scopes().map(|functions| (Place::List, functions.iter().collect::<Vec<_>>())).collect();
            if let Some((place, functions)) = running.last_mut() {
                // The outermost one started with everything below.
                *place = Place::Program;
                let old = &typed.start.functions;
                functions.retain(|(name, function)| !old.get(*name).is_some_and(|old| Rc::ptr_eq(old, function)));
            }
            scopes.extend(running);
        }
        scopes.push((Place::Typed, self.typed.iter().collect()));
        scopes.extend(self.files.iter().rev().map(|file| (Place::File(file.example.name), file.functions.iter().collect())));

        let mut seen = HashSet::new();
        scopes.into_iter().filter(|(_, functions)| !functions.is_empty()).map(|(place, mut functions)| {
            functions.sort_by_key(|(name, _)| *name);
            let functions = functions.into_iter().map(|(name, function)| Known {
                name: name.to_string(),
                definition: function.write_definition(),
                covered: !seen.insert(name.clone()),
            }).collect();
            Scope { place, functions }
        }).collect()
    }

    fn status(&self) -> Status {
        match &self.running {
            Some(running) if running.paused => Status::Paused,
            Some(_) => Status::Busy,
            None => Status::Ready,
        }
    }

    /// Later files go over earlier ones, and what was typed in goes over them all.
    fn functions(&self) -> Functions {
        let mut all = Functions::new();
        for functions in self.files.iter().map(|file| &file.functions).chain([&self.typed]) {
            all.extend(functions.iter().map(|(name, function)| (name.clone(), function.clone())));
        }
        all
    }

    fn failed(&mut self, error: Error, file: Option<&'static Example>) {
        let (line, column) = (error.at.line, error.at.column);
        self.news.push(News::Failed { message: error.message, line, column, file: file.map(|file| file.name) });
    }

    /// A file runs with a stack of its own. It sees the functions of the files that
    /// it needs, and nothing else, so it always does the same.
    fn start_next_file(&mut self) {
        let Some(example) = self.to_load.pop_front() else { return };
        let mut before = Functions::new();
        for file in self.files.iter().filter(|file| example.needs.contains(&file.example.name)) {
            before.extend(file.functions.clone());
        }
        match read(example.source) {
            Ok(program) => {
                let machine = Session { stack: Vec::new(), functions: before.clone() }.start(program);
                self.running = Some(Running { machine, work: Work::File(example, before), goal: Goal::End, paused: false });
            }
            Err(error) => self.failed(error, Some(example)),
        }
    }

    fn done(&mut self) {
        let Some(Running { machine, work, .. }) = self.running.take() else { return };
        let steps = machine.changes();
        let mut session = Session::default();
        session.finish(machine);
        let new = |before: &Functions| -> Functions {
            session.functions.iter()
                .filter(|(name, function)| !before.get(*name).is_some_and(|old| Rc::ptr_eq(old, function)))
                .map(|(name, function)| (name.clone(), function.clone())).collect()
        };
        let (example, new) = match work {
            Work::File(example, before) => (example, new(&before)),
            Work::Typed(typed) => {
                self.typed.extend(new(&typed.start.functions));
                self.stack.stack = session.stack;
                return self.ended(typed, steps);
            }
            Work::Steps { past, from, seen, .. } => {
                return self.news.push(News::Steps { id: past.id, from, lines: seen });
            }
        };
        let known = self.functions();
        let mut replaced: Vec<String> = new.keys()
            .filter(|name| known.contains_key(*name) && !self.typed.contains_key(*name))
            .map(|name| name.to_string()).collect();
        replaced.sort();
        self.news.push(News::Loaded { file: example.name, left: write(&session.stack.concat()), replaced });
        self.files.push(Loaded { example, functions: new });
        self.start_next_file();
    }

    /// Keeps what was typed in, so that its steps can be shown, and shows a few at once.
    fn ended(&mut self, typed: Typed, steps: usize) {
        self.runs += 1;
        let past = Rc::new(Past { id: self.runs, start: typed.start, lines: typed.lines, steps });
        self.news.push(News::Ran { id: past.id, steps });
        self.past.push_back(past.clone());
        if self.past.len() > MOST_PAST {
            self.past.pop_front();
        }
        // One step is what was typed in, and the stack. Both can be seen already.
        if (2..=FEW_STEPS).contains(&steps) {
            self.start_steps(past, 0);
        }
    }
}

impl Start {
    fn machine(&self) -> Machine {
        Session { stack: self.stack.clone(), functions: self.functions.clone() }.start(self.program.clone())
    }
}

impl Typed {
    /// The part of what was printed that wasn't shown before going back.
    fn not_shown(&mut self, printed: &str) -> String {
        let repeated = self.shown.saturating_sub(self.printed);
        self.printed += printed.chars().count();
        self.shown = self.shown.max(self.printed);
        printed.chars().skip(repeated).collect()
    }
}

impl Running {
    fn go_on(&mut self, steps: usize) -> Result<Progress, Error> {
        if matches!((&self.goal, &self.work), (Goal::End, Work::File(..))) {
            return self.machine.run(steps);
        }
        for _ in 0..steps {
            if self.machine.wants_line() {
                // One that it was given before, or a new one.
                let line = match &mut self.work {
                    Work::File(..) => None,
                    Work::Typed(typed) => typed.lines.get(typed.asked).cloned().inspect(|_| typed.asked += 1),
                    Work::Steps { lines, .. } => match lines.pop_front() {
                        None => return Ok(Progress::Done), // it was stopped here
                        line => line,
                    },
                };
                match line {
                    Some(line) => self.machine.give_line(line.as_deref()),
                    None => return Ok(Progress::WantsLine),
                }
            }
            if self.has_reached_goal() {
                match &mut self.work {
                    Work::Steps { to, seen, .. } => {
                        seen.push(self.machine.line());
                        if self.machine.changes() == *to {
                            return Ok(Progress::Done);
                        }
                        self.goal = Goal::Step(self.machine.changes() + 1);
                    }
                    // At the end there is nothing left to pause before.
                    _ if self.machine.line().next.is_empty() => {}
                    _ => {
                        self.paused = true;
                        return Ok(Progress::More);
                    }
                }
            }
            if let Progress::Done = self.machine.run(1)? {
                return Ok(Progress::Done);
            }
        }
        Ok(Progress::More)
    }

    fn has_reached_goal(&self) -> bool {
        let reached = match &self.goal {
            Goal::End => false,
            Goal::Step(step) => self.machine.changes() >= *step,
            Goal::Over(from, left) => self.machine.changes() > *from && self.machine.has_reached(left),
        };
        reached && self.machine.is_settled()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::examples::{EXAMPLES, FIRST_TRIES};

    /// Goes on until the work is done. Returns what was printed, and any errors.
    fn finish(workspace: &mut Workspace, mut status: Status) -> (String, Vec<String>) {
        let (mut printed, mut errors) = (String::new(), Vec::new());
        loop {
            for news in workspace.news.drain(..) {
                match news {
                    News::Printed(text) => printed.push_str(&text),
                    News::Failed { message, .. } => errors.push(message),
                    _ => {}
                }
            }
            status = match status {
                Status::Busy => workspace.go_on(10_000),
                Status::WantsLine => workspace.give_line(Some("Ada")),
                Status::Paused => workspace.step(),
                _ => return (printed, errors),
            };
        }
    }

    fn run(workspace: &mut Workspace, code: &str) -> Vec<String> {
        let status = workspace.run(code);
        finish(workspace, status).1
    }

    fn load(workspace: &mut Workspace, name: &str) {
        let status = workspace.load(name);
        assert!(finish(workspace, status).1.is_empty(), "{name}");
    }

    #[test]
    fn every_example_loads_and_its_lines_work() {
        for example in EXAMPLES {
            let mut workspace = Workspace::default();
            load(&mut workspace, example.name);
            assert!(workspace.is_loaded(example.name) && workspace.stack().is_empty());
            let (title, summary) = example.title_and_summary();
            assert!(!title.is_empty() && !summary.is_empty() || example.name == "patterns.ry" || example.name == "nat.ry", "{}", example.name);
            for code in example.tries {
                let errors = run(&mut workspace, code);
                // This one is there to show an error.
                assert_eq!(errors.is_empty(), *code != "120 grade @", "{code}: {errors:?}");
            }
        }
    }

    #[test]
    fn the_first_lines_work() {
        let mut workspace = Workspace::default();
        for code in &FIRST_TRIES[..FIRST_TRIES.len() - 1] {
            assert!(run(&mut workspace, code).is_empty(), "{code}");
        }
        assert_eq!(workspace.stack(), ["5", "25", "25", "( 10 )"]);
        // The last one shows what a missing arm looks like.
        assert!(run(&mut workspace, FIRST_TRIES.last().unwrap())[0].contains("does not cover"));
    }

    /// Where a call finds each function.
    fn found(workspace: &Workspace) -> Vec<(String, Place)> {
        workspace.environment().into_iter().flat_map(|scope| {
            scope.functions.into_iter().filter(|known| !known.covered).map(move |known| (known.name, scope.place))
        }).collect()
    }

    #[test]
    fn unloading_brings_back_what_was_there() {
        let mut workspace = Workspace::default();
        load(&mut workspace, "basics.ry");
        load(&mut workspace, "text.ry"); // it has an `onto` of its own
        assert!(found(&workspace).contains(&("onto".into(), Place::File("text.ry"))));
        workspace.unload("text.ry");
        assert!(found(&workspace).contains(&("onto".into(), Place::File("basics.ry"))));
        assert!(run(&mut workspace, "(1 2 3) reverse @").is_empty());
        assert_eq!(workspace.stack(), ["( 3 2 1 )"]);
        workspace.unload("basics.ry");
        assert!(found(&workspace).is_empty());
        assert!(run(&mut workspace, "1 2 swap @")[0].contains("no function called `swap`"));
        assert_eq!(workspace.stack(), ["( 3 2 1 )"], "a mistake changes nothing");
    }

    #[test]
    fn files_bring_and_take_what_they_need() {
        let mut workspace = Workspace::default();
        load(&mut workspace, "notes.ry");
        assert!(workspace.is_loaded("basics.ry"));
        workspace.unload("basics.ry");
        assert!(!workspace.is_loaded("notes.ry"));
    }

    #[test]
    fn what_was_typed_in_stays() {
        let mut workspace = Workspace::default();
        assert!(run(&mut workspace, "( a b swap @ -> mine ) -> @").is_empty());
        load(&mut workspace, "basics.ry");
        assert!(run(&mut workspace, "1 2 swap @").is_empty());
        assert_eq!(workspace.stack(), ["mine"]);
        workspace.unload("basics.ry");
        assert_eq!(found(&workspace), [("swap".to_string(), Place::Typed)]);
    }

    #[test]
    fn stopping_and_unfinished_code() {
        let mut workspace = Workspace::default();
        assert_eq!(workspace.run("1 (2"), Status::Unfinished);
        assert!(run(&mut workspace, "1 ( f @ -> f @ ) -> @").is_empty());
        assert_eq!(workspace.run("2 f @"), Status::Busy);
        assert_eq!(workspace.go_on(10_000), Status::Busy);
        assert_eq!(workspace.load("basics.ry"), Status::Busy, "one thing at a time");
        assert_eq!(workspace.stop(), Status::Ready);
        assert_eq!(workspace.stack(), ["1"]);
        let status = workspace.run("{name? } ! @ line ! @");
        assert_eq!(finish(&mut workspace, status).0, "name? ");
        assert_eq!(workspace.stack(), ["1", "{Ada}"]);
    }

    /// Goes on until it pauses, wants a line, or ends. Returns the steps that were shown.
    fn wait(workspace: &mut Workspace, mut status: Status) -> (Status, Vec<(usize, usize)>) {
        while status == Status::Busy {
            status = workspace.go_on(7);
        }
        let steps = workspace.news.iter().filter_map(|news| match news {
            News::Steps { from, lines, .. } => Some((*from, lines.len())),
            _ => None,
        }).collect();
        (status, steps)
    }

    fn at(workspace: &Workspace) -> (usize, String) {
        let (step, line) = workspace.position().expect("it is paused");
        (step, format!("{} [{}] {}", line.before, line.next, line.after).trim().to_string())
    }

    const FACTORIAL: &str = "( n f @ ; 0 -> 1 ; . -> n n 1 - @ f @ * @ ) -> @";

    #[test]
    fn stepping_forward_and_back() {
        let mut workspace = Workspace::default();
        run(&mut workspace, FACTORIAL);
        let status = workspace.step_through("2 f @ 1 + @");
        assert_eq!(wait(&mut workspace, status).0, Status::Paused);
        assert_eq!(at(&workspace), (0, "2 [f @] 1 + @".into()));
        let status = workspace.step();
        wait(&mut workspace, status);
        assert_eq!(at(&workspace), (1, "2 2 1 [- @] f @ * @ 1 + @".into()));
        assert!(workspace.stack().is_empty(), "nothing changes before the end");
        let status = workspace.go_to(0);
        wait(&mut workspace, status);
        let status = workspace.step_over();
        wait(&mut workspace, status);
        assert_eq!(at(&workspace), (7, "2 1 [+ @]".into()));
        let status = workspace.go_to(3);
        wait(&mut workspace, status);
        assert_eq!(at(&workspace), (3, "2 1 1 1 [- @] f @ * @ * @ 1 + @".into()));
        let status = workspace.finish();
        // Steps 0 to 8 are shown without asking.
        assert_eq!(wait(&mut workspace, status), (Status::Ready, vec![(0, 9)]));
        assert_eq!(workspace.stack(), ["3"]);
        // The last step ends the program by itself.
        let status = workspace.step_through("1 + @");
        wait(&mut workspace, status);
        let status = workspace.step();
        assert_eq!(wait(&mut workspace, status).0, Status::Ready);
        assert_eq!(workspace.stack(), ["4"]);
    }

    #[test]
    fn going_back_does_not_repeat_lines_or_printing() {
        let mut workspace = Workspace::default();
        let status = workspace.step_through("{name? } ! @ line ! @ {hi } ! @ ! @");
        wait(&mut workspace, status);
        let status = workspace.step();
        wait(&mut workspace, status);
        let status = workspace.step();
        assert_eq!(wait(&mut workspace, status).0, Status::WantsLine);
        let status = workspace.give_line(Some("Ada"));
        wait(&mut workspace, status);
        assert_eq!(at(&workspace).0, 2);
        let status = workspace.step();
        wait(&mut workspace, status);
        let status = workspace.go_to(0);
        wait(&mut workspace, status);
        assert_eq!(at(&workspace).0, 0);
        let status = workspace.finish();
        let (printed, errors) = finish(&mut workspace, status);
        assert_eq!((printed.as_str(), errors.len()), ("name? hi Ada", 0));
    }

    #[test]
    fn steps_of_programs_that_ended() {
        let mut workspace = Workspace::default();
        run(&mut workspace, FACTORIAL);
        // A long one waits to be asked, and gives a part at a time.
        let status = workspace.run("100 f @");
        assert_eq!(wait(&mut workspace, status), (Status::Ready, vec![]));
        let Some(&News::Ran { id, steps }) = workspace.news.last() else { panic!("it has ended") };
        assert_eq!(steps, 301);
        for (from, lines) in [(0, 100), (202, 100), (250, 52), (301, 1)] {
            workspace.news.clear();
            let status = workspace.show_steps(id, from);
            assert_eq!(wait(&mut workspace, status), (Status::Ready, vec![(from, lines)]));
        }
        assert_eq!(workspace.show_steps(id, 302), Status::Ready);
        assert_eq!(workspace.show_steps(99, 0), Status::Ready);
        // One that failed, and one that was stopped.
        workspace.news.clear();
        let status = workspace.run("1 1 + @ 1 + @ x + @");
        assert_eq!(wait(&mut workspace, status), (Status::Ready, vec![(0, 3)]));
        workspace.news.clear();
        let status = workspace.run("1 1 + @ 1 + @ line ! @ 5 f @");
        assert_eq!(wait(&mut workspace, status).0, Status::WantsLine);
        let status = workspace.stop();
        assert_eq!(wait(&mut workspace, status), (Status::Ready, vec![(0, 3)]));
        assert_eq!(workspace.stack().len(), 1, "only the first one was finished");
    }

    #[test]
    fn the_environment_while_stepping() {
        let mut workspace = Workspace::default();
        load(&mut workspace, "basics.ry");
        run(&mut workspace, "( a mine @ ; 0 -> 1 ; . -> a ) -> @");
        let places = |workspace: &Workspace| -> Vec<(Place, String)> {
            workspace.environment().into_iter().filter(|scope| !matches!(scope.place, Place::File(_)))
                .map(|scope| (scope.place, scope.functions.iter().map(|known| known.name.as_str()).collect::<Vec<_>>().join(" "))).collect()
        };
        assert_eq!(workspace.environment()[0].functions[0].definition, "( a mine @\n; 0 -> 1\n; . -> a\n) -> @");

        let status = workspace.step_through("( a swap @ -> a ) -> @ 1 (2 ( x inner @ -> x ) -> @ inner @) @");
        wait(&mut workspace, status);
        assert_eq!(places(&workspace), [(Place::Typed, "mine".into())]);
        let status = workspace.step();
        wait(&mut workspace, status);
        assert_eq!(places(&workspace), [(Place::Program, "swap".into()), (Place::Typed, "mine".into())]);
        let covered: Vec<_> = workspace.environment().into_iter().flat_map(|scope| scope.functions)
            .filter(|known| known.covered).map(|known| known.name).collect();
        assert_eq!(covered, ["swap"], "the one in basics.ry");
        let status = workspace.step();
        wait(&mut workspace, status);
        assert_eq!(places(&workspace)[0], (Place::List, "inner".into()));
        // Stopping leaves what was there before.
        workspace.stop();
        assert_eq!(places(&workspace), [(Place::Typed, "mine".into())]);
    }
}

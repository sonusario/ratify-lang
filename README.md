# Ratify

A small language that is still being designed. Programs are written in postfix order on a
stack, and functions choose what to do by matching patterns.

```
( n factorial @
; 0 -> 1
; . -> n n 1 - @ factorial @ * @
) -> @

5 factorial @
```

Everything stays on the stack until `@` calls what is on top.

## Running it

It needs [Rust](https://rustup.rs) and nothing else. From this folder:

| | |
|---|---|
| `cargo run` | start a REPL |
| `cargo run -- --repl reference/examples/basics.ry` | start one with a file loaded |
| `cargo run -- reference/examples/factorial.ry` | run a file |
| `cargo test --workspace` | run all tests, which takes about a minute |

The web page has the same REPL, with examples to load and unload. It shows the stack and every
function there is, and has a debugger that goes forward and back one call at a time. Its colors say which calls could run
at the same time. It is online at
<https://sonusario.github.io/ratify-lang/>. To run your own, use a web server, because browsers
don't run WebAssembly from a file:

```
python3 -m http.server -d web/site
```

Then open <http://localhost:8000>. After changing the interpreter, an example or the page,
build it again with `web/build.sh`. The built file, `web/site/ratify.wasm`, is kept in the
repository so that the page can be tried without building it.

A push to `main` puts the page online. `.github/workflows/pages.yml` runs all tests and builds it
from the source first, so what is online always comes from the code that is here.

## Reading it

| Folder | What is in it |
|---|---|
| `reference` | the interpreter |
| `reference/examples` | programs in Ratify |
| `web` | the page, and the code between it and the interpreter |
| `notes` | older ideas and notes, and the README from 2024 |
| `archive` | the earlier interpreters |

Two documents go with the interpreter:

- [`reference/WALKTHROUGH.md`](reference/WALKTHROUGH.md) explains the code from the start, in
  the order in which it runs.
- [`reference/DECISIONS.md`](reference/DECISIONS.md) lists what was decided about the syntax,
  and what is still open.

To review the code, follow the walkthrough from chapter to chapter, with the file it names
beside it. For the web page, read `web/src/workspace.rs`, `web/src/lib.rs`,
`web/site/worker.js`, `web/site/sw.js` and `web/site/index.html`, in that order.

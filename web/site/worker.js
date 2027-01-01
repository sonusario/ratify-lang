// Runs the interpreter away from the page, so that the page never freezes.
//
// The page sends { act, text, numbers }, where the last two can be left out. The worker answers with the replies that are
// described in web/src/lib.rs. A program runs for a short while at a time, and in
// between there is a chance for a message such as `stop` to come in.

const SLICE = 30; // milliseconds
const STEPS = 500;

let ratify;     // what the interpreter exports
let turn = 0;   // goes up when something else takes over

const starting = WebAssembly.instantiateStreaming(fetch('ratify.wasm'))
  .catch(() => fetch('ratify.wasm').then(file => file.arrayBuffer()).then(bytes => WebAssembly.instantiate(bytes)))
  .then(({ instance }) => { ratify = instance.exports; });

/** Calls a function of the interpreter, and reads its reply. */
function call(name, text = '', numbers = []) {
  const bytes = new TextEncoder().encode(text);
  const start = ratify.input(bytes.length);
  new Uint8Array(ratify.memory.buffer, start, bytes.length).set(bytes);
  const length = ratify[name](...numbers);
  // The memory may have moved, so look it up again.
  const reply = new Uint8Array(ratify.memory.buffer, ratify.reply_start(), length);
  return JSON.parse(new TextDecoder().decode(reply));
}

/** Goes on until the program is done, wants a line, or something else takes over. */
async function work(reply) {
  const mine = ++turn;
  while (reply.status === 'busy') {
    const until = performance.now() + SLICE;
    const news = reply.news;
    do {
      reply = call('go_on', '', [STEPS]);
      news.push(...reply.news);
    } while (reply.status === 'busy' && performance.now() < until);
    reply.news = news;
    postMessage(reply);
    if (reply.status !== 'busy') return;
    reply = { status: 'busy', news: [] };
    await new Promise(resolve => setTimeout(resolve));
    if (mine !== turn) return;
  }
  postMessage(reply);
}

onmessage = async ({ data: { act, text, numbers } }) => {
  try {
    await starting;
    if (act === 'examples') postMessage(call('examples'));
    else await work(call(act, text, numbers));
  } catch (problem) {
    postMessage({ status: 'broken', news: [], message: String(problem) });
  }
};

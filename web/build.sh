#!/bin/sh
# Builds the page's copy of the interpreter, and puts it in `site`.
#
# It needs Rust's library for WebAssembly, once: rustup target add wasm32-unknown-unknown
set -eu
cd "$(dirname "$0")"

target="${CARGO_TARGET_DIR:-../target}"
# Leave the folders of whoever builds it out of the file.
home="$(cd .. && pwd)"
RUSTFLAGS="--remap-path-prefix=$home=." cargo build --release --package ratify-web --target wasm32-unknown-unknown
cp "$target/wasm32-unknown-unknown/release/ratify_web.wasm" site/ratify.wasm

# The service worker keeps all files of one version together, so a changed file
# has to change the version.
version="$(cd site && cat index.html worker.js ratify.wasm manifest.json icon.svg | sha256sum | cut -c1-12)"
sed -i.old "s/^const VERSION = .*/const VERSION = '$version';/" site/sw.js && rm site/sw.js.old
echo "site is version $version, and ratify.wasm has $(wc -c < site/ratify.wasm) bytes"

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
# has to change the version. It starts with the day, for people.
cd site
version_line="^const VERSION = '[^']*'"
hash="$(cat index.html sw.js worker.js ratify.wasm manifest.json icon.svg | sed "s/$version_line//" | sha256sum | cut -c1-7)"
day="$(git log -1 --format=%cd --date=format:%Y.%m.%d 2>/dev/null || date +%Y.%m.%d)"
version="$day-$hash"
for file in index.html sw.js; do
    sed -i.old "s/$version_line/const VERSION = '$version'/" "$file" && rm "$file.old"
done
echo "site is version $version, and ratify.wasm has $(wc -c < ratify.wasm) bytes"

#!/bin/zsh
# Runs every test: the Rust engine and the Swift app logic.
set -euo pipefail
cd "${0:A:h}/.."
export PATH="$HOME/.rustup/toolchains/stable-aarch64-apple-darwin/bin:$PATH" MACOSX_DEPLOYMENT_TARGET=26.0
(cd engine && cargo build --release -q)
(cd engine && cargo test -q) & engine=$!
(cd app && swift test -q) & app=$!
fail=0
wait $engine || fail=1
wait $app || fail=1
exit $fail

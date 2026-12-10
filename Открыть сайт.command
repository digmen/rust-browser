#!/bin/zsh
cd "$(dirname "$0")"
. ~/.cargo/env
cargo build --release -q && ./target/release/rust-browser

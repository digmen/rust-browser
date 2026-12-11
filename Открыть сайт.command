#!/bin/zsh
# Бета: двойной щелчок — собрать (если нужно) и открыть YouTube в своём браузере.
# Другой сайт: перетащить этот файл в Терминал и дописать адрес.
cd "$(dirname "$0")"
. ~/.cargo/env
(cd jspack && cargo build --release -q --bin jsvm) && (cd layout && cargo build --release -q --bin browser) && ./layout/target/release/browser "${1:-https://www.youtube.com/}"

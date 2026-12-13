#!/bin/bash
# Собрать (если нужно) и открыть браузер.
#   ./run.sh                      открыть YouTube
#   ./run.sh https://example.com/ открыть другой адрес
# Первая сборка занимает несколько минут, дальше пересобирается только изменённое.
cd "$(dirname "$0")" || exit 1

fail() { echo; echo "ОШИБКА: $1"; [ -n "$2" ] && echo "$2"; exit 1; }

# Rust может быть не в PATH (двойной щелчок по .command запускает чистую оболочку)
[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
command -v cargo >/dev/null 2>&1 || fail "не найден Rust (команда cargo)." "Установите его: https://rustup.rs , затем запустите снова."

URL="${1:-https://www.youtube.com/}"

# Интернет нужен для живых сайтов; для адресов своей машины он не обязателен, поэтому только предупреждаем.
case "$URL" in
  http://localhost*|http://127.0.0.1*|file://*) ;;
  *) curl -s -m 5 -o /dev/null https://www.google.com/ 2>/dev/null \
       || echo "Предупреждение: нет связи с интернетом. Сайт, скорее всего, не откроется (проверьте Wi-Fi)." ;;
esac

# Для запуска у себя: без полного LTO (сборка в несколько раз короче) и без потока предупреждений компилятора.
# Скорость самого движка чуть ниже, чем у релизной сборки; для замеров используйте сборку из GitHub (full=true).
export CARGO_PROFILE_RELEASE_LTO="${CARGO_PROFILE_RELEASE_LTO:-off}"
export RUSTFLAGS="${RUSTFLAGS:--Awarnings}"

echo "Сборка движка (jspack)…"
(cd jspack && cargo build --release -q --bin jsvm) \
  || fail "не собрался движок JavaScript (jspack)." "Текст ошибки выше. Если пишет про сеть при загрузке пакетов, проверьте интернет и запустите снова."
echo "Сборка окна (layout)…"
(cd layout && cargo build --release -q --bin browser) \
  || fail "не собралось окно браузера (layout)." "Текст ошибки выше."

echo "Открываю $URL"
exec ./layout/target/release/browser "$URL"

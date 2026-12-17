#!/bin/bash
# Открыть браузер.
#   ./run.sh                      открыть YouTube
#   ./run.sh https://example.com/ открыть другой адрес
# По умолчанию берётся готовая сборка главной ветки с GitHub (нужна программа gh с входом), на этом компьютере ничего не собирается.
# Нет gh — собирается здесь (первый раз несколько минут). Собрать из своих исходников: RB_BUILD_LOCAL=1 ./run.sh
cd "$(dirname "$0")" || exit 1
PATH="$PATH:/opt/homebrew/bin:/usr/local/bin"

fail() { echo; echo "ОШИБКА: $1"; [ -n "$2" ] && echo "$2"; exit 1; }

URL="${1:-https://www.youtube.com/}"

# Интернет нужен для живых сайтов; для адресов своей машины он не обязателен, поэтому только предупреждаем.
case "$URL" in
  http://localhost*|http://127.0.0.1*|file://*) ;;
  *) curl -s -m 5 -o /dev/null https://www.google.com/ 2>/dev/null \
       || echo "Предупреждение: нет связи с интернетом. Сайт, скорее всего, не откроется (проверьте Wi-Fi)." ;;
esac

# ---- готовая сборка с GitHub
if [ -z "$RB_BUILD_LOCAL" ] && command -v gh >/dev/null 2>&1 && gh auth status >/dev/null 2>&1; then
  REPO=digmen/rust-browser
  CACHE="$HOME/.cache/rust-browser/ci-build"
  mkdir -p "$CACHE"
  echo "Смотрю последнюю сборку на GitHub…"
  got=""
  while read -r id sha; do
    [ -n "$id" ] || continue
    if [ -x "$CACHE/$sha/layout/target/release/browser" ]; then got=$sha; break; fi
    echo "Скачиваю сборку ${sha:0:7}…"
    rm -rf "$CACHE/$sha.part"
    if gh run download "$id" -R "$REPO" -n rust-browser-macos -D "$CACHE/$sha.part" 2>/dev/null; then
      chmod +x "$CACHE/$sha.part/layout/target/release/"* "$CACHE/$sha.part/jspack/target/release/jsvm"
      mv "$CACHE/$sha.part" "$CACHE/$sha"; got=$sha; break
    fi
    rm -rf "$CACHE/$sha.part"
  done < <(gh run list -R "$REPO" --workflow build.yml --branch main --status success -L 5 --json databaseId,headSha --jq '.[] | "\(.databaseId) \(.headSha)"' 2>/dev/null)
  # нет связи — берём то, что уже скачано
  [ -n "$got" ] || got=$(ls -t "$CACHE" 2>/dev/null | grep -v part | head -1)
  [ -n "$got" ] && [ -x "$CACHE/$got/layout/target/release/browser" ] \
    || fail "не удалось скачать сборку с GitHub." "Проверьте интернет. Собрать на этом компьютере: RB_BUILD_LOCAL=1 ./run.sh"
  # старые сборки не копим: оставляем две последние
  ls -t "$CACHE" | tail -n +3 | while read -r old; do [ -n "$old" ] && rm -rf "${CACHE:?}/$old"; done
  echo "Открываю $URL (сборка ${got:0:7})"
  RB_JSVM="$CACHE/$got/jspack/target/release/jsvm" exec "$CACHE/$got/layout/target/release/browser" "$URL"
fi

# ---- сборка из исходников
# Rust может быть не в PATH (двойной щелчок по .command запускает чистую оболочку)
[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
command -v cargo >/dev/null 2>&1 || fail "не найден Rust (команда cargo)." "Установите его: https://rustup.rs , затем запустите снова."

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

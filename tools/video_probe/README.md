# Пробник видео (этап 13)

Отдельный маленький проект, не часть основного браузера (свой `[workspace]`, не в общем Cargo workspace).
Вопрос пробника: можно ли раскодировать видео нашими силами и чужими библиотеками с понятной лицензией.
Итог и числа — в `REPORT.md`.

## Состав
- `src/av1.rs` — AV1 через dav1d; `src/vp9.rs` — VP9 через системный libvpx (вызовы вручную, `build.rs` даёт ссылки через pkg-config).
- `src/opus.rs` — Opus из WebM: демукс symphonia (mkv), декод libopus.
- `src/audio.rs` — AAC из MP4 (symphonia), PCM для окна.
- `src/window.rs` — окно winit + softbuffer, звук cpal; запускается только флагом `--window`.
- `src/frame.rs` — общий кадр 4:2:0, `src/ivf.rs` — разбор IVF (AV01 и VP90).
- `make_clips.sh` — тестовые ролики (testsrc 1080p, 10 с, тон 440 Гц) и эталоны ffmpeg. Делается в CI, в git не кладётся.
- `yt_codecs.mjs` — какие кодеки YouTube отдаёт Chrome: читает только типы MSE и itag/mimeType, не сохраняет видео.
- `../../.github/workflows/video-probe.yml` — ручной запуск на `macos-latest`; в артефакт `video-probe-macos-bundle` кладётся бинарник и ролики для запуска окна владельцем.

## Команды
    video-probe av1|vp9 <in.ivf> <ref.yuv> <src.yuv> <w> <h> <out_dir>   # декод 100 кадров, PSNR
    video-probe audio <in.mp4>                                          # AAC
    video-probe opus <in.webm>                                          # Opus (libopus)
    video-probe --window av1|vp9 <in.ivf> <w> <h> <in.mp4|->            # окно, 30 к/с, звук (только на Mac с экраном)

## Запуск на CI
    Actions → video-probe → Run workflow (ветка swarm7/video-probe)

Локально ничего не собирается (правило владельца: сборки только на GitHub).

## Что не сделано в пробнике
- H.264 не декодируется (см. REPORT.md, отдельный абзац).
- Окно на CI не запускается (нет экрана). Режим `--window` собран, но не проверен запуском.
- Синхронизация звука и кадров — грубая (часы звука из счётчика cpal), без ресэмплинга.

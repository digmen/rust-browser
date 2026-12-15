# Пробник видео (этап 13)

Отдельный маленький проект, не часть основного браузера (свой `[workspace]`, не в общем Cargo workspace).
Вопрос пробника: можно ли раскодировать видео нашими силами и чужими библиотеками с понятной лицензией.
Итог и числа — в `REPORT.md`.

## Состав
- `src/` — пробник: `av1` (декод dav1d, PSNR по кадрам), `ivf` (разбор IVF), `audio` (symphonia: MP4 + AAC).
- `make_clips.sh` — тестовые ролики (testsrc 1080p, 10 с, тон 440 Гц) и эталоны ffmpeg. Делается в CI, в git не кладётся.
- `yt_codecs.mjs` — какие кодеки YouTube отдаёт Chrome: читает только типы MSE и itag/mimeType, не сохраняет видео.
- `../../.github/workflows/video-probe.yml` — ручной запуск на `macos-latest`.

## Запуск на CI
    Actions → video-probe → Run workflow (ветка swarm7/video-probe)

Локально ничего не собирается (правило владельца: сборки только на GitHub).

## Что не сделано в пробнике
- H.264 (VideoToolbox) и VP9 (libvpx) в Rust не декодируются: по лицензии и пути интеграции не проверены, см. REPORT.md.
- Окна (winit/softbuffer) нет: CI без экрана. Вместо окна — PGM кадра 0 и PSNR.
- Звук Opus (WebM) декодером не покрыт: symphonia 0.5 его не даёт.
- cpal (вывод звука) не подключён.

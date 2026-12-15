#!/bin/bash
# Тестовые ролики из синтетики testsrc (10 с, 1920x1080, 30 к/с) + тон 440 Гц. Запускается в CI, в git не попадают.
# Использование: make_clips.sh <папка>
set -euo pipefail
OUT="${1:?нужна папка}"
mkdir -p "$OUT"
SRC="testsrc=size=1920x1080:rate=30:duration=10"
TONE="sine=frequency=440:sample_rate=48000:duration=10"
FF="ffmpeg -hide_banner -loglevel error -y"
$FF -f lavfi -i "$SRC" -f lavfi -i "$TONE" -c:v libx264 -preset veryfast -crf 23 -pix_fmt yuv420p -c:a aac -b:a 128k -shortest "$OUT/h264.mp4"
$FF -f lavfi -i "$SRC" -f lavfi -i "$TONE" -c:v libvpx-vp9 -deadline realtime -cpu-used 8 -b:v 3M -pix_fmt yuv420p -c:a libopus -b:a 96k -shortest "$OUT/vp9.webm"
$FF -f lavfi -i "$SRC" -f lavfi -i "$TONE" -c:v libsvtav1 -preset 10 -crf 35 -pix_fmt yuv420p -c:a aac -b:a 128k -shortest "$OUT/av1.mp4"
# Для пробника AV1 переупаковываем без перекодирования в IVF (пробник разбирает только IVF).
$FF -i "$OUT/av1.mp4" -map 0:v:0 -c:v copy -f ivf "$OUT/av1.ivf"
# Эталоны (100 кадров, yuv420p): исходник синтетики и декод AV1 независимым декодером libaom (если он есть в ffmpeg).
$FF -f lavfi -i "$SRC" -frames:v 100 -pix_fmt yuv420p -f rawvideo "$OUT/src100.yuv"
DEC=libaom-av1
if ! ffmpeg -hide_banner -decoders 2>/dev/null | grep -q " libaom-av1 "; then DEC=libdav1d; fi
$FF -c:v "$DEC" -i "$OUT/av1.mp4" -frames:v 100 -pix_fmt yuv420p -f rawvideo "$OUT/ref100.yuv"
echo "ref_decoder=$DEC"
ls -l "$OUT"
# VP9: пакеты из webm переупаковываем в IVF (без перекодирования), эталон — нативный декодер ffmpeg (ffvp9, не libvpx).
$FF -i "$OUT/vp9.webm" -map 0:v:0 -c:v copy -f ivf "$OUT/vp9.ivf"
$FF -c:v vp9 -i "$OUT/vp9.webm" -frames:v 100 -pix_fmt yuv420p -f rawvideo "$OUT/ref_vp9_100.yuv"
# Размеры файлов для отчёта.
ls -l "$OUT/vp9.ivf" "$OUT/ref_vp9_100.yuv"

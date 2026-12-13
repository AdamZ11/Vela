#!/bin/sh
# A Windows-os ffmpeg.exe és ffprobe.exe elkészítése Dockerben; a kimenet a dist/ffmpeg-windows
# mappába kerül (licencekkel). A tároló gyökeréből vagy bárhonnan futtatható:
#   sh tools/ffmpeg/windows-build.sh
set -eu
here=$(cd "$(dirname "$0")" && pwd)
root=$(cd "$here/../.." && pwd)
rm -rf "$root/dist/ffmpeg-windows"
docker build -f "$here/Dockerfile.windows" -o "$root/dist/ffmpeg-windows" "$here"
ls -l "$root/dist/ffmpeg-windows"

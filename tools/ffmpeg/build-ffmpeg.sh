#!/bin/sh
# Az FFmpeg fordítása a configure-flags.txt kapcsolóival (Linuxon és a Windows-keresztfordításban
# is ez fut, a Dockerfile-okból).
#   build-ffmpeg.sh <forrásmappa> <telepítési előtag> [további configure-kapcsolók…]
# FFMPEG_TESZT=1 esetén a configure-flags-teszt.txt is bekerül (szintetikus tesztforrások).
set -eu
here=$(cd "$(dirname "$0")" && pwd)
src=$1 prefix=$2
shift 2

# A kapcsolók a fájlokból, megjegyzések (#) nélkül.
flags() { sed -e 's/#.*//' "$1" | tr -s ' \t' '\n\n' | grep -v '^$'; }
list=$(flags "$here/configure-flags.txt")
if [ "${FFMPEG_TESZT:-}" = 1 ]; then
    list="$list
$(flags "$here/configure-flags-teszt.txt")"
fi
# Biztonsági zár: GPL vagy nonfree nem kerülhet be.
if printf '%s\n' "$list" "$@" | grep -Eq -- '--enable-(gpl|nonfree|version3|libx26[45])'; then
    echo "build-ffmpeg.sh: GPL/nonfree kapcsoló a listában – a Vela csak LGPL ffmpeget szállít" >&2
    exit 1
fi

cd "$src"
# shellcheck disable=SC2086 # a lista szóközmentes elemei szándékosan szóródnak szét
./configure --prefix="$prefix" --extra-version=vela $list "$@" \
    || { tail -n 60 ffbuild/config.log >&2; exit 1; }
make -j"$(nproc)"
make install
# Szerepel-e mégis bármi GPL-es? (a configure csendben kihagyja a GPL-es részeket)
grep -q 'CONFIG_GPL 0' config.h

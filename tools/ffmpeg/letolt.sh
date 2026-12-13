#!/bin/sh
# Forrás letöltése és ellenőrzése a rögzített SHA-256-tal (csak Docker-buildben fut).
#   letolt.sh <url> <sha256> <kimeneti fájl>
set -eu
curl -fsSL --retry 3 -o "$3" "$1"
echo "$2  $3" | sha256sum -c -

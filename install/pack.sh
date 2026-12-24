#!/usr/bin/env bash
# Puts together everything that a GitHub release offers for download.
# Usage: install/pack.sh <folder with a folder for each system> <output folder>
set -euo pipefail
programs=$1
output=$2
scripts=$(dirname "$0")
mkdir -p "$output"
for folder in "$programs"/*-*; do
  system=$(basename "$folder")
  chmod +x "$folder"/ripen*
  case "$system" in
    win32-*) zip -qj "$output/ripen-$system.zip" "$folder/ripen.exe" ;;
    *) tar czf "$output/ripen-$system.tar.gz" -C "$folder" ripen ;;
  esac
done
cp "$scripts/install.sh" "$scripts/install.ps1" "$output"
cd "$output" && sha256sum -- * >SHA256SUMS

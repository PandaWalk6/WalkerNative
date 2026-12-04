#!/bin/bash
# Engineer PB: makes one of PB's own cache folders from the shared bench cache, so that PB's runs never write into
# another engineer's cache: small files that are appended to in place are COPIED; files that are only ever replaced
# whole (write-then-rename: translations, the library file, stored blobs, image dlls) are HARD-LINKED (no copy, and a
# replacement in PB's folder leaves the shared file as it was). Read-only on the source.
#   bash make-cache.sh <new folder> [--no-library] [--no-blobs] [--no-shaders]
# Heavy (walks the translations): run it through safe-build.ps1.
set -e
src=/e/crash/victory-scarlett-5080-runs/cache-async-study
dst="$1"; shift
lib=1; blobs=1; shaders=1
for a in "$@"; do
  case "$a" in --no-library) lib=0;; --no-blobs) blobs=0;; --no-shaders) shaders=0;; *) echo "unknown $a"; exit 2;; esac
done
[ -e "$dst" ] && { echo "$dst exists: not touched"; exit 3; }
mkdir -p "$dst/pipelines"
for f in known-pipelines.bin known-shaders.bin early-pipelines.txt slow-pipelines.txt warm-done.txt warm-bad.txt; do
  [ -f "$src/pipelines/$f" ] && cp "$src/pipelines/$f" "$dst/pipelines/$f"
done
[ $lib = 1 ] && ln "$src/pipelines/host-pipelines.bin" "$dst/pipelines/host-pipelines.bin"
[ $blobs = 1 ] && cp -al "$src/pipelines/static-sampler-blobs-v1" "$dst/pipelines/static-sampler-blobs-v1"
[ $shaders = 1 ] && cp -al "$src/shaders" "$dst/shaders"
[ -d "$src/images" ] && cp -al "$src/images" "$dst/images"
echo "made $dst: library $lib, blobs $blobs, shaders $shaders"
ls -la "$dst/pipelines"

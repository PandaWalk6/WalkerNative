#!/bin/bash
# rt/make-cache.sh <name> (engineer RT1; after PB's tools\pb\make-cache.sh): one of RT1's own cache folders,
# E:\crash\victory-scarlett-5080-runs\rays-caches\<name>, from the shared bench cache, so that rays runs never write
# into another engineer's cache. Files appended to in place are COPIED; files only ever replaced whole
# (write-then-rename: translations, the library file, image dlls) are HARD-LINKED. The unordered static-sampler blob
# folder is left out (under VICTORY_SAMPLER_ORDER=1 it is never read). Read-only on the source.
# Heavy (walks the translations): run it through safe-build.ps1.
set -e
src=/e/crash/victory-scarlett-5080-runs/cache-async-study
[ -z "$1" ] && { echo "usage: make-cache.sh <name>"; exit 2; }
dst=/e/crash/victory-scarlett-5080-runs/rays-caches/$1
[ -e "$dst" ] && { echo "$dst exists: not touched"; exit 3; }
mkdir -p "$dst/pipelines"
for f in known-pipelines.bin known-shaders.bin early-pipelines.txt slow-pipelines.txt; do
  [ -f "$src/pipelines/$f" ] && cp "$src/pipelines/$f" "$dst/pipelines/$f"
done
ln "$src/pipelines/host-pipelines.bin" "$dst/pipelines/host-pipelines.bin"
cp -al "$src/shaders" "$dst/shaders"
[ -d "$src/images" ] && cp -al "$src/images" "$dst/images"
echo "made $dst (book, used and slow lists copied; library, translations, images hard-linked; no blobs; no warm lists)"
ls -la "$dst/pipelines"
wc -l "$dst/pipelines/early-pipelines.txt"

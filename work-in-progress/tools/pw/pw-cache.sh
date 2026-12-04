#!/bin/bash
# pw-cache.sh (PW1, after PB's make-cache.sh): one of PW1's own cache folders, so that PW1's runs never write into
# the shared bench cache. Read-only on the source.
#   bash pw-cache.sh <source cache folder> <new folder>
# Files a run APPENDS to in place (the book: known-pipelines.bin, known-shaders.bin) and the small lists are COPIED.
# Everything a run only ever replaces whole (write a new file, then rename it over the old name: translations
# `victory-pipeline/src/cache.rs:62`, the library `library.rs` save/replace_library, stored blobs `write_atomically`,
# image dlls `victory-loader/src/publish.rs`) is HARD-LINKED: a replacement in the new folder takes a new file there and
# leaves the source's file as it was. Staging files (*.tmp*) are not linked. Heavy (walks the translations): run it
# through safe-build.ps1.
set -e
src="$1"; dst="$2"
[ -d "$src/pipelines" ] || { echo "no cache at $src"; exit 2; }
[ -e "$dst" ] && { echo "$dst exists: not touched"; exit 3; }
mkdir -p "$dst/pipelines"
copied=0
for f in known-pipelines.bin known-shaders.bin early-pipelines.txt slow-pipelines.txt warm-done.txt warm-bad.txt \
         warm-stored.txt static-samplers.txt; do
  if [ -f "$src/pipelines/$f" ]; then cp -p "$src/pipelines/$f" "$dst/pipelines/$f"; copied=$((copied+1)); fi
done
[ -f "$src/pipelines/host-pipelines.bin" ] && ln "$src/pipelines/host-pipelines.bin" "$dst/pipelines/host-pipelines.bin"
for d in "$src"/pipelines/static-sampler-blobs-v1*; do
  [ -d "$d" ] && cp -al "$d" "$dst/pipelines/$(basename "$d")"
done
# The pipeline store (VICTORY_PIPELINE_STORE; blobs only ever written whole by write_atomically, never deleted) is
# hard-linked; the created lists (created-<console>.txt, also written whole) are copied.
for d in "$src"/pipelines/pipeline-store-v1*; do
  [ -d "$d" ] && cp -al "$d" "$dst/pipelines/$(basename "$d")"
done
for f in "$src"/pipelines/created-*.txt; do
  [ -f "$f" ] && { cp -p "$f" "$dst/pipelines/$(basename "$f")"; copied=$((copied+1)); }
done
[ -d "$src/shaders" ] && cp -al "$src/shaders" "$dst/shaders"
[ -d "$src/images" ] && cp -al "$src/images" "$dst/images"
# Staging files of interrupted writers: not ours to share (a writer opens them create-new, so none would be written
# into, but a link to one is no use either).
find "$dst" -name '*.tmp*' -type f -delete
echo "made $dst from $src: $copied small files copied, the rest hard-linked"
echo "source entries not carried over (check):"
ls -A "$src" | grep -v -x -e pipelines -e shaders -e images || true
ls -A "$src/pipelines" | grep -v -x -e known-pipelines.bin -e known-shaders.bin -e early-pipelines.txt \
  -e slow-pipelines.txt -e warm-done.txt -e warm-bad.txt -e warm-stored.txt -e static-samplers.txt \
  -e host-pipelines.bin | grep -v -e '^static-sampler-blobs-v1' -e '^pipeline-store-v1' -e '^created-.*\.txt$' || true
echo "files: source $(find "$src" -type f | wc -l), new $(find "$dst" -type f | wc -l)"
ls -la "$dst/pipelines"

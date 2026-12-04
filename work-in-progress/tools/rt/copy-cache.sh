#!/bin/bash
# rt/copy-cache.sh <src> <dst> (engineer RT3; after RT1's make-cache.sh): a NEW rays cache rays-caches\<dst> from one
# of the rays caches rays-caches\<src>, so a run in another scene never writes into the source (rt-4 serves the demo).
# Files appended to in place (book, used/slow/done/stored lists, sampler list) and the ordered blob folder are COPIED;
# files only ever replaced whole (translations, the library file, image dlls) are HARD-LINKED (RT1's rule).
# Read-only on the source. Heavy (walks the translations): run it through safe-build.ps1.
set -e
[ -z "$2" ] && { echo "usage: copy-cache.sh <src> <dst>"; exit 2; }
R=/e/crash/victory-scarlett-5080-runs/rays-caches
src=$R/$1; dst=$R/$2
[ -d "$src/pipelines" ] || { echo "$src has no pipelines folder"; exit 4; }
[ -e "$dst" ] && { echo "$dst exists: not touched"; exit 3; }
mkdir -p "$dst/pipelines"
for f in "$src"/pipelines/*; do
  b=$(basename "$f")
  if [ "$b" = host-pipelines.bin ]; then ln "$f" "$dst/pipelines/$b"
  elif [ -d "$f" ]; then cp -r "$f" "$dst/pipelines/$b"
  else cp "$f" "$dst/pipelines/$b"; fi
done
cp -al "$src/shaders" "$dst/shaders"
[ -d "$src/images" ] && cp -al "$src/images" "$dst/images"
echo "made $dst from $src (lists, book and blobs copied; library, translations, images hard-linked)"
ls -la "$dst/pipelines"
wc -l "$dst/pipelines/early-pipelines.txt" "$dst/pipelines/warm-done.txt"

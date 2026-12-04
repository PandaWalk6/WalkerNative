#!/bin/bash
# rt/dumpat.sh <label> <frame> <dump folder> (engineer RT1): when the run's capture of <frame> appears, a file `go` in the
# dump folder asks the run (VICTORY_MEMORY_DUMP) to write its arenas of title memory by address once (memory.rs `dump`).
C=/e/crash/victory-scarlett-5080-runs/captures-$1/frame-$2.png
for i in $(seq 1 720); do [ -f "$C" ] && break; sleep 5; done
[ -f "$C" ] && touch "$3/go" && echo "go at $(date +%H:%M:%S) after $C"

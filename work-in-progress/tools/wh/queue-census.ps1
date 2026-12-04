# queue-census.ps1 (WH1): queues one writer-census run on the owner's route through route-run.ps1 (it waits its turn).
#   powershell -File queue-census.ps1 <label> <build> <extra-set-name>
# Sets: before = the census + the off hooks for the census alone + NM1's slots armed every round;
#       after1 = before + the wide copies (views) + the instance stores through the GPU view + the round-32 cached writers
#                and dynamic vertices told for real (whook-3).
#       after2 = after1 with the wide copies over the cached memory too, the third core told, D's fixed region told (whook-4).
param([Parameter(Mandatory, Position = 0)][string]$Label, [Parameter(Mandatory, Position = 1)][string]$Build, [Parameter(Mandatory, Position = 2)][string]$Set)
$at = 'VICTORY_WRITER_CENSUS_AT=0x815509000,0x7d7577000,0x79b3aa000,0x79385c000,0x78dfb0000,0x77348e000,0xc81df0000,0xb72df5000,0xb3a739000,0x7a0340000,0x7a0360000,0x740979000'
$base = "VICTORY_WRITER_CENSUS=all;VICTORY_WRITER_CENSUS_OFF_HOOKS=1;VICTORY_WRITER_CENSUS_TOP=80;VICTORY_WRITER_CENSUS_LINE_S=60;$at"
$extra = switch ($Set) {
    'before' { $base }
    'after1' { "$base;VICTORY_TOLD_COPIES_WIDE=1;VICTORY_TOLD_VIEWS_STORES_GPU=1;VICTORY_TOLD_CACHED_WRITERS=7;VICTORY_TOLD_DYN_VERTS=1" }
    'after2' { "$base;VICTORY_TOLD_COPIES_WIDE=2;VICTORY_TOLD_VIEWS_STORES_GPU=1;VICTORY_TOLD_CACHED_WRITERS=7;VICTORY_TOLD_DYN_VERTS=1;VICTORY_TOLD_POOL_WRITERS=1;VICTORY_TOLD_D_FIXED=1" }
    default { throw "no such set '$Set'" }
}
& powershell -NoProfile -ExecutionPolicy Bypass -File "$PSScriptRoot\..\route-run.ps1" $Label -Build $Build -Extra $extra -Seconds 600

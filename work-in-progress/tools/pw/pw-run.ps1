# pw-run.ps1 (PW1): one route run of the pipeline-wait work, through route-run.ps1 (it waits its turn).
#   powershell -File pw-run.ps1 <label> <build folder> ["<more A=1;B=2>"]
# Every run: its own cache folder pw-caches\<label> (made beforehand by pw-caches.sh from the same snapshot), the 30
# pipelines st-trace1-x-city met for the first time in play treated as unseen (VICTORY_PIPELINE_UNSEEN), pictures
# around their first drops and makings (VICTORY_PIPELINE_CAPTURES; the bench's listed frames off: VICTORY_CAPTURE_FRAMES=1),
# -Seconds 600 (play-3070's most): the score starts 60 s after the scene, so the run reaches ~720 s after the first present (the freezes were at 575-704 s).
param([Parameter(Mandatory, Position = 0)][string]$Label, [Parameter(Mandatory, Position = 1)][string]$Build, [Parameter(Position = 2)][string]$More = '', [string]$AlsoUnseen = '', [string]$CacheName = '', [int]$Seconds = 600)
$runs = 'E:\crash\victory-scarlett-5080-runs'
$cache = "$runs\pw-caches\$(if ($CacheName) { $CacheName } else { $Label })"
if (-not (Test-Path "$cache\pipelines\host-pipelines.bin")) { throw "no cache copy $cache (make it with pw-caches.sh through safe-build)" }
if (Test-Path "$runs\bench-$Label") { throw "bench-$Label exists" }
$list = @(
    '7ce179c7fdc9c5a5+de9dbcece5957319', 'd1732ad58b731d00+ab09a82a5e1983bb', 'e93af2a1cb24976d+598666c5edf8d8a4',
    '800551ed463a1ea2+f04fe5803aac247d', '57f1b81de55c2842', '8b6a067160f4731d+ed4cf75b1a86f1ea',
    '6247aa7ae70687a2+3a1cd80df864ce0f', '5441c3aee419ea20+fcab9e056190a9b1', '334f5feef6b12ef3+4f1c33185e814b96',
    '06b2d0bd63b06150+bf5dfcee4fe3add2', '35403ad433edef51+a7b1defad2c70d19', '8c9e590d8d514087+840649efa58306aa',
    '58c98510770b776b+9c55c65239257fc1', '2c26a682290482d6+8229e2108f3864ad', '44094a03d6d521c5', '18d957e62926ed3e',
    '407eca669212d400', 'cac603776ac95242+aa94c88d8b9b6ae6', '31626bf45985f1e5+15f69c530551c83b',
    '3cc914fda42c295f+f4a9305c4d8b1d67', 'd44428fff7c279dc+efdaf66f8f0ef680', '6090b5a95d346286+32a9fb2d924a94b6',
    '05d7ec82e539d899+d7a330b7c9bbbdf3', '78183989e8b66953+32a9fb2d924a94b6', 'eece02c80dfba6a1+17147b9ff2b40bcf',
    '1558046bfbcd1de7+f349dfc033869c1b', '85013db0b09c878b+94e880a177676f65', '34defc7404df1a0c+c9ad2037b4311fa6',
    '6f94aaa7c59303f7+dc8b1446e5502b01', 'cd34b8dd52ee5c0c'
) -join ','
# -AlsoUnseen (pwait-3 on): new, share:N
if ($AlsoUnseen) { $list += ',' + $AlsoUnseen }
$extra = "VICTORY_CACHE_DIR=$cache;VICTORY_PIPELINE_UNSEEN=$list;VICTORY_CAPTURE=E:/crash/victory-scarlett-5080-runs/captures-$Label;VICTORY_CAPTURE_FRAMES=1;VICTORY_PIPELINE_CAPTURES=40"
if ($More) { $extra += ';' + $More.Trim(';') }
Write-Host "PW1 run $Label on $Build`n  extra: $extra"
& powershell -NoProfile -ExecutionPolicy Bypass -File "$runs\fault-sites\tools\route-run.ps1" $Label -Build $Build -Seconds $Seconds -Extra $extra

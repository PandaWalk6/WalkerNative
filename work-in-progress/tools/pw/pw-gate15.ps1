# pw-gate15.ps1 (PW1): the gate with more workers at a higher priority (lead, 2026-12-04, after pw-store3): pwait-9 (its
# second start: the driver's own cache is warm for it), cache copy store4 (the same state store3 started from: store-x
# after pw-store2), STORE + GATE=all, old waits, VICTORY_PIPELINE_WORKERS=15 and VICTORY_PIPELINE_LOWEST=0 (below normal
# instead of lowest; for the whole run: with GATE=all nothing is made in play, so the extra workers are idle there).
# Short: scored 60 s after the gate's opening (the start-up is what is measured), no pictures.
$more = 'VICTORY_PIPELINE_UNSEEN=none;VICTORY_PIPELINE_STORE=1;VICTORY_SAMPLER_ORDER=1;VICTORY_PIPELINE_GATE=all;VICTORY_PIPELINE_GATE_S=600;VICTORY_PIPELINE_CAPTURES=0;VICTORY_PIPELINE_WORKERS=15;VICTORY_PIPELINE_LOWEST=0'
& powershell -NoProfile -ExecutionPolicy Bypass -File 'E:\crash\victory-scarlett-5080-runs\fault-sites\tools\pw\pw-run.ps1' pw-gate15-x-city pwait-9 $more -CacheName store4 -Seconds 60

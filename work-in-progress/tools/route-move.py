# route-move.py (lead, 2026-12-03): a VICTORY_KEYS_FRAME script that keeps the character MOVING through the city.
# The old city script presses five keys for ~35 frames each between frames 6510 and 6925 and then nothing: the
# character stands for the last two thirds of a 600 s run, and the game goes to its idle camera (seen in
# captures-lead-hk-on16b-x-city frame 16384). The owner asked for a test that moves around more.
#
# Keys (the stand-in pad, gameinput.rs): W/A/S/D left stick, I/J/K/L right stick, Enter = A (run), C = right trigger.
# v1, on foot: run forward all the time; every LEG frames the camera turns for TURN frames, right then left in turn
# (a staircase across the map, so new ground keeps coming). Frame numbers are presents, as in the old script.
# usage: python route-move.py [start] [end] [leg] [turn]     prints the value for VICTORY_KEYS_FRAME
import sys

a = [int(x) for x in sys.argv[1:]]
start, end, leg, turn = (a + [7000, 17500, 280, 18][len(a):])[:4]
old = "6510-6545:S,6605-6635:L,6710-6750:W,6810-6845:D,6890-6925:W"
# (The old five nudges stay only when the route begins after them: under a held W their S and D would stop the run.)
parts = ([old] if start > 6925 else []) + [f"{start}-{end}:W", f"{start}-{end}:Enter"]
f = start + leg
right = True
while f + turn < end:
    parts.append(f"{f}-{f + turn}:{'L' if right else 'J'}")
    right = not right
    f += leg
print(",".join(parts))

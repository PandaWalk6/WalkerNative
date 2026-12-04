# Who calls memcpy/memset for trapped writes (fault book callers.0.bin, 40 frames, 2026-11-28)
Return address read from the stack top at the trap; static function starts (image base 0x140000000).
- constants pool (2738): 0x144d9f200 1325, 0x1400378c0 574, 0x14004c100 260, 0x144e51a90 236, 0x1404f4210 155, unknown 146, 0x144e32330 42
- D/E +64 MiB (218): 0x144f13a50 87, 0x14557b0c0 55, 0x1400792d0 18
- D/E +80 MiB (601): 0x1435a3b80 338, 0x144f13a50 94, 0x14557b0c0 56, 0x144e310f0 36, 0x140c4b900 20
- D/E +96 MiB (640): 0x1435a3b80 388, 0x1400792d0 158, 0x144e310f0 46, 0x140c4b900 20
- D/E +112 MiB (347): 0x1400792d0 296
- D/E +160 MiB (40): 0x144f3f7b0 40 (slab pool)
- outside the buffer (1806): caller not in the game image for 1803 (other DLLs: Bink etc.)
Next hooks for D/E beyond the game's flush helper 0x144e4b670: 0x1435a3b80, 0x1400792d0, 0x144f13a50, 0x14557b0c0, 0x144e310f0.

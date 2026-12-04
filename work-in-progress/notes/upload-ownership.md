# Who marks a texture's staging buffer when its upload ahead finishes (U6, 2026-12-03)

Branch `upfix` (from `chainscan` b4c94cc), worktree `E:\crash\victory-scarlett-5080-runs\candidate-5080-upfix`.
Files: `crates\victory-gpu\src\texture\ahead.rs`, one line of `crates\victory-gpu\src\pool\pages\migrate.rs`.
Build script `fault-sites\tools\upfix-build.sh` (logs `upfix-build.log`, `upfix-test.log`), exe in `upfix-1\`.
Only matters with `VICTORY_UPLOAD_AHEAD=1` (on in every recent run's env.txt).

## 1. The rules as they were (chainscan b4c94cc; line numbers of that commit)

The marks:
- `Staging::uploaded` / `Staging::dirty` (`texture.rs` 76-77): a list records an upload only if not
  (`uploaded && !dirty`) (`texture.rs` 1228).
- What the host copy holds: `Staging::note_held` (`texture.rs` 1745) reads `last` (hash of the bytes last detiled)
  under the `last` lock, then writes `HostTexture::holds` (shared by every staging buffer of that host copy:
  `holds: copy.holds.clone()`, `texture.rs` 2991), `textold::held(serial)` and `pagekinds` records.
  `texture::unchanged` trusts `holds`: a wrong hash there means "the card has these bytes" when it does not.

Who wrote them:
- A list (`upload_from`, `texture.rs` 1080): calls `ahead::listed` (1117), gets the staging buffer (1119), records
  the copy (1293), and at its submission sets `uploaded = true, dirty = false` (1299-1302), refreshes (detile sets
  `dirty = true`, 2333) and calls `note_held` (1322).
- The upload ahead's completion (`ahead.rs` `finish`, 333-340): `uploaded = true, dirty = false, note_held(),
  ahead = DONE`, for every job, unconditionally, whatever happened in between.
- `HostTexture::ahead` (`resource.rs` 1241, made NONE at 3445/3472, each host copy has its own `serial` 3442):
  NONE -> PENDING (`claim` CAS, `ahead.rs` 121); PENDING -> LISTED when the staging buffer does not suit (130);
  NONE -> LISTED (`listed` CAS, 174); PENDING -> DONE (`finish` store, 338). Nothing ever went back to NONE.
- No rule decided who owns the marks while PENDING: after `listed` gave up waiting the state simply stayed PENDING,
  and both the list and the late completion wrote them.

## 2. Paths where a completion lands after a list took the texture over (all verified in the code)

1. `listed` (`ahead.rs` 173-185): waits for the job at most 1000 ms (182), then returns with the state still
   PENDING. The list records its upload; a refresh after that can set `dirty = true` for newer bytes; the late
   `finish` then sets `dirty = false` and notes the newer hash as held although the card never got those bytes.
   The texture stays stale until the title writes its memory again. Every later list that touches the texture
   waits up to 1 s again and is also such a take-over.
2. The gap the reviewer named exists: `claim` sets PENDING at 121, makes the staging buffer (125, may allocate an
   upload buffer), and registers the job in `ON_THEIR_WAY` only at 139. A `listed` in between sees PENDING, finds
   nothing to wait for, returns at once; the list uploads, and the job is still registered and sent: same fault,
   without even a wait. (`claim`'s own "Known" lookup in that gap returns None, so the texture pass also falls
   back to the list: harmless.)
3. `copied_into` (`ahead.rs` 190-198, called from `list.rs` 1414 only with `VICTORY_UPLOAD_AFTER_COPY`): a title
   copy into the texture goes through the same `listed` and the same timeout.
4. A new staging buffer of the same host copy (`staging()` makes one when a lower first level is asked or the old
   one was let go, `texture.rs` 2896-2898, `unstage` 2397): the late completion marks the old Staging object
   (harmless) but its `note_held` overwrites the shared `holds` of the host copy. Covered by the fix because
   ownership is kept per host copy, and every list upload into a host copy goes through `listed` first.
5. A new host copy of the same title texture: new `HostTexture` (new serial, own `ahead`, own `holds`) and a new
   staging buffer (serial differs). The old completion only touches the old objects; `pagekinds::uploaded_at`
   (keyed by address) is a statistics counter only. No fault; covered by tests anyway.
6. `finish` took its jobs out of `ON_THEIR_WAY` by serial (366), not by job. Since a host copy can never have a
   second job, this did not misfire; now by job identity anyway.

## 3. Paths where a job finishes without its bytes having been copied

1. Verified: `Worker::work` (274-277) logs "uploads ahead did not run" on any error of `Worker::copy` (allocator or
   list reset, close, cast, Signal, SetEventOnCompletion) and calls `finish` anyway: the texture was marked
   uploaded and clean and its hash held, so nothing ever uploaded it until its memory changed. "uploads ahead did
   not run" appears in none of the bench logs on this PC (all bench-* searched): never seen happening.
2. An error after `ExecuteCommandLists` (Signal / SetEventOnCompletion) means the copy may still be running when
   `finish` runs. Now treated as not run (the lists upload again: conservative). The worker still reuses its
   allocator next time; that hazard is unchanged (not covered).
3. `drain()` (155-169) giving up after 2000 ms: verified. It changes no state; it is only `flush_for_bake`'s wait
   (`draw.rs` 5126). The slots of the uploads still on their way are flipped when they land, after the bake that
   wanted them: such a bake may sample the stand-in. Counted now, not changed.

Evidence from existing logs (the counters did not exist): the "textures uploaded ahead" line's "the longest" (from
asking to completion) was over 1000 ms in 21 of the last 120 runs (most 2824 ms, `bench-lead-pad-play-x-city`;
2542 ms in `bench-lead-step2-x-city`). So the 1 s wait CAN time out in ordinary runs; whether a list was waiting on
such a texture at that moment is not known. Not proven to be the cause of any wrong texture.

## 4. The fix (rules now)

Two new states of `HostTexture::ahead` (`ahead.rs` 26-52, rules written there):
- TAKEN (4): a list took the texture over. Set by `listed` (`wait_or_take`, `take_over`: CAS PENDING -> TAKEN,
  done while holding the `ON_THEIR_WAY` lock) when its 1 s wait times out with the job still on its way, or when
  it finds the state PENDING with nothing registered (the gap).
- LANDING (5): the completion owns the texture and is marking. `finish` -> `land` -> `landing`: CAS PENDING ->
  LANDING, then the old marks (`uploaded`, `dirty`, `note_held`, called without any lock held), then DONE.
  A list that finds LANDING waits until DONE (bounded at 2 s in all); a take-over cannot happen during the marks.
- A completion that finds TAKEN, or whose copy did not run (`ran == false` from `Worker::work`), marks nothing,
  notes nothing held, and leaves the state LISTED (the lists own it; `there()` is false). It still does all its
  accounting: `BYTES`, the statistics, the waiters' callbacks (slot flips), removal from `ON_THEIR_WAY` (now by job
  identity, `forget`), the wake-up of waiters, `flip_now`.
- `claim` registers its job under the `ON_THEIR_WAY` lock only if the state is still PENDING (`registered`);
  if a list took over in the gap, the asking is turned down and the state becomes LISTED.
- Generation question: a host copy has at most one upload ahead in its life (only NONE -> PENDING asks, nothing
  returns to NONE); a later job of the same title texture is for a new host copy with its own state. So the
  state a completion looks at is always its own job's; no generation counter is needed. Test 4 below checks it.
- Unchanged on purpose: lists keep waiting for a TAKEN job as they did for a PENDING one; `claim` still returns the
  job as Known while it is TAKEN or LANDING (as before, when those were PENDING); `copied_into` logs the same.
- `migrate.rs` 379 compared the state with the raw value 1 (PENDING); it now asks `ahead::on_its_way` (PENDING,
  TAKEN or LANDING), so pages are not moved under a copy that is still running after a take-over.
- Normal path cost: one more relaxed load under the lock `claim` already takes; `finish` does a CAS where it did a
  store, plus one store; `listed`'s CAS is the same instruction (Acquire on x86-64 costs nothing). No new lock.

## 5. Counters (cheap atomics, `OWN` in `ahead.rs`)

Appended to the existing INFO line (printed at the first upload ahead and every 5000th):
`textures uploaded ahead of the lists (VICTORY_UPLOAD_AHEAD=1), since the start: ... waited for by lists;
ownership: A list waits timed out, B taken over before on their way, C completions after a take-over,
D copies that did not run, E drains given up`
- A: list waits that ended after 1 s with the upload still on its way (the fault's trigger).
- B: lists that came between the asking and the registering (the gap), and took over.
- C: completions that arrived after a take-over (each one is a case the old code would have wiped the list's
  marks and noted a wrong held hash, if a newer change was pending).
- D: copies that did not run (the old code recorded them as uploaded).
- E: `drain()` calls that gave up after 2 s.
Each also prints a WARN line `uploads ahead: ...` at its first eight occurrences and then at each power of two,
so a single occurrence is visible without waiting for the next 5000 uploads.

## 6. Tests (`texture::ahead::tests`, all serialized by one test lock)

Without a device (the state machine; `land` is the same function `finish` uses, with a stand-in for the staging
buffer's marks):
- `a_completion_that_owns_its_texture_marks_it`: normal completion; no take-over possible while LANDING.
- `a_completion_after_a_take_over_marks_nothing`: list's marks (uploaded, due again) survive; LISTED; counted.
- `a_copy_that_did_not_run_marks_nothing`: not recorded as uploaded, with or without a take-over.
- `an_old_completion_after_a_take_over_and_a_new_job`: take-over, new host copy's job (same staging stand-in, same
  serial in the list), OLD completion: marks nothing, new job untouched and still listed; new completion marks.
- `a_list_between_the_asking_and_the_registering_takes_over`: the gap; `claim`'s registering then refuses.
- `a_list_waits_for_a_completion_that_marks`: a list waits through LANDING and takes nothing over.
With the D3D12 device (as the two existing tests here: `crate::host::host()` makes one; they return early without):
- `a_late_completion_leaves_the_lists_marks_be`: real job held back, `listed` times out (1 s), list marks it due,
  the job then runs on the copy queue: `dirty` stays true, `holds` stays empty, LISTED, no new upload ahead.
- `a_copy_that_did_not_run_is_not_recorded_as_uploaded`: `drain` gives up (2 s, counted), `finish(.., false)`:
  callbacks run, not uploaded, nothing held, LISTED, off the list, lists do not wait.
Results: see section 8.

## 7. Not covered

- GPU order: a late copy-queue copy can still land on the card after the list's own upload of the same texture
  (no fence between the two queues); both copy from the same staging buffer, so it writes that buffer's contents
  of its moment. If that buffer was being detiled at that moment the texture can be torn until the next upload.
  The marks are now right (the list's `dirty` stands), which brings the next upload; the GPU race itself is not
  fixed.
- A job taken over before the worker even picked it up is still copied (its `refresh` then detiles into the
  list's staging buffer, which only sets `dirty`, harmless). Skipping it would change when slots flip.
- `drain()`'s 2 s give-up is counted, not changed (a bake may sample a stand-in for a slot still on its way).
- A title copy into a texture with an upload ahead on its way waits only with `VICTORY_UPLOAD_AFTER_COPY`.
- Failed copy: the waiters' slot flips still run (as before), so the slot shows the host copy before a list has
  uploaded it (a frame or so of an empty texture instead of a permanently wrong one).
- No game run was made (none allowed). Whether this was the cause of any wrong texture is unproven.

## 8. Results

- Commit `10dc357` on branch `upfix` (local only, not pushed), parent chainscan `b4c94cc`.
- Build through safe-build (`upfix-build.sh`, waited ~behind `lead-mv-split` and `lead-mv-texpar`), diag profile,
  rc 0, 11 warnings as on chainscan7, none in the changed files. `upfix-1\victory.exe` sha256
  `bfee951fafeb6b417842c9840c24533e8f0b5f9fd03f1b4f0e8390a8b618b15a`. Built from the working tree just before the
  commit (the script says "at b4c94cc; dirty: 2"); nothing was changed between the build and the commit.
- Tests (`upfix-test.log`, filter `texture::ahead:: pool::pages::migrate::`): 11 passed, 0 failed, 4.45 s.
  The two device tests have early returns (no device, or a host copy that is not fresh); the 4.45 s total is
  only possible if both ran in full (one waits 1 s in `listed`, the other 2 s in `drain`; the 18 tests of the
  chainscan7 set took 0.97 s), so they ran on the card here. Not separately proven per test.
- No game run (none allowed).

## 9. What to look for in an ordinary run's log (with this build)

- `ownership: A list waits timed out, B taken over before on their way, C completions after a take-over, D copies
  that did not run, E drains given up` at the end of each "textures uploaded ahead of the lists" line; the last
  such line of a run has the run's totals.
- WARN lines starting `uploads ahead:` (first eight of each kind, then powers of two).
- C > 0: the case the old code got wrong happened (a completion after a list took over). The old code then wiped
  the list's marks; the texture stayed stale only if a newer change was pending at that moment, which C cannot
  tell. Expect C <= A: each take-over by a timed-out wait gives one C later; further lists that time out on an
  already taken texture add to A only. B counts take-overs in the gap (no completion follows: the job is given up).
- D > 0: the old code would have left an empty texture marked as filled. E > 0: a bake may have sampled a
  stand-in for a slot whose upload was still on its way.
- All zero over many runs: the fault does not occur in practice on this PC.

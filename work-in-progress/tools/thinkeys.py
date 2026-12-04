"""python thinkeys.py <stacks dump of thinan.py --dump> [--binds N] [--frames-ms X]
Inclusive time (busy / waiting) of the named pieces of the THIN bind path, each over all its call paths, in ms a
frame (the dump's frame ms x threads), us a draw and us a bind; and pairwise "A within B" splits for the tree.
A sample counts for a piece when any of its logical frames (inline frames included) matches the piece's pattern."""
import json, re, sys, argparse, collections

ap = argparse.ArgumentParser()
ap.add_argument("dump"); ap.add_argument("--binds", type=float); ap.add_argument("--draws", type=float)
args = ap.parse_args()
D = json.load(open(args.dump))
N = D["N"]; per = D["frame_ms"] * D["threads"]
draws = args.draws or D["draws"]; binds = args.binds or D.get("binds")
ALLOC = re.compile(r"(RtlAllocateHeap|RtlFreeHeap|RtlReAllocateHeap|RtlpAllocateHeap|RtlpFreeHeap|RtlpLowFragHeap|RtlpFindEntry|RtlpInsertFreeBlock|RtlpCoalesce|HeapAlloc|HeapFree)")

P = collections.OrderedDict([
    ("run", r"thin::Recording::run$"),
    ("translate", r"thin::translate"),
    ("list::execute_indirect (title ExecuteIndirect calls)", r"^victory_gpu::list::execute_indirect$"),
    ("State::dispatch (title Dispatch)", r"draw::State::dispatch$"),
    ("State::dispatch_mesh", r"draw::State::dispatch_mesh$"),
    ("State::draw / draw_indexed", r"draw::State::draw(_indexed)?$"),
    ("list reset / close / recycle", r"HostList::(reset|close)$|list::(recycle|list_reset|list_close)"),
    ("State::bind", r"draw::State::bind$"),
    ("  bind_rest", r"draw::State::bind_rest"),
    ("    tables (inlined, line 2843)", (r"draw::State::bind_rest$", "draw.rs:2843$")),
    ("      build_slots", r"draw::State::build_slots$"),
    ("        make_listed_in", r"make_listed_in"),
    ("          make_twinned (a view made)", r"descriptor::host::make_twinned$"),
    ("            buffer_srv", r"descriptor::host::buffer_srv$"),
    ("            buffer_uav", r"descriptor::host::buffer_uav$"),
    ("          view_at (record -> View)", r"descriptor::view_at$"),
    ("        constant_at (CBV + raw twin)", r"HostHeap::constant_at$"),
    ("        defer_constants", r"HostList::defer_constants$"),
    ("        scratch_held / scratch_at", r"HostList::scratch_(held|at)$"),
    ("        make_at / make_null", r"HostHeap::(make_at|make_null)$"),
    ("        listed_view", r"host::listed_view"),
    ("      readable (all)", r"^victory_gpu::draw::readable$"),
    ("      entry_begin", r"State::entry_begin$"),
    ("      entry_end", r"State::entry_end$"),
    ("      HostHeap::dynamic", r"HostHeap::dynamic$"),
    ("      HostHeap::mirror (direct entries)", r"HostHeap::mirror$"),
    ("    SetPipelineState (bind_rest)", (r"draw::State::bind_rest$", "draw.rs:2819")),
    ("    root_srv_table", r"State::root_srv_table$"),
    ("    root_uav", r"State::root_uav$"),
    ("    Set*Root32BitConstants", (r"draw::State::bind_rest$", "draw.rs:291[57]")),
    ("    early_textures", r"State::early_textures$"),
    ("shadow::find / lookup (any)", r"shadow::(find|lookup)$"),
    ("resource::texture_at (any)", r"resource::texture_at$"),
    ("HostHeap::keep (any)", r"HostHeap::keep$"),
    ("retire_resource (any)", r"host::retire_resource$"),
    ("defer_refresh (any)", r"HostList::defer_refresh$"),
    ("hashbrown reserve_rehash (any)", r"reserve_rehash"),
    ("CreateShaderResourceView (any)", r"CDevice::CreateShaderResourceView$"),
    ("CreateUnorderedAccessView (any)", r"CDevice::CreateUnorderedAccessView$"),
    ("CreateConstantBufferView (any)", r"CDevice::CreateConstantBufferView$"),
    ("CopyDescriptorsSimple (any)", r"CDevice::CopyDescriptorsSimple$"),
    ("COM AddRef/Release (any)", r"CContainedObject::(AddRef|Release)$"),
    ("CreateCommittedResource (any)", r"CDevice::CreateCommittedResource$"),
])
rx = {}
for k, v in P.items():
    if isinstance(v, tuple):
        rx[k] = (re.compile(v[0]), re.compile(v[1]))
    else:
        rx[k] = (re.compile(v), None)

def holds(lst, key):
    r, lr = rx[key]
    for c, nm, ln in lst:
        if r.search(nm) and (lr is None or lr.search(ln or "")):
            return True
    return False

inc = collections.Counter(); incw = collections.Counter()
alloc_in = collections.Counter(); alloc_inw = collections.Counter()
for c, wt, lst in D["stacks"]:
    tag = None
    in_alloc = any(ALLOC.search(x[1]) for x in lst[:25])
    for k in P:
        if holds(lst, k):
            (incw if wt else inc)[k] += c
            if in_alloc:
                (alloc_inw if wt else alloc_in)[k] += c

def ms(c):
    return c / N * per

print(f"{D['frame_ms']:.1f} ms a frame x {D['threads']} threads, {draws:.0f} draws" + (f", {binds:.0f} binds" if binds else "") + f", {N} samples")
print(f"{'piece':52} {'all ms':>7} {'busy':>7} {'wait':>6} {'us/draw':>8} {'us/bind':>8}  {'alloc busy+wait in it':>22}")
for k in P:
    b, w_ = inc[k], incw[k]
    t = ms(b + w_)
    print(f"{k:52} {t:7.2f} {ms(b):7.2f} {ms(w_):6.2f} {1000 * t / draws:8.2f} " + (f"{1000 * t / binds:8.2f}" if binds else "       -") +
          f"  {ms(alloc_in[k]):6.2f} + {ms(alloc_inw[k]):5.2f}")

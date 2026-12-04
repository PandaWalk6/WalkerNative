//! (RT3, hardware ray tracing step 1c) The inline ray-query operations of our own DXIL writer
//! (`shader.rs`: `AllocateRayQuery`, `RayQuery_TraceRayInline`, `RayQuery_Proceed`,
//! `RayQuery_CommitNonOpaqueTriangleHit`, `RayQuery_CommittedStatus`, `RayQuery_CommittedRayT`, an
//! acceleration-structure root SRV and the ray tracing tier 1.1 feature bit):
//!
//! - a compute program made with them passes `dxil.dll`'s validator (when the Windows SDK's is
//!   there; it is the only DXIL validation this tree has: no DXC);
//! - the host's driver makes a pipeline of it, and run on the card against a top level of two
//!   instances of one triangle it answers as DXR says (hits, misses, instance masks, back faces
//!   culled, the ray's extent), when the default adapter has ray tracing tier 1.1;
//! - (`VICTORY_RT3_LIFT_CONTAINER=<file>`, a title container kept outside the tree) the lifted
//!   translation of `CS_RaytraceShadows_Mixed` (`lower::rayquery`) validates and makes a pipeline,
//!   and the translation without the switch has no ray query.

use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::core::Interface;

use super::bitcode::{Attr, Bin, Cast, Term};
use super::host::Host;
use super::shader::{SLOT_TLAS, Shader};
use super::{HostShader, validator};
use crate::native::HwStage;

const THREADS: u32 = 8;
/// `t0` (space 1): per thread twelve dwords: origin xyz, tmin, direction xyz, tmax, mask, flags.
const IN_SLOT: u8 = 0;
/// `u1` (space 1): per thread the committed status and the committed distance's bits.
const OUT_SLOT: u8 = 1;
const RAY_DWORDS: u32 = 12;

/// The test program: each thread traces its ray from the input buffer against `t<SLOT_TLAS>`,
/// commits every candidate (the geometry below is not opaque), and stores the committed status
/// and distance.
fn program() -> Vec<u8> {
    let mut s = Shader::new(false);
    s.threads = Some([THREADS, 1, 1]);
    let e = s.entry;
    let (i32t, rr, void) = (s.t.i32, s.t.res_ret, s.t.void);
    let k0 = s.m.i32(0);
    let tid = s.op(e, "threadId.i32", Attr::ReadNone, i32t, 93, &[k0]);
    let input = s.root_srv_handle(IN_SLOT);
    let out = s.root_uav_handle(OUT_SLOT);
    let tlas = s.root_rtas_handle(SLOT_TLAS);
    let stride = s.m.i32(RAY_DWORDS * 4);
    let base = s.m.bin(e, Bin::Mul, tid, stride);
    let mut w = Vec::new();
    for q in 0..3 {
        let off = s.m.i32(16 * q);
        let byte = s.m.bin(e, Bin::Add, base, off);
        let (undef, mask, align) = (s.m.undef(i32t), s.m.i8(15), s.m.i32(4));
        let r = s.op(e, "rawBufferLoad.f32", Attr::ReadOnly, rr, 139, &[input, byte, undef, mask, align]);
        for c in 0..4 {
            w.push(s.m.extract(e, r, c));
        }
    }
    let mask = s.m.cast(e, Cast::Bitcast, w[8], i32t);
    let flags = s.m.cast(e, Cast::Bitcast, w[9], i32t);
    let q = s.ray_query_allocate(e, 0);
    // (RT4) The query traced once before with the other instances (the mask inverted), to the
    // end: the compare mode traces one query again for each variant; the answers below must be
    // the second trace's alone.
    let ff = s.m.i32(0xFF);
    let inverted = s.m.bin(e, Bin::Xor, mask, ff);
    s.ray_query_trace(e, q, tlas, flags, inverted, [w[0], w[1], w[2]], w[3], [w[4], w[5], w[6]], w[7]);
    let (head0, body0, again) = (s.m.new_block(), s.m.new_block(), s.m.new_block());
    s.m.terminate(e, Term::Br(head0));
    let more0 = s.ray_query_proceed(head0, q);
    s.m.terminate(head0, Term::CondBr(more0, body0, again));
    s.ray_query_commit_triangle(body0, q);
    s.m.terminate(body0, Term::Br(head0));
    s.ray_query_trace(again, q, tlas, flags, mask, [w[0], w[1], w[2]], w[3], [w[4], w[5], w[6]], w[7]);
    let (head, body, done) = (s.m.new_block(), s.m.new_block(), s.m.new_block());
    s.m.terminate(again, Term::Br(head));
    let more = s.ray_query_proceed(head, q);
    s.m.terminate(head, Term::CondBr(more, body, done));
    s.ray_query_commit_triangle(body, q);
    s.m.terminate(body, Term::Br(head));
    let status = s.ray_query_committed_status(done, q);
    let t = s.ray_query_committed_t(done, q);
    let tbits = s.m.cast(done, Cast::Bitcast, t, i32t);
    let eight = s.m.i32(8);
    let at = s.m.bin(done, Bin::Mul, tid, eight);
    let (iu, m3, a4) = (s.m.undef(i32t), s.m.i8(3), s.m.i32(4));
    s.op(done, "rawBufferStore.i32", Attr::NoUnwind, void, 140, &[out, at, iu, status, tbits, iu, iu, m3, a4]);
    s.m.terminate(done, Term::Ret);
    s.finish()
}

fn host_shader(dxil: Vec<u8>) -> HostShader {
    HostShader {
        stage: HwStage::Cs,
        dxil,
        user_data: Vec::new(),
        samplers: Vec::new(),
        static_samplers: Vec::new(),
        root_cbvs: Vec::new(),
        root_srvs: vec![IN_SLOT, SLOT_TLAS],
        root_uavs: vec![OUT_SLOT],
        root_indexed_views: Vec::new(),
        half_views: Vec::new(),
        table_reads: None,
    }
}

/// The container's `SFI0` feature bits.
fn features(dxil: &[u8]) -> u64 {
    let c = crate::dxbc::Container::parse(dxil).expect("container");
    let p = c.part(crate::dxbc::FourCC(*b"SFI0")).expect("SFI0");
    u64::from_le_bytes(p.data[..8].try_into().unwrap())
}

#[test]
fn ray_query_ops_validate_and_ask_for_tier_1_1() {
    let mut dxil = program();
    assert_eq!(features(&dxil) & 0x10_0000, 0x10_0000, "the ray tracing tier 1.1 feature bit");
    match validator::Validator::load(validator::Validator::default_path().as_deref()) {
        Ok(mut v) => v.validate(&mut dxil).expect("dxil.dll rejects the ray-query program"),
        Err(e) => eprintln!("rayquery: no validator ({e}): only the container was checked"),
    }
}

/// One BLAS (a triangle, not opaque), a top level of two instances of it, the program run on
/// eight rays: `[(status, t)]`.
fn run_on_card(host: &Host) -> Result<Vec<(u32, f32)>, String> {
    let err = |e: windows::core::Error| e.message().to_string();
    let dev = &host.device;
    let dev5: ID3D12Device5 = dev.cast().map_err(err)?;
    let shader = host_shader(program());
    let (root, pso) = host.compute_pipeline(&shader)?;
    // Rays: origin, tmin, direction, tmax, mask, flags (0x10: cull back faces).
    let ray = |o: [f32; 3], d: [f32; 3], tmax: f32, mask: u32, flags: u32| -> [u32; 12] {
        [
            o[0].to_bits(), o[1].to_bits(), o[2].to_bits(), 0f32.to_bits(),
            d[0].to_bits(), d[1].to_bits(), d[2].to_bits(), tmax.to_bits(),
            mask, flags, 0, 0,
        ]
    };
    let fwd = [0.0, 0.0, 1.0];
    let rays = [
        ray([0.0, 0.0, -1.0], fwd, 100.0, 0xFF, 0),     // 0 hit instance 0 at 1
        ray([5.0, 0.0, -1.0], fwd, 100.0, 0xFF, 0),     // 1 between them: miss
        ray([0.0, 0.0, -1.0], fwd, 100.0, 0x40, 0),     // 2 instance 0 is mask 0x80: miss
        ray([10.0, 0.0, -2.0], fwd, 100.0, 0x40, 0),    // 3 instance 1 (mask 0x40, at z = 1): t 3
        ray([10.0, 0.0, -2.0], fwd, 100.0, 0x80, 0),    // 4 masked out: miss
        ray([0.0, 0.0, 1.0], [0.0, 0.0, -1.0], 100.0, 0xFF, 0x10), // 5 its back face, culled
        ray([0.0, 0.0, -1.0], fwd, 100.0, 0xFF, 0x10),  // 6 its front face, kept: 1
        ray([0.0, 0.0, -1.0], fwd, 0.5, 0xFF, 0),       // 7 beyond the extent: miss
    ];
    // SAFETY: D3D12 calls with descriptions that outlive them; every resource lives until the
    // fence says the card is done.
    unsafe {
        let make = |heap: D3D12_HEAP_TYPE, size: u64, flags, state| -> Result<ID3D12Resource, String> {
            let mut r: Option<ID3D12Resource> = None;
            dev.CreateCommittedResource(
                &D3D12_HEAP_PROPERTIES { Type: heap, ..Default::default() },
                D3D12_HEAP_FLAG_NONE,
                &D3D12_RESOURCE_DESC {
                    Dimension: D3D12_RESOURCE_DIMENSION_BUFFER,
                    Width: size.max(256),
                    Height: 1,
                    DepthOrArraySize: 1,
                    MipLevels: 1,
                    SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                    Layout: D3D12_TEXTURE_LAYOUT_ROW_MAJOR,
                    Flags: flags,
                    ..Default::default()
                },
                state,
                None,
                &mut r,
            )
            .map_err(err)?;
            r.ok_or_else(|| "no resource".to_string())
        };
        let upload = |words: &[u32]| -> Result<ID3D12Resource, String> {
            let b = make(D3D12_HEAP_TYPE_UPLOAD, (words.len() * 4) as u64, D3D12_RESOURCE_FLAG_NONE, D3D12_RESOURCE_STATE_GENERIC_READ)?;
            let mut p = std::ptr::null_mut();
            b.Map(0, None, Some(&mut p)).map_err(err)?;
            std::ptr::copy_nonoverlapping(words.as_ptr(), p.cast::<u32>(), words.len());
            b.Unmap(0, None);
            Ok(b)
        };
        let uav = D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS;
        // A triangle in z = 0, clockwise seen from -z (left-handed): its front face looks at -z.
        let vertices: Vec<u32> = [-1.0f32, -1.0, 0.0, 0.0, 1.0, 0.0, 1.0, -1.0, 0.0].iter().map(|f| f.to_bits()).collect();
        let vb = upload(&vertices)?;
        let geometry = D3D12_RAYTRACING_GEOMETRY_DESC {
            Type: D3D12_RAYTRACING_GEOMETRY_TYPE_TRIANGLES,
            Flags: D3D12_RAYTRACING_GEOMETRY_FLAG_NONE,
            Anonymous: D3D12_RAYTRACING_GEOMETRY_DESC_0 {
                Triangles: D3D12_RAYTRACING_GEOMETRY_TRIANGLES_DESC {
                    Transform3x4: 0,
                    IndexFormat: DXGI_FORMAT_UNKNOWN,
                    VertexFormat: DXGI_FORMAT_R32G32B32_FLOAT,
                    IndexCount: 0,
                    VertexCount: 3,
                    IndexBuffer: 0,
                    VertexBuffer: D3D12_GPU_VIRTUAL_ADDRESS_AND_STRIDE { StartAddress: vb.GetGPUVirtualAddress(), StrideInBytes: 12 },
                },
            },
        };
        let bottom = D3D12_BUILD_RAYTRACING_ACCELERATION_STRUCTURE_INPUTS {
            Type: D3D12_RAYTRACING_ACCELERATION_STRUCTURE_TYPE_BOTTOM_LEVEL,
            Flags: D3D12_RAYTRACING_ACCELERATION_STRUCTURE_BUILD_FLAG_PREFER_FAST_TRACE,
            NumDescs: 1,
            DescsLayout: D3D12_ELEMENTS_LAYOUT_ARRAY,
            Anonymous: D3D12_BUILD_RAYTRACING_ACCELERATION_STRUCTURE_INPUTS_0 { pGeometryDescs: &geometry },
        };
        let mut bi = D3D12_RAYTRACING_ACCELERATION_STRUCTURE_PREBUILD_INFO::default();
        dev5.GetRaytracingAccelerationStructurePrebuildInfo(&bottom, &mut bi);
        let as_state = D3D12_RESOURCE_STATE_RAYTRACING_ACCELERATION_STRUCTURE;
        let blas = make(D3D12_HEAP_TYPE_DEFAULT, bi.ResultDataMaxSizeInBytes, uav, as_state)?;
        // Two instances: identity, mask 0x80; moved to x + 10, z + 1, mask 0x40. Instance desc
        // dwords 12-13: id | mask << 24, contribution | flags << 24; 14-15: the bottom level.
        let mut instances = Vec::new();
        for (dx, dz, mask, id) in [(0.0f32, 0.0f32, 0x80u32, 7u32), (10.0, 1.0, 0x40, 8)] {
            let t = [1.0f32, 0.0, 0.0, dx, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, dz];
            instances.extend(t.iter().map(|f| f.to_bits()));
            instances.push(id | mask << 24);
            instances.push(0);
            let va = blas.GetGPUVirtualAddress();
            instances.push(va as u32);
            instances.push((va >> 32) as u32);
        }
        let ib = upload(&instances)?;
        let top = D3D12_BUILD_RAYTRACING_ACCELERATION_STRUCTURE_INPUTS {
            Type: D3D12_RAYTRACING_ACCELERATION_STRUCTURE_TYPE_TOP_LEVEL,
            Flags: D3D12_RAYTRACING_ACCELERATION_STRUCTURE_BUILD_FLAG_PREFER_FAST_TRACE,
            NumDescs: 2,
            DescsLayout: D3D12_ELEMENTS_LAYOUT_ARRAY,
            Anonymous: D3D12_BUILD_RAYTRACING_ACCELERATION_STRUCTURE_INPUTS_0 { InstanceDescs: ib.GetGPUVirtualAddress() },
        };
        let mut ti = D3D12_RAYTRACING_ACCELERATION_STRUCTURE_PREBUILD_INFO::default();
        dev5.GetRaytracingAccelerationStructurePrebuildInfo(&top, &mut ti);
        let tlas = make(D3D12_HEAP_TYPE_DEFAULT, ti.ResultDataMaxSizeInBytes, uav, as_state)?;
        let scratch_size = bi.ScratchDataSizeInBytes.max(ti.ScratchDataSizeInBytes);
        let scratch = make(D3D12_HEAP_TYPE_DEFAULT, scratch_size, uav, D3D12_RESOURCE_STATE_UNORDERED_ACCESS)?;
        let input: Vec<u32> = rays.iter().flatten().copied().collect();
        let inb = upload(&input)?;
        let out = make(D3D12_HEAP_TYPE_DEFAULT, u64::from(THREADS) * 8, uav, D3D12_RESOURCE_STATE_UNORDERED_ACCESS)?;
        let readback = make(D3D12_HEAP_TYPE_READBACK, u64::from(THREADS) * 8, D3D12_RESOURCE_FLAG_NONE, D3D12_RESOURCE_STATE_COPY_DEST)?;

        let queue: ID3D12CommandQueue = dev
            .CreateCommandQueue(&D3D12_COMMAND_QUEUE_DESC { Type: D3D12_COMMAND_LIST_TYPE_DIRECT, ..Default::default() })
            .map_err(err)?;
        let alloc: ID3D12CommandAllocator = dev.CreateCommandAllocator(D3D12_COMMAND_LIST_TYPE_DIRECT).map_err(err)?;
        let list: ID3D12GraphicsCommandList4 = dev.CreateCommandList(0, D3D12_COMMAND_LIST_TYPE_DIRECT, &alloc, &pso).map_err(err)?;
        let uav_barrier = || D3D12_RESOURCE_BARRIER {
            Type: D3D12_RESOURCE_BARRIER_TYPE_UAV,
            Flags: D3D12_RESOURCE_BARRIER_FLAG_NONE,
            Anonymous: D3D12_RESOURCE_BARRIER_0 {
                UAV: std::mem::ManuallyDrop::new(D3D12_RESOURCE_UAV_BARRIER { pResource: std::mem::ManuallyDrop::new(None) }),
            },
        };
        list.BuildRaytracingAccelerationStructure(
            &D3D12_BUILD_RAYTRACING_ACCELERATION_STRUCTURE_DESC {
                DestAccelerationStructureData: blas.GetGPUVirtualAddress(),
                Inputs: bottom,
                SourceAccelerationStructureData: 0,
                ScratchAccelerationStructureData: scratch.GetGPUVirtualAddress(),
            },
            None,
        );
        list.ResourceBarrier(&[uav_barrier()]);
        list.BuildRaytracingAccelerationStructure(
            &D3D12_BUILD_RAYTRACING_ACCELERATION_STRUCTURE_DESC {
                DestAccelerationStructureData: tlas.GetGPUVirtualAddress(),
                Inputs: top,
                SourceAccelerationStructureData: 0,
                ScratchAccelerationStructureData: scratch.GetGPUVirtualAddress(),
            },
            None,
        );
        list.ResourceBarrier(&[uav_barrier()]);
        list.SetComputeRootSignature(&root);
        list.SetPipelineState(&pso);
        // Root parameters as `Host::root_signature_for` orders them: user data, then by slot.
        list.SetComputeRootShaderResourceView(1, inb.GetGPUVirtualAddress());
        list.SetComputeRootUnorderedAccessView(2, out.GetGPUVirtualAddress());
        list.SetComputeRootShaderResourceView(3, tlas.GetGPUVirtualAddress());
        list.Dispatch(1, 1, 1);
        list.ResourceBarrier(&[D3D12_RESOURCE_BARRIER {
            Type: D3D12_RESOURCE_BARRIER_TYPE_TRANSITION,
            Flags: D3D12_RESOURCE_BARRIER_FLAG_NONE,
            Anonymous: D3D12_RESOURCE_BARRIER_0 {
                Transition: std::mem::ManuallyDrop::new(D3D12_RESOURCE_TRANSITION_BARRIER {
                    pResource: std::mem::transmute_copy(&out),
                    Subresource: D3D12_RESOURCE_BARRIER_ALL_SUBRESOURCES,
                    StateBefore: D3D12_RESOURCE_STATE_UNORDERED_ACCESS,
                    StateAfter: D3D12_RESOURCE_STATE_COPY_SOURCE,
                }),
            },
        }]);
        list.CopyBufferRegion(&readback, 0, &out, 0, u64::from(THREADS) * 8);
        list.Close().map_err(err)?;
        queue.ExecuteCommandLists(&[Some(list.cast().map_err(err)?)]);
        let fence: ID3D12Fence = dev.CreateFence(0, D3D12_FENCE_FLAG_NONE).map_err(err)?;
        queue.Signal(&fence, 1).map_err(err)?;
        while fence.GetCompletedValue() < 1 {
            if let Err(e) = dev.GetDeviceRemovedReason() {
                return Err(format!("device removed: {}", err(e)));
            }
            std::thread::yield_now();
        }
        let mut p = std::ptr::null_mut();
        readback.Map(0, None, Some(&mut p)).map_err(err)?;
        let words = std::slice::from_raw_parts(p.cast::<u32>(), (THREADS * 2) as usize).to_vec();
        readback.Unmap(0, None);
        Ok(words.chunks(2).map(|w| (w[0], f32::from_bits(w[1]))).collect())
    }
}

#[test]
fn ray_queries_trace_a_host_structure_on_the_card() {
    let Ok(host) = Host::new(false) else {
        eprintln!("rayquery: no hardware device: the card run was skipped");
        return;
    };
    let mut o5 = D3D12_FEATURE_DATA_D3D12_OPTIONS5::default();
    // SAFETY: the query writes the structure of the given size.
    let ok = unsafe {
        host.device.CheckFeatureSupport(D3D12_FEATURE_D3D12_OPTIONS5, (&raw mut o5).cast(), size_of_val(&o5) as u32)
    };
    if ok.is_err() || o5.RaytracingTier.0 < D3D12_RAYTRACING_TIER_1_1.0 {
        eprintln!("rayquery: the device has no ray tracing tier 1.1: the card run was skipped");
        return;
    }
    let got = run_on_card(&host).expect("the card run");
    let status: Vec<u32> = got.iter().map(|g| g.0).collect();
    assert_eq!(status, [1, 0, 0, 1, 0, 0, 1, 0], "committed status per ray (t: {got:?})");
    for (n, t) in [(0, 1.0f32), (3, 3.0), (6, 1.0)] {
        assert!((got[n].1 - t).abs() < 1e-5, "ray {n}: t {} (want {t})", got[n].1);
    }
}

/// `VICTORY_RT3_LIFT_CONTAINER`: the title's `CS_RaytraceShadows_Mixed` container (kept outside the
/// tree: the title's code). Lifted, it validates and the card makes a pipeline of it; unlifted it
/// has no ray query.
#[test]
fn the_shadow_program_lifts_validates_and_makes_a_pipeline() {
    let Some(path) = std::env::var_os("VICTORY_RT3_LIFT_CONTAINER") else {
        eprintln!("rayquery: VICTORY_RT3_LIFT_CONTAINER not set: the lift test was skipped");
        return;
    };
    let container = std::fs::read(&path).expect("the container");
    let plain = super::lower::rayquery::with_lift(false, || super::translate(&container)).expect("unlifted translation");
    assert!(!plain.user_data.iter().any(|u| matches!(u.root, crate::native::RootType::Other(k) if (super::USER_HW_TLAS..super::USER_HW_TLAS + 4).contains(&k))));
    assert_eq!(features(&plain.dxil) & 0x10_0000, 0, "no ray tracing feature without the lift");
    let lifted = super::lower::rayquery::with_lift(true, || super::translate(&container)).expect("lifted translation");
    let why = super::lower::rayquery::last_outcome();
    let words: Vec<_> = lifted
        .user_data
        .iter()
        .filter_map(|u| match u.root {
            crate::native::RootType::Other(k) if (super::USER_HW_TLAS..super::USER_HW_TLAS + 4).contains(&k) => Some((k, u.slot, u.dword)),
            _ => None,
        })
        .collect();
    assert_eq!(words.len(), 2, "two top levels named ({why})");
    assert!(lifted.root_srvs.contains(&SLOT_TLAS) && lifted.root_srvs.contains(&(SLOT_TLAS - 1)), "{why}");
    assert_eq!(features(&lifted.dxil) & 0x10_0000, 0x10_0000);
    eprintln!("rayquery: lifted ({why}); words {words:?}; DXIL {} bytes (unlifted {})", lifted.dxil.len(), plain.dxil.len());
    if let Ok(mut v) = validator::Validator::load(validator::Validator::default_path().as_deref()) {
        v.validate(&mut lifted.dxil.clone()).expect("dxil.dll rejects the lifted program");
        v.validate(&mut plain.dxil.clone()).expect("dxil.dll rejects the unlifted program");
    }
    if let Ok(host) = Host::new(false) {
        host.compute_pipeline(&lifted).expect("the driver refuses the lifted program");
    }
    // (RT4) The compare mode: the walks kept, ours beside them, the counters' root UAV.
    let verify = super::lower::rayquery::with_verify(true, || {
        super::lower::rayquery::with_lift(true, || super::translate(&container))
    })
    .expect("compare-mode translation");
    let why = super::lower::rayquery::last_outcome();
    assert!(verify.root_uavs.contains(&super::SLOT_RT_VERIFY), "the compare counters ({why})");
    assert!(verify.root_srvs.contains(&SLOT_TLAS) && verify.root_srvs.contains(&(SLOT_TLAS - 1)), "{why}");
    eprintln!("rayquery: compare mode ({why}); DXIL {} bytes", verify.dxil.len());
    if let Ok(mut v) = validator::Validator::load(validator::Validator::default_path().as_deref()) {
        v.validate(&mut verify.dxil.clone()).expect("dxil.dll rejects the compare-mode program");
    }
    if let Ok(host) = Host::new(false) {
        host.compute_pipeline(&verify).expect("the driver refuses the compare-mode program");
    }
}

//! Headless check of an offset CBV and a raw SRV over the same GPU-written bytes.
use super::*;
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_R32_TYPELESS;

const ROWS: usize = 30;
const ROW_BYTES: u64 = 16;
const CONSTANT_BYTES: u64 = ROWS as u64 * ROW_BYTES;
const SLOT_BYTES: u64 = 256;

#[derive(Debug, PartialEq, Eq)]
struct OffsetView {
    aligned_offset: u64,
    cbv_bytes: u32,
    rows: u32,
    raw_first_element: u64,
}

fn offset_view(gpu_base: u64, width: u64, offset: u64) -> Option<OffsetView> {
    if gpu_base % ROW_BYTES != 0 || offset % ROW_BYTES != 0 {
        return None;
    }
    let address = gpu_base.checked_add(offset)?;
    let aligned = address - address % SLOT_BYTES;
    let aligned_offset = aligned.checked_sub(gpu_base)?;
    let prefix = address - aligned;
    let cbv_bytes = (prefix + CONSTANT_BYTES).next_multiple_of(SLOT_BYTES);
    if aligned_offset.checked_add(cbv_bytes)? > width {
        return None;
    }
    Some(OffsetView {
        aligned_offset,
        cbv_bytes: cbv_bytes as u32,
        rows: (prefix / ROW_BYTES) as u32,
        raw_first_element: offset / 4,
    })
}

const PRODUCER: &str = r#"
cbuffer Arguments : register(b0) { uint aligned; uint generation; };
RWByteAddressBuffer resident : register(u0);
RWByteAddressBuffer indices : register(u1);
[RootSignature("RootConstants(num32BitConstants=2,b0), UAV(u0), UAV(u1)")]
[numthreads(64,1,1)]
void main(uint lane : SV_GroupIndex) {
    if (lane < 48) {
        uint key = generation * 0x10000u + lane * 0x101u;
        resident.Store4(aligned + lane * 16u,
            uint4(key, ~key, key ^ 0x85b31da7u, key + 0x194bca30u));
    }
    if (lane < 30) {
        indices.Store(lane * 4u, (lane * 7u + generation) % 30u);
    }
}
"#;

const CONSTANT_READER: &str = r#"
cbuffer Arguments : register(b0) { uint outputRow; };
cbuffer Constants : register(b1) { uint4 constants[30 + ROW_BIAS]; };
ByteAddressBuffer indices : register(t0);
RWByteAddressBuffer result : register(u0);
[RootSignature("RootConstants(num32BitConstants=1,b0), DescriptorTable(CBV(b1)), SRV(t0), UAV(u0)")]
[numthreads(30,1,1)]
void main(uint lane : SV_GroupIndex) {
    uint index = indices.Load(lane * 4u);
    result.Store4((outputRow + lane) * 16u, constants[index + ROW_BIAS]);
}
"#;

const RAW_READER: &str = r#"
cbuffer Arguments : register(b0) { uint outputRow; };
ByteAddressBuffer constants : register(t0);
ByteAddressBuffer indices : register(t1);
RWByteAddressBuffer result : register(u0);
[RootSignature("RootConstants(num32BitConstants=1,b0), DescriptorTable(SRV(t0)), SRV(t1), UAV(u0)")]
[numthreads(30,1,1)]
void main(uint lane : SV_GroupIndex) {
    uint index = indices.Load(lane * 4u);
    result.Store4((outputRow + lane) * 16u, constants.Load4(index * 16u));
}
"#;

struct Kernel {
    root: ID3D12RootSignature,
    pso: ID3D12PipelineState,
}

impl Kernel {
    fn compile(device: &ID3D12Device, source: &str) -> Self {
        let code = compile(source, windows::core::s!("main"), windows::core::s!("cs_5_1")).unwrap();
        // SAFETY: the root and code live through pipeline creation.
        unsafe {
            let root = device.CreateRootSignature(0, &code).unwrap();
            let pso = device.CreateComputePipelineState(&D3D12_COMPUTE_PIPELINE_STATE_DESC {
                pRootSignature: std::mem::transmute_copy(&root),
                CS: D3D12_SHADER_BYTECODE { pShaderBytecode: code.as_ptr().cast(), BytecodeLength: code.len() },
                ..Default::default()
            }).unwrap();
            Self { root, pso }
        }
    }

    unsafe fn use_on(&self, list: &ID3D12GraphicsCommandList) {
        // SAFETY: the caller keeps the kernel alive until execution finishes.
        unsafe {
            list.SetComputeRootSignature(&self.root);
            list.SetPipelineState(&self.pso);
        }
    }
}

fn expected(generation: u32, physical_row: u32) -> [u32; 4] {
    let key = generation * 0x10000 + physical_row * 0x101;
    [key, !key, key ^ 0x85b31da7, key + 0x194bca30]
}

#[test]
fn native_offset_cbv_bounds() {
    assert_eq!(offset_view(0x10000, 2048, 256 + 176), Some(OffsetView {
        aligned_offset: 256, cbv_bytes: 768, rows: 11, raw_first_element: 108,
    }));
    assert_eq!(offset_view(0x10000, 768, 48).unwrap().rows, 3);
    assert_eq!(offset_view(0x10000, 768, 144).unwrap().rows, 9);
    assert_eq!(offset_view(0x10000, 512, 16).unwrap().cbv_bytes, 512);
    assert!(offset_view(0x10000, 767, 176).is_none());
    assert!(offset_view(0x10000, 768, 177).is_none());
    assert!(offset_view(0x10010, 768, 0).is_none());
}

#[test]
#[ignore = "requires a native D3D12 adapter"]
fn native_offset_cbv_gpu_producer_matches_staged_and_raw_reads() {
    let host = host().expect("a D3D12 adapter");
    let device = &host.device;
    let offsets = [256 + 48, 1024 + 144, 1792 + 176, 2560 + 240];
    let epochs = 2;
    let arms = 3;
    let output_bytes = offsets.len() as u64 * epochs * arms * CONSTANT_BYTES;
    let resident = host.uav_buffer(4096).unwrap();
    let baseline = host.uav_buffer(512).unwrap();
    let indices = host.uav_buffer(ROWS as u64 * 4).unwrap();
    let result = host.uav_buffer(output_bytes).unwrap();
    let readback = host.read_back_buffer(output_bytes).unwrap();
    let producer = Kernel::compile(device, PRODUCER);
    let staged = Kernel::compile(device, &format!("#define ROW_BIAS 0\n{CONSTANT_READER}"));
    let raw = Kernel::compile(device, RAW_READER);
    // SAFETY: all resources and immutable descriptor slots live through the
    // one waited direct submission. Every dispatch and copy is bounded below.
    unsafe {
        let resident_va = resident.GetGPUVirtualAddress();
        let staged_va = baseline.GetGPUVirtualAddress();
        let views: Vec<_> = offsets.iter().map(|&offset| offset_view(resident_va, 4096, offset).unwrap()).collect();
        let biased: Vec<_> = views.iter().map(|v| {
            Kernel::compile(device, &format!("#define ROW_BIAS {}\n{CONSTANT_READER}", v.rows))
        }).collect();
        let heap: ID3D12DescriptorHeap = device.CreateDescriptorHeap(&D3D12_DESCRIPTOR_HEAP_DESC {
            Type: D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV,
            NumDescriptors: 1 + 2 * offsets.len() as u32,
            Flags: D3D12_DESCRIPTOR_HEAP_FLAG_SHADER_VISIBLE,
            NodeMask: 0,
        }).unwrap();
        let step = device.GetDescriptorHandleIncrementSize(D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV);
        let cpu = |slot: usize| D3D12_CPU_DESCRIPTOR_HANDLE {
            ptr: heap.GetCPUDescriptorHandleForHeapStart().ptr + step as usize * slot,
        };
        let gpu = |slot: usize| D3D12_GPU_DESCRIPTOR_HANDLE {
            ptr: heap.GetGPUDescriptorHandleForHeapStart().ptr + u64::from(step) * slot as u64,
        };
        device.CreateConstantBufferView(Some(&D3D12_CONSTANT_BUFFER_VIEW_DESC {
            BufferLocation: staged_va, SizeInBytes: 512,
        }), cpu(0));
        for (i, v) in views.iter().enumerate() {
            device.CreateConstantBufferView(Some(&D3D12_CONSTANT_BUFFER_VIEW_DESC {
                BufferLocation: resident_va + v.aligned_offset, SizeInBytes: v.cbv_bytes,
            }), cpu(1 + i * 2));
            device.CreateShaderResourceView(&resident, Some(&D3D12_SHADER_RESOURCE_VIEW_DESC {
                Format: DXGI_FORMAT_R32_TYPELESS,
                ViewDimension: D3D12_SRV_DIMENSION_BUFFER,
                Shader4ComponentMapping: D3D12_DEFAULT_SHADER_4_COMPONENT_MAPPING,
                Anonymous: D3D12_SHADER_RESOURCE_VIEW_DESC_0 {
                    Buffer: D3D12_BUFFER_SRV {
                        FirstElement: v.raw_first_element,
                        NumElements: (CONSTANT_BYTES / 4) as u32,
                        StructureByteStride: 0,
                        Flags: D3D12_BUFFER_SRV_FLAG_RAW,
                    },
                },
            }), cpu(2 + i * 2));
        }
        let common = D3D12_RESOURCE_STATE_COMMON;
        let write = D3D12_RESOURCE_STATE_UNORDERED_ACCESS;
        let source = D3D12_RESOURCE_STATE_COPY_SOURCE;
        let dest = D3D12_RESOURCE_STATE_COPY_DEST;
        let cbv = D3D12_RESOURCE_STATE_VERTEX_AND_CONSTANT_BUFFER;
        let srv = D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE;
        let resident_read = source | cbv | srv;
        upcheck::run(host, |list| {
            list.ResourceBarrier(&[
                transition(&resident, common, write), transition(&indices, common, write),
                transition(&baseline, common, dest), transition(&result, common, write),
            ]);
            list.SetDescriptorHeaps(&[Some(heap.clone())]);
            for (i, (&offset, view)) in offsets.iter().zip(&views).enumerate() {
                for epoch in 0..epochs {
                    let generation = (i as u64 * epochs + epoch + 1) as u32;
                    if generation > 1 {
                        list.ResourceBarrier(&[
                            transition(&resident, resident_read, write), transition(&indices, srv, write),
                            transition(&baseline, cbv, dest),
                        ]);
                    }
                    producer.use_on(list);
                    let args = [view.aligned_offset as u32, generation];
                    list.SetComputeRoot32BitConstants(0, 2, args.as_ptr().cast(), 0);
                    list.SetComputeRootUnorderedAccessView(1, resident_va);
                    list.SetComputeRootUnorderedAccessView(2, indices.GetGPUVirtualAddress());
                    list.Dispatch(1, 1, 1);
                    list.ResourceBarrier(&[
                        transition(&resident, write, resident_read), transition(&indices, write, srv),
                    ]);
                    list.CopyBufferRegion(&baseline, 0, &resident, offset, CONSTANT_BYTES);
                    list.ResourceBarrier(&[transition(&baseline, dest, cbv)]);
                    for (arm, (kernel, slot)) in [(&staged, 0), (&biased[i], 1 + 2 * i), (&raw, 2 + 2 * i)].into_iter().enumerate() {
                        kernel.use_on(list);
                        let row = ((u64::from(generation) - 1) * arms + arm as u64) * ROWS as u64;
                        list.SetComputeRoot32BitConstant(0, row as u32, 0);
                        list.SetComputeRootDescriptorTable(1, gpu(slot));
                        list.SetComputeRootShaderResourceView(2, indices.GetGPUVirtualAddress());
                        list.SetComputeRootUnorderedAccessView(3, result.GetGPUVirtualAddress());
                        list.Dispatch(1, 1, 1);
                    }
                }
            }
            list.ResourceBarrier(&[transition(&result, write, source)]);
            list.CopyBufferRegion(&readback, 0, &result, 0, output_bytes);
        }).expect("direct submission and readback");
        let read_range = D3D12_RANGE { Begin: 0, End: output_bytes as usize };
        let mut mapped = std::ptr::null_mut();
        readback.Map(0, Some(&read_range), Some(&mut mapped)).unwrap();
        assert!(!mapped.is_null());
        let words = std::slice::from_raw_parts(mapped.cast::<[u32; 4]>(), output_bytes as usize / 16);
        for (i, view) in views.iter().enumerate() {
            for epoch in 0..epochs {
                let generation = (i as u64 * epochs + epoch + 1) as u32;
                for lane in 0..ROWS {
                    let logical = (lane as u32 * 7 + generation) % ROWS as u32;
                    let want = expected(generation, view.rows + logical);
                    for arm in 0..arms {
                        let row = ((u64::from(generation) - 1) * arms + arm) as usize * ROWS + lane;
                        assert_eq!(words[row], want, "generation {generation}, arm {arm}, index {logical}");
                    }
                }
            }
        }
        readback.Unmap(0, Some(&D3D12_RANGE { Begin: 0, End: 0 }));
        eprintln!("offset CBVs and raw SRVs matched staged copies across {} GPU-produced versions and {} dynamic reads",
            offsets.len() as u64 * epochs, output_bytes / 16);
    }
}

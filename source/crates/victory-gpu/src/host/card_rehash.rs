//! Batch the independent GPU hash updates after a buffer upload.

use super::*;

/// Root constants, input and output GPU addresses, dispatch dimensions, and
/// one padding word so each command starts on an eight-byte boundary.
#[repr(transparent)]
pub(super) struct Command([u32; 14]);

impl Command {
    fn new(constants: [u32; 6], input: u64, hashes: u64, groups: u32) -> Self {
        let mut words = [0; 14];
        words[..6].copy_from_slice(&constants);
        words[6..13].copy_from_slice(&[
            input as u32,
            (input >> 32) as u32,
            hashes as u32,
            (hashes >> 32) as u32,
            groups,
            1,
            1,
        ]);
        Self(words)
    }

    /// SAFETY: the compare pipeline and results buffer are bound to this open list.
    pub(super) unsafe fn direct(&self, list: &ID3D12GraphicsCommandList) {
        let words = &self.0;
        unsafe {
            list.SetComputeRoot32BitConstants(0, 6, words.as_ptr().cast(), 0);
            list.SetComputeRootShaderResourceView(
                1,
                u64::from(words[6]) | (u64::from(words[7]) << 32),
            );
            list.SetComputeRootUnorderedAccessView(
                2,
                u64::from(words[8]) | (u64::from(words[9]) << 32),
            );
            list.Dispatch(words[10], 1, 1);
        }
    }
}

pub(super) fn append(
    batch: &mut Vec<Command>,
    span: &crate::shadow::CardSpan,
    size: u32,
    input: u64,
    hashes: u64,
) {
    let piece_bytes = crate::shadow::card_piece_bytes() as u32;
    let mut done = 0;
    while done < span.pieces {
        let groups = (span.pieces - done).min(D3D12_CS_DISPATCH_MAX_THREAD_GROUPS_PER_DIMENSION);
        batch.push(Command::new(
            [span.first + done, span.skew, size, piece_bytes, 0, 0],
            input,
            hashes,
            groups,
        ));
        done += groups;
    }
}

pub(super) struct Upload {
    buffer: ID3D12Resource,
    data: usize,
    bytes: usize,
}

static FREE: Mutex<Vec<Upload>> = Mutex::new(Vec::new());

pub(super) fn enabled() -> bool {
    #[cfg(feature = "diagnostics")]
    if let Some(on) = crate::ab::pick("VICTORY_CARD_REHASH_INDIRECT") {
        return on;
    }
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED
        .get_or_init(|| std::env::var_os("VICTORY_CARD_REHASH_INDIRECT").is_some_and(|v| v == "1"))
}

fn signature(
    device: &ID3D12Device,
    root: &ID3D12RootSignature,
) -> Option<&'static ID3D12CommandSignature> {
    static SIGNATURE: OnceLock<Option<ID3D12CommandSignature>> = OnceLock::new();
    SIGNATURE.get_or_init(|| {
        let args = [
            D3D12_INDIRECT_ARGUMENT_DESC {
                Type: D3D12_INDIRECT_ARGUMENT_TYPE_CONSTANT,
                Anonymous: D3D12_INDIRECT_ARGUMENT_DESC_0 { Constant: D3D12_INDIRECT_ARGUMENT_DESC_0_1 {
                    RootParameterIndex: 0, DestOffsetIn32BitValues: 0, Num32BitValuesToSet: 6,
                } },
            },
            D3D12_INDIRECT_ARGUMENT_DESC {
                Type: D3D12_INDIRECT_ARGUMENT_TYPE_SHADER_RESOURCE_VIEW,
                Anonymous: D3D12_INDIRECT_ARGUMENT_DESC_0 { ShaderResourceView: D3D12_INDIRECT_ARGUMENT_DESC_0_3 { RootParameterIndex: 1 } },
            },
            D3D12_INDIRECT_ARGUMENT_DESC {
                Type: D3D12_INDIRECT_ARGUMENT_TYPE_UNORDERED_ACCESS_VIEW,
                Anonymous: D3D12_INDIRECT_ARGUMENT_DESC_0 { UnorderedAccessView: D3D12_INDIRECT_ARGUMENT_DESC_0_4 { RootParameterIndex: 2 } },
            },
            D3D12_INDIRECT_ARGUMENT_DESC { Type: D3D12_INDIRECT_ARGUMENT_TYPE_DISPATCH, ..Default::default() },
        ];
        let desc = D3D12_COMMAND_SIGNATURE_DESC {
            ByteStride: size_of::<[u32; 14]>() as u32,
            NumArgumentDescs: args.len() as u32,
            pArgumentDescs: args.as_ptr(),
            NodeMask: 0,
        };
        let mut signature = None;
        // SAFETY: the descriptions are live and match this shader's root parameters.
        match unsafe { device.CreateCommandSignature(&desc, root, &mut signature) } {
            Ok(()) => signature,
            Err(error) => {
                tracing::warn!(%error, "card hash command signature unavailable; recording direct dispatches");
                None
            }
        }
    }).as_ref()
}

/// Returned to the recycler only after this submission's fence completes.
pub(super) fn recycle(upload: Upload) {
    let mut free = FREE.lock().unwrap_or_else(|e| e.into_inner());
    if free.len() < 64 {
        free.push(upload);
    }
}

/// SAFETY: the compare pipeline and results buffer are bound to this open list.
pub(super) unsafe fn record(
    host: &Host,
    list: &ID3D12GraphicsCommandList,
    root: &ID3D12RootSignature,
    commands: &[Command],
) -> Option<Upload> {
    let command_count = u32::try_from(commands.len())
        .ok()
        .filter(|&count| count != 0)?;
    let signature = signature(&host.device, root)?;
    let bytes = size_of_val(commands).next_multiple_of(4096);
    let upload = {
        let mut free = FREE.lock().unwrap_or_else(|e| e.into_inner());
        free.iter()
            .position(|upload| upload.bytes >= bytes)
            .map(|slot| free.swap_remove(slot))
    };
    let upload = if let Some(upload) = upload {
        upload
    } else {
        let (buffer, address) = host.upload_buffer(bytes as u64)?;
        Upload {
            buffer,
            data: address as usize,
            bytes,
        }
    };
    // SAFETY: every command occupies 14 initialized words, the upload can
    // hold them, and the plan keeps it alive and unmodified until completion.
    unsafe {
        std::ptr::copy_nonoverlapping(
            commands.as_ptr().cast::<u8>(),
            upload.data as *mut u8,
            size_of_val(commands),
        );
        list.ExecuteIndirect(
            signature,
            command_count,
            &upload.buffer,
            0,
            None::<&ID3D12Resource>,
            0,
        );
    }
    static BATCHES: AtomicU64 = AtomicU64::new(0);
    let batch = BATCHES.fetch_add(1, Ordering::Relaxed) + 1;
    if batch.is_power_of_two() {
        tracing::info!(
            batch,
            command_count,
            "batched GPU hash updates with indirect dispatch"
        );
    }
    Some(upload)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "requires a hardware D3D12 adapter"]
    fn hardware_batched_card_rehash_matches_direct_dispatches() {
        let host = super::super::host().expect("a D3D12 adapter");
        let work = host.make_card_work().unwrap();
        let bytes = crate::shadow::card_piece_bytes();
        let (input, data) = host.upload_buffer((2 * bytes) as u64).unwrap();
        let direct = [host.uav_buffer(16).unwrap(), host.uav_buffer(16).unwrap()];
        let indirect = [host.uav_buffer(16).unwrap(), host.uav_buffer(16).unwrap()];
        let (readback, values) = host.shared_buffer(64).unwrap();
        // SAFETY: the upload holds two complete, differently filled pieces.
        let gpu = unsafe {
            std::ptr::write_bytes(data, 0x19, bytes);
            std::ptr::write_bytes(data.add(bytes), 0x64, bytes);
            input.GetGPUVirtualAddress()
        };
        let hash_commands = |outputs: &[ID3D12Resource; 2]| {
            std::array::from_fn::<_, 2, _>(|index| {
                // SAFETY: each output holds the hash of one piece.
                let output = unsafe { outputs[index].GetGPUVirtualAddress() };
                Command::new(
                    [0, 0, bytes as u32, bytes as u32, 0, 0],
                    gpu + (index * bytes) as u64,
                    output,
                    1,
                )
            })
        };
        let mut upload = None;
        super::super::upcheck::run(host, |list| {
            // SAFETY: this fresh list has all the compare bindings, and the
            // direct and indirect outputs are distinct. `run` waits for the fence.
            unsafe {
                list.SetComputeRootSignature(&work.root);
                list.SetPipelineState(&work.pso);
                list.SetComputeRootUnorderedAccessView(3, work.differs.0.GetGPUVirtualAddress());
                for command in hash_commands(&direct) {
                    command.direct(list);
                }
                upload = record(host, list, &work.root, &hash_commands(&indirect));
            }
        })
        .unwrap();
        recycle(upload.expect("an indirect dispatch batch"));
        super::super::upcheck::run(host, |list| {
            for (index, resource) in direct.iter().chain(&indirect).enumerate() {
                // SAFETY: the hash buffers and their 16-byte slots are in bounds.
                unsafe { list.CopyBufferRegion(&readback, (16 * index) as u64, resource, 0, 16) };
            }
        })
        .unwrap();
        // SAFETY: both GPU lists finished and the mapping holds all four hashes.
        let values = unsafe { std::slice::from_raw_parts(values, 64) };
        assert_ne!(&values[..16], &values[16..32]);
        assert_eq!(&values[..32], &values[32..]);
    }
}

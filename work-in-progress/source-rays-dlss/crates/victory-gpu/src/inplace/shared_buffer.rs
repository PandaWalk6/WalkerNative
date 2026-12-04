//! Assigns one VRAM tile to each physical page exposed by two title buffers.

use super::{K64, Views};
use std::collections::{BTreeMap, BTreeSet};
use windows::Win32::Graphics::Direct3D12::*;

#[derive(Debug, PartialEq, Eq)]
struct TileRun {
    virtual_tile: u32,
    heap_tile: u32,
    count: u32,
}

pub(super) struct Plan {
    offsets: [u64; 2],
    virtual_tiles: u32,
    physical_tiles: u32,
    shared_tiles: usize,
    runs: Vec<TileRun>,
}

impl Plan {
    fn push(&mut self, heap_tile: u32) -> Option<()> {
        let virtual_tile = self.virtual_tiles;
        self.virtual_tiles = virtual_tile.checked_add(1)?;
        if let Some(run) = self.runs.last_mut()
            && run.heap_tile + run.count == heap_tile
        {
            run.count += 1;
        } else {
            self.runs.push(TileRun {
                virtual_tile,
                heap_tile,
                count: 1,
            });
        }
        Some(())
    }

    fn reserve_tile(&mut self) -> Option<u32> {
        let tile = self.physical_tiles;
        self.physical_tiles = tile.checked_add(1)?;
        Some(tile)
    }

    fn bytes(&self) -> u64 {
        u64::from(self.virtual_tiles) * K64 as u64
    }

    fn allocate(
        &self,
        device: &ID3D12Device,
        queue: &ID3D12CommandQueue,
    ) -> windows::core::Result<(ID3D12Heap, ID3D12Resource)> {
        let desc = super::buffer_desc(self.bytes(), D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS);
        // Leave spare tiles in the heap so a remap can detach the aliases
        // without changing the GPU addresses stored in descriptors.
        let heap_desc = D3D12_HEAP_DESC {
            SizeInBytes: self.bytes(),
            Properties: D3D12_HEAP_PROPERTIES {
                Type: D3D12_HEAP_TYPE_DEFAULT,
                ..Default::default()
            },
            Flags: D3D12_HEAP_FLAG_ALLOW_ONLY_BUFFERS,
            ..Default::default()
        };
        let mut heap: Option<ID3D12Heap> = None;
        let mut buffer: Option<ID3D12Resource> = None;
        // SAFETY: live descriptions and standard D3D12 allocation outputs.
        unsafe {
            device.CreateHeap(&heap_desc, &mut heap)?;
            device.CreateReservedResource(&desc, D3D12_RESOURCE_STATE_COMMON, None, &mut buffer)?;
        }
        let heap = heap.ok_or_else(windows::core::Error::empty)?;
        let buffer = buffer.ok_or_else(windows::core::Error::empty)?;
        let coordinates: Vec<_> = self
            .runs
            .iter()
            .map(|run| D3D12_TILED_RESOURCE_COORDINATE {
                X: run.virtual_tile,
                ..Default::default()
            })
            .collect();
        let sizes: Vec<_> = self
            .runs
            .iter()
            .map(|run| D3D12_TILE_REGION_SIZE {
                NumTiles: run.count,
                ..Default::default()
            })
            .collect();
        let physical: Vec<_> = self.runs.iter().map(|run| run.heap_tile).collect();
        let counts: Vec<_> = self.runs.iter().map(|run| run.count).collect();
        let runs = self.runs.len() as u32;
        // SAFETY: all the computed runs are in the fresh allocated heap and
        // buffer. Each argument array has one entry per run.
        unsafe {
            queue.UpdateTileMappings(
                &buffer,
                runs,
                Some(coordinates.as_ptr()),
                Some(sizes.as_ptr()),
                &heap,
                runs,
                None,
                Some(physical.as_ptr()),
                Some(counts.as_ptr()),
                D3D12_TILE_MAPPING_FLAG_NONE,
            );
        }
        Ok((heap, buffer))
    }

    fn detach(
        &self,
        rig: &mut super::Rig,
        heap: &ID3D12Heap,
        buffer: &ID3D12Resource,
    ) -> windows::core::Result<()> {
        let bytes = self.bytes();
        let scratch = rig.committed(D3D12_HEAP_TYPE_DEFAULT, bytes, D3D12_RESOURCE_STATE_COMMON)?;
        let region = D3D12_TILE_REGION_SIZE {
            NumTiles: self.virtual_tiles,
            ..Default::default()
        };
        let first = D3D12_TILED_RESOURCE_COORDINATE::default();
        // SAFETY: the caller finished older buffer work. All resources are
        // live and cover the complete ranges. Only the mapping changes;
        // the original contents of each view are restored after the split.
        rig.run(|list| unsafe { list.CopyBufferRegion(&scratch, 0, buffer, 0, bytes) })?;
        unsafe {
            rig.queue.UpdateTileMappings(
                buffer,
                1,
                Some(&first),
                Some(&region),
                heap,
                1,
                None,
                Some(&0u32),
                Some(&self.virtual_tiles),
                D3D12_TILE_MAPPING_FLAG_NONE,
            );
        }
        rig.run(|list| unsafe { list.CopyBufferRegion(buffer, 0, &scratch, 0, bytes) })
    }
}

fn physical_page(views: &Views, address: usize) -> Option<(usize, u64)> {
    let (&base, &(bytes, section, offset)) = views.views.range(..=address).next_back()?;
    let within = address - base;
    let page = offset.checked_add(within as u64)?;
    if within.checked_add(K64)? > bytes || page % K64 as u64 != 0 {
        return None;
    }
    Some((section, page))
}

fn plan(views: &Views, buffers: [(usize, usize); 2]) -> Option<Plan> {
    let mut plan = Plan {
        offsets: [0; 2],
        virtual_tiles: 0,
        physical_tiles: 0,
        shared_tiles: 0,
        runs: Vec::new(),
    };
    let mut mapped = BTreeMap::new();
    let mut shared = BTreeSet::new();
    for (index, (base, len)) in buffers.into_iter().enumerate() {
        if len == 0 || base % K64 != 0 || base.checked_add(len).is_none() {
            return None;
        }
        let first = plan.virtual_tiles;
        let earlier_physical = plan.physical_tiles;
        plan.offsets[index] = u64::from(first) * K64 as u64;
        for offset in (0..len).step_by(K64) {
            let tile = if len - offset < K64 {
                // The rounded GPU buffer has padding beyond the title view.
                // Keep that tile private, including the bytes outside len.
                plan.reserve_tile()?
            } else {
                let key = physical_page(views, base + offset)?;
                if let Some(&tile) = mapped.get(&key) {
                    if index == 1 && tile < earlier_physical {
                        shared.insert(tile);
                    }
                    tile
                } else {
                    let tile = plan.reserve_tile()?;
                    mapped.insert(key, tile);
                    tile
                }
            };
            plan.push(tile)?;
        }
    }
    plan.shared_tiles = shared.len();
    (plan.shared_tiles != 0).then_some(plan)
}

#[cfg(feature = "diagnostics")]
pub(super) fn trace(buffers: [(usize, usize); 2]) {
    let Some(plan) = plan(&super::views(), buffers) else {
        tracing::info!(
            first = format_args!("{:#x}", buffers[0].0),
            second = format_args!("{:#x}", buffers[1].0),
            "shared VRAM tile layout needs two fully mapped buffer ranges with whole pages in common"
        );
        return;
    };
    tracing::info!(
        first = format_args!("{:#x}", buffers[0].0),
        second = format_args!("{:#x}", buffers[1].0),
        shared_tiles = plan.shared_tiles,
        virtual_tiles = plan.virtual_tiles,
        physical_tiles = plan.physical_tiles,
        runs = plan.runs.len(),
        "built a shared VRAM tile layout for the two title buffers"
    );
}

#[cfg(feature = "diagnostics")]
mod live {
    use super::*;
    use crate::host::Host;
    use std::sync::{
        OnceLock,
        atomic::{AtomicBool, Ordering},
    };

    // The pair whose overlap and steady-state traffic were verified in the
    // cell. Keep this experiment confined to these exact buffer identities.
    const PAIR: [(usize, usize); 2] = [(0x1000d60000, 0x708000), (0xff1930000, 0xa8c000)];

    struct Backing {
        heap: ID3D12Heap,
        buffer: ID3D12Resource,
        plan: Plan,
        sections: BTreeSet<usize>,
        split: AtomicBool,
        needs_split: AtomicBool,
    }

    static BACKING: OnceLock<Option<Backing>> = OnceLock::new();

    pub(crate) fn card(host: &Host, start: u64, len: u64) -> Option<(ID3D12Resource, u64)> {
        let index = PAIR
            .iter()
            .position(|&(base, bytes)| (base as u64, bytes as u64) == (start, len))?;
        static ON: OnceLock<bool> = OnceLock::new();
        if !*ON
            .get_or_init(|| std::env::var_os("VICTORY_SHARED_VRAM_PAIR").is_some_and(|v| v == "1"))
        {
            return None;
        }
        if BACKING.get().is_none() {
            // Keep the mapping catalogue stable until publication. A remap
            // either comes before the plan or sees the live backing.
            let views = super::super::views();
            BACKING.get_or_init(|| {
                let Some(plan) = plan(&views, PAIR) else {
                    tracing::warn!("shared VRAM pair fell back before allocation because its page layout was unavailable");
                    return None;
                };
                let snapshot: &Views = &views;
                let sections = PAIR.iter().flat_map(|&(base, len)| {
                    (0..len / K64).filter_map(move |page| physical_page(snapshot, base + page * K64).map(|key| key.0))
                }).collect();
                let (heap, buffer) = match plan.allocate(&host.device, host.queue()) {
                    Ok(backing) => backing,
                    Err(error) => {
                        tracing::warn!(%error, "shared VRAM pair fell back after a GPU allocation failure");
                        return None;
                    }
                };
                tracing::info!(pages = plan.shared_tiles, runs = plan.runs.len(), "allocated the live shared VRAM pair");
                Some(Backing { heap, buffer, plan, sections, split: AtomicBool::new(false), needs_split: AtomicBool::new(false) })
            });
        }
        let backing = BACKING.get()?.as_ref()?;
        let offset = backing.plan.offsets[index];
        tracing::info!(
            start = format_args!("{start:#x}"),
            len,
            offset,
            "bound a title buffer to the shared VRAM resource"
        );
        Some((backing.buffer.clone(), offset))
    }

    pub(in crate::inplace) fn before_remap(start: usize, len: usize) {
        let Some(Some(backing)) = BACKING.get() else {
            return;
        };
        if PAIR
            .iter()
            .any(|&(at, bytes)| start < at + bytes && at < start.saturating_add(len))
        {
            backing.needs_split.store(true, Ordering::Release);
        }
    }

    pub(in crate::inplace) fn before_release(section: usize) {
        let Some(Some(backing)) = BACKING.get() else {
            return;
        };
        if backing.sections.contains(&section) {
            backing.needs_split.store(true, Ordering::Release);
        }
    }

    pub(crate) fn needs_split() -> bool {
        BACKING
            .get()
            .and_then(Option::as_ref)
            .is_some_and(|backing| {
                !backing.split.load(Ordering::Acquire)
                    && backing.needs_split.load(Ordering::Acquire)
            })
    }

    /// Called with the renderer's submit lock held and old flights settled.
    pub(crate) fn split(host: &Host) -> windows::core::Result<()> {
        let Some(Some(backing)) = BACKING.get() else {
            return Ok(());
        };
        if !needs_split() {
            return Ok(());
        }
        let mut rig = super::super::Rig::new(&host.device)?;
        backing
            .plan
            .detach(&mut rig, &backing.heap, &backing.buffer)?;
        backing.split.store(true, Ordering::Release);
        tracing::info!("split the shared VRAM pair into independent tiles after a title remap");
        Ok(())
    }
}

#[cfg(feature = "diagnostics")]
pub(super) use live::{before_release, before_remap};
#[cfg(feature = "diagnostics")]
pub(crate) use live::{card, needs_split, split};

#[cfg(test)]
mod tests {
    use super::*;

    // Each view has two complete pages and a partial third page. The two
    // complete pages are in reverse physical order in the second view.
    fn two_scattered_views() -> (Views, [(usize, usize); 2]) {
        let (first, second) = (8 * K64, 24 * K64);
        let len = 2 * K64 + K64 / 2;
        let views = Views {
            views: BTreeMap::from([
                (first, (K64, 7, 0)),
                (first + K64, (2 * K64, 7, 3 * K64 as u64)),
                (second, (K64, 7, 3 * K64 as u64)),
                (second + K64, (K64, 7, 0)),
                (second + 2 * K64, (K64, 7, 4 * K64 as u64)),
            ]),
            pages: BTreeMap::new(),
            pages_twice: 0,
            sections: Vec::new(),
            wc_windows: BTreeMap::new(),
            whole: Vec::new(),
        };
        (views, [(first, len), (second, len)])
    }

    #[test]
    fn shared_buffer_plan_reorders_physical_pages_and_keeps_padding_separate() {
        let (mut views, buffers) = two_scattered_views();
        let shape = plan(&views, buffers).unwrap();
        assert_eq!(shape.offsets, [0, 3 * K64 as u64]);
        assert_eq!(
            (
                shape.virtual_tiles,
                shape.physical_tiles,
                shape.shared_tiles
            ),
            (6, 4, 2)
        );
        assert_eq!(
            shape.runs,
            [
                TileRun {
                    virtual_tile: 0,
                    heap_tile: 0,
                    count: 3
                },
                TileRun {
                    virtual_tile: 3,
                    heap_tile: 1,
                    count: 1
                },
                TileRun {
                    virtual_tile: 4,
                    heap_tile: 0,
                    count: 1
                },
                TileRun {
                    virtual_tile: 5,
                    heap_tile: 3,
                    count: 1
                },
            ]
        );
        views.views.remove(&(buffers[1].0 + K64));
        assert!(plan(&views, buffers).is_none());
    }

    #[test]
    #[ignore = "requires a hardware D3D12 adapter with reserved buffers"]
    fn hardware_shared_buffer_plan_reorders_two_live_views() {
        let (views, buffers) = two_scattered_views();
        let shape = plan(&views, buffers).unwrap();
        let host = crate::host::host().expect("a D3D12 adapter");
        let mut rig = super::super::Rig::new(&host.device).unwrap();
        let (heap, buffer) = shape.allocate(&host.device, &rig.queue).unwrap();
        // SAFETY: the buffer stays live until every fixture dispatch finishes.
        let gpu = unsafe { buffer.GetGPUVirtualAddress() };
        let page = K64 as u64;
        let second = shape.offsets[1];
        for (offset, value) in [
            (0, 0x27),
            (page, 0x53),
            (2 * page, 0x17),
            (second + 2 * page, 0x13),
        ] {
            rig.store(&buffer, offset, &vec![value; K64]).unwrap();
        }
        rig.shade(gpu + second, false).unwrap();
        assert_eq!(rig.fetch(&buffer, page + 8, 4).unwrap(), [0xa6; 4]);
        rig.shade(gpu, false).unwrap();
        assert_eq!(rig.fetch(&buffer, second + page + 8, 4).unwrap(), [0x4e; 4]);
        assert_eq!(rig.fetch(&buffer, 2 * page, 4).unwrap(), [0x17; 4]);
        assert_eq!(rig.fetch(&buffer, second + 2 * page, 4).unwrap(), [0x13; 4]);
        shape.detach(&mut rig, &heap, &buffer).unwrap();
        assert_eq!(rig.fetch(&buffer, page + 8, 4).unwrap(), [0xa6; 4]);
        assert_eq!(rig.fetch(&buffer, second + 8, 4).unwrap(), [0xa6; 4]);
        rig.store(&buffer, page, &vec![0x91; K64]).unwrap();
        assert_eq!(rig.fetch(&buffer, page + 8, 4).unwrap(), [0x91; 4]);
        assert_eq!(rig.fetch(&buffer, second + 8, 4).unwrap(), [0xa6; 4]);
        eprintln!(
            "shared tiles stayed coherent and detaching them preserved contents and isolated later writes"
        );
    }

    #[test]
    #[ignore = "requires a hardware D3D12 adapter with reserved buffers"]
    fn hardware_shared_buffer_sees_a_shader_write_in_the_same_list() {
        let (views, buffers) = two_scattered_views();
        let shape = plan(&views, buffers).unwrap();
        let host = super::super::hardware_host();
        let mut rig = super::super::Rig::new(&host.device).unwrap();
        let (_heap, buffer) = shape.allocate(&host.device, &rig.queue).unwrap();
        let page = K64 as u64;
        let producer = page;
        let consumer = shape.offsets[1];
        let private = producer + page;
        assert_ne!(producer, consumer);
        rig.store(&buffer, producer, &vec![0x53; K64]).unwrap();
        rig.store(&buffer, private, &vec![0x13; K64]).unwrap();

        let (root, pso) = rig.shade_pipeline(false).unwrap();
        let (consumer_root, consumer_pso) = rig.shade_pipeline(true).unwrap();
        let back = rig.committed(D3D12_HEAP_TYPE_READBACK, 24, D3D12_RESOURCE_STATE_COPY_DEST).unwrap();
        let list = host.new_list().unwrap();
        // SAFETY: the open list and live resources cover every offset. The
        // initial data and tile mappings have finished on the rig's queue.
        unsafe {
            let gpu = buffer.GetGPUVirtualAddress();
            list.list.SetComputeRootSignature(&root);
            list.list.SetPipelineState(&pso);
            list.list.SetComputeRootUnorderedAccessView(0, gpu + producer);
            list.list.Dispatch(1, 1, 1);
        }
        list.make_graphics_constants_visible(1);
        // The eight consumer lanes add to the producer's word through the
        // other virtual tile. Both dispatches use the same UAV state. A
        // transition is required only afterward for the result copies.
        // SAFETY: all bindings and copies are within the retained resources.
        unsafe {
            list.list.SetComputeRootSignature(&consumer_root);
            list.list.SetPipelineState(&consumer_pso);
            list.list.SetComputeRootUnorderedAccessView(0, buffer.GetGPUVirtualAddress() + consumer);
            list.list.Dispatch(1, 1, 1);
            list.list.ResourceBarrier(&[crate::host::transition(
                &buffer, D3D12_RESOURCE_STATE_UNORDERED_ACCESS, D3D12_RESOURCE_STATE_COPY_SOURCE,
            )]);
            list.list.CopyBufferRegion(&back, 0, &buffer, consumer, 12);
            list.list.CopyBufferRegion(&back, 12, &buffer, private, 12);
        }
        list.close();
        host.execute_sync_internal(&list);

        let mut data = std::ptr::null_mut();
        // SAFETY: the one list finished, and the readback mapping holds 24 bytes.
        let bytes = unsafe {
            back.Map(0, None, Some(&mut data)).unwrap();
            let bytes = std::slice::from_raw_parts(data.cast::<u8>(), 24).to_vec();
            back.Unmap(0, None);
            bytes
        };
        assert_eq!(bytes[..8], [0x53; 8]);
        assert_eq!(bytes[8..12], 0xa6a6_a6a6_u32.wrapping_mul(9).to_le_bytes());
        assert_eq!(bytes[12..], [0x13; 12]);
    }
}

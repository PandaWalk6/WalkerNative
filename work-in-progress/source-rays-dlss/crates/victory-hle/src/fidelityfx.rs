//! (Engineer DL1, `VICTORY_DLSS=quality`, off by default) The title's AMD FidelityFX API, as the title imports it from
//! `amd_fidelityfx_loader_xbox.dll`: with DLSS asked for, the title's imports of three of its functions are bound to
//! ours ([`Interpose`]), which call the title's own for everything except an upscale dispatch that DLSS takes
//! (`victory_gpu::dlss::upscale`): DLSS is then recorded at that place of the title's list, from the same textures
//! into the same output. Unset, the imports are bound exactly as before.
//!
//! The descriptions are the public FidelityFX API's (MIT): chains of structures, each starting with its type and the
//! next one's address; upscale creation `0x10000`, upscale dispatch `0x10001`. The idea of taking the title's
//! dispatch is the sibling project Darner's (`darner-hle/src/modules/fidelityfx.rs`, GPL-3.0, after DexNom's fork);
//! written anew here.
#![allow(clippy::not_unsafe_ptr_arg_deref)]
// The descriptions are the API's whole layout; not every field is read here.
#![allow(dead_code)]

use std::collections::HashMap;
use std::ffi::c_void;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};

use victory_loader::{ImportResolver, Provenance, Resolution};
use victory_pe::ImportSymbol;

/// The DLL the title imports the API from.
pub const LOADER_DLL: &str = "amd_fidelityfx_loader_xbox.dll";

const OK: u32 = 0;
/// `FFX_API_RETURN_ERROR_PARAMETER`.
const PARAMETER: u32 = 6;

const CREATE_UPSCALE: u64 = 0x1_0000;
const DISPATCH_UPSCALE: u64 = 0x1_0001;

/// Whether DLSS is asked for (`VICTORY_DLSS`): only then are the title's imports bound to ours.
pub fn asked() -> bool {
    victory_gpu::dlss::asked()
}

/// Whether the driver's NGX core is there and signed (`victory_gpu::dlss::preflight`): checked before the title's
/// code is changed for DLSS at load.
pub fn preflight() -> Result<(), String> {
    victory_gpu::dlss::preflight()
}

#[repr(C)]
#[derive(Clone, Copy, Debug)]
struct Header {
    kind: u64,
    next: *mut Header,
}

/// `ffxCreateContextDescUpscale`: flags, largest render size, largest output size, message callback.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
struct CreateUpscale {
    header: Header,
    flags: u32,
    max_render: [u32; 2],
    max_output: [u32; 2],
    message: usize,
}

/// `FfxApiResource`: the resource, its description (type, format, width, height, depth, levels, flags, usage), its
/// state.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
struct Resource {
    resource: *mut c_void,
    description: [u32; 8],
    state: u32,
}

/// `ffxDispatchDescUpscale`: the list; colour, depth, motion vectors, exposure, reactive, transparency and
/// composition, output; jitter, motion-vector scale, render and output size, sharpening, frame time, pre-exposure,
/// reset, camera, flags. (C `bool`s as bytes.)
#[repr(C)]
#[derive(Clone, Copy, Debug)]
struct DispatchUpscale {
    header: Header,
    list: *mut c_void,
    resources: [Resource; 7],
    jitter: [f32; 2],
    motion_scale: [f32; 2],
    render: [u32; 2],
    output: [u32; 2],
    sharpening: u8,
    sharpness: f32,
    frame_ms: f32,
    pre_exposure: f32,
    reset: u8,
    near: f32,
    far: f32,
    fov_y: f32,
    meters: f32,
    flags: u32,
}

const _: () = assert!(size_of::<CreateUpscale>() == 0x30);
const _: () = assert!(size_of::<Resource>() == 0x30);
const _: () = assert!(size_of::<DispatchUpscale>() == 0x1b0);

// The dispatch's resources, in order.
const R_COLOUR: usize = 0;
const R_DEPTH: usize = 1;
const R_MOTION: usize = 2;
const R_EXPOSURE: usize = 3;
const R_REACTIVE: usize = 4;
const R_OUTPUT: usize = 6;

type Create = unsafe extern "C" fn(*mut *mut c_void, *mut Header, *const c_void) -> u32;
type Destroy = unsafe extern "C" fn(*mut *mut c_void, *const c_void) -> u32;
type Dispatch = unsafe extern "C" fn(*mut *mut c_void, *mut Header) -> u32;

/// The title's own functions, by [`NAMES`].
static ORIGINALS: [AtomicUsize; 3] = [const { AtomicUsize::new(0) }; 3];
const NAMES: [&str; 3] = ["ffxCreateContext", "ffxDestroyContext", "ffxDispatch"];

/// An upscaler context the title made: its flags and largest sizes, and whether it was made smaller than asked.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Made {
    flags: u32,
    max_render: [u32; 2],
    max_output: [u32; 2],
    clamped: bool,
}

static CONTEXTS: Mutex<Option<HashMap<usize, Made>>> = Mutex::new(None);

fn contexts<T>(f: impl FnOnce(&mut HashMap<usize, Made>) -> T) -> T {
    let mut held = CONTEXTS.lock().unwrap_or_else(|e| e.into_inner());
    f(held.get_or_insert_with(HashMap::new))
}

macro_rules! once {
    ($level:ident, $($arg:tt)*) => {{
        static ONCE: std::sync::Once = std::sync::Once::new();
        ONCE.call_once(|| tracing::$level!($($arg)*));
    }};
}

/// Binds the title's imports of [`LOADER_DLL`]'s three functions to ours, keeping what `inner` binds them to (the
/// title's own DLL) for ours to call. Used only with DLSS asked for.
pub struct Interpose<'a> {
    pub inner: &'a dyn ImportResolver,
}

impl ImportResolver for Interpose<'_> {
    fn resolve(&self, dll: &str, symbol: &ImportSymbol) -> Resolution {
        let found = self.inner.resolve(dll, symbol);
        if !dll.eq_ignore_ascii_case(LOADER_DLL) || !asked() {
            return found;
        }
        match (found, symbol) {
            (Resolution::Found { address, .. }, ImportSymbol::Name { name, .. }) => match interpose(name, address) {
                Some(ours) => Resolution::Found { address: ours, provenance: Provenance::Hle },
                None => found,
            },
            _ => found,
        }
    }
}

/// Keeps `original` as the title's `name` and gives ours, if we have one.
fn interpose(name: &str, original: usize) -> Option<usize> {
    let i = NAMES.iter().position(|n| *n == name)?;
    ORIGINALS[i].store(original, Relaxed);
    let ours = [create_context as *const () as usize, destroy_context as *const () as usize, dispatch as *const () as usize][i];
    tracing::info!(name, original = format_args!("{original:#x}"), "DLSS: the title's FidelityFX import goes through ours");
    Some(ours)
}

fn original(i: usize) -> Option<usize> {
    let address = ORIGINALS[i].load(Relaxed);
    (address != 0).then_some(address)
}

/// The description of type `kind` in the chain from `desc`, at most 16 deep.
fn find(desc: *mut Header, kind: u64) -> Option<*mut Header> {
    let mut at = desc;
    for _ in 0..16 {
        if at.is_null() {
            return None;
        }
        // SAFETY: the title passes a chain of descriptions, each starting with its type and the next one's address.
        let header = unsafe { at.read() };
        if header.kind == kind {
            return Some(at);
        }
        at = header.next;
    }
    None
}

/// The only sizes the title's shipping upscaler is made for (READ from Darner's notes: its FSR4 refuses others,
/// and the title then divides by zero at its first upscaling): 1280x720 in, 1920x1080 out.
const SHIPPING_RENDER: [u32; 2] = [1280, 720];
const SHIPPING_OUTPUT: [u32; 2] = [1920, 1080];

/// With DLSS taking the upscalings, a context asked at other sizes is made at the shipping ones (its upscaling is
/// never run); `None` where the sizes asked are those.
fn shipping(render: [u32; 2], output: [u32; 2]) -> Option<([u32; 2], [u32; 2])> {
    ((render, output) != (SHIPPING_RENDER, SHIPPING_OUTPUT)).then_some((SHIPPING_RENDER, SHIPPING_OUTPUT))
}

extern "C" fn create_context(context: *mut *mut c_void, desc: *mut Header, memory: *const c_void) -> u32 {
    let Some(create) = original(0) else { return PARAMETER };
    // SAFETY: the title's own function, with its arguments.
    let call = |desc: *mut Header| unsafe { std::mem::transmute::<usize, Create>(create)(context, desc, memory) };
    let Some(upscale) = find(desc, CREATE_UPSCALE) else { return call(desc) };
    // SAFETY: an upscaler's description, by its type.
    let asked = unsafe { upscale.cast::<CreateUpscale>().read() };
    let fitted = shipping(asked.max_render, asked.max_output);
    let code = match fitted {
        Some((render, output)) => {
            let mut made = asked;
            made.max_render = render;
            made.max_output = output;
            // SAFETY: the title's description, changed for the call and put back after it.
            unsafe { upscale.cast::<CreateUpscale>().write(made) };
            let code = call(desc);
            // SAFETY: as above.
            unsafe { upscale.cast::<CreateUpscale>().write(asked) };
            tracing::info!(asked_render = ?asked.max_render, asked_output = ?asked.max_output, code,
                "DLSS: the title's upscaler made at the sizes its shipping upscaler takes; DLSS upscales at the sizes asked");
            code
        }
        None => call(desc),
    };
    if code != OK || context.is_null() {
        return code;
    }
    // SAFETY: the context was made.
    let handle = unsafe { *context } as usize;
    let made = Made { flags: asked.flags, max_render: asked.max_render, max_output: asked.max_output, clamped: fitted.is_some() };
    tracing::info!(context = format_args!("{handle:#x}"), flags = format_args!("{:#x}", made.flags), max_render = ?made.max_render,
        max_output = ?made.max_output, clamped = made.clamped, "DLSS: the title made its FidelityFX upscaler");
    contexts(|c| c.insert(handle, made));
    code
}

extern "C" fn destroy_context(context: *mut *mut c_void, memory: *const c_void) -> u32 {
    let Some(destroy) = original(1) else { return PARAMETER };
    if !context.is_null() {
        // SAFETY: the title passes its context.
        let handle = unsafe { *context } as usize;
        contexts(|c| c.remove(&handle));
    }
    // SAFETY: the title's own function, with its arguments.
    unsafe { std::mem::transmute::<usize, Destroy>(destroy)(context, memory) }
}

extern "C" fn dispatch(context: *mut *mut c_void, desc: *mut Header) -> u32 {
    let Some(theirs) = original(2) else { return PARAMETER };
    // SAFETY: the title's own function, with its arguments.
    let own = || unsafe { std::mem::transmute::<usize, Dispatch>(theirs)(context, desc) };
    if context.is_null() || desc.is_null() {
        return own();
    }
    let Some(at) = find(desc, DISPATCH_UPSCALE) else { return own() };
    // SAFETY: the title passes its context.
    let handle = unsafe { *context } as usize;
    let Some(made) = contexts(|c| c.get(&handle).copied()) else {
        once!(warn, "DLSS: an upscale dispatch on a context not seen made; the title's own upscaling runs");
        return own();
    };
    // SAFETY: an upscale dispatch, by its type.
    let d = unsafe { at.cast::<DispatchUpscale>().read() };
    once!(info, render = ?d.render, output = ?d.output, max_render = ?made.max_render, max_output = ?made.max_output,
        context_flags = format_args!("{:#x}", made.flags), dispatch_flags = format_args!("{:#x}", d.flags), jitter = ?d.jitter,
        motion_scale = ?d.motion_scale, near = d.near, far = d.far, fov_y = d.fov_y, frame_ms = d.frame_ms,
        pre_exposure = d.pre_exposure, reset = d.reset != 0, sharpening = d.sharpening != 0,
        resources = ?d.resources.iter().map(|r| (!r.resource.is_null(), r.description[1], r.description[2], r.description[3], r.state)).collect::<Vec<_>>(),
        "DLSS: the title's first upscale dispatch (resources: present, format, width, height, state)");
    if victory_gpu::dlss::upscale(upscale_of(&d, &made)) {
        return OK;
    }
    if made.clamped {
        // The title's own upscaler was made at other sizes than this dispatch's: it must not run. The output keeps
        // what it held.
        once!(warn, "DLSS: an upscaling DLSS did not take on a context made at the shipping sizes: none ran");
        return OK;
    }
    own()
}

/// An upscaling in `victory_gpu::dlss`'s terms; the output size is the context's largest where the dispatch names
/// none (as FidelityFX reads it).
fn upscale_of(d: &DispatchUpscale, made: &Made) -> victory_gpu::dlss::Upscale {
    use victory_gpu::dlss::{COLOUR, DEPTH, EXPOSURE, MOTION, OUTPUT, REACTIVE};
    let mut textures = [(std::ptr::null(), 0); 6];
    for (ours, theirs) in [(COLOUR, R_COLOUR), (DEPTH, R_DEPTH), (MOTION, R_MOTION), (EXPOSURE, R_EXPOSURE), (REACTIVE, R_REACTIVE), (OUTPUT, R_OUTPUT)] {
        let r = &d.resources[theirs];
        textures[ours] = (r.resource.cast_const(), r.state);
    }
    victory_gpu::dlss::Upscale {
        list: d.list.cast_const(),
        textures,
        jitter: d.jitter,
        motion_scale: d.motion_scale,
        render: d.render,
        max_render: made.max_render,
        output: if d.output == [0, 0] { made.max_output } else { d.output },
        pre_exposure: d.pre_exposure,
        reset: d.reset != 0,
        flags: made.flags,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::mem::offset_of;
    use std::ptr::null_mut;

    /// The descriptions lie as the public FidelityFX API lays them out.
    #[test]
    fn descriptions_lay_out_as_the_api() {
        assert_eq!(offset_of!(CreateUpscale, flags), 0x10);
        assert_eq!(offset_of!(CreateUpscale, max_render), 0x14);
        assert_eq!(offset_of!(CreateUpscale, max_output), 0x1c);
        assert_eq!(offset_of!(Resource, state), 0x28);
        assert_eq!(offset_of!(DispatchUpscale, list), 0x10);
        assert_eq!(offset_of!(DispatchUpscale, resources), 0x18);
        assert_eq!(offset_of!(DispatchUpscale, jitter), 0x168);
        assert_eq!(offset_of!(DispatchUpscale, motion_scale), 0x170);
        assert_eq!(offset_of!(DispatchUpscale, render), 0x178);
        assert_eq!(offset_of!(DispatchUpscale, output), 0x180);
        assert_eq!(offset_of!(DispatchUpscale, sharpening), 0x188);
        assert_eq!(offset_of!(DispatchUpscale, sharpness), 0x18c);
        assert_eq!(offset_of!(DispatchUpscale, frame_ms), 0x190);
        assert_eq!(offset_of!(DispatchUpscale, pre_exposure), 0x194);
        assert_eq!(offset_of!(DispatchUpscale, reset), 0x198);
        assert_eq!(offset_of!(DispatchUpscale, near), 0x19c);
        assert_eq!(offset_of!(DispatchUpscale, flags), 0x1ac);
    }

    fn resource(at: usize, state: u32) -> Resource {
        Resource { resource: at as *mut c_void, description: [1, 10, 1280, 720, 1, 1, 0, 0], state }
    }

    /// A dispatch reads as its upscaling: the six textures DLSS can use in their order, the sizes, and the context's
    /// largest output where the dispatch names none.
    #[test]
    fn a_dispatch_reads_as_its_upscaling() {
        let d = DispatchUpscale {
            header: Header { kind: DISPATCH_UPSCALE, next: null_mut() },
            list: 0x1000 as *mut c_void,
            resources: [
                resource(0x10, 0xc),
                resource(0x20, 0xc),
                resource(0x30, 0xc),
                resource(0, 0),
                resource(0x50, 0xc),
                resource(0x60, 0xc),
                resource(0x70, 0x2),
            ],
            jitter: [0.25, -0.125],
            motion_scale: [1.0, 1.0],
            render: [1280, 720],
            output: [1920, 1080],
            sharpening: 0,
            sharpness: 0.0,
            frame_ms: 33.3,
            pre_exposure: 1.5,
            reset: 1,
            near: 10_000.0,
            far: 0.15,
            fov_y: 0.9,
            meters: 1.0,
            flags: 0,
        };
        let made = Made { flags: 0x29, max_render: [1280, 720], max_output: [1920, 1080], clamped: false };
        let up = upscale_of(&d, &made);
        use victory_gpu::dlss::{COLOUR, EXPOSURE, OUTPUT, REACTIVE};
        assert_eq!(up.list as usize, 0x1000);
        assert_eq!((up.textures[COLOUR].0 as usize, up.textures[COLOUR].1), (0x10, 0xc));
        assert!(up.textures[EXPOSURE].0.is_null());
        assert_eq!(up.textures[REACTIVE].0 as usize, 0x50);
        assert_eq!((up.textures[OUTPUT].0 as usize, up.textures[OUTPUT].1), (0x70, 0x2));
        assert_eq!((up.render, up.output, up.max_render, up.flags), ([1280, 720], [1920, 1080], [1280, 720], 0x29));
        assert!(up.reset && up.pre_exposure == 1.5 && up.jitter == [0.25, -0.125]);
        let up = upscale_of(&DispatchUpscale { output: [0, 0], ..d }, &Made { max_output: [2560, 1440], ..made });
        assert_eq!(up.output, [2560, 1440]);
    }

    /// The Series S sizes are the shipping ones (no change); any other context is made at them.
    #[test]
    fn only_other_sizes_are_made_at_the_shipping_ones() {
        assert_eq!(shipping([1280, 720], [1920, 1080]), None);
        assert_eq!(shipping([1706, 960], [2560, 1440]), Some(([1280, 720], [1920, 1080])));
    }

    /// The upscale description is found wherever it is in the chain; a looping chain is given up on.
    #[test]
    fn the_upscale_description_is_found_along_the_chain() {
        let mut upscale = Header { kind: CREATE_UPSCALE, next: null_mut() };
        let mut backend = Header { kind: 0x7, next: &mut upscale };
        let head: *mut Header = &mut backend;
        assert_eq!(find(head, CREATE_UPSCALE), Some(&raw mut upscale));
        assert_eq!(find(head, DISPATCH_UPSCALE), None);
        assert_eq!(find(null_mut(), CREATE_UPSCALE), None);
        // SAFETY: the chain's second element, `upscale`.
        unsafe { backend.next.write(Header { kind: 0x8, next: head }) };
        assert_eq!(find(head, CREATE_UPSCALE), None);
    }

    /// Only the three functions of the loader DLL are ours, and only with DLSS asked for.
    #[test]
    fn only_the_loaders_three_functions_are_ours() {
        assert_eq!(interpose("ffxQuery", 1), None);
        assert_eq!(interpose("ffxConfigure", 1), None);
        assert!(interpose("ffxDispatch", 0x5678).is_some());
        assert_eq!(original(2), Some(0x5678));
        ORIGINALS[2].store(0, Relaxed);
        struct Fixed;
        impl ImportResolver for Fixed {
            fn resolve(&self, _: &str, _: &ImportSymbol) -> Resolution {
                Resolution::Found { address: 0x1234, provenance: Provenance::Title }
            }
        }
        if !asked() {
            let name = ImportSymbol::Name { hint: 0, name: "ffxDispatch".into() };
            let r = Interpose { inner: &Fixed }.resolve(LOADER_DLL, &name);
            assert_eq!(r, Resolution::Found { address: 0x1234, provenance: Provenance::Title });
        }
    }
}

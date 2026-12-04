//! (Engineer DL1, `VICTORY_DLSS=quality`, off by default) NVIDIA DLSS Super Resolution through the NGX runtime the
//! NVIDIA driver installs. Every NGX call of the layer is in this module.
//!
//! What it does: the title's AMD FidelityFX upscale dispatches (`victory_hle::fidelityfx`) are taken, and DLSS is
//! recorded at that place of the title's command list instead, from the same colour, depth and motion vectors into
//! the same output ([`upscale`]). The idea is the sibling project Darner's (GPL-3.0, `darner-gpu/src/streamline.rs`
//! and `external.rs`, itself after DexNom's fork); this is written anew, on NGX directly (no Streamline, nothing
//! downloaded). Unset, nothing of this runs: the title's imports are bound as before and no NVIDIA file is loaded.
//!
//! What is loaded: `_nvngx.dll`, the NGX core of the installed driver, from the folder the driver names in
//! `HKLM\SOFTWARE\NVIDIA Corporation\Global\NGXCore\FullPath`, after its Authenticode signature is checked (offline:
//! no revocation check, cache-only retrieval). NGX itself finds the DLSS feature: beside our executable (none there)
//! or in NVIDIA's own model cache under ProgramData. No NVIDIA file is in this repository.
//!
//! The NGX interface is declared by hand (no SDK headers on the build PC): the entry points as the core's own code
//! reads its arguments, and the parameter object's method table in the order NVIDIA's DLSS library calls it (the
//! compiler laid the overloads out in reverse order of declaration: the eight `Set`s at 0x00..0x38, the eight `Get`s
//! at 0x40..0x78; e.g. "Jitter.Offset.X" is read through 0x70, `Get(float*)`). How this was read:
//! `fault-sites\dlss-work.md`.
//!
//! Stage (a), [`output_known`]: when the presented size is known, a thread of ours starts NGX on our device, checks
//! that DLSS Super Resolution is there, asks its render size for that output at the mode asked, and makes a feature
//! once on a queue of its own (then lets it go): all in the log. Stage (b), [`upscale`]: the evaluation in the
//! title's list.

use std::ffi::{CStr, c_char, c_void};
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU64, Ordering::Relaxed};
use std::sync::{Condvar, Mutex, OnceLock};

use windows::Win32::Graphics::Direct3D12::*;
use windows::core::Interface;

use crate::object::This;

/// `VICTORY_DLSS`: the DLSS mode asked for. Only Quality so far (the owner's request).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Quality,
}

impl Mode {
    /// Its `NVSDK_NGX_PerfQuality_Value` (MaxPerf 0, Balanced 1, MaxQuality 2, UltraPerformance 3, UltraQuality 4,
    /// DLAA 5).
    fn perf_quality(self) -> i32 {
        match self {
            Mode::Quality => 2,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Mode::Quality => "quality",
        }
    }

    /// The render size over the output size of this mode, per axis.
    pub fn scale(self) -> f32 {
        match self {
            Mode::Quality => 2.0 / 3.0,
        }
    }
}

/// The mode a value of `VICTORY_DLSS` names; `None` for off (unset, empty, `0`, `off`) or an unknown value.
fn mode_named(value: &str) -> Option<Mode> {
    match value.trim().to_ascii_lowercase().as_str() {
        "quality" => Some(Mode::Quality),
        _ => None,
    }
}

/// The mode `VICTORY_DLSS` asks for, if any.
pub fn mode() -> Option<Mode> {
    static MODE: OnceLock<Option<Mode>> = OnceLock::new();
    *MODE.get_or_init(|| {
        let value = std::env::var("VICTORY_DLSS").ok()?;
        let mode = mode_named(&value);
        if mode.is_none() && !matches!(value.trim(), "" | "0" | "off") {
            tracing::warn!(value = value.trim(), "VICTORY_DLSS: unknown value (only `quality`); DLSS stays off");
        }
        mode
    })
}

/// Whether DLSS is asked for (`VICTORY_DLSS=quality`).
pub fn asked() -> bool {
    mode().is_some()
}

// ---------------------------------------------------------------------------------------------------------------
// The NGX interface, declared by hand.

/// `NVSDK_NGX_Result`: success is `0x1`; failures are `0xBAD000xx`.
type NgxResult = u32;

fn succeeded(r: NgxResult) -> bool {
    r & 0xfff0_0000 != 0xbad0_0000
}

/// The name of an NGX result, for the log.
fn result_name(r: NgxResult) -> &'static str {
    match r {
        0x1 => "success",
        0xbad0_0000 => "fail",
        0xbad0_0001 => "feature not supported",
        0xbad0_0002 => "platform error",
        0xbad0_0003 => "feature already exists",
        0xbad0_0004 => "feature not found",
        0xbad0_0005 => "invalid parameter",
        0xbad0_0006 => "scratch buffer too small",
        0xbad0_0007 => "not initialized",
        0xbad0_0008 => "unsupported input format",
        0xbad0_0009 => "read/write flag missing",
        0xbad0_000a => "missing input",
        0xbad0_000b => "unable to initialize feature",
        0xbad0_000c => "out of date",
        0xbad0_000d => "out of GPU memory",
        0xbad0_000e => "unsupported format",
        0xbad0_000f => "unable to write to the application data path",
        0xbad0_0010 => "unsupported parameter",
        0xbad0_0011 => "denied",
        0xbad0_0012 => "not implemented",
        _ => "unknown",
    }
}

/// `NVSDK_NGX_Feature_SuperSampling`.
const FEATURE_SUPER_SAMPLING: i32 = 1;
/// `NVSDK_NGX_ENGINE_TYPE_CUSTOM`.
const ENGINE_CUSTOM: i32 = 0;
/// The SDK interface versions offered, newest first (the DLSS 310.9.16 library reports 0x13 as its own).
const SDK_VERSIONS: [u32; 3] = [0x15, 0x14, 0x13];
/// Our project id for NGX (made up for this layer; NGX wants 32 hexadecimal digits, no five alike in a row).
const PROJECT_ID: &CStr = c"5d3e9a17c4b2f6081e7d4c93a6b5f2e8";
const ENGINE_VERSION: &CStr = c"victory 0.1";

/// `NVSDK_NGX_PathListInfo`: where else to look for feature libraries (none given).
#[repr(C)]
#[allow(dead_code)] // read by NGX
struct PathList {
    paths: *const *const u16,
    count: u32,
}

/// `NVSDK_NGX_LoggingInfo` (SDK 0x14 on): NGX's lines go to [`ngx_line`].
#[repr(C)]
#[allow(dead_code)] // read by NGX
struct Logging {
    callback: Option<unsafe extern "C" fn(*const c_char, i32, i32)>,
    minimum_level: i32,
    others_off: bool,
}

/// `NVSDK_NGX_FeatureCommonInfo`.
#[repr(C)]
#[allow(dead_code)] // read by NGX
struct CommonInfo {
    paths: PathList,
    internal: *mut c_void,
    logging: Logging,
}

const _: () = assert!(size_of::<CommonInfo>() == 40);

/// `NVSDK_NGX_Parameter`: an object of NGX's with a table of methods.
#[repr(C)]
struct Params {
    table: *const ParamsTable,
}

/// The parameter object's methods, in the order NVIDIA's DLSS library calls them (see the module's notes). Slots
/// not used here are kept as plain words.
#[repr(C)]
struct ParamsTable {
    _set_pointer: usize,
    set_d3d12: unsafe extern "C" fn(*mut Params, *const c_char, *mut c_void),
    _set_d3d11: usize,
    set_i32: unsafe extern "C" fn(*mut Params, *const c_char, i32),
    set_u32: unsafe extern "C" fn(*mut Params, *const c_char, u32),
    _set_f64: usize,
    set_f32: unsafe extern "C" fn(*mut Params, *const c_char, f32),
    _set_u64: usize,
    get_pointer: unsafe extern "C" fn(*mut Params, *const c_char, *mut *mut c_void) -> NgxResult,
    _get_d3d12: usize,
    _get_d3d11: usize,
    get_i32: unsafe extern "C" fn(*mut Params, *const c_char, *mut i32) -> NgxResult,
    get_u32: unsafe extern "C" fn(*mut Params, *const c_char, *mut u32) -> NgxResult,
    _get_f64: usize,
    _get_f32: usize,
    _get_u64: usize,
    _reset: usize,
}

const _: () = assert!(std::mem::offset_of!(ParamsTable, set_u32) == 0x20);
const _: () = assert!(std::mem::offset_of!(ParamsTable, set_f32) == 0x30);
const _: () = assert!(std::mem::offset_of!(ParamsTable, get_pointer) == 0x40);
const _: () = assert!(std::mem::offset_of!(ParamsTable, get_i32) == 0x58);
const _: () = assert!(std::mem::offset_of!(ParamsTable, get_u32) == 0x60);
const _: () = assert!(size_of::<ParamsTable>() == 0x88);

/// A parameter object of NGX's.
#[derive(Clone, Copy)]
struct P(*mut Params);

impl P {
    fn table(&self) -> &ParamsTable {
        // SAFETY: NGX's object, made by NGX and kept until the process ends.
        unsafe { &*(*self.0).table }
    }
    fn set_u32(&self, name: &CStr, value: u32) {
        // SAFETY: NGX's method on its object; the name is NUL-terminated.
        unsafe { (self.table().set_u32)(self.0, name.as_ptr(), value) }
    }
    fn set_i32(&self, name: &CStr, value: i32) {
        // SAFETY: as above.
        unsafe { (self.table().set_i32)(self.0, name.as_ptr(), value) }
    }
    fn set_f32(&self, name: &CStr, value: f32) {
        // SAFETY: as above.
        unsafe { (self.table().set_f32)(self.0, name.as_ptr(), value) }
    }
    fn set_resource(&self, name: &CStr, resource: Option<&ID3D12Resource>) {
        let raw = resource.map_or(std::ptr::null_mut(), |r| r.as_raw());
        // SAFETY: as above; a live resource or null.
        unsafe { (self.table().set_d3d12)(self.0, name.as_ptr(), raw) }
    }
    fn get_i32(&self, name: &CStr) -> Option<i32> {
        let mut value = 0;
        // SAFETY: as above; `value` outlives the call.
        succeeded(unsafe { (self.table().get_i32)(self.0, name.as_ptr(), &mut value) }).then_some(value)
    }
    fn get_u32(&self, name: &CStr) -> Option<u32> {
        let mut value = 0;
        // SAFETY: as above.
        succeeded(unsafe { (self.table().get_u32)(self.0, name.as_ptr(), &mut value) }).then_some(value)
    }
    fn get_pointer(&self, name: &CStr) -> Option<*mut c_void> {
        let mut value = std::ptr::null_mut();
        // SAFETY: as above.
        let ok = succeeded(unsafe { (self.table().get_pointer)(self.0, name.as_ptr(), &mut value) });
        (ok && !value.is_null()).then_some(value)
    }
}

type InitProjectId = unsafe extern "C" fn(
    project: *const c_char,
    engine: i32,
    engine_version: *const c_char,
    data_path: *const u16,
    device: *mut c_void,
    sdk_version: u32,
    info: *const CommonInfo,
) -> NgxResult;
type GetParams = unsafe extern "C" fn(*mut *mut Params) -> NgxResult;
type CreateFeature =
    unsafe extern "C" fn(list: *mut c_void, feature: i32, params: *mut Params, handle: *mut *mut c_void) -> NgxResult;
type EvaluateFeature =
    unsafe extern "C" fn(list: *mut c_void, handle: *const c_void, params: *const Params, progress: *const c_void) -> NgxResult;
type ReleaseFeature = unsafe extern "C" fn(handle: *mut c_void) -> NgxResult;
/// `PFN_NVSDK_NGX_DLSS_GetOptimalSettingsCallback`.
type OptimalSettings = unsafe extern "C" fn(*mut Params) -> NgxResult;

/// The NGX core's entry points we use.
struct Core {
    path: String,
    init: InitProjectId,
    capability: GetParams,
    allocate: GetParams,
    create: CreateFeature,
    evaluate: EvaluateFeature,
    release: ReleaseFeature,
}

/// What a running NGX keeps for us: its parameter objects and the features made, by what they were made for.
struct Ngx {
    core: Core,
    /// From `GetCapabilityParameters`: the queries and the features' creation.
    caps: P,
    /// From `AllocateParameters`: the evaluations.
    eval: P,
    sdk_version: u32,
    features: Vec<(Key, usize)>,
    /// What DLSS answered for an output at the mode asked: (output, optimal render, smallest, largest).
    sizes: Vec<([u32; 2], [u32; 2], [u32; 2], [u32; 2])>,
}

// SAFETY: NGX's objects are used under the [`NGX`] lock only.
unsafe impl Send for Ngx {}

/// A feature is made for a render size, an output size and its creation flags.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Key {
    render: [u32; 2],
    output: [u32; 2],
    flags: i32,
}

/// The features one run may make (the sizes do not change in play).
const FEATURES_MAX: usize = 4;

static NGX: Mutex<Option<Ngx>> = Mutex::new(None);
/// 0: not started, 1: starting, 2: ready, 3: failed (DLSS stays off; the title's own upscaling runs).
static PHASE: AtomicU8 = AtomicU8::new(0);
static PHASE_WAIT: (Mutex<()>, Condvar) = (Mutex::new(()), Condvar::new());

fn set_phase(phase: u8) {
    let _held = PHASE_WAIT.0.lock().unwrap_or_else(|e| e.into_inner());
    PHASE.store(phase, Relaxed);
    PHASE_WAIT.1.notify_all();
}

/// Waits at most `ms` while NGX is still starting; whether it is ready.
fn ready_within(ms: u64) -> bool {
    let mut held = PHASE_WAIT.0.lock().unwrap_or_else(|e| e.into_inner());
    let until = std::time::Instant::now() + std::time::Duration::from_millis(ms);
    while PHASE.load(Relaxed) == 1 {
        let left = until.saturating_duration_since(std::time::Instant::now());
        if left.is_zero() {
            break;
        }
        held = PHASE_WAIT.1.wait_timeout(held, left).unwrap_or_else(|e| e.into_inner()).0;
    }
    PHASE.load(Relaxed) == 2
}

// ---------------------------------------------------------------------------------------------------------------
// Loading the core.

/// `HKLM\SOFTWARE\NVIDIA Corporation\Global\NGXCore\FullPath`: the driver's folder of NGX.
fn core_folder() -> Result<String, String> {
    use windows_sys::Win32::Foundation::ERROR_SUCCESS;
    use windows_sys::Win32::System::Registry::{HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ, RegGetValueW};
    let key = wide("SOFTWARE\\NVIDIA Corporation\\Global\\NGXCore");
    let name = wide("FullPath");
    let mut buffer = vec![0u16; 1024];
    let mut size = (buffer.len() * 2) as u32;
    // SAFETY: NUL-terminated names; `buffer` holds `size` bytes.
    let status = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            key.as_ptr(),
            name.as_ptr(),
            RRF_RT_REG_SZ,
            std::ptr::null_mut(),
            buffer.as_mut_ptr().cast(),
            &mut size,
        )
    };
    if status != ERROR_SUCCESS {
        return Err(format!("no NGX core named by the driver (registry NGXCore FullPath: error {status})"));
    }
    let len = buffer.iter().position(|&c| c == 0).unwrap_or(buffer.len());
    Ok(String::from_utf16_lossy(&buffer[..len]))
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// WinVerifyTrust's structures and constants (declared by hand, as `stepclock` declares its functions).
#[allow(dead_code, non_snake_case)] // read by Windows; Windows' names
mod trust {
    use std::ffi::c_void;

    #[repr(C)]
    pub(super) struct Guid(pub u32, pub u16, pub u16, pub [u8; 8]);
    /// `WINTRUST_ACTION_GENERIC_VERIFY_V2`.
    pub(super) const VERIFY_V2: Guid =
        Guid(0x00aa_c56b, 0xcd44, 0x11d0, [0x8c, 0xc2, 0x00, 0xc0, 0x4f, 0xc2, 0x95, 0xee]);

    #[repr(C)]
    pub(super) struct File {
        pub size: u32,
        pub path: *const u16,
        pub handle: *mut c_void,
        pub subject: *const Guid,
    }

    #[repr(C)]
    pub(super) struct Data {
        pub size: u32,
        pub policy: *mut c_void,
        pub sip: *mut c_void,
        pub ui: u32,
        pub revocation: u32,
        pub choice: u32,
        pub file: *mut File,
        pub action: u32,
        pub state: *mut c_void,
        pub url: *const u16,
        pub provider: u32,
        pub ui_context: u32,
        pub settings: *mut c_void,
    }

    const _: () = assert!(size_of::<Data>() == 88);
    const _: () = assert!(size_of::<File>() == 32);

    pub(super) const UI_NONE: u32 = 2;
    pub(super) const REVOKE_NONE: u32 = 0;
    pub(super) const CHOICE_FILE: u32 = 1;
    pub(super) const VERIFY: u32 = 1;
    pub(super) const CLOSE: u32 = 2;
    /// `WTD_REVOCATION_CHECK_NONE | WTD_CACHE_ONLY_URL_RETRIEVAL`: nothing is fetched from the network.
    pub(super) const OFFLINE: u32 = 0x10 | 0x1000;

    #[link(name = "wintrust", kind = "raw-dylib")]
    unsafe extern "system" {
        pub(super) fn WinVerifyTrust(window: *mut c_void, action: *const Guid, data: *mut c_void) -> i32;
    }
}

/// Whether the file at `path` carries a valid Authenticode signature (checked offline); the error code if not.
fn signed(path: &str) -> Result<(), i32> {
    let path = wide(path);
    let mut file = trust::File {
        size: size_of::<trust::File>() as u32,
        path: path.as_ptr(),
        handle: std::ptr::null_mut(),
        subject: std::ptr::null(),
    };
    let mut data = trust::Data {
        size: size_of::<trust::Data>() as u32,
        policy: std::ptr::null_mut(),
        sip: std::ptr::null_mut(),
        ui: trust::UI_NONE,
        revocation: trust::REVOKE_NONE,
        choice: trust::CHOICE_FILE,
        file: &mut file,
        action: trust::VERIFY,
        state: std::ptr::null_mut(),
        url: std::ptr::null(),
        provider: trust::OFFLINE,
        ui_context: 0,
        settings: std::ptr::null_mut(),
    };
    let no_window = -1isize as *mut c_void;
    // SAFETY: the structures above, filled as the call wants them, outlive both calls.
    let code = unsafe { trust::WinVerifyTrust(no_window, &trust::VERIFY_V2, (&raw mut data).cast()) };
    data.action = trust::CLOSE;
    // SAFETY: as above; closes what the first call opened.
    unsafe { trust::WinVerifyTrust(no_window, &trust::VERIFY_V2, (&raw mut data).cast()) };
    if code == 0 { Ok(()) } else { Err(code) }
}

/// The driver's NGX core: where the driver names it, there, and signed (nothing of it loaded or run).
fn core_path() -> Result<String, String> {
    let folder = core_folder()?;
    let path = format!("{}\\_nvngx.dll", folder.trim_end_matches('\\'));
    if !std::path::Path::new(&path).is_file() {
        return Err(format!("the driver's NGX core is not there: {path}"));
    }
    signed(&path).map_err(|code| format!("the NGX core's signature does not check out (WinVerifyTrust {code:#x}): {path}"))?;
    Ok(path)
}

/// The ids NGX files DLSS Super Resolution under in its model cache for our project (custom engine), as its own log
/// named them in run dl-x1-prison (2026-12-04, driver 32.0.16.2101): it looked for `160_876232C.bin` and
/// `160_E658703.bin`. The updater's copy on the owner's PC is `160_E658700.bin`, which NGX did not take for us.
const CACHE_IDS: [&str; 2] = ["876232C", "E658703"];

/// Where NGX would find DLSS Super Resolution for us: `nvngx_dlss.dll` in `exe_dir`, or a cache file under one of
/// [`CACHE_IDS`] in `models` (`...\NGX\models`, any version folder). A prediction from NGX's own log, not NGX's rule.
fn dlss_file_in(exe_dir: &std::path::Path, models: &std::path::Path) -> Option<std::path::PathBuf> {
    let beside = exe_dir.join("nvngx_dlss.dll");
    if beside.is_file() {
        return Some(beside);
    }
    let versions = std::fs::read_dir(models.join("dlss").join("versions")).ok()?;
    versions.flatten().find_map(|v| {
        CACHE_IDS.iter().map(|id| v.path().join("files").join(format!("160_{id}.bin"))).find(|f| f.is_file())
    })
}

/// [`dlss_file_in`] beside our executable and in NVIDIA's model cache under ProgramData.
fn dlss_file() -> Option<std::path::PathBuf> {
    let exe_dir = std::env::current_exe().ok()?.parent()?.to_path_buf();
    let data = std::env::var_os("ProgramData").map_or_else(|| "C:\\ProgramData".into(), std::path::PathBuf::from);
    dlss_file_in(&exe_dir, &data.join("NVIDIA").join("NGX").join("models"))
}

/// Before the title's code is changed for DLSS at load (Series X): whether the driver's NGX core is there and signed,
/// and a DLSS Super Resolution file is where NGX looks for it ([`dlss_file`]). Without one the title keeps its own
/// renderer: on the FidelityFX path at other sizes nothing would upscale its scene (run dl-x1-prison).
/// Whether DLSS itself runs is known only once NGX starts on our device (the first present).
pub fn preflight() -> Result<(), String> {
    if !asked() {
        return Err("VICTORY_DLSS is not set".into());
    }
    core_path()?;
    match dlss_file() {
        Some(file) => {
            tracing::info!(file = %file.display(), "DLSS: a DLSS Super Resolution file is where NGX looks for it");
            Ok(())
        }
        None => Err(format!(
            "no DLSS Super Resolution file where NGX looks for it: nvngx_dlss.dll beside victory.exe, or \
             160_{{{}}}.bin in NVIDIA's model cache (ProgramData\\NVIDIA\\NGX\\models\\dlss\\versions\\*\\files)",
            CACHE_IDS.join(",")
        )),
    }
}

/// Loads the driver's NGX core, its signature checked first.
fn load_core() -> Result<Core, String> {
    use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LOAD_WITH_ALTERED_SEARCH_PATH, LoadLibraryExW};
    let path = core_path()?;
    let name = wide(&path);
    // SAFETY: a NUL-terminated full path; its own folder is searched for what it loads.
    let module = unsafe { LoadLibraryExW(name.as_ptr(), std::ptr::null_mut(), LOAD_WITH_ALTERED_SEARCH_PATH) };
    if module.is_null() {
        return Err(format!("the NGX core did not load: {path}"));
    }
    let find = |export: &CStr| -> Result<usize, String> {
        // SAFETY: a loaded module and a NUL-terminated name.
        unsafe { GetProcAddress(module, export.as_ptr().cast()) }
            .map(|f| f as usize)
            .ok_or_else(|| format!("the NGX core has no {}", export.to_string_lossy()))
    };
    // SAFETY: the exports have the types declared above (see the module's notes).
    unsafe {
        Ok(Core {
            init: std::mem::transmute::<usize, InitProjectId>(find(c"NVSDK_NGX_D3D12_Init_ProjectID")?),
            capability: std::mem::transmute::<usize, GetParams>(find(c"NVSDK_NGX_D3D12_GetCapabilityParameters")?),
            allocate: std::mem::transmute::<usize, GetParams>(find(c"NVSDK_NGX_D3D12_AllocateParameters")?),
            create: std::mem::transmute::<usize, CreateFeature>(find(c"NVSDK_NGX_D3D12_CreateFeature")?),
            evaluate: std::mem::transmute::<usize, EvaluateFeature>(find(c"NVSDK_NGX_D3D12_EvaluateFeature")?),
            release: std::mem::transmute::<usize, ReleaseFeature>(find(c"NVSDK_NGX_D3D12_ReleaseFeature")?),
            path,
        })
    }
}

/// NGX's own lines (at its level "on"), into our log; at most [`NGX_LINES`] of them.
unsafe extern "C" fn ngx_line(message: *const c_char, level: i32, component: i32) {
    static LINES: AtomicU64 = AtomicU64::new(0);
    if message.is_null() {
        return;
    }
    let n = LINES.fetch_add(1, Relaxed);
    if n < NGX_LINES {
        // SAFETY: NGX passes a NUL-terminated line.
        let text = unsafe { CStr::from_ptr(message) }.to_string_lossy();
        tracing::info!(level, component, "NGX: {}", text.trim_end());
    } else if n == NGX_LINES {
        tracing::info!("NGX: further lines of NGX's own are left out");
    }
}

const NGX_LINES: u64 = 3000;

/// Where NGX may write (its logs, its cache of what it made): `VICTORY_DLSS_DATA`, or `ngx` beside our executable.
fn data_folder() -> std::path::PathBuf {
    if let Some(dir) = std::env::var_os("VICTORY_DLSS_DATA") {
        return dir.into();
    }
    std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(|dir| dir.join("ngx")))
        .unwrap_or_else(|| std::env::temp_dir().join("victory-ngx"))
}

// ---------------------------------------------------------------------------------------------------------------
// Stage (a): NGX started on our device, DLSS checked, one feature made.

/// The presented size is known (`width` by `height`): with DLSS asked for, NGX is started on `device` by a thread of
/// ours, once ([`start`]). Without, nothing happens.
pub(crate) fn output_known(device: &ID3D12Device, width: u32, height: u32) {
    let Some(mode) = mode() else { return };
    if PHASE.compare_exchange(0, 1, Relaxed, Relaxed).is_err() {
        return;
    }
    // Without a DLSS file where NGX looks (run dl-x1-prison: "feature not found"), NVIDIA's runtime is not started
    // at all: the title's own upscaling runs, as unset.
    if dlss_file().is_none() {
        tracing::warn!(
            "DLSS: no DLSS Super Resolution file where NGX looks for it (nvngx_dlss.dll beside victory.exe, or 160_{{{}}}.bin \
             in NVIDIA's model cache): NGX not started, the title's own upscaling runs",
            CACHE_IDS.join(",")
        );
        set_phase(3);
        return;
    }
    /// Our device, for the thread that starts NGX.
    struct Device(ID3D12Device);
    // SAFETY: a D3D12 device is free-threaded.
    unsafe impl Send for Device {}
    let device = Device(device.clone());
    let spawned = std::thread::Builder::new().name("victory dlss start".into()).spawn(move || {
        let device = device;
        let before = space();
        before.log("before NGX started");
        let started = std::time::Instant::now();
        let outcome = start(&device.0, mode, [width, height]);
        space().log_new(&before);
        match outcome {
            Ok(ngx) => {
                *NGX.lock().unwrap_or_else(|e| e.into_inner()) = Some(ngx);
                tracing::info!(ms = started.elapsed().as_millis() as u64, "DLSS: ready (stage a done)");
                set_phase(2);
            }
            Err(why) => {
                tracing::warn!(ms = started.elapsed().as_millis() as u64, "DLSS: not available, the title's own upscaling runs: {why}");
                set_phase(3);
            }
        }
    });
    if spawned.is_err() {
        tracing::warn!("DLSS: no thread to start NGX on; the title's own upscaling runs");
        set_phase(3);
    }
}

/// The process's address space, for what NGX and CUDA reserve as they start (Darner's warning: 36,864 MB and 20,480
/// MB at fixed addresses inside its title window [4 GiB, 128 GiB), after which the title's 6.5 GB heap found no room).
/// Ours gives the title's memory [4 GiB, 1 TiB) (`victory_hle` XMem, 40 bits unless the title asks fewer).
struct Space {
    /// Allocations of 256 MiB or more (reserved or committed): base, bytes.
    big: Vec<(usize, usize)>,
    /// The largest free run inside [4 GiB, 128 GiB) and inside [4 GiB, 1 TiB).
    free_128g: usize,
    free_1t: usize,
}

const GIB: usize = 1 << 30;

/// One walk of the address space with `VirtualQuery`.
fn space() -> Space {
    use windows_sys::Win32::System::Memory::{MEM_FREE, MEMORY_BASIC_INFORMATION, VirtualQuery};
    let (mut big, mut free_128g, mut free_1t) = (Vec::new(), 0, 0);
    let mut current: Option<(usize, usize)> = None;
    let mut at = 0x1_0000usize;
    while at < 0x7fff_ffff_0000 {
        // SAFETY: a plain query of our own process; `info` is ours.
        let mut info: MEMORY_BASIC_INFORMATION = unsafe { std::mem::zeroed() };
        if unsafe { VirtualQuery(at as *const c_void, &mut info, size_of::<MEMORY_BASIC_INFORMATION>()) } == 0 {
            break;
        }
        let (base, size) = (info.BaseAddress as usize, info.RegionSize);
        if info.State == MEM_FREE {
            if let Some(c) = current.take().filter(|c| c.1 >= 256 << 20) {
                big.push(c);
            }
            let clip = |lo: usize, hi: usize| base.max(lo).min(hi).abs_diff((base + size).max(lo).min(hi));
            free_128g = free_128g.max(clip(4 * GIB, 128 * GIB));
            free_1t = free_1t.max(clip(4 * GIB, 1024 * GIB));
        } else {
            let owner = info.AllocationBase as usize;
            match current {
                Some((b, s)) if b == owner => current = Some((b, s + size)),
                _ => {
                    if let Some(c) = current.take().filter(|c| c.1 >= 256 << 20) {
                        big.push(c);
                    }
                    current = Some((owner, size));
                }
            }
        }
        at = base + size.max(0x1000);
    }
    if let Some(c) = current.filter(|c| c.1 >= 256 << 20) {
        big.push(c);
    }
    Space { big, free_128g, free_1t }
}

/// Where an address lies against the title's windows.
fn place(at: usize) -> &'static str {
    match at {
        a if a < 4 * GIB => "below 4 GiB",
        a if a < 128 * GIB => "inside [4 GiB, 128 GiB) (Darner's title window, and ours)",
        a if a < 1024 * GIB => "inside [128 GiB, 1 TiB) (our title window)",
        _ => "above 1 TiB (outside the title's window)",
    }
}

impl Space {
    fn log(&self, when: &str) {
        let total: usize = self.big.iter().map(|b| b.1).sum();
        tracing::info!(
            allocations_256mib_or_more = self.big.len(),
            their_gib = format_args!("{:.1}", total as f64 / GIB as f64),
            largest_free_4g_128g_mib = self.free_128g >> 20,
            largest_free_4g_1t_mib = self.free_1t >> 20,
            "DLSS: the address space {when}"
        );
    }

    /// The big allocations made since `before` (by NGX, CUDA and whatever else ran meanwhile), and what is free now.
    fn log_new(&self, before: &Space) {
        for &(base, bytes) in self.big.iter().filter(|b| !before.big.iter().any(|o| o.0 == b.0)) {
            tracing::info!(base = format_args!("{base:#x}"), mib = bytes >> 20, place = place(base), "DLSS: reserved while NGX started");
        }
        self.log("after NGX started");
    }
}

fn start(device: &ID3D12Device, mode: Mode, output: [u32; 2]) -> Result<Ngx, String> {
    let core = load_core()?;
    tracing::info!(path = %core.path, "DLSS: the driver's NGX core loaded (signature checked)");
    let folder = data_folder();
    let _ = std::fs::create_dir_all(&folder);
    let data = wide(&folder.to_string_lossy());
    let info = CommonInfo {
        paths: PathList { paths: std::ptr::null(), count: 0 },
        internal: std::ptr::null_mut(),
        logging: Logging { callback: Some(ngx_line), minimum_level: 1, others_off: false },
    };
    let mut sdk_version = 0;
    for version in SDK_VERSIONS {
        // SAFETY: NUL-terminated strings, our live device, a filled structure; NGX copies what it keeps.
        let r = unsafe {
            (core.init)(PROJECT_ID.as_ptr(), ENGINE_CUSTOM, ENGINE_VERSION.as_ptr(), data.as_ptr(), device.as_raw(), version, &info)
        };
        tracing::info!(sdk_version = format_args!("{version:#x}"), result = format_args!("{r:#x}"), what = result_name(r), "DLSS: NGX started on our device?");
        if succeeded(r) {
            sdk_version = version;
            break;
        }
    }
    if sdk_version == 0 {
        return Err("NGX did not start on our device with any interface version offered".into());
    }
    let mut caps = std::ptr::null_mut();
    // SAFETY: NGX writes its object's address.
    let r = unsafe { (core.capability)(&mut caps) };
    if !succeeded(r) || caps.is_null() {
        return Err(format!("NGX gave no capability parameters ({r:#x}, {})", result_name(r)));
    }
    let caps = P(caps);
    let available = caps.get_i32(c"SuperSampling.Available");
    let init_result = caps.get_i32(c"SuperSampling.FeatureInitResult").map(|r| r as u32);
    let needs_driver = caps.get_i32(c"SuperSampling.NeedsUpdatedDriver");
    let driver_major = caps.get_u32(c"SuperSampling.MinDriverVersionMajor");
    let driver_minor = caps.get_u32(c"SuperSampling.MinDriverVersionMinor");
    tracing::info!(
        available = ?available,
        feature_init_result = ?init_result.map(|r| format!("{r:#x} {}", result_name(r))),
        needs_updated_driver = ?needs_driver,
        min_driver = ?(driver_major, driver_minor),
        "DLSS Super Resolution on this PC"
    );
    if available != Some(1) {
        return Err(format!(
            "DLSS Super Resolution is not available (Available={available:?}, FeatureInitResult={}): \
             if that is 'feature not found', NGX found no nvngx_dlss.dll beside victory.exe nor in NVIDIA's model cache",
            init_result.map_or_else(|| "none".into(), |r| format!("{r:#x} {}", result_name(r)))
        ));
    }
    let mut eval = std::ptr::null_mut();
    // SAFETY: as for the capability parameters.
    let r = unsafe { (core.allocate)(&mut eval) };
    if !succeeded(r) || eval.is_null() {
        return Err(format!("NGX gave no parameter object for evaluations ({r:#x}, {})", result_name(r)));
    }
    let mut ngx = Ngx { core, caps, eval: P(eval), sdk_version, features: Vec::new(), sizes: Vec::new() };
    let (optimal, smallest, largest) = ngx.optimal(output, mode)?;
    tracing::info!(
        mode = mode.name(),
        output = ?output,
        render = ?optimal,
        smallest = ?smallest,
        largest = ?largest,
        sdk_version = format_args!("{:#x}", ngx.sdk_version),
        "DLSS: render size for this output"
    );
    ngx.probe(device, Key { render: optimal, output, flags: MV_LOW_RES }, mode)?;
    Ok(ngx)
}

impl Ngx {
    /// DLSS's render size for `output` at `mode`: optimal, smallest and largest (asked once per output).
    fn optimal(&mut self, output: [u32; 2], mode: Mode) -> Result<([u32; 2], [u32; 2], [u32; 2]), String> {
        if let Some(&(_, o, s, l)) = self.sizes.iter().find(|s| s.0 == output) {
            return Ok((o, s, l));
        }
        let callback = self
            .caps
            .get_pointer(c"DLSSOptimalSettingsCallback")
            .ok_or("the DLSS library offers no render size query (out of date?)")?;
        self.caps.set_u32(c"Width", output[0]);
        self.caps.set_u32(c"Height", output[1]);
        self.caps.set_i32(c"PerfQualityValue", mode.perf_quality());
        self.caps.set_i32(c"RTXValue", 0);
        // SAFETY: NGX's callback, called as its helper calls it, on its own parameter object.
        let r = unsafe { std::mem::transmute::<*mut c_void, OptimalSettings>(callback)(self.caps.0) };
        if !succeeded(r) {
            return Err(format!("DLSS gave no render size for {output:?} ({r:#x}, {})", result_name(r)));
        }
        let get = |w: &CStr, h: &CStr| [self.caps.get_u32(w).unwrap_or(0), self.caps.get_u32(h).unwrap_or(0)];
        let optimal = get(c"OutWidth", c"OutHeight");
        let smallest = get(c"DLSS.Get.Dynamic.Min.Render.Width", c"DLSS.Get.Dynamic.Min.Render.Height");
        let largest = get(c"DLSS.Get.Dynamic.Max.Render.Width", c"DLSS.Get.Dynamic.Max.Render.Height");
        if optimal.contains(&0) {
            return Err(format!("DLSS answered an empty render size for {output:?}"));
        }
        let (smallest, largest) = (if smallest.contains(&0) { optimal } else { smallest }, if largest.contains(&0) { optimal } else { largest });
        self.sizes.push((output, optimal, smallest, largest));
        Ok((optimal, smallest, largest))
    }

    /// Records the creation of a feature for `key` into `list` (open), sizes set on the capability parameters.
    fn create(&mut self, list: &ID3D12GraphicsCommandList, key: Key, mode: Mode) -> Result<usize, NgxResult> {
        let p = self.caps;
        p.set_u32(c"CreationNodeMask", 1);
        p.set_u32(c"VisibilityNodeMask", 1);
        p.set_u32(c"Width", key.render[0]);
        p.set_u32(c"Height", key.render[1]);
        p.set_u32(c"OutWidth", key.output[0]);
        p.set_u32(c"OutHeight", key.output[1]);
        p.set_i32(c"PerfQualityValue", mode.perf_quality());
        p.set_i32(c"DLSS.Feature.Create.Flags", key.flags);
        p.set_i32(c"DLSS.Enable.Output.Subrects", 0);
        let mut handle = std::ptr::null_mut();
        // SAFETY: an open list of ours, NGX's parameter object, a place for the handle.
        let r = unsafe { (self.core.create)(list.as_raw(), FEATURE_SUPER_SAMPLING, p.0, &mut handle) };
        if succeeded(r) && !handle.is_null() { Ok(handle as usize) } else { Err(r) }
    }

    /// The feature for `key`, made now (recorded into `list`) if it is not made yet.
    fn feature(&mut self, list: &ID3D12GraphicsCommandList, key: Key, mode: Mode) -> Result<usize, String> {
        if let Some(&(_, handle)) = self.features.iter().find(|f| f.0 == key) {
            return Ok(handle);
        }
        if self.features.len() >= FEATURES_MAX {
            return Err(format!("already {FEATURES_MAX} DLSS features made; not another for {key:?}"));
        }
        let handle = self.create(list, key, mode).map_err(|r| format!("DLSS feature not made for {key:?}: {r:#x} {}", result_name(r)))?;
        tracing::info!(render = ?key.render, output = ?key.output, flags = format_args!("{:#x}", key.flags), "DLSS: feature made in the title's list");
        self.features.push((key, handle));
        Ok(handle)
    }

    /// Stage (a): a feature for `key` made on a queue of ours and let go again; proves NGX and DLSS run on our
    /// device. Waits for the card.
    fn probe(&mut self, device: &ID3D12Device, key: Key, mode: Mode) -> Result<(), String> {
        let failed = |what: &str, e: windows::core::Error| format!("the probe's {what}: {e}");
        // SAFETY: plain object creation and use; the list is closed before it is run, and run before it is let go.
        unsafe {
            let queue: ID3D12CommandQueue = device
                .CreateCommandQueue(&D3D12_COMMAND_QUEUE_DESC { Type: D3D12_COMMAND_LIST_TYPE_DIRECT, ..Default::default() })
                .map_err(|e| failed("queue", e))?;
            let allocator: ID3D12CommandAllocator =
                device.CreateCommandAllocator(D3D12_COMMAND_LIST_TYPE_DIRECT).map_err(|e| failed("allocator", e))?;
            let list: ID3D12GraphicsCommandList = device
                .CreateCommandList(0, D3D12_COMMAND_LIST_TYPE_DIRECT, &allocator, None)
                .map_err(|e| failed("list", e))?;
            let fence: ID3D12Fence = device.CreateFence(0, D3D12_FENCE_FLAG_NONE).map_err(|e| failed("fence", e))?;
            let made = self.create(&list, key, mode);
            list.Close().map_err(|e| failed("list's close", e))?;
            let handle = match made {
                Ok(handle) => handle,
                Err(r) => return Err(format!("DLSS feature not made for {key:?}: {r:#x} {}", result_name(r))),
            };
            queue.ExecuteCommandLists(&[Some(list.cast().map_err(|e| failed("list", e))?)]);
            queue.Signal(&fence, 1).map_err(|e| failed("signal", e))?;
            // A null event: the call returns when the card has run it.
            fence.SetEventOnCompletion(1, windows::Win32::Foundation::HANDLE::default()).map_err(|e| failed("wait", e))?;
            let r = (self.core.release)(handle as *mut c_void);
            tracing::info!(
                render = ?key.render,
                output = ?key.output,
                flags = format_args!("{:#x}", key.flags),
                released = format_args!("{r:#x}"),
                "DLSS: a feature was made on our device at this size and let go again"
            );
        }
        Ok(())
    }
}

// ---------------------------------------------------------------------------------------------------------------
// Stage (b): the title's FidelityFX upscaling, evaluated by DLSS at its place in the title's list.

// DLSS feature creation flags (`NVSDK_NGX_DLSS_Feature_Flags`).
const IS_HDR: i32 = 1 << 0;
const MV_LOW_RES: i32 = 1 << 1;
const MV_JITTERED: i32 = 1 << 2;
const DEPTH_INVERTED: i32 = 1 << 3;
const AUTO_EXPOSURE: i32 = 1 << 6;

// FidelityFX upscaler context flags (`FFX_UPSCALE_ENABLE_*`, the public FidelityFX API).
pub const FFX_HDR: u32 = 1 << 0;
pub const FFX_DISPLAY_RESOLUTION_MOTION_VECTORS: u32 = 1 << 1;
pub const FFX_MOTION_VECTORS_JITTER_CANCELLATION: u32 = 1 << 2;
pub const FFX_DEPTH_INVERTED: u32 = 1 << 3;
pub const FFX_AUTO_EXPOSURE: u32 = 1 << 5;

/// The DLSS creation flags for a FidelityFX context's flags.
fn dlss_flags(ffx: u32) -> i32 {
    let mut flags = 0;
    if ffx & FFX_HDR != 0 {
        flags |= IS_HDR;
    }
    if ffx & FFX_DISPLAY_RESOLUTION_MOTION_VECTORS == 0 {
        flags |= MV_LOW_RES;
    }
    if ffx & FFX_MOTION_VECTORS_JITTER_CANCELLATION != 0 {
        flags |= MV_JITTERED;
    }
    if ffx & FFX_DEPTH_INVERTED != 0 {
        flags |= DEPTH_INVERTED;
    }
    if ffx & FFX_AUTO_EXPOSURE != 0 {
        flags |= AUTO_EXPOSURE;
    }
    flags
}

/// A FidelityFX resource state (`FfxApiResourceState`) as the host resource state it means; `None` for generic read
/// and indirect arguments.
fn host_state(ffx: u32) -> Option<u32> {
    Some(match ffx {
        0x1 | 0x80 => 0,   // common, present
        0x2 => 0x8,        // unordered access
        0x4 => 0x40,       // compute read
        0x8 => 0x80,       // pixel read
        0xc => 0xc0,       // both reads
        0x10 => 0x800,     // copy source
        0x20 => 0x400,     // copy destination
        0x100 => 0x4,      // render target
        0x200 => 0x10,     // depth write
        _ => return None,  // generic read, indirect arguments
    })
}

/// The state DLSS reads an input in: shader resource for compute (and pixel) shaders.
const READ: u32 = 0x40 | 0x80;
/// The state DLSS writes its output in.
const UNORDERED_ACCESS: u32 = 0x8;

/// The textures of an upscaling, in this order.
pub const COLOUR: usize = 0;
pub const DEPTH: usize = 1;
pub const MOTION: usize = 2;
pub const EXPOSURE: usize = 3;
pub const REACTIVE: usize = 4;
pub const OUTPUT: usize = 5;

/// One upscaling the title asked FidelityFX for (`victory_hle::fidelityfx` reads it out of the title's dispatch).
#[derive(Clone, Copy, Debug)]
pub struct Upscale {
    /// The title's command list.
    pub list: *const c_void,
    /// Colour, depth, motion vectors, exposure, reactive mask, output ([`COLOUR`] ...): the title's resource and the
    /// FidelityFX state it is in (null where none).
    pub textures: [(*const c_void, u32); 6],
    /// Sub-pixel jitter of this frame, render pixels.
    pub jitter: [f32; 2],
    /// What turns the motion vectors into pixels.
    pub motion_scale: [f32; 2],
    /// The render size of this frame and the largest the context was made for.
    pub render: [u32; 2],
    pub max_render: [u32; 2],
    pub output: [u32; 2],
    pub pre_exposure: f32,
    pub reset: bool,
    /// The context's FidelityFX flags (`FFX_*`).
    pub flags: u32,
}

// SAFETY: the pointers are the title's objects, alive while its list is recorded and run.
unsafe impl Send for Upscale {}

static TAKEN: AtomicU64 = AtomicU64::new(0);
static EVALUATED: AtomicU64 = AtomicU64::new(0);
static FAILED: AtomicU64 = AtomicU64::new(0);
static LEFT: AtomicU64 = AtomicU64::new(0);
/// Evaluations that failed in a row; at [`GIVE_UP_AFTER`] the title's own upscaling takes over for the run.
static FAILED_IN_A_ROW: AtomicU64 = AtomicU64::new(0);
static GIVEN_UP: AtomicBool = AtomicBool::new(false);
const GIVE_UP_AFTER: u64 = 30;

/// `"x,y"` as two multipliers (`VICTORY_DLSS_JITTER`, `VICTORY_DLSS_MV`), for a run to try another sign or scale;
/// unset or malformed is `[1, 1]`.
fn pair(value: Option<&str>) -> [f32; 2] {
    let Some(value) = value else { return [1.0, 1.0] };
    let parts: Vec<_> = value.split(',').map(|p| p.trim().parse::<f32>().ok()).collect();
    match parts.as_slice() {
        [Some(x), Some(y)] if x.is_finite() && y.is_finite() => [*x, *y],
        _ => [1.0, 1.0],
    }
}

fn multipliers() -> ([f32; 2], [f32; 2]) {
    static M: OnceLock<([f32; 2], [f32; 2])> = OnceLock::new();
    *M.get_or_init(|| {
        let m = (pair(std::env::var("VICTORY_DLSS_JITTER").ok().as_deref()), pair(std::env::var("VICTORY_DLSS_MV").ok().as_deref()));
        tracing::info!(jitter = ?m.0, motion_vectors = ?m.1, "DLSS: multipliers (VICTORY_DLSS_JITTER, VICTORY_DLSS_MV)");
        m
    })
}

/// `VICTORY_DLSS_REACTIVE=1`: the title's reactive mask goes to DLSS as its "bias current colour" mask (off: none).
fn reactive_on() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("VICTORY_DLSS_REACTIVE").is_some_and(|v| v == "1"))
}

/// Why the title's own upscaling ran, once per reason.
fn left(why: &'static str) -> bool {
    LEFT.fetch_add(1, Relaxed);
    static SEEN: Mutex<Vec<&'static str>> = Mutex::new(Vec::new());
    let mut seen = SEEN.lock().unwrap_or_else(|e| e.into_inner());
    if !seen.contains(&why) && seen.len() < 32 {
        seen.push(why);
        tracing::warn!("DLSS: the title's own upscaling runs: {why}");
    }
    false
}

/// Every few seconds: what happened to the title's upscalings.
fn report() {
    static LAST: AtomicU64 = AtomicU64::new(0);
    let now = crate::host::now_ms();
    let last = LAST.load(Relaxed);
    if now.saturating_sub(last) < 5000 || LAST.compare_exchange(last, now, Relaxed, Relaxed).is_err() {
        return;
    }
    let jitter = *JITTER.lock().unwrap_or_else(|e| e.into_inner());
    tracing::info!(
        taken = TAKEN.load(Relaxed),
        evaluated = EVALUATED.load(Relaxed),
        failed = FAILED.load(Relaxed),
        left_to_the_title = LEFT.load(Relaxed),
        jittered = JITTERED.load(Relaxed),
        last_jitter = ?jitter.0,
        jitter_range_x = ?[jitter.1[0], jitter.1[1]],
        jitter_range_y = ?[jitter.1[2], jitter.1[3]],
        "DLSS since the start: upscalings taken, evaluated by DLSS, failed, left to the title's FidelityFX; with a jitter not 0"
    );
}

/// The title's jitter as its dispatches give it: the last, and the smallest and largest x and y seen.
static JITTER: Mutex<([f32; 2], [f32; 4])> = Mutex::new(([0.0; 2], [f32::MAX, f32::MIN, f32::MAX, f32::MIN]));
/// Dispatches whose jitter was not 0.
static JITTERED: AtomicU64 = AtomicU64::new(0);

fn note_jitter(jitter: [f32; 2]) {
    if jitter != [0.0, 0.0] {
        JITTERED.fetch_add(1, Relaxed);
    }
    let mut j = JITTER.lock().unwrap_or_else(|e| e.into_inner());
    j.0 = jitter;
    j.1 = [j.1[0].min(jitter[0]), j.1[1].max(jitter[0]), j.1[2].min(jitter[1]), j.1[3].max(jitter[1])];
}

/// The title asks for an upscaling (on its thread): when DLSS can take it, its evaluation is put at this place of
/// the title's list (and run there, in the list's order, by whoever translates the list) and true is returned: the
/// title's own upscaling must not run. False: the title's own runs, as without DLSS.
pub fn upscale(up: Upscale) -> bool {
    report();
    note_jitter(up.jitter);
    let Some(mode) = mode() else { return false };
    if GIVEN_UP.load(Relaxed) {
        return left("DLSS failed too often in a row; given up for this run");
    }
    // At the title's first upscalings NGX may still be starting (its thread began at the first present).
    if !ready_within(30_000) {
        return left("NGX did not start (see the lines above)");
    }
    if [COLOUR, DEPTH, MOTION, OUTPUT].iter().any(|&i| up.textures[i].0.is_null()) {
        return left("a texture DLSS needs (colour, depth, motion vectors, output) is missing");
    }
    if up.render.contains(&0) || up.output.contains(&0) || up.render[0] > up.output[0] || up.render[1] > up.output[1] {
        return left("an empty render or output size, or a render larger than the output");
    }
    if let Err(why) = check(&up) {
        return left(why);
    }
    let title_render = if up.max_render.contains(&0) { up.render } else { up.max_render };
    // The render size must lie within what DLSS takes for this output at the mode asked; the feature is made at
    // DLSS's own size or the title's largest, whichever is larger, and the title's frame is a sub-rectangle of it
    // (the title truncates: 1706x960 where DLSS's Quality size for 2560x1440 is 1707x960).
    let key = {
        let mut held = NGX.lock().unwrap_or_else(|e| e.into_inner());
        let Some(ngx) = held.as_mut() else { return left("NGX is not running") };
        match ngx.optimal(up.output, mode) {
            Ok((optimal, smallest, largest)) => {
                let render = fitted(title_render, up.render, optimal, smallest, largest);
                static ONCE: std::sync::Once = std::sync::Once::new();
                ONCE.call_once(|| {
                    tracing::info!(render = ?up.render, max_render = ?up.max_render, output = ?up.output, dlss_optimal = ?optimal,
                        smallest = ?smallest, largest = ?largest, feature = ?render, mode = mode.name(), "DLSS: the title's sizes against DLSS's")
                });
                let Some(render) = render else {
                    return left("the title's render size is outside what DLSS takes at the mode asked");
                };
                Key { render, output: up.output, flags: dlss_flags(up.flags) }
            }
            Err(_) => return left("DLSS gave no render size for the title's output"),
        }
    };
    let taken = crate::list::external(up.list.cast(), Box::new(move |host| evaluate(host, &up, key, mode)));
    if !taken {
        return left("the title's list records nowhere (no host list)");
    }
    TAKEN.fetch_add(1, Relaxed);
    true
}

/// The render size a feature is made at for the title's largest render `title` and this frame's `frame`, given
/// DLSS's `optimal`, `smallest` and `largest` for the output: per axis the larger of `title` and `optimal`; `None`
/// where the title renders more than DLSS takes, or its frame is clearly smaller than DLSS takes (below `smallest`,
/// or below 95 % of `optimal` where DLSS names no range of its own).
fn fitted(title: [u32; 2], frame: [u32; 2], optimal: [u32; 2], smallest: [u32; 2], largest: [u32; 2]) -> Option<[u32; 2]> {
    let mut render = [0; 2];
    for i in 0..2 {
        let top = largest[i].max(optimal[i]);
        let bottom = if smallest[i] < optimal[i] { smallest[i] } else { optimal[i] * 95 / 100 };
        if title[i] > top || frame[i] > title[i].max(optimal[i]) || frame[i] < bottom {
            return None;
        }
        render[i] = title[i].max(optimal[i]);
    }
    Some(render)
}

/// What DLSS needs of the textures, checked on the title's thread: resources of ours with host copies, inputs a
/// shader may read, an output a shader may write.
fn check(up: &Upscale) -> Result<(), &'static str> {
    for (i, &(resource, _)) in up.textures.iter().enumerate() {
        if resource.is_null() {
            continue;
        }
        let resource: This = resource.cast();
        if !crate::resource::is_resource(resource) {
            return Err("a texture of the upscaling is no resource of ours");
        }
        let Some(copy) = crate::resource::host_copy(resource) else {
            return Err("a texture of the upscaling has no host copy (a buffer?)");
        };
        // DLSS reads its inputs in compute shaders and writes its output through unordered access.
        let wanted = if i == OUTPUT { UNORDERED_ACCESS } else { 0x40 };
        if crate::host::legal_state(&copy.texture, wanted) != wanted {
            return Err(if i == OUTPUT {
                "the output cannot be written by a shader (no unordered access)"
            } else {
                "an input cannot be read by a shader"
            });
        }
    }
    Ok(())
}

/// The first evaluation, all of it, once.
fn first(up: &Upscale, key: Key, textures: &[Option<ID3D12Resource>; 6]) {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        let formats: Vec<String> = textures
            .iter()
            .map(|t| {
                t.as_ref().map_or_else(
                    || "-".into(),
                    |t| {
                        // SAFETY: a live resource.
                        let d = unsafe { t.GetDesc() };
                        format!("{}x{} f{} flags {:#x}", d.Width, d.Height, d.Format.0, d.Flags.0)
                    },
                )
            })
            .collect();
        tracing::info!(
            render = ?up.render,
            output = ?up.output,
            ffx_flags = format_args!("{:#x}", up.flags),
            dlss_flags = format_args!("{:#x}", key.flags),
            jitter = ?up.jitter,
            motion_scale = ?up.motion_scale,
            pre_exposure = up.pre_exposure,
            reset = up.reset,
            ffx_states = ?up.textures.map(|t| format!("{:#x}", t.1)),
            textures = ?formats,
            "DLSS: the first upscaling evaluated in place of the title's FidelityFX (colour, depth, motion, exposure, reactive, output)"
        );
    });
}

/// [`upscale`]'s work at its place of the title's list (`host`, open): the inputs prepared as a compute shader's
/// would be (aliased views copied, title-written textures uploaded, depth twins brought up to date) and moved to the
/// read state, the output to unordered access; the evaluation recorded; then every texture back in the state the
/// title gave FidelityFX. True: the title's bindings must be set again (NGX set its own).
fn evaluate(host: &crate::host::HostList, up: &Upscale, key: Key, mode: Mode) -> bool {
    let mut textures: [Option<ID3D12Resource>; 6] = std::array::from_fn(|_| None);
    for (i, &(resource, _)) in up.textures.iter().enumerate() {
        if resource.is_null() || (i == REACTIVE && !reactive_on()) {
            continue;
        }
        let resource: This = resource.cast();
        let Some(texture) = crate::resource::host_resource(resource) else { continue };
        let texture = texture.clone();
        if i == OUTPUT {
            host.texture_written(resource);
            if !host.twin_use(resource, true, true) {
                crate::list::ensure_state(host, resource, UNORDERED_ACCESS);
            }
        } else {
            prepare_input(host, resource);
            crate::list::ensure_state(host, resource, READ);
        }
        textures[i] = Some(texture);
    }
    first(up, key, &textures);
    let result = {
        let mut held = NGX.lock().unwrap_or_else(|e| e.into_inner());
        let Some(ngx) = held.as_mut() else { return false };
        match ngx.feature(&host.list, key, mode) {
            Err(why) => {
                tracing::warn!("DLSS: {why}");
                None
            }
            Ok(handle) => {
                let (jitter, motion) = multipliers();
                let p = ngx.eval;
                p.set_resource(c"Color", textures[COLOUR].as_ref());
                p.set_resource(c"Depth", textures[DEPTH].as_ref());
                p.set_resource(c"MotionVectors", textures[MOTION].as_ref());
                p.set_resource(c"Output", textures[OUTPUT].as_ref());
                let auto_exposure = up.flags & FFX_AUTO_EXPOSURE != 0;
                p.set_resource(c"ExposureTexture", if auto_exposure { None } else { textures[EXPOSURE].as_ref() });
                p.set_resource(c"TransparencyMask", None);
                p.set_resource(c"DLSS.Input.Bias.Current.Color.Mask", textures[REACTIVE].as_ref());
                p.set_f32(c"Jitter.Offset.X", up.jitter[0] * jitter[0]);
                p.set_f32(c"Jitter.Offset.Y", up.jitter[1] * jitter[1]);
                p.set_f32(c"MV.Scale.X", up.motion_scale[0] * motion[0]);
                p.set_f32(c"MV.Scale.Y", up.motion_scale[1] * motion[1]);
                p.set_f32(c"Sharpness", 0.0);
                p.set_i32(c"Reset", i32::from(up.reset));
                p.set_f32(c"DLSS.Pre.Exposure", if up.pre_exposure > 0.0 { up.pre_exposure } else { 1.0 });
                p.set_f32(c"DLSS.Exposure.Scale", 1.0);
                p.set_u32(c"DLSS.Render.Subrect.Dimensions.Width", up.render[0]);
                p.set_u32(c"DLSS.Render.Subrect.Dimensions.Height", up.render[1]);
                // (`VICTORY_PASS_TIMES=1`) The card's time for NGX's work, a pass of its own in the pass lines.
                #[cfg(feature = "diagnostics")]
                host.pass_begin(crate::host::passtimes::Kind::Layer, || std::sync::Arc::from("DLSS evaluate (NGX)"));
                // SAFETY: the title's open host list, NGX's feature and parameter object; the textures are held by
                // the list (its states) until it has run.
                let r = unsafe { (ngx.core.evaluate)(host.list.as_raw(), handle as *const c_void, p.0, std::ptr::null()) };
                #[cfg(feature = "diagnostics")]
                host.pass_end();
                Some(r)
            }
        }
    };
    // Back in the states the title gave FidelityFX, as its upscaling leaves them.
    for (i, &(resource, ffx_state)) in up.textures.iter().enumerate() {
        if textures[i].is_none() {
            continue;
        }
        if let Some(state) = host_state(ffx_state)
            && state != 0
            && (i != OUTPUT || state != UNORDERED_ACCESS)
        {
            crate::list::ensure_state(host, resource.cast(), state);
        }
    }
    match result {
        Some(r) if succeeded(r) => {
            crate::texture::host_written(up.textures[OUTPUT].0.cast());
            EVALUATED.fetch_add(1, Relaxed);
            FAILED_IN_A_ROW.store(0, Relaxed);
        }
        other => {
            let n = FAILED.fetch_add(1, Relaxed) + 1;
            if n.is_power_of_two() {
                tracing::warn!(result = ?other.map(|r| format!("{r:#x} {}", result_name(r))), failures = n, "DLSS: an evaluation failed (the output keeps what it held)");
            }
            if FAILED_IN_A_ROW.fetch_add(1, Relaxed) + 1 >= GIVE_UP_AFTER && !GIVEN_UP.swap(true, Relaxed) {
                tracing::warn!("DLSS: {GIVE_UP_AFTER} evaluations failed in a row; the title's own upscaling runs from now on");
            }
        }
    }
    true
}

/// A title-authored input prepared as a compute shader's resource view is in `draw` (the alias, upload and depth
/// twin rules), after Darner's `external::prepare_input`.
fn prepare_input(host: &crate::host::HostList, resource: This) {
    let aliased = crate::resource::alias_of(resource).is_some_and(|source| crate::texture::alias(host, resource, source));
    if !aliased && let Some(copy) = crate::resource::host_copy(resource) && crate::texture::title_written(&copy.texture) {
        crate::texture::upload_from(host, resource, 0);
    }
    host.twin_use(resource, false, false);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_quality_is_a_mode() {
        assert_eq!(mode_named("quality"), Some(Mode::Quality));
        assert_eq!(mode_named(" Quality "), Some(Mode::Quality));
        for off in ["", "0", "off", "balanced", "1", "dlaa"] {
            assert_eq!(mode_named(off), None, "{off}");
        }
        assert_eq!(Mode::Quality.perf_quality(), 2);
    }

    /// NGX results: success, failures and their names.
    #[test]
    fn results_read_as_ngx_reports_them() {
        assert!(succeeded(1));
        assert!(!succeeded(0xbad0_0004));
        assert!(!succeeded(0xbad0_0000));
        assert_eq!(result_name(0xbad0_0004), "feature not found");
        assert_eq!(result_name(0xbad0_000c), "out of date");
    }

    /// FidelityFX's context flags as DLSS's creation flags.
    #[test]
    fn flags_follow_the_context() {
        // The title's (Darner's reading): HDR, inverted depth, auto exposure; motion vectors at render size.
        assert_eq!(dlss_flags(FFX_HDR | FFX_DEPTH_INVERTED | FFX_AUTO_EXPOSURE), IS_HDR | MV_LOW_RES | DEPTH_INVERTED | AUTO_EXPOSURE);
        assert_eq!(dlss_flags(FFX_DISPLAY_RESOLUTION_MOTION_VECTORS), 0);
        assert_eq!(dlss_flags(FFX_MOTION_VECTORS_JITTER_CANCELLATION), MV_LOW_RES | MV_JITTERED);
    }

    #[test]
    fn states_read_as_the_pc_backend_reads_them() {
        assert_eq!(host_state(0x2), Some(UNORDERED_ACCESS));
        assert_eq!(host_state(0xc), Some(READ));
        assert_eq!(host_state(0x4), Some(0x40));
        assert_eq!(host_state(0x200), Some(0x10));
        assert_eq!(host_state(0x14), None);
        assert_eq!(host_state(0x1), Some(0));
    }

    /// The feature's size: DLSS's own where the title truncates below it, the title's where it is larger and DLSS
    /// takes it; nothing for sizes DLSS does not take.
    #[test]
    fn the_feature_is_made_at_the_larger_size() {
        let (optimal, none) = ([1707, 960], [1707, 960]);
        // Series X at 2560x1440: the title's 1706x960, DLSS's 1707x960 (no range named).
        assert_eq!(fitted([1706, 960], [1706, 960], optimal, none, none), Some([1707, 960]));
        // Series S: the same size on both sides.
        assert_eq!(fitted([1280, 720], [1280, 720], [1280, 720], [1280, 720], [1280, 720]), Some([1280, 720]));
        // A range named: a frame within it is a sub-rectangle.
        assert_eq!(fitted([1707, 960], [1280, 720], optimal, [1280, 720], [2560, 1440]), Some([1707, 960]));
        // Larger than DLSS takes, or far smaller with no range: refused.
        assert_eq!(fitted([1920, 1080], [1920, 1080], optimal, none, none), None);
        assert_eq!(fitted([1280, 720], [1280, 720], optimal, none, none), None);
    }

    #[test]
    fn multiplier_pairs() {
        assert_eq!(pair(None), [1.0, 1.0]);
        assert_eq!(pair(Some("-1, 1")), [-1.0, 1.0]);
        assert_eq!(pair(Some("1")), [1.0, 1.0]);
        assert_eq!(pair(Some("1,2,3")), [1.0, 1.0]);
        assert_eq!(pair(Some("x,1")), [1.0, 1.0]);
    }

    /// Where NGX would find the DLSS file: beside the executable first, else a cache file under one of our ids in
    /// any version folder; the updater's copy filed under another id does not count.
    #[test]
    fn the_dlss_file_is_looked_for_where_ngx_looks() {
        let root = std::env::temp_dir().join(format!("victory-dlss-file-test-{}", std::process::id()));
        let (exe, models) = (root.join("exe"), root.join("models"));
        let files = models.join("dlss").join("versions").join("20318480").join("files");
        std::fs::create_dir_all(&exe).unwrap();
        std::fs::create_dir_all(&files).unwrap();
        std::fs::write(files.join("160_E658700.bin"), b"x").unwrap();
        assert_eq!(dlss_file_in(&exe, &models), None);
        std::fs::write(files.join("160_E658703.bin"), b"x").unwrap();
        assert_eq!(dlss_file_in(&exe, &models), Some(files.join("160_E658703.bin")));
        std::fs::write(exe.join("nvngx_dlss.dll"), b"x").unwrap();
        assert_eq!(dlss_file_in(&exe, &models), Some(exe.join("nvngx_dlss.dll")));
        assert_eq!(dlss_file_in(&root.join("none"), &root.join("none")), None);
        let _ = std::fs::remove_dir_all(root);
    }

    /// Before any game run: the driver's NGX core is where the registry says and its signature checks out offline.
    /// Reads the file only (nothing of NVIDIA's is loaded or run). Skipped on a PC without the NVIDIA driver.
    #[test]
    fn the_drivers_ngx_core_is_found_and_signed() {
        let Ok(folder) = core_folder() else { return };
        let path = format!("{}\\_nvngx.dll", folder.trim_end_matches('\\'));
        assert!(std::path::Path::new(&path).is_file(), "{path}");
        assert_eq!(signed(&path), Ok(()), "{path}");
        // A file without a signature does not pass.
        let unsigned = std::env::temp_dir().join("victory-dlss-unsigned-test.dll");
        std::fs::write(&unsigned, b"MZ not a signed file").unwrap();
        assert!(signed(&unsigned.to_string_lossy()).is_err());
        let _ = std::fs::remove_file(unsigned);
    }
}
